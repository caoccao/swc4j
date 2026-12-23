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

//! The signatures of functions, constructors and objects that a program can call, and how TypeScript compares them.

use swc_ecma_ast::*;

use super::declarations::{Base, Kind, Shape, Signature};
use super::library_types::{is_callable_global, is_global_constructor};
use super::lists::{Element, ElementKind, Part};
use super::relations::{all, any};
use super::types::{Literal, MAX_TYPES, Type};
use crate::symbols::Symbols;

/// What a signature is for.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum SignatureKind {
  Call,
  /// A call with `new`.
  Construct,
}

/// How TypeScript compares two callbacks.
#[derive(Clone, Copy, PartialEq)]
enum Callback {
  /// The results can match in either direction.
  Bivariant,
  Strict,
}

/// What a function tells about an argument, or about `this`.
struct Predicate<'a> {
  block: usize,
  param: Option<usize>,
  ty: Option<&'a TsType>,
}

/// A parameter of a signature that is compared with one at the same position. The type is unknown without an annotation.
struct Argument {
  is_optional: bool,
  ty: Option<Type>,
}

/// The parameters of a signature.
struct Arguments {
  list: Vec<Argument>,
  /// The type of all further arguments. The inner option is an unknown type.
  rest: Option<Option<Type>>,
}

impl Arguments {
  /// The number of parameters, of which the last one can stand for all further arguments.
  fn count(&self) -> usize {
    self.list.len() + usize::from(self.rest.is_some())
  }

  /// The number of arguments that a call needs. The last ones with the type `void` can be missing, too.
  fn required(&self) -> usize {
    let has_void = |ty: &Type| ty.has(&Type::fixed(Literal::Void));
    let is_required = |argument: &Argument| !argument.is_optional;
    let count = self.list.iter().rposition(is_required).map_or(0, |last| last + 1);
    let accepts_nothing = |argument: &Argument| argument.ty.as_ref().is_some_and(has_void);
    let last = self.list[..count]
      .iter()
      .rposition(|argument| !accepts_nothing(argument));
    last.map_or(0, |last| last + 1)
  }

  /// The type of the argument at a position, if there can be one.
  fn at(&self, index: usize) -> Option<Option<Type>> {
    let argument = self.list.get(index).map(|argument| argument.ty.clone());
    argument.or_else(|| self.rest.clone())
  }
}

impl<'a> Symbols<'a> {
  /// The signatures that a value of a type has, if all of them are known.
  pub(super) fn signatures_of(&mut self, ty: &Type, kind: SignatureKind) -> Option<Vec<usize>> {
    let scope = match ty.plain() {
      Type::Function(function) if kind == SignatureKind::Call => return Some(vec![*function]),
      Type::Object(scope) => *scope,
      // The signatures of these are not known.
      Type::Global(name) if kind == SignatureKind::Call && !is_callable_global(name) => return Some(vec![]),
      Type::Global(name) if kind == SignatureKind::Construct && !is_global_constructor(name) => return Some(vec![]),
      Type::Library(library) if !library.is_callable() && !library.name.ends_with("Constructor") => {
        return Some(vec![]);
      }
      Type::Branded(..) | Type::Global(_) | Type::Library(_) | Type::Method(..) | Type::Other | Type::Parameter(_) => {
        return None;
      }
      ty if ty.is_any() || *ty == Type::Unknown => return None,
      _ => return Some(vec![]),
    };
    let mut signatures = vec![];
    for scope in self.lineage(scope) {
      let functions = self.inference.signatures(scope);
      if !functions.is_empty() {
        if kind == SignatureKind::Call {
          signatures.extend(self.inference.visible_signatures(functions));
        }
        continue;
      }
      let is_class = self.inference.instances.contains_key(&scope);
      let shape = self.inference.shapes.get(&scope)?;
      let has_unknown_base = shape.bases.iter().any(|(_, base)| matches!(base, Base::Unknown));
      if shape.is_open || has_unknown_base || (is_class && kind == SignatureKind::Construct) {
        return None;
      }
      signatures.extend(match kind {
        SignatureKind::Call => &shape.calls,
        SignatureKind::Construct => &shape.constructs,
      });
    }
    Some(signatures)
  }

