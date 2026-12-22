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

//! The global functions of JavaScript whose results can name a member, and
//! the common ones whose results cannot. The result of another function is
//! unknown.

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::declarations::{Kind, Shape, Signature};
use super::expressions::Context;
use super::types::{Literal, Origin, Type};
use crate::symbols::Symbols;

/// A global name that no declaration shadows.
pub(super) fn global(name: &str) -> Option<Type> {
  match name {
    "Array" | "BigInt" | "Boolean" | "Date" | "JSON" | "Map" | "Math" | "Number" | "Object" | "Set" | "String"
    | "Symbol" | "decodeURI" | "decodeURIComponent" | "encodeURI" | "encodeURIComponent" | "globalThis"
    | "isFinite" | "isNaN" | "parseFloat" | "parseInt" | "structuredClone" => Some(Type::Global(name.into())),
    "Infinity" | "NaN" => Some(Type::Number),
    "undefined" => Some(Type::Literal(Literal::Undefined, Origin::Fresh)),
    _ => None,
  }
}

impl<'a> Symbols<'a> {
  /// A member of a global object, e.g. `Object.keys`.
  pub(super) fn global_member(&self, object: &str, name: &Atom) -> Option<Type> {
    match object {
      "Array" | "Date" | "JSON" | "Object" | "String" => Some(Type::Global(format!("{object}.{name}").into())),
      "Math" | "Number" if name.starts_with(|c: char| c.is_ascii_uppercase()) => Some(Type::Number),
      "Math" | "Number" => Some(Type::Global(format!("{object}.{name}").into())),
      "Symbol" => match name.as_str() {
        "for" => Some(Type::Global("Symbol".into())),
        "keyFor" => Some(Type::Other),
        _ => Some(Type::Symbol),
      },
      "globalThis" => global(name),
      _ => None,
    }
  }

  pub(super) fn call_global(
    &mut self,
    block: usize,
    name: &str,
    call: &'a CallExpr,
    context: &Context,
  ) -> Option<Type> {
    let args = call.args.as_slice();
    if args.iter().any(|arg| arg.spread.is_some()) || call.type_args.is_some() {
      return None;
    }
    let first = args.first().map(|arg| &*arg.expr);
    match name {
      "Array.isArray"
      | "Boolean"
      | "Number.isFinite"
      | "Number.isInteger"
      | "Number.isNaN"
      | "Number.isSafeInteger"
      | "Object.hasOwn"
      | "Object.is"
      | "Object.isExtensible"
      | "Object.isFrozen"
      | "Object.isSealed"
      | "isFinite"
      | "isNaN" => Some(Type::boolean()),
      "BigInt" => Some(Type::Other),
      "Date"
      | "JSON.stringify"
      | "String"
      | "String.fromCharCode"
      | "String.fromCodePoint"
      | "decodeURI"
      | "decodeURIComponent"
      | "encodeURI"
      | "encodeURIComponent" => Some(Type::String),
      "Date.UTC" | "Date.now" | "Date.parse" | "Number" | "Number.parseFloat" | "Number.parseInt" | "parseFloat"
      | "parseInt" => Some(Type::Number),
      "JSON.parse" | "Object.create" | "Object.getPrototypeOf" => Some(Type::Any),
      name if name.starts_with("Math.") => Some(Type::Number),
      "Object.getOwnPropertyNames" | "Object.keys" => Some(self.shape(Shape::array(Some(Type::String)))),
      "Array.from" => {
        let mut element = self.element_type(block, first?);
        if let [_, callback, ..] = args {
          element = self.callback_type(block, &callback.expr, &[element, Some(Type::Number)]);
        }
        Some(self.shape(Shape::array(element)))
      }
      "Array.of" => {
        let types: Vec<_> = args.iter().map(|arg| self.expression_type(block, &arg.expr)).collect();
        let element = Type::union(types).map(Type::widen);
        Some(self.shape(Shape::array(element)))
      }
      "Symbol" => Some(Type::Symbol),
      "Object.assign" => {
        let types: Vec<_> = args.iter().map(|arg| self.expression_type(block, &arg.expr)).collect();
        self.intersection(types)
      }
      "Object.entries" | "Object.values" => {
        let ty = self.expression_type(block, first?)?;
        let value = self.values(&ty);
        if name == "Object.values" {
          return Some(self.shape(Shape::array(value)));
        }
        let entry = self.shape(Shape::tuple([Some(Type::String), value]));
        Some(self.shape(Shape::array(Some(entry))))
      }
      "Object.freeze" if args.len() == 1 => {
        let context = Context {
          is_frozen: true,
          ..context.clone()
        };
        let ty = self.expression(block, first?, &context)?;
        // `Readonly` of several arrays is no array.
        let parts = match &ty {
          Type::Object(scope) => self.parts(*scope),
          _ => vec![],
        };
        let is_list = |scope: &usize| matches!(self.inference.shapes.get(scope), Some(shape) if shape.is_list());
        (parts.len() < 2 || !parts.iter().any(is_list)).then_some(ty)
      }
      "Object.defineProperties"
      | "Object.defineProperty"
      | "Object.preventExtensions"
      | "Object.seal"
      | "structuredClone" => self.expression_type(block, first?),
      _ => None,
    }
  }

