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

//! The types that can name a member, and what TypeScript does with them
//! without looking at a declaration.

use std::hash::{Hash, Hasher};
use std::rc::Rc;

use swc_atoms::{Atom, Wtf8Atom};
use swc_ecma_ast::Id;
use swc_ecma_utils::number::ToJsString;

use super::library_types::LibraryType;
use super::templates::{StringCase, Template, is_part_of};

/// The members of a union, and the elements of a list or an object that are read. A larger type is unknown, so that the work stays linear.
pub(crate) const MAX_TYPES: usize = 100;

/// Whether a name is the text of a number in JavaScript, so that it is also an index: `"1"` or `"1.5"`, but not `"01"`.
pub(crate) fn is_numeric(name: &str) -> bool {
  name.parse::<f64>().is_ok_and(|value| value.to_js_string() == *name)
}

/// A number as a key: `0` equals `-0`, and `NaN` equals itself.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Number(pub f64);

impl Number {
  fn key(self) -> u64 {
    if self.0.is_nan() {
      f64::NAN.to_bits()
    } else {
      (self.0 + 0.0).to_bits()
    }
  }
}

impl Eq for Number {}

impl Hash for Number {
  fn hash<H: Hasher>(&self, state: &mut H) {
    self.key().hash(state);
  }
}

impl PartialEq for Number {
  fn eq(&self, other: &Self) -> bool {
    self.key() == other.key()
  }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Literal {
  BigInt(Atom),
  Boolean(bool),
  /// The number of an enum member with this name that only the running program knows, e.g. of `A = f()`.
  Computed(Atom),
  Null,
  Number(Number),
  String(Atom),
  /// A JavaScript string with an unpaired UTF-16 surrogate.
  Surrogate(Wtf8Atom),
  Undefined,
  /// The type `void`, whose value is `undefined` for all that TypeScript knows.
  Void,
}

impl Literal {
  /// The type of all values of the same kind. Null and undefined have none.
  fn base(&self) -> Option<Type> {
    match self {
      Self::BigInt(_) => Some(Type::BigInt),
      Self::Boolean(_) => Some(Type::boolean()),
      Self::Null | Self::Undefined | Self::Void => None,
      Self::Computed(_) | Self::Number(_) => Some(Type::Number),
      Self::String(_) | Self::Surrogate(_) => Some(Type::String),
    }
  }

  pub fn is_boolean(&self) -> bool {
    matches!(self, Self::Boolean(_))
  }

  pub fn is_nullish(&self) -> bool {
    matches!(self, Self::Null | Self::Undefined | Self::Void)
  }

  pub fn is_number(&self) -> bool {
    matches!(self, Self::Computed(_) | Self::Number(_))
  }

  pub fn is_string(&self) -> bool {
    matches!(self, Self::String(_) | Self::Surrogate(_))
  }

  fn is_undefined(&self) -> bool {
    matches!(self, Self::Undefined | Self::Void)
  }

  pub fn is_truthy(&self) -> Option<bool> {
    Some(match self {
      Self::BigInt(value) => value != "0",
      Self::Boolean(value) => *value,
      Self::Computed(_) => return None,
      Self::Null | Self::Undefined | Self::Void => false,
      Self::Number(value) => value.0 != 0.0 && !value.0.is_nan(),
      Self::String(value) => !value.is_empty(),
      Self::Surrogate(_) => true,
    })
  }

  /// The property that a string or a number names. See `property_name`.
  pub fn name(&self) -> Option<Atom> {
    match self {
      Self::Number(value) => Some(value.0.to_js_string().into()),
      Self::String(value) => Some(property_name(value)),
      Self::Surrogate(value) => Some(string_name(value)),
      _ => None,
    }
  }

  pub fn number(value: f64) -> Self {
    Self::Number(Number(value))
  }

  /// The text in a template literal type.
  pub fn text(&self) -> Option<Atom> {
    match self {
      Self::BigInt(value) => Some(value.clone()),
      Self::Boolean(value) => Some(value.to_string().into()),
      Self::Computed(_) | Self::Surrogate(_) | Self::Void => None,
      Self::Null => Some("null".into()),
      Self::Number(_) => self.name(),
      Self::String(value) => Some(value.clone()),
      Self::Undefined => Some("undefined".into()),
    }
  }

