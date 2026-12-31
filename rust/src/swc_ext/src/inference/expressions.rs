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

//! Infers the types of expressions as far as they can name a member.
//!
//! In TypeScript, `F[k] = 1` declares a property `x` of the function `F` if
//! the type of `k` is the literal type `"x"`. The value of `k` does not
//! count, e.g. `let k = "x"` has the type `string`. This follows the rules of
//! TypeScript for declarations, literals, type annotations and assignments.
//! `None` stands for a type that it does not know, such as the one of an
//! import.

use std::rc::Rc;

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::builder::is_logical_assignment;
use super::contexts::Call;
use super::declarations::{Field, FunctionBody, MAX_KEY_LENGTH, Names, Property, Shape};
use super::facts::{Facts, TYPE_NAMES};
use super::flow::{address, reference_expr};
use super::lists::{Element, ElementKind, Part};
use super::narrowing::FINAL;
use super::overloads::CallSite;
use super::references::private_name;
use super::signatures::SignatureKind;
use super::substitution::{WaitingType, WaitingValue};
use super::types::{Literal, MAX_TYPES, Origin, Type, is_numeric, is_symbol_name};
use crate::symbols::Symbols;
use crate::type_only::entity_root;

/// What the surrounding expression asks of a literal.
#[derive(Clone, Default)]
pub(super) struct Context {
  /// Inside of `as const`.
  pub is_constant: bool,
  /// The variables that receive the parts of the value decide whether a literal type stays.
  pub is_destructured: bool,
  /// The type of the place for the value, which can be unknown.
  pub expected: Option<Option<Type>>,
  /// `Object.freeze()` keeps the literal types of the properties.
  pub is_frozen: bool,
  /// The value is the list of `f(...["x", 1])`, whose elements are arguments.
  pub is_spread: bool,
}

impl<'a> Symbols<'a> {
  pub fn expression_type(&mut self, block: usize, expr: &'a Expr) -> Option<Type> {
    self.expression(block, expr, &Context::default())
  }

  /// The type of a value for a variable or a member of this type.
  pub(super) fn initializer(&mut self, block: usize, expr: &'a Expr, expected: Option<Option<Type>>) -> Option<Type> {
    let context = Context {
      expected,
      ..Default::default()
    };
    self.expression(block, expr, &context)
  }

  /// The type of a value that an assignment takes apart, for targets of a type.
  pub(super) fn destructured_type(&mut self, block: usize, expr: &'a Expr, expected: Option<Type>) -> Option<Type> {
    let context = Context {
      expected: Some(expected),
      is_destructured: true,
      ..Default::default()
    };
    self.expression(block, expr, &context)
  }

  /// The type of each value that a loop reads from an expression.
  pub(super) fn element_type(&mut self, block: usize, expr: &'a Expr, is_await: bool) -> Option<Type> {
    let ty = self.expression_type(block, expr)?;
    if is_await {
      self.iteration(&ty, true)?.yielded
    } else {
      self.element(&ty)
    }
  }

  pub(super) fn expression(&mut self, block: usize, expr: &'a Expr, context: &Context) -> Option<Type> {
    self.nested(|symbols| symbols.nested_expression(block, expr, context))
  }

  fn nested_expression(&mut self, block: usize, expr: &'a Expr, context: &Context) -> Option<Type> {
    // A literal for `const T` is read like one with `as const`. The type of a name stays the same.
    let is_literal = matches!(
      expr,
      Expr::Array(_) | Expr::Lit(_) | Expr::Object(_) | Expr::Tpl(_) | Expr::Unary(_)
    );
    if (is_literal || matches!(expr, Expr::Member(_)))
      && !context.is_constant
      && let Some(Some(expected)) = &context.expected
      && self.is_const_place(expected)
      && (is_literal || self.is_enum_member(block, expr))
    {
      let context = Context {
        expected: context.expected.clone(),
        is_constant: true,
        ..Default::default()
      };
      return self.nested_expression(block, expr, &context).map(Type::fix);
    }
    let literal = |value| {
      let origin = if context.is_constant {
        Origin::Fixed
      } else {
        Origin::Fresh
      };
      Some(Type::Literal(value, origin))
    };
    if self.inference.argument_depth > 0
      && (matches!(expr, Expr::Call(_) | Expr::New(_)) || matches!(expr, Expr::OptChain(chain) if chain.base.is_call()))
    {
      let key = (block, address(expr));
      if let Some(known) = self.inference.nested_calls.get(&key) {
        return known.clone();
      }
      let (value, origin) = self.track(|symbols| symbols.value(block, expr, context, literal));
      if origin == FINAL {
        self.inference.nested_calls.insert(key, value.clone());
      }
      return value;
    }
    let ty = self.value(block, expr, context, literal);
    match expr {
      Expr::Ident(_) | Expr::Member(_) | Expr::OptChain(_) | Expr::SuperProp(_) => {
        ty.map(|ty| self.without_barrier(ty))
      }
      _ => ty,
    }
  }

  /// Whether an expression such as `E.A` names a member of an enum, which TypeScript also accepts with `as const`.
  pub(super) fn is_enum_member(&mut self, block: usize, expr: &'a Expr) -> bool {
    let Expr::Member(member) = expr else { return false };
    let object = member.obj.unwrap_parens();
    let is_name = matches!(object, Expr::Ident(_) | Expr::Member(_));
    is_name && matches!(self.expression_type(block, object), Some(Type::Object(scope)) if self.inference.is_enum(scope))
  }

  /// Whether a place has the type of a type parameter such as `const T`, also with other types as in `T & {}` or `[...T]`.
  pub(super) fn is_const_place(&mut self, ty: &Type) -> bool {
    if self.inference.const_params.is_empty() {
      return false;
    }
    ty.members().iter().any(|ty| match ty {
      Type::Branded(plain, _) => self.is_const_place(plain),
      Type::Object(scope) if self.inference.shapes.get(scope).is_some_and(Shape::is_list) => {
        let elements = self.list_elements(*scope).unwrap_or_default();
        let mut types = elements.iter().filter_map(|element| element.ty.as_ref());
        types.any(|ty| matches!(ty, Type::Spread(id) if self.inference.const_params.contains(id)))
      }
      Type::Parameter(id) | Type::Spread(id) => self.inference.const_params.contains(id),
      Type::Waiting(index) => match self.inference.waiting[*index].clone() {
        WaitingType::Annotation(block, annotation) => {
          let names = self.parameters_in(block, annotation);
          let mapping = self.mapping_of(block, annotation, &names);
          mapping.is_some_and(|mapping| self.is_const_mapping(&mapping))
        }
        WaitingType::Value(WaitingValue::Both(types)) => types.iter().any(|ty| self.is_const_place(ty)),
        WaitingType::Value(WaitingValue::Intersection(ty, _) | WaitingValue::Uninferred(ty)) => {
          self.is_const_place(&ty)
        }
        WaitingType::Value(_) => false,
      },
      _ => false,
    })
  }

