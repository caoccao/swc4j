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

use super::annotations::set_shape;
use super::declarations::{Field, Kind, Shape};
use super::expressions::Context;
use super::types::{Literal, Origin, Type};
use crate::symbols::Symbols;

/// A global name that no declaration shadows.
pub(super) fn global(name: &str) -> Option<Type> {
  match name {
    "Array" | "BigInt" | "Boolean" | "Date" | "JSON" | "Math" | "Number" | "Object" | "ReadonlySet" | "Set"
    | "String" | "Symbol" | "decodeURI" | "decodeURIComponent" | "encodeURI" | "encodeURIComponent" | "globalThis"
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
      "Array.from" if args.len() == 1 => {
        let element = self.element_type(block, first?);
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
        let names = [Some(Type::String), value].into_iter().enumerate();
        let entry = self.shape(Shape {
          kind: Kind::Tuple,
          names: names
            .map(|(index, ty)| (index.to_string().into(), Field::Known(ty)))
            .collect(),
          ..Default::default()
        });
        Some(self.shape(Shape::array(Some(entry))))
      }
      "Object.freeze" if args.len() == 1 => {
        let context = Context {
          is_frozen: true,
          ..context.clone()
        };
        self.expression(block, first?, &context)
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
    let Type::Object(scope) = ty else { return None };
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

  /// A call of a method of an array or a tuple.
  pub(super) fn call_method(
    &mut self,
    block: usize,
    list: usize,
    name: &str,
    args: &'a [ExprOrSpread],
  ) -> Option<Type> {
    let ty = Type::Object(list);
    match name {
      "at" | "pop" | "shift" => Type::optional(self.element(&ty)),
      "concat" | "copyWithin" | "fill" | "reverse" | "slice" | "sort" | "splice" | "toReversed" | "toSorted"
      | "toSpliced" | "with" => {
        let element = self.element(&ty);
        Some(self.shape(Shape::array(element)))
      }
      "every" | "includes" | "some" => Some(Type::boolean()),
      "filter" | "find" | "findLast" => {
        // A callback can select some members of a union, e.g. `x => x === "x"`.
        let mut element = self.element(&ty);
        if element.as_ref().is_some_and(|ty| ty.members().len() > 1) {
          element = self.selected_type(block, args, element);
        }
        if name == "filter" {
          Some(self.shape(Shape::array(element)))
        } else {
          Type::optional(element)
        }
      }
      "findIndex" | "findLastIndex" | "indexOf" | "lastIndexOf" | "push" | "unshift" => Some(Type::Number),
      "forEach" => Some(Type::Other),
      "join" | "toLocaleString" | "toString" => Some(Type::String),
      "map" => {
        let [ExprOrSpread { spread: None, expr }] = args else {
          return None;
        };
        let element = match self.expression_type(block, expr)? {
          Type::Function(function) if self.inference.functions[function].type_params.is_none() => {
            let element = self.element(&ty);
            self.give_arguments(function, &[element, Some(Type::Number)]);
            self.return_type(function)
          }
          _ => None,
        };
        Some(self.shape(Shape::array(element)))
      }
      _ => None,
    }
  }

  /// The type of the elements for which a callback returns a truthy value.
  fn selected_type(&mut self, block: usize, args: &'a [ExprOrSpread], element: Option<Type>) -> Option<Type> {
    let ExprOrSpread { spread: None, expr } = args.first()? else {
      return None;
    };
    let Type::Function(function) = self.expression_type(block, expr)? else {
      return None;
    };
    self.give_arguments(function, &[element.clone(), Some(Type::Number)]);
    let (_, selected) = self.tested_parameter(function, 0)?;
    selected.or(element)
  }

  pub(super) fn new_global(&mut self, block: usize, name: &str, args: &'a [ExprOrSpread]) -> Option<Type> {
    match (name, args) {
      ("Set", [ExprOrSpread { spread: None, expr }]) => {
        let element = self.element_type(block, expr);
        Some(self.shape(set_shape(element)))
      }
      _ => None,
    }
  }
}

/// Whether a string or a number has a member with this name.
pub(super) fn is_primitive_member(name: &str) -> bool {
  matches!(
    name,
    "anchor"
      | "at"
      | "big"
      | "blink"
      | "bold"
      | "charAt"
      | "charCodeAt"
      | "codePointAt"
      | "concat"
      | "constructor"
      | "endsWith"
      | "fixed"
      | "fontcolor"
      | "fontsize"
      | "includes"
      | "indexOf"
      | "isWellFormed"
      | "italics"
      | "lastIndexOf"
      | "length"
      | "link"
      | "localeCompare"
      | "match"
      | "matchAll"
      | "normalize"
      | "padEnd"
      | "padStart"
      | "repeat"
      | "replace"
      | "replaceAll"
      | "search"
      | "slice"
      | "small"
      | "split"
      | "startsWith"
      | "strike"
      | "sub"
      | "substr"
      | "substring"
      | "sup"
      | "toExponential"
      | "toFixed"
      | "toLocaleLowerCase"
      | "toLocaleString"
      | "toLocaleUpperCase"
      | "toLowerCase"
      | "toPrecision"
      | "toString"
      | "toUpperCase"
      | "toWellFormed"
      | "trim"
      | "trimEnd"
      | "trimLeft"
      | "trimRight"
      | "trimStart"
      | "valueOf"
  )
}

/// Whether an array has a method with this name.
pub(super) fn is_list_method(name: &str) -> bool {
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
