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

//! The result of a generic function without a written type. The type of its body has the type parameters, and each call puts
//! its arguments there.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_ecma_ast::*;
use swc_ecma_visit::VisitWith;

use super::candidates::Names;
use super::declarations::{Field, Kind, Shape, Signature};
use super::facts::Facts;
use super::flow::address;
use super::indexes::Indexes;
use super::lists::{Element, ElementKind, Part};
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// A type whose parts are only known with the type arguments of a call.
#[derive(Clone)]
pub(crate) enum WaitingType<'a> {
  /// An annotation in a generic function, e.g. `Readonly<T>`, `T & string` or `T["a"]`, and its scope.
  Annotation(usize, &'a TsType),
  Value(WaitingValue),
}

/// How many arrays around some elements can be left out.
#[derive(Clone, Eq, Hash, PartialEq)]
pub(crate) enum Depths {
  Known(Vec<i8>),
  /// A type parameter decides.
  Open(Box<Type>),
}

/// The type of a value in a generic function whose type parameters decide about it.
#[derive(Clone, Eq, Hash, PartialEq)]
pub(crate) enum WaitingValue {
  /// The type of `x[k]`, whose key has a type parameter.
  Accessed(Type, Type),
  /// The value of a promise, or another value itself. The type is a type parameter.
  Awaited(Type),
  /// The values that belong to several types.
  Both(Vec<Type>),
  /// The elements of a type parameter after `flat()`, and how many arrays around them can be left out.
  Flat(Type, Depths),
  /// A value of a type parameter that also has another type, e.g. after `typeof x === "string"`.
  Intersection(Type, Type),
  /// The type `keyof this`. An object of a derived class has more keys.
  Keys(Type),
  /// The type `NoInfer<T>`. A call finds no type argument there, and everything else treats it like `T`.
  Uninferred(Type),
}

/// The types with other ones for the type parameters. A type that contains itself has none here.
struct Arguments {
  known: HashMap<Type, Option<Type>>,
  names: Vec<Id>,
  /// The object of a call, which `this` stands for in the type of a method.
  receiver: Option<Type>,
  types: HashMap<Id, Option<Type>>,
}

impl<'a> Symbols<'a> {
  /// A type with the type arguments of a scope and the ones around it. The result is none if a type parameter would be left.
  pub(super) fn with_arguments(&mut self, ty: &Type, mut scope: usize) -> Option<Type> {
    let mut types = self.inference.type_arguments.get(&scope)?.clone();
    while let Some(parent) = self.parent_block(scope)
      && let Some(outer) = self.inference.type_arguments.get(&parent)
    {
      for (name, ty) in outer {
        types.entry(name.clone()).or_insert_with(|| ty.clone());
      }
      scope = parent;
    }
    let mut arguments = Arguments {
      known: HashMap::new(),
      names: types.keys().cloned().collect(),
      receiver: None,
      types,
    };
    self.substituted(ty, &mut arguments)
  }

  /// The type of a member or of the result of a method for an object of this type.
  pub(super) fn with_receiver(&mut self, ty: &Type, receiver: &Type) -> Option<Type> {
    let mut arguments = Arguments {
      known: HashMap::new(),
      names: vec![],
      receiver: Some(receiver.clone()),
      types: HashMap::new(),
    };
    self.substituted(ty, &mut arguments)
  }

  /// The type of a place with the type arguments that a call in the arguments of another one sees. Without any, it is the
  /// constraint of the type parameter.
  pub(super) fn with_context_arguments(&mut self, ty: &Type) -> Option<Type> {
    self.without_parameters(ty, |symbols, name| {
      let mut open = symbols.inference.open_params.iter();
      let Some(position) = open.rposition(|open| open.name == *name) else {
        return symbols.constraint_or_unknown(name);
      };
      if symbols.inference.open_params[position].context.is_none() {
        let call = symbols.inference.open_params[position].call;
        for index in 0..symbols.inference.open_params.len() {
          let open = &symbols.inference.open_params[index];
          if open.call != call {
            continue;
          }
          let name = open.name.clone();
          let known = open.place.clone().or(open.known.clone());
          let ty = known.unwrap_or_else(|| symbols.constraint_or_unknown(&name));
          symbols.inference.open_params[index].context = Some(ty);
        }
      }
      symbols.inference.open_params[position].context.clone().flatten()
    })
  }