  /// The type of all properties of an object.
  fn values(&mut self, ty: &Type) -> Option<Type> {
    let Type::Object(scope) = ty.plain() else {
      return None;
    };
    self.read_computed(*scope);
    let shape = self.inference.shapes.get(scope)?;
    if shape.element.is_some() || shape.kind == Kind::Tuple {
      return self.element(ty);
    }
    if shape.kind != Kind::Object || shape.is_open || !shape.bases.is_empty() || shape.names.is_empty() {
      return None;
    }
    let names: Vec<_> = shape.names.keys().cloned().collect();
    let types: Vec<_> = names.iter().map(|name| self.property(*scope, name)).collect();
    Type::union(types)
  }

  /// A call of a method of an array, a tuple, a map or a set.
  pub(super) fn call_method(&mut self, block: usize, list: usize, name: &str, call: &'a CallExpr) -> Option<Type> {
    let args = call.args.as_slice();
    if args.iter().any(|arg| arg.spread.is_some()) && !matches!(name, "add" | "concat" | "push" | "unshift") {
      return None;
    }
    let ty = Type::Object(list);
    let kind = self.inference.shapes.get(&list)?.kind;
    if let Some(ty) = self.call_collection(kind, &ty, name) {
      return ty;
    }
    let first = args.first().map(|arg| &*arg.expr);
    // The type argument of a generic method, such as the element of `map<"x">()`.
    let type_arg = call.type_args.as_ref().and_then(|args| args.params.first());
    let type_arg = type_arg.map(|ty| self.type_of(block, ty));
    match name {
      "at" | "pop" | "shift" => Type::optional(self.element(&ty)),
      "concat" | "copyWithin" | "fill" | "reverse" | "slice" | "sort" | "splice" | "toReversed" | "toSorted"
      | "toSpliced" | "with" => {
        let element = self.element(&ty);
        Some(self.shape(Shape::array(element)))
      }
      "entries" => {
        let element = self.element(&ty);
        let entry = self.shape(Shape::tuple([Some(Type::Number), element]));
        Some(self.shape(Shape::iterable(Some(entry))))
      }
      "every" | "includes" | "some" => Some(Type::boolean()),
      "filter" | "find" | "findLast" => {
        // A callback can select some values, e.g. `x => x === "x"`.
        let element = self.element(&ty);
        let element = match type_arg {
          Some(ty) => ty,
          None => self.selected_type(block, first?, element),
        };
        if name == "filter" {
          Some(self.shape(Shape::array(element)))
        } else {
          Type::optional(element)
        }
      }
      "findIndex" | "findLastIndex" | "indexOf" | "lastIndexOf" | "push" | "unshift" => Some(Type::Number),
      "flat" => match first {
        None | Some(Expr::Lit(Lit::Num(Number { value: 1.0, .. }))) => {
          let element = self.element(&ty)?;
          let element = self.flat_type(&element);
          Some(self.shape(Shape::array(element)))
        }
        _ => None,
      },
      "forEach" => Some(Type::Other),
      "join" | "toLocaleString" | "toString" => Some(Type::String),
      "keys" => Some(self.shape(Shape::iterable(Some(Type::Number)))),
      "flatMap" | "map" => {
        let element = match type_arg {
          Some(ty) => ty,
          None => {
            let element = self.element(&ty);
            let result = self.callback_type(block, first?, &[element, Some(Type::Number)]);
            if name == "flatMap" {
              result.and_then(|ty| self.flat_type(&ty))
            } else {
              result
            }
          }
        };
        Some(self.shape(Shape::array(element)))
      }
      "reduce" | "reduceRight" => match (type_arg, args) {
        (Some(ty), _) => ty,
        (None, [_]) => self.element(&ty),
        (None, [callback, initial]) => {
          let element = self.element(&ty)?;
          self.reduced_type(block, &callback.expr, &initial.expr, element)
        }
        _ => None,
      },
      "values" => {
        let element = self.element(&ty);
        Some(self.shape(Shape::iterable(element)))
      }
      _ => None,
    }
  }

