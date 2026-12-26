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

//! What an iterator gives and takes: the values that it yields, its result, and the argument of `next()`. TypeScript keeps
//! these three types apart, also for `yield*`, which passes all of them on.

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::contexts::ResultContext;
use super::declarations::{FunctionBody, Property};
use super::flow::address;
use super::signatures::SignatureKind;
use super::types::{Literal, Type, UniqueSymbol};
use crate::symbols::Symbols;

/// The types of an iterator. Each of them can be unknown.
pub(super) struct Iteration {
  pub next: Option<Type>,
  pub returned: Option<Type>,
  pub yielded: Option<Type>,
}

impl Iteration {
  fn any() -> Self {
    Self {
      next: Some(Type::Any),
      returned: Some(Type::Any),
      yielded: Some(Type::Any),
    }
  }

  /// An iterator of an array, a string, a map or a set. It has no result and ignores the argument of `next()`.
  fn built_in(element: Option<Type>) -> Self {
    Self {
      next: Some(Type::Unknown),
      returned: Some(Type::fixed(Literal::Undefined)),
      yielded: element,
    }
  }
}

/// Which iterators a value has.
#[derive(Clone, Copy, PartialEq)]
enum Timing {
  Async,
  Sync,
}

impl Timing {
  fn symbol(self) -> Atom {
    let name = match self {
      Self::Async => "asyncIterator",
      Self::Sync => "iterator",
    };
    UniqueSymbol::WellKnown(name.into()).name()
  }

  /// The types of an interface of the library that describes an iterator, or an object that has one.
  fn of_library(self, name: &str, args: &[Option<Type>]) -> Option<Iteration> {
    match (self, name) {
      (Self::Sync, "ArrayIterator" | "MapIterator" | "RegExpStringIterator" | "SetIterator" | "StringIterator") => {
        Some(Iteration::built_in(args.first()?.clone()))
      }
      (Self::Sync, "Generator" | "Iterable" | "IterableIterator" | "Iterator" | "IteratorObject")
      | (
        Self::Async,
        "AsyncGenerator" | "AsyncIterable" | "AsyncIterableIterator" | "AsyncIterator" | "AsyncIteratorObject",
      ) => {
        let [yielded, returned, next] = args else { return None };
        Some(Iteration {
          next: next.clone(),
          returned: returned.clone(),
          yielded: yielded.clone(),
        })
      }
      _ => None,
    }
  }
}

impl<'a> Symbols<'a> {
  /// What `for...of` or `yield*` gets from a value and gives to it. Async code prefers an async iterator, and otherwise
  /// waits for the values of a synchronous one. The result is none if nothing is known.
  pub(super) fn iteration(&mut self, ty: &Type, is_async: bool) -> Option<Iteration> {
    if let Type::Union(types) = ty.plain() {
      let parts = types.iter().map(|ty| self.iteration(ty, is_async));
      let parts = parts.collect::<Option<Vec<_>>>()?;
      return Some(Iteration {
        next: self.intersection(parts.iter().map(|part| part.next.clone())),
        returned: Type::union(parts.iter().map(|part| part.returned.clone())),
        yielded: Type::union(parts.iter().map(|part| part.yielded.clone())),
      });
    }
    if ty.is_any() {
      return Some(Iteration::any());
    }
    if !is_async {
      return self.iterable_types(ty, Timing::Sync);
    }
    if let Some(iteration) = self.iterable_types(ty, Timing::Async) {
      return Some(iteration);
    }
    let iteration = self.iterable_types(ty, Timing::Sync)?;
    Some(self.awaited_iteration(iteration))
  }

  fn awaited_iteration(&mut self, iteration: Iteration) -> Iteration {
    let mut awaited = |ty: Option<Type>| self.awaited_type(&ty?);
    Iteration {
      returned: awaited(iteration.returned),
      yielded: awaited(iteration.yielded),
      ..iteration
    }
  }

  /// The types of the async or the synchronous iterator that a value has.
  pub(super) fn iterable(&mut self, ty: &Type, is_async: bool) -> Option<Iteration> {
    self.iterable_types(ty, if is_async { Timing::Async } else { Timing::Sync })
  }

