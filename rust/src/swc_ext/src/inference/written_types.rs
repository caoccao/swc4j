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
//! Types that no program writes, but that the inference reads like the other ones, e.g. the parameters of a signature that
//! TypeScript makes of several functions.

use std::cell::OnceCell;

use swc_common::DUMMY_SP;
use swc_ecma_ast::*;

use super::types::Type;
use crate::symbols::Symbols;

/// Keeps the types until the end of the program, so that they live as long as the types of the program. It is a list in which
/// each type owns the next one.
#[derive(Default)]
pub(crate) struct WrittenTypes(OnceCell<Box<(TsType, WrittenTypes)>>);

impl WrittenTypes {
  /// Add a type at the end of the list. The result has the new end.
  fn add(&self, ty: TsType) -> (&TsType, &Self) {
    let node = self.0.get_or_init(|| Box::new((ty, Self::default())));
    (&node.0, &node.1)
  }
}

impl Drop for WrittenTypes {
  fn drop(&mut self) {
    // A long list must not need a deep stack.
    let mut next = self.0.take();
    while let Some(mut node) = next {
      next = node.1.0.take();
    }
  }
}

pub(super) fn array_of(ty: TsType) -> TsType {
  TsType::TsArrayType(TsArrayType {
    span: DUMMY_SP,
    elem_type: Box::new(ty),
  })
}

pub(super) fn intersection_of(types: Vec<TsType>) -> TsType {
  let types = types.into_iter().map(Box::new).collect();
  let ty = TsIntersectionType { span: DUMMY_SP, types };
  TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(ty))
}

pub(super) fn keyword(kind: TsKeywordTypeKind) -> TsType {
  TsType::TsKeywordType(TsKeywordType { span: DUMMY_SP, kind })
}

/// The type `T[0]`, or `T[number]` without an index.
pub(super) fn member_of(ty: TsType, index: Option<usize>) -> TsType {
  let index = match index {
    Some(index) => TsType::TsLitType(TsLitType {
      span: DUMMY_SP,
      lit: TsLit::Number((index as f64).into()),
    }),
    None => keyword(TsKeywordTypeKind::TsNumberKeyword),
  };
  TsType::TsIndexedAccessType(TsIndexedAccessType {
    span: DUMMY_SP,
    readonly: false,
    obj_type: Box::new(ty),
    index_type: Box::new(index),
  })
}

pub(super) fn union_of(types: Vec<TsType>) -> TsType {
  let types = types.into_iter().map(Box::new).collect();
  let ty = TsUnionType { span: DUMMY_SP, types };
  TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(ty))
}

impl<'a> Symbols<'a> {
  /// Keep a type so that the inference can read it like the ones of the program.
  pub(super) fn keep_written(&mut self, ty: TsType) -> Option<&'a TsType> {
    let (ty, next) = self.inference.written_types?.add(ty);
    self.inference.written_types = Some(next);
    Some(ty)
  }

  /// A name for a type in a scope.
  pub(super) fn name_of_type(&mut self, block: usize, ty: Option<Type>) -> Ident {
    // No program has such a name.
    let name = format!("\0type{}", self.new_scope());
    let id = Ident::new_no_ctxt(name.into(), DUMMY_SP);
    self.bind_type(block, id.to_id(), ty);
    id
  }

  /// The same as a type that refers to the name.
  pub(super) fn named(&mut self, block: usize, ty: Option<Type>) -> TsType {
    TsType::TsTypeRef(TsTypeRef {
      span: DUMMY_SP,
      type_name: self.name_of_type(block, ty).into(),
      type_params: None,
    })
  }
}
