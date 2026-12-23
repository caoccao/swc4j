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

//! The types in the metadata of decorators, as TypeScript writes them.

use std::collections::HashMap;

use swc_common::{DUMMY_SP, EqIgnoreSpan, Span, Spanned, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;

use super::scopes::{Annotation, Annotations, read_annotations};
use crate::decorators::AccessorNames;
use crate::inference::{NameKind, RuntimeType, is_library_alias, library_type, pattern_annotation};
use crate::symbols::Symbols;
use crate::type_only::entity_root;

/// A global object that the metadata uses. It stays the same if the program has a variable with this name.
pub(super) fn intrinsic(name: &str) -> Expr {
  Ident::new_no_ctxt(name.into(), DUMMY_SP).into()
}

impl RuntimeType {
  fn into_expr(self) -> Expr {
    intrinsic(match self {
      Self::Array => "Array",
      Self::BigInt => "BigInt",
      Self::Boolean => "Boolean",
      Self::Function => "Function",
      Self::Number => "Number",
      Self::Object => "Object",
      Self::String => "String",
      Self::Symbol => "Symbol",
      Self::Never | Self::Void => return *Expr::undefined(DUMMY_SP),
    })
  }
}

/// The type of each argument of a rest parameter.
pub(super) fn rest_element(ty: &TsType) -> Option<&TsType> {
  match ty {
    TsType::TsArrayType(array) => Some(&array.elem_type),
    TsType::TsTypeRef(TsTypeRef {
      type_params: Some(args),
      ..
    }) => match args.params.as_slice() {
      [element] => Some(element),
      _ => None,
    },
    _ => None,
  }
}

/// The annotation of a parameter, or of each argument of a rest parameter.
pub(super) fn parameter_type(pat: &Pat) -> Option<&TsType> {
  let ty = pattern_annotation(pat)?;
  if pat.is_rest() { rest_element(ty) } else { Some(ty) }
}

/// The annotation of a parameter that also declares a property.
pub(super) fn property_type(param: &TsParamProp) -> Option<&TsType> {
  let id = crate::inference::parameter_name(param)?;
  id.type_ann.as_ref().map(|ty| &*ty.type_ann)
}

/// The expressions for the types of a program by their positions.
#[derive(Default)]
pub(super) struct TypeValues(HashMap<Span, Expr>);

impl TypeValues {
  pub fn read(module: &mut Module, names: &AccessorNames, unresolved: SyntaxContext) -> Self {
    let annotations = read_annotations(module, names, unresolved);
    if annotations.found.is_empty() {
      return Self::default();
    }
    let mut symbols = Symbols::new(&module.body, unresolved);
    for (namespace, declaration) in &annotations.nested {
      symbols.local_declaration(*namespace, declaration);
    }
    let params = annotations.params.iter();
    symbols.add_type_params(params.map(|(id, constraint)| (id.clone(), constraint.as_ref())));
    let mut serializer = Serializer {
      annotations: &annotations,
      block: 0,
      symbols,
    };
    let values = annotations.found.iter().map(|Annotation { namespace, ty }| {
      let block = namespace.and_then(|body| serializer.symbols.namespace_block(body));
      serializer.block = block.unwrap_or_default();
      (ty.span(), serializer.value(ty))
    });
    Self(values.collect())
  }

  /// The value of a type, or of a missing one.
  pub fn get(&self, ty: Option<&TsType>) -> Expr {
    let value = ty.and_then(|ty| self.0.get(&ty.span()));
    value.cloned().unwrap_or_else(|| intrinsic("Object"))
  }
}

struct Serializer<'a> {
  annotations: &'a Annotations,
  block: usize,
  symbols: Symbols<'a>,
}