  fn value(
    &mut self,
    block: usize,
    expr: &'a Expr,
    context: &Context,
    literal: impl Fn(Literal) -> Option<Type>,
  ) -> Option<Type> {
    match expr {
      Expr::Array(array) => self.array(block, array, context),
      Expr::This(this) => self.this_type(block, this),
      Expr::Arrow(arrow) => Some(self.function_type(block, FunctionBody::Arrow(arrow))),
      Expr::Assign(assign) => self.assignment_type(block, assign, context),
      Expr::Await(e) => {
        let own = Context {
          is_constant: false,
          ..context.clone()
        };
        let ty = self.expression(block, &e.arg, &own)?;
        self.awaited_type(&ty)
      }
      Expr::Bin(bin) => self.binary(block, bin, context),
      Expr::Call(call) => {
        let Callee::Expr(callee) = &call.callee else {
          return None;
        };
        let call = Call {
          args: &call.args,
          callee,
          is_new: false,
          type_args: call.type_args.as_deref(),
        };
        self.call(block, call, context)
      }
      Expr::Class(class) => {
        let scope = self.new_scope();
        self.class(block, scope, class.ident.as_ref(), &class.class);
        Some(Type::Object(scope))
      }
      Expr::Cond(cond) => {
        let own = Context {
          is_constant: false,
          ..context.clone()
        };
        let context = &own;
        let mut cond = cond;
        let mut types = vec![];
        loop {
          types.push(self.expression(block, &cond.cons, context));
          match &*cond.alt {
            Expr::Cond(alternate) => cond = alternate,
            alternate => {
              types.push(self.expression(block, alternate, context));
              return self.union_of_results(types);
            }
          }
        }
      }
      Expr::Fn(function) => Some(self.function_type(block, FunctionBody::Function(&function.function))),
      Expr::Ident(id) => self.identifier(block, id),
      Expr::Lit(Lit::BigInt(value)) => literal(Literal::BigInt(value.value.to_string().into())),
      Expr::Lit(Lit::Bool(value)) => literal(Literal::Boolean(value.value)),
      Expr::Lit(Lit::Null(_)) => literal(Literal::Null),
      Expr::Lit(Lit::Num(value)) => literal(Literal::number(value.value)),
      Expr::Lit(Lit::Regex(_)) => self.library_type(&"RegExp".into(), &[]),
      Expr::Lit(Lit::Str(value)) => literal(Literal::String(value.value.as_str()?.into())),
      Expr::Lit(_) => Some(Type::Other),
      Expr::OptChain(chain) if let OptChainBase::Call(call) = &*chain.base => {
        self.optional_call(block, chain.optional, call, context)
      }
      Expr::Member(_) | Expr::OptChain(_) => self.member_expression(block, expr).map(|(_, ty)| ty),
      Expr::New(new) => self.new_expression(block, new, context),
      Expr::Object(object) => self.object_literal(block, object, context),
      Expr::Paren(e) => self.expression(block, &e.expr, context),
      Expr::Seq(seq) => self.expression(block, seq.exprs.last()?, context),
      Expr::SuperProp(member) => self.super_member(block, member),
      Expr::TaggedTpl(template) => match self.expression_type(block, &template.tag)? {
        Type::Global(name) if name == "String.raw" => Some(Type::String),
        Type::Function(function) if self.inference.functions[function].type_params.is_none() => {
          self.return_type(function)
        }
        _ => None,
      },
      Expr::Tpl(template) => {
        if let Some(value) = self.fold(block, expr) {
          return literal(value);
        }
        // A place for literal types keeps the ones in the template.
        let expected = context.expected.as_ref().and_then(Option::as_ref);
        if !context.is_constant && !expected.is_some_and(|ty| self.keeps_templates(ty)) {
          return Some(Type::String);
        }
        let types: Vec<_> = template
          .exprs
          .iter()
          .map(|expr| self.expression(block, expr, context))
          .collect();
        self.template(&template.quasis, types)
      }
      Expr::TsAs(TsAsExpr { type_ann, .. }) | Expr::TsTypeAssertion(TsTypeAssertion { type_ann, .. }) => {
        self.annotated_type(block, type_ann)
      }
      Expr::TsConstAssertion(e) => {
        let context = Context {
          expected: context.expected.clone(),
          is_constant: true,
          ..Default::default()
        };
        self.expression(block, &e.expr, &context).map(Type::fix)
      }
      Expr::TsInstantiation(e) => {
        let ty = self.expression(block, &e.expr, context)?;
        let args: Vec<_> = e.type_args.params.iter().map(|ty| self.type_of(block, ty)).collect();
        self.instantiated_value(&ty, &args)
      }
      Expr::TsNonNull(e) => {
        let ty = self.expression(block, &e.expr, context)?;
        let value = self.non_nullish(&ty)?;
        if value.is_never()
          && !ty.is_never()
          && let Some(declared) = self.written_place_type(block, &e.expr)
        {
          // The code only has `null` or `undefined` there, but the program claims that it has something else.
          return self.non_nullish(&declared);
        }
        Some(value)
      }
      Expr::TsSatisfies(e) => {
        // The code around it only sees the resulting type.
        let context = Context {
          expected: Some(self.type_of(block, &e.type_ann)),
          ..Default::default()
        };
        let ty = self.expression(block, &e.expr, &context)?;
        // An unknown type does not tell whether an array is a tuple.
        let is_unclear = context.expected == Some(None) && ty.members().iter().any(|ty| matches!(ty, Type::Object(_)));
        (!is_unclear).then_some(ty)
      }
      Expr::Unary(unary) => match (unary.op, unary.arg.unwrap_parens()) {
        (UnaryOp::Minus, Expr::Lit(Lit::BigInt(value))) => {
          let value = &*value.value;
          let is_zero = value.to_string() == "0";
          literal(Literal::BigInt(if is_zero {
            "0".into()
          } else {
            format!("-{value}").into()
          }))
        }
        (UnaryOp::Minus, Expr::Lit(Lit::Num(value))) => literal(Literal::number(-value.value)),
        (UnaryOp::Plus, Expr::Lit(Lit::Num(value))) => literal(Literal::number(value.value)),
        (UnaryOp::Void, _) => literal(Literal::Undefined),
        (UnaryOp::Minus | UnaryOp::Tilde, arg) => self.arithmetic_type(block, &[arg]),
        (UnaryOp::Plus, _) => Some(Type::Number),
        // The names that the operator returns are no fresh literals, so a variable keeps them.
        (UnaryOp::TypeOf, _) => Some(Type::Union(TYPE_NAMES.map(Type::string).into())),
        (UnaryOp::Bang, arg) => {
          let ty = self.expression_type(block, arg)?;
          let can_be = [Facts::TRUTHY, Facts::FALSY].map(|facts| self.can_be(&ty, facts));
          match can_be {
            [Some(true), Some(false)] => literal(Literal::Boolean(false)),
            [Some(false), Some(true)] => literal(Literal::Boolean(true)),
            [None, _] | [_, None] => None,
            _ => Some(Type::boolean()),
          }
        }
        (UnaryOp::Delete, _) => Some(Type::boolean()),
      },
      Expr::Update(update) => self.arithmetic_type(block, &[&update.arg]),
      Expr::Yield(value) => self.yield_type(block, value),
      _ => None,
    }
  }