  fn iterable_types(&mut self, ty: &Type, timing: Timing) -> Option<Iteration> {
    if let Type::Library(library) = ty.plain()
      && library.name != "AsyncIterator"
      && library.name != "Iterator"
      && let Some(iteration) = timing.of_library(&library.name, &library.args)
    {
      return Some(self.resolved_iteration(iteration, timing));
    }
    if timing == Timing::Sync {
      match ty.plain() {
        Type::Literal(Literal::String(_) | Literal::Surrogate(_), _) | Type::String | Type::Template(_) => {
          return Some(Iteration::built_in(Some(Type::String)));
        }
        Type::Object(scope) => {
          let shape = self.inference.shapes.get(scope)?;
          let list = if shape.is_list() || shape.element.is_some() {
            Some(*scope)
          } else {
            // An interface or a class can extend an array. An intersection can have several of them.
            match self.lists_of(*scope).as_slice() {
              [] => None,
              [list] => Some(*list),
              _ => return None,
            }
          };
          if let Some(list) = list {
            let element = self.element(&Type::Object(list));
            return Some(Iteration::built_in(element));
          }
        }
        _ => {}
      }
    }
    self.nested(|symbols| {
      let method = symbols.member(ty, &timing.symbol())?;
      if method.is_any() {
        return Some(Iteration::any());
      }
      let mut iterators = vec![];
      for function in symbols.signatures_of(&method, SignatureKind::Call)? {
        let params = &symbols.inference.functions[function].params;
        if params.iter().all(|param| param.is_optional || param.is_rest) {
          let function = symbols.base_signature(function)?;
          iterators.push(symbols.return_type(function));
        }
      }
      if iterators.is_empty() {
        return None;
      }
      let iterator = symbols.intersection(iterators)?;
      symbols.iterator_types(&iterator, timing)
    })
  }

  /// The values of an async iterator are never promises.
  fn resolved_iteration(&mut self, iteration: Iteration, timing: Timing) -> Iteration {
    match timing {
      Timing::Async => self.awaited_iteration(iteration),
      Timing::Sync => iteration,
    }
  }

  /// The types of an iterator, which follow from its methods.
  fn iterator_types(&mut self, ty: &Type, timing: Timing) -> Option<Iteration> {
    if ty.is_any() {
      return Some(Iteration::any());
    }
    if let Type::Library(library) = ty.plain()
      && let Some(iteration) = timing.of_library(&library.name, &library.args)
    {
      return Some(self.resolved_iteration(iteration, timing));
    }
    if matches!(ty.plain(), Type::Object(scope) if self.is_intersection(*scope)) {
      return None;
    }
    let (mut yielded, mut returned) = (vec![], vec![]);
    let mut next = Some(Type::Unknown);
    for name in ["next", "return", "throw"] {
      let is_next = name == "next";
      let method = match self.iterator_member(ty, name) {
        Property::Known(method) if is_next => method,
        Property::Known(method) => method.without_nullish(),
        Property::Missing if !is_next => continue,
        Property::Unknown if !is_next => {
          // An unknown method can add values and a result.
          yielded.push(None);
          returned.push(None);
          continue;
        }
        _ => return None,
      };
      if method.is_any() {
        if is_next {
          return Some(Iteration::any());
        }
        yielded.push(Some(Type::Any));
        returned.push(Some(Type::Any));
        continue;
      }
      let (mut arguments, mut results) = (vec![], vec![]);
      for function in self.signatures_of(&method, SignatureKind::Call)? {
        if !self.inference.functions[function].params.is_empty() {
          arguments.push(self.first_argument(function).flatten());
        }
        let function = self.base_signature(function)?;
        results.push(self.return_type(function));
      }
      if results.is_empty() {
        if is_next {
          return None;
        }
        continue;
      }
      match name {
        "next" if !arguments.is_empty() => next = Type::union(arguments),
        "return" => {
          let argument = Type::union(arguments);
          returned.push(match timing {
            Timing::Async => argument.and_then(|ty| self.awaited_type(&ty)),
            Timing::Sync => argument,
          });
        }
        _ => {}
      }
      let mut result = Type::union(results);
      if timing == Timing::Async {
        result = result.and_then(|ty| self.awaited_type(&ty));
      }
      let (value, end) = match result {
        Some(result) => self.result_types(&result),
        None => (None, None),
      };
      yielded.push(value);
      returned.push(end);
    }
    Some(Iteration {
      next,
      returned: Type::union(returned),
      yielded: Type::union(yielded),
    })
  }

  fn iterator_member(&mut self, ty: &Type, name: &str) -> Property {
    match self.object_of(ty) {
      Some(scope) => self.find_property(scope, &name.into()),
      None => Property::Unknown,
    }
  }

