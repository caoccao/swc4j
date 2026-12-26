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
//! Chooses the signature that a call uses, and the types for its type parameters.
//!
//! TypeScript tries the overloads twice, first with the relation of subtypes and then with the one of assignments. A function
//! whose parameters get their types from the call only counts after the other arguments fit. All code that needs to know what
//! a call does uses this, e.g. for the result, for a type guard and for the type of a callback.

use std::rc::Rc;

use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use super::arguments::has_result;
use super::calls::uses_any;
use super::contexts::Call;
use super::declarations::{
  FunctionBody, Kind, Names, Parameter, Property, Relation, Shape, Signature, SignatureOrigin, pattern_annotation,
};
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
  /// Whether TypeScript reads functions without types together with the other arguments, because an overload before this one
  /// already gave them types.
  pub is_ordered: bool,
  /// Whether this is one of several overloads that TypeScript tries.
  pub is_overload: bool,
  /// Whether the place for the result has a type that is not known. It can ask for literal types.
  pub is_unclear: bool,
  /// The function in the skipped argument that something asks for.
  pub open_function: Option<usize>,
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
      is_ordered: false,
      is_overload: false,
      is_unclear: false,
      open_function: None,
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

  /// The position of an argument after the ones before it. The elements of a tuple count, but another list only counts once.
  pub(super) fn argument_position(&mut self, block: usize, args: &'a [ExprOrSpread], index: usize) -> usize {
    if args[..index].iter().all(|arg| arg.spread.is_none()) {
      return index;
    }
    self.call_arguments(block, &args[..index]).len()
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
    let site = &CallSite {
      is_overload: true,
      ..site.clone()
    };
    let is_open = |arg: &Argument| matches!(arg, Argument::Expr(expr) if is_context_sensitive(expr));
    let mut skips = site.args.iter().any(is_open);
    self.resolving(site, |symbols| {
      symbols.with_arguments_of_call(|symbols| {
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
    })
  }

  /// Remember that the signature of a call is not known yet.
  pub(super) fn resolving<T>(&mut self, site: &CallSite<'a>, read: impl FnOnce(&mut Self) -> T) -> T {
    let count = self.inference.resolving.len();
    self.inference.resolving.extend(site.callee.map(address));
    let result = read(self);
    self.inference.resolving.truncate(count);
    result
  }

  /// The result of a call with one of these signatures. If an argument is not known, all signatures that are possible can still
  /// have the same result.
  pub(super) fn call_result(&mut self, site: &CallSite<'a>, functions: &[usize]) -> Option<Type> {
    if let Some(selection) = self.selected_signature(site, functions) {
      if let Some(callee) = site.callee {
        self
          .inference
          .selected_functions
          .insert(address(callee), selection.function);
      }
      return self.selected_result(site, selection);
    }
    let mut result: Option<Type> = None;
    for function in functions {
      let signature = self.inference.functions[*function].clone();
      if !accepts_type_arguments(&signature, site.type_args.as_deref()) {
        continue;
      }
      let selection = self.specialized(site, *function)?;
      let applied = Signature {
        block: self.parameter_block(&signature, selection.scope),
        type_params: None,
        ..signature
      };
      if self.accepts_count(site, &applied) == Some(false)
        || self.accepts_arguments(site, &applied, Relation::Assignable, false) == Some(false)
      {
        continue;
      }
      let ty = self.selected_result(site, selection)?;
      result = Some(match result {
        Some(known) if self.has_same_result(&known, &ty) => known,
        Some(_) => return None,
        None => ty,
      });
    }
    result
  }

  /// Whether two signatures have the same result. Neither of them has to know the elements of a list.
  fn has_same_result(&mut self, first: &Type, second: &Type) -> bool {
    let array = |ty: &Type| match ty.plain() {
      Type::Object(scope) => {
        let shape = self.inference.shapes.get(scope)?;
        let element = shape.element.clone().filter(|_| shape.kind == Kind::Array)?;
        Some((element, shape.is_readonly))
      }
      _ => None,
    };
    match [first, second].map(array) {
      [Some((None, first)), Some((None, second))] => first == second,
      _ => self.is_identical(first, second) == Some(true),
    }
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
        let scope = self.apply(signature.block, type_params, &args);
        if site.skipped == Skipped::None && site.type_args.is_none() {
          self.settle_results(site, &signature, scope);
        }
        scope
      }
      None => signature.block,
    };
    Some(Selection { function, scope })
  }

  /// TypeScript also compares the arguments with a single signature. They belong to it in a valid program, but a function
  /// gets its result there, while no place tells anything about it.
  pub(super) fn settle_results(&mut self, site: &CallSite<'a>, signature: &Signature<'a>, scope: usize) {
    let has_results = |arg: &Argument| matches!(arg, Argument::Expr(expr) if has_result(expr));
    if !site.args.iter().any(has_results) {
      return;
    }
    let applied = Signature {
      block: self.parameter_block(signature, scope),
      type_params: None,
      ..signature.clone()
    };
    let Some(params) = self.arguments(&applied) else { return };
    let is_list = |arg: &Argument| matches!(arg, Argument::List(_));
    let count = site.args.iter().position(is_list).unwrap_or(site.args.len());
    // The same signature, in which the type parameters stand for themselves.
    let own = signature.type_params.map(|params| Signature {
      block: self.parameter_scope(signature.block, params),
      ..applied.clone()
    });
    self.resolving(site, |symbols| {
      for (index, arg) in site.args[..count].iter().enumerate() {
        let Some(Some(expected)) = params.at(index) else {
          continue;
        };
        // The type argument can be a function of another argument, so that a value without a function also needs its result.
        let value = match arg {
          Argument::Expr(expr) => symbols.argument_value(site.block, expr, Some(Some(expected.clone()))),
          Argument::Element(ty) => ty.clone(),
          Argument::List(_) => None,
        };
        if let Some(value) = value {
          symbols.is_related(Relation::Assignable, &value, &expected);
          if symbols.has_readonly_part(&value, &expected) {
            symbols.mark_elements(&value);
          }
        }
      }
      if let Some(param) = applied
        .params
        .last()
        .filter(|param| param.is_rest && count < site.args.len())
        && let Some(own) = &own
        && let Some(declared) = symbols.parameter_type(own, param)
        && let Some(list) = symbols.parameter_type(&applied, param)
      {
        symbols.settle_results_after_list(site, [&declared, &list], applied.params.len() - 1, count);
      }
    });
  }

  /// After a spread list, the arguments count from the end. If one of them needs a comparison, the other ones also take part in
  /// it, in an order that only TypeScript knows. The first list is the one with the type parameters.
  fn settle_results_after_list(&mut self, site: &CallSite<'a>, lists: [&Type; 2], start: usize, count: usize) {
    let length = site.args.len() - start;
    let (mut own, mut compared) = (vec![], vec![]);
    for index in count.max(start)..site.args.len() {
      let Argument::Expr(expr) = site.args[index] else {
        continue;
      };
      if !has_result(expr) {
        continue;
      }
      let [declared, expected] = lists.map(|list| self.expected_of_list(list, index - start, length));
      let Some(expected) = expected else { continue };
      let Some(value) = self.argument_value(site.block, expr, Some(Some(expected.clone()))) else {
        continue;
      };
      if matches!(declared, Some(Type::Parameter(_) | Type::Spread(_))) {
        // The type argument has this value itself. Its place decides if it depends on that.
        if !is_context_sensitive(expr) {
          own.push(value);
        }
      } else {
        self.is_related(Relation::Assignable, &value, &expected);
        if !expected.is_any() && expected != Type::Unknown {
          compared.push(value);
        }
      }
    }
    if let ([Type::Function(own)], [Type::Function(other)]) = (own.as_slice(), compared.as_slice())
      && site.args.len() == count + 3
    {
      // Only these two are left. The second one is compared with the first one if it accepts the same arguments.
      let (own, other) = (*own, *other);
      let [first, second] = [own, other].map(|function| {
        let signature = self.inference.functions[function].clone();
        self.arguments(&signature)
      });
      let (Some(first), Some(second)) = (first, second) else {
        return;
      };
      if first.rest.is_some() || second.required() <= first.count() {
        self.mark_compared_function(own, None);
      }
      return;
    }
    for value in own.into_iter().filter(|_| !compared.is_empty()) {
      if let Type::Function(function) = value
        && let Some(body) = self.inference.functions[function].body
      {
        self.inference.leave_result(body.address());
        self.mark_compared_function(function, None);
      }
    }
  }

  /// The selection of an overload if it accepts the arguments. The outer option is none if that is not known. TypeScript
  /// reads the functions that get their types from the call for the first overload that accepts the other arguments, and
  /// they keep these types.
  pub(super) fn overload(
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
    let Some(type_params) = signature.type_params else {
      return self.accepts_overload(site, &signature, function, relation, skips);
    };
    // The last ones can also be missing if they accept `void`. TypeScript looks at this before it knows the type arguments.
    let is_required = |param: &&Parameter| !param.is_optional && !param.is_rest;
    let params = signature.params.iter().take(signature.required.unwrap_or(count));
    let mut missing: Vec<_> = params.skip(site.args.len()).filter(is_required).collect();
    // In a combined signature, a required one can also belong to the rest parameter.
    let rest = signature.params.last().filter(|param| param.is_rest);
    missing.extend(rest.filter(|_| {
      signature
        .required
        .is_some_and(|required| required >= count && required > site.args.len())
    }));
    if !is_open && !missing.is_empty() {
      let names: Vec<_> = type_params.params.iter().map(|param| param.name.to_id()).collect();
      let scope = self.parameter_scope(signature.block, type_params);
      let applied = Signature {
        block: self.parameter_block(&signature, scope),
        type_params: None,
        ..signature.clone()
      };
      let mut results = vec![];
      for param in missing {
        let mut ty = self.parameter_type(&applied, param);
        if param.is_rest {
          ty = ty.and_then(|ty| self.element(&ty));
        }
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
          is_ordered: site.skipped == Skipped::None && !*skips,
          ..site.clone()
        };
        let args = self.infer_arguments(&site, &signature, type_params);
        self.apply(signature.block, type_params, &args)
      }
    };
    let applied = |symbols: &mut Self, scope: usize| Signature {
      block: symbols.parameter_block(&signature, scope),
      type_params: None,
      ..signature.clone()
    };
    let is_final = !*skips || site.type_args.is_some();
    let known = applied(self, scope);
    let Some(_) = self.accepts_overload(site, &known, function, relation, skips)? else {
      return Some(None);
    };
    if is_final || *skips {
      return Some(Some(Selection { function, scope }));
    }
    // The callbacks tell more about the type arguments.
    let args = self.infer_arguments(site, &signature, type_params);
    let scope = self.apply(signature.block, type_params, &args);
    let known = applied(self, scope);
    let selection = self.accepts_overload(site, &known, function, relation, skips)?;
    Some(selection.map(|_| Selection { function, scope }))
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
    let lists = self.rest_list(signature);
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
        if expected.is_never() {
          // Only this argument tells something about the type parameter.
          break;
        }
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
        // A type parameter that takes the function itself does not ask for one.
        let address = match expr.unwrap_parens() {
          Expr::Arrow(arrow) => FunctionBody::Arrow(arrow).address(),
          Expr::Fn(function) => FunctionBody::Function(&function.function).address(),
          _ => 0,
        };
        let annotation = signature.params.get(index).and_then(|param| param.annotation);
        let is_free = annotation.is_some_and(|annotation| self.is_free_parameter(annotation));
        let expects_function = expected.members().iter().map(|ty| match ty.plain() {
          Type::Function(function) if is_free => {
            let body = self.inference.functions[*function].body;
            Some(body.is_none_or(|body| body.address() != address))
          }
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
        Some(Some(expected)) => {
          if let Argument::Expr(expr) = arg
            && site.is_overload
          {
            self.ask_places(site.block, expr, Some(&expected), &[], !skips);
          }
          self.accepts_argument(site.block, arg, &expected, relation, skips)
        }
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
      let mut open = vec![];
      let length = site.args.len().saturating_sub(count);
      for (index, arg) in site.args.iter().skip(count).enumerate() {
        parts.push(match arg {
          Argument::Element(ty) => Part::Element(Element::new(ElementKind::Required, ty.clone())),
          Argument::Expr(expr) if skips && is_context_sensitive(expr) => {
            // Its own type is not known yet, but whether it can be one of the list.
            let expected = self.expected_of_list(&lists, index, length)?;
            if site.is_overload {
              self.ask_places(site.block, expr, Some(&expected), &[], false);
            }
            open.push((index, *expr));
            Part::Element(Element::new(ElementKind::Required, None))
          }
          Argument::Expr(expr) => {
            let expected = self.context_of_list(&lists, index, length);
            if site.is_overload {
              self.ask_places(site.block, expr, expected.as_ref(), &[], !skips);
            }
            let ty = self.argument_value(site.block, expr, Some(expected.clone()));
            let ty = match (ty, expected) {
              // Next to any primitive type, a literal keeps its own type.
              (Some(ty), Some(expected)) if self.has_primitive_part(&expected)? => Some(ty.fix()),
              (ty, Some(_)) => ty.map(Type::widen),
              (ty, None) => ty.filter(|ty| !ty.is_unit()),
            };
            Part::Element(Element::new(ElementKind::Required, ty))
          }
          Argument::List(ty) => Part::Spread(ty.clone()?),
        });
      }
      let list = if open.is_empty() {
        let list = self.tuple(parts, false)?;
        if !self.is_related(relation, &list, &lists)? {
          return Some(false);
        }
        list
      } else {
        let results = lists
          .members()
          .iter()
          .map(|list| self.accepts_open_list(site.block, &parts, &open, list, length, relation));
        return match any(results.collect::<Vec<_>>()) {
          Some(true) if !is_known => None,
          result => result,
        };
      };
      // The list has the literals of the arguments.
      if let Type::Object(scope) = &list
        && !skips
        && let Some(shape) = self.inference.shapes.get_mut(scope)
      {
        shape.is_literal = true;
        match self.has_excess(&list, &lists, relation) {
          Some(true) => return Some(false),
          Some(false) => {}
          None => is_known = false,
        }
      }
    }
    is_known.then_some(true)
  }

  /// Whether the type parameters that can be a whole type do not have to be functions.
  pub(super) fn is_free_parameter(&mut self, annotation: &TsType) -> bool {
    match annotation {
      TsType::TsParenthesizedType(ty) => self.is_free_parameter(&ty.type_ann),
      TsType::TsTypeRef(TsTypeRef {
        type_name: TsEntityName::Ident(id),
        ..
      }) => {
        let constraint = self.constraint_or_unknown(&id.to_id());
        let signatures = constraint.and_then(|ty| match ty {
          Type::Unknown => Some(vec![]),
          ty => self.signatures_of(&ty, SignatureKind::Call),
        });
        signatures.is_some_and(|signatures| signatures.is_empty())
      }
      TsType::TsUnionOrIntersectionType(ty) => {
        let types = match ty {
          TsUnionOrIntersectionType::TsIntersectionType(ty) => &ty.types,
          TsUnionOrIntersectionType::TsUnionType(ty) => &ty.types,
        };
        types.iter().all(|ty| self.is_free_parameter(ty))
      }
      TsType::TsKeywordType(_) | TsType::TsLitType(_) | TsType::TsArrayType(_) => true,
      TsType::TsTypeLit(ty) => ty.members.is_empty(),
      _ => false,
    }
  }

  /// The type that one of several lists has for the argument at a position. The number of the arguments tells whether it is one
  /// at the end of the list.
  pub(super) fn expected_of_list(&mut self, lists: &Type, index: usize, length: usize) -> Option<Type> {
    let types = self.expected_types_of_list(lists, index, length)?;
    if types.is_empty() {
      return Some(Type::Unknown);
    }
    Type::union(types)
  }

  /// The same for the place of an argument, where `unknown` does not hide the types of the other lists.
  pub(super) fn context_of_list(&mut self, lists: &Type, index: usize, length: usize) -> Option<Type> {
    let mut types = self.expected_types_of_list(lists, index, length)?;
    let is_unknown = |ty: &Option<Type>| *ty == Some(Type::Unknown);
    if !types.iter().all(is_unknown) {
      types.retain(|ty| !is_unknown(ty));
    }
    if types.is_empty() {
      return Some(Type::Unknown);
    }
    Type::union(types)
  }

  fn expected_types_of_list(&mut self, lists: &Type, index: usize, length: usize) -> Option<Vec<Option<Type>>> {
    let mut types = vec![];
    for list in lists.members() {
      let elements = match list.plain() {
        Type::Object(scope) if self.inference.shapes.get(scope).is_some_and(Shape::is_list) => {
          self.list_elements(*scope)?
        }
        _ => {
          types.push(self.expected_element(list, Some(index)));
          continue;
        }
      };
      let rest = elements.iter().position(|element| element.kind == ElementKind::Rest);
      if lists.members().len() > 1 {
        // For several lists, TypeScript does not look at the end of any of them. An argument after the known positions can
        // be each of the other elements.
        let position = rest.unwrap_or(elements.len());
        let places = if index < position {
          index..index + 1
        } else {
          rest.unwrap_or(0)..elements.len()
        };
        for element in &elements[places] {
          types.push(element.ty.clone());
          if element.kind == ElementKind::Optional {
            types.push(Some(Type::fixed(Literal::Undefined)));
          }
        }
        continue;
      }
      let Some(start) = rest else {
        types.extend(elements.get(index).map(|element| element.ty.clone()));
        continue;
      };
      let end = elements.len() - start - 1;
      let left = length.saturating_sub(index);
      let position = if index < start {
        index
      } else if left <= end {
        elements.len() - left
      } else {
        start
      };
      types.push(elements[position].ty.clone());
    }
    Some(types)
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
    if let (Type::Parameter(_), Type::Literal(..)) = (&expected, &receiver) {
      // This is a type parameter of another function, which can stand for any type.
      return Some(false);
    }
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
    if self.has_readonly_part(&value, expected) {
      self.mark_elements(&value);
    }
    // Before the callbacks have their types, TypeScript does not look for other properties.
    if skips || !matches!(arg, Argument::Expr(_)) {
      return Some(true);
    }
    self
      .has_excess(&value, expected, relation)
      .map(|has_excess| !has_excess)
  }

  /// Whether a type for an array is an intersection with a list of functions that is `readonly`. TypeScript then compares all
  /// members of the array with the ones of the type, whose methods have other types.
  fn has_readonly_part(&mut self, value: &Type, ty: &Type) -> bool {
    if !value.members().iter().any(|ty| self.is_mutable_list(ty)) {
      return false;
    }
    let mut parts = vec![];
    for ty in ty.members() {
      if let Type::Object(scope) = ty
        && self.is_intersection(*scope)
      {
        parts.extend(self.parts(*scope));
      }
    }
    parts.into_iter().any(|scope| {
      let shape = self.inference.shapes.get(&scope);
      if !shape.is_some_and(|shape| shape.is_list() && shape.is_readonly) {
        return false;
      }
      let elements = self.list_elements(scope).unwrap_or_default();
      let is_known = |ty: &Type| !ty.is_any() && !matches!(ty, Type::NonPrimitive | Type::Unknown);
      elements
        .iter()
        .filter_map(|element| element.ty.as_ref())
        .any(|ty| match ty {
          Type::Object(scope) => !self.is_empty_object(*scope),
          ty => is_known(ty),
        })
    })
  }

  /// TypeScript asks the place of a function only once what it says about the result, in the first overload that looks at the
  /// argument. If this one does not expect a function, no later one tells anything. Without any overload that needs the
  /// result, the selected one does. The type parameters can already have arguments. The first time, TypeScript skips the
  /// functions that need the types of their parameters.
  pub(super) fn ask_places(
    &mut self,
    block: usize,
    expr: &'a Expr,
    expected: Option<&Type>,
    args: &[(Id, Option<Type>)],
    is_complete: bool,
  ) {
    let known = match expr.unwrap_parens() {
      Expr::Array(_) | Expr::Object(_) => expected.and_then(|ty| known_place(ty, args)),
      _ => None,
    };
    let expected = known.as_ref().or(expected);
    let expected = expected.map(|ty| self.without_barrier(ty.clone()));
    let expected = expected.as_ref();
    let body = match expr.unwrap_parens() {
      Expr::Array(array) => {
        for (index, element) in array.elems.iter().enumerate() {
          let Some(ExprOrSpread { spread: None, expr }) = element else {
            return;
          };
          let expected = expected.and_then(|ty| self.expected_element(ty, Some(index)));
          self.ask_places(block, expr, expected.as_ref(), args, is_complete);
        }
        return;
      }
      Expr::Arrow(arrow) if arrow.type_params.is_none() && (is_complete || !is_sensitive_arrow(arrow)) => {
        FunctionBody::Arrow(arrow)
      }
      Expr::Fn(function)
        if function.function.type_params.is_none() && (is_complete || !is_sensitive_function(&function.function)) =>
      {
        FunctionBody::Function(&function.function)
      }
      Expr::Object(object) => {
        for prop in &object.props {
          if let PropOrSpread::Prop(prop) = prop
            && let Prop::KeyValue(pair) = &**prop
            && let Names::Known(name) = self.object_key(block, &pair.key)
          {
            let expected = expected.and_then(|ty| self.expected_member(ty, &name));
            self.ask_places(block, &pair.value, expected.as_ref(), args, is_complete);
          }
        }
        return;
      }
      _ => return,
    };
    let address = body.address();
    if body.return_type().is_some() || self.inference.compared_functions.contains_key(&address) {
      return;
    }
    let mut signatures: Vec<(Option<usize>, Signature)> = vec![];
    for ty in expected.map_or(&[][..], Type::members) {
      let ty = match ty.as_parameter() {
        Some(id) => match args.iter().find(|(name, _)| name == id) {
          Some((_, Some(ty))) => ty.clone(),
          Some((_, None)) => return,
          None => continue,
        },
        None => ty.clone(),
      };
      if ty.is_any() || ty == Type::Unknown {
        continue;
      }
      let Some(functions) = self.signatures_of(&ty, SignatureKind::Call) else {
        return self.inference.leave_result(address);
      };
      match functions.as_slice() {
        [] => {}
        [function] => signatures.push((Some(*function), self.inference.functions[*function].clone())),
        // TypeScript makes one signature of all of them.
        functions => match self.combined_signature(functions, body) {
          Some(signature) => signatures.push((None, signature)),
          None => {
            signatures.clear();
            break;
          }
        },
      }
    }
    let is_own = |symbols: &Self, function: &usize| {
      let body = symbols.inference.functions[*function].body;
      body.is_some_and(|body| body.address() == address)
    };
    if signatures
      .iter()
      .any(|(function, _)| function.is_some_and(|function| is_own(self, &function)))
    {
      // The type argument is this function, so that nothing needs the result.
      return;
    }
    if signatures.is_empty() {
      self.inference.asked_functions.insert(address);
      return;
    }
    let Some(signatures) = self.shared_context(signatures, body) else {
      return self.inference.leave_result(address);
    };
    if signatures.is_empty() {
      // The place says nothing about the result, but something needs it now.
      return self.inference.decide_result(address, None);
    }
    let mut results = vec![];
    for (function, signature) in signatures {
      let Some(function) = function else {
        results.push(signature.result.flatten());
        continue;
      };
      self.mark_compared_function(function, None);
      let Some(ty) = self.return_type(function) else {
        return self.inference.leave_result(address);
      };
      results.push(Some(ty));
    }
    let Some(result) = Type::union(results) else {
      return self.inference.leave_result(address);
    };
    let is_asked = self.inference.asked_functions.contains(&address);
    let is_open = is_asked || result.is_any() || result == Type::Unknown || result.is_undefined();
    let result = (!is_open).then_some(result);
    self.inference.decide_result(address, result.clone());
    self.ask_returned_functions(block, body, result.as_ref(), args);
  }

  /// A function that needs its result now looks at the places of the functions that it returns.
  pub(super) fn ask_returned_functions(
    &mut self,
    block: usize,
    body: FunctionBody<'a>,
    result: Option<&Type>,
    args: &[(Id, Option<Type>)],
  ) {
    if body.is_async() || body.is_generator() {
      return;
    }
    self.read_function(block, body);
    let flow = self.flow.functions.get(&body.address());
    let returns = flow.map(|flow| flow.returns.clone()).unwrap_or_default();
    let mut has_call = false;
    for value in returns {
      has_call |=
        matches!(value.unwrap_parens(), Expr::Call(call) if call.args.iter().any(|arg| has_result(&arg.expr)));
      if has_result(value) {
        self.ask_places(block, value, result, args, true);
      }
    }
    if has_call && body.params().iter().all(|pat| pattern_annotation(pat).is_some()) {
      // The functions in the arguments of such a call look at their places now, too.
      let function = self.inference.add_function(block, body);
      self.return_type(function);
    }
  }

  /// Whether a list accepts some arguments. The functions at some of the positions have no type yet.
  fn accepts_open_list(
    &mut self,
    block: usize,
    parts: &[Part],
    open: &[(usize, &'a Expr)],
    list: &Type,
    length: usize,
    relation: Relation,
  ) -> Option<bool> {
    let mut parts = parts.to_vec();
    for (index, expr) in open {
      let expected = self.expected_of_list(list, *index, length)?;
      let mut accepted = vec![];
      for ty in expected.members() {
        if self.accepts_open(block, expr, ty, relation)? {
          accepted.push(Some(ty.clone()));
        }
      }
      if accepted.is_empty() {
        return Some(false);
      }
      parts[*index] = Part::Element(Element::new(ElementKind::Required, Type::union(accepted)));
    }
    let arguments = self.tuple(parts, false)?;
    self.is_related(relation, &arguments, list)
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

  fn has_literal_parameter(&self, signature: &Signature) -> bool {
    let mut params = signature.params.iter();
    if signature.is_matched || signature.parts.is_empty() {
      return params.any(|param| param.annotation.is_some_and(is_literal_annotation));
    }
    let mut parts = signature.parts.iter();
    parts.any(|part| self.has_literal_parameter(&self.inference.functions[*part]))
  }

  /// The order in which TypeScript tries the overloads. The ones of the last declaration of an interface come first, and
  /// before them the ones with a literal type for a parameter.
  pub(super) fn sorted_overloads(&self, functions: &[usize]) -> Vec<usize> {
    let mut sorted = Vec::with_capacity(functions.len());
    let mut last: Option<&SignatureOrigin> = None;
    // The number of overloads with literal types, and the first position for the other ones of the current interface.
    let (mut literals, mut start) = (0, 0);
    let mut position = 0;
    for function in functions {
      let signature = &self.inference.functions[*function];
      let declaration = &signature.declaration;
      position = match last {
        Some(last) if last.list == declaration.list => position + 1,
        Some(last) if !last.is_merged_with(declaration) => {
          start = sorted.len();
          start
        }
        _ => start,
      };
      last = Some(declaration);
      if self.has_literal_parameter(signature) {
        sorted.insert(literals, *function);
        literals += 1;
        start += 1;
      } else {
        sorted.insert(position, *function);
      }
    }
    sorted
  }
}

/// The type of a place whose type parameters have these arguments. The other ones stay.
fn known_place(ty: &Type, args: &[(Id, Option<Type>)]) -> Option<Type> {
  let members = ty.members().iter().map(|ty| {
    let known = ty
      .as_parameter()
      .and_then(|id| args.iter().find(|(name, _)| name == id));
    known.map_or(Some(ty.clone()), |(_, ty)| ty.clone())
  });
  Type::union(members)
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
pub(crate) fn skip_assertions(mut expr: &Expr) -> &Expr {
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
    Expr::Arrow(arrow) => is_sensitive_arrow(arrow),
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

pub(super) fn is_sensitive_arrow(arrow: &ArrowExpr) -> bool {
  arrow.type_params.is_none()
    && (arrow.params.iter().any(|pat| pattern_annotation(pat).is_none())
      || arrow.return_type.is_none()
        && match &*arrow.body {
          ArrowFunctionBody::Expr(expr) => is_context_sensitive(expr),
          ArrowFunctionBody::FunctionBody(body) => has_sensitive_return(&body.stmts),
        })
}

/// The same for a function with a `this` of its own, whose type also depends on the place without a parameter for it.
pub(super) fn is_sensitive_function(function: &Function) -> bool {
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