  fn function_type(&mut self, block: usize, function: FunctionBody<'a>) -> Type {
    // Ordinary functions capture the parameters but have their own receiver. Arrows retain both.
    let block = if let FunctionBody::Function(body) = function
      && self.inference.initializer_receivers.contains_key(&block)
    {
      let scope = self.type_scope(block);
      if let Some(annotation) = body.this_param.as_ref().and_then(|param| param.type_ann.as_ref())
        && let Some(receiver) = self.type_of(block, &annotation.type_ann)
      {
        self.inference.initializer_receivers.insert(scope, receiver);
      }
      scope
    } else {
      block
    };
    Type::Function(self.inference.add_function(block, function))
  }

  fn assignment_type(&mut self, block: usize, assign: &'a AssignExpr, context: &Context) -> Option<Type> {
    if assign.op == AssignOp::Assign {
      let context = Context {
        expected: self.assigned_context(block, &assign.left),
        ..context.clone()
      };
      return self.expression(block, &assign.right, &context);
    }
    if !is_logical_assignment(assign.op) {
      let target = assign
        .left
        .as_simple()
        .map(|target| self.target_type_before(block, target));
      let left = target.flatten();
      return if assign.op == AssignOp::AddAssign {
        let right = self.expression_type(block, &assign.right);
        self.sum_of([left, right])
      } else {
        let right = self.expression_type(block, &assign.right);
        self.calculated_type([left, right])
      };
    }
    let AssignTarget::Simple(target) = &assign.left else {
      return None;
    };
    let left = self.target_type_before(block, target);
    let op = match assign.op {
      AssignOp::AndAssign => BinaryOp::LogicalAnd,
      AssignOp::OrAssign => BinaryOp::LogicalOr,
      _ => BinaryOp::NullishCoalescing,
    };
    self.logical_operands(block, left, vec![(op, &assign.right)], context)
  }

  fn array(&mut self, block: usize, array: &'a ArrayLit, context: &Context) -> Option<Type> {
    let expected = context.expected.as_ref().and_then(Option::as_ref);
    let is_tuple = context.is_constant || context.is_spread || expected.is_some_and(|ty| self.is_tuple_like(ty));
    if !is_tuple && matches!(context.expected, Some(None)) {
      // The place can ask for a tuple.
      return None;
    }
    if array.elems.is_empty() && !is_tuple {
      return Some(self.shape(Shape {
        is_literal: true,
        ..Shape::array(Some(Type::never()))
      }));
    }
    let mut parts = vec![];
    let mut elements = vec![];
    // The number of the elements before the first spread one, whose positions are known.
    let mut index = Some(0);
    for element in &array.elems {
      let ty = match element {
        Some(element) if element.spread.is_some() => {
          index = None;
          // The place of the array says nothing about a spread value.
          let own = Context {
            is_constant: context.is_constant,
            ..Default::default()
          };
          let source = self.expression(block, &element.expr, &own);
          if is_tuple {
            parts.push(match source {
              Some(source) => Part::Spread(source),
              None => Part::Element(Element::new(ElementKind::Rest, None)),
            });
          } else {
            elements.push(source.and_then(|ty| self.element(&ty)));
          }
          continue;
        }
        Some(element) => {
          let member = self.element_context(context, index);
          self.mutable(block, &element.expr, &member)
        }
        None => Some(Type::fixed(Literal::Undefined)),
      };
      index = index.map(|index| index + 1);
      if is_tuple {
        parts.push(Part::Element(Element::new(ElementKind::Required, ty)));
      } else {
        elements.push(ty);
      }
    }
    if is_tuple {
      // A place for a list that can change also takes one with `as const`.
      let expected = expected.and_then(|ty| self.possible_types(ty));
      let is_mutable = expected.is_some_and(|ty| ty.members().iter().any(|ty| self.has_mutable_list(ty)));
      let ty = self.tuple(parts, context.is_constant && !is_mutable)?;
      if let Type::Object(scope) = &ty
        && let Some(shape) = self.inference.shapes.get_mut(scope)
      {
        shape.is_literal = true;
      }
      return Some(ty);
    }
    let element = self.union_of_results(elements);
    Some(self.shape(Shape {
      is_literal: true,
      ..Shape::array(element)
    }))
  }

