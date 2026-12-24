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
//! Chooses the signature that a call uses, and the types for its type parameters.
//!
//! TypeScript tries the overloads twice, first with the relation of subtypes and then with the one of assignments. A function
//! whose parameters get their types from the call only counts after the other arguments fit. All code that needs to know what
//! a call does uses this, e.g. for the result, for a type guard and for the type of a callback.

use std::rc::Rc;

use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use super::calls::uses_any;
use super::contexts::Call;
use super::declarations::{Kind, Names, Parameter, Property, Relation, Shape, Signature, pattern_annotation};
use super::expressions::Context;
use super::flow::address;
use super::lists::{Element, ElementKind, Part};
use super::narrowing::FINAL;
use super::relations::{all, any};
use super::signatures::SignatureKind;
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// An argument of a call. The elements of a tuple after `...` are arguments of their own.
#[derive(Clone)]
pub(super) enum Argument<'a> {
  /// An element of a tuple.
  Element(Option<Type>),
  Expr(&'a Expr),
  /// A list after `...` with any number of elements.
  List(Option<Type>),
}

/// The arguments that do not count, because the call has to give types to their parameters first.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Skipped {
  All,
  /// The argument with this index, and the ones like it after it.
  From(usize),
  None,
}

/// What `this` is in the called function.
pub(super) enum CallReceiver {
  /// The object of the member that the call uses.
  Object(Option<Type>),
  /// TypeScript does not check it, e.g. after `new` or for `super.a()`.
  Unchecked(Option<Type>),
  /// A function without an object has the type `void` for it.
  Void,
}

/// What a call gives to a signature.
#[derive(Clone)]
pub(super) struct CallSite<'a> {
  pub args: Rc<[Argument<'a>]>,
  pub block: usize,
  /// The called expression, unless it cannot have an object.
  pub callee: Option<&'a Expr>,
  /// Whether the result is an object of a class, which is never a type parameter itself.
  pub is_instance: bool,
  pub is_new: bool,
  /// The type of the place for the result, if there is one.
  pub result: Option<Type>,
  /// The arguments of the class that this place asks for.
  pub result_args: Option<Vec<Option<Type>>>,
  /// The same without the type parameters of the calls around this one, for which nothing tells a type yet.
  pub open_args: Option<Vec<Option<Type>>>,
  pub skipped: Skipped,
  /// The type arguments that the program writes.
  pub type_args: Option<Rc<[Option<Type>]>>,
}

/// The signature of a call, and the scope with its type arguments.
#[derive(Clone, Copy)]
pub(super) struct Selection {
  pub function: usize,
  pub scope: usize,
}