  /// The result of `typeof`.
  pub fn type_name(&self) -> &'static str {
    match self {
      Self::BigInt(_) => "bigint",
      Self::Boolean(_) => "boolean",
      Self::Null => "object",
      Self::Computed(_) | Self::Number(_) => "number",
      Self::String(_) | Self::Surrogate(_) => "string",
      Self::Undefined | Self::Void => "undefined",
    }
  }
}

/// Where a literal type comes from, and whether a mutable variable or property makes it wider.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Origin {
  /// The type stays, e.g. after `as const` or from an annotation.
  Fixed,
  /// The value of an expression, which widens to `string` or `number`.
  Fresh,
  /// The member of an enum. It has another type than the same value elsewhere.
  Member { owner: usize, fresh: bool },
  /// A key that only some versions of the library have, so that the type might not have it.
  Recent,
}

impl Origin {
  fn fix(self) -> Self {
    match self {
      Self::Fixed | Self::Fresh => Self::Fixed,
      Self::Member { owner, .. } => Self::Member { owner, fresh: false },
      Self::Recent => Self::Recent,
    }
  }

  fn is_fresh(self) -> bool {
    matches!(self, Self::Fresh | Self::Member { fresh: true, .. })
  }

  pub fn owner(self) -> Option<usize> {
    match self {
      Self::Member { owner, .. } => Some(owner),
      _ => None,
    }
  }
}

/// A symbol that only one declaration has.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) enum UniqueSymbol {
  /// The address of the declaration.
  Declared(usize),
  /// A property of the global `Symbol`, e.g. `iterator`.
  WellKnown(Atom),
}

/// The start of a name that stands for a symbol.
const SYMBOL_NAME: &str = "\0@";
/// The start of a name for a string that is no valid Unicode text, which no literal type stands for.
const INVALID_NAME: &str = "\0#";

/// The name of the member that a string names. A string can have any characters, so one that starts like the name of a
/// symbol gets one more of them.
pub(crate) fn property_name(text: &Atom) -> Atom {
  if text.starts_with('\0') {
    format!("\0{text}").into()
  } else {
    text.clone()
  }
}

/// The name of the member that a string literal names, which can also have half of a surrogate pair.
pub(crate) fn string_name(value: &Wtf8Atom) -> Atom {
  match value.as_str() {
    Some(text) => property_name(&text.into()),
    None => format!("{INVALID_NAME}{value:?}").into(),
  }
}

/// The type of the key that names a member.
pub(crate) fn name_type(name: &Atom) -> Type {
  match UniqueSymbol::from_name(name) {
    Some(symbol) => Type::Unique(symbol),
    None => property_text(name).map_or(Type::Other, Type::string),
  }
}

/// The string that names a member, if it is no symbol.
pub(crate) fn property_text(name: &Atom) -> Option<Atom> {
  if name.starts_with(INVALID_NAME) {
    return None;
  }
  Some(name.strip_prefix('\0').map_or_else(|| name.clone(), Atom::from))
}

/// Whether the name of a member stands for a symbol.
pub(crate) fn is_symbol_name(name: &str) -> bool {
  name.starts_with(SYMBOL_NAME)
}

impl UniqueSymbol {
  /// The name of the member with this symbol as its key. So it has the same rules as all other members.
  pub fn name(&self) -> Atom {
    match self {
      Self::Declared(address) => format!("{SYMBOL_NAME}{address}").into(),
      Self::WellKnown(name) => format!("{SYMBOL_NAME}{name}").into(),
    }
  }

  pub fn from_name(name: &str) -> Option<Self> {
    let name = name.strip_prefix(SYMBOL_NAME)?;
    Some(match name.parse() {
      Ok(address) => Self::Declared(address),
      Err(_) => Self::WellKnown(name.into()),
    })
  }
}