  /// The type of a name at its position.
  pub(super) fn identifier(&mut self, block: usize, id: &'a Ident) -> Option<Type> {
    if !self.inference.initializer_parameters.is_empty() {
      let mut scope = Some(block);
      while let Some(parent) = scope {
        if let Some(ty) = self
          .inference
          .initializer_parameters
          .get(&parent)
          .and_then(|params| params.get(&id.to_id()))
        {
          return ty.clone();
        }
        scope = self.parent_block(parent);
      }
    }
    if self.uses_library_value(block, id) {
      return super::library_types::global(&id.sym);
    }
    if let Some(binding) = self.binding(block, id) {
      let declared = self.declared(&binding);
      let declared = self.related_type(&binding, id).unwrap_or(declared);
      let reference = (binding, vec![]);
      return self.narrowed(&reference, declared, address(id), Some(id));
    }
    if Self::is_library_name(id) {
      return super::library_types::global(&id.sym);
    }
    if !self.is_unresolved(id) {
      return None;
    }
    let key = self.lookup(block, &id.sym, true);
    if Some(key.0) == self.inference.global_scope
      && super::library_declarations::is_namespace(&id.sym)
      && self.object(&key).is_some()
    {
      return super::library_types::global(&id.sym);
    }
    if let Some(scope) = self.object(&key) {
      return Some(Type::Object(scope));
    }
    if self.is_declared(&key) {
      return None;
    }
    super::library_types::global(&id.sym)
  }

  /// The type of the name in a type query or an alias.
  pub(super) fn entity(&mut self, block: usize, mut name: &'a TsEntityName) -> Option<Type> {
    let root = entity_root(name);
    let mut path = vec![];
    while let TsEntityName::TsQualifiedName(qualified) = name {
      path.push(qualified.right.sym.clone());
      name = &qualified.left;
    }
    let mut ty = self.identifier(block, root)?;
    let mut reference = self.binding(block, root).map(|id| (id, vec![]));
    for name in path.into_iter().rev() {
      ty = self.member(&ty, &name)?;
      if let Some(reference) = &mut reference {
        reference.1.push(name);
        ty = self.narrowed(reference, Some(ty), address(root), None)?;
      }
    }
    Some(ty)
  }

  /// Return the receiver and its member together so a method call never has to infer the receiver twice.
  pub(super) fn member_expression(&mut self, block: usize, mut expr: &'a Expr) -> Option<(Type, Type)> {
    let mut path = vec![];
    let is_chain = expr.unwrap_parens().is_opt_chain();
    let mut is_optional = false;
    loop {
      let member = match expr {
        Expr::Member(member) => member,
        Expr::OptChain(chain) => match &*chain.base {
          OptChainBase::Member(member) => {
            is_optional |= chain.optional;
            member
          }
          OptChainBase::Call(_) if path.is_empty() => return None,
          OptChainBase::Call(_) => {
            // The rest of the chain does not run if the call does not.
            is_optional |= is_chain;
            break;
          }
        },
        Expr::Paren(e) => {
          expr = &e.expr;
          continue;
        }
        _ => break,
      };
      path.push(member);
      expr = &member.obj;
    }
    let mut ty = self.expression_type(block, expr)?;
    let mut reference = self.reference(block, expr);
    let mut receiver = None;
    let mut is_missing = false;
    for member in path.into_iter().rev() {
      if is_optional {
        is_missing |= ty.members().iter().any(Type::is_nullish);
        ty = ty.without_nullish();
      }
      let owner: &Type = receiver.insert(ty);
      let is_enum = matches!(owner, Type::Object(scope) if self.inference.is_enum(*scope));
      ty = match &member.prop {
        MemberProp::Computed(key) => {
          let key = self.expression_type(block, &key.expr)?;
          let is_open = |ty: &Type| matches!(ty, Type::Limited(..) | Type::Parameter(_) | Type::Waiting(_));
          match self.expand(&key).as_slice() {
            _ if key.members().iter().any(is_open) => self.accessed_member(owner, &key)?,
            [Type::Literal(value, _)] => self.member(owner, &value.name()?)?,
            [Type::Other | Type::Any] => return Some((receiver?, Type::Any)),
            [key @ (Type::Number | Type::String | Type::Symbol | Type::Template(_) | Type::Unique(_))] => {
              self.accessed_type(owner, key)?
            }
            keys => {
              // Several names, e.g. the possible lengths of a tuple.
              let mut types = vec![];
              for key in keys {
                let Type::Literal(value, _) = key else { return None };
                types.push(self.member(owner, &value.name()?));
              }
              Type::union(types)?
            }
          }
        }
        MemberProp::Ident(name) => match expr {
          Expr::This(this) if member.obj.unwrap_parens().is_this() && self.is_assigned_field(this, &name.sym) => {
            Type::Auto
          }
          _ => self.named_member(owner, &name.sym)?,
        },
        MemberProp::PrivateName(name) => {
          let class = self.private_class(name);
          let name = private_name(name);
          match expr {
            Expr::This(this) if member.obj.unwrap_parens().is_this() && self.is_assigned_field(this, &name) => {
              Type::Auto
            }
            _ => self.private_member(owner, &name, class)?,
          }
        }
      };
      let name = reference.is_some().then(|| self.accessed_name(block, member)).flatten();
      reference = reference.zip(name).map(|((id, mut path), name)| {
        path.push(name);
        (id, path)
      });
      // No condition changes the member of an enum.
      if let Some(reference) = &reference
        && !is_enum
      {
        ty = self.narrowed(reference, Some(ty), address(member), None)?;
      }
    }
    if is_missing {
      ty = Type::optional(Some(ty))?;
    }
    Some((receiver?, ty))
  }

  /// The type of a variable or a member without the conditions and the assignments before it.
  fn written_place_type(&mut self, block: usize, expr: &'a Expr) -> Option<Type> {
    match reference_expr(expr) {
      Expr::Ident(id) => {
        let id = self.binding(block, id)?;
        self.declared(&id).filter(|ty| !ty.is_any())
      }
      Expr::Member(member) => self.written_member_type(block, member),
      _ => None,
    }
  }

  pub(super) fn written_member_type(&mut self, block: usize, member: &'a MemberExpr) -> Option<Type> {
    let object = self.expression_type(block, &member.obj)?;
    match &member.prop {
      MemberProp::Computed(key) => {
        let key = self.expression_type(block, &key.expr)?;
        self.accessed_type(&object, &key)
      }
      MemberProp::Ident(name) => self.named_member(&object, &name.sym),
      MemberProp::PrivateName(name) => {
        let class = self.private_class(name);
        self.private_member(&object, &private_name(name), class)
      }
    }
  }

