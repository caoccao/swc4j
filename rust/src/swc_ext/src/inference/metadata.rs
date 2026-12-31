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

//! The constructors that stand for types at runtime, which TypeScript puts into the metadata of legacy decorators.

use std::collections::HashSet;

use swc_ecma_ast::*;

use super::declarations::{Binding, Field, Kind, Shape, TypeName};
use super::flow::address;
use super::library_types::{is_library_alias, library_type};
use super::lists::Element;
use super::signatures::SignatureKind;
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
  pub(super) fn is_primitive(self) -> bool {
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
pub(super) fn common(types: impl IntoIterator<Item = RuntimeType>) -> RuntimeType {
  let types: Vec<_> = types.into_iter().filter(|ty| *ty != RuntimeType::Never).collect();
  match types.as_slice() {
    [] => RuntimeType::Never,
    [ty] => *ty,
    [first, ..] if first.is_primitive() && types.iter().all(|ty| ty == first) => *first,
    _ => RuntimeType::Object,
  }
}

impl<'a> Symbols<'a> {
  /// Declares the type parameters of a program with their constraints.
  pub(crate) fn add_type_params(&mut self, params: impl IntoIterator<Item = (Id, Option<&'a TsType>)>) {
    let params: Vec<_> = params.into_iter().collect();
    self.inference.add_all_type_params(params.iter().cloned());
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
      Type::Any | Type::Auto | Type::AutoArray | Type::Unknown | Type::Wildcard => Some(false),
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
    let known = members.map(common);
    let result = if self.is_symbolic(block, ty) {
      // Without a primitive type, only the declaration itself tells whether it is a function or a list.
      let ty = self.generic_runtime_type(block, ty);
      ty.or(known.filter(|ty| !ty.is_primitive()))
    } else {
      known.or_else(|| self.nested(|symbols| symbols.written_runtime_type(block, ty)))
    };
    let result = result.unwrap_or(RuntimeType::Object);
    self.inference.runtime_types.insert(key, result);
    result
  }

  pub(super) fn runtime_members(&mut self, ty: &Type) -> Option<Vec<RuntimeType>> {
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
      return Some(vec![RuntimeType::Object]);
    }
    if let Type::Enum(scope) = ty
      && members.is_empty()
    {
      return self.inference.is_enum(*scope).then(|| vec![RuntimeType::Number]);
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

  fn runtime_member(&mut self, ty: &Type) -> Option<RuntimeType> {
    if let Type::Deferred(deferred) = ty {
      let members = match &deferred.limit {
        Some(limit) => self.runtime_members(limit)?,
        None => vec![],
      };
      // TypeScript only finds a primitive type behind it.
      let ty = Some(members).filter(|types| !types.is_empty()).map(common);
      let ty = ty.filter(|ty| ty.is_primitive());
      return Some(ty.unwrap_or(RuntimeType::Object));
    }
    Some(match ty.plain() {
      Type::BigInt => RuntimeType::BigInt,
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
      Type::String | Type::Template(_) => RuntimeType::String,
      Type::Symbol | Type::Unique(_) => RuntimeType::Symbol,
      _ => RuntimeType::Object,
    })
  }

  /// The constructor that follows from the text of a type that depends on something unknown.
  fn written_runtime_type(&mut self, block: usize, ty: &'a TsType) -> Option<RuntimeType> {
    Some(match ty {
      TsType::TsConditionalType(conditional) => {
        // The value has the type of one of the branches. One with `any` tells nothing.
        let is_any =
          |ty: &TsType| matches!(ty, TsType::TsKeywordType(ty) if ty.kind == TsKeywordTypeKind::TsAnyKeyword);
        let branches = [&conditional.true_type, &conditional.false_type].into_iter();
        let types = branches
          .filter(|ty| !is_any(ty))
          .map(|ty| self.declared_runtime_type(block, ty));
        let types: Vec<_> = types.collect();
        let ty = if types.is_empty() {
          RuntimeType::Void
        } else {
          common(types)
        };
        if ty.is_primitive() { ty } else { RuntimeType::Object }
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
          ("Capitalize" | "Lowercase" | "Uncapitalize" | "Uppercase", _) => RuntimeType::String,
          ("Exclude" | "Extract", [check, _]) => {
            let ty = self.declared_runtime_type(block, check);
            if ty.is_primitive() { ty } else { RuntimeType::Object }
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
        let kinds = kinds.into_iter().filter(|ty| ty.is_primitive());
        kinds.min_by_key(|ty| ty.rank()).unwrap_or(RuntimeType::Object)
      }
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)) => {
        let types = union.types.iter().map(|ty| self.declared_runtime_type(block, ty));
        common(types.collect::<Vec<_>>())
      }
      _ => return None,
    })
  }
}
