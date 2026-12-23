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
use swc_ecma_visit::{Visit, VisitWith};

use super::collect::is_decorated;
use crate::inference::{NameKind, RuntimeType, pattern_annotation};
use crate::symbols::Symbols;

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
      Self::Void => return *Expr::undefined(DUMMY_SP),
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

/// An annotation that the metadata of a class can use, and the namespace around it.
struct Annotation {
  namespace: Option<Span>,
  ty: TsType,
}

/// Finds everything that tells about the types of decorated classes.
#[derive(Default)]
struct Annotations {
  found: Vec<Annotation>,
  /// Whether the current position is in a function, whose declarations nothing else reads.
  in_function: bool,
  namespace: Option<Span>,
  /// The types and the classes in functions.
  nested: Vec<Stmt>,
  /// The constraints of the type parameters.
  params: HashMap<Id, Option<TsType>>,
}

impl Annotations {
  fn add(&mut self, ty: Option<&TsType>) {
    self.found.extend(ty.map(|ty| Annotation {
      namespace: self.namespace,
      ty: ty.clone(),
    }));
  }

  fn with_function(&mut self, visit: impl FnOnce(&mut Self)) {
    let parent = std::mem::replace(&mut self.in_function, true);
    visit(self);
    self.in_function = parent;
  }
}

impl Visit for Annotations {
  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    self.with_function(|this| arrow.visit_children_with(this));
  }

  fn visit_class(&mut self, class: &Class) {
    if is_decorated(class) {
      for member in &class.body {
        match member {
          ClassMember::AutoAccessor(accessor) => self.add(accessor.type_ann.as_ref().map(|ty| &*ty.type_ann)),
          ClassMember::ClassProp(prop) => self.add(prop.type_ann.as_ref().map(|ty| &*ty.type_ann)),
          ClassMember::Constructor(constructor) => {
            for param in &constructor.params {
              self.add(match param {
                ParamOrTsParamProp::Param(param) => parameter_type(&param.pat),
                ParamOrTsParamProp::TsParamProp(param) => property_type(param),
              });
            }
          }
          ClassMember::Method(method) => {
            let params = method.function.params.iter();
            params.for_each(|param| self.add(parameter_type(&param.pat)));
            self.add(method.function.return_type.as_ref().map(|ty| &*ty.type_ann));
          }
          _ => {}
        }
      }
    }
    class.visit_children_with(self);
  }

  fn visit_function(&mut self, function: &Function) {
    self.with_function(|this| function.visit_children_with(this));
  }

  fn visit_static_block(&mut self, block: &StaticBlock) {
    self.with_function(|this| block.visit_children_with(this));
  }

  fn visit_stmt(&mut self, stmt: &Stmt) {
    if self.in_function
      && let Stmt::Decl(decl) = stmt
    {
      self.nested.extend(match decl {
        // Only its name counts.
        Decl::Class(class) => Some(Stmt::Decl(Decl::Class(ClassDecl {
          class: Default::default(),
          declare: class.declare,
          ident: class.ident.clone(),
        }))),
        Decl::TsEnum(_) | Decl::TsInterface(_) | Decl::TsTypeAlias(_) => Some(stmt.clone()),
        _ => None,
      });
    }
    stmt.visit_children_with(self);
  }

  fn visit_ts_module_block(&mut self, body: &TsModuleBlock) {
    let parent = self.namespace.replace(body.span);
    body.visit_children_with(self);
    self.namespace = parent;
  }

  fn visit_ts_type_param(&mut self, param: &TsTypeParam) {
    let constraint = param.constraint.as_deref().cloned();
    self.params.insert(param.name.to_id(), constraint);
    param.visit_children_with(self);
  }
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
  pub fn read(module: &Module, unresolved: SyntaxContext) -> Self {
    let mut annotations = Annotations::default();
    module.visit_with(&mut annotations);
    if annotations.found.is_empty() {
      return Self::default();
    }
    let mut serializer = Serializer {
      block: 0,
      params: &annotations.params,
      symbols: Symbols::new(&module.body, &annotations.nested, unresolved),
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
  block: usize,
  params: &'a HashMap<Id, Option<TsType>>,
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
      if common.as_ref().is_some_and(|common| !common.eq_ignore_span(&value)) {
        return RuntimeType::Object.into_expr();
      }
      common = Some(value);
    }
    common.unwrap_or_else(|| RuntimeType::Void.into_expr())
  }

  fn reference(&mut self, ty: &'a TsType, name: &'a TsEntityName) -> Expr {
    if let TsEntityName::Ident(id) = name
      && let Some(constraint) = self.params.get(&id.to_id())
    {
      // Only the constraint tells something about the values of a type parameter.
      let ty = constraint
        .as_ref()
        .map(|constraint| self.symbols.runtime_type(self.block, constraint));
      let is_primitive = |ty: &RuntimeType| !matches!(ty, RuntimeType::Array | RuntimeType::Function);
      return ty.filter(is_primitive).unwrap_or(RuntimeType::Object).into_expr();
    }
    match self.symbols.name_kind(self.block, name) {
      NameKind::Class { is_ambient: false } => entity(name),
      NameKind::Class { is_ambient: true } | NameKind::Unknown => checked(name),
      NameKind::Global => match name.as_ident().map(|id| &*id.sym) {
        Some("Array" | "ReadonlyArray") => RuntimeType::Array.into_expr(),
        Some("Boolean") => RuntimeType::Boolean.into_expr(),
        Some("Function") => RuntimeType::Function.into_expr(),
        Some("Number") => RuntimeType::Number.into_expr(),
        Some("String") => RuntimeType::String.into_expr(),
        // These are functions, but no constructors of the type.
        Some("BigInt" | "Object" | "Symbol") => RuntimeType::Object.into_expr(),
        _ => checked(name),
      },
      NameKind::Type => self.symbols.runtime_type(self.block, ty).into_expr(),
      NameKind::TypeImport => RuntimeType::Object.into_expr(),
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

/// `typeof A !== "undefined" && typeof A.B === "function" ? A.B : Object`. A name without a known declaration can be a type.
fn checked(name: &TsEntityName) -> Expr {
  let test = |name: &TsEntityName, op: BinaryOp, expected: &str| {
    let ty = UnaryExpr {
      span: DUMMY_SP,
      op: UnaryOp::TypeOf,
      arg: Box::new(entity(name)),
    };
    ty.make_bin(op, Str::from(expected))
  };
  let mut condition = test(name, BinaryOp::EqEqEq, "function");
  let mut parent = name;
  while let TsEntityName::TsQualifiedName(qualified) = parent {
    parent = &qualified.left;
    condition = test(parent, BinaryOp::NotEqEq, "undefined").make_bin(BinaryOp::LogicalAnd, condition);
  }
  CondExpr {
    span: DUMMY_SP,
    test: Box::new(condition),
    cons: Box::new(entity(name)),
    alt: Box::new(intrinsic("Object")),
  }
  .into()
}