  /// The type of a variable or a member that an assignment is about to change.
  fn target_type_before(&mut self, block: usize, target: &'a SimpleAssignTarget) -> Option<Type> {
    match target {
      SimpleAssignTarget::Ident(id) => {
        let id = self.binding(block, id)?;
        self.declared(&id)
      }
      SimpleAssignTarget::Member(member) => {
        let ty = self.written_member_type(block, member)?;
        match self.member_reference(block, member) {
          Some(reference) => self.narrowed(&reference, Some(ty), address(member), None),
          None => Some(ty),
        }
      }
      SimpleAssignTarget::Paren(e) => self.expression_type(block, &e.expr),
      SimpleAssignTarget::SuperProp(member) => self.super_member(block, member),
      SimpleAssignTarget::TsNonNull(e) => {
        let ty = self.expression_type(block, &e.expr)?;
        self.non_nullish(&ty)
      }
      _ => None,
    }
  }

  /// `a?.()` or a call in the rest of an optional chain.
  fn optional_call(&mut self, block: usize, is_optional: bool, call: &'a OptCall, context: &Context) -> Option<Type> {
    let ty = match call.callee.unwrap_parens() {
      callee @ (Expr::Member(_) | Expr::OptChain(OptChainExpr { .. })) if !is_call(callee) => {
        let (receiver, method) = self.member_expression(block, callee)?;
        let method = self.non_nullish(&method)?;
        if let Some(bound) = self.bound_type(block, &receiver, &method, &call.args) {
          let is_missing = is_optional
            && self
              .expression_type(block, callee)?
              .members()
              .iter()
              .any(Type::is_nullish);
          return if is_missing {
            Type::optional(Some(bound))
          } else {
            Some(bound)
          };
        }
        self.expression_type(block, callee)?
      }
      callee => self.expression_type(block, callee)?,
    };
    if let Some(result) = self.immediate_result(block, &call.callee, context) {
      return Some(result);
    }
    // An early end of the chain in front of the call has the value `undefined`, too.
    let is_missing = ty.members().iter().any(Type::is_nullish);
    let callee = self.non_nullish(&ty)?;
    let parts = Call {
      args: &call.args,
      callee: &call.callee,
      is_new: false,
      type_args: call.type_args.as_deref(),
    };
    let result = self.call_type(block, &callee, parts, context);
    if is_missing { Type::optional(result) } else { result }
  }

  fn member_context(&mut self, context: &Context, name: &Atom) -> Context {
    let expected = match &context.expected {
      Some(Some(ty)) => {
        let ty = ty.clone();
        Some(self.expected_member(&ty, name))
      }
      expected => expected.clone(),
    };
    Context {
      expected,
      is_frozen: false,
      is_spread: false,
      ..context.clone()
    }
  }

  /// The place for an element of an array literal. The position is not known after `...`.
  fn element_context(&mut self, context: &Context, index: Option<usize>) -> Context {
    let expected = match &context.expected {
      Some(Some(ty)) => {
        let ty = ty.clone();
        Some(self.expected_element(&ty, index))
      }
      expected => expected.clone(),
    };
    Context {
      expected,
      is_frozen: false,
      is_spread: false,
      ..context.clone()
    }
  }

  /// The type of a property or an element. A mutable one gets a wider type, unless the context expects a literal.
  fn mutable(&mut self, block: usize, expr: &'a Expr, context: &Context) -> Option<Type> {
    let ty = self.expression(block, expr, context)?;
    if context.is_constant {
      return Some(ty.fix());
    }
    if context.is_destructured {
      return Some(ty);
    }
    match &context.expected {
      Some(None) if (ty.members().iter()).any(|ty| matches!(ty, Type::Literal(_, Origin::Fresh))) => None,
      Some(Some(expected)) if self.is_literal_of(&ty, expected) => Some(ty.fix()),
      _ => Some(ty.widen()),
    }
  }

  fn new_expression(&mut self, block: usize, new: &'a NewExpr, context: &Context) -> Option<Type> {
    let call = Call {
      args: new.args.as_deref().unwrap_or_default(),
      callee: &new.callee,
      is_new: true,
      type_args: new.type_args.as_deref(),
    };
    match self.expression_type(block, &new.callee)? {
      Type::Global(name) => self.new_global(block, &name, call, context),
      ty @ Type::Library(_) => {
        let functions = self.signatures_of(&ty, SignatureKind::Construct)?;
        let site = CallSite {
          is_unclear: matches!(context.expected, Some(None)),
          result: context.expected.clone().flatten(),
          ..self.call_site(block, call)
        };
        self.call_result(&site, &functions)
      }
      Type::Object(scope) => {
        if new.type_args.is_none()
          && let Some(Some((parent, params))) = self.inference.constructors.get(&scope).cloned()
          && let Some(type_params) = self.inference.class_params.get(&scope).copied()
        {
          let site = CallSite {
            is_instance: true,
            result_args: self.expected_instance(scope, context, Self::with_context_arguments),
            open_args: self.expected_instance(scope, context, Self::without_open_parameters),
            ..self.call_site(block, call)
          };
          let args = self.constructor_arguments(&site, parent, params, None, type_params)?;
          return self.instance(scope, args);
        }
        let is_class = self.inference.instances.contains_key(&scope);
        if is_class
          && new.type_args.is_none()
          && self.inference.class_params.contains_key(&scope)
          && let Some(functions) = self.signatures_of(&Type::Object(scope), SignatureKind::Construct)
          && !functions.is_empty()
        {
          let site = CallSite {
            is_instance: true,
            result_args: self.expected_instance(scope, context, Self::with_context_arguments),
            open_args: self.expected_instance(scope, context, Self::without_open_parameters),
            ..self.call_site(block, call)
          };
          return self.call_result(&site, &functions);
        }
        if is_class {
          return self.class_instance(block, scope, new.type_args.as_deref());
        }
        let functions = self.signatures_of(&Type::Object(scope), SignatureKind::Construct);
        if let Some(functions) = functions.filter(|functions| !functions.is_empty()) {
          let site = CallSite {
            is_unclear: matches!(context.expected, Some(None)),
            result: context.expected.clone().flatten(),
            ..self.call_site(block, call)
          };
          return self.call_result(&site, &functions);
        }
        self.class_instance(block, scope, new.type_args.as_deref())
      }
      _ => None,
    }
  }