  /// A call of a method of a map or a set. The outer option is none for another object.
  fn call_collection(&mut self, kind: Kind, ty: &Type, name: &str) -> Option<Option<Type>> {
    let entry = self.element(ty);
    let part = |symbols: &mut Self, index: &str| match (kind, &entry) {
      (Kind::Map, Some(entry)) => symbols.member(entry, &index.into()),
      (Kind::Map, None) => None,
      _ => entry.clone(),
    };
    if !matches!(kind, Kind::Map | Kind::Set) {
      return None;
    }
    Some(match name {
      "add" | "set" => Some(ty.clone()),
      "delete" | "has" => Some(Type::boolean()),
      "entries" => {
        let entry = [part(self, "0"), part(self, "1")];
        let entry = self.shape(Shape::tuple(entry));
        Some(self.shape(Shape::iterable(Some(entry))))
      }
      "get" => Type::optional(part(self, "1")),
      "keys" | "values" => {
        let element = part(self, if name == "keys" { "0" } else { "1" });
        Some(self.shape(Shape::iterable(element)))
      }
      _ => Some(Type::Other),
    })
  }

  /// The type that a callback returns for arguments of these types.
  fn callback_type(&mut self, block: usize, callback: &'a Expr, args: &[Option<Type>]) -> Option<Type> {
    let Type::Function(function) = self.expression_type(block, callback)? else {
      return None;
    };
    if self.inference.functions[function].type_params.is_some() {
      return None;
    }
    self.give_arguments(function, args);
    self.return_type(function).map(Type::unchecked)
  }

  /// The elements of the arrays in a type, and the other values themselves.
  fn flat_type(&mut self, ty: &Type) -> Option<Type> {
    let types: Vec<_> = ty
      .members()
      .iter()
      .map(|ty| match ty.plain() {
        Type::Object(scope) => {
          let kind = self.inference.shapes.get(scope)?.kind;
          match kind {
            Kind::Array | Kind::Tuple => self.element(ty),
            Kind::Object => Some(ty.clone()),
            _ => None,
          }
        }
        Type::Opaque(_) | Type::Other | Type::Parameter(_) | Type::Unknown => None,
        _ => Some(ty.clone()),
      })
      .collect();
    Type::union(types)
  }

