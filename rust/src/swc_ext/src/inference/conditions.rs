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

//! What a condition or a call tells about a place if it holds or if it does not.

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::builder::is_logical_assignment;
use super::contexts::Call;
use super::declarations::{Property, Value, VariableKind, pattern_annotation};
use super::facts::Facts;
use super::flow::Reference;
use super::narrowing::FlowType;
use super::references::{Query, TestedProperty};
use super::signatures::SignatureKind;
use super::types::{Literal, Type, UniqueSymbol};
use crate::symbols::{MemberName, Symbols, computed_name};

/// A constant such as `const isX = k === "x"` can stand for a condition, up to this depth.
const MAX_ALIASES: usize = 5;

/// The type that a guard such as `isString(v)` tests, and the tested value.
struct Guard<'a> {
  tested: &'a Expr,
  ty: Type,
}

impl<'a> Symbols<'a> {
  /// What a condition tells about a place if it holds or if it does not.
  pub(super) fn narrow(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    expr: &'a Expr,
    holds: bool,
    depth: usize,
  ) -> Option<Type> {
    let known = ty.clone();
    self
      .nested(|symbols| Some(symbols.nested_narrow(query, ty, block, expr, holds, depth)))
      .unwrap_or(if known.as_ref().is_some_and(Type::is_never) {
        known
      } else {
        None
      })
  }

  fn nested_narrow(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    expr: &'a Expr,
    holds: bool,
    depth: usize,
  ) -> Option<Type> {
    // Only another guard still finds the types that exclude each other.
    let ty = match expr {
      Expr::Bin(bin)
        if matches!(
          bin.op,
          BinaryOp::InstanceOf | BinaryOp::LogicalAnd | BinaryOp::LogicalOr
        ) =>
      {
        ty
      }
      Expr::Call(_)
      | Expr::Ident(_)
      | Expr::Paren(_)
      | Expr::Seq(_)
      | Expr::TsNonNull(_)
      | Expr::TsSatisfies(_)
      | Expr::Unary(_) => ty,
      _ => ty.map(Type::without_conflicts),
    };
    match expr {
      Expr::Assign(assign) if assign.op == AssignOp::Assign || is_logical_assignment(assign.op) => {
        let ty = self.narrow(query, ty, block, &assign.right, holds, depth);
        self.narrow_target(query, ty, block, &assign.left, holds, false)
      }
      Expr::Bin(bin) => self.narrow_binary(query, ty, block, bin, holds, depth),
      Expr::Call(_) => match Call::of(expr) {
        Some(call) => self.narrow_guard(query, ty, block, call, holds),
        None => ty,
      },
      Expr::Ident(id) => {
        if !self.matches(query, block, expr)
          && depth < MAX_ALIASES
          && let Some(id) = self.binding(block, id)
          && let Some(variable) = self.variable_of(&id).copied()
          && let (VariableKind::Const, Value::Expr(init)) = (variable.kind, variable.value)
          && variable.pat.is_ident()
          && pattern_annotation(variable.pat).is_none()
        {
          // `const isX = k === "x"` stands for its condition if `k` cannot change.
          let narrowed = self.narrow_constant(query, ty.clone(), (id, variable.block, init), holds, depth);
          if narrowed == ty {
            return self.narrow_truthiness(query, ty, block, expr, holds);
          }
          return match self.is_constant_place(query)? {
            true => narrowed,
            // Something can change the variable or the member in the meantime.
            false => ty,
          };
        }
        self.narrow_truthiness(query, ty.map(Type::without_conflicts), block, expr, holds)
      }
      Expr::Member(_) | Expr::SuperProp(_) | Expr::This(_) => self.narrow_truthiness(query, ty, block, expr, holds),
      Expr::OptChain(chain) => match &*chain.base {
        // A guard after `?.` only tells something if it is true.
        OptChainBase::Call(_) if holds => {
          let ty = match Call::of(expr) {
            Some(call) => self.narrow_guard(query, ty, block, call, holds),
            None => ty,
          };
          self.narrow_truthiness(query, ty, block, expr, holds)
        }
        _ => self.narrow_truthiness(query, ty, block, expr, holds),
      },
      Expr::Paren(e) => self.narrow(query, ty, block, &e.expr, holds, depth),
      Expr::Seq(seq) => match seq.exprs.last() {
        Some(expr) => self.narrow(query, ty, block, expr, holds, depth),
        None => ty,
      },
      Expr::TsNonNull(e) => self.narrow(query, ty, block, &e.expr, holds, depth),
      Expr::TsSatisfies(e) => self.narrow(query, ty, block, &e.expr, holds, depth),
      Expr::Unary(UnaryExpr {
        op: UnaryOp::Bang, arg, ..
      }) => self.narrow(query, ty, block, arg, !holds, depth),
      _ => ty,
    }
  }