  /// Whether a value has the signatures of an object type.
  pub(super) fn has_signatures(&mut self, source: &Type, target: usize) -> Option<bool> {
    let mut results = vec![];
    for kind in [SignatureKind::Call, SignatureKind::Construct] {
      let expected = self.signatures_of(&Type::Object(target), kind)?;
      if expected.is_empty() {
        continue;
      }
      let signatures = self.signatures_of(source, kind);
      results.push(signatures.and_then(|signatures| self.has_each_signature(&signatures, &expected)));
    }
    all(results)
  }

  /// Whether each expected signature accepts one of the others.
  pub(super) fn has_each_signature(&mut self, signatures: &[usize], expected: &[usize]) -> Option<bool> {
    if signatures.len() * expected.len() > MAX_TYPES * MAX_TYPES {
      return None;
    }
    all(expected.iter().map(|expected| {
      any(
        signatures
          .iter()
          .map(|signature| self.is_assignable_signature(*signature, *expected, None)),
      )
    }))
  }

  /// Compares two signatures as TypeScript does. `callback` tells that they are parameters of other ones, which it
  /// compares in the other direction.
  fn is_assignable_signature(&mut self, source: usize, target: usize, callback: Option<Callback>) -> Option<bool> {
    self.nested(|symbols| symbols.nested_assignable_signature(source, target, callback))
  }

  fn nested_assignable_signature(&mut self, source: usize, target: usize, callback: Option<Callback>) -> Option<bool> {
    if source == target {
      return Some(true);
    }
    let (from, to) = (
      self.inference.functions[source].clone(),
      self.inference.functions[target].clone(),
    );
    if from.is_abstract && !to.is_abstract {
      return Some(false);
    }
    if from.type_params.is_some() || to.type_params.is_some() {
      return None;
    }
    let (receivers, result) = ([self.receiver(&from), self.receiver(&to)], self.return_type(target));
    let (arguments, expected) = (self.arguments(&from)?, self.arguments(&to)?);
    if self.accepts_functions(target) {
      return Some(true);
    }
    if expected.rest.is_none() && arguments.required() > expected.count() {
      return Some(false);
    }
    // The parameters of a method can also have more special types.
    let is_strict = callback.is_none() && !to.is_method;
    let mut results = vec![];
    if let [Some(source), Some(target)] = receivers
      && !source
        .as_ref()
        .is_some_and(|ty| ty.is_same(&Type::fixed(Literal::Void)))
    {
      results.push(self.is_assignable_parameter(source, target, !is_strict));
    }
    for index in 0..arguments.count().max(expected.count()) {
      let (Some(source), Some(target)) = (arguments.at(index), expected.at(index)) else {
        break;
      };
      let functions = if callback.is_none() {
        self.callbacks(&source, &target)
      } else {
        Some(None)
      };
      let Some(functions) = functions else {
        results.push(None);
        continue;
      };
      results.push(match functions {
        Some([source, target]) => {
          let callback = if is_strict {
            Callback::Strict
          } else {
            Callback::Bivariant
          };
          self.is_assignable_signature(target, source, Some(callback))
        }
        None => self.is_assignable_parameter(source, target, !is_strict && callback.is_none()),
      });
    }
    // Any function can stand for one whose result nobody uses.
    if !result
      .as_ref()
      .is_some_and(|ty| ty.is_any() || ty.is_same(&Type::fixed(Literal::Void)))
    {
      results.push(match self.predicate(&to) {
        Some(expected) => self.has_predicate(source, &expected),
        None => match (self.return_type(source), result) {
          (Some(source), Some(target)) => match self.is_assignable(&source, &target) {
            Some(false) if callback == Some(Callback::Bivariant) => self.is_assignable(&target, &source),
            result => result,
          },
          _ => None,
        },
      });
    }
    all(results)
  }

