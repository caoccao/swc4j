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

//! The constructors that stand for types at runtime, which TypeScript puts into the metadata of legacy decorators.

use std::collections::HashSet;

use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith};

use super::calls::InferredNames;
use super::declarations::{Binding, Field, Kind, Shape, TypeName};
use super::flow::address;
use super::library_types::{is_library_alias, library_type};
use super::lists::Element;
use super::signatures::SignatureKind;
use super::substitution::WaitingValue;
use super::types::{Literal, Type};
use crate::symbols::Symbols;
use crate::type_only::entity_root;

fn parts(ty: &TsUnionOrIntersectionType) -> impl Iterator<Item = &TsType> {
  let types = match ty {
    TsUnionOrIntersectionType::TsIntersectionType(ty) => &ty.types,
    TsUnionOrIntersectionType::TsUnionType(ty) => &ty.types,
  };
  types.iter().map(|ty| &**ty)
}

/// The constructor of the values of a type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum RuntimeType {
  Array,
  BigInt,
  Boolean,
  Function,
  /// There is no value.
  Never,
  Number,
  Object,
  String,
  Symbol,
  /// There is none for `void`, `null` and `undefined`.
  Void,
}

impl RuntimeType {
  /// Whether a type parameter with this constraint has the same constructor. TypeScript ignores the other ones.
  fn is_primitive(self) -> bool {
    !matches!(self, Self::Array | Self::Function)
  }

  /// The position in the order in which TypeScript asks for the types.
  fn rank(self) -> usize {
    use RuntimeType::*;
    let order = [Never, Void, Boolean, Number, BigInt, String, Array, Symbol, Function];
    order.iter().position(|ty| *ty == self).unwrap_or(order.len())
  }
}

/// What a name in a type refers to.
#[derive(Clone, PartialEq)]
pub(crate) enum NameKind {
  /// A class of the program. Its name is also a value, unless the class is only declared.
  Class { is_ambient: bool },
  /// A constructor reached through the global namespace is serialized as Function.
  Function,
  /// Something that TypeScript itself declares.
  Global(swc_atoms::Atom),
  /// An alias, an interface, an enum or a type parameter. A namespace can also export a variable with the name.
  Type { variable: Option<Id> },
  /// An import that never has a value.
  TypeImport,
  /// Another import, or a name without a declaration.
  Unknown,
}

/// The common result of the members of a union, or an object. A member without a value does not count.
fn common(types: impl IntoIterator<Item = RuntimeType>) -> RuntimeType {
  let types: Vec<_> = types.into_iter().filter(|ty| *ty != RuntimeType::Never).collect();
  match types.as_slice() {
    [] => RuntimeType::Never,
    [ty] => *ty,
    [first, ..] if first.is_primitive() && types.iter().all(|ty| ty == first) => *first,
    _ => RuntimeType::Object,
  }
}

/// A member of a union. Only the constraint of a type parameter tells something about it.
enum Member<'a> {
  Known(RuntimeType),
  Parameter(&'a TsType),
}

