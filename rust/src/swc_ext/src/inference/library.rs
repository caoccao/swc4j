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

use super::calls::CallSite;
use super::contexts::Call;
use super::declarations::{Base, Field, KeyKind, Kind, MappedKeys, Property, Shape};
use super::expressions::Context;
use super::library_types::global;
use super::lists::Tail;
use super::signatures::SignatureKind;
use super::types::{Literal, Type, UniqueSymbol, is_numeric, is_symbol_name};
use crate::symbols::Symbols;

impl<'a> Symbols<'a> {
  /// A member of a global object, e.g. `Object.keys`.
  pub(super) fn global_member(&mut self, object: &str, name: &Atom) -> Option<Type> {
    if object == "globalThis" {
      return global(name).or_else(|| {
        let scope = self.inference.global_scope?;
        self.property(scope, name)
      });
    }
    if object == "Symbol"
      && matches!(
        name.as_str(),
        "asyncDispose"
          | "asyncIterator"
          | "dispose"
          | "hasInstance"
          | "isConcatSpreadable"
          | "iterator"
          | "match"
          | "matchAll"
          | "metadata"
          | "replace"
          | "search"
          | "species"
          | "split"
          | "toPrimitive"
          | "toStringTag"
          | "unscopables"
      )
    {
      return Some(Type::Unique(UniqueSymbol::WellKnown(name.clone())));
    }
    let ty = match self.declared_global(object)? {
      Type::Library(library) => {
        let scope = self.library_object(&library)?;
        match self.find_property(scope, name) {
          Property::Known(ty) => ty,
          _ => return None,
        }
      }
      ty => return self.member(&ty, name),
    };
    // A method keeps its name, because the result of a call can depend on the arguments.
    let is_function = !is_object_member(name)
      && !is_function_member(name)
      && self
        .signatures_of(&ty, SignatureKind::Call)
        .is_some_and(|signatures| !signatures.is_empty());
    Some(if is_function {
      Type::Global(format!("{object}.{name}").into())
    } else {
      ty
    })
  }