  /// The type of a place with the type arguments that the calls around it already have. It asks for nothing instead of the
  /// other ones.
  pub(super) fn without_open_parameters(&mut self, ty: &Type) -> Option<Type> {
    self.without_parameters(ty, |symbols, name| {
      let mut open = symbols.inference.open_params.iter().rev();
      match open.find(|open| open.name == *name) {
        Some(open) => open.known.clone().unwrap_or(Some(Type::never())),
        None => symbols.constraint_or_unknown(name),
      }
    })
  }

  /// The type with the constraints of its type parameters instead of them.
  pub(super) fn with_constraints(&mut self, ty: &Type) -> Option<Type> {
    self.without_parameters(ty, Self::constraint_or_unknown)
  }

  /// Whether a type waits for a member such as `T["a"]`, or for the one of a value `x[k]`.
  pub(super) fn is_member_access(&self, ty: &Type) -> bool {
    let Type::Waiting(index) = ty else { return false };
    matches!(
      self.inference.waiting[*index],
      WaitingType::Annotation(_, TsType::TsIndexedAccessType(_)) | WaitingType::Value(WaitingValue::Accessed(..))
    )
  }

  pub(super) fn without_parameters(
    &mut self,
    ty: &Type,
    mut argument: impl FnMut(&mut Self, &Id) -> Option<Type>,
  ) -> Option<Type> {
    let names = self.parameters_of(ty);
    if names.is_empty() {
      return Some(ty.clone());
    }
    let types = names.iter().map(|name| (name.clone(), argument(self, name))).collect();
    let mut arguments = Arguments {
      known: HashMap::new(),
      names,
      receiver: None,
      types,
    };
    self.substituted(ty, &mut arguments)
  }

  /// The type that a program writes in the code of a function, where type parameters can stand for themselves.
  pub(super) fn annotated_type(&mut self, block: usize, annotation: &'a TsType) -> Option<Type> {
    match self.type_of(block, annotation) {
      Some(ty) if !self.has_unknown_part(&ty) => Some(ty),
      // The promise or the collection is known, but not what it has.
      Some(ty) if self.parameters_in(block, annotation).is_empty() => Some(ty),
      Some(ty) => self.open_type(block, annotation).or(Some(ty)),
      None => self.waiting_annotation(block, annotation),
    }
  }

  /// Whether a promise, a collection or a list has a type argument or an element that is not known.
  fn has_unknown_part(&self, ty: &Type) -> bool {
    // Several parts can share a type.
    let mut seen = HashSet::new();
    let mut left = vec![ty.clone()];
    while let Some(ty) = left.pop() {
      for ty in ty.members() {
        let mut parts: Vec<Option<Type>> = vec![];
        match ty {
          Type::Library(library) => parts.extend(library.args.iter().cloned()),
          Type::Object(scope) => {
            let shape = self.inference.shapes.get(scope).filter(|shape| shape.origin.is_none());
            let Some(shape) = shape else { continue };
            if shape.kind == Kind::Tuple {
              let tail = shape.tail.iter().flat_map(|tail| tail.ends.iter().chain([&tail.rest]));
              parts.extend(tail.cloned());
              parts.extend(shape.names.values().filter_map(|field| match field {
                Field::Known(ty) => Some(ty.clone()),
                _ => None,
              }));
            } else {
              parts.extend(shape.element.clone());
            }
          }
          _ => continue,
        }
        if !seen.insert(ty.clone()) {
          continue;
        }
        for part in parts {
          match part {
            Some(ty) => left.push(ty),
            None => return true,
          }
        }
      }
    }
    false
  }