impl<'a> Symbols<'a> {
  /// Declares the type parameters of a program with their constraints.
  pub(crate) fn add_type_params(&mut self, params: impl IntoIterator<Item = (Id, Option<&'a TsType>)>) {
    let params: Vec<_> = params.into_iter().collect();
    self.inference.add_type_params(0, params.iter().cloned());
    let constraints = params
      .into_iter()
      .filter_map(|(id, constraint)| Some((id, constraint?)));
    self.inference.constraints.extend(constraints);
  }

  /// What the name of a type refers to in a namespace.
  pub(crate) fn name_kind(&mut self, block: usize, name: &'a TsEntityName) -> NameKind {
    let kind = self.nested(|symbols| Some(symbols.nested_name_kind(block, name)));
    let root = entity_root(name);
    match kind.unwrap_or(NameKind::Unknown) {
      NameKind::Class { .. }
        if !name.is_ident()
          && root.sym == "globalThis"
          && self.is_unresolved(root)
          && self.is_global_type(block, &root.sym) =>
      {
        NameKind::Function
      }
      kind => kind,
    }
  }

  fn nested_name_kind(&mut self, block: usize, name: &'a TsEntityName) -> NameKind {
    let root = entity_root(name);
    let object = match name {
      TsEntityName::Ident(id) => {
        if let Some(scope) = self.inference.global_scope
          && let key = (scope, id.sym.clone())
          && self.augments_global_interface(&key)
          && self
            .object(&key)
            .is_some_and(|object| self.is_unresolved(id) || self.declared_object(id) == Some(object))
        {
          return NameKind::Global(id.sym.clone());
        }
        if self.augments_library(id) && !self.inference.bindings.contains_key(&id.to_id()) {
          // A direct annotation prefers the library's constructor. Interfaces without one
          // can acquire call signatures from any of their declarations or bases.
          if super::library_types::library_value(&id.sym) == Some(false) {
            return NameKind::Type { variable: None };
          }
          return NameKind::Global(id.sym.clone());
        }
        let key = id.to_id();
        match self.inference.bindings.get(&key) {
          Some(Binding::Alias(block, name)) => {
            let (block, name) = (*block, *name);
            return self.alias_kind(block, name);
          }
          Some(Binding::Object(scope)) => Some(*scope),
          _ if self.inference.type_names.contains_key(&key) => return NameKind::Type { variable: None },
          Some(Binding::Variable(_)) => return NameKind::Unknown,
          None if !self.is_unresolved(id) => None,
          None => {
            let key = self.lookup(block, &id.sym, false);
            if self.is_global_type(block, &id.sym) {
              return NameKind::Global(id.sym.clone());
            }
            if let Some(kind) = self.exported_kind(&key) {
              return kind;
            }
            None
          }
        }
      }
      TsEntityName::TsQualifiedName(qualified) => {
        let (namespace, member) = self.qualified_member(block, qualified);
        if namespace.as_deref() == Some("Intl") {
          let name = &qualified.right.sym;
          if super::library_types::library_type_only("Intl", name) {
            return NameKind::Type { variable: None };
          }
          if super::library_declarations::is_declared(&format!("Intl.{name}Constructor")) {
            return NameKind::Class { is_ambient: false };
          }
        }
        if namespace.as_deref() == Some("globalThis") {
          if let Some(scope) = self.inference.global_scope
            && let key = (scope, qualified.right.sym.clone())
            && !self.augments_global_interface(&key)
            && let Some(kind) = self.exported_kind(&key)
          {
            return kind;
          }
          return NameKind::Global(qualified.right.sym.clone());
        }
        if let Some(key) = member
          && let Some(kind) = self.exported_kind(&key)
        {
          return kind;
        }
        let namespace = self.request(|symbols| symbols.namespace_type(block, &qualified.left));
        if let Some(Type::Object(scope)) = namespace {
          if self.inference.is_enum(scope) {
            return NameKind::Type { variable: None };
          }
          if let Some(kind) = self.exported_kind(&(scope, qualified.right.sym.clone())) {
            return kind;
          }
        }
        None
      }
    };
    if let Some(scope) = object {
      return match self.object_kind(scope) {
        // An interface can have the name of a function or of a namespace.
        NameKind::Unknown if self.inference.type_names.contains_key(&root.to_id()) => NameKind::Type { variable: None },
        kind => kind,
      };
    }
    if self.is_type_import(block, root) {
      NameKind::TypeImport
    } else {
      NameKind::Unknown
    }
  }

  /// Only the annotation as written can be directly qualified by globalThis. A value alias retains the constructor.
  fn alias_kind(&mut self, block: usize, name: &'a TsEntityName) -> NameKind {
    self
      .nested(|symbols| Some(symbols.nested_name_kind(block, name)))
      .unwrap_or(NameKind::Unknown)
  }

  fn exported_kind(&mut self, key: &crate::symbols::Key) -> Option<NameKind> {
    let object = self.object(key).map(|scope| self.object_kind(scope));
    match object {
      // An interface with the name adds members to the class.
      Some(NameKind::Class { .. }) => return object,
      _ if self.inference.exported_types.contains_key(key) => {
        let id = self.inference.exported.get(key);
        let is_variable = |id: &&Id| matches!(self.inference.bindings.get(*id), Some(Binding::Variable(_)));
        return Some(NameKind::Type {
          variable: id.filter(is_variable).cloned(),
        });
      }
      Some(_) => return object,
      None => {}
    }
    let id = self.inference.exported.get(key)?;
    match self.inference.bindings.get(id)? {
      Binding::Alias(block, name) => {
        let (block, name) = (*block, *name);
        Some(self.alias_kind(block, name))
      }
      _ => None,
    }
  }

  fn object_kind(&self, scope: usize) -> NameKind {
    if self.inference.instances.contains_key(&scope) {
      NameKind::Class {
        is_ambient: self.is_ambient(scope),
      }
    } else if self.inference.is_enum(scope) {
      NameKind::Type { variable: None }
    } else {
      NameKind::Unknown
    }
  }

  /// Whether a variable with the name of a type creates objects, if that is known.
  pub(crate) fn is_constructor(&mut self, variable: &Id) -> Option<bool> {
    self.request(|symbols| {
      let ty = symbols.declared(variable)?;
      symbols.creates_objects(&ty)
    })
  }

  fn creates_objects(&mut self, ty: &Type) -> Option<bool> {
    match ty.plain() {
      Type::Any | Type::Auto | Type::AutoArray | Type::Unknown => Some(false),
      Type::Object(scope) if self.inference.instances.contains_key(scope) => Some(true),
      // Only the same signature of all members would count.
      Type::Union(types) => {
        let results: Vec<_> = types.iter().map(|ty| self.creates_objects(ty)).collect();
        results.contains(&Some(false)).then_some(false)
      }
      ty => {
        let signatures = self.signatures_of(ty, SignatureKind::Construct)?;
        Some(!signatures.is_empty())
      }
    }
  }

  /// The constructor of a type that has a name, or of a constraint. A class only counts as an object there.
  pub(crate) fn runtime_type(&mut self, block: usize, ty: &'a TsType) -> RuntimeType {
    if let TsType::TsTypeRef(reference) = ty
      && let Some((parent, alias)) = self.type_alias(block, &reference.type_name)
      && let Some(params) = &alias.type_params
    {
      // TypeScript only looks at the declaration, not at the arguments.
      let key = (parent, address(alias));
      if let Some(known) = self.inference.runtime_types.get(&key) {
        return *known;
      }
      self.inference.runtime_types.insert(key, RuntimeType::Object);
      let result = self.nested(|symbols| {
        let scope = symbols.parameter_scope(parent, params);
        Some(symbols.declared_runtime_type(scope, &alias.type_ann))
      });
      let result = result.unwrap_or(RuntimeType::Object);
      self.inference.runtime_types.insert(key, result);
      return result;
    }
    self.declared_runtime_type(block, ty)
  }

  /// The constructor of a type in its scope. Several types can share a part, so each one is only read once.
  fn declared_runtime_type(&mut self, block: usize, ty: &'a TsType) -> RuntimeType {
    let key = (block, address(ty));
    if let Some(known) = self.inference.runtime_types.get(&key) {
      return *known;
    }
    // A type that contains itself is an object.
    self.inference.runtime_types.insert(key, RuntimeType::Object);
    let members = self.request(|symbols| {
      let ty = symbols.type_of(block, ty)?;
      symbols.runtime_members(&ty)
    });
    let known = members.map(|members| {
      let types = members.into_iter().map(|member| match member {
        Member::Known(ty) => ty,
        Member::Parameter(constraint) => {
          let constraint = self.nested(|symbols| Some(symbols.runtime_type(block, constraint)));
          constraint.filter(|ty| ty.is_primitive()).unwrap_or(RuntimeType::Object)
        }
      });
      common(types.collect::<Vec<_>>())
    });
    let result = known.or_else(|| self.nested(|symbols| symbols.written_runtime_type(block, ty)));
    let result = result.unwrap_or(RuntimeType::Object);
    self.inference.runtime_types.insert(key, result);
    result
  }

  fn runtime_members(&mut self, ty: &Type) -> Option<Vec<Member<'a>>> {
    let mut members = self.expand(ty);
    // The same array type counts once.
    while let [first, .., last] = members.as_slice()
      && self.is_same_list(first, last)
    {
      members.pop();
    }
    let is_null = |ty: &Type| ty.is_nullish() && !ty.is_undefined();
    if members.iter().any(is_null) && members.len() > 1 {
      // No type has all of these values.
      return Some(vec![Member::Known(RuntimeType::Object)]);
    }
    if let Type::Enum(scope) = ty
      && members.is_empty()
    {
      return self
        .inference
        .is_enum(*scope)
        .then(|| vec![Member::Known(RuntimeType::Number)]);
    }
    members.iter().map(|member| self.runtime_member(member)).collect()
  }

