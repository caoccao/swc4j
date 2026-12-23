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

//! What the place of a value says about its type. TypeScript reads an array literal as a tuple if the place is for one, and
//! a pattern that takes a value apart is such a place.

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::declarations::{Field, Kind, Names, Shape};
use super::indexes::Indexes;
use super::lists::Tail;
use super::types::Type;
use crate::symbols::Symbols;

impl<'a> Symbols<'a> {
  /// The type that a pattern asks of its value. A name accepts any value, and a target of an assignment one of its type.
  pub(super) fn pattern_type(&mut self, block: usize, pat: &'a Pat, is_assignment: bool) -> Option<Type> {
    match pat {
      Pat::Array(array) => self.array_pattern_type(block, array, is_assignment),
      Pat::Assign(assign) => {
        let expected = self.pattern_type(block, &assign.left, is_assignment);
        self.initializer(block, &assign.right, Some(expected)).map(Type::widen)
      }
      Pat::Expr(expr) if is_assignment => match expr.unwrap_parens() {
        Expr::Ident(id) => self.target_type(block, id),
        _ => Some(Type::Any),
      },
      Pat::Ident(id) if is_assignment => self.target_type(block, id),
      Pat::Object(object) => self.object_pattern_type(block, object, is_assignment),
      _ => Some(Type::Any),
    }
  }

  /// The type that the target of an assignment asks of the value.
  pub(super) fn assigned_context(&mut self, block: usize, target: &'a AssignTarget) -> Option<Option<Type>> {
    match target {
      AssignTarget::Pat(AssignTargetPat::Array(array)) => Some(self.array_pattern_type(block, array, true)),
      AssignTarget::Pat(AssignTargetPat::Object(object)) => Some(self.object_pattern_type(block, object, true)),
      AssignTarget::Simple(SimpleAssignTarget::Ident(id)) => Some(self.target_type(block, id)),
      _ => None,
    }
  }

  fn target_type(&mut self, block: usize, id: &'a Ident) -> Option<Type> {
    let id = self.binding(block, id)?;
    self.declared(&id)
  }

  pub(super) fn array_pattern_type(&mut self, block: usize, array: &'a ArrayPat, is_assignment: bool) -> Option<Type> {
    let has_rest = matches!(array.elems.last(), Some(Some(Pat::Rest(_))));
    let elements = &array.elems[..array.elems.len() - usize::from(has_rest)];
    if elements.is_empty() {
      return Some(self.shape(Shape::array(Some(Type::Any))));
    }
    let types: Vec<_> = elements
      .iter()
      .map(|pat| match pat {
        Some(pat) => self.pattern_type(block, pat, is_assignment),
        None => Some(Type::Any),
      })
      .collect();
    let tail = has_rest.then(|| Tail {
      ends: vec![],
      rest: Some(Type::Any),
    });
    Some(self.shape(Shape {
      tail,
      ..Shape::tuple(types)
    }))
  }

  pub(super) fn object_pattern_type(
    &mut self,
    block: usize,
    object: &'a ObjectPat,
    is_assignment: bool,
  ) -> Option<Type> {
    let mut shape = Shape::object();
    for prop in &object.props {
      let (name, ty) = match prop {
        ObjectPatProp::Assign(assign) => {
          let ty = match assign.value.as_deref() {
            Some(default) => self.expression_type(block, default).map(Type::widen),
            None if is_assignment => self.target_type(block, &assign.key),
            None => Some(Type::Any),
          };
          (assign.key.sym.clone(), ty)
        }
        ObjectPatProp::KeyValue(pair) => {
          let Names::Known(name) = self.object_key(block, &pair.key) else {
            continue;
          };
          (name, self.pattern_type(block, &pair.value, is_assignment))
        }
        ObjectPatProp::Rest(_) => {
          shape.indexes = Indexes::of_strings(Field::Known(Some(Type::Any)));
          continue;
        }
      };
      shape.names.insert(name, Field::Known(ty));
    }
    Some(self.shape(shape))
  }

  /// Whether a value for this type is a tuple. An object with a first element or a known length counts, too.
  pub(super) fn is_tuple_like(&mut self, ty: &Type) -> bool {
    let first: Atom = "0".into();
    ty.members().iter().any(|ty| {
      let Type::Object(scope) = ty.plain() else {
        return false;
      };
      self.lineage(*scope).into_iter().any(|scope| {
        let shape = self.inference.shapes.get(&scope);
        shape.is_some_and(|shape| shape.kind == Kind::Tuple || shape.names.contains_key(&first))
      })
    })
  }
}