  /// A type that a type parameter decides about, if there is one in it.
  pub(super) fn waiting_annotation(&mut self, block: usize, annotation: &'a TsType) -> Option<Type> {
    if self.parameters_in(block, annotation).is_empty() {
      return None;
    }
    let key = (block, address(annotation));
    let waiting = &mut self.inference.waiting;
    let index = *self.inference.waiting_annotations.entry(key).or_insert_with(|| {
      waiting.push(WaitingType::Annotation(block, annotation));
      waiting.len() - 1
    });
    Some(Type::Waiting(index))
  }

  /// The type of `x[k]` in the code of a program, where the types of both can have type parameters.
  pub(super) fn accessed_member(&mut self, object: &Type, key: &Type) -> Option<Type> {
    let is_open = key
      .members()
      .iter()
      .any(|ty| matches!(ty, Type::Limited(..) | Type::Parameter(_) | Type::Waiting(_)));
    if is_open {
      return Some(self.waiting_value(WaitingValue::Accessed(object.clone(), key.clone())));
    }
    self.accessed_type(object, key)
  }

  /// The type `keyof T`, which is only known for `this` with the object.
  pub(super) fn keys_of(&mut self, ty: &Type) -> Option<Type> {
    if ty.has_receiver() {
      return Some(self.waiting_value(WaitingValue::Keys(ty.clone())));
    }
    self.keys_type(ty)
  }

  pub(super) fn waiting_value(&mut self, value: WaitingValue) -> Type {
    let waiting = &mut self.inference.waiting;
    let index = *self.inference.waiting_values.entry(value.clone()).or_insert_with(|| {
      waiting.push(WaitingType::Value(value));
      waiting.len() - 1
    });
    Type::Waiting(index)
  }

  /// The type `NoInfer<T>`, which only matters as long as it has type parameters.
  pub(super) fn uninferred(&mut self, ty: Type) -> Type {
    if self.parameters_of(&ty).is_empty() {
      return ty;
    }
    self.waiting_value(WaitingValue::Uninferred(ty))
  }

  /// The type of a value whose place has the type `NoInfer<T>`. The place asks for the same as one with the type `T`.
  pub(super) fn without_barrier(&self, ty: Type) -> Type {
    let is_barrier = |ty: &Type| matches!(self.waited_value(ty), Some(WaitingValue::Uninferred(_)));
    if !ty.members().iter().any(is_barrier) {
      return ty;
    }
    let members = ty.members().iter().map(|ty| match self.waited_value(ty) {
      Some(WaitingValue::Uninferred(ty)) => Some(self.without_barrier(ty)),
      _ => Some(ty.clone()),
    });
    Type::union(members).unwrap_or(ty)
  }

  /// The value that a type waits for.
  pub(super) fn waited_value(&self, ty: &Type) -> Option<WaitingValue> {
    let Type::Waiting(index) = ty else { return None };
    match &self.inference.waiting[*index] {
      WaitingType::Annotation(..) => None,
      WaitingType::Value(value) => Some(value.clone()),
    }
  }

  /// The values that belong to a type and to the constraint of a type parameter.
  pub(super) fn constrained_values(&mut self, parameter: &Type, ty: &Type) -> Option<Type> {
    let constraint = self.constraint_or_unknown(parameter.as_parameter()?)?;
    self.intersection([Some(constraint), Some(ty.clone())])
  }

  /// The values that belong to two types, one of which can be a type parameter.
  pub(super) fn shared_type(&mut self, first: &Type, second: &Type) -> Option<Type> {
    if first.as_parameter().is_some() && !matches!(second, Type::Unknown) && !second.is_any() {
      let is_known = self.parameters_of(second).is_empty();
      return is_known.then(|| self.waiting_value(WaitingValue::Intersection(first.clone(), second.clone())));
    }
    self.intersection([Some(first.clone()), Some(second.clone())])
  }