  /// Whether two types are arrays or tuples with the same elements. TypeScript makes a type of its own for the declaration
  /// of an alias, and for one in it that uses another alias, e.g. for each `T[]` in `type A = T[] | T[]`.
  fn is_same_list(&mut self, first: &Type, second: &Type) -> bool {
    let (Type::Object(first), Type::Object(second)) = (first, second) else {
      return false;
    };
    if self.inference.own_lists.is_none() {
      self.inference.own_lists = Some(self.own_lists());
    }
    let has_own_type = |scope: &usize| {
      let declaration = self.inference.shapes.get(scope).and_then(|shape| shape.declaration);
      let lists = self.inference.own_lists.as_ref();
      declaration.is_some_and(|declaration| lists.is_some_and(|lists| lists.contains(&declaration)))
    };
    if has_own_type(first) || has_own_type(second) {
      return first == second;
    }
    let shapes = [first, second].map(|scope| self.inference.shapes.get(scope));
    let [Some(from), Some(to)] = shapes else { return false };
    if from.kind != to.kind || from.is_readonly != to.is_readonly {
      return false;
    }
    let (Some(from), Some(to)) = (self.list_elements(*first), self.list_elements(*second)) else {
      return false;
    };
    let is_same = |(from, to): (&Element, &Element)| {
      let is_same = from
        .ty
        .as_ref()
        .zip(to.ty.as_ref())
        .is_some_and(|(from, to)| from.is_same(to));
      from.kind == to.kind && is_same
    };
    from.len() == to.len() && from.iter().zip(&to).all(is_same)
  }