/// A type that depends on what `this` is in the constructor of a class, which a derived class can call. TypeScript leaves a
/// condition about it open, and also each type that takes a part of the result.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct Deferred {
  /// The types of which each has to accept a value for this one, if they are known.
  pub accepted: Option<Vec<Type>>,
  /// What the type is at least, if that is known.
  pub limit: Option<Type>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Type {
  Any,
  /// A variable without a type. Its type follows from the assignments.
  Auto,
  /// A variable that starts with `[]`. Its type follows from the assignments and the elements that the code adds.
  AutoArray,
  BigInt,
  /// A primitive type with the members of an object, e.g. `string & { a: 1 }` or `void & {}`. It names nothing.
  Branded(Rc<Type>, usize),
  /// It names nothing, and only a value of its limit is known.
  Deferred(Rc<Deferred>),
  /// Two types that exclude each other by a property, after the guard for the second one. No value has both, but TypeScript
  /// keeps them for the next guard. This only exists while the code is being followed.
  Conflict(Rc<[Type; 2]>),
  /// All members of an enum.
  Enum(usize),
  /// An array to which the code still adds elements of these types. It only exists while the code is being followed.
  Evolving(Rc<Type>),
  /// An index of a signature.
  Function(usize),
  /// A global object or function, e.g. `Object.keys`.
  Global(Atom),
  /// An object of the library, e.g. `Date`.
  Library(Rc<LibraryType>),
  /// A type parameter without `null` or without `undefined`, after a test that only excludes one of them.
  Limited(Id, Literal),
  Literal(Literal, Origin),
  /// All strings of a type with the same case, e.g. `Uppercase<string>`. It only exists between the texts of a template.
  Mapping(Rc<(StringCase, Type)>),
  /// A method of a list, e.g. `slice`, and the list.
  Method(usize, Atom),
  /// The type `object`, any value that is not primitive.
  NonPrimitive,
  Number,
  /// The scope of a namespace, a class, a function, an interface or an object literal.
  Object(usize),
  /// A type with the values of another one that TypeScript treats as neither a literal nor a primitive type, so that it
  /// names nothing and stays in a union: `string & {}`, or the checked type of a conditional type in its true branch.
  Opaque(Rc<Type>),
  /// Any other type. No value of it names a member, and nothing tells whether two of them are the same.
  Other,
  /// The type parameter of a function whose body is read.
  Parameter(Id),
  /// The elements that a type parameter stands for, e.g. of `[...T]`. It is only the type of a rest element.
  Spread(Id),
  String,
  Symbol,
  /// The strings that a template literal type describes, e.g. `a${string}`: the texts and the types between them.
  Template(Rc<Template>),
  /// The polymorphic receiver of a constructor, constrained by its instance.
  This(usize),
  Union(Rc<[Type]>),
  /// The type `unique symbol`, which has one value.
  Unique(UniqueSymbol),
  Unknown,
  /// A type that a type parameter decides about, e.g. `Readonly<T>`. See `substitution::WaitingType`.
  Waiting(usize),
  /// The type `any` for all type parameters, which tells whether a condition can be true. Each type that is made of it, e.g.
  /// `keyof T`, is the same type again.
  Wildcard,
}

impl Type {
  /// The type without the literals, e.g. for `k += "x"`.
  pub fn base(&self) -> Type {
    match self {
      Self::Literal(_, Origin::Member { owner, .. }) => Self::Enum(*owner),
      Self::Literal(value, _) => value.base().unwrap_or_else(|| self.clone()),
      Self::Deferred(deferred) => deferred.limit.as_ref().map_or_else(|| self.clone(), Self::base),
      Self::Opaque(ty) => ty.base(),
      Self::Template(_) => Self::String,
      Self::Union(types) => Self::union(types.iter().map(|ty| Some(ty.base()))).unwrap_or(Self::Any),
      Self::Unique(_) => Self::Symbol,
      ty => ty.clone(),
    }
  }

  /// The type whose values an opaque or a deferred one has.
  pub fn plain(&self) -> &Type {
    match self {
      Self::Deferred(deferred) if let Some(limit) = &deferred.limit => limit.plain(),
      Self::Opaque(ty) => ty.plain(),
      ty => ty,
    }
  }

  pub fn deferred(limit: Option<Type>, accepted: Option<Vec<Type>>) -> Self {
    Self::Deferred(Deferred { accepted, limit }.into())
  }