  /// Whether a function with a parameter of the first type accepts an argument of the second one.
  fn is_assignable_parameter(
    &mut self,
    source: Option<Type>,
    target: Option<Type>,
    is_bivariant: bool,
  ) -> Option<bool> {
    let (source, target) = (source?, target?);
    let result = self.is_assignable(&target, &source);
    if is_bivariant && result != Some(true) {
      any([result, self.is_assignable(&source, &target)])
    } else {
      result
    }
  }

  /// The signatures of two parameters that are functions without a test. TypeScript compares other ones like all types.
  /// The outer option is none if that is not known.
  fn callbacks(&mut self, source: &Option<Type>, target: &Option<Type>) -> Option<Option<[usize; 2]>> {
    let (Some(source), Some(target)) = (source, target) else {
      return Some(None);
    };
    // Both can be missing, or none of them.
    let has = |ty: &Type, value: Literal| ty.has(&Type::fixed(value));
    let is_alike = |value: Literal| has(source, value.clone()) == has(target, value);
    if !is_alike(Literal::Null) || !is_alike(Literal::Undefined) {
      return Some(None);
    }
    let functions = [source, target].map(|ty| self.single_signature(ty));
    let [Some(source), Some(target)] = functions else {
      return Some(None);
    };
    let functions = [source, target];
    let has_test = any(functions.map(|function| self.is_test(function)))?;
    Some((!has_test).then_some(functions))
  }

  /// Whether a function declares or implies a test of a parameter or of `this`, also as an assertion.
  fn is_test(&mut self, function: usize) -> Option<bool> {
    let signature = &self.inference.functions[function];
    if let Some(annotation) = signature.annotation {
      return Some(annotation.is_ts_type_predicate());
    }
    if signature.body.is_none() {
      return Some(false);
    }
    let count = signature.params.len();
    let tests = (0..count).map(|index| Some(self.tested_parameter(function, index)?.1.is_some()));
    any(tests.collect::<Vec<_>>())
  }

  /// The signature of a type that has nothing else.
  fn single_signature(&self, ty: &Type) -> Option<usize> {
    match ty.without_nullish().plain() {
      Type::Function(function) => Some(*function),
      Type::Object(scope) => {
        let shape = self.inference.shapes.get(scope)?;
        let is_plain = shape.kind == Kind::Object
          && !shape.is_open
          && shape.bases.is_empty()
          && shape.computed.is_empty()
          && shape.constructs.is_empty()
          && shape.indexes.is_empty()
          && shape.names.is_empty();
        match shape.calls.as_slice() {
          [function] if is_plain => Some(*function),
          _ => None,
        }
      }
      _ => None,
    }
  }