impl<'a> CallSite<'a> {
  /// A call that no program writes.
  pub fn with_types(block: usize, args: Rc<[Argument<'a>]>, result: Option<Type>) -> Self {
    Self {
      args,
      block,
      callee: None,
      is_instance: false,
      is_new: false,
      result,
      result_args: None,
      open_args: None,
      skipped: Skipped::None,
      type_args: None,
    }
  }
}

impl<'a> Symbols<'a> {
  pub(super) fn call_site(&mut self, block: usize, call: Call<'a>) -> CallSite<'a> {
    let type_args = call
      .type_args
      .map(|args| args.params.iter().map(|ty| self.type_of(block, ty)).collect());
    let args = self.call_arguments(block, call.args);
    CallSite {
      callee: Some(call.callee),
      is_new: call.is_new,
      type_args,
      ..CallSite::with_types(block, args.into(), None)
    }
  }

  pub(super) fn call_arguments(&mut self, block: usize, args: &'a [ExprOrSpread]) -> Vec<Argument<'a>> {
    let mut arguments = Vec::with_capacity(args.len());
    for arg in args {
      if arg.spread.is_none() {
        arguments.push(Argument::Expr(&arg.expr));
        continue;
      }
      let context = Context {
        is_spread: arg.expr.is_array(),
        ..Default::default()
      };
      let ty = self.expression(block, &arg.expr, &context);
      let elements = match &ty {
        Some(Type::Object(scope))
          if self
            .inference
            .shapes
            .get(scope)
            .is_some_and(|shape| shape.kind == Kind::Tuple) =>
        {
          self.list_elements(*scope)
        }
        _ => None,
      };
      let Some(elements) = elements else {
        arguments.push(Argument::List(ty));
        continue;
      };
      for element in elements {
        arguments.push(match element.kind {
          ElementKind::Optional => Argument::Element(Type::optional(element.ty)),
          ElementKind::Required => Argument::Element(element.ty),
          ElementKind::Rest => {
            let list = self.shape(Shape::array(element.ty));
            Argument::List(Some(list))
          }
        });
      }
    }
    arguments
  }

  /// The position of an argument after the ones before it, some of which can be several.
  pub(super) fn argument_position(&mut self, block: usize, args: &'a [ExprOrSpread], index: usize) -> Option<usize> {
    if args[..index].iter().all(|arg| arg.spread.is_none()) {
      return Some(index);
    }
    let before = self.call_arguments(block, &args[..index]);
    let is_known = before.iter().all(|arg| !matches!(arg, Argument::List(_)));
    is_known.then_some(before.len())
  }

  /// What `this` is in the called function.
  pub(super) fn call_receiver(&mut self, site: &CallSite<'a>) -> CallReceiver {
    let Some(callee) = site.callee else {
      return CallReceiver::Unchecked(None);
    };
    if site.is_new {
      return CallReceiver::Unchecked(None);
    }
    let object = match skip_assertions(callee) {
      Expr::Member(member) => &member.obj,
      Expr::OptChain(chain) => match &*chain.base {
        OptChainBase::Member(member) => &member.obj,
        OptChainBase::Call(_) => return CallReceiver::Void,
      },
      Expr::SuperProp(member) => {
        let receiver = self.flow.receivers.get(&address(member)).cloned();
        return CallReceiver::Unchecked(receiver.and_then(|receiver| self.receiver_type(&receiver)));
      }
      _ => return CallReceiver::Void,
    };
    let ty = self.expression_type(site.block, object);
    CallReceiver::Object(ty.and_then(|ty| self.non_nullish(&ty)))
  }

  /// The signature that a call uses. TypeScript does not compare the arguments with a single one, because they belong to it
  /// in a valid program.
  pub(super) fn selected_signature(&mut self, site: &CallSite<'a>, functions: &[usize]) -> Option<Selection> {
    let functions = match functions {
      [function] => return self.specialized(site, *function),
      functions => self.sorted_overloads(functions),
    };
    let is_open = |arg: &Argument| matches!(arg, Argument::Expr(expr) if is_context_sensitive(expr));
    let mut skips = site.args.iter().any(is_open);
    self.with_arguments_of_call(|symbols| {
      for relation in [Relation::Subtype, Relation::Assignable] {
        for function in &functions {
          let selection = symbols.overload(site, *function, relation, &mut skips)?;
          if selection.is_some() {
            return selection;
          }
        }
      }
      None
    })
  }

  /// The result of a call with one of these signatures. If an argument is not known, all signatures that are possible can still
  /// have the same result.
  pub(super) fn call_result(&mut self, site: &CallSite<'a>, functions: &[usize]) -> Option<Type> {
    if let Some(selection) = self.selected_signature(site, functions) {
      return self.selected_result(site, selection);
    }
    let mut result: Option<Type> = None;
    for function in functions {
      let signature = self.inference.functions[*function].clone();
      if !accepts_type_arguments(&signature, site.type_args.as_deref())
        || signature.type_params.is_none()
          && (self.accepts_count(site, &signature) == Some(false)
            || self.accepts_arguments(site, &signature, Relation::Assignable, false) == Some(false))
      {
        continue;
      }
      let selection = self.specialized(site, *function)?;
      let ty = self.selected_result(site, selection)?;
      if result.as_ref().is_some_and(|known| !known.is_same(&ty)) {
        return None;
      }
      result = Some(ty);
    }
    result
  }

  /// A signature with the type arguments of a call.
  fn specialized(&mut self, site: &CallSite<'a>, function: usize) -> Option<Selection> {
    let signature = self.inference.functions[function].clone();
    let scope = match signature.type_params {
      Some(type_params) => {
        self.inference.spend()?;
        let args = match &site.type_args {
          Some(args) => args.to_vec(),
          None => self.infer_arguments(site, &signature, type_params),
        };
        self.apply(signature.block, type_params, &args)
      }
      None => signature.block,
    };
    Some(Selection { function, scope })
  }

  /// The result of a generic function that something calls with values of these types.
  pub(super) fn context_result(&mut self, function: usize, block: usize, args: &[Option<Type>]) -> Option<Type> {
    let site = CallSite::with_types(block, args.iter().cloned().map(Argument::Element).collect(), None);
    let selection = self.specialized(&site, function)?;
    self.selected_result(&site, selection)
  }

  /// The selection of an overload if it accepts the arguments. The outer option is none if that is not known. TypeScript
  /// reads the functions that get their types from the call for the first overload that accepts the other arguments, and
  /// they keep these types.
  fn overload(
    &mut self,
    site: &CallSite<'a>,
    function: usize,
    relation: Relation,
    skips: &mut bool,
  ) -> Option<Option<Selection>> {
    let signature = self.inference.functions[function].clone();
    let count = signature.params.len();
    let has_rest = signature.params.last().is_some_and(|param| param.is_rest);
    let is_open = site.args.iter().any(|arg| matches!(arg, Argument::List(_)));
    if !accepts_type_arguments(&signature, site.type_args.as_deref())
      || !has_rest && !is_open && site.args.len() > count
    {
      return Some(None);
    }
    let is_required = |param: &&Parameter| !param.is_optional && !param.is_rest;
    let Some(type_params) = signature.type_params else {
      return self.accepts_overload(site, &signature, function, relation, skips);
    };
    // The last ones can also be missing if they accept `void`. TypeScript looks at this before it knows the type arguments.
    let missing: Vec<_> = signature
      .params
      .iter()
      .skip(site.args.len())
      .filter(is_required)
      .collect();
    if !is_open && !missing.is_empty() {
      let names: Vec<_> = type_params.params.iter().map(|param| param.name.to_id()).collect();
      let applied = Signature {
        block: self.parameter_scope(signature.block, type_params),
        type_params: None,
        ..signature.clone()
      };
      let mut results = vec![];
      for param in missing {
        let ty = self.parameter_type(&applied, param);
        let is_generic = param.annotation.is_some_and(|annotation| uses_any(annotation, &names));
        results.push(match ty {
          Some(ty) => Some(ty.has(&Type::fixed(Literal::Void))),
          // A type that waits for the type arguments is another one.
          None => is_generic.then_some(false),
        });
      }
      if !all(results)? {
        return Some(None);
      }
    }
    self.inference.spend()?;
    let scope = match &site.type_args {
      Some(args) => match self.checked_type_arguments(args, &signature, type_params)? {
        Some(scope) => scope,
        None => return Some(None),
      },
      None => {
        let site = CallSite {
          skipped: match (site.skipped, *skips) {
            (Skipped::None, true) => Skipped::All,
            (skipped, _) => skipped,
          },
          ..site.clone()
        };
        let args = self.infer_arguments(&site, &signature, type_params);
        self.apply(signature.block, type_params, &args)
      }
    };
    let applied = |scope: usize| Signature {
      block: scope,
      type_params: None,
      ..signature.clone()
    };
    let is_final = !*skips || site.type_args.is_some();
    let Some(_) = self.accepts_overload(site, &applied(scope), function, relation, skips)? else {
      return Some(None);
    };
    if is_final || *skips {
      return Some(Some(Selection { function, scope }));
    }
    // The callbacks tell more about the type arguments.
    let args = self.infer_arguments(site, &signature, type_params);
    let scope = self.apply(signature.block, type_params, &args);
    self.accepts_overload(site, &applied(scope), function, relation, skips)
  }

  /// Whether a signature without type parameters accepts the arguments of a call.
  fn accepts_overload(
    &mut self,
    site: &CallSite<'a>,
    signature: &Signature<'a>,
    function: usize,
    relation: Relation,
    skips: &mut bool,
  ) -> Option<Option<Selection>> {
    if !self.accepts_count(site, signature)? {
      return Some(None);
    }
    let selection = Selection {
      function,
      scope: signature.block,
    };
    if !self.accepts_arguments(site, signature, relation, *skips)? {
      return Some(None);
    }
    if *skips && site.skipped == Skipped::None {
      *skips = false;
      if self.inference.functions[function].type_params.is_none()
        && !self.accepts_arguments(site, signature, relation, false)?
      {
        return Some(None);
      }
    }
    Some(Some(selection))
  }

  /// The scope with the type arguments that a program writes, unless one of them does not belong to its constraint.
  fn checked_type_arguments(
    &mut self,
    args: &[Option<Type>],
    signature: &Signature<'a>,
    type_params: &'a TsTypeParamDecl,
  ) -> Option<Option<usize>> {
    let scope = self.apply(signature.block, type_params, args);
    for (param, arg) in type_params.params.iter().zip(args) {
      let Some(constraint) = &param.constraint else { continue };
      let constraint = self.type_of(scope, constraint)?;
      if !self.is_assignable(arg.as_ref()?, &constraint)? {
        return Some(None);
      }
    }
    Some(Some(scope))
  }

  /// Whether a call has as many arguments as a signature needs.
  fn accepts_count(&mut self, site: &CallSite<'a>, signature: &Signature<'a>) -> Option<bool> {
    let params = self.arguments(signature)?;
    if let Some(index) = site.args.iter().position(|arg| matches!(arg, Argument::List(_))) {
      return Some(index >= params.required() && (params.rest.is_some() || index < params.count()));
    }
    Some(site.args.len() >= params.required() && (params.rest.is_some() || site.args.len() <= params.count()))
  }

  fn accepts_arguments(
    &mut self,
    site: &CallSite<'a>,
    signature: &Signature<'a>,
    relation: Relation,
    skips: bool,
  ) -> Option<bool> {
    let mut is_known = true;
    if let Some(expected) = self.receiver(signature) {
      match self.accepts_receiver(site, expected, relation) {
        Some(true) => {}
        Some(false) => return Some(false),
        None => is_known = false,
      }
    }
    let lists = self.rest_union(signature);
    let params = self.arguments(signature)?;
    let count = if lists.is_some() {
      signature.params.len() - 1
    } else {
      site.args.len()
    };
    for (index, arg) in site.args.iter().enumerate().take(count) {
      if site.skipped == Skipped::From(index) && !matches!(arg, Argument::Expr(expr) if is_context_sensitive(expr)) {
        // The first signature that accepts the arguments before a function without such parameters gives it a context, if it
        // expects a function there.
        let Argument::Expr(expr) = arg else { break };
        let Some(Some(expected)) = params.at(index) else { break };
        if !matches!(expr.unwrap_parens(), Expr::Arrow(_) | Expr::Fn(_)) {
          if !matches!(expr.unwrap_parens(), Expr::Array(_) | Expr::Object(_)) {
            break;
          }
          // Nothing reads the functions in a literal to compare it with a primitive type.
          let accepts: Vec<_> = expected.members().iter().map(accepts_any_object).collect();
          match any(accepts.iter().copied()).filter(|_| !accepts.contains(&None)) {
            Some(true) => continue,
            Some(false) => return Some(false),
            None => break,
          }
        }
        let expects_function = expected.members().iter().map(|ty| match ty.plain() {
          Type::Function(_) => Some(true),
          Type::Library(_) | Type::Object(_) => {
            let signatures = self.signatures_of(ty, SignatureKind::Call);
            signatures.map(|signatures| !signatures.is_empty())
          }
          ty => accepts_any_object(ty).map(|_| false),
        });
        if any(expects_function.collect::<Vec<_>>()) != Some(false) {
          break;
        }
        match self.accepts_open(site.block, expr, &expected, relation) {
          Some(true) => {}
          Some(false) => return Some(false),
          None => is_known = false,
        }
        continue;
      }
      let is_accepted = match params.at(index) {
        Some(Some(expected)) => self.accepts_argument(site.block, arg, &expected, relation, skips),
        Some(None) => None,
        // Only the last list can have more elements than there are parameters.
        None => break,
      };
      match is_accepted {
        Some(true) => {}
        Some(false) => return Some(false),
        None => is_known = false,
      }
    }
    if let Some(lists) = lists {
      // One of several lists of parameters has to accept all remaining arguments.
      let mut parts = vec![];
      for arg in site.args.iter().skip(count) {
        parts.push(match arg {
          Argument::Element(ty) => Part::Element(Element::new(ElementKind::Required, ty.clone())),
          Argument::Expr(expr) if skips && is_context_sensitive(expr) => return None,
          Argument::Expr(expr) => {
            let ty = self.argument_value(site.block, expr, Some(Some(lists.clone())));
            Part::Element(Element::new(ElementKind::Required, ty))
          }
          Argument::List(ty) => Part::Spread(ty.clone()?),
        });
      }
      let list = self.tuple(parts, false)?;
      if !self.is_related(relation, &list, &lists)? {
        return Some(false);
      }
    }
    is_known.then_some(true)
  }

  fn accepts_receiver(&mut self, site: &CallSite<'a>, expected: Option<Type>, relation: Relation) -> Option<bool> {
    let expected = expected?;
    if expected.is_same(&Type::fixed(Literal::Void)) {
      return Some(true);
    }
    let receiver = match self.call_receiver(site) {
      CallReceiver::Object(ty) => ty?,
      CallReceiver::Unchecked(_) => return Some(true),
      CallReceiver::Void => Type::fixed(Literal::Void),
    };
    self.is_related(relation, &receiver, &expected)
  }

  fn accepts_argument(
    &mut self,
    block: usize,
    arg: &Argument<'a>,
    expected: &Type,
    relation: Relation,
    skips: bool,
  ) -> Option<bool> {
    let value = match arg {
      Argument::Element(ty) => ty.clone()?,
      Argument::Expr(expr) if skips && is_context_sensitive(expr) => {
        return self.accepts_open(block, expr, expected, relation);
      }
      Argument::Expr(expr) => self.argument_value(block, expr, Some(Some(expected.clone())))?,
      Argument::List(ty) => self.iteration(ty.as_ref()?, false)?.yielded?,
    };
    if !self.is_related(relation, &value, expected)? {
      return Some(false);
    }
    // Before the callbacks have their types, TypeScript does not look for other properties.
    if skips || !matches!(arg, Argument::Expr(_)) {
      return Some(true);
    }
    self
      .has_excess(&value, expected, relation)
      .map(|has_excess| !has_excess)
  }

  /// Whether a type accepts a function, or an object with one, whose own type is not known yet.
  fn accepts_open(&mut self, block: usize, expr: &'a Expr, expected: &Type, relation: Relation) -> Option<bool> {
    let results: Vec<_> = match expr.unwrap_parens() {
      Expr::Arrow(_) | Expr::Fn(_) => return self.accepts_open_function(expected),
      Expr::Object(object) => {
        let members = expected.members().iter();
        members
          .map(|ty| self.accepts_open_object(block, object, ty, relation))
          .collect()
      }
      _ => expected.members().iter().map(accepts_any_object).collect(),
    };
    any(results)
  }

  fn accepts_open_function(&mut self, expected: &Type) -> Option<bool> {
    let mut results = vec![];
    for ty in expected.members() {
      results.push(match ty.plain() {
        Type::Function(_) => Some(true),
        Type::Library(library) if library.name == "Function" || library.name == "Object" => Some(true),
        Type::Object(scope) => {
          let has_signature = !self.signatures_of(ty, SignatureKind::Call)?.is_empty();
          Some(has_signature || self.has_only_optional_members(*scope)?)
        }
        ty => accepts_any_object(ty),
      });
    }
    any(results)
  }

  /// Whether a type accepts an object literal. Its functions without types only need a place for a function.
  fn accepts_open_object(
    &mut self,
    block: usize,
    object: &'a ObjectLit,
    expected: &Type,
    relation: Relation,
  ) -> Option<bool> {
    let scope = match expected.plain() {
      Type::Function(_) => return Some(false),
      Type::Object(scope) => *scope,
      ty => return accepts_any_object(ty),
    };
    if self.inference.shapes.get(&scope)?.is_list() || !self.signatures_of(expected, SignatureKind::Call)?.is_empty() {
      return Some(false);
    }
    let mut names = vec![];
    let mut results = vec![Some(true)];
    for prop in &object.props {
      let PropOrSpread::Prop(prop) = prop else { return None };
      let (key, value) = match &**prop {
        Prop::KeyValue(pair) => (&pair.key, Some(&*pair.value)),
        Prop::Method(method) => (&method.key, None),
        _ => return None,
      };
      let Names::Known(name) = self.object_key(block, key) else {
        return None;
      };
      match self.find_property(scope, &name) {
        Property::Known(expected) => results.push(match value {
          None => self.accepts_open_function(&expected),
          Some(value) if is_context_sensitive(value) => self.accepts_open(block, value, &expected, relation),
          Some(value) => {
            let ty = self.argument_value(block, value, Some(Some(expected.clone())));
            ty.and_then(|ty| self.is_related(relation, &ty, &expected))
          }
        }),
        Property::Missing => {}
        Property::Unknown => results.push(None),
      }
      names.push(name);
    }
    let keys = self.all_keys(scope)?;
    if keys.has_private_names || !keys.hidden.is_empty() || !keys.lists.is_empty() {
      return None;
    }
    for name in keys.names {
      if !names.contains(&name) && !self.is_optional(scope, &name) {
        return Some(false);
      }
    }
    all(results)
  }

  /// The type of an argument for a parameter. Each overload can ask for another type, and TypeScript reads an argument
  /// several times. Without the known types, the work would multiply with each call in the argument of another one.
  pub(super) fn argument_value(&mut self, block: usize, arg: &'a Expr, expected: Option<Option<Type>>) -> Option<Type> {
    let key = (block, address(arg), expected.clone());
    if let Some(known) = self.inference.argument_values.get(&key) {
      return known.clone();
    }
    let (value, origin) =
      self.with_arguments_of_call(|symbols| symbols.track(|symbols| symbols.initializer(block, arg, expected)));
    if self.inference.argument_depth > 0 && origin == FINAL {
      self.inference.argument_values.insert(key, value.clone());
    }
    value
  }

  /// Keep the types of the arguments until the outermost call has its signature.
  fn with_arguments_of_call<T>(&mut self, read: impl FnOnce(&mut Self) -> T) -> T {
    self.inference.argument_depth += 1;
    let result = read(self);
    self.inference.argument_depth -= 1;
    if self.inference.argument_depth == 0 {
      self.inference.argument_values.clear();
      self.inference.nested_calls.clear();
    }
    result
  }

  /// TypeScript tries the overloads with literal types first.
  fn sorted_overloads(&self, functions: &[usize]) -> Vec<usize> {
    let has_literal = |function: &usize| {
      let mut params = self.inference.functions[*function].params.iter();
      params.any(|param| param.annotation.is_some_and(is_literal_annotation))
    };
    let mut functions = functions.to_vec();
    functions.sort_by_key(|function| !has_literal(function));
    functions
  }
}

/// Whether a type accepts a value that is some object, unless that depends on its members.
fn accepts_any_object(expected: &Type) -> Option<bool> {
  match expected.plain() {
    ty if ty.is_any() => Some(true),
    Type::NonPrimitive | Type::Unknown => Some(true),
    Type::BigInt
    | Type::Enum(_)
    | Type::Literal(..)
    | Type::Number
    | Type::String
    | Type::Symbol
    | Type::Template(_)
    | Type::Unique(_) => Some(false),
    _ => None,
  }
}

/// Whether a signature can have as many type arguments as a program writes.
pub(super) fn accepts_type_arguments(signature: &Signature, args: Option<&[Option<Type>]>) -> bool {
  let Some(args) = args.filter(|args| !args.is_empty()) else {
    return true;
  };
  let params = signature.type_params.map_or(&[][..], |params| &params.params);
  let required = params.iter().filter(|param| param.default.is_none()).count();
  (required..=params.len()).contains(&args.len())
}

/// Whether TypeScript parses an annotation as a literal, e.g. `"x"` and `null`.
fn is_literal_annotation(annotation: &TsType) -> bool {
  match annotation {
    TsType::TsKeywordType(keyword) => keyword.kind == TsKeywordTypeKind::TsNullKeyword,
    TsType::TsLitType(literal) => !matches!(&literal.lit, TsLit::Tpl(tpl) if !tpl.types.is_empty()),
    _ => false,
  }
}

/// An expression without parentheses and type assertions, which do not change what `this` is in a call.
fn skip_assertions(mut expr: &Expr) -> &Expr {
  loop {
    expr = match expr {
      Expr::Paren(e) => &e.expr,
      Expr::TsAs(e) => &e.expr,
      Expr::TsConstAssertion(e) => &e.expr,
      Expr::TsInstantiation(e) => &e.expr,
      Expr::TsNonNull(e) => &e.expr,
      Expr::TsSatisfies(e) => &e.expr,
      Expr::TsTypeAssertion(e) => &e.expr,
      expr => return expr,
    };
  }
}

/// Finds a value whose type depends on its place in the `return` statements of a function.
struct SensitiveReturns(bool);

impl Visit for SensitiveReturns {
  noop_visit_type!();

  fn visit_class(&mut self, _: &Class) {}

  fn visit_expr(&mut self, _: &Expr) {}

  fn visit_function(&mut self, _: &Function) {}

  fn visit_return_stmt(&mut self, stmt: &ReturnStmt) {
    self.0 |= stmt.arg.as_deref().is_some_and(is_context_sensitive);
  }
}

fn has_sensitive_return(stmts: &[Stmt]) -> bool {
  let mut returns = SensitiveReturns(false);
  stmts.visit_with(&mut returns);
  returns.0
}

/// Whether the type of an expression depends on its place, because it has a function whose parameters have no types.
pub(super) fn is_context_sensitive(expr: &Expr) -> bool {
  match expr {
    Expr::Array(array) => array
      .elems
      .iter()
      .flatten()
      .any(|element| element.spread.is_none() && is_context_sensitive(&element.expr)),
    Expr::Arrow(arrow) => {
      arrow.type_params.is_none()
        && (arrow.params.iter().any(|pat| pattern_annotation(pat).is_none())
          || arrow.return_type.is_none()
            && match &*arrow.body {
              ArrowFunctionBody::Expr(expr) => is_context_sensitive(expr),
              ArrowFunctionBody::FunctionBody(body) => has_sensitive_return(&body.stmts),
            })
    }
    Expr::Bin(BinExpr {
      op: BinaryOp::LogicalOr | BinaryOp::NullishCoalescing,
      left,
      right,
      ..
    }) => is_context_sensitive(left) || is_context_sensitive(right),
    Expr::Cond(cond) => is_context_sensitive(&cond.cons) || is_context_sensitive(&cond.alt),
    Expr::Fn(function) => is_sensitive_function(&function.function),
    Expr::Object(object) => object.props.iter().any(|prop| match prop {
      PropOrSpread::Prop(prop) => match &**prop {
        Prop::KeyValue(pair) => is_context_sensitive(&pair.value),
        Prop::Method(method) => is_sensitive_function(&method.function),
        _ => false,
      },
      PropOrSpread::Spread(_) => false,
    }),
    Expr::Paren(e) => is_context_sensitive(&e.expr),
    _ => false,
  }
}

/// The same for a function with a `this` of its own, whose type also depends on the place without a parameter for it.
fn is_sensitive_function(function: &Function) -> bool {
  let is_open = |param: &Param| pattern_annotation(&param.pat).is_none();
  function.type_params.is_none()
    && (function.this_param.is_none()
      || function.params.iter().any(is_open)
      || function.return_type.is_none()
        && function
          .body
          .as_ref()
          .is_some_and(|body| has_sensitive_return(&body.stmts)))
}