  /// The type of the objects that a generator without a declared type creates.
  pub(super) fn generator_type(
    &mut self,
    block: usize,
    body: FunctionBody<'a>,
    returned: Option<Type>,
  ) -> Option<Type> {
    let is_async = body.is_async();
    let yields = self.flow.functions.get(&body.address())?.yields.clone();
    let (mut elements, mut arguments) = (vec![], vec![]);
    let expected = match self.contextual_yield(block, body) {
      ResultContext::Type(ty) => Some(ty),
      ResultContext::None | ResultContext::Own => None,
    };
    for value in yields {
      let ty = match value.expr.arg.as_deref() {
        Some(arg) => self.initializer(block, arg, expected.clone().filter(|_| !value.expr.delegate)),
        None => Some(Type::fixed(Literal::Undefined)),
      };
      if value.expr.delegate {
        let iteration = ty.and_then(|ty| self.iteration(&ty, is_async));
        let (yielded, next) = iteration.map_or((None, None), |iteration| (iteration.yielded, iteration.next));
        elements.push(yielded);
        arguments.push(next);
        continue;
      }
      elements.push(ty);
      // Nothing uses the result of a `yield` without a place for it.
      if let Some(destination) = &value.destination {
        arguments.extend(self.destination_type(block, destination));
      }
    }
    if is_async {
      let awaited = elements.into_iter().map(|ty| self.awaited_type(&ty?));
      elements = awaited.collect();
    }
    // Only a single literal gets a wider type.
    let widen = |ty: Type| if ty.is_unit() { ty.widen() } else { ty.fix() };
    let yielded = self.union_of_results(elements);
    let yielded = match expected {
      Some(None) => yielded.filter(|ty| !ty.is_unit() || ty.clone().fix() == *ty),
      expected => yielded.map(|ty| {
        let ty = self.returned_literal_type(ty, expected.flatten().as_ref());
        self.normalized(ty)
      }),
    };
    let next = if arguments.is_empty() {
      Some(Type::Unknown)
    } else {
      self.intersection(arguments).map(widen)
    };
    let name = if is_async { "AsyncGenerator" } else { "Generator" };
    self.library_type(&name.into(), &[yielded, returned, next])
  }

  /// The type of `yield` as an expression: the argument of `next()`, or the result of the iterator after `yield*`.
  pub(super) fn yield_type(&mut self, block: usize, value: &'a YieldExpr) -> Option<Type> {
    let generator = *self.flow.generators.get(&address(value))?;
    let is_async = generator.is_async();
    if value.delegate {
      let ty = self.expression_type(block, value.arg.as_deref()?)?;
      return self.iteration(&ty, is_async)?.returned;
    }
    if let Some(annotation) = generator.return_type() {
      let ty = self.type_of(block, annotation)?;
      let iteration = self.iteration(&ty, is_async);
      let timing = if is_async { Timing::Async } else { Timing::Sync };
      return iteration.or_else(|| self.iterator_types(&ty, timing))?.next;
    }
    // The place of a function expression can declare its type.
    (!self.flow.positions.contains_key(&generator.address())).then_some(Type::Any)
  }

  /// The value and the end in the result of a method of an iterator, which its property `done` tells apart.
  fn result_types(&mut self, result: &Type) -> (Option<Type>, Option<Type>) {
    if result.is_any() {
      return (Some(Type::Any), Some(Type::Any));
    }
    let (mut yielded, mut returned) = (vec![], vec![]);
    for part in result.members() {
      let value = match self.iterator_member(part, "value") {
        Property::Known(ty) => Some(ty),
        Property::Missing => Some(Type::fixed(Literal::Undefined)),
        Property::Unknown => None,
      };
      let done = match self.iterator_member(part, "done") {
        Property::Known(ty) => Some(ty),
        // Such a result is not the last one.
        Property::Missing => Some(Type::fixed(Literal::Boolean(false))),
        Property::Unknown => None,
      };
      for (is_done, types) in [(false, &mut yielded), (true, &mut returned)] {
        let is_done = Type::fixed(Literal::Boolean(is_done));
        match done.as_ref().and_then(|done| self.is_assignable(&is_done, done)) {
          Some(true) => types.push(value.clone()),
          Some(false) => {}
          None => types.push(None),
        }
      }
    }
    if returned.is_empty() {
      returned.push(Some(Type::fixed(Literal::Void)));
    }
    (Type::union(yielded), Type::union(returned))
  }
}