  /// Whether TypeScript leaves a condition about the type open.
  pub fn is_deferred(&self) -> bool {
    self.members().iter().any(|ty| match ty {
      Self::Deferred(_) => true,
      Self::Opaque(ty) => ty.is_deferred(),
      _ => false,
    })
  }

  /// The type with the limits of its deferred members.
  pub fn limit(&self) -> Option<Type> {
    Self::union(self.members().iter().map(|ty| match ty {
      Self::Deferred(deferred) => deferred.limit.clone(),
      ty => Some(ty.clone()),
    }))
  }

  pub fn boolean() -> Self {
    Self::Union([true, false].map(|value| Self::fixed(Literal::Boolean(value))).into())
  }

  /// The type of a value that an expression repeats, which a mutable variable keeps.
  pub fn fix(self) -> Self {
    match self {
      Self::Literal(value, origin) => Self::Literal(value, origin.fix()),
      Self::Union(types) => Self::Union(types.iter().cloned().map(Self::fix).collect()),
      ty => ty,
    }
  }

  pub fn fixed(value: Literal) -> Self {
    Self::Literal(value, Origin::Fixed)
  }

  /// The type parameter that a type is, also without `null` and `undefined`, or with the members of an object.
  /// Whether it is `this`, or one of its members is.
  pub fn has_receiver(&self) -> bool {
    self.members().iter().any(|ty| matches!(ty, Self::This(_)))
  }

  pub fn as_parameter(&self) -> Option<&Id> {
    match self {
      Self::Branded(ty, _) | Self::Opaque(ty) => ty.as_parameter(),
      Self::Limited(id, _) | Self::Parameter(id) => Some(id),
      _ => None,
    }
  }

  /// A union whose members are different, such as a part of another union.
  pub fn from_members(mut members: Vec<Type>) -> Type {
    if members.len() == 1 {
      members.remove(0)
    } else {
      Self::Union(members.into())
    }
  }

  pub fn is_never(&self) -> bool {
    self.members().is_empty()
  }

  pub fn is_nullish(&self) -> bool {
    match self {
      Self::Branded(primitive, _) => primitive.is_nullish(),
      Self::Literal(value, _) => value.is_nullish(),
      _ => false,
    }
  }

  /// Whether the only value is `undefined`, which includes `void`.
  pub fn is_undefined(&self) -> bool {
    match self {
      Self::Branded(primitive, _) => primitive.is_undefined(),
      Self::Literal(value, _) => value.is_undefined(),
      _ => false,
    }
  }

  /// Whether only some versions of the library have the key with this type.
  pub fn is_recent(&self) -> bool {
    matches!(self, Self::Literal(_, Origin::Recent))
  }

  /// Whether the type has exactly one value.
  pub fn is_unit(&self) -> bool {
    match self {
      Self::Literal(value, _) => *value != Literal::Void,
      Self::Unique(_) => true,
      _ => false,
    }
  }

  /// Whether no value has both types. Objects can also exclude each other by their properties.
  pub fn is_disjoint(&self, other: &Type) -> bool {
    match (self.plain(), other.plain()) {
      (Self::Branded(primitive, _), ty) | (ty, Self::Branded(primitive, _)) => primitive.is_disjoint(ty),
      (Self::Literal(a, _), Self::Literal(b, _)) if a.is_undefined() && b.is_undefined() => false,
      (a @ Self::Literal(..), b @ Self::Literal(..)) | (a @ Self::Unique(_), b @ Self::Unique(_)) => !a.is_same(b),
      (Self::Unique(_), ty) | (ty, Self::Unique(_)) => Self::Symbol.is_disjoint(ty),
      (Self::Literal(value, _), ty) | (ty, Self::Literal(value, _)) => match ty {
        Self::Function(_) | Self::Global(_) | Self::Library(_) | Self::Method(..) | Self::Object(_) => {
          value.is_nullish() && *value != Literal::Void
        }
        Self::NonPrimitive | Self::Symbol => true,
        Self::BigInt => !matches!(value, Literal::BigInt(_)),
        Self::Number => !value.is_number(),
        Self::String | Self::Template(_) => !value.is_string(),
        _ => false,
      },
      (Self::Enum(_), Self::NonPrimitive) | (Self::NonPrimitive, Self::Enum(_)) => true,
      (a, b) => match (a.primitive_name(), b.primitive_name()) {
        (Some(a), Some(b)) => a != b,
        (Some(_), None) => *b == Self::NonPrimitive,
        (None, Some(_)) => *a == Self::NonPrimitive,
        (None, None) => false,
      },
    }
  }