  /// The result of a global function if it does not depend on the arguments.
  pub(super) fn global_result(&mut self, name: &str) -> Option<Type> {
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
      | "Reflect.defineProperty"
      | "Reflect.deleteProperty"
      | "Reflect.has"
      | "Reflect.isExtensible"
      | "Reflect.preventExtensions"
      | "Reflect.set"
      | "Reflect.setPrototypeOf"
      | "isFinite"
      | "isNaN" => Some(Type::boolean()),
      "Object.getOwnPropertyDescriptor" => Type::optional(self.library_type(&"PropertyDescriptor".into(), &[])),
      "BigInt" => Some(Type::BigInt),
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
      "Reflect.ownKeys" => {
        let key = Type::union([Some(Type::String), Some(Type::Symbol)]);
        Some(self.shape(Shape::array(key)))
      }
      "Symbol" | "Symbol.for" => Some(Type::Symbol),
      "Symbol.keyFor" => Type::optional(Some(Type::String)),
      _ => None,
    }
  }

  pub(super) fn call_global(&mut self, block: usize, name: &str, call: Call<'a>, context: &Context) -> Option<Type> {
    let args = call.args;
    if name == "Array"
      || name.starts_with("Intl.") && super::library_declarations::is_declared(&format!("{name}Constructor"))
    {
      return self.new_global(block, name, args, call.type_args, context);
    }
    if args.iter().any(|arg| arg.spread.is_some()) {
      return None;
    }
    if name == "Promise.resolve" {
      let value = match (call.type_args, args) {
        (Some(types), _) => self.type_of(block, types.params.first()?),
        (None, []) => Some(Type::fixed(Literal::Void)),
        (None, [arg]) => match self
          .expected_arguments_of(context, &["Promise", "PromiseLike"])
          .as_deref()
        {
          // The place for the promise can keep a literal type.
          Some([Some(expected)]) => {
            let expected = expected.clone();
            let ty = self.initializer(block, &arg.expr, Some(Some(expected.clone())));
            ty.map(|ty| {
              if self.is_literal_of(&ty, &expected) {
                ty.fix()
              } else {
                ty.widen()
              }
            })
          }
          _ => self.expression_type(block, &arg.expr).map(Type::widen),
        },
        _ => return None,
      };
      let value = value.and_then(|ty| self.awaited_type(&ty));
      return self.library_type(&"Promise".into(), &[value]);
    }
    if let Some(type_args) = call.type_args {
      return match (name, type_args.params.as_slice()) {
        ("Array.from" | "Array.of" | "Object.values", [element]) | ("Array.from", [_, element]) => {
          let element = self.type_of(block, element);
          Some(self.shape(Shape::array(element)))
        }
        _ => None,
      };
    }
    if let Some(result) = self.global_result(name) {
      return Some(result);
    }
    let first = args.first().map(|arg| &*arg.expr);
    match name {
      "Array.from" => {
        let mut element = self.element_type(block, first?, false);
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
        if parts.len() > 1 && parts.iter().any(is_list) {
          return None;
        }
        self.with_mutability(ty, false)
      }
      "Object.defineProperties"
      | "Object.defineProperty"
      | "Object.preventExtensions"
      | "Object.seal"
      | "structuredClone" => self.expression_type(block, first?),
      "Reflect.get" => {
        let object = self.expression_type(block, first?)?;
        let key = self.expression_type(block, &args.get(1)?.expr)?;
        let mut types = vec![];
        for key in self.expand(&key) {
          types.push(self.reflected_type(&object, &key));
        }
        Type::union(types)
      }
      _ => None,
    }
  }

  /// `Reflect.get()` has the type of the property, or `any` if `keyof` the object does not have the type of the key.
  fn reflected_type(&mut self, object: &Type, key: &Type) -> Option<Type> {
    match (object.plain(), key) {
      (Type::Any, _) => Some(Type::Any),
      (Type::Object(scope), Type::Literal(key, _)) => {
        let name = key.name()?;
        let ty = match self.find_property(*scope, &name) {
          Property::Known(ty) => ty,
          Property::Missing => return Some(Type::Any),
          Property::Unknown => return None,
        };
        match self.has_key(*scope, &name, matches!(key, Literal::Number(_)))? {
          true => Some(ty),
          false => Some(Type::Any),
        }
      }
      (Type::Object(scope), Type::Number | Type::String) => {
        let shape = self.inference.shapes.get(scope)?;
        let is_closed =
          shape.kind == Kind::Object && !shape.is_open && shape.indexes.is_empty() && shape.bases.is_empty();
        is_closed.then_some(Type::Any)
      }
      _ => None,
    }
  }

  /// Whether `keyof` an object with a property has the number or the string that names it.
  fn has_key(&mut self, scope: usize, name: &Atom, is_number: bool) -> Option<bool> {
    let is_index = is_numeric(name);
    let mut declared = None;
    for scope in self.lineage(scope) {
      let shape = self.inference.shapes.get(&scope)?;
      match shape.kind {
        Kind::Array if is_index => return Some(is_number),
        Kind::Intersection if is_index => return None,
        Kind::Tuple if is_index => return Some(is_number || shape.names.contains_key(name)),
        _ => {}
      }
      if let Some(MappedKeys::Known(keys)) = &shape.mapped {
        let key = if is_number { Type::Number } else { Type::String };
        let is_named = |ty: &Type| match ty {
          Type::Literal(value, _) => value.is_number() == is_number && value.name().as_ref() == Some(name),
          ty => *ty == key,
        };
        if keys.members().iter().any(is_named) {
          return Some(true);
        }
        declared = declared.or(Some(false));
        continue;
      }
      if declared.is_none() && shape.names.contains_key(name) {
        declared = Some(match shape.key_kinds.get(name) {
          Some(KeyKind::Both) => true,
          Some(KeyKind::Number) => is_number,
          Some(KeyKind::Member { is_number: true, .. }) => is_number,
          Some(KeyKind::Member { .. } | KeyKind::Unclear) => return None,
          None => !is_number,
        });
      }
      self.read_indexes(scope);
      let indexes = self.inference.shapes.get(&scope)?.indexes.clone();
      if !indexes.others.is_empty() {
        return None;
      }
      if indexes.strings.is_some() || is_number && indexes.numbers.is_some() || declared == Some(true) {
        return Some(true);
      }
      if !indexes.is_empty() {
        declared = Some(false);
      }
    }
    // Other names, e.g. the ones of an enum, are strings.
    Some(declared.unwrap_or(!is_number))
  }

  /// The type of all properties of an object. The ones of an interface or a class only count if it has an index signature,
  /// because another object of the type can have more of them.
  fn values(&mut self, ty: &Type) -> Option<Type> {
    let scope = match ty.plain() {
      Type::Literal(Literal::String(_), _) | Type::String | Type::Template(_) => return Some(Type::String),
      Type::Any
      | Type::BigInt
      | Type::Function(_)
      | Type::Literal(..)
      | Type::NonPrimitive
      | Type::Number
      | Type::Symbol
      | Type::Unique(_) => {
        return (!ty.is_nullish()).then_some(Type::Any);
      }
      Type::Object(scope) => *scope,
      _ => return None,
    };
    self.read_computed(scope);
    self.read_enum(scope);
    let is_enum = self.inference.is_enum(scope);
    let is_class = self.inference.instances.contains_key(&scope);
    let is_interface = self.inference.interfaces.contains_key(&scope);
    let shape = self.inference.shapes.get(&scope)?;
    if shape.element.is_some() || shape.kind == Kind::Tuple {
      return self.element(ty);
    }
    if is_class || is_interface || shape.is_interface || shape.is_instance {
      let mut is_open = false;
      let mut numbers = None;
      for scope in self.lineage(scope) {
        self.read_indexes(scope);
        let shape = self.inference.shapes.get(&scope)?;
        is_open |= shape.is_open || shape.bases.iter().any(|(_, base)| matches!(base, Base::Unknown));
        if let Some(index) = shape.indexes.strings.clone() {
          return self.declaration(|symbols| symbols.field(index));
        }
        numbers = numbers.or_else(|| shape.indexes.numbers.clone());
      }
      if is_open {
        return None;
      }
      // An object with numbers for its keys and a `length` counts as a list. TypeScript first looks for an overload with
      // the relation of subtypes, where `any` is no number, and `values(o: {}): any[]` is the next one.
      return match (numbers, self.explicit_property(scope, &"length".into())) {
        (Some(_), Property::Unknown) => None,
        (Some(_), Property::Known(length)) if matches!(length.plain(), Type::Any) => Some(Type::Any),
        (Some(index), Property::Known(length)) if self.is_assignable(&length, &Type::Number)? => {
          self.declaration(|symbols| symbols.field(index))
        }
        _ => Some(Type::Any),
      };
    }
    if shape.is_open || !shape.bases.is_empty() || (shape.kind != Kind::Object && !is_enum) {
      return None;
    }
    let optionals = shape.optionals.clone();
    let undefined = Type::fixed(Literal::Undefined);
    let names: Vec<_> = shape
      .names
      .keys()
      .filter(|name| !is_symbol_name(name))
      .cloned()
      .collect();
    self.read_indexes(scope);
    let indexes = self.inference.shapes.get(&scope)?.indexes.clone();

    let mut types = vec![];
    let mut has_undefined = false;
    for name in names {
      let ty = self.property(scope, &name);
      types.push(if optionals.contains(&name) {
        has_undefined |= ty.as_ref().is_some_and(|ty| ty.is_same(&undefined));
        ty.map(|ty| ty.without(Type::is_undefined))
      } else {
        ty
      });
    }
    let others = indexes.others.into_iter().map(|(_, field)| field);
    for index in indexes.strings.into_iter().chain(indexes.numbers).chain(others) {
      types.push(self.declaration(|symbols| symbols.field(index)));
    }
    if is_enum {
      // The object of an enum also has the names of its numbers.
      let is_number = |ty: &Type| matches!(ty, Type::Literal(value, _) if value.is_number());
      if types.iter().flatten().any(is_number) {
        types.push(Some(Type::String));
      }
    }
    if types.is_empty() {
      return Some(Type::Unknown);
    }
    let ty = Type::union(types).map(Type::fix)?;
    // An optional property does not add `undefined` to the result. But if it has no other value, the object is only a
    // dictionary of this type if `undefined` belongs to it, and `values(o: {}): any[]` is the next overload.
    if has_undefined && self.is_assignable(&undefined, &ty) != Some(true) {
      return Some(Type::Any);
    }
    Some(ty)
  }

  /// A call of a method of an array, a tuple, a map or a set.
  pub(super) fn call_method(&mut self, block: usize, list: usize, name: &str, call: Call<'a>) -> Option<Type> {
    let args = call.args;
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
          let element = self.flat_type(&element).map(Type::unchecked);
          Some(self.shape(Shape::array(element)))
        }
        _ => None,
      },
      "forEach" => Some(Type::fixed(Literal::Void)),
      "join" | "toLocaleString" | "toString" => Some(Type::String),
      "keys" => Some(self.shape(Shape::iterable(Some(Type::Number)))),
      "flatMap" | "map" => {
        let element = match type_arg {
          Some(ty) => ty,
          None => {
            // The type arguments of a generic method unwrap the parameter, but not the result.
            let element = self.element(&ty);
            let element = element.map(|ty| self.instantiated(ty));
            let list = self.shape(Shape::array(element.clone()));
            let result = self.callback_type(block, first?, &[element, Some(Type::Number), Some(list)]);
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
      "entries" | "keys" | "values" => {
        let iterator = if kind == Kind::Map {
          "MapIterator"
        } else {
          "SetIterator"
        };
        let element = if name == "entries" {
          let pair = [part(self, "0"), part(self, "1")];
          Some(self.shape(Shape::tuple(pair)))
        } else {
          part(self, if name == "keys" { "0" } else { "1" })
        };
        self.library_type(&iterator.into(), &[element])
      }
      "get" => Type::optional(part(self, "1")),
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
    self.return_type(function)
  }

  /// A type after the type arguments of a generic function applied to it, which also changes the elements of a list.
  fn instantiated(&mut self, ty: Type) -> Type {
    let members: Vec<_> = ty.members().iter().map(|ty| self.instantiated_member(ty)).collect();
    if members.iter().all(Option::is_none) {
      return ty;
    }
    let members = members.into_iter().zip(ty.members());
    Type::from_members(members.map(|(new, ty)| new.unwrap_or_else(|| ty.clone())).collect())
  }

  /// The type after a change, if there is one.
  fn instantiated_member(&mut self, ty: &Type) -> Option<Type> {
    let scope = match ty {
      Type::Opaque(ty) if ty.is_unit() => return Some((**ty).clone()),
      Type::Object(scope) => *scope,
      _ => return None,
    };
    self.nested(|symbols| {
      let mut shape = symbols
        .inference
        .shapes
        .get(&scope)
        .filter(|shape| shape.is_list())?
        .clone();
      symbols.inference.spend()?;
      let mut is_changed = false;
      let mut change = |symbols: &mut Self, ty: Option<Type>| {
        let new = symbols.instantiated(ty.clone()?);
        is_changed |= Some(&new) != ty.as_ref();
        Some(new)
      };
      shape.element = shape.element.map(|ty| change(symbols, ty));
      if let Some(Tail { ends, rest }) = &mut shape.tail {
        for ty in ends.iter_mut().chain([rest]) {
          *ty = change(symbols, ty.take());
        }
      }
      let names: Vec<_> = shape.names.keys().cloned().collect();
      for name in names {
        let ty = symbols.property(scope, &name);
        shape.names.insert(name, Field::Known(change(symbols, ty)));
      }
      is_changed.then(|| symbols.shape(shape))
    })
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
        _ => Some(ty.clone().unchecked()),
      })
      .collect();
    Type::union(types)
  }

  /// The result of `list.reduce(callback, initial)`. It is the type of the elements if the callback returns one and the
  /// initial value is one, or else the one of the initial value.
  fn reduced_type(&mut self, block: usize, callback: &'a Expr, initial: &'a Expr, element: Type) -> Option<Type> {
    let initial = self.initializer(block, initial, Some(Some(element.clone())))?;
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
    let ty = self.expression_type(block, callback)?;
    let function = match self.signatures_of(&ty, SignatureKind::Call)?.as_slice() {
      [function] => *function,
      _ => return None,
    };
    if self.inference.functions[function].type_params.is_some() {
      // Such a function is no type guard, e.g. `Boolean`.
      let annotation = self.inference.functions[function].annotation;
      return if annotation.is_some_and(TsType::is_ts_type_predicate) {
        None
      } else {
        element
      };
    }
    if self.inference.functions[function].params.is_empty() {
      return element;
    }
    // The method is generic for a type guard, and not for another callback.
    let param = element.clone().map(|ty| self.instantiated(ty));
    let list = self.shape(Shape::array(param.clone()));
    self.give_arguments(function, &[param.clone(), Some(Type::Number), Some(list)]);
    let (_, selected) = self.tested_parameter(function, 0)?;
    match (selected, &element) {
      // The type of the guard counts if an element can have it.
      (Some(selected), Some(_)) => match self.is_assignable(&selected, &param?)? {
        true => Some(selected),
        false => element,
      },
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

  /// The same map or set, but nothing can change it.
  pub(super) fn with_readonly(&mut self, ty: Type, is_readonly: bool) -> Option<Type> {
    if let Type::Object(scope) = &ty {
      self.inference.shapes.get_mut(scope)?.is_readonly = is_readonly;
    }
    Some(ty)
  }

  pub(super) fn new_global(
    &mut self,
    block: usize,
    name: &str,
    args: &'a [ExprOrSpread],
    type_args: Option<&'a TsTypeParamInstantiation>,
    context: &Context,
  ) -> Option<Type> {
    let types = type_args.map(|args| args.params.iter().map(|ty| self.type_of(block, ty)).collect::<Vec<_>>());
    match (name, types.as_deref(), args) {
      ("Array", Some([element]), _) => Some(self.shape(Shape::array(element.clone()))),
      ("Array", None, args) => {
        let mut types = vec![];
        for arg in args {
          types.push(match arg.spread {
            Some(_) => self.element_type(block, &arg.expr, false),
            None => self.expression_type(block, &arg.expr),
          });
        }
        // A single number is the length.
        let is_length = match types.as_slice() {
          [] => true,
          [ty] => {
            let ty = ty.as_ref()?;
            ty.is_any() || self.is_assignable(&ty.without(Type::is_undefined), &Type::Number)?
          }
          _ => false,
        };
        let is_single = types.len() == 1;
        let element = if is_length {
          Some(Type::Any)
        } else {
          Type::union(types.into_iter().map(|ty| ty.map(Type::widen))).filter(|ty| is_single || has_one_base(ty))
        };
        Some(self.shape(Shape::array(element)))
      }
      ("Date", None, _) => self.library_type(&"Date".into(), &[]),
      ("Map", None, []) => Some(self.map_type(Some(Type::Any), Some(Type::Any))),
      ("Map", Some([key, value]), _) => Some(self.map_type(key.clone(), value.clone())),
      ("Map" | "WeakMap", None, [ExprOrSpread { spread: None, expr }]) => {
        // Both constructors give array literals a context of key-value pairs.
        let expected = self.expected_arguments_of(context, &["Map", "ReadonlyMap", "WeakMap"]);
        let entry = match expected.as_deref() {
          Some([key, value]) => [key.clone(), value.clone()].map(|ty| Some(ty.unwrap_or(Type::Any))),
          _ => [Some(Type::Any), Some(Type::Any)],
        };
        let entry = self.shape(Shape::tuple(entry));
        let expected = self.shape(Shape::array(Some(entry)));
        let entries = self.initializer(block, expr, Some(Some(expected)))?;
        // The optional overload infers from the arrays in a nullable union. An empty iterable still selects the iterable overload.
        let nullable = entries.members().iter().any(Type::is_nullish);
        let entries = entries.without_nullish();
        let entry = if entries.is_never() {
          Type::never()
        } else {
          self.element(&entries)?
        };
        let [key, value] = if entry.is_never() {
          // No inference candidates. Only the optional WeakMap overload has a default value type.
          match name {
            "WeakMap" => [
              Some(Type::NonPrimitive),
              Some(if nullable { Type::Any } else { Type::Unknown }),
            ],
            _ => [Some(Type::Unknown), Some(Type::Unknown)],
          }
        } else {
          ["0", "1"].map(|index| self.entry_argument(&entry, &index.into()))
        };
        if name == "WeakMap" {
          self.library_type(&"WeakMap".into(), &[key, value])
        } else {
          Some(self.map_type(key, value))
        }
      }
      ("Set", None, []) => Some(self.shape(Shape::set(Some(Type::Unknown)))),
      ("Set", Some([element]), _) => Some(self.shape(Shape::set(element.clone()))),
      ("Set" | "WeakSet", None, [ExprOrSpread { spread: None, expr }]) => {
        // The first argument of `Iterable` is also the type of the elements.
        let expected = self.expected_arguments_of(context, &["Iterable", "ReadonlySet", "Set", "WeakSet"]);
        let expected = match expected.as_ref().and_then(|args| args.first()) {
          Some(Some(element)) => Some(Some(self.shape(Shape::array(Some(element.clone()))))),
          _ => None,
        };
        let items = self.initializer(block, expr, expected)?.without_nullish();
        let element = if items.is_never() {
          Some(if name == "WeakSet" {
            Type::NonPrimitive
          } else {
            Type::Unknown
          })
        } else {
          self.element(&items)
        };
        if name == "WeakSet" {
          if self.is_assignable(element.as_ref()?, &Type::NonPrimitive) == Some(false) {
            return None;
          }
          self.library_type(&"WeakSet".into(), &[element])
        } else {
          Some(self.shape(Shape::set(element)))
        }
      }
      _ => self.library_instance(block, name, args, types.as_deref(), context),
    }
  }

  /// The type arguments that the place of a value asks for, if it is one for a type of the library with one of these names.
  fn expected_arguments_of(&mut self, context: &Context, names: &[&str]) -> Option<Vec<Option<Type>>> {
    let expected = self.with_constraints(context.expected.as_ref()?.as_ref()?)?;
    expected.members().iter().find_map(|ty| {
      let library = match ty.plain() {
        Type::Library(library) => library.clone(),
        ty => self.collection_type(ty)?,
      };
      names.contains(&library.name.as_str()).then(|| library.args.clone())
    })
  }

  /// A tuple slot can already have the common type of all the candidates, including a union.
  fn entry_argument(&mut self, entry: &Type, index: &Atom) -> Option<Type> {
    let mut candidates = vec![];
    for pair in entry.members() {
      candidates.push(self.member(pair, index)?.widen());
    }
    let ty = Type::union(candidates.iter().cloned().map(Some))?;
    if candidates.len() == 1 || has_one_base(&ty) {
      return Some(ty);
    }
    candidates
      .into_iter()
      .find(|candidate| self.is_assignable(&ty, candidate) == Some(true))
  }

  /// Use the declarations for constructors without special inference rules.
  fn library_instance(
    &mut self,
    block: usize,
    name: &str,
    args: &'a [ExprOrSpread],
    types: Option<&[Option<Type>]>,
    context: &Context,
  ) -> Option<Type> {
    let signatures = self.signatures_of(&Type::Global(name.into()), SignatureKind::Construct)?;
    for function in signatures {
      let signature = self.inference.functions[function].clone();
      let required = signature
        .params
        .iter()
        .filter(|param| !param.is_optional && !param.is_rest)
        .count();
      if args.len() < required
        || (args.len() > signature.params.len() && !signature.params.last().is_some_and(|param| param.is_rest))
      {
        continue;
      }
      let scope = if let Some(type_params) = signature.type_params {
        let inferred;
        let types = match types {
          Some(types) => types,
          None => {
            let site = CallSite {
              result: context.expected.clone().flatten(),
              ..CallSite::new(block, args)
            };
            let params = signature.params.clone();
            inferred = self.constructor_arguments(&site, signature.block, params, signature.annotation, type_params)?;
            &inferred
          }
        };
        self.apply(signature.block, type_params, types)
      } else {
        if types.is_some() {
          continue;
        }
        signature.block
      };
      if signature.params.iter().zip(args).any(|(param, arg)| {
        if param.is_rest || arg.spread.is_some() {
          return false;
        }
        let expected = param.annotation.and_then(|annotation| self.type_of(scope, annotation));
        let actual = self.expression_type(block, &arg.expr);
        matches!((actual,expected),(Some(actual),Some(expected)) if self.is_assignable(&actual,&expected)==Some(false))
      }) {
        continue;
      }
      return self.type_of(scope, signature.annotation?);
    }
    None
  }

  /// The type of a member that each function or each constructor has.
  pub(super) fn function_member(&mut self, name: &Atom, kind: SignatureKind) -> Option<Type> {
    let library = match kind {
      SignatureKind::Call => "CallableFunction",
      SignatureKind::Construct => "NewableFunction",
    };
    self.shared_member(library, name)
  }

  /// The type of a member that each object has.
  pub(super) fn object_member(&mut self, name: &Atom) -> Type {
    self.shared_member("Object", name).unwrap_or(Type::Other)
  }

  /// The type of a member that an interface of the library declares.
  fn shared_member(&mut self, library: &str, name: &Atom) -> Option<Type> {
    let library = self.library_interface(library, &[])?;
    let scope = self.library_object(&library)?;
    match self.explicit_property(scope, name) {
      Property::Known(ty) => Some(ty),
      _ => None,
    }
  }

  /// A member that a value which is no object has by its name, also for the type `object`. The characters of a string are
  /// no such members.
  pub(super) fn apparent_member(&mut self, ty: &Type, name: &Atom) -> Property {
    match self.object_of(ty) {
      Some(scope) => self.declared_property(scope, name),
      None => Property::Unknown,
    }
  }
}

/// Whether the type of a value itself declares a member, not only the one of all objects.
pub(super) fn has_own_member(ty: &Type, name: &str) -> bool {
  let base = ty.base();
  let is_boolean = base.is_same(&Type::boolean());
  match name {
    // The type of a function has only its signature.
    _ if matches!(base, Type::Function(_)) => false,
    "constructor" | "hasOwnProperty" | "isPrototypeOf" | "propertyIsEnumerable" => false,
    "toLocaleString" => matches!(base, Type::BigInt | Type::Number),
    "toString" => !is_boolean,
    _ => true,
  }
}

/// Whether all members of a union are of one kind. The other ones do not combine to the type of a type parameter.
pub(super) fn has_one_base(ty: &Type) -> bool {
  let mut bases = ty.members().iter().map(Type::base);
  let first = bases.next();
  bases.all(|base| Some(base) == first)
}

/// Whether each function has a member with this name.
pub(super) fn is_function_member(name: &str) -> bool {
  matches!(
    name,
    "apply" | "arguments" | "bind" | "call" | "caller" | "length" | "name" | "prototype"
  ) || is_object_member(name)
}

/// Whether each object has a member with this name.
pub(super) fn is_object_member(name: &str) -> bool {
  matches!(
    name,
    "constructor"
      | "hasOwnProperty"
      | "isPrototypeOf"
      | "propertyIsEnumerable"
      | "toLocaleString"
      | "toString"
      | "valueOf"
  )
}

/// Whether only libraries after ES2022 have a member of arrays or strings with this name.
pub(super) fn is_recent(name: &str) -> bool {
  matches!(
    name,
    "findLast" | "findLastIndex" | "isWellFormed" | "toReversed" | "toSorted" | "toSpliced" | "toWellFormed" | "with"
  )
}

/// Whether an array, a map or a set has a method with this name.
pub(super) fn is_method(kind: Kind, name: &str) -> bool {
  match kind {
    Kind::Array | Kind::Tuple => LIST_METHODS.contains(&name),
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

/// The methods of arrays and tuples.
pub(super) const LIST_METHODS: &[&str] = &[
  "at",
  "concat",
  "copyWithin",
  "entries",
  "every",
  "fill",
  "filter",
  "find",
  "findIndex",
  "findLast",
  "findLastIndex",
  "flat",
  "flatMap",
  "forEach",
  "includes",
  "indexOf",
  "join",
  "keys",
  "lastIndexOf",
  "map",
  "pop",
  "push",
  "reduce",
  "reduceRight",
  "reverse",
  "shift",
  "slice",
  "some",
  "sort",
  "splice",
  "toLocaleString",
  "toReversed",
  "toSorted",
  "toSpliced",
  "toString",
  "unshift",
  "values",
  "with",
];