  /// The test that a signature declares, e.g. `x is string`. An assertion has no result that anything compares.
  fn predicate(&self, signature: &Signature<'a>) -> Option<Predicate<'a>> {
    let TsType::TsTypePredicate(predicate) = signature.annotation? else {
      return None;
    };
    if predicate.asserts {
      return None;
    }
    let param = match &predicate.param_name {
      TsThisTypeOrIdent::Ident(id) => {
        let mut params = signature.params.iter();
        Some(params.position(|param| param.name.as_ref() == Some(&id.sym))?)
      }
      TsThisTypeOrIdent::TsThisType(_) => None,
    };
    Some(Predicate {
      block: signature.block,
      param,
      ty: predicate.type_ann.as_ref().map(|annotation| &*annotation.type_ann),
    })
  }

  /// Whether a function tests the same as another one. TypeScript also finds the test of a function without an
  /// annotation.
  fn has_predicate(&mut self, function: usize, expected: &Predicate<'a>) -> Option<bool> {
    let signature = self.inference.functions[function].clone();
    let ty = match self.predicate(&signature) {
      Some(predicate) if predicate.param != expected.param => return Some(false),
      Some(predicate) => self.type_of(predicate.block, predicate.ty?),
      None if signature.annotation.is_some() || signature.body.is_none() => return Some(false),
      None => {
        let index = expected.param?;
        match self.tested_parameter(function, index)? {
          (tested, Some(ty)) if tested == index => Some(ty),
          _ => return Some(false),
        }
      }
    };
    let expected = self.type_of(expected.block, expected.ty?);
    self.is_assignable(&ty?, &expected?)
  }

  /// The type that a signature asks of `this`. The inner option is an unknown type.
  fn receiver(&mut self, signature: &Signature<'a>) -> Option<Option<Type>> {
    Some(match signature.receiver? {
      Some(annotation) => self.type_of(signature.block, annotation),
      None => Some(Type::Any),
    })
  }

  /// Whether a signature accepts all functions, as `(...args: any[]) => any` does.
  pub(super) fn accepts_functions(&mut self, function: usize) -> bool {
    let signature = self.inference.functions[function].clone();
    if signature.type_params.is_some() {
      return false;
    }
    let receiver = self.receiver(&signature);
    let has_any_receiver = receiver.is_none_or(|ty| ty.is_some_and(|ty| ty.is_any()));
    let result = self.return_type(function);
    has_any_receiver
      && result.is_some_and(|ty| ty.is_any() || ty == Type::Unknown)
      && self.arguments(&signature).is_some_and(|arguments| {
        let rest = arguments.rest.flatten();
        arguments.list.is_empty() && rest.is_some_and(|ty| ty.is_any() || ty.is_never())
      })
  }

  /// The type `Parameters<F>` or `ConstructorParameters<F>`. It is a tuple, even if the function is not known.
  pub(super) fn parameters_type(&mut self, ty: Option<Type>, kind: SignatureKind) -> Option<Type> {
    if let Some(Type::Union(types)) = &ty {
      let types: Vec<_> = types
        .iter()
        .map(|ty| self.parameters_type(Some(ty.clone()), kind))
        .collect();
      return Type::union(types);
    }
    let list = match ty {
      Some(ty) if ty.is_any() => return Some(self.shape(Shape::array(Some(Type::Unknown)))),
      Some(ty) => match self.signatures_of(&ty, kind).as_deref() {
        Some([]) => return Some(Type::never()),
        // TypeScript takes the last one of several.
        Some([.., function]) => self.parameter_list(*function),
        None => None,
      },
      None => None,
    };
    list.or_else(|| {
      Some(self.shape(Shape {
        is_open: true,
        kind: Kind::Tuple,
        ..Default::default()
      }))
    })
  }

  fn parameter_list(&mut self, function: usize) -> Option<Type> {
    let signature = self.inference.functions[function].clone();
    if signature.type_params.is_some() {
      return None;
    }
    let mut parts = vec![];
    for param in &signature.params {
      let ty = match param.annotation {
        Some(annotation) => self.type_of(signature.block, annotation),
        None if signature.body.is_some() => None,
        None => Some(Type::Any),
      };
      parts.push(if param.is_rest {
        Part::Spread(ty?)
      } else if param.is_optional {
        Part::Element(Element::new(ElementKind::Optional, ty))
      } else {
        Part::Element(Element::new(ElementKind::Required, ty))
      });
    }
    self.tuple(parts, false)
  }

  /// The types of the parameters, if the number of them is known.
  fn arguments(&mut self, signature: &Signature<'a>) -> Option<Arguments> {
    let mut arguments = Arguments {
      list: vec![],
      rest: None,
    };
    for param in &signature.params {
      let ty = match param.annotation {
        Some(annotation) => self.type_of(signature.block, annotation),
        // The code around a function can give its parameters a type.
        None if signature.body.is_some() => None,
        None => Some(Type::Any),
      };
      if !param.is_rest {
        let ty = if param.is_optional { Type::optional(ty) } else { ty };
        arguments.list.push(Argument {
          is_optional: param.is_optional,
          ty,
        });
        continue;
      }
      arguments.rest = Some(match ty {
        Some(ty) if ty.is_any() || ty.is_never() => Some(ty),
        Some(Type::Object(scope)) => match self.inference.shapes.get(&scope)?.kind {
          Kind::Array => self.element(&Type::Object(scope)),
          _ => return None,
        },
        _ => return None,
      });
    }
    Some(arguments)
  }
}