  fn own_lists(&mut self) -> HashSet<usize> {
    let aliases = self.inference.type_names.values().filter_map(|name| match name {
      TypeName::Alias(block, alias) => Some((*block, &*alias.type_ann)),
      _ => None,
    });
    // Whether a type is the declaration itself.
    let mut types: Vec<_> = aliases.map(|(block, ty)| (block, ty, true)).collect();
    let mut lists = HashSet::new();
    while let Some((block, ty, is_declaration)) = types.pop() {
      let elements: Vec<&TsType> = match ty {
        TsType::TsArrayType(array) => vec![&array.elem_type],
        TsType::TsConditionalType(ty) => vec![&ty.check_type, &ty.extends_type, &ty.true_type, &ty.false_type],
        TsType::TsIndexedAccessType(access) => vec![&access.obj_type, &access.index_type],
        TsType::TsParenthesizedType(ty) => {
          types.push((block, &ty.type_ann, is_declaration));
          continue;
        }
        TsType::TsTupleType(tuple) => tuple.elem_types.iter().map(|element| &*element.ty).collect(),
        TsType::TsTypeOperator(operator) => {
          let is_declaration = is_declaration && operator.op == TsTypeOperatorOp::ReadOnly;
          types.push((block, &operator.type_ann, is_declaration));
          continue;
        }
        TsType::TsTypeRef(TsTypeRef {
          type_params: Some(args),
          ..
        }) => args.params.iter().map(|ty| &**ty).collect(),
        TsType::TsUnionOrIntersectionType(ty) => parts(ty).collect(),
        _ => continue,
      };
      let is_list = matches!(
        ty,
        TsType::TsArrayType(_) | TsType::TsTupleType(_) | TsType::TsTypeRef(_)
      );
      if is_list && (is_declaration || elements.iter().any(|ty| self.names_alias(block, ty))) {
        lists.insert(address(ty));
      }
      types.extend(elements.into_iter().map(|ty| (block, ty, false)));
    }
    lists
  }