  /// Read a type again with the arguments that are known now.
  fn substituted_waiting(&mut self, index: usize, arguments: &mut Arguments) -> Option<Type> {
    match self.inference.waiting[index].clone() {
      WaitingType::Value(WaitingValue::Accessed(object, key)) => {
        let object = self.substituted(&object, arguments)?;
        let key = self.substituted(&key, arguments)?;
        // The members of `this` have the type arguments of the object, which is not known yet.
        if object.has_receiver() {
          return Some(self.waiting_value(WaitingValue::Accessed(object, key)));
        }
        self.accessed_member(&object, &key)
      }
      WaitingType::Annotation(block, annotation) => {
        // The arguments can leave another type parameter around the call.
        let scope = self.type_scope(block);
        self.bind_arguments(scope, annotation, arguments)?;
        self.annotated_type(scope, annotation)
      }
      WaitingType::Value(WaitingValue::Awaited(ty)) => {
        let ty = self.substituted(&ty, arguments)?;
        self.awaited_type(&ty)
      }
      WaitingType::Value(WaitingValue::Both(types)) => {
        let types: Vec<_> = types.iter().map(|ty| self.substituted(ty, arguments)).collect();
        self.intersection(types)
      }
      WaitingType::Value(WaitingValue::Flat(ty, depths)) => {
        let ty = self.substituted(&ty, arguments)?;
        let depths = match depths {
          Depths::Open(depth) => Depths::Open(self.substituted(&depth, arguments)?.into()),
          depths => depths,
        };
        self.flat_waiting(&ty, &depths)
      }
      WaitingType::Value(WaitingValue::Intersection(first, second)) => {
        let first = self.substituted(&first, arguments)?;
        self.shared_type(&first, &second)
      }
      WaitingType::Value(WaitingValue::Keys(object)) => {
        let object = self.substituted(&object, arguments)?;
        self.keys_of(&object)
      }
      WaitingType::Value(WaitingValue::Uninferred(ty)) => {
        let ty = self.substituted(&ty, arguments)?;
        Some(self.uninferred(ty))
      }
    }
  }

  /// Give the names in a part of a program the types that they have with these arguments.
  fn bind_arguments<T: VisitWith<Names>>(&mut self, scope: usize, node: &T, arguments: &mut Arguments) -> Option<()> {
    for (name, ty) in self.argument_types_in(scope, node) {
      let ty = self.substituted(&ty, arguments)?;
      self.bind_type(scope, name, Some(ty));
    }
    Some(())
  }

  fn substituted(&mut self, ty: &Type, arguments: &mut Arguments) -> Option<Type> {
    let is_used = match arguments.receiver {
      Some(_) => self.mentions_receiver_type(ty)?,
      None => self.has_parameters(ty, &arguments.names),
    };
    if !is_used {
      return Some(ty.clone());
    }
    match ty {
      Type::This(_) => return arguments.receiver.clone(),
      Type::Limited(name, Literal::Null) => {
        let ty = arguments.types.get(name).cloned().flatten()?;
        return self.adjusted(&ty, Facts::NOT_NULL);
      }
      Type::Limited(name, _) => {
        let ty = arguments.types.get(name).cloned().flatten()?;
        return self.adjusted(&ty, Facts::not_named("undefined"));
      }
      Type::Parameter(name) => return arguments.types.get(name).cloned().flatten(),
      _ => {}
    }
    if let Some(known) = arguments.known.get(ty) {
      return known.clone();
    }
    arguments.known.insert(ty.clone(), None);
    self.inference.spend()?;
    let result = self.nested(|symbols| symbols.nested_substituted(ty, arguments));
    arguments.known.insert(ty.clone(), result.clone());
    result
  }

