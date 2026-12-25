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

//! The result of a generic function without a written type. The type of its body has the type parameters, and each call puts
//! its arguments there.

use std::collections::HashMap;

use swc_atoms::Atom;
use swc_ecma_ast::*;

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
  /// The value of a promise, or another value itself. The type is a type parameter.
  Awaited(Type),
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
  /// A type with the type arguments of a scope. The result is none if a type parameter would be left.
  pub(super) fn with_arguments(&mut self, ty: &Type, scope: usize) -> Option<Type> {
    let types = self.inference.type_arguments.get(&scope)?.clone();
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

  fn without_parameters(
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
    let ty = self.type_of(block, annotation);
    if ty.is_some() || self.parameters_in(block, annotation).is_empty() {
      return ty;
    }
    let key = (block, address(annotation));
    let waiting = &mut self.inference.waiting;
    let index = *self.inference.waiting_annotations.entry(key).or_insert_with(|| {
      waiting.push(WaitingType::Annotation(block, annotation));
      waiting.len() - 1
    });
    Some(Type::Waiting(index))
  }

  /// The type `Awaited<T>`.
  pub(super) fn waiting_awaited(&mut self, ty: &Type) -> Type {
    let waiting = &mut self.inference.waiting;
    let index = *self.inference.waiting_values.entry(ty.clone()).or_insert_with(|| {
      waiting.push(WaitingType::Awaited(ty.clone()));
      waiting.len() - 1
    });
    Type::Waiting(index)
  }

  /// Read a type again with the arguments that are known now.
  fn substituted_waiting(&mut self, index: usize, arguments: &mut Arguments) -> Option<Type> {
    match self.inference.waiting[index].clone() {
      WaitingType::Annotation(block, annotation) => {
        let scope = self.type_scope(block);
        for name in self.parameters_in(block, annotation) {
          // The arguments can leave another type parameter around the call.
          let ty = match arguments.types.get(&name) {
            Some(ty) => Some(ty.clone()?),
            None => Some(Type::Parameter(name.clone())),
          };
          self.bind_type(scope, name, ty);
        }
        self.annotated_type(scope, annotation)
      }
      WaitingType::Awaited(ty) => {
        let ty = self.substituted(&ty, arguments)?;
        self.awaited_type(&ty)
      }
    }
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
      return None;
    }
    let mut params = signature.params.clone();
    for param in &mut params {
      let ty = self.parameter_type(&signature, param)?;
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
      ..signature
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
    let mut names: Vec<(Atom, Field)> = vec![];
    for name in shape.names.keys() {
      let ty = self.property(scope, name)?;
      names.push((name.clone(), Field::Known(Some(self.substituted(&ty, arguments)?))));
    }
    let mut indexes = Indexes::default();
    for (key, field) in shape.indexes.iter() {
      let field = field.clone();
      let ty = self.declaration(|symbols| symbols.field(field))?;
      indexes.insert(&key, Field::Known(Some(self.substituted(&ty, arguments)?)));
    }
    let mut functions = [shape.calls.clone(), shape.constructs.clone()];
    for functions in &mut functions {
      for function in functions {
        *function = self.substituted_signature(*function, arguments)?;
      }
    }
    let element = match &shape.element {
      Some(element) => Some(Some(self.substituted(element.as_ref()?, arguments)?)),
      None => None,
    };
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
      let element = self.substituted(shape.element.as_ref()?.as_ref()?, arguments)?;
      return Some(self.shape(Shape {
        declaration: None,
        element: Some(Some(element)),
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
          let ty = self.substituted(ty.as_ref()?, arguments)?;
          let ty = if element.kind == ElementKind::Optional {
            ty.without(Type::is_undefined)
          } else {
            ty
          };
          Part::Element(Element::new(element.kind, Some(ty)))
        }
      });
    }
    self.tuple(parts, shape.is_readonly)
  }
}