  /// Whether TypeScript has to look at an alias or at a value to find out what a type is.
  fn names_alias(&mut self, block: usize, ty: &'a TsType) -> bool {
    let types: Vec<&TsType> = match ty {
      TsType::TsConditionalType(ty) => vec![&ty.check_type, &ty.extends_type, &ty.true_type, &ty.false_type],
      TsType::TsIndexedAccessType(access) => vec![&access.obj_type, &access.index_type],
      TsType::TsOptionalType(ty) => vec![&ty.type_ann],
      TsType::TsParenthesizedType(ty) => vec![&ty.type_ann],
      TsType::TsRestType(ty) => vec![&ty.type_ann],
      TsType::TsTypeOperator(operator) if operator.op != TsTypeOperatorOp::Unique => vec![&operator.type_ann],
      TsType::TsTypeQuery(_) => return true,
      TsType::TsTypeRef(reference) => {
        if self.type_alias(block, &reference.type_name).is_some() {
          return true;
        }
        let name = reference.type_name.as_ident();
        return name.is_some_and(|id| {
          self.is_unresolved(id) && self.is_global_type(block, &id.sym) && is_library_alias(&id.sym)
        });
      }
      TsType::TsUnionOrIntersectionType(ty) => parts(ty).collect(),
      _ => return false,
    };
    types.into_iter().any(|ty| self.names_alias(block, ty))
  }

