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

use std::rc::Rc;

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::declarations::{Field, Kind, Names, Property, Shape};
use super::indexes::Indexes;
use super::lists::Tail;
use super::signatures::SignatureKind;
use super::types::Type;
use crate::symbols::Symbols;

/// A call with its arguments.
#[derive(Clone, Copy)]
pub(crate) struct Call<'a> {
  pub args: &'a [ExprOrSpread],
  pub callee: &'a Expr,
  pub is_new: bool,
}

/// Where a value goes. The type of this place tells what a generator expects as the result of `yield`.
pub(crate) enum Destination<'a> {
  /// A variable or an assertion with a type.
  Annotation(&'a TsType),
  /// The argument with this index.
  Argument(Call<'a>, usize),
  Assigned(&'a AssignTarget),
  /// `await` for the value of another place.
  Awaited(Rc<Destination<'a>>),
  /// An element of an array literal.
  Element(Rc<Destination<'a>>, usize),
  /// The second operand of `a || b`, which gets the type of the first one.
  Operand(&'a Expr),
  /// A declaration without a type that takes the value apart.
  Pattern(&'a Pat),
  /// A property of an object literal.
  Property(Rc<Destination<'a>>, &'a PropName),
  /// A place whose type nothing reads.
  Unknown,
}

/// Whether a pattern has a default value, also for one of its parts.
fn has_defaults(pat: &Pat) -> bool {
  match pat {
    Pat::Array(array) => array.elems.iter().flatten().any(has_defaults),
    Pat::Assign(_) => true,
    Pat::Object(object) => object.props.iter().any(|prop| match prop {
      ObjectPatProp::Assign(assign) => assign.value.is_some(),
      ObjectPatProp::KeyValue(pair) => has_defaults(&pair.value),
      ObjectPatProp::Rest(rest) => has_defaults(&rest.arg),
    }),
    Pat::Rest(rest) => has_defaults(&rest.arg),
    Pat::Expr(_) | Pat::Ident(_) | Pat::Invalid(_) => false,
  }
}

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

  /// The type that a place asks of its value. The outer option is none if it asks for nothing, and the inner one if that is
  /// not known.
  pub(super) fn destination_type(&mut self, block: usize, destination: &Destination<'a>) -> Option<Option<Type>> {
    match destination {
      Destination::Annotation(annotation) => Some(self.type_of(block, annotation)),
      Destination::Argument(call, index) => Some(self.argument_type(block, *call, *index)),
      Destination::Assigned(target) => match target {
        AssignTarget::Simple(SimpleAssignTarget::Member(member)) => {
          let object = self.expression_type(block, &member.obj);
          Some(object.and_then(|object| self.target_member(block, &object, &member.prop)))
        }
        target => self.assigned_context(block, target).or(Some(None)),
      },
      Destination::Awaited(place) => {
        let ty = self.destination_type(block, place)?;
        let ty = ty.and_then(|ty| self.awaited_type(&ty));
        let promise = self.library_type(&"PromiseLike".into(), std::slice::from_ref(&ty));
        Some(Type::union([ty, promise]))
      }
      Destination::Element(place, index) => {
        let ty = self.destination_type(block, place)?;
        self.part_of_destination(ty, |symbols, ty| {
          if let Type::Object(scope) = ty.plain() {
            let index = index.to_string().into();
            return match symbols.find_property(*scope, &index) {
              Property::Known(ty) => Some(Some(ty)),
              Property::Missing => None,
              Property::Unknown => Some(None),
            };
          }
          symbols.iteration(ty, false).map(|iteration| iteration.yielded)
        })
      }
      Destination::Operand(operand) => Some(self.expression_type(block, operand)),
      // The default values of a pattern change what it asks for.
      Destination::Pattern(pat) => Some(self.pattern_type(block, pat, false).filter(|_| !has_defaults(pat))),
      Destination::Property(place, key) => {
        let ty = self.destination_type(block, place)?;
        let Names::Known(name) = self.object_key(block, key) else {
          return Some(None);
        };
        self.part_of_destination(ty, |symbols, ty| {
          let scope = symbols.object_of(ty)?;
          match symbols.find_property(scope, &name) {
            Property::Known(ty) => Some(Some(ty)),
            Property::Missing => None,
            Property::Unknown => Some(None),
          }
        })
      }
      Destination::Unknown => Some(None),
    }
  }

  /// Read a part of each type that a place accepts, as far as it has the part.
  fn part_of_destination(
    &mut self,
    ty: Option<Type>,
    mut part: impl FnMut(&mut Self, &Type) -> Option<Option<Type>>,
  ) -> Option<Option<Type>> {
    let Some(ty) = ty else { return Some(None) };
    if ty.is_any() {
      return Some(Some(ty));
    }
    let mut types = vec![];
    for ty in ty.members() {
      types.extend(part(self, ty));
    }
    (!types.is_empty()).then(|| Type::union(types))
  }

  /// The declared type of a member that an assignment writes.
  fn target_member(&mut self, block: usize, object: &Type, prop: &'a MemberProp) -> Option<Type> {
    let name = match prop {
      MemberProp::Computed(key) => match self.names(block, &key.expr) {
        Names::Known(name) => name,
        _ => return None,
      },
      MemberProp::Ident(name) => return self.named_member(object, &name.sym),
      MemberProp::PrivateName(_) => return None,
    };
    self.member(object, &name)
  }

  /// The type of a parameter without a type of its own, which follows from the place of the function.
  pub(super) fn contextual_parameter(&mut self, function: usize, index: usize) -> Option<Type> {
    let (block, place) = self.flow.function_places.get(&function)?.clone();
    let ty = self.destination_type(block, &place)??.without_nullish();
    let functions = self.signatures_of(&ty, SignatureKind::Call)?;
    let [function] = functions.as_slice() else { return None };
    let signature = self.inference.functions[*function].clone();
    if signature.type_params.is_some() {
      return None;
    }
    let ty = self.arguments(&signature)?.at(index)??;
    let has_parameter = ty.members().iter().any(|ty| matches!(ty, Type::Parameter(_)));
    (!has_parameter).then_some(ty)
  }

  /// The type of the parameter for an argument.
  fn argument_type(&mut self, block: usize, call: Call<'a>, index: usize) -> Option<Type> {
    let Call { args, callee, is_new } = call;
    if args.iter().any(|arg| arg.spread.is_some()) {
      return None;
    }
    let ty = self.expression_type(block, callee)?;
    if ty.is_any() {
      return Some(Type::Any);
    }
    let kind = if is_new {
      SignatureKind::Construct
    } else {
      SignatureKind::Call
    };
    let functions = self.signatures_of(&ty, kind)?;
    let function = match functions.as_slice() {
      [function] => *function,
      functions => self.applicable_overload(block, functions, args, index)?,
    };
    let mut signature = self.inference.functions[function].clone();
    if let Some(params) = signature.type_params.take() {
      // The arguments tell the type parameters, which only matter if the parameter depends on them.
      signature.block = self.parameter_scope(signature.block, params);
    }
    let ty = self.arguments(&signature)?.at(index)??;
    let has_parameter = ty.members().iter().any(|ty| matches!(ty, Type::Parameter(_)));
    (!has_parameter).then_some(ty)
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