  /// The name of a primitive type that has many values.
  fn primitive_name(&self) -> Option<&'static str> {
    match self {
      Self::BigInt => Some("bigint"),
      Self::Number => Some("number"),
      Self::String | Self::Template(_) => Some("string"),
      Self::Symbol => Some("symbol"),
      _ => None,
    }
  }

  /// Whether TypeScript calls the type a literal type, which includes enums and unions of single values.
  pub fn is_literal(&self) -> bool {
    let members = self.members();
    !members.is_empty() && members.iter().all(|ty| ty.is_unit() || matches!(ty, Self::Enum(_)))
  }

  /// `any`, which makes everything around it `any`.
  pub fn is_any(&self) -> bool {
    matches!(self, Self::Any | Self::Auto | Self::AutoArray | Self::Wildcard)
  }

  pub fn members(&self) -> &[Type] {
    match self {
      Self::Union(types) => types,
      ty => std::slice::from_ref(ty),
    }
  }

  /// The type without the parts that exclude each other.
  pub fn without_conflicts(self) -> Self {
    let is_conflict = |ty: &Type| matches!(ty, Self::Conflict(_));
    if self.members().iter().any(is_conflict) {
      self.without(is_conflict)
    } else {
      self
    }
  }

  /// The type `never`, an empty union, has no value.
  pub fn never() -> Self {
    Self::Union(Rc::new([]))
  }

  /// The type of an optional property or parameter.
  pub fn optional(ty: Option<Type>) -> Option<Type> {
    Self::union([ty, Some(Self::fixed(Literal::Undefined))])
  }

  /// The type of a string with one value.
  pub fn string(value: impl Into<Atom>) -> Self {
    Self::fixed(Literal::String(value.into()))
  }

  /// Whether both are the same type if the value of an expression counts like a fixed one.
  pub fn is_same(&self, other: &Type) -> bool {
    match (self, other) {
      (Self::Library(a), Self::Library(b)) => a.is_same(b),
      (Self::Literal(a, x), Self::Literal(b, y)) => a == b && x.owner() == y.owner(),
      (Self::Opaque(a), Self::Opaque(b)) => a.is_same(b),
      (Self::Other, Self::Other) => false,
      (Self::Union(a), Self::Union(b)) => a.len() == b.len() && a.iter().all(|ty| other.has(ty)),
      (a, b) => a == b,
    }
  }

  /// Whether a union has this member.
  pub fn has(&self, member: &Type) -> bool {
    self.members().iter().any(|ty| ty.is_same(member))
  }

  pub fn union(types: impl IntoIterator<Item = Option<Type>>) -> Option<Type> {
    let mut union: Vec<Type> = vec![];
    let mut is_known = true;
    for ty in types {
      let Some(ty) = ty else {
        is_known = false;
        continue;
      };
      for ty in ty.members() {
        if ty.is_any() {
          return Some(if *ty == Self::Wildcard {
            Self::Wildcard
          } else {
            Self::Any
          });
        }
        if !is_known || union.len() > MAX_TYPES || union.contains(&Self::Unknown) {
          continue;
        }
        let known = union.iter_mut().find(|known| match (&**known, ty) {
          (Self::BigInt, Self::Literal(Literal::BigInt(_), _))
          | (Self::Number, Self::Literal(Literal::Computed(_) | Literal::Number(_), _))
          | (Self::Other, Self::Other)
          | (Self::String, Self::Literal(Literal::String(_) | Literal::Surrogate(_), _) | Self::Template(_))
          | (Self::Symbol, Self::Unique(_)) => true,
          (known, ty) => known.is_same(ty),
        });
        match (known, ty) {
          // A fixed literal type replaces the same one of an expression.
          (Some(Self::Literal(_, known)), Self::Literal(_, origin))
            if !origin.is_fresh() && *origin != Origin::Recent =>
          {
            *known = *origin
          }
          (Some(_), _) => {}
          (None, _) => {
            match ty {
              Self::BigInt => union.retain(|known| !matches!(known, Self::Literal(Literal::BigInt(_), _))),
              Self::Number => union.retain(|known| !matches!(known, Self::Literal(value, _) if value.is_number())),
              Self::String => union.retain(|known| {
                !matches!(
                  known,
                  Self::Literal(Literal::String(_) | Literal::Surrogate(_), _) | Self::Template(_)
                )
              }),
              Self::Symbol => union.retain(|known| !matches!(known, Self::Unique(_))),
              Self::Unknown => union.clear(),
              _ => {}
            }
            union.push(ty.clone());
          }
        }
      }
    }
    // A template literal type includes the strings that match it.
    let templates: Vec<_> = union.iter().filter_map(Self::as_template).cloned().collect();
    if !templates.is_empty() && union.len() <= MAX_TYPES {
      union.retain(|ty| {
        let Self::Literal(Literal::String(text), _) = ty else {
          return true;
        };
        let text = (vec![text.clone()], vec![]);
        let results = templates.iter().map(|template| is_part_of(&text, template));
        let results: Vec<_> = results.collect();
        is_known &= results.iter().all(Option::is_some);
        !results.contains(&Some(true))
      });
    }
    (is_known && union.len() <= MAX_TYPES).then(|| Self::from_members(union))
  }

  fn as_template(&self) -> Option<&Rc<Template>> {
    match self {
      Self::Template(template) => Some(template),
      _ => None,
    }
  }

  /// The union of the results of an expression, e.g. of `a ? b : c`. A type with something else than its plain values is
  /// a subtype of the plain one.
  pub fn union_of_results(types: impl IntoIterator<Item = Option<Type>>) -> Option<Type> {
    let mut types: Vec<_> = types.into_iter().collect();
    if types.len() == 1 {
      return types.remove(0);
    }
    let ty = Self::union(types)?;
    Some(ty.without(|member| matches!(member, Self::Branded(plain, _) | Self::Opaque(plain) if ty.has(plain))))
  }

  /// The type of a mutable variable with this value.
  pub fn widen(self) -> Type {
    match self {
      Self::Literal(_, origin) if origin.is_fresh() => match &self {
        Self::Literal(value, Origin::Fresh) if value.is_nullish() => self.fix(),
        ty => ty.base(),
      },
      Self::Union(types) => {
        let types = types.iter().map(|ty| Some(ty.clone().widen()));
        Self::union(types).unwrap_or(Self::Other)
      }
      // Only the declaration of the symbol itself has its type.
      Self::Unique(_) => Self::Symbol,
      ty => ty,
    }
  }

  /// The type of the values that are surely falsy, e.g. of `a` as the result of `a && b`.
  pub fn falsy_values(&self) -> Type {
    let members = self.members().iter().filter_map(|ty| match ty {
      Self::BigInt => Some(Self::fixed(Literal::BigInt("0".into()))),
      Self::Literal(value, _) => (value.is_truthy() == Some(false)).then(|| ty.clone()),
      Self::Number => Some(Self::fixed(Literal::number(0.0))),
      Self::String => Some(Self::string("")),
      Self::Unknown => Some(Self::Unknown),
      _ => None,
    });
    Self::from_members(members.collect())
  }

  /// The type without the wrapper that a conditional type adds, see `Opaque`.
  pub fn unchecked(self) -> Type {
    match self {
      Self::Opaque(ty) if ty.is_unit() => (*ty).clone(),
      // The members can become the same.
      Self::Union(types) => {
        let members = types.iter().map(|ty| Some(ty.clone().unchecked()));
        Self::union(members).unwrap_or(Self::Union(types))
      }
      ty => ty,
    }
  }

  /// Leaves out the members that a function selects.
  pub fn without(&self, matches: impl Fn(&Type) -> bool) -> Type {
    let members = self.members().iter().filter(|ty| !matches(ty));
    Self::from_members(members.cloned().collect())
  }

  pub fn without_nullish(&self) -> Type {
    self.without(Self::is_nullish)
  }
}