  fn runtime_member(&mut self, ty: &Type) -> Option<Member<'a>> {
    if let Type::Deferred(deferred) = ty {
      let members = match &deferred.limit {
        Some(limit) => self.runtime_members(limit)?,
        None => vec![],
      };
      let types = members.into_iter().map(|member| match member {
        Member::Known(ty) => ty,
        Member::Parameter(_) => RuntimeType::Object,
      });
      // TypeScript only finds a primitive type behind it.
      let ty = Some(types.collect::<Vec<_>>())
        .filter(|types| !types.is_empty())
        .map(common);
      let ty = ty.filter(|ty| ty.is_primitive());
      return Some(Member::Known(ty.unwrap_or(RuntimeType::Object)));
    }
    Some(Member::Known(match ty.plain() {
      Type::BigInt => RuntimeType::BigInt,
      Type::Branded(parameter, scope) if parameter.as_parameter().is_some() && self.is_empty_object(*scope) => {
        return self.runtime_of_both(parameter, &Type::Object(*scope));
      }
      Type::Branded(primitive, _) => return self.runtime_member(primitive),
      Type::Enum(scope) => {
        // An enum with many members.
        let shape = self.inference.shapes.get(scope)?;
        let types = shape.names.values().map(|field| match field {
          Field::Known(Some(Type::Literal(value, _))) if value.is_string() => RuntimeType::String,
          _ => RuntimeType::Number,
        });
        common(types)
      }
      Type::Function(_) | Type::Method(..) => RuntimeType::Function,
      Type::Global(_) | Type::Library(_) => match self.signatures_of(ty, SignatureKind::Call)?.is_empty() {
        true => RuntimeType::Object,
        false => RuntimeType::Function,
      },
      Type::Literal(value, _) => match value {
        Literal::BigInt(_) => RuntimeType::BigInt,
        Literal::Boolean(_) => RuntimeType::Boolean,
        Literal::Computed(_) | Literal::Number(_) => RuntimeType::Number,
        Literal::Null | Literal::Undefined | Literal::Void => RuntimeType::Void,
        Literal::String(_) | Literal::Surrogate(_) => RuntimeType::String,
      },
      Type::Number => RuntimeType::Number,
      Type::Object(scope) => {
        let shape = self.inference.shapes.get(scope);
        if shape.is_some_and(Shape::is_list) {
          if !self.signatures_of(ty, SignatureKind::Call)?.is_empty() {
            RuntimeType::Function
          } else {
            RuntimeType::Array
          }
        } else if shape.is_some_and(|shape| shape.kind == Kind::Intersection) {
          RuntimeType::Object
        } else {
          match self.signatures_of(ty.plain(), SignatureKind::Call) {
            Some(signatures) if !signatures.is_empty() => RuntimeType::Function,
            _ => RuntimeType::Object,
          }
        }
      }
      Type::Other => return None,
      Type::Parameter(id) => match self.inference.constraints.get(id) {
        Some(constraint) => return Some(Member::Parameter(constraint)),
        None => RuntimeType::Object,
      },
      Type::String | Type::Template(_) => RuntimeType::String,
      Type::Symbol | Type::Unique(_) => RuntimeType::Symbol,
      Type::Waiting(_) => match self.waited_value(ty.plain()) {
        Some(WaitingValue::Awaited(ty)) if ty.as_parameter().is_some() => {
          let ty = self.constraint_or_unknown(ty.as_parameter()?)?;
          let ty = self.awaited_type(&ty)?;
          self.primitive_kind(&ty).unwrap_or(RuntimeType::Object)
        }
        Some(WaitingValue::Intersection(parameter, other)) => return self.runtime_of_both(&parameter, &other),
        _ => RuntimeType::Object,
      },
      _ => RuntimeType::Object,
    }))
  }

  /// The primitive constructor of a type, if it has one.
  fn primitive_kind(&mut self, ty: &Type) -> Option<RuntimeType> {
    let members = self.runtime_members(ty)?.into_iter().map(|member| match member {
      Member::Known(ty) => ty,
      Member::Parameter(_) => RuntimeType::Object,
    });
    Some(common(members.collect::<Vec<_>>())).filter(|ty| ty.is_primitive() && *ty != RuntimeType::Object)
  }

  /// The member for an intersection of a type parameter and a type without one. The constraint and both types can tell the
  /// constructor.
  fn runtime_of_both(&mut self, parameter: &Type, other: &Type) -> Option<Member<'a>> {
    let other_kind = self.primitive_kind(other);
    let is_empty = matches!(other, Type::Object(scope) if self.is_empty_object(*scope));
    if (is_empty || other_kind.is_some())
      && let Some(ty) = self.constrained_values(parameter, other)
      && let Some(kind) = self.primitive_kind(&ty)
    {
      return Some(Member::Known(kind));
    }
    match other_kind {
      Some(kind) => Some(Member::Known(kind)),
      None => self.runtime_member(parameter),
    }
  }

  /// The constructor that follows from the text of a type, for the ones that depend on a type parameter or on something
  /// that is not known.
  fn written_runtime_type(&mut self, block: usize, ty: &'a TsType) -> Option<RuntimeType> {
    Some(match ty {
      TsType::TsConditionalType(conditional) => {
        let condition = Condition {
          check: &conditional.check_type,
          extends: &conditional.extends_type,
          branches: [Some(&conditional.true_type), Some(&conditional.false_type)],
        };
        return self.conditional_runtime_type(block, ty, &condition);
      }
      TsType::TsIndexedAccessType(access) if let Some(value) = mapped_value(access) => {
        self.declared_runtime_type(block, value)
      }
      TsType::TsLitType(TsLitType { lit: TsLit::Tpl(_), .. }) => RuntimeType::String,
      // TypeScript does not look at the constraint of a type parameter for the keys or a copy of an object.
      TsType::TsMappedType(_) => RuntimeType::Object,
      TsType::TsTypeOperator(operator) if operator.op == TsTypeOperatorOp::KeyOf => RuntimeType::Object,
      TsType::TsParenthesizedType(ty) => self.declared_runtime_type(block, &ty.type_ann),
      TsType::TsTypeOperator(operator) if operator.op == TsTypeOperatorOp::ReadOnly => {
        self.declared_runtime_type(block, &operator.type_ann)
      }
      TsType::TsTypeQuery(TsTypeQuery {
        expr_name: TsTypeQueryExpr::TsEntityName(TsEntityName::Ident(id)),
        ..
      }) if self.is_unresolved(id) => library_type(&format!("{}Constructor", id.sym))?,
      TsType::TsTypeRef(reference) => {
        if let Some((parent, alias)) = self.type_alias(block, &reference.type_name) {
          return Some(match alias.type_params {
            Some(_) => self.runtime_type(block, ty),
            None => self.declared_runtime_type(parent, &alias.type_ann),
          });
        }
        let name = reference.type_name.as_ident()?;
        if !self.is_unresolved(name) || !self.is_global_type(block, &name.sym) {
          return None;
        }
        let args = reference.type_params.as_deref().map_or(&[][..], |args| &args.params);
        match (name.sym.as_str(), args) {
          ("Awaited", _) => return self.constrained_runtime_type(block, ty, None),
          ("Capitalize" | "Lowercase" | "Uncapitalize" | "Uppercase", _) => RuntimeType::String,
          ("Exclude" | "Extract", [check, extends]) => {
            let mut branches = [Some(&**check), None];
            if name.sym == "Exclude" {
              branches.reverse();
            }
            let condition = Condition {
              check,
              extends,
              branches,
            };
            return self.conditional_runtime_type(block, ty, &condition);
          }
          // Its result is only known with the arguments.
          ("InstanceType" | "ReturnType", _) => return None,
          (name, _) => library_type(name)?,
        }
      }
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(intersection)) => {
        let kinds = intersection
          .types
          .iter()
          .map(|ty| self.declared_runtime_type(block, ty));
        let kinds: Vec<_> = kinds.collect();
        // The constraint of a type parameter only counts next to a primitive type or `{}`.
        let is_limited = intersection.types.iter().zip(&kinds).any(|(ty, kind)| {
          let has_parameter = !self.parameters_in(block, ty).is_empty();
          !has_parameter && (kind.is_primitive() && *kind != RuntimeType::Object || is_empty_literal(ty))
        });
        let limited = if is_limited {
          self.constrained_runtime_type(block, ty, None)
        } else {
          None
        };
        let kinds = kinds.into_iter().chain(limited).filter(|ty| ty.is_primitive());
        kinds.min_by_key(|ty| ty.rank()).unwrap_or(RuntimeType::Object)
      }
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)) => {
        let types = union.types.iter().map(|ty| self.declared_runtime_type(block, ty));
        common(types.collect::<Vec<_>>())
      }
      ty => return self.constrained_runtime_type(block, ty, None),
    })
  }

  /// TypeScript does not decide a condition about a type parameter. The value has the type of one of the branches, or of
  /// the one that the constraint selects. TypeScript asks for the primitive types in their order here.
  fn conditional_runtime_type(
    &mut self,
    block: usize,
    ty: &'a TsType,
    condition: &Condition<'a>,
  ) -> Option<RuntimeType> {
    // A branch with `any` tells nothing.
    let is_any = |ty: &TsType| matches!(ty, TsType::TsKeywordType(ty) if ty.kind == TsKeywordTypeKind::TsAnyKeyword);
    // In the first branch, the type parameter also has the type after `extends`.
    let scope = self.type_scope(block);
    if let Some(id) = condition.parameter()
      && let Some(own @ Type::Parameter(_)) = self.request(|symbols| symbols.type_of(block, condition.check))
      && let Some(expected) = self.request(|symbols| symbols.type_of(block, condition.extends))
      && !expected.is_any()
      && expected != Type::Unknown
      && let Some(ty) = self.request(|symbols| symbols.shared_type(&own, &expected))
    {
      self.bind_type(scope, id, Some(ty));
    }
    let branches = [scope, block].into_iter().zip(condition.branches);
    let mut types = vec![];
    for (block, ty) in branches {
      match ty {
        Some(ty) if is_any(ty) => {}
        Some(ty) => types.push(self.declared_runtime_type(block, ty)),
        None => types.push(RuntimeType::Never),
      }
    }
    let result = if types.is_empty() {
      RuntimeType::Void
    } else {
      common(types)
    };
    let selected = condition
      .parameter()
      .and_then(|_| self.constrained_runtime_type(block, ty, Some(condition)));
    Some(match selected {
      // A constraint that selects `never` does not count.
      Some(selected) if selected != RuntimeType::Never && selected.rank() < result.rank() => selected,
      _ => result,
    })
  }

  /// The constructor of a type if its type parameters are replaced by their constraints. Only a primitive type counts.
  fn constrained_runtime_type(
    &mut self,
    block: usize,
    ty: &'a TsType,
    condition: Option<&Condition<'a>>,
  ) -> Option<RuntimeType> {
    let mut names = Names(vec![]);
    condition.map_or(ty, |condition| condition.check).visit_with(&mut names);
    let constraints = names.0.into_iter().filter_map(|id| {
      let constraint = *self.inference.constraints.get(&id)?;
      Some((id, constraint))
    });
    let constraints: Vec<_> = constraints.collect();
    if constraints.is_empty() {
      return None;
    }
    let scope = self.type_scope(block);
    let members = self.request(|symbols| {
      for (id, constraint) in constraints {
        // As a constraint, `any` is the same as `unknown`.
        let constraint = symbols.type_of(block, constraint);
        let constraint = constraint.map(|ty| if ty.is_any() { Type::Unknown } else { ty });
        symbols.bind_type(scope, id, constraint);
      }
      if let Some(condition) = condition
        && !symbols.is_decided(scope, condition)?
      {
        return None;
      }
      let ty = symbols.type_of(scope, ty)?;
      if ty.is_any() {
        // This has the values of each type, and TypeScript asks for `void` first.
        return Some(vec![Member::Known(RuntimeType::Void)]);
      }
      symbols.runtime_members(&ty)
    })?;
    let types = members.into_iter().map(|member| match member {
      Member::Known(ty) => ty,
      Member::Parameter(_) => RuntimeType::Object,
    });
    Some(common(types)).filter(|ty| ty.is_primitive() && *ty != RuntimeType::Object)
  }

  /// Whether a constraint selects one branch. If it also has the values of the other one, TypeScript takes both.
  fn is_decided(&mut self, block: usize, condition: &Condition<'a>) -> Option<bool> {
    let ty = self.type_of(block, condition.check)?;
    let mut names = InferredNames::default();
    names.visit_ts_type(condition.extends);
    let scope = self.type_scope(block);
    for name in names.names {
      self.bind_type(scope, name, Some(Type::Any));
    }
    let expected = self.type_of(scope, condition.extends)?;
    if expected.is_never() {
      return Some(true);
    }
    for member in self.expand(&ty) {
      if !self.is_assignable(&member, &expected)? && self.is_assignable(&expected, &member)? {
        return Some(false);
      }
    }
    Some(true)
  }
}

