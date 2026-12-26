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
//! Finds the object `T` for a value whose place is a mapped type such as `Readonly<T>` or `{ [K in keyof T]: Box<T[K]> }`.
//! TypeScript reads the mapped type backwards for each property of the value.

use swc_ecma_ast::*;

use super::annotations::{key_operand, type_name, without_parens};
use super::argument_places::{CopiedList, PlacePart};
use super::arguments::{has_key_type, stand_in};
use super::candidates::{Candidates, is_nullish};
use super::declarations::{Field, Shape};
use super::flow::address;
use super::indexes::Indexes;
use super::lists::{Element, ElementKind, Part};
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// A mapped type for the keys of a type parameter.
pub(super) struct Mapping<'a> {
  /// Whether the mapped type has a question mark itself, and not only the one that its object is made of.
  adds_optional: bool,
  /// The same for `readonly`.
  adds_readonly: bool,
  /// Whether all of its properties can be missing.
  is_optional: bool,
  is_readonly: bool,
  /// Whether the object is `NoInfer<T>`, about which no value tells anything.
  pub is_blocked: bool,
  /// Whether its declaration uses `keyof T` itself, unlike the one of `Pick<T, K>`.
  is_direct: bool,
  /// Whether it is a type such as `Pick<T, keyof T>` with members that no code can change, or made of one.
  has_fixed_pick: bool,
  /// Whether it is a type such as `Pick<T, keyof T>`, or made of one.
  has_pick: bool,
  /// Whether its object has only some keys, e.g. for `Partial<Pick<T, K>>`. A type parameter such as `const T` is an
  /// ordinary one there.
  has_picked_object: bool,
  /// The type parameter for the keys, e.g. `K` in `Pick<T, K>`.
  pub keys: Option<&'a TsType>,
  /// The object with the keys.
  pub parameter: Id,
  /// The type of the values and its scope, unless they are the ones of the object. The name stands for the type of one value.
  template: Option<(usize, &'a TsType, Id)>,
  /// The name of the object in the template.
  object: Option<Id>,
}

impl Mapping<'_> {
  /// What the mapped type says about a list.
  pub fn place_part(&self) -> PlacePart {
    PlacePart::Copy(CopiedList {
      is_blocked: self.is_blocked,
      is_const: false,
      is_mapped: true,
      is_optional: self.is_optional,
      is_pick: self.has_pick || self.keys.is_some(),
      is_readonly: self.is_readonly,
      name: self.parameter.clone(),
    })
  }

  /// Whether its members have the types of the object.
  pub fn is_plain(&self) -> bool {
    self.template.is_none()
  }
}

impl<'a> Symbols<'a> {
  /// Whether the arguments for a mapped type stay as they are, as with `as const`.
  pub(super) fn is_const_mapping(&self, mapping: &Mapping) -> bool {
    !mapping.has_picked_object && self.inference.const_params.contains(&mapping.parameter)
  }

