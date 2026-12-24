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
use super::indexes::Indexes;
use super::lists::{Element, ElementKind, Part};
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// The types with other ones for the type parameters. A type that contains itself has none here.
struct Arguments {
  known: HashMap<Type, Option<Type>>,
  names: Vec<Id>,
  types: HashMap<Id, Option<Type>>,
}

impl<'a> Symbols<'a> {
  /// A type with the type arguments of a scope. The result is none if a type parameter would be left.
  pub(super) fn with_arguments(&mut self, ty: &Type, scope: usize) -> Option<Type> {
    let types = self.inference.type_arguments.get(&scope)?.clone();
    let mut arguments = Arguments {
      known: HashMap::new(),
      names: types.keys().cloned().collect(),
      types,
    };
    self.substituted(ty, &mut arguments)
  }

  /// The type of a place without the type parameters of the call around it, which have no arguments yet.
  pub(super) fn with_constraints(&mut self, ty: &Type) -> Option<Type> {
    let names = self.parameters_of(ty);
    if names.is_empty() {
      return Some(ty.clone());
    }
    let types = names
      .iter()
      .map(|name| (name.clone(), self.constraint_or_unknown(name)))
      .collect();
    let mut arguments = Arguments {
      known: HashMap::new(),
      names,
      types,
    };
    self.substituted(ty, &mut arguments)
  }

  fn substituted(&mut self, ty: &Type, arguments: &mut Arguments) -> Option<Type> {
    if !self.has_parameters(ty, &arguments.names) {
      return Some(ty.clone());
    }
    match ty {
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
      _ => None,
    }
  }

  fn substituted_signature(&mut self, function: usize, arguments: &mut Arguments) -> Option<usize> {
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
    let result = self.return_type(function)?;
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