impl<'a> Serializer<'a> {
  fn value(&mut self, ty: &'a TsType) -> Expr {
    let ty = match ty {
      TsType::TsArrayType(_) | TsType::TsTupleType(_) => RuntimeType::Array,
      TsType::TsConditionalType(ty) => return self.common(vec![&ty.true_type, &ty.false_type], false),
      TsType::TsFnOrConstructorType(_) => RuntimeType::Function,
      TsType::TsKeywordType(keyword) => match keyword.kind {
        TsKeywordTypeKind::TsBigIntKeyword => RuntimeType::BigInt,
        TsKeywordTypeKind::TsBooleanKeyword => RuntimeType::Boolean,
        TsKeywordTypeKind::TsNeverKeyword
        | TsKeywordTypeKind::TsNullKeyword
        | TsKeywordTypeKind::TsUndefinedKeyword
        | TsKeywordTypeKind::TsVoidKeyword => RuntimeType::Void,
        TsKeywordTypeKind::TsNumberKeyword => RuntimeType::Number,
        TsKeywordTypeKind::TsStringKeyword => RuntimeType::String,
        TsKeywordTypeKind::TsSymbolKeyword => RuntimeType::Symbol,
        _ => RuntimeType::Object,
      },
      TsType::TsLitType(literal) => match literal.lit {
        TsLit::BigInt(_) => RuntimeType::BigInt,
        TsLit::Bool(_) => RuntimeType::Boolean,
        TsLit::Number(_) => RuntimeType::Number,
        TsLit::Str(_) | TsLit::Tpl(_) => RuntimeType::String,
      },
      TsType::TsParenthesizedType(ty) => return self.value(&ty.type_ann),
      TsType::TsTypeOperator(operator) if operator.op == TsTypeOperatorOp::ReadOnly => {
        return self.value(&operator.type_ann);
      }
      TsType::TsTypePredicate(predicate) if predicate.asserts => RuntimeType::Void,
      TsType::TsTypePredicate(_) => RuntimeType::Boolean,
      TsType::TsTypeRef(reference) => return self.reference(ty, &reference.type_name),
      TsType::TsUnionOrIntersectionType(ty) => {
        let (types, is_intersection) = match ty {
          TsUnionOrIntersectionType::TsIntersectionType(ty) => (&ty.types, true),
          TsUnionOrIntersectionType::TsUnionType(ty) => (&ty.types, false),
        };
        return self.common(types.iter().map(|ty| &**ty).collect(), is_intersection);
      }
      _ => RuntimeType::Object,
    };
    ty.into_expr()
  }

  /// The value that all parts of a type have.
  fn common(&mut self, types: Vec<&'a TsType>, is_intersection: bool) -> Expr {
    let mut common: Option<Expr> = None;
    for mut ty in types {
      while let TsType::TsParenthesizedType(inner) = ty {
        ty = &inner.type_ann;
      }
      match ty.as_ts_keyword_type().map(|keyword| keyword.kind) {
        Some(TsKeywordTypeKind::TsAnyKeyword) => return RuntimeType::Object.into_expr(),
        Some(TsKeywordTypeKind::TsNeverKeyword) if is_intersection => return RuntimeType::Void.into_expr(),
        Some(TsKeywordTypeKind::TsUnknownKeyword) if !is_intersection => return RuntimeType::Object.into_expr(),
        Some(TsKeywordTypeKind::TsNeverKeyword | TsKeywordTypeKind::TsUnknownKeyword) => continue,
        _ => {}
      }
      let value = self.value(ty);
      let object = RuntimeType::Object.into_expr();
      // TypeScript stops at the first object, even before `never`.
      let is_object = value.eq_ignore_span(&object);
      if is_object || common.as_ref().is_some_and(|common| !common.eq_ignore_span(&value)) {
        return object;
      }
      common = Some(value);
    }
    common.unwrap_or_else(|| RuntimeType::Void.into_expr())
  }

  fn reference(&mut self, ty: &'a TsType, name: &'a TsEntityName) -> Expr {
    let root = entity_root(name);
    let object = RuntimeType::Object;
    if self.annotations.unknown.contains(&root.span.lo) {
      return object.into_expr();
    }
    if let TsEntityName::Ident(id) = name
      && let Some(constraint) = self.annotations.params.get(&id.to_id())
    {
      // Only the constraint tells something about the values of a type parameter.
      let ty = constraint
        .as_ref()
        .map(|constraint| self.symbols.runtime_type(self.block, constraint));
      let is_primitive = |ty: &RuntimeType| !matches!(ty, RuntimeType::Array | RuntimeType::Function);
      return ty.filter(is_primitive).unwrap_or(object).into_expr();
    }
    if name.is_ident() && self.annotations.classes.contains(&root.span.lo) {
      return entity(name);
    }
    let is_hidden = self.annotations.hidden.contains(&root.span.lo);
    match self.symbols.name_kind(self.block, name) {
      NameKind::Class { is_ambient: false } if !is_hidden => entity(name),
      NameKind::Class { is_ambient: true } if !is_hidden => checked(name, Access::Uncertain),
      NameKind::Unknown if !is_hidden => {
        if name.is_ident() {
          function_or_object(|| entity(name))
        } else if self.symbols.is_unresolved(root) {
          checked(name, Access::Uncertain)
        } else {
          checked(name, Access::Declared)
        }
      }
      NameKind::Global => match name.as_ident().map(|id| &*id.sym) {
        Some(name) if let Some(ty) = library_type(name) => ty.into_expr(),
        Some(name) if is_library_alias(name) => object.into_expr(),
        _ if is_hidden => object.into_expr(),
        Some("Boolean") => RuntimeType::Boolean.into_expr(),
        Some("Function") => RuntimeType::Function.into_expr(),
        Some("Number") => RuntimeType::Number.into_expr(),
        Some("String") => RuntimeType::String.into_expr(),
        // These are functions, but no constructors of the type.
        Some("BigInt" | "Object" | "Symbol") => object.into_expr(),
        _ => function_or_object(|| entity(name)),
      },
      NameKind::Type { variable } => {
        // `type A = InstanceType<typeof A>` belongs to a constant that creates objects.
        let mut value = name.clone();
        let variable = match self.annotations.merged.get(&root.span.lo) {
          Some(context) if let TsEntityName::Ident(id) = &mut value => {
            id.ctxt = *context;
            Some(id.to_id())
          }
          _ => variable.filter(|_| !is_hidden),
        };
        match variable.map(|id| self.symbols.is_constructor(&id)) {
          Some(Some(true)) => entity(&value),
          // The variable can get its value later.
          Some(None) => checked(&value, Access::Uncertain),
          Some(Some(false)) | None => self.symbols.runtime_type(self.block, ty).into_expr(),
        }
      }
      NameKind::Class { .. } | NameKind::TypeImport | NameKind::Unknown => object.into_expr(),
    }
  }
}

