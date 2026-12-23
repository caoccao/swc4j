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

use super::declarations::{Base, Kind, Signature};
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
      Type::Branded(..) | Type::Global(_) | Type::Method(..) | Type::Other | Type::Parameter(_) => return None,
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
          .map(|signature| self.is_assignable_signature(*signature, *expected)),
      )
    }))
  }

  fn is_assignable_signature(&mut self, source: usize, target: usize) -> Option<bool> {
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
    let (arguments, expected) = (self.arguments(&from)?, self.arguments(&to)?);
    let result = self.return_type(target);
    // `(...args: any[]) => any` accepts every function.
    if expected.list.is_empty()
      && let Some(Some(rest)) = &expected.rest
      && (rest.is_any() || rest.is_never())
      && result.as_ref().is_some_and(|ty| ty.is_any() || *ty == Type::Unknown)
    {
      return Some(true);
    }
    if expected.rest.is_none() && arguments.required() > expected.count() {
      return Some(false);
    }
    let mut results = vec![];
    for index in 0..arguments.count().max(expected.count()) {
      let (Some(source), Some(target)) = (arguments.at(index), expected.at(index)) else {
        break;
      };
      let (Some(source), Some(target)) = (source, target) else {
        results.push(None);
        continue;
      };
      let result = self.is_assignable(&target, &source);
      results.push(if to.is_method && result != Some(true) {
        // Another rule applies to callbacks.
        let is_function = |ty: &Type| {
          ty.members()
            .iter()
            .any(|ty| matches!(ty, Type::Function(_) | Type::Object(_)))
        };
        let is_reverse = self.is_assignable(&source, &target);
        if is_function(&source) && is_function(&target) && is_reverse != Some(false) {
          None
        } else {
          any([result, is_reverse])
        }
      } else {
        result
      });
    }
    // Any function can stand for one whose result nobody uses.
    if !result
      .as_ref()
      .is_some_and(|ty| ty.is_any() || ty.is_same(&Type::fixed(Literal::Void)))
    {
      let is_test = |signature: &Signature| signature.annotation.is_some_and(|ty| ty.is_ts_type_predicate());
      results.push(match (is_test(&from), is_test(&to)) {
        (true, true) => None,
        (false, true) => Some(false),
        _ => match (self.return_type(source), result) {
          (Some(source), Some(target)) => self.is_assignable(&source, &target),
          _ => None,
        },
      });
    }
    all(results)
  }

  /// The types of the parameters, if the number of them is known.
  fn arguments(&mut self, signature: &Signature<'a>) -> Option<Arguments> {
    let mut arguments = Arguments {
      list: vec![],
      rest: None,
    };
    for param in &signature.params {
      if param.name.as_ref().is_some_and(|name| name == "this") {
        continue;
      }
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
