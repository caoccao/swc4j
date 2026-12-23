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

//! The types that can name a member, and what TypeScript does with them
//! without looking at a declaration.

use std::hash::{Hash, Hasher};
use std::rc::Rc;

use swc_atoms::Atom;
use swc_ecma_ast::Id;
use swc_ecma_utils::number::ToJsString;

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
  Null,
  Number(Number),
  String(Atom),
  Undefined,
  /// The type `void`, whose value is `undefined` for all that TypeScript knows.
  Void,
}

impl Literal {
  /// The type of all values of the same kind. Null and undefined have none.
  fn base(&self) -> Option<Type> {
    match self {
      Self::BigInt(_) => Some(Type::Other),
      Self::Boolean(_) => Some(Type::boolean()),
      Self::Null | Self::Undefined | Self::Void => None,
      Self::Number(_) => Some(Type::Number),
      Self::String(_) => Some(Type::String),
    }
  }

  pub fn is_nullish(&self) -> bool {
    matches!(self, Self::Null | Self::Undefined | Self::Void)
  }

  /// Whether two literal types can have the same value.
  pub fn is_comparable(&self, other: &Literal) -> bool {
    self == other || self.is_undefined() && other.is_undefined()
  }

  fn is_undefined(&self) -> bool {
    matches!(self, Self::Undefined | Self::Void)
  }

  pub fn is_truthy(&self) -> bool {
    match self {
      Self::BigInt(value) => value != "0",
      Self::Boolean(value) => *value,
      Self::Null | Self::Undefined | Self::Void => false,
      Self::Number(value) => value.0 != 0.0 && !value.0.is_nan(),
      Self::String(value) => !value.is_empty(),
    }
  }

  /// The property that a string or a number names.
  pub fn name(&self) -> Option<Atom> {
    match self {
      Self::Number(value) => Some(value.0.to_js_string().into()),
      Self::String(value) => Some(value.clone()),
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
      Self::Null => Some("null".into()),
      Self::Undefined => Some("undefined".into()),
      Self::Void => None,
      _ => self.name(),
    }
  }