  /// The result of `list.reduce(callback, initial)`. It is the type of the elements if the callback returns one and the
  /// initial value is one, or else the one of the initial value.
  fn reduced_type(&mut self, block: usize, callback: &'a Expr, initial: &'a Expr, element: Type) -> Option<Type> {
    let initial = self.initializer(block, initial, Some(Some(element.clone())), false)?;
    if self.is_assignable(&initial, &element)? {
      let args = [Some(element.clone()), Some(element.clone()), Some(Type::Number)];
      let result = self.callback_type(block, callback, &args)?;
      return self.is_assignable(&result, &element)?.then_some(element);
    }
    // TypeScript fixes the type before it reads a callback whose parameters have no types.
    let is_contextual = match callback.unwrap_parens() {
      Expr::Arrow(arrow) => arrow
        .params
        .first()
        .is_some_and(|pat| super::pattern_annotation(pat).is_none()),
      _ => false,
    };
    is_contextual.then(|| initial.widen())
  }

  /// The type of the elements for which a callback returns a truthy value.
  fn selected_type(&mut self, block: usize, callback: &'a Expr, element: Option<Type>) -> Option<Type> {
    let function = match self.expression_type(block, callback)? {
      Type::Function(function) => function,
      // Such a function is no type guard, e.g. `Boolean`.
      Type::Global(_) => return element,
      _ => return None,
    };
    self.give_arguments(function, &[element.clone(), Some(Type::Number)]);
    let (_, selected) = self.tested_parameter(function, 0)?;
    match (selected, &element) {
      (Some(selected), Some(_)) => self.narrow_to(element, selected, true),
      // Values of an unknown type can only be equal to a single literal.
      (Some(selected), None) => Some(selected).filter(Type::is_unit),
      (None, _) => element,
    }
  }

  pub(super) fn map_type(&mut self, key: Option<Type>, value: Option<Type>) -> Type {
    let entry = self.shape(Shape::tuple([key, value]));
    self.shape(Shape {
      kind: Kind::Map,
      ..Shape::iterable(Some(entry))
    })
  }

  pub(super) fn new_global(
    &mut self,
    block: usize,
    name: &str,
    args: &'a [ExprOrSpread],
    type_args: Option<&'a TsTypeParamInstantiation>,
  ) -> Option<Type> {
    let types = type_args.map(|args| args.params.iter().map(|ty| self.type_of(block, ty)).collect::<Vec<_>>());
    match (name, types.as_deref(), args) {
      ("Array", Some([element]), _) => Some(self.shape(Shape::array(element.clone()))),
      ("Map", Some([key, value]), _) => Some(self.map_type(key.clone(), value.clone())),
      ("Map", None, [ExprOrSpread { spread: None, expr }]) => {
        let context = Context {
          is_tuple: true,
          ..Default::default()
        };
        let entries = self.expression(block, expr, &context)?;
        let entry = self.element(&entries)?;
        let [key, value] = ["0", "1"].map(|index| {
          let ty = self.member(&entry, &index.into())?.widen();
          has_one_base(&ty).then_some(ty)
        });
        Some(self.map_type(key, value))
      }
      ("Set", Some([element]), _) => Some(self.shape(Shape::set(element.clone()))),
      ("Set", None, [ExprOrSpread { spread: None, expr }]) => {
        let element = self.element_type(block, expr);
        Some(self.shape(Shape::set(element)))
      }
      _ => None,
    }
  }

  /// A member of a string or a number.
  pub(super) fn primitive_member(&mut self, base: &Type, name: &str) -> Type {
    if name == "length" && *base == Type::String {
      return Type::Number;
    }
    let result = match name {
      "split" => self.shape(Shape::array(Some(Type::String))),
      "valueOf" => base.clone(),
      name => match primitive_method(name) {
        Some(result) => result,
        None => return Type::Other,
      },
    };
    Type::Function(self.inference.add_signature(Signature {
      block: 0,
      annotation: None,
      body: None,
      params: vec![],
      type_params: None,
      result: Some(Some(result)),
    }))
  }
}