fn entity(name: &TsEntityName) -> Expr {
  match name {
    TsEntityName::Ident(id) => Ident {
      span: DUMMY_SP,
      ..id.clone()
    }
    .into(),
    TsEntityName::TsQualifiedName(name) => entity(&name.left).make_member(name.right.sym.clone().into()).into(),
  }
}

/// `value === "function" ? value : Object` for the type of a value.
fn function_or_object(value: impl Fn() -> Expr) -> Expr {
  let ty = UnaryExpr {
    span: DUMMY_SP,
    op: UnaryOp::TypeOf,
    arg: Box::new(value()),
  };
  CondExpr {
    span: DUMMY_SP,
    test: Box::new(ty.make_bin(BinaryOp::EqEqEq, Str::from("function"))),
    cons: Box::new(value()),
    alt: Box::new(intrinsic("Object")),
  }
  .into()
}

/// Whether the first name of a type surely has a value.
#[derive(Clone, Copy, PartialEq)]
enum Access {
  /// The name of an import.
  Declared,
  /// The program can run without a value for the name, or before it has one.
  Uncertain,
}

/// The value of a name if it is a function, or else `Object`, because a name without a known declaration can be a type. A
/// getter for one of the names can have another result the next time, so the code reads each of them once:
/// `((value) => typeof value === "function" ? value : Object)(A.B?.C)`.
fn checked(name: &TsEntityName, access: Access) -> Expr {
  let mut names = vec![];
  let mut root = name;
  while let TsEntityName::TsQualifiedName(qualified) = root {
    names.push(&qualified.right);
    root = &qualified.left;
  }
  let mut value = match access {
    Access::Declared => entity(root),
    Access::Uncertain => value_or_undefined(entity(root)),
  };
  for name in names.into_iter().rev() {
    value = OptChainExpr {
      span: DUMMY_SP,
      optional: true,
      base: Box::new(OptChainBase::Member(value.make_member(name.sym.clone().into()))),
    }
    .into();
  }
  let param = Ident::new_private("_value".into(), DUMMY_SP);
  let function = ArrowExpr {
    params: vec![param.clone().into()],
    body: Box::new(ArrowFunctionBody::Expr(Box::new(function_or_object(|| {
      param.clone().into()
    })))),
    ..Default::default()
  };
  Expr::from(function).as_call(DUMMY_SP, vec![value.as_arg()])
}

/// `(() => { try { return A; } catch {} })()`. Even `typeof A` fails for a variable without a value.
fn value_or_undefined(value: Expr) -> Expr {
  let stmt = TryStmt {
    block: BlockStmt {
      stmts: vec![value.into_return_stmt().into()],
      ..Default::default()
    },
    handler: Some(Default::default()),
    ..Default::default()
  };
  let function = ArrowExpr {
    body: Box::new(ArrowFunctionBody::FunctionBody(FunctionBody {
      span: DUMMY_SP,
      stmts: vec![stmt.into()],
    })),
    ..Default::default()
  };
  Expr::from(function).as_call(DUMMY_SP, vec![])
}
