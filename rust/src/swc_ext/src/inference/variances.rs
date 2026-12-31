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
//! In which direction TypeScript compares the arguments of two types with the same generic declaration. It finds that out by a
//! comparison of the declaration with two types of which one belongs to the other. Only if the arguments do not tell
//! everything, the members of the types decide.

use std::rc::Rc;

use swc_ecma_ast::*;

use super::declarations::{Relation, TypeName};
use super::open_types::{Marker, Marks};
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// How a type changes with one of its type parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Variance {
  /// Whether the type for a wider argument belongs to the one for a narrower argument.
  backward: bool,
  /// Whether the type for a narrower argument belongs to the one for a wider argument.
  forward: bool,
  /// Whether only the same argument tells that the types are the same. The members also count.
  is_unmeasurable: bool,
  /// Whether the members also count, because the arguments do not tell everything.
  is_unreliable: bool,
  /// Whether the type parameter changes anything.
  is_used: bool,
}

/// The variances of a declaration while they are computed, and after that.
#[derive(Clone)]
pub(crate) enum Variances {
  Current,
  Known(Option<Rc<[Variance]>>),
}

impl Variance {
  const CONTRAVARIANT: Self = Self::new(false, true);
  const COVARIANT: Self = Self::new(true, false);
  const INVARIANT: Self = Self::new(false, false);

  const fn new(forward: bool, backward: bool) -> Self {
    Self {
      backward,
      forward,
      is_unmeasurable: false,
      is_unreliable: false,
      is_used: true,
    }
  }
}

/// The result of a comparison of type arguments.
pub(super) enum Relationship {
  /// The arguments decide.
  Known(bool),
  /// The members decide.
  Members,
  /// Nothing tells how the declaration uses the arguments.
  Unknown,
}

impl<'a> Symbols<'a> {
  /// Whether the arguments of a generic alias, interface or class belong to other ones for the same declaration.
  pub(super) fn compare_by_variance(
    &mut self,
    id: &Id,
    source: &[Option<Type>],
    target: &[Option<Type>],
    is_part: bool,
  ) -> Relationship {
    let Some(variances) = self.variances(id) else {
      return Relationship::Unknown;
    };
    let [source, target] = [source, target].map(|args| self.complete_arguments(id, args));
    let mut result = Some(true);
    let mut has_void = false;
    for (variance, (source, target)) in variances.iter().zip(source.iter().zip(&target)) {
      if !variance.is_used {
        continue;
      }
      let (Some(source), Some(target)) = (source, target) else {
        result = result.filter(|result| !result);
        continue;
      };
      has_void |= variance.forward && !variance.backward && target.is_same(&Type::fixed(Literal::Void));
      let forward = |symbols: &mut Self| symbols.is_assignable_argument(source, target, is_part);
      let backward = |symbols: &mut Self| symbols.is_assignable_argument(target, source, is_part);
      let is_related = match (variance.forward, variance.backward) {
        _ if variance.is_unmeasurable => self.is_identical(source, target),
        (true, false) => forward(self),
        (false, true) => backward(self),
        (true, true) => super::relations::any([backward(self), forward(self)]),
        (false, false) => super::relations::all([forward(self), backward(self)]),
      };
      match is_related {
        Some(true) => {}
        Some(false) => result = Some(false),
        None => result = result.filter(|result| !result),
      }
    }
    let is_unclear = |variance: &Variance| variance.is_unmeasurable || variance.is_unreliable;
    let has_members = has_void || variances.iter().any(is_unclear);
    match result {
      Some(false) if has_members => Relationship::Members,
      Some(is_related) => Relationship::Known(is_related),
      None => Relationship::Unknown,
    }
  }

  /// The arguments of an alias, also the ones that the program leaves out.
  fn complete_arguments(&mut self, id: &Id, args: &[Option<Type>]) -> Vec<Option<Type>> {
    let mut args = args.to_vec();
    if let Some(TypeName::Alias(block, alias)) = self.inference.type_names.get(id)
      && let Some(params) = &alias.type_params
      && args.len() < params.params.len()
    {
      let scope = self.apply(*block, params, &args);
      let rest = params.params[args.len()..].iter();
      args.extend(rest.map(|param| self.type_argument(scope, &param.name.to_id()).flatten()));
    }
    args
  }

  /// The variances of the type parameters of a declaration. The name of a class is the one of its first type parameter.
  fn variances(&mut self, id: &Id) -> Option<Rc<[Variance]>> {
    match self.inference.variances.get(id) {
      Some(Variances::Known(variances)) => return variances.clone(),
      // TypeScript only counts the uses outside of the recursion. A comparison is not final then.
      Some(Variances::Current) => {
        self.inference.open.is_provisional = true;
        return Some(Rc::new([]));
      }
      None => {}
    }
    self.inference.variances.insert(id.clone(), Variances::Current);
    let variances = self.declaration(|symbols| symbols.declared_variances(id)).map(Rc::from);
    let known = Variances::Known(variances.clone());
    self.inference.variances.insert(id.clone(), known);
    variances
  }