  fn nested_substituted(&mut self, ty: &Type, arguments: &mut Arguments) -> Option<Type> {
    match ty {
      Type::Branded(plain, scope) => {
        let parts = [(**plain).clone(), Type::Object(*scope)].map(|ty| self.substituted(&ty, arguments));
        self.intersection(parts)
      }
      Type::Function(function) => {
        let function = self.substituted_signature(*function, arguments)?;
        Some(Type::Function(function))
      }
      Type::Library(library) => {
        let args: Vec<_> = library
          .args
          .iter()
          .map(|ty| self.substituted(ty.as_ref()?, arguments))
          .collect();
        self.library_type(&library.name, &args)
      }
      Type::Object(scope) => self.substituted_object(*scope, arguments),
      Type::Template(template) => {
        let (texts, types) = &**template;
        let types = types.iter().map(|ty| self.substituted(ty, arguments)).collect();
        self.template_of(texts, types)
      }
      Type::Union(types) => {
        let types: Vec<_> = types.iter().map(|ty| self.substituted(ty, arguments)).collect();
        Type::union(types)
      }
      Type::Waiting(index) => self.substituted_waiting(*index, arguments),
      _ => None,
    }
  }

  fn substituted_signature(&mut self, function: usize, arguments: &mut Arguments) -> Option<usize> {
    if let Some(object) = arguments.receiver.clone().filter(|_| arguments.names.is_empty()) {
      return Some(self.function_of_object(function, &object));
    }
    let signature = self.inference.functions[function].clone();
    let is_plain = signature.type_params.is_none()
      && signature.receiver.is_none()
      && signature.class.is_none()
      && !signature.annotation.is_some_and(TsType::is_ts_type_predicate);
    if !is_plain {
      return self.substituted_scope(&signature, arguments);
    }
    let mut params = signature.params.clone();
    // The place of a parameter in its own list tells its type.
    for (own, param) in signature.params.iter().zip(&mut params) {
      let Some(ty) = self.parameter_type(&signature, own) else {
        return self.substituted_scope(&signature, arguments);
      };
      param.inferred = Some(self.substituted(&ty, arguments)?);
      (param.annotation, param.initializer) = (None, None);
    }
    let result = self.own_return_type(function)?;
    let result = self.substituted(&result, arguments);
    Some(self.inference.add_signature(Signature {
      annotation: None,
      body: None,
      params,
      result: Some(result),
      source: signature.identity(),
      ..signature
    }))
  }

  /// A signature with type parameters of its own reads its types again, in a scope with the type arguments.
  fn substituted_scope(&mut self, signature: &Signature<'a>, arguments: &mut Arguments) -> Option<usize> {
    if signature.class.is_some()
      || signature
        .result
        .as_ref()
        .is_some_and(|_| signature.annotation.is_none() && signature.body.is_none())
    {
      return None;
    }
    let block = self.type_scope(signature.block);
    for (name, ty) in &arguments.types {
      self.bind_type(block, name.clone(), ty.clone());
    }
    let annotations = signature.params.iter().filter_map(|param| param.annotation);
    for annotation in annotations
      .chain(signature.annotation)
      .chain(signature.receiver.flatten())
    {
      for (name, ty) in self.argument_types_in(signature.block, annotation) {
        // Its own type parameters stay.
        if ty.as_parameter() != Some(&name) && self.has_parameters(&ty, &arguments.names) {
          let ty = self.substituted(&ty, arguments);
          self.bind_type(block, name, ty);
        }
      }
    }
    let mut params = signature.params.clone();
    for param in &mut params {
      if let Some(ty) = &param.inferred {
        param.inferred = Some(self.substituted(ty, arguments)?);
      }
    }
    Some(self.inference.add_signature(Signature {
      block,
      params,
      result: None,
      ..signature.clone()
    }))
  }