  /// The mapped type that an annotation stands for, if it has the keys of one of these type parameters.
  pub(super) fn mapping_of(&mut self, scope: usize, annotation: &'a TsType, names: &[Id]) -> Option<Mapping<'a>> {
    self.nested(|symbols| symbols.nested_mapping(scope, annotation, names))
  }

  fn nested_mapping(&mut self, scope: usize, annotation: &'a TsType, names: &[Id]) -> Option<Mapping<'a>> {
    match annotation {
      TsType::TsMappedType(mapped) => {
        let object = key_operand(mapped.type_param.constraint.as_deref()?)?;
        let (parameter, is_blocked) = self.object_parameter(scope, object, names)?;
        let name = self.object_name(scope, object)?;
        if mapped.name_type.is_some() {
          return None;
        }
        let key = mapped.type_param.name.to_id();
        // With this object for `T`, the type `T[K]` stands for itself.
        let values = self.shape(Shape {
          indexes: Indexes::of_strings(Field::Known(Some(Type::Parameter(key.clone())))),
          ..Shape::object()
        });
        let block = self.type_scope(scope);
        self.bind_type(block, name.clone(), Some(values));
        self.bind_type(block, key.clone(), Some(Type::String));
        let is_added =
          |modifier: Option<TruePlusMinus>| matches!(modifier, Some(TruePlusMinus::True | TruePlusMinus::Plus));
        Some(Mapping {
          adds_optional: is_added(mapped.optional),
          adds_readonly: is_added(mapped.readonly),
          is_optional: is_added(mapped.optional),
          is_readonly: is_added(mapped.readonly),
          is_blocked,
          is_direct: true,
          has_fixed_pick: false,
          has_pick: false,
          has_picked_object: false,
          keys: None,
          object: Some(name),
          parameter,
          template: Some((block, mapped.type_ann.as_deref()?, key)),
        })
      }
      TsType::TsParenthesizedType(ty) => self.mapping_of(scope, &ty.type_ann, names),
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)) => {
        // `null` and `undefined` do not change what the other type says.
        let mut others = union.types.iter().filter(|ty| !is_nullish(ty));
        match (others.next(), others.next()) {
          (Some(ty), None) => self.mapping_of(scope, ty, names),
          _ => None,
        }
      }
      TsType::TsTypeRef(reference) => {
        let args = &reference.type_params.as_ref()?.params;
        if let Some((parent, alias)) = self.type_alias(scope, &reference.type_name) {
          self.inference.spend()?;
          let args: Vec<_> = args.iter().map(|ty| self.type_of(scope, ty)).collect();
          let scope = self.apply(parent, alias.type_params.as_deref()?, &args);
          return self.mapping_of(scope, &alias.type_ann, names);
        }
        let TsEntityName::Ident(name) = &reference.type_name else {
          return None;
        };
        let is_global =
          Self::is_library_name(name) || self.is_unresolved(name) && self.is_global_type(scope, &name.sym);
        if is_global
          && name.sym == "NoInfer"
          && let [object] = args.as_slice()
        {
          let mapping = self.mapping_of(scope, object, names)?;
          return Some(Mapping {
            is_blocked: true,
            ..mapping
          });
        }
        let (object, is_known) = match args.as_slice() {
          [object] => (object, matches!(name.sym.as_str(), "Partial" | "Readonly" | "Required")),
          // With all keys, the result has the same members.
          [object, keys] => (
            object,
            name.sym == "Pick" && self.has_all_keys(scope, object, keys, names),
          ),
          _ => return None,
        };
        if !is_known || !is_global {
          return None;
        }
        let mut mapping = Mapping {
          adds_optional: name.sym == "Partial",
          adds_readonly: name.sym == "Readonly",
          is_optional: name.sym == "Partial",
          is_readonly: name.sym == "Readonly",
          is_blocked: false,
          is_direct: args.len() == 1,
          has_fixed_pick: false,
          has_pick: args.len() == 2,
          has_picked_object: false,
          keys: args
            .get(1)
            .map(|keys| &**keys)
            .filter(|keys| self.parameter_named(scope, keys, names).is_some()),
          object: None,
          parameter: Default::default(),
          template: None,
        };
        mapping.parameter = match self.object_parameter(scope, object, names) {
          Some((parameter, is_blocked)) => {
            // The keys tell the object of `Pick<NoInfer<T>, keyof T>`.
            let object = args.get(1).and_then(|keys| key_operand(keys));
            let keys = object.and_then(|object| self.object_parameter(scope, object, names));
            mapping.is_blocked = keys.map_or(is_blocked, |(_, is_blocked)| is_blocked);
            parameter
          }
          None => {
            // The keys of `Readonly<T>` are the ones of `T`.
            let inner = self.mapping_of(scope, object, names)?;
            mapping.is_optional |= inner.is_optional;
            mapping.is_readonly |= inner.is_readonly;
            mapping.is_blocked = inner.is_blocked;
            mapping.has_fixed_pick = inner.has_fixed_pick || mapping.has_pick && inner.is_readonly;
            mapping.has_pick |= inner.has_pick;
            mapping.has_picked_object = inner.has_picked_object || inner.keys.is_some();
            mapping.object = inner.object;
            mapping.template = inner.template;
            inner.parameter
          }
        };
        Some(mapping)
      }
      _ => None,
    }
  }

  /// Whether a type stands for the keys of a type parameter: `keyof T`, or another type parameter that extends it.
  fn has_all_keys(&mut self, scope: usize, object: &'a TsType, keys: &'a TsType, names: &[Id]) -> bool {
    let name = match self.object_parameter(scope, object, names) {
      Some((name, _)) => Some(name),
      None => self.mapping_of(scope, object, names).map(|mapping| mapping.parameter),
    };
    let Some(name) = name else {
      return false;
    };
    let keys = match self.parameter_named(scope, keys, names) {
      Some(keys) => match self.declared_constraint(&keys) {
        Some((_, Some(constraint))) => constraint,
        _ => return false,
      },
      None => keys,
    };
    key_operand(keys)
      .is_some_and(|object| matches!(self.object_parameter(scope, object, names), Some((other, _)) if other == name))
  }