  /// The arguments of a generic class that the place of an object asks for.
  fn expected_instance(
    &mut self,
    class: usize,
    context: &Context,
    without_parameters: impl Fn(&mut Self, &Type) -> Option<Type>,
  ) -> Option<Vec<Option<Type>>> {
    let expected = context.expected.as_ref()?.as_ref()?;
    let expected = without_parameters(self, expected)?;
    expected.members().iter().find_map(|ty| {
      let Type::Object(scope) = ty.plain() else { return None };
      let (id, args) = self.inference.generic_objects.get(scope)?;
      (self.inference.class_of_parameter.get(id) == Some(&class)).then(|| args.clone())
    })
  }

  /// Read the properties in order, because a later one replaces an earlier one.
  pub(super) fn object_literal(&mut self, block: usize, object: &'a ObjectLit, context: &Context) -> Option<Type> {
    let mut shape = Shape::literal();
    let mut generic: Option<Type> = None;
    let mut others = vec![];
    // The members whose keys have no single name, with the types of these keys.
    let mut indexed: Vec<(Type, Field)> = vec![];
    for prop in &object.props {
      let prop = match prop {
        PropOrSpread::Prop(prop) => &**prop,
        PropOrSpread::Spread(spread) => {
          let source = self.expression_type(block, &spread.expr);
          if source.as_ref().is_some_and(Type::is_any) {
            return Some(Type::Any);
          }
          if let Some(ty) = &source
            && (ty.as_parameter().is_some() || ty.has_receiver() && object.props.len() == 1)
          {
            // A copy of a value whose type is a type parameter has this type and the one of the other properties.
            if generic.replace(ty.clone()).is_some() || !indexed.is_empty() {
              return None;
            }
            let earlier = std::mem::replace(&mut shape, Shape::literal());
            others.extend((!earlier.names.is_empty() || earlier.is_open).then_some(earlier));
            continue;
          }
          self.spread(source, &mut shape, context.is_constant);
          shape.has_spread = true;
          continue;
        }
      };
      let name = match prop {
        Prop::Assign(_) => return None,
        Prop::Getter(GetterProp { key, .. })
        | Prop::KeyValue(KeyValueProp { key, .. })
        | Prop::Method(MethodProp { key, .. })
        | Prop::Setter(SetterProp { key, .. }) => {
          // This sets the prototype.
          if matches!(prop, Prop::KeyValue(_)) && is_proto_name(key) {
            continue;
          }
          match self.object_key(block, key) {
            Names::Known(name) => {
              let kind = self.kind_of_key(block, key);
              shape.declare_key(&name, kind);
              name
            }
            Names::None => match key {
              PropName::Computed(key) if let Some(Type::Unique(symbol)) = self.expression_type(block, &key.expr) => {
                symbol.name()
              }
              key => {
                if let Some(index) = self.computed_member(block, key, prop, context) {
                  indexed.extend(index);
                } else {
                  shape.is_open = true;
                }
                continue;
              }
            },
            Names::OneOf(_) if let Some(index) = self.computed_member(block, key, prop, context) => {
              indexed.extend(index);
              continue;
            }
            Names::OneOf(_) | Names::Unknown => {
              shape.invalidate();
              continue;
            }
          }
        }
        Prop::Shorthand(id) => id.sym.clone(),
      };
      shape.spread.remove(&name);
      if context.is_constant {
        shape.readonly.insert(name.clone());
      }
      let member = self.member_context(context, &name);
      if matches!(prop, Prop::Setter(_)) {
        shape.names.entry(name).or_insert(Field::Known(None));
        continue;
      }
      if matches!(prop, Prop::Getter(_)) {
        shape.setters.remove(&name);
      }
      let field = self.literal_field(block, prop, &member, context.is_frozen);
      shape.names.insert(name, field);
    }
    // A copy of an object without such keys has none of them either. A key of an unknown type can be any of them.
    if !indexed.is_empty() && !shape.has_spread && !shape.is_open {
      self.add_literal_indexes(&mut shape, &indexed);
    }
    let Some(generic) = generic else {
      return Some(self.shape(shape));
    };
    others.extend((!shape.names.is_empty() || shape.is_open || !indexed.is_empty()).then_some(shape));
    if others.is_empty() {
      return Some(generic);
    }
    let others: Vec<_> = others.into_iter().map(|shape| Some(self.shape(shape))).collect();
    let others = self.intersection(others)?;
    self.shared_type(&generic, &others)
  }