  fn substituted_object(&mut self, scope: usize, arguments: &mut Arguments) -> Option<Type> {
    if let Some((id, args)) = self.inference.generic_objects.get(&scope).cloned() {
      let args: Vec<_> = args
        .iter()
        .map(|ty| self.substituted(ty.as_ref()?, arguments))
        .collect();
      return match self.inference.class_of_parameter.get(&id).copied() {
        Some(class) => self.instance(class, args),
        None => self.named_type(&id, args),
      };
    }
    let shape = self.inference.shapes.get(&scope)?.clone();
    if let Some(origin) = &shape.origin {
      let args: Vec<_> = origin
        .args
        .iter()
        .map(|ty| self.substituted(ty.as_ref()?, arguments))
        .collect();
      return if origin.name.1 == Default::default() {
        self.utility_type(&origin.name.0, &args)
      } else {
        self.named_type(&origin.name, args)
      };
    }
    if shape.is_list() {
      return self.substituted_list(scope, &shape, arguments);
    }
    if shape.kind == Kind::Intersection {
      let mut parts = vec![];
      for part in self.parts(scope) {
        parts.push(self.substituted(&Type::Object(part), arguments));
      }
      parts.extend(shape.is_nonprimitive.then_some(Some(Type::NonPrimitive)));
      return self.intersection(parts);
    }
    let is_plain = shape.class.is_none()
      && shape.bases.is_empty()
      && shape.computed.is_empty()
      && shape.mapped.is_none()
      && !shape.is_interface
      && !self.inference.instances.contains_key(&scope)
      && self.inference.signatures(scope).is_empty();
    if !is_plain {
      return None;
    }
    // An unknown type argument only makes the types of some members unknown.
    let mut names: Vec<(Atom, Field)> = vec![];
    for name in shape.names.keys() {
      let known = self.property(scope, name).filter(|ty| !self.has_unknown_part(ty));
      let ty = match (known, shape.field(name)) {
        (Some(ty), _) => self.substituted(&ty, arguments),
        (None, Some(Field::Signature(block, member))) => {
          let block = self.type_scope(*block);
          let field = Field::Signature(block, member);
          self
            .bind_arguments(block, *member, arguments)
            .and_then(|()| self.field(field))
        }
        _ => None,
      };
      names.push((name.clone(), Field::Known(ty)));
    }
    let mut indexes = Indexes::default();
    for (key, field) in shape.indexes.iter() {
      let field = field.clone();
      let ty = self.declaration(|symbols| symbols.field(field));
      let ty = ty.and_then(|ty| self.substituted(&ty, arguments));
      indexes.insert(&key, Field::Known(ty));
    }
    let mut functions = [shape.calls.clone(), shape.constructs.clone()];
    for functions in &mut functions {
      for function in functions {
        *function = self.substituted_signature(*function, arguments)?;
      }
    }
    let element = shape.element.as_ref();
    let element = element.map(|element| element.as_ref().and_then(|ty| self.substituted(ty, arguments)));
    let [calls, constructs] = functions;
    Some(self.shape(Shape {
      calls,
      constructs,
      element,
      indexes,
      names: names.into_iter().collect(),
      ..shape
    }))
  }

  fn substituted_list(&mut self, scope: usize, shape: &Shape<'a>, arguments: &mut Arguments) -> Option<Type> {
    if shape.kind == Kind::Array && !matches!(&shape.element, Some(Some(Type::Spread(_)))) {
      let element = shape.element.as_ref()?.as_ref();
      let element = element.and_then(|ty| self.substituted(ty, arguments));
      return Some(self.shape(Shape {
        declaration: None,
        element: Some(element),
        ..shape.clone()
      }));
    }
    let mut parts = vec![];
    for element in self.list_elements(scope)? {
      parts.push(match &element.ty {
        Some(Type::Spread(name)) if arguments.names.contains(name) => {
          Part::Spread(arguments.types.get(name).cloned().flatten()?)
        }
        ty => {
          let ty = ty.as_ref().and_then(|ty| self.substituted(ty, arguments));
          let ty = if element.kind == ElementKind::Optional {
            ty.map(|ty| ty.without(Type::is_undefined))
          } else {
            ty
          };
          Part::Element(Element::new(element.kind, ty))
        }
      });
    }
    self.tuple(parts, shape.is_readonly)
  }
}