  /// The name of the object of a mapped type in the program.
  fn object_name(&self, scope: usize, ty: &'a TsType) -> Option<Id> {
    match without_parens(ty) {
      TsType::TsTypeRef(TsTypeRef {
        type_name: TsEntityName::Ident(name),
        type_params: Some(args),
        ..
      }) if name.sym == "NoInfer" && self.is_unresolved(name) && self.is_global_type(scope, &name.sym) => {
        self.object_name(scope, args.params.first()?)
      }
      ty => type_name(ty),
    }
  }

  /// The type parameter that is the object of a mapped type, and whether it is written as `NoInfer<T>`.
  fn object_parameter(&mut self, scope: usize, ty: &'a TsType, names: &[Id]) -> Option<(Id, bool)> {
    let ty = self.type_of(scope, ty)?;
    let plain = self.without_barrier(ty.clone());
    let is_blocked = plain != ty;
    match plain {
      Type::Parameter(name) if names.contains(&name) => Some((name, is_blocked)),
      _ => None,
    }
  }

  fn parameter_named(&mut self, scope: usize, ty: &'a TsType, names: &[Id]) -> Option<Id> {
    match self.type_of(scope, ty)? {
      Type::Parameter(name) if names.contains(&name) => Some(name),
      _ => None,
    }
  }

  /// What a parameter such as `{ [K in keyof T]: (value: number) => T[K] }` asks of the functions in an argument. The scope has
  /// the type arguments of the call, but nothing is known about `T`. For the result of a function, a value such as `T[K]` is a
  /// type parameter of its own, about which the function decides.
  pub(super) fn mapped_place(
    &mut self,
    block: usize,
    scope: usize,
    annotation: &'a TsType,
    type_params: &'a TsTypeParamDecl,
    is_result: bool,
  ) -> Option<Type> {
    let names: Vec<_> = type_params.params.iter().map(|param| param.name.to_id()).collect();
    let own = self.parameter_scope(block, type_params);
    let parameter = self.mapping_of(own, annotation, &names)?.parameter;
    let args: Vec<_> = names
      .iter()
      .map(|name| {
        if *name == parameter {
          Some(Type::Parameter(name.clone()))
        } else {
          self.type_argument(scope, name).flatten()
        }
      })
      .collect();
    let scope = self.apply(block, type_params, &args);
    let mapping = self.mapping_of(scope, annotation, &names)?;
    let value = if is_result {
      Type::Parameter(parameter)
    } else {
      Type::Unknown
    };
    // The elements of a list that no code can change have no place in a type such as `Pick<T, keyof T>`.
    let is_fixed = self.is_const_mapping(&mapping) && !self.has_mutable_lists(&mapping.parameter);
    let has_elements = mapping.keys.is_some() || !mapping.has_fixed_pick && !(mapping.has_pick && is_fixed);
    let ty = match mapping.template {
      Some((scope, template, _)) => {
        let values = self.shape(Shape {
          indexes: Indexes::of_strings(Field::Known(Some(value))),
          ..Shape::object()
        });
        let scope = self.type_scope(scope);
        self.bind_type(scope, mapping.object?, Some(values));
        self.type_of(scope, template)
      }
      None if is_result => Some(value),
      None => return None,
    };
    let object = self.shape(Shape {
      indexes: Indexes::of_strings(Field::Known(ty.clone())),
      ..Shape::object()
    });
    let list = self.shape(Shape::array(if has_elements { ty } else { Some(Type::Unknown) }));
    Type::union([Some(object), Some(list)])
  }