  /// The value of a member of an object literal.
  fn literal_field(&mut self, block: usize, prop: &'a Prop, member: &Context, is_frozen: bool) -> Field<'a> {
    Field::Known(match prop {
      Prop::Assign(_) | Prop::Setter(_) => None,
      Prop::Getter(getter) => {
        let function = self
          .inference
          .add_function(block, FunctionBody::Function(&getter.function));
        // Its result can depend on `this`, and so on the other properties.
        return Field::Getter(function);
      }
      Prop::KeyValue(pair) if is_frozen => {
        let member = Context {
          expected: Some(Some(Type::string(""))),
          ..member.clone()
        };
        self.expression(block, &pair.value, &member).map(Type::fix)
      }
      Prop::KeyValue(pair) => self.mutable(block, &pair.value, member),
      Prop::Method(method) => Some(self.function_type(block, FunctionBody::Function(&method.function))),
      Prop::Shorthand(id) => {
        let ty = self.identifier(block, id);
        match &member.expected {
          _ if member.is_constant || is_frozen => ty.map(Type::fix),
          _ if member.is_destructured => ty,
          Some(None) => None,
          Some(Some(expected)) if ty.as_ref().is_some_and(|ty| self.is_literal_of(ty, expected)) => ty.map(Type::fix),
          _ => ty.map(Type::widen),
        }
      }
    })
  }

  /// A member whose key can be several names. The outer option is none if the type of the key is not known, and the inner one
  /// if TypeScript drops the member.
  fn computed_member(
    &mut self,
    block: usize,
    key: &'a PropName,
    prop: &'a Prop,
    context: &Context,
  ) -> Option<Option<(Type, Field<'a>)>> {
    let PropName::Computed(key) = key else { return None };
    let ty = self.expression_type(block, &key.expr)?;
    let mut keys = None;
    for (index, accepted) in [Type::Number, Type::Symbol, Type::String].into_iter().enumerate() {
      let accepted = match index {
        2 => Type::union([Some(Type::String), Some(Type::Number), Some(Type::Symbol)])?,
        _ => accepted,
      };
      if self.is_assignable(&ty, &accepted)? {
        keys = Some([Type::Number, Type::Symbol, Type::String][index].clone());
        break;
      }
    }
    let Some(keys) = keys else { return Some(None) };
    let expected = match &context.expected {
      Some(Some(expected)) => {
        let expected = expected.clone();
        Some(
          self.expected_part(&expected, |symbols, scope| match symbols.index_type(scope, &keys) {
            Property::Known(ty) => Some(Some(ty)),
            Property::Missing => None,
            Property::Unknown => Some(None),
          }),
        )
      }
      expected => expected.clone(),
    };
    let member = Context {
      expected,
      is_frozen: false,
      is_spread: false,
      ..context.clone()
    };
    let field = self.literal_field(block, prop, &member, context.is_frozen);
    Some(Some((keys, field)))
  }

  /// Computed keys give an object literal index signatures. Each one has the types of all members that it can name.
  fn add_literal_indexes(&mut self, shape: &mut Shape<'a>, computed: &[(Type, Field<'a>)]) {
    let mut members: Vec<_> = shape
      .names
      .iter()
      .map(|(name, field)| {
        let keys = if is_symbol_name(name) {
          Type::Symbol
        } else if is_numeric(name) {
          Type::Number
        } else {
          Type::String
        };
        (keys, field.clone())
      })
      .collect();
    members.extend(computed.iter().cloned());
    for keys in [Type::Number, Type::String, Type::Symbol] {
      if !computed.iter().any(|(own, _)| *own == keys) {
        continue;
      }
      let is_named = |own: &Type| *own == keys || keys == Type::String && *own == Type::Number;
      let fields: Vec<_> = members
        .iter()
        .filter(|(own, _)| is_named(own))
        .map(|(_, field)| field.clone())
        .collect();
      let known = fields.iter().map(|field| match field {
        Field::Known(ty) => ty.clone(),
        _ => None,
      });
      let known: Option<Vec<_>> = known.collect();
      let field = match known {
        Some(types) => Field::Known(self.union_of_results(types.into_iter().map(Some))),
        None => Field::Union(fields),
      };
      shape.indexes.insert(&keys, field);
    }
  }

  /// `a && b`, `a || b` and `a ?? b` have the type of an operand. Other operators have no literal type.
  fn binary(&mut self, block: usize, bin: &'a BinExpr, context: &Context) -> Option<Type> {
    let mut operands = vec![];
    let mut bin = bin;
    let first = loop {
      if !bin.op.may_short_circuit() {
        let ty = match bin.op {
          BinaryOp::Add => self.sum(block, bin),
          BinaryOp::BitAnd
          | BinaryOp::BitOr
          | BinaryOp::BitXor
          | BinaryOp::Div
          | BinaryOp::Exp
          | BinaryOp::LShift
          | BinaryOp::Mod
          | BinaryOp::Mul
          | BinaryOp::RShift
          | BinaryOp::Sub
          | BinaryOp::ZeroFillRShift => self.arithmetic_type(block, &[&bin.right, &bin.left]),
          _ => Some(Type::boolean()),
        };
        return self.logical_operands(block, ty, operands, context);
      }
      operands.push((bin.op, &*bin.right));
      match bin.left.unwrap_parens() {
        Expr::Bin(left) => bin = left,
        left => break left,
      }
    };
    let own = if operands.last().is_some_and(|(op, _)| *op == BinaryOp::LogicalAnd) {
      // `a && b` only has the place for `b`.
      Context::default()
    } else {
      self.logical_context(context, first)
    };
    let ty = self.expression(block, first, &own);
    self.logical_operands(block, ty, operands, context)
  }

  /// A logical expression supplies its result to the containing literal. Its operands
  /// are separate expressions and do not inherit an implicit const assertion.
  fn logical_context(&mut self, context: &Context, operand: &Expr) -> Context {
    let mut own = context.clone();
    own.is_constant = false;
    // A nested container can still have a const type parameter as its own expected type.
    if !matches!(operand.unwrap_parens(), Expr::Array(_) | Expr::Object(_))
      && let Some(Some(expected)) = &own.expected
      && self.is_const_place(expected)
    {
      own.expected = None;
    }
    own
  }

  /// The operands are in reverse order.
  fn logical_operands(
    &mut self,
    block: usize,
    mut ty: Option<Type>,
    operands: Vec<(BinaryOp, &'a Expr)>,
    context: &Context,
  ) -> Option<Type> {
    for (op, operand) in operands.into_iter().rev() {
      let left = ty?;
      if left.is_any() {
        ty = Some(left);
        continue;
      }
      let is_nullish = |ty: &Type| ty.is_nullish() || *ty == Type::Other;
      let tested = match op {
        BinaryOp::LogicalAnd => Facts::TRUTHY,
        BinaryOp::LogicalOr => Facts::FALSY,
        _ => Facts::NULLISH,
      };
      let is_read = match self.can_be(&left, tested) {
        Some(can_be) => can_be,
        None if op == BinaryOp::NullishCoalescing => left.members().iter().any(is_nullish),
        None => return None,
      };
      if !is_read {
        ty = Some(left);
        continue;
      }
      let rest = match op {
        BinaryOp::LogicalAnd => Type::from_members(self.expand(&left)).falsy_values(),
        BinaryOp::NullishCoalescing if left.members().contains(&Type::Other) => left.without_nullish(),
        BinaryOp::LogicalOr => {
          let truthy = self.with_facts(&left, Facts::TRUTHY)?;
          self.non_nullish(&truthy)?
        }
        _ => self.non_nullish(&left)?,
      };
      // Without another place, the second operand gets the type of the first one.
      let own;
      let context = if op != BinaryOp::LogicalAnd && context.expected.is_none() {
        own = Context {
          expected: Some(Some(left)),
          ..context.clone()
        };
        &own
      } else {
        context
      };
      let own = self.logical_context(context, operand);
      let right = self.expression(block, operand, &own);
      ty = if op == BinaryOp::LogicalAnd {
        Type::union([Some(rest), right])
      } else {
        self.union_of_results([Some(rest), right])
      };
    }
    ty
  }

  /// Whether some values of a type have a fact, e.g. whether one can be truthy.
  fn can_be(&mut self, ty: &Type, facts: Facts) -> Option<bool> {
    Some(!self.with_facts(ty, facts)?.is_never())
  }

  /// The type of a calculation with some of its operands. All operands have the same one.
  fn arithmetic_type(&mut self, block: usize, operands: &[&'a Expr]) -> Option<Type> {
    let types: Vec<_> = operands
      .iter()
      .map(|operand| self.expression_type(block, operand))
      .collect();
    self.calculated_type(types)
  }

  /// `bigint` if the operands have this type, or else `number`. Without a known operand, it can be both.
  fn calculated_type(&mut self, operands: impl IntoIterator<Item = Option<Type>>) -> Option<Type> {
    let mut is_known = false;
    for ty in operands {
      let Some(ty) = ty else { continue };
      match ty.base() {
        Type::BigInt => return Some(Type::BigInt),
        Type::Other | Type::Parameter(_) => {}
        // TypeScript takes `any` for a number, unless the other operand is a `bigint`.
        ty if ty.is_any() => is_known = true,
        _ => return Some(Type::Number),
      }
    }
    is_known.then_some(Type::Number)
  }

  /// The type of `a + b`, which is no literal.
  fn sum(&mut self, block: usize, mut bin: &'a BinExpr) -> Option<Type> {
    let mut operands = vec![];
    loop {
      operands.push(&*bin.right);
      match bin.left.unwrap_parens() {
        Expr::Bin(left) if left.op == BinaryOp::Add => bin = left,
        left => {
          operands.push(left);
          break;
        }
      }
    }
    let mut operands = operands.into_iter().rev();
    let mut ty = operands.next().and_then(|operand| self.expression_type(block, operand));
    for operand in operands {
      let right = self.expression_type(block, operand);
      ty = self.sum_of([ty, right]);
    }
    ty
  }

  /// The type of a sum with two operands. One string makes it a string.
  fn sum_of(&mut self, operands: [Option<Type>; 2]) -> Option<Type> {
    let types = operands.map(|ty| ty.map(|ty| ty.base()));
    let has = |test: &dyn Fn(&Type) -> bool| {
      types
        .iter()
        .flatten()
        .any(|ty| !ty.is_never() && ty.members().iter().all(test))
    };
    if has(&|ty| matches!(ty, Type::String)) {
      return Some(Type::String);
    }
    let [left, right] = &types;
    let (Some(left), Some(right)) = (left, right) else {
      return None;
    };
    if left.is_any() || right.is_any() {
      return Some(Type::Any);
    }
    let is_kind = |ty: &Type, kind: &Type| {
      ty.members()
        .iter()
        .all(|ty| ty == kind || matches!(ty, Type::Enum(_)) && *kind == Type::Number)
    };
    for kind in [Type::Number, Type::BigInt] {
      if [left, right].iter().all(|ty| !ty.is_never() && is_kind(ty, &kind)) {
        return Some(kind);
      }
    }
    Some(Type::Other)
  }

  /// A template literal type names each combination of the types in it.
  pub(super) fn template(&mut self, quasis: &[TplElement], types: Vec<Option<Type>>) -> Option<Type> {
    let texts = quasis
      .iter()
      .map(|quasi| Some(quasi.cooked.as_ref()?.as_str()?.into()))
      .collect::<Option<Vec<Atom>>>()?;
    self.template_of(&texts, types)
  }

  /// The same with the texts and the types between them.
  pub(super) fn template_of(&mut self, quasis: &[Atom], types: Vec<Option<Type>>) -> Option<Type> {
    /// The texts so far, and the types between them that have many values.
    type Parts = (Vec<Atom>, Vec<Type>);
    if types.iter().flatten().any(Type::is_deferred) {
      let limits = types.into_iter().map(|ty| ty?.limit()).collect();
      let limit = self.template_of(quasis, limits).unwrap_or(Type::String);
      return Some(Type::deferred(Some(limit), None));
    }
    let mut alternatives: Vec<Parts> = vec![(vec![Default::default()], vec![])];
    let append = |(texts, _): &mut Parts, text: Atom| {
      if let Some(last) = texts.last_mut() {
        *last = format!("{last}{text}").into();
      }
      texts.iter().map(|text| text.len()).sum::<usize>() <= MAX_KEY_LENGTH
    };
    let mut types = types.into_iter();
    for text in quasis {
      if !alternatives.iter_mut().all(|parts| append(parts, text.clone())) {
        return None;
      }
      let Some(ty) = types.next() else { continue };
      let mut next = vec![];
      for ty in self.expand(&ty?) {
        for mut parts in alternatives.iter().cloned() {
          match &ty {
            Type::Literal(value, _) if let Some(text) = value.text() => {
              if !append(&mut parts, text) {
                return None;
              }
            }
            Type::Template(template) => {
              let (texts, types) = &**template;
              if !append(&mut parts, texts[0].clone()) {
                return None;
              }
              parts.0.extend(texts[1..].iter().cloned());
              parts.1.extend(types.iter().cloned());
            }
            // TypeScript finds nothing in the number of an enum that it does not know.
            Type::Literal(Literal::Computed(_), _) => return Some(Type::String),
            Type::Any | Type::BigInt | Type::Number | Type::Parameter(_) | Type::String => {
              parts.0.push(Default::default());
              parts.1.push(ty.clone().fix());
            }
            _ => return None,
          }
          next.push(parts);
        }
        if next.len() > MAX_TYPES {
          return None;
        }
      }
      alternatives = next;
    }
    let types = alternatives.into_iter().map(|(mut texts, types)| {
      Some(match types.as_slice() {
        [] => Type::string(texts.remove(0)),
        // `${string}` is `string`, also several times.
        types if texts.iter().all(|text| text.is_empty()) && types.iter().all(|ty| *ty == Type::String) => Type::String,
        _ => Type::Template(Rc::new((texts, types))),
      })
    });
    Type::union(types)
  }
}

/// Whether an optional chain ends with a call.
fn is_call(expr: &Expr) -> bool {
  matches!(expr, Expr::OptChain(chain) if chain.base.is_call())
}

fn is_proto_name(key: &PropName) -> bool {
  match key {
    PropName::Ident(id) => id.sym == "__proto__",
    PropName::Str(value) => value.value == "__proto__",
    _ => false,
  }
}