  /// The lists of type parameters of a declaration, which can have several parts, and the scope around the first one.
  fn declared_parameters(&mut self, id: &Id) -> Option<(usize, Vec<&'a TsTypeParamDecl>)> {
    let interface = match self.inference.type_names.get(id) {
      Some(TypeName::Alias(block, alias)) => return Some((*block, vec![alias.type_params.as_deref()?])),
      Some(TypeName::Interface(scope)) => Some(*scope),
      _ => None,
    };
    let class = match interface {
      Some(scope) => self.inference.merged_classes.get(&scope).copied(),
      None => self.inference.class_of_parameter.get(id).copied(),
    };
    let interface = interface.or_else(|| self.inference.interface_of_class.get(&class?).copied());
    let mut params = vec![];
    let mut block = None;
    if let Some(class) = class {
      block = self.inference.classes.get(&class).map(|(block, _)| *block);
      params.extend(self.inference.class_params.get(&class).copied());
    }
    for (scope, interface) in interface
      .and_then(|scope| self.inference.interfaces.get(&scope))
      .into_iter()
      .flatten()
    {
      block.get_or_insert(*scope);
      params.extend(interface.type_params.as_deref());
    }
    Some((block?, params))
  }

  fn declared_variances(&mut self, id: &Id) -> Option<Vec<Variance>> {
    let (block, declarations) = self.declared_parameters(id)?;
    let params = *declarations.first()?;
    let own: Vec<_> = params
      .params
      .iter()
      .map(|param| Some(Type::Parameter(param.name.to_id())))
      .collect();
    let mut variances = vec![];
    for index in 0..params.params.len() {
      // Each part of the declaration can have a modifier.
      let written = declarations.iter().filter_map(|params| params.params.get(index));
      let (is_in, is_out) = written.fold((false, false), |(is_in, is_out), param| {
        (is_in || param.is_in, is_out || param.is_out)
      });
      variances.push(match (is_in, is_out) {
        (true, true) => Variance::INVARIANT,
        (true, false) => Variance::CONTRAVARIANT,
        (false, true) => Variance::COVARIANT,
        (false, false) => {
          let root = self.parameter_scope(block, params);
          self.with_open_types(root, |symbols| symbols.measured_variance(id, &own, index))?
        }
      });
    }
    Some(variances)
  }

  /// Compares the type for two arguments of which one belongs to the other.
  fn measured_variance(&mut self, id: &Id, own: &[Option<Type>], index: usize) -> Option<Variance> {
    let marks = std::mem::take(&mut self.inference.open.marks);
    // Nothing is assumed about the types of the comparisons around this one.
    let comparisons = std::mem::take(&mut self.inference.comparisons);
    let assumed = self.inference.assumed;
    let is_provisional = self.inference.open.is_provisional;
    let result = self.compared_markers(id, own, index);
    self.inference.open.is_provisional = is_provisional;
    self.inference.assumed = assumed;
    self.inference.comparisons = comparisons;
    let Marks {
      is_unmeasurable,
      is_unreliable,
    } = std::mem::replace(&mut self.inference.open.marks, marks);
    let (forward, backward, is_used) = result?;
    Some(Variance {
      backward,
      forward,
      is_unmeasurable,
      is_unreliable,
      is_used,
    })
  }

  fn compared_markers(&mut self, id: &Id, own: &[Option<Type>], index: usize) -> Option<(bool, bool, bool)> {
    let [narrow, wide] = [Marker::Narrow, Marker::Wide].map(|marker| self.marked_type(id, own, index, marker));
    let (narrow, wide) = (narrow?, wide?);
    let forward = self.is_related(Relation::Assignable, &narrow, &wide)?;
    let backward = self.is_related(Relation::Assignable, &wide, &narrow)?;
    let is_used = !(forward && backward) || {
      let other = self.marked_type(id, own, index, Marker::Other)?;
      !self.is_related(Relation::Assignable, &other, &wide)?
    };
    Some((forward, backward, is_used))
  }

  /// The type of a declaration with one of the markers for a type parameter. Its own arguments decide nothing.
  fn marked_type(&mut self, id: &Id, own: &[Option<Type>], index: usize, marker: Marker) -> Option<Type> {
    let mut args = own.to_vec();
    args[index] = Some(marker.ty());
    let ty = match self.inference.class_of_parameter.get(id).copied() {
      Some(class) => self.instance(class, args),
      None => self.named_type(id, args),
    }?;
    self.inference.open.markers.insert(ty.clone());
    Some(ty)
  }
}