  /// The type of a place some parts of which need the type arguments of a call, e.g. `Partial<T>[]` or `(keyof T)[]`. In the
  /// block, the type parameters stand for themselves, and in the other scopes for what is known about them. Another call does
  /// not know anything about these parts.
  pub(super) fn open_annotation(
    &mut self,
    block: usize,
    annotation: &'a TsType,
    names: &[Id],
    scopes: &[usize],
    is_call: bool,
  ) -> Option<Type> {
    let mut parts = vec![];
    self.unknown_parts(block, annotation, names, &mut parts);
    if parts.is_empty() {
      return None;
    }
    let scope = self.type_scope(*scopes.first()?);
    for part in parts {
      let ty = if is_call {
        Some(Type::Unknown)
      } else if has_key_type(part) {
        // A key keeps its literal type.
        Some(Type::string(""))
      } else {
        let expected = scopes.iter().find_map(|scope| self.type_of(*scope, part));
        match self.mapping_of(block, part, names) {
          Some(mapping) => self.mapped_context(&mapping, expected),
          None => expected,
        }
      };
      self.inference.annotations.insert((scope, address(part)), ty);
    }
    self.type_of(scope, annotation)
  }

  /// Whether a type is a mapped type with a question mark, e.g. `Partial<T>`, also with other types that change nothing.
  pub(super) fn is_partial_mapping(&mut self, block: usize, annotation: &'a TsType) -> bool {
    if let TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(ty)) =
      without_parens(annotation)
    {
      let is_empty = |symbols: &mut Self, ty: &'a TsType| {
        let ty = symbols.type_of(block, ty);
        matches!(ty, Some(Type::Object(scope)) if symbols.is_empty_object(scope))
      };
      let others: Vec<_> = ty.types.iter().filter(|ty| !is_empty(self, ty)).collect();
      return matches!(others.as_slice(), [ty] if self.is_partial_mapping(block, ty));
    }
    if matches!(without_parens(annotation), TsType::TsUnionOrIntersectionType(_)) {
      return false;
    }
    match self.type_of(block, annotation) {
      Some(Type::Object(scope)) => self.inference.shapes.get(&scope).is_some_and(|shape| shape.is_partial),
      Some(_) => false,
      None => {
        let names = self.parameters_in(block, annotation);
        let mapping = self.mapping_of(block, annotation, &names);
        mapping.is_some_and(|mapping| mapping.adds_optional)
      }
    }
  }

  /// Whether a type parameter can stand for a list that code can change.
  pub(super) fn has_mutable_lists(&mut self, parameter: &Id) -> bool {
    let constraint = self.constraint_or_unknown(parameter);
    constraint.is_some_and(|ty| ty.members().iter().any(|ty| self.is_mutable_list(ty)))
  }

  /// The type of the place for a value of a mapped type. `expected` is the type with the constraint of the type parameter.
  pub(super) fn mapped_context(&mut self, mapping: &Mapping<'a>, expected: Option<Type>) -> Option<Type> {
    // An array for such a type is a tuple, as for `readonly [...T]`. With `as const`, it can still change if the type
    // parameter stands for lists that can.
    let constraint = self.constraint_or_unknown(&mapping.parameter);
    let is_unlimited = constraint == Some(Type::Unknown);
    let expected = expected.or(is_unlimited.then_some(Type::Unknown));
    let is_mutable = self.has_mutable_lists(&mapping.parameter);
    let keeps_lists = if mapping.has_pick {
      !mapping.is_optional
    } else {
      !mapping.is_readonly
    };
    let is_readonly = !(is_mutable && keeps_lists);
    let parameter = Type::Parameter(mapping.parameter.clone());
    let is_const = self.is_const_mapping(mapping);
    let list = if mapping.is_direct || is_const && mapping.keys.is_none() {
      self.tuple(vec![Part::Spread(parameter)], is_readonly)
    } else {
      // The place only asks for an array then.
      let element = constraint.as_ref().and_then(|ty| self.element(ty));
      let element = element.and_then(|ty| stand_in(&ty)).unwrap_or(parameter);
      let list = self.shape(Shape::array(Some(element)));
      self.with_mutability(list, is_const || !is_readonly)
    };
    if is_const {
      // All parts of a literal stay as they are. The constraint only tells which arrays can change.
      let shapes = &self.inference.shapes;
      let is_list = |ty: &Type| matches!(ty, Type::Object(scope) if shapes.get(scope).is_some_and(Shape::is_list));
      let limit = constraint.filter(|ty| !is_unlimited && mapping.is_plain() && !ty.members().iter().any(is_list));
      let mut types = vec![list];
      types.extend(limit.map(Some));
      if mapping.keys.is_some() {
        // Only the members stay as they are, and not the object itself.
        types.push(Some(self.shape(Shape {
          indexes: Indexes::of_strings(Field::Known(Some(Type::Parameter(mapping.parameter.clone())))),
          ..Shape::object()
        })));
      }
      return Type::union(types);
    }
    let mut types = vec![list];
    for ty in expected?.members() {
      let Type::Object(scope) = ty.plain() else {
        types.push(Some(ty.clone()));
        continue;
      };
      let shape = self.inference.shapes.get(scope)?;
      if shape.is_list() {
        continue;
      }
      if mapping.template.is_some() || shape.is_open {
        types.push(Some(ty.clone()));
        continue;
      }
      // The property `a` has the type `T["a"]`, which keeps a literal if its constraint is primitive.
      let mut context = Shape::object();
      for name in self.keys(*scope)?.names {
        let ty = self.property(*scope, &name).and_then(|ty| stand_in(&ty));
        context.names.insert(name, Field::Known(ty));
      }
      types.push(Some(self.shape(context)));
    }
    Type::union(types)
  }

  /// The object from which a mapped type makes a value. The outer option is none if that is not known, and the inner one if
  /// the value tells nothing.
  pub(super) fn unmapped(&mut self, ty: &Type, mapping: &Mapping<'a>) -> Option<Option<Type>> {
    let scope = match ty.plain() {
      Type::Any | Type::Function(_) | Type::Method(..) | Type::NonPrimitive | Type::Unknown => return Some(None),
      ty if ty.is_nullish() => return Some(None),
      Type::Object(scope) => *scope,
      // A primitive value has the members of its interface.
      ty => self.object_of(ty)?,
    };
    // The members of a map or a set are the ones that the library declares.
    let scope = match self.collection_type(&Type::Object(scope)) {
      Some(library) if !self.inference.shapes.get(&scope)?.is_list() => self.library_object(&library)?,
      _ => scope,
    };
    let shape = self.inference.shapes.get(&scope)?;
    if shape.is_list() {
      let is_readonly = shape.is_readonly;
      let mut parts = vec![];
      for element in self.list_elements(scope)? {
        let kind = match element.kind {
          ElementKind::Optional if mapping.adds_optional => ElementKind::Required,
          kind => kind,
        };
        let ty = self.unmapped_value(&element.ty?, mapping)?;
        parts.push(Part::Element(Element::new(kind, Some(ty))));
      }
      return self.tuple(parts, is_readonly).map(Some);
    }
    let keys = self.keys(scope)?;
    let mut shape = Shape::object();
    for name in &keys.names {
      let ty = self.property(scope, name)?;
      let ty = self.unmapped_value(&ty, mapping)?;
      shape.insert_key(&keys.ty(name)?, Field::Known(Some(ty)))?;
      if self.is_optional(scope, name) && !mapping.adds_optional {
        shape.optionals.insert(name.clone());
      }
      if !mapping.adds_readonly && self.is_readonly_member(&Type::Object(scope), name)? {
        shape.readonly.insert(name.clone());
      }
    }
    for (key, field) in keys.indexes.iter() {
      if key != Type::String {
        continue;
      }
      let field = field.clone();
      let ty = self.declaration(|symbols| symbols.field(field))?;
      let ty = self.unmapped_value(&ty, mapping)?;
      shape.indexes = Indexes::of_strings(Field::Known(Some(ty)));
    }
    if shape.names.is_empty() && shape.indexes.is_empty() {
      return Some(None);
    }
    Some(Some(self.shape(shape)))
  }

  /// The type of a value in the object behind a mapped type.
  fn unmapped_value(&mut self, ty: &Type, mapping: &Mapping<'a>) -> Option<Type> {
    let mut ty = ty.clone();
    if mapping.is_optional {
      let void = Type::fixed(Literal::Void);
      let present = ty.without(|ty| ty.is_undefined() && !ty.is_same(&void));
      // The only type of a value also belongs to the object.
      if !present.is_never() {
        ty = present;
      }
    }
    let Some((scope, template, name)) = &mapping.template else {
      return Some(ty);
    };
    let target = self.type_of(*scope, template)?;
    if matches!(&target, Type::Parameter(id) if id == name) {
      return Some(ty);
    }
    let mut found = Candidates::new(vec![name.clone()], true);
    self.infer(*scope, template, Some(&ty), false, &mut found);
    let candidates = found.best(name);
    if candidates.is_empty() {
      return Some(Type::Unknown);
    }
    Type::union(candidates.into_iter().map(|candidate| candidate.ty))
  }
}