/// A condition such as `T extends U ? X : Y`. A missing branch is `never`.
struct Condition<'a> {
  branches: [Option<&'a TsType>; 2],
  check: &'a TsType,
  extends: &'a TsType,
}

impl Condition<'_> {
  /// The type parameter whose members the condition applies to, one after the other.
  fn parameter(&self) -> Option<Id> {
    let mut ty = self.check;
    while let TsType::TsParenthesizedType(inner) = ty {
      ty = &inner.type_ann;
    }
    match ty {
      TsType::TsTypeRef(TsTypeRef {
        type_name: TsEntityName::Ident(id),
        type_params: None,
        ..
      }) => Some(id.to_id()),
      _ => None,
    }
  }
}

/// Whether a type is `{}`.
fn is_empty_literal(ty: &TsType) -> bool {
  matches!(ty, TsType::TsTypeLit(literal) if literal.members.is_empty())
}

/// The type of all values in a type such as `{ [K in keyof T]: X }[keyof T]`.
fn mapped_value(access: &TsIndexedAccessType) -> Option<&TsType> {
  let mut object = &*access.obj_type;
  while let TsType::TsParenthesizedType(inner) = object {
    object = &inner.type_ann;
  }
  match object {
    TsType::TsMappedType(mapped) if mapped.optional.is_none() && mapped.name_type.is_none() => {
      mapped.type_ann.as_deref()
    }
    _ => None,
  }
}

/// The names that a type uses.
struct Names(Vec<Id>);

impl Visit for Names {
  fn visit_ts_type_ref(&mut self, reference: &TsTypeRef) {
    if let TsEntityName::Ident(id) = &reference.type_name {
      self.0.push(id.to_id());
    }
    reference.visit_children_with(self);
  }
}