  /// The result of `typeof`.
  pub fn type_name(&self) -> &'static str {
    match self {
      Self::BigInt(_) => "bigint",
      Self::Boolean(_) => "boolean",
      Self::Null => "object",
      Self::Number(_) => "number",
      Self::String(_) => "string",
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
}

impl Origin {
  fn fix(self) -> Self {
    match self {
      Self::Fixed | Self::Fresh => Self::Fixed,
      Self::Member { owner, .. } => Self::Member { owner, fresh: false },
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

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Type {
  Any,
  /// A variable without a type. Its type follows from the assignments.
  Auto,
  /// A primitive type with the members of an object, e.g. `string & { a: 1 }` or `void & {}`. It names nothing.
  Branded(Rc<Type>, usize),
  /// All members of an enum.
  Enum(usize),
  /// An index of a signature.
  Function(usize),
  /// A global object or function, e.g. `Object.keys`.
  Global(Atom),
  Literal(Literal, Origin),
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
  /// Any other type. No value of it names a member.
  Other,
  /// The type parameter of a function whose body is read.
  Parameter(Id),
  String,
  Symbol,
  Union(Rc<[Type]>),
  /// The type `unique symbol`, which has one value.
  Unique(UniqueSymbol),
  Unknown,
}

impl Type {
  /// The type without the literals, e.g. for `k += "x"`.
  pub fn base(&self) -> Type {
    match self {
      Self::Literal(_, Origin::Member { owner, .. }) => Self::Enum(*owner),
      Self::Literal(value, _) => value.base().unwrap_or_else(|| self.clone()),
      Self::Opaque(ty) => ty.base(),
      Self::Union(types) => Self::union(types.iter().map(|ty| Some(ty.base()))).unwrap_or(Self::Any),
      Self::Unique(_) => Self::Symbol,
      ty => ty.clone(),
    }
  }

  /// The type whose values an opaque one has.
  pub fn plain(&self) -> &Type {
    match self {
      Self::Opaque(ty) => ty.plain(),
      ty => ty,
    }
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

  /// Whether all values are truthy or all are falsy.
  fn is_truthy(&self) -> Option<bool> {
    match self.plain() {
      Self::Branded(primitive, _) => primitive.is_truthy(),
      Self::Function(_)
      | Self::Global(_)
      | Self::Method(..)
      | Self::NonPrimitive
      | Self::Object(_)
      | Self::Symbol
      | Self::Unique(_) => Some(true),
      Self::Literal(value, _) => Some(value.is_truthy()),
      _ => None,
    }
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
        Self::Function(_) | Self::Global(_) | Self::Method(..) | Self::Object(_) => {
          value.is_nullish() && *value != Literal::Void
        }
        Self::NonPrimitive | Self::Symbol => true,
        Self::Number => !matches!(value, Literal::Number(_)),
        Self::String => !matches!(value, Literal::String(_)),
        _ => false,
      },
      (Self::Enum(_) | Self::Number | Self::String | Self::Symbol, Self::NonPrimitive)
      | (Self::NonPrimitive, Self::Enum(_) | Self::Number | Self::String | Self::Symbol) => true,
      (a @ (Self::Number | Self::String | Self::Symbol), b @ (Self::Number | Self::String | Self::Symbol)) => a != b,
      _ => false,
    }
  }

  /// Whether TypeScript calls the type a literal type, which includes enums and unions of single values.
  pub fn is_literal(&self) -> bool {
    let members = self.members();
    !members.is_empty() && members.iter().all(|ty| ty.is_unit() || matches!(ty, Self::Enum(_)))
  }

  /// `any`, which makes everything around it `any`.
  pub fn is_any(&self) -> bool {
    matches!(self, Self::Any | Self::Auto)
  }

  pub fn members(&self) -> &[Type] {
    match self {
      Self::Union(types) => types,
      ty => std::slice::from_ref(ty),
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
      (Self::Literal(a, x), Self::Literal(b, y)) => a == b && x.owner() == y.owner(),
      (Self::Opaque(a), Self::Opaque(b)) => a.is_same(b),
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
          return Some(Self::Any);
        }
        if !is_known || union.len() > MAX_TYPES || union.contains(&Self::Unknown) {
          continue;
        }
        let known = union.iter_mut().find(|known| match (&**known, ty) {
          (Self::String, Self::Literal(Literal::String(_), _))
          | (Self::Number, Self::Literal(Literal::Number(_), _))
          | (Self::Symbol, Self::Unique(_)) => true,
          (known, ty) => known.is_same(ty),
        });
        match (known, ty) {
          // A fixed literal type replaces the same one of an expression.
          (Some(Self::Literal(_, known)), Self::Literal(_, origin)) if !origin.is_fresh() => *known = *origin,
          (Some(_), _) => {}
          (None, _) => {
            match ty {
              Self::String => union.retain(|known| !matches!(known, Self::Literal(Literal::String(_), _))),
              Self::Number => union.retain(|known| !matches!(known, Self::Literal(Literal::Number(_), _))),
              Self::Symbol => union.retain(|known| !matches!(known, Self::Unique(_))),
              Self::Unknown => union.clear(),
              _ => {}
            }
            union.push(ty.clone());
          }
        }
      }
    }
    (is_known && union.len() <= MAX_TYPES).then(|| Self::from_members(union))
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

  /// The members of the type that can be truthy or falsy.
  pub fn with_truthiness(&self, truthy: bool) -> Type {
    self.without(|ty| ty.is_truthy() == Some(!truthy))
  }

  /// The type of the falsy values, e.g. of `a` as the result of `a && b`.
  pub fn falsy_values(&self) -> Type {
    let members = self.with_truthiness(false).without(|ty| matches!(ty, Self::Opaque(_)));
    let members = members.members().iter().map(|ty| match ty {
      Self::Number => Self::fixed(Literal::number(0.0)),
      Self::String => Self::string(""),
      ty => ty.clone(),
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