  /// Read the value of a constant once for the same variable, because others can use it many times.
  fn narrow_constant(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    (id, block, init): (Id, usize, &'a Expr),
    holds: bool,
    depth: usize,
  ) -> Option<Type> {
    let test = (id, query.index, query.declared.clone(), ty.clone(), holds, depth);
    if let Some((known, origin)) = self.flow_types.constant(&test) {
      self.flow_types.depend(origin);
      return known;
    }
    let outer = (depth == 0).then(|| self.flow_types.take_constants());
    let (narrowed, origin) = self.track(|symbols| symbols.narrow(query, ty, block, init, holds, depth + 1));
    self.flow_types.add_constant(test, narrowed.clone(), origin);
    if let Some(outer) = outer {
      self.flow_types.restore_constants(outer);
    }
    narrowed
  }

  pub(super) fn narrow_target(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    target: &'a AssignTarget,
    holds: bool,
    is_presence: bool,
  ) -> Option<Type> {
    let AssignTarget::Simple(target) = target else {
      return ty;
    };
    let reference = self.target_reference(block, target);
    self.narrow_reference(query, reference, ty, holds, is_presence)
  }

  /// The type of a place whose own value decides a condition.
  pub(super) fn narrow_reference(
    &mut self,
    query: &Query,
    reference: Option<Reference>,
    ty: Option<Type>,
    holds: bool,
    is_presence: bool,
  ) -> Option<Type> {
    if reference.is_none_or(|reference| reference != query.reference) {
      return ty;
    }
    self.adjusted(&ty?, facts_of(holds, is_presence))
  }

  pub(super) fn narrow_presence(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    expr: &'a Expr,
    holds: bool,
  ) -> Option<Type> {
    if self.matches(query, block, expr) {
      return self.adjusted(&ty?, facts_of(holds, true));
    }
    match self.tested_property(query, &ty, block, expr) {
      Some(property) => self.narrow_property(ty, &property, |symbols, ty| {
        symbols.with_facts(&ty, facts_of(holds, true))
      }),
      None => ty,
    }
  }

  fn narrow_truthiness(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    expr: &'a Expr,
    holds: bool,
  ) -> Option<Type> {
    if self.matches(query, block, expr) {
      return self.adjusted(&ty?, facts_of(holds, false));
    }
    let ty = if holds && self.is_in_chain(query, block, expr) {
      self.non_nullish(&ty?)
    } else {
      ty
    };
    match self.tested_property(query, &ty, block, expr) {
      Some(property) => self.narrow_property(ty, &property, |symbols, ty| {
        symbols.with_facts(&ty, facts_of(holds, false))
      }),
      None => ty,
    }
  }

  /// Keep the members of a union whose property can have the narrowed type.
  pub(super) fn narrow_property(
    &mut self,
    ty: Option<Type>,
    property: &TestedProperty,
    narrow: impl FnOnce(&mut Self, Type) -> Option<Type>,
  ) -> Option<Type> {
    let ty = ty?;
    let has_missing = ty.members().iter().any(Type::is_nullish);
    let is_removed = has_missing && (property.is_optional || property.is_present);
    let objects = if is_removed { ty.without_nullish() } else { ty.clone() };
    let mut types = vec![];
    for member in self.expand(&objects) {
      match self.property_type(&member, &property.name)? {
        Some(ty) => types.push(Some(ty)),
        // The union does not have the property.
        None => return Some(ty),
      }
    }
    if is_removed && property.is_optional {
      types.push(Some(Type::fixed(Literal::Undefined)));
    }
    let tested = narrow(self, Type::union(types)?)?;
    let mut members = vec![];
    for member in self.expand(&ty) {
      let property = if member.is_nullish() {
        Type::Unknown
      } else {
        self.property_type(&member, &property.name)?.unwrap_or(Type::Unknown)
      };
      if !property.is_never() && !tested.is_never() && self.is_comparable(&tested, &property) {
        members.push(member);
      }
    }
    Some(if members.len() == ty.members().len() {
      ty
    } else {
      Type::from_members(members)
    })
  }

  /// The type of a property that a type declares, also with an index signature. The outer option is none if that is not
  /// known.
  fn property_type(&mut self, ty: &Type, name: &Atom) -> Option<Option<Type>> {
    if ty.is_any() {
      return Some(Some(Type::Any));
    }
    if ty.is_nullish() {
      return Some(None);
    }
    let scope = self.object_of(ty)?;
    if super::library::is_object_member(name) {
      return Some(Some(self.member(ty, name)?));
    }
    match self.find_property(scope, name) {
      Property::Known(ty) => Some(Some(ty)),
      Property::Missing => Some(None),
      Property::Unknown => None,
    }
  }

  fn narrow_binary(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    bin: &'a BinExpr,
    holds: bool,
    depth: usize,
  ) -> Option<Type> {
    match bin.op {
      BinaryOp::EqEq | BinaryOp::EqEqEq | BinaryOp::NotEq | BinaryOp::NotEqEq => {
        let holds = holds == matches!(bin.op, BinaryOp::EqEq | BinaryOp::EqEqEq);
        self.narrow_equality(query, ty, block, bin, holds, depth)
      }
      BinaryOp::In => {
        if !self.matches(query, block, &bin.right) {
          return ty;
        }
        if let Expr::PrivateName(name) = bin.left.unwrap_parens() {
          let class = self.class_with(name)?;
          return self.narrow_to(ty, class, holds, true);
        }
        let key = self.expression_type(block, &bin.left)?;
        self.narrow_presence_of(ty?, &key, holds)
      }
      BinaryOp::InstanceOf => self.narrow_instance(query, ty, block, bin, holds),
      BinaryOp::LogicalAnd | BinaryOp::LogicalOr => {
        // The operands of a condition have steps of their own. This is the value of a constant.
        let left = self.narrow(query, ty.clone(), block, &bin.left, holds, depth);
        if holds == (bin.op == BinaryOp::LogicalAnd) {
          return self.narrow(query, left, block, &bin.right, holds, depth);
        }
        let right = self.narrow(query, ty, block, &bin.right, holds, depth);
        Type::union([left, right])
      }
      _ => ty,
    }
  }

  /// `x instanceof C` tests the objects that `C` creates, unless a method with the name `Symbol.hasInstance` declares another
  /// type.
  fn narrow_instance(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    bin: &'a BinExpr,
    holds: bool,
  ) -> Option<Type> {
    if !self.matches(query, block, &bin.left) {
      return if holds && self.is_in_chain(query, block, &bin.left) {
        self.non_nullish(&ty?)
      } else {
        ty
      };
    }
    let constructor = self.expression_type(block, &bin.right)?;
    if let Type::Object(scope) = constructor.plain() {
      let name = UniqueSymbol::WellKnown("hasInstance".into()).name();
      if let Property::Known(Type::Function(function)) = self.explicit_property(*scope, &name) {
        let signature = self.inference.functions[function].clone();
        if let Some(predicate) = self.declared_predicate(&signature)
          && !predicate.is_assertion
          && predicate.param == Some(0)
        {
          let expected = self.type_of(predicate.block, predicate.ty?)?;
          return self.narrow_to(ty, expected, holds, true);
        }
      }
    }
    if constructor.is_any() || !self.is_callable_type(&constructor)? {
      return ty;
    }
    let instance = self.instance_of(&constructor)?;
    let is_general =
      matches!(&instance, Type::Library(library) if matches!(library.name.as_str(), "Function" | "Object"));
    let is_object = match &instance {
      Type::Object(scope) => !self.is_anonymous_empty_object(*scope),
      Type::Library(_) => true,
      _ => false,
    };
    if ty.as_ref().is_some_and(Type::is_any) && is_general || !holds && !is_object {
      return ty;
    }
    self.narrow_to(ty, instance, holds, true)
  }

  /// The operands are equal if `holds`, also for `!=` and `!==`.
  fn narrow_equality(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    bin: &'a BinExpr,
    holds: bool,
    depth: usize,
  ) -> Option<Type> {
    let (left, right) = (bin.left.unwrap_parens(), bin.right.unwrap_parens());
    let is_strict = matches!(bin.op, BinaryOp::EqEqEq | BinaryOp::NotEqEq);
    for (operand, value) in [(left, right), (right, left)] {
      if let Expr::Unary(UnaryExpr {
        op: UnaryOp::TypeOf,
        arg,
        ..
      }) = operand
        && let MemberName::Known(name) = computed_name(value)
        && !matches!(value, Expr::Lit(Lit::Num(_)))
      {
        if self.matches(query, block, arg) {
          return self.narrow_type_name(ty, &name, holds);
        }
        let ty = if holds == (name != "undefined") && self.is_in_chain(query, block, arg) {
          self.non_nullish(&ty?)
        } else {
          ty
        };
        return match self.tested_property(query, &ty, block, arg) {
          Some(property) => self.narrow_property(ty, &property, |symbols, ty| {
            symbols.narrow_type_name(Some(ty), &name, holds)
          }),
          None => ty,
        };
      }
    }
    for (operand, value) in [(left, right), (right, left)] {
      if self.matches(query, block, operand) {
        let value = self.expression_type(block, value);
        return self.narrow_value(ty, value, holds, is_strict);
      }
    }
    let mut ty = ty;
    for (operand, value) in [(left, right), (right, left)] {
      if self.is_in_chain(query, block, operand) {
        // Only a value of its own can be equal to an optional chain that ends early.
        let value = self.expression_type(block, value)?;
        let is_missing = |ty: &Type| {
          matches!(ty, Type::Literal(Literal::Undefined, _))
            || !is_strict && matches!(ty, Type::Literal(Literal::Null, _))
        };
        let is_unknown = |ty: &Type| ty.is_any() || *ty == Type::Unknown;
        let has_missing = value.members().iter().any(|ty| is_missing(ty) || is_unknown(ty));
        if (holds && !has_missing) || (!holds && value.members().iter().all(is_missing)) {
          ty = self.non_nullish(&ty?);
        }
        break;
      }
    }
    for (operand, value) in [(left, right), (right, left)] {
      if let Some(property) = self.tested_property(query, &ty, block, operand) {
        let value = self.expression_type(block, value);
        return self.narrow_property(ty, &property, |symbols, ty| {
          symbols.narrow_value(Some(ty), value, holds, is_strict)
        });
      }
    }
    for (operand, value) in [(left, right), (right, left)] {
      if self.is_own_constructor(query, block, operand) {
        if !holds {
          return ty;
        }
        let constructor = self.expression_type(block, value)?;
        return self.narrow_constructor(ty, &constructor);
      }
    }
    for (operand, value) in [(left, right), (right, left)] {
      if let Expr::Lit(Lit::Bool(value)) = value
        && !matches!(operand, Expr::Member(_) | Expr::OptChain(_))
      {
        return self.narrow(query, ty, block, operand, holds == value.value, depth);
      }
    }
    ty
  }

  /// Whether an expression is the property `constructor` of the place.
  fn is_own_constructor(&mut self, query: &Query, block: usize, expr: &'a Expr) -> bool {
    let member = match expr {
      Expr::Member(member) => member,
      Expr::OptChain(chain) => match &*chain.base {
        OptChainBase::Member(member) => member,
        OptChainBase::Call(_) => return false,
      },
      _ => return false,
    };
    let is_constructor = match &member.prop {
      MemberProp::Computed(key) => {
        matches!(computed_name(&key.expr), MemberName::Known(name) if name == "constructor")
      }
      MemberProp::Ident(name) => name.sym == "constructor",
      MemberProp::PrivateName(_) => false,
    };
    is_constructor && self.matches(query, block, &member.obj)
  }

  fn narrow_guard(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    call: Call<'a>,
    holds: bool,
  ) -> Option<Type> {
    let object = receiver(call.callee);
    let tested = call.args.iter().map(|arg| &*arg.expr).chain(object);
    let mut is_tested = false;
    for expr in tested {
      is_tested |= self.is_guarded(query, block, expr);
    }
    if !is_tested {
      return ty;
    }
    match self.guard(block, call)? {
      Some(guard) => self.narrow_by_guard(query, ty, block, &guard, holds),
      None => ty,
    }
  }

  /// Whether a guard for an expression tells something about the place. TypeScript only looks at a property after `?.`.
  fn is_guarded(&mut self, query: &Query, block: usize, expr: &'a Expr) -> bool {
    self.matches(query, block, expr) || self.is_in_chain(query, block, expr)
  }

  fn narrow_by_guard(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    guard: &Guard<'a>,
    holds: bool,
  ) -> Option<Type> {
    let is_general =
      matches!(&guard.ty, Type::Library(library) if matches!(library.name.as_str(), "Function" | "Object"));
    if is_general && ty.as_ref().is_some_and(Type::is_any) {
      return ty;
    }
    if self.matches(query, block, guard.tested) {
      return self.narrow_to(ty, guard.ty.clone(), holds, false);
    }
    let mut ty = ty;
    if self.is_in_chain(query, block, guard.tested) {
      let is_missing = |ty: &Type| ty.is_undefined();
      let tells_presence = if holds {
        !guard.ty.members().iter().any(is_missing)
      } else {
        guard.ty.members().iter().all(Type::is_nullish)
      };
      if tells_presence {
        ty = self.non_nullish(&ty?);
      }
    }
    match self.tested_property(query, &ty, block, guard.tested) {
      Some(property) => self.narrow_property(ty, &property, |symbols, ty| {
        symbols.narrow_to(Some(ty), guard.ty.clone(), holds, false)
      }),
      None => ty,
    }
  }

  /// What a call tests if it is true. The outer option is none if that is not known.
  fn guard(&mut self, block: usize, call: Call<'a>) -> Option<Option<Guard<'a>>> {
    let Call { args, callee, .. } = call;
    let ty = self.expression_type(block, callee)?.without_nullish();
    if ty.is_any() || matches!(ty, Type::Other) {
      return Some(None);
    }
    let functions = self.signatures_of(&ty, SignatureKind::Call)?;
    let site = self.call_site(block, call);
    let function = match functions.as_slice() {
      [] => return Some(None),
      [function] => *function,
      functions => {
        let is_guard = |function: &usize| {
          let annotation = self.inference.functions[*function].annotation;
          annotation.is_some_and(TsType::is_ts_type_predicate)
        };
        if !functions.iter().any(is_guard) {
          return Some(None);
        }
        self.selected_signature(&site, functions)?.function
      }
    };
    let signature = self.inference.functions[function].clone();
    if let Some(predicate) = self.declared_predicate(&signature) {
      let tested = match predicate.param {
        _ if predicate.is_assertion => return Some(None),
        Some(index) => match args.get(index) {
          Some(arg) => &*arg.expr,
          None => return Some(None),
        },
        None => match receiver(callee) {
          Some(object) => object,
          None => return Some(None),
        },
      };
      let scope = match signature.type_params {
        Some(_) => self.selected_signature(&site, &[function])?.scope,
        None => predicate.block,
      };
      let ty = self.type_of(scope, predicate.ty?)?;
      return Some(Some(Guard { tested, ty }));
    }
    if signature.annotation.is_some() {
      return Some(None);
    }
    // Only one parameter of a function without an annotation is tested.
    for (index, arg) in args.iter().enumerate().take(signature.params.len()) {
      if let (tested, Some(ty)) = self.tested_parameter(function, index)?
        && tested == index
      {
        return Some(Some(Guard { tested: &arg.expr, ty }));
      }
    }
    Some(None)
  }

  /// The type of a parameter for which an expression is truthy, if any other value makes it falsy.
  pub(super) fn refined_type(&mut self, block: usize, id: &Id, expr: &'a Expr) -> Option<Option<Type>> {
    let reference = (id.clone(), vec![]);
    let declared = self.declared(id);
    if !self.is_constant(id) {
      return Some(None);
    }
    let query = Query {
      address: 0,
      index: self.flow_types.index(&reference),
      reference,
      initial: declared.clone(),
      is_copy: false,
      declared: declared.clone(),
      container: 0,
    };
    let truthy = self.narrow(&query, declared.clone(), block, expr, true, 0)?;
    if Some(&truthy) == declared.as_ref() {
      return Some(None);
    }
    let rest = self.narrow(&query, Some(truthy.clone()), block, expr, false, 0)?;
    Some(rest.is_never().then_some(truthy))
  }

  /// A call as a statement can assert something about an argument or about `this`.
  pub(super) fn after_call(
    &mut self,
    query: &Query,
    block: usize,
    call: Call<'a>,
    function: usize,
    flow: FlowType,
  ) -> FlowType {
    let signature = self.inference.functions[function].clone();
    let Some(predicate) = self.declared_predicate(&signature) else {
      return flow;
    };
    let tested = match predicate.param {
      Some(index) => call.args.get(index).map(|arg| &*arg.expr),
      None => receiver(call.callee),
    };
    let Some(tested) = tested.filter(|_| predicate.is_assertion) else {
      return flow;
    };
    let ty = flow.ty.clone();
    let ty = match predicate.ty {
      Some(annotation) => match self.type_of(predicate.block, annotation) {
        Some(expected) => self.narrow_by_guard(query, ty, block, &Guard { tested, ty: expected }, true),
        None if !self.is_guarded(query, block, tested) => return flow,
        None => None,
      },
      None if predicate.param.is_none() => return flow,
      None => match self.narrow_assertion(query, ty, block, tested) {
        Some(ty) => ty,
        None => return FlowType::unreachable(),
      },
    };
    flow.with(ty)
  }

  /// The type after `assert(condition)`. The outer option is none if the condition is `false`, so that nothing follows.
  fn narrow_assertion(
    &mut self,
    query: &Query,
    ty: Option<Type>,
    block: usize,
    expr: &'a Expr,
  ) -> Option<Option<Type>> {
    let expr = expr.unwrap_parens();
    match expr {
      Expr::Lit(Lit::Bool(value)) if !value.value => None,
      Expr::Bin(bin) if matches!(bin.op, BinaryOp::LogicalAnd | BinaryOp::LogicalOr) => {
        let left = self.narrow_assertion(query, ty.clone(), block, &bin.left);
        if bin.op == BinaryOp::LogicalAnd {
          return self.narrow_assertion(query, left?, block, &bin.right);
        }
        let right = self.narrow_assertion(query, ty, block, &bin.right);
        match (left, right) {
          (Some(left), Some(right)) => Some(Type::union([left, right])),
          (left, right) => left.or(right),
        }
      }
      expr => Some(self.narrow(query, ty, block, expr, true, 0)),
    }
  }
}

/// What a test of the value itself asks for.
fn facts_of(holds: bool, is_presence: bool) -> Facts {
  match (is_presence, holds) {
    (true, true) => Facts::NOT_NULLISH,
    (true, false) => Facts::NULLISH,
    (false, true) => Facts::TRUTHY,
    (false, false) => Facts::FALSY,
  }
}

/// The object of a method that a call uses.
pub(super) fn receiver(callee: &Expr) -> Option<&Expr> {
  match callee.unwrap_parens() {
    Expr::Member(member) => Some(member.obj.unwrap_parens()),
    Expr::OptChain(chain) => match &*chain.base {
      OptChainBase::Member(member) => Some(member.obj.unwrap_parens()),
      OptChainBase::Call(_) => None,
    },
    _ => None,
  }
}
