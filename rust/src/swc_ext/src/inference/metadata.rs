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

use swc_ecma_ast::*;

use super::declarations::{Binding, Shape};
use super::signatures::SignatureKind;
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// The constructor of the values of a type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum RuntimeType {
  Array,
  BigInt,
  Boolean,
  Function,
  Number,
  Object,
  String,
  Symbol,
  /// There is none for `void`, `null` and `never`.
  Void,
}

/// What a name in a type refers to.
pub(crate) enum NameKind {
  /// A class of the program. Its name is also a value, unless the class is only declared.
  Class { is_ambient: bool },
  /// Something that TypeScript itself declares.
  Global,
  /// An alias, an interface, an enum or a type parameter.
  Type,
  /// An import that never has a value.
  TypeImport,
  /// Another import, or a name without a declaration.
  Unknown,
}

/// The common result of several types, or an object.
fn common(types: impl IntoIterator<Item = RuntimeType>) -> RuntimeType {
  let mut types = types.into_iter();
  let first = types.next().unwrap_or(RuntimeType::Void);
  if types.all(|ty| ty == first) {
    first
  } else {
    RuntimeType::Object
  }
}

impl<'a> Symbols<'a> {
  /// What the name of a type refers to in a namespace.
  pub(crate) fn name_kind(&mut self, block: usize, name: &'a TsEntityName) -> NameKind {
    if let Some(is_ambient) = self.nested(|symbols| symbols.named_class(block, name)) {
      return NameKind::Class { is_ambient };
    }
    let root = crate::type_only::entity_root(name);
    let key = root.to_id();
    let is_known = self.inference.type_names.contains_key(&key) || self.inference.bindings.contains_key(&key);
    if !is_known && self.is_type_import(block, root) {
      return NameKind::TypeImport;
    }
    let is_global = self.is_unresolved(root) && self.is_global_type(block, &root.sym);
    if is_global {
      return if name.is_ident() {
        NameKind::Global
      } else {
        NameKind::Unknown
      };
    }
    if is_known || self.is_unresolved(root) {
      NameKind::Type
    } else {
      NameKind::Unknown
    }
  }

  /// Whether a class with a name is only declared, if there is one.
  fn named_class(&mut self, block: usize, name: &'a TsEntityName) -> Option<bool> {
    let scope = match name {
      TsEntityName::Ident(id) => match self.inference.bindings.get(&id.to_id()) {
        Some(Binding::Alias(block, name)) => {
          let (block, name) = (*block, *name);
          return self.nested(|symbols| symbols.named_class(block, name));
        }
        Some(Binding::Object(scope)) => *scope,
        Some(Binding::Variable(_)) => return None,
        None if self.is_unresolved(id) => self.object(&self.lookup(block, &id.sym, false))?,
        None => return None,
      },
      TsEntityName::TsQualifiedName(qualified) => {
        let Type::Object(scope) = self.request(|symbols| symbols.namespace_type(block, &qualified.left))? else {
          return None;
        };
        self.object(&(scope, qualified.right.sym.clone()))?
      }
    };
    self
      .inference
      .instances
      .contains_key(&scope)
      .then(|| self.is_ambient(scope))
  }

  /// The constructor of a type that has a name, or of a part of it. A class only counts as an object there.
  pub(crate) fn runtime_type(&mut self, block: usize, ty: &'a TsType) -> RuntimeType {
    if let TsType::TsTypeRef(reference) = ty
      && let Some((parent, alias)) = self.type_alias(block, &reference.type_name)
      && let Some(params) = &alias.type_params
    {
      // TypeScript only looks at the declaration, not at the arguments.
      let result = self.nested(|symbols| {
        let scope = symbols.parameter_scope(parent, params);
        Some(symbols.runtime_type(scope, &alias.type_ann))
      });
      return result.unwrap_or(RuntimeType::Object);
    }
    let known = self.request(|symbols| {
      let ty = symbols.type_of(block, ty)?;
      symbols.runtime_type_of(&ty)
    });
    let result = known.or_else(|| self.nested(|symbols| symbols.written_runtime_type(block, ty)));
    result.unwrap_or(RuntimeType::Object)
  }

  fn runtime_type_of(&mut self, ty: &Type) -> Option<RuntimeType> {
    let members = self.expand(ty);
    let is_null = |ty: &Type| ty.is_nullish() && !ty.is_undefined();
    if members.iter().any(is_null) && members.len() > 1 {
      // No type has all of these values.
      return Some(RuntimeType::Object);
    }
    let mut types = vec![];
    for member in &members {
      let mut runtime_type = self.runtime_type_of_member(member)?;
      if members.len() > 1 && matches!(runtime_type, RuntimeType::Array | RuntimeType::Function) {
        runtime_type = RuntimeType::Object;
      }
      types.push(runtime_type);
    }
    Some(common(types))
  }

  fn runtime_type_of_member(&mut self, ty: &Type) -> Option<RuntimeType> {
    Some(match ty.plain() {
      Type::Branded(primitive, _) => return self.runtime_type_of_member(primitive),
      Type::Function(_) => RuntimeType::Function,
      Type::Literal(value, _) => match value {
        Literal::BigInt(_) => RuntimeType::BigInt,
        Literal::Boolean(_) => RuntimeType::Boolean,
        Literal::Null | Literal::Undefined | Literal::Void => RuntimeType::Void,
        Literal::Number(_) => RuntimeType::Number,
        Literal::String(_) => RuntimeType::String,
      },
      Type::Number => RuntimeType::Number,
      Type::Object(scope) if self.inference.shapes.get(scope).is_some_and(Shape::is_list) => RuntimeType::Array,
      ty @ Type::Object(_) => match self.signatures_of(ty, SignatureKind::Call) {
        Some(signatures) if !signatures.is_empty() => RuntimeType::Function,
        _ => RuntimeType::Object,
      },
      Type::Other => return None,
      Type::String => RuntimeType::String,
      Type::Symbol | Type::Unique(_) => RuntimeType::Symbol,
      _ => RuntimeType::Object,
    })
  }

  /// The constructor that follows from the text of a type, for the ones that cannot name a member.
  fn written_runtime_type(&mut self, block: usize, ty: &'a TsType) -> Option<RuntimeType> {
    Some(match ty {
      TsType::TsConditionalType(conditional) => {
        let types = [&conditional.true_type, &conditional.false_type].map(|ty| self.runtime_type(block, ty));
        common(types)
      }
      TsType::TsKeywordType(keyword) if keyword.kind == TsKeywordTypeKind::TsBigIntKeyword => RuntimeType::BigInt,
      TsType::TsLitType(TsLitType { lit: TsLit::Tpl(_), .. }) => RuntimeType::String,
      TsType::TsParenthesizedType(ty) => self.runtime_type(block, &ty.type_ann),
      TsType::TsTypeRef(reference) => {
        let (block, alias) = self.type_alias(block, &reference.type_name)?;
        self.runtime_type(block, &alias.type_ann)
      }
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)) => {
        let types: Vec<_> = union.types.iter().map(|ty| self.runtime_type(block, ty)).collect();
        common(types)
      }
      _ => return None,
    })
  }
}