/// Whether all members of a union are of one kind. The other ones do not combine to the type of a type parameter.
pub(super) fn has_one_base(ty: &Type) -> bool {
  let mut bases = ty.members().iter().map(Type::base);
  let first = bases.next();
  bases.all(|base| Some(base) == first)
}

/// Whether a string or a number has a member with this name.
pub(super) fn is_primitive_member(name: &str) -> bool {
  matches!(name, "constructor" | "length" | "split" | "valueOf") || primitive_method(name).is_some()
}

/// The result of a method of strings or numbers.
fn primitive_method(name: &str) -> Option<Type> {
  Some(match name {
    "anchor" | "big" | "blink" | "bold" | "charAt" | "concat" | "fixed" | "fontcolor" | "fontsize" | "italics"
    | "link" | "normalize" | "padEnd" | "padStart" | "repeat" | "replace" | "replaceAll" | "slice" | "small"
    | "strike" | "sub" | "substr" | "substring" | "sup" | "toExponential" | "toFixed" | "toLocaleLowerCase"
    | "toLocaleString" | "toLocaleUpperCase" | "toLowerCase" | "toPrecision" | "toString" | "toUpperCase"
    | "toWellFormed" | "trim" | "trimEnd" | "trimLeft" | "trimRight" | "trimStart" => Type::String,
    "at" => Type::optional(Some(Type::String))?,
    "charCodeAt" | "indexOf" | "lastIndexOf" | "localeCompare" | "search" => Type::Number,
    "codePointAt" => Type::optional(Some(Type::Number))?,
    "endsWith" | "includes" | "isWellFormed" | "startsWith" => Type::boolean(),
    "match" | "matchAll" => Type::Other,
    _ => return None,
  })
}

/// Whether each function has a member with this name.
pub(super) fn is_function_member(name: &str) -> bool {
  matches!(
    name,
    "apply"
      | "arguments"
      | "bind"
      | "call"
      | "caller"
      | "constructor"
      | "hasOwnProperty"
      | "isPrototypeOf"
      | "length"
      | "name"
      | "propertyIsEnumerable"
      | "prototype"
      | "toLocaleString"
      | "toString"
      | "valueOf"
  )
}

/// Whether an array, a map or a set has a method with this name.
pub(super) fn is_method(kind: Kind, name: &str) -> bool {
  match kind {
    Kind::Array | Kind::Tuple => is_list_method(name),
    Kind::Map => matches!(
      name,
      "clear" | "delete" | "entries" | "forEach" | "get" | "has" | "keys" | "set" | "values"
    ),
    Kind::Set => matches!(
      name,
      "add" | "clear" | "delete" | "entries" | "forEach" | "has" | "keys" | "values"
    ),
    _ => false,
  }
}

/// Whether a method changes an array, so that `readonly` arrays do not have it.
pub(super) fn is_mutating(name: &str) -> bool {
  matches!(
    name,
    "copyWithin" | "fill" | "pop" | "push" | "reverse" | "shift" | "sort" | "splice" | "unshift"
  )
}

fn is_list_method(name: &str) -> bool {
  matches!(
    name,
    "at"
      | "concat"
      | "copyWithin"
      | "entries"
      | "every"
      | "fill"
      | "filter"
      | "find"
      | "findIndex"
      | "findLast"
      | "findLastIndex"
      | "flat"
      | "flatMap"
      | "forEach"
      | "includes"
      | "indexOf"
      | "join"
      | "keys"
      | "lastIndexOf"
      | "map"
      | "pop"
      | "push"
      | "reduce"
      | "reduceRight"
      | "reverse"
      | "shift"
      | "slice"
      | "some"
      | "sort"
      | "splice"
      | "toLocaleString"
      | "toReversed"
      | "toSorted"
      | "toSpliced"
      | "toString"
      | "unshift"
      | "values"
      | "with"
  )
}
