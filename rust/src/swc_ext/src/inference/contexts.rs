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

//! What the place of a value says about its type. TypeScript reads an array literal as a tuple if the place is for one, and
//! a pattern that takes a value apart is such a place.

use std::rc::Rc;

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::calls::{called_function, ordered_functions};
use super::declarations::{
  Field, FunctionBody, Kind, Names, Parameter, Property, Shape, Signature, pattern_annotation,
};
use super::flow::address;
use super::indexes::Indexes;
use super::lists::Tail;
use super::overloads::{Argument, CallSite, Skipped};
use super::signatures::SignatureKind;
use super::substitution::WaitingValue;
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// A call with its arguments.
#[derive(Clone, Copy)]
pub(crate) struct Call<'a> {
  pub args: &'a [ExprOrSpread],
  pub callee: &'a Expr,
  pub is_new: bool,
  pub type_args: Option<&'a TsTypeParamInstantiation>,
}

impl<'a> Call<'a> {
  /// The parts of a call of a function, also after `?.`.
  pub fn of(expr: &'a Expr) -> Option<Self> {
    let (args, callee, type_args) = match expr {
      Expr::Call(CallExpr {
        args,
        callee: Callee::Expr(callee),
        type_args,
        ..
      }) => (args, callee, type_args),
      Expr::OptChain(chain) => match &*chain.base {
        OptChainBase::Call(call) => (&call.args, &call.callee, &call.type_args),
        OptChainBase::Member(_) => return None,
      },
      _ => return None,
    };
    Some(Self {
      args,
      callee,
      is_new: false,
      type_args: type_args.as_deref(),
    })
  }
}

/// Where a value goes. The type of this place tells what a generator expects as the result of `yield`.
pub(crate) enum Destination<'a> {
  /// A variable or an assertion with a type.
  Annotation(&'a TsType),
  /// The argument with this index.
  Argument(Call<'a>, usize),
  Assigned(&'a AssignTarget),
  /// `await` for the value of another place.
  Awaited(Rc<Destination<'a>>),
  /// An element of an array literal.
  Element(Rc<Destination<'a>>, usize),
  /// The second operand of `a || b`, which gets the type of the first one.
  Operand(&'a Expr),
  /// A declaration without a type that takes the value apart.
  Pattern(&'a Pat),
  /// A property of an object literal.
  Property(Rc<Destination<'a>>, &'a PropName),
  /// The result of a function.
  Returned(FunctionBody<'a>),
  /// A place whose type nothing reads.
  Unknown,
}

/// What the place of a function says about its result.
pub(super) enum ResultContext {
  None,
  /// The function decides about a type parameter itself, e.g. in `memo(() => "a")`. TypeScript then keeps a literal.
  Own,
  Type(Option<Type>),
}

/// The place of a function.
struct FunctionPlace {
  /// Whether it is in the result of a function for a place such as `T | (() => T)`, which TypeScript reads in two ways.
  is_ambiguous: bool,
  /// Whether it belongs to the value of a type parameter, so that the function tells the type.
  is_own: bool,
  ty: Option<Type>,
}

/// Whether the argument of a global function is a callback that gets the values, like the ones of the methods of arrays.
pub(super) fn is_callback(name: &str, index: usize) -> bool {
  name == "Array.from" && index == 1
}

/// The names of the values in an object literal, as far as the code has them.
fn literal_names(object: &ObjectLit) -> Vec<Atom> {
  let names = object.props.iter().filter_map(|prop| match prop {
    PropOrSpread::Prop(prop) => match &**prop {
      Prop::KeyValue(KeyValueProp {
        key: PropName::Ident(name),
        ..
      })
      | Prop::Method(MethodProp {
        key: PropName::Ident(name),
        ..
      }) => Some(name.sym.clone()),
      _ => None,
    },
    PropOrSpread::Spread(_) => None,
  });
  names.collect()
}

/// The parameters of a function.
fn params_of(function: &Expr) -> Option<Vec<&Pat>> {
  match function.unwrap_parens() {
    Expr::Arrow(arrow) => Some(arrow.params.iter().collect()),
    Expr::Fn(function) => Some(function.function.params.iter().map(|param| &param.pat).collect()),
    _ => None,
  }
}

/// The number of the first parameters of a function that a call needs. TypeScript only looks at functions with at least as
/// many parameters in the same place.
fn required_parameters(params: &[&Pat]) -> usize {
  let is_required = |pat: &&&Pat| match pat {
    Pat::Assign(_) | Pat::Rest(_) => false,
    Pat::Ident(id) => !id.optional,
    _ => true,
  };
  params.iter().take_while(is_required).count()
}

/// Whether two values have functions in the same place.
fn has_same_place(value: &Expr, other: &Expr) -> bool {
  if let (Some(own), Some(others)) = (params_of(value), params_of(other)) {
    return others.len() >= required_parameters(&own) || others.last().is_some_and(|pat| pat.is_rest());
  }
  match (value.unwrap_parens(), other.unwrap_parens()) {
    (Expr::Array(_), Expr::Array(_)) => true,
    (Expr::Object(value), Expr::Object(other)) => {
      let names = literal_names(other);
      literal_names(value).iter().any(|name| names.contains(name))
    }
    _ => false,
  }
}

/// How a call gives types to the parameters of its arguments.
#[derive(Clone, Copy, PartialEq)]
enum TypeArguments {
  /// The other arguments tell them to a function with this address.
  Inferred(usize),
  /// They stand for themselves.
  Own,
}

/// Whether a place belongs to the argument of a call.
fn has_call(destination: &Destination) -> bool {
  match destination {
    Destination::Argument(..) => true,
    Destination::Element(outer, _) | Destination::Property(outer, _) => has_call(outer),
    _ => false,
  }
}

/// Whether an argument belongs to a parameter without a type in `((v) => v)(1)`, which gets the type of the argument.
fn takes_anything(call: &Call, index: usize) -> bool {
  let params = called_function(call.callee)
    .map(|body| body.params())
    .unwrap_or_default();
  params
    .get(index)
    .is_some_and(|param| !param.is_rest() && pattern_annotation(param).is_none())
}

/// Whether a pattern has a default value, also for one of its parts.
fn has_defaults(pat: &Pat) -> bool {
  match pat {
    Pat::Array(array) => array.elems.iter().flatten().any(has_defaults),
    Pat::Assign(_) => true,
    Pat::Object(object) => object.props.iter().any(|prop| match prop {
      ObjectPatProp::Assign(assign) => assign.value.is_some(),
      ObjectPatProp::KeyValue(pair) => has_defaults(&pair.value),
      ObjectPatProp::Rest(rest) => has_defaults(&rest.arg),
    }),
    Pat::Rest(rest) => has_defaults(&rest.arg),
    Pat::Expr(_) | Pat::Ident(_) | Pat::Invalid(_) => false,
  }
}

impl<'a> Symbols<'a> {
  /// The type that a pattern asks of its value. A name accepts any value, and a target of an assignment one of its type.
  pub(super) fn pattern_type(&mut self, block: usize, pat: &'a Pat, is_assignment: bool) -> Option<Type> {
    match pat {
      Pat::Array(array) => self.array_pattern_type(block, array, is_assignment),
      // A nested binding still supplies its member contexts when its own fallback omits them.
      Pat::Assign(assign) if !is_assignment && matches!(&*assign.left, Pat::Array(_) | Pat::Object(_)) => {
        self.default_parameter_type(block, &assign.left, &assign.right)
      }
      Pat::Assign(assign) => {
        let expected = self.pattern_type(block, &assign.left, is_assignment);
        self.initializer(block, &assign.right, Some(expected)).map(Type::widen)
      }
      Pat::Expr(expr) if is_assignment => match expr.unwrap_parens() {
        Expr::Ident(id) => self.target_type(block, id),
        _ => Some(Type::Any),
      },
      Pat::Ident(id) if is_assignment => self.target_type(block, id),
      Pat::Object(object) => self.object_pattern_type(block, object, is_assignment),
      _ => Some(Type::Any),
    }
  }

  /// The type that a place asks of its value. The outer option is none if it asks for nothing, and the inner one if that is
  /// not known.
  pub(super) fn destination_type(&mut self, block: usize, destination: &Destination<'a>) -> Option<Option<Type>> {
    match destination {
      Destination::Annotation(annotation) => Some(self.type_of(block, annotation)),
      Destination::Argument(call, index) if takes_anything(call, *index) => None,
      Destination::Argument(call, index) => {
        let ty = self.argument_type(block, *call, *index, TypeArguments::Own);
        Some(ty.filter(|ty| !has_parameter(ty)))
      }
      Destination::Assigned(target) => match target {
        AssignTarget::Simple(SimpleAssignTarget::Member(member)) => {
          let object = self.expression_type(block, &member.obj);
          Some(object.and_then(|object| self.target_member(block, &object, &member.prop)))
        }
        target => self.assigned_context(block, target).or(Some(None)),
      },
      Destination::Awaited(place) => {
        let ty = self.destination_type(block, place)?;
        // The awaited type of a type parameter has no members.
        if ty.is_none() && self.function_place(block, place).is_some_and(|place| place.is_own) {
          return None;
        }
        let ty = ty.and_then(|ty| self.awaited_type(&ty));
        let promise = self.library_type(&"PromiseLike".into(), std::slice::from_ref(&ty));
        Some(Type::union([ty, promise]))
      }
      Destination::Element(place, index) => {
        let ty = self.destination_type(block, place)?;
        self.part_of_destination(ty, |symbols, ty| symbols.element_of_destination(ty, *index))
      }
      Destination::Operand(operand) => Some(self.expression_type(block, operand)),
      // The default values of a pattern change what it asks for.
      Destination::Pattern(pat) => Some(self.pattern_type(block, pat, false).filter(|_| !has_defaults(pat))),
      Destination::Property(place, key) => {
        let ty = self.destination_type(block, place)?;
        let Names::Known(name) = self.object_key(block, key) else {
          return Some(None);
        };
        self.part_of_destination(ty, |symbols, ty| symbols.property_of_destination(ty, &name))
      }
      Destination::Returned(body) if let Some((block, place)) = self.called_place(*body) => {
        self.destination_type(block, &place)
      }
      Destination::Returned(body) => match self.placed_result(block, *body) {
        ResultContext::None | ResultContext::Own => None,
        ResultContext::Type(ty) => Some(ty),
      },
      Destination::Unknown => Some(None),
    }
  }

  fn element_of_destination(&mut self, ty: &Type, index: usize) -> Option<Option<Type>> {
    // Not every type with elements is iterable, e.g. `ArrayLike<T>`.
    let property = match self.object_of(ty) {
      Some(scope) => self.find_property(scope, &index.to_string().into()),
      None => Property::Missing,
    };
    match property {
      Property::Known(ty) => Some(Some(ty)),
      Property::Missing => {
        // A list has no other elements.
        let is_list = |scope| self.inference.shapes.get(scope).is_some_and(Shape::is_list);
        if matches!(ty.plain(), Type::Object(scope) if is_list(scope)) {
          return None;
        }
        self.iteration(ty, false).map(|iteration| iteration.yielded)
      }
      Property::Unknown => Some(None),
    }
  }

  fn property_of_destination(&mut self, ty: &Type, name: &Atom) -> Option<Option<Type>> {
    let scope = self.object_of(ty)?;
    match self.find_property(scope, name) {
      Property::Known(ty) => Some(Some(ty)),
      Property::Missing => None,
      Property::Unknown => Some(None),
    }
  }

  /// The place of a function, in which the type parameters of a call stand for themselves. The members of a value for a type
  /// parameter have the types of its constraint.
  fn function_place(&mut self, block: usize, destination: &Destination<'a>) -> Option<FunctionPlace> {
    let place = |symbols: &mut Self, ty: Option<Type>, is_own: bool| {
      let members = ty.as_ref().map_or(&[][..], Type::members);
      let is_parameter = |ty: &Type| match symbols.waited_value(ty) {
        // No function is a promise, so that this is the function itself, too.
        Some(WaitingValue::Awaited(ty)) => ty.as_parameter().is_some(),
        _ => ty.as_parameter().is_some() || matches!(ty, Type::Spread(_)),
      };
      let is_own = is_own || members.iter().any(is_parameter);
      let ty = ty.and_then(|ty| symbols.possible_types(&ty));
      FunctionPlace {
        is_ambiguous: false,
        is_own,
        ty,
      }
    };
    let (outer, ty) = match destination {
      // The parameter gets the type of the function itself.
      Destination::Argument(call, index) if takes_anything(call, *index) => (true, None),
      Destination::Argument(call, index) => {
        let callee = self.expression_type(block, call.callee).map(|ty| ty.without_nullish());
        let ty = match callee {
          // These methods do not limit the results of their callbacks to literal types.
          Some(Type::Method(..)) => Some(Type::Unknown),
          Some(Type::Global(name)) if is_callback(&name, *index) => Some(Type::Unknown),
          _ => self.argument_type(block, *call, *index, TypeArguments::Own),
        };
        return Some(place(self, ty, false));
      }
      Destination::Awaited(outer) if self.function_place(block, outer)?.is_own => (true, None),
      Destination::Element(outer, index) => {
        let outer = self.function_place(block, outer)?;
        let ty = self.part_of_destination(outer.ty, |symbols, ty| symbols.element_of_destination(ty, *index));
        (outer.is_own, ty)
      }
      Destination::Property(outer, key) => {
        let outer = self.function_place(block, outer)?;
        let ty = match self.object_key(block, key) {
          Names::Known(name) => {
            self.part_of_destination(outer.ty, |symbols, ty| symbols.property_of_destination(ty, &name))
          }
          _ => Some(None),
        };
        (outer.is_own, ty)
      }
      Destination::Returned(body) if let Some((block, place)) = self.called_place(*body) => {
        return self.function_place(block, &place);
      }
      Destination::Returned(body) => match self.placed_result(block, *body) {
        ResultContext::None if self.passes_result(*body) => (true, None),
        ResultContext::None => return None,
        ResultContext::Own => (true, None),
        ResultContext::Type(ty) => {
          let outer = self.flow.function_places.get(&body.address()).cloned();
          let outer = outer.and_then(|(block, outer)| match &*outer {
            Destination::Argument(call, index) => self.argument_type(block, *call, *index, TypeArguments::Own),
            _ => None,
          });
          let members = outer.as_ref().map_or(&[][..], Type::members);
          let is_ambiguous = members.iter().any(|ty| ty.as_parameter().is_some()) && members.len() > 1;
          return Some(FunctionPlace {
            is_ambiguous,
            ..place(self, ty, false)
          });
        }
      },
      destination => (false, self.destination_type(block, destination)),
    };
    match ty {
      Some(ty) => Some(place(self, ty, outer)),
      None if outer => Some(place(self, Some(Type::Unknown), true)),
      None => None,
    }
  }

  /// The place of what a function returns that a call makes at once. An annotation is a place of its own.
  fn called_place(&self, body: FunctionBody<'a>) -> Option<(usize, Rc<Destination<'a>>)> {
    if body.return_type().is_some() || body.is_generator() {
      return None;
    }
    let (block, place) = self.flow.called_places.get(&body.address())?.clone();
    let place = if body.is_async() {
      Destination::Awaited(place).into()
    } else {
      place
    };
    Some((block, place))
  }

  /// Whether a function of the library returns the values of a callback, e.g. `map()`.
  fn passes_result(&mut self, body: FunctionBody<'a>) -> bool {
    let Some((block, place)) = self.flow.function_places.get(&body.address()).cloned() else {
      return false;
    };
    let Destination::Argument(call, index) = &*place else {
      return false;
    };
    match self.expression_type(block, call.callee).map(|ty| ty.without_nullish()) {
      Some(Type::Global(name)) => is_callback(&name, *index),
      Some(Type::Method(_, name)) => matches!(&*name, "flatMap" | "map"),
      _ => false,
    }
  }

  /// The type of a function that gets the types of its parameters from its place.
  pub(super) fn function_context(
    &mut self,
    block: usize,
    destination: &Destination<'a>,
    function: usize,
  ) -> Option<Type> {
    match destination {
      Destination::Argument(call, index) => self.argument_type(block, *call, *index, TypeArguments::Inferred(function)),
      Destination::Element(outer, index) if has_call(outer) => {
        let ty = self.function_context(block, outer, function);
        self.part_of_destination(ty, |symbols, ty| symbols.element_of_destination(ty, *index))?
      }
      Destination::Property(outer, key) if has_call(outer) => {
        let ty = self.function_context(block, outer, function);
        let Names::Known(name) = self.object_key(block, key) else {
          return None;
        };
        self.part_of_destination(ty, |symbols, ty| symbols.property_of_destination(ty, &name))?
      }
      destination => self.function_place(block, destination)?.ty,
    }
  }

  /// What the place of a function says about the values that it returns. TypeScript only looks at it once, when something needs
  /// the result.
  pub(super) fn contextual_result(&mut self, block: usize, body: FunctionBody<'a>) -> ResultContext {
    let context = self.contextual_type(block, body);
    self.awaited_context(body, context)
  }

  /// The same for a function that a call makes at once, where the place of the call asks for a value.
  pub(super) fn called_context(&mut self, body: FunctionBody<'a>, expected: Option<Type>) -> ResultContext {
    self.awaited_context(body, ResultContext::Type(expected))
  }

  /// The same for the functions in such a value, which have their own time for a look at the place.
  fn placed_result(&mut self, block: usize, body: FunctionBody<'a>) -> ResultContext {
    let context = self.placed_type(block, body);
    self.awaited_context(body, context)
  }

  fn awaited_context(&mut self, body: FunctionBody<'a>, context: ResultContext) -> ResultContext {
    let ty = match context {
      ResultContext::Type(Some(ty)) => ty,
      context => return context,
    };
    if body.is_generator() {
      let result = self.iteration(&ty, body.is_async());
      return ResultContext::Type(result.and_then(|iteration| iteration.returned));
    }
    if !body.is_async() {
      return ResultContext::Type(Some(ty));
    }
    // An async function can return the value or a promise for it.
    let Some(mut awaited) = self.awaited_result(&ty) else {
      return ResultContext::Type(None);
    };
    // Only a place for a promise keeps the literal types of its value.
    if ty.is_same(&awaited) {
      awaited = awaited.base();
    }
    let promise = self.library_type(&"PromiseLike".into(), &[Some(awaited.clone())]);
    ResultContext::Type(Type::union([Some(awaited), promise]))
  }

  /// What the place of a generator says about the values that it yields.
  pub(super) fn contextual_yield(&mut self, block: usize, body: FunctionBody<'a>) -> ResultContext {
    match self.contextual_type(block, body) {
      ResultContext::Type(Some(ty)) => {
        let iteration = self.iteration(&ty, body.is_async());
        ResultContext::Type(iteration.and_then(|iteration| iteration.yielded))
      }
      context => context,
    }
  }

  /// The result of a function that its declaration or its place asks for.
  fn contextual_type(&mut self, block: usize, body: FunctionBody<'a>) -> ResultContext {
    if body.return_type().is_none()
      && let Some(result) = self.inference.compared_functions.get(&body.address())
    {
      let is_unclear = self.inference.unclear_functions.contains(&body.address());
      return match result.clone() {
        None if !is_unclear => ResultContext::None,
        ty => ResultContext::Type(ty),
      };
    }
    self.placed_type(block, body)
  }

  fn placed_type(&mut self, block: usize, body: FunctionBody<'a>) -> ResultContext {
    if let Some(annotation) = body.return_type() {
      return match self.type_of(block, annotation) {
        Some(ty) if ty.is_any() || ty == Type::Unknown => ResultContext::None,
        ty => ResultContext::Type(ty),
      };
    }
    let Some((block, place)) = self.flow.function_places.get(&body.address()).cloned() else {
      return ResultContext::None;
    };
    let Some(place) = self.function_place(block, &place) else {
      return ResultContext::None;
    };
    // The literal of a function for a type parameter stays, but not the one in a promise or a generator.
    if place.is_ambiguous {
      return ResultContext::Type(None);
    }
    let own = if place.is_own && !body.is_async() && !body.is_generator() {
      ResultContext::Own
    } else {
      ResultContext::None
    };
    let ty = match place.ty {
      Some(ty) => ty.without_nullish(),
      None if place.is_own => return own,
      None => return ResultContext::Type(None),
    };
    if ty.is_any() || ty == Type::Unknown {
      return own;
    }
    let Some(signatures) = self.contextual_signatures(&ty, Some(body)) else {
      return ResultContext::Type(None);
    };
    let mut results = vec![];
    for (function, signature) in signatures {
      let Some(function) = function else {
        results.push(signature.result.flatten());
        continue;
      };
      if signature.type_params.is_some() {
        return ResultContext::Type(None);
      }
      results.push(match signature.annotation {
        Some(annotation) if annotation.is_ts_type_predicate() => Some(Type::boolean()),
        // A key keeps its literal type.
        Some(annotation) if super::arguments::has_key_type(annotation) => Some(Type::string("")),
        _ => self.return_type(function),
      });
    }
    if results.is_empty() {
      return own;
    }
    let Some(ty) = Type::union(results) else {
      return ResultContext::Type(None);
    };
    if ty.is_undefined() {
      return ResultContext::None;
    }
    ResultContext::Type(Some(ty))
  }

  /// The signatures that a place has for a function, one for each member of its type. The members without a signature do not
  /// count, and there is none if TypeScript finds different parameters. A combined signature has no function.
  pub(super) fn contextual_signatures(
    &mut self,
    ty: &Type,
    body: Option<FunctionBody<'a>>,
  ) -> Option<Vec<(Option<usize>, Signature<'a>)>> {
    let mut signatures: Vec<(Option<usize>, Signature)> = vec![];
    for ty in ty.members() {
      let functions = self.signatures_of(ty, SignatureKind::Call)?;
      signatures.push(match functions.as_slice() {
        [] => continue,
        [function] => (Some(*function), self.inference.functions[*function].clone()),
        functions => (None, self.combined_context(functions, body?)?),
      });
    }
    if ty.members().len() == 1 {
      return Some(signatures);
    }
    self.shared_context(signatures, body?)
  }

  /// The signatures of the members of a union that say something about a function. TypeScript ignores the ones with fewer
  /// parameters, and all of them if the parameters of the other ones are not the same.
  pub(super) fn shared_context(
    &mut self,
    signatures: Vec<(Option<usize>, Signature<'a>)>,
    body: FunctionBody<'a>,
  ) -> Option<Vec<(Option<usize>, Signature<'a>)>> {
    let mut shared: Vec<(Option<usize>, Signature)> = vec![];
    for (function, signature) in signatures {
      if function.is_some() && self.has_fewer_parameters(&signature, body)? {
        continue;
      }
      if let Some((_, first)) = shared.first()
        && !self.has_same_parameters(&first.clone(), &signature)?
      {
        return Some(vec![]);
      }
      shared.push((function, signature));
    }
    Some(shared)
  }

  /// Whether a function has more parameters than a signature. TypeScript does not use the signature for it then.
  fn has_fewer_parameters(&mut self, signature: &Signature<'a>, body: FunctionBody<'a>) -> Option<bool> {
    let is_required = |pat: &&'a Pat| !pat.is_rest() && !Parameter::new(pat).is_optional;
    let count = body.params().into_iter().take_while(is_required).count();
    let params = self.arguments(signature)?;
    Some(params.rest.is_none() && params.count() < count)
  }

  fn has_same_parameters(&mut self, first: &Signature<'a>, second: &Signature<'a>) -> Option<bool> {
    let is_generic = [first, second].map(|signature| signature.type_params.is_some());
    let (first, second) = (self.arguments(first)?, self.arguments(second)?);
    if first.count() != second.count()
      || first.required() != second.required()
      || first.rest.is_some() != second.rest.is_some()
      || is_generic[0] != is_generic[1]
    {
      return Some(false);
    }
    if is_generic[0] {
      return None;
    }
    let mut pairs = vec![];
    for index in 0..first.count() {
      pairs.push((first.at(index)??, second.at(index)??));
    }
    if let (Some(first), Some(second)) = (first.rest, second.rest) {
      pairs.push((first?, second?));
    }
    for (first, second) in pairs {
      if !self.is_identical(&first, &second)? {
        return Some(false);
      }
    }
    Some(true)
  }

  /// The same as `combined_signature`, but with an unknown type for a parameter that is not known. The results are still known.
  fn combined_context(&mut self, functions: &[usize], body: FunctionBody<'a>) -> Option<Signature<'a>> {
    self.combined_parameters(functions, body, Some(Type::deferred(None, None)))
  }

  /// The signature that TypeScript makes of several ones for a function without parameter types. A parameter can be any of the
  /// ones at its position, and the result belongs to all of them.
  pub(super) fn combined_signature(&mut self, functions: &[usize], body: FunctionBody<'a>) -> Option<Signature<'a>> {
    self.combined_parameters(functions, body, None)
  }

  fn combined_parameters(
    &mut self,
    functions: &[usize],
    body: FunctionBody<'a>,
    unknown: Option<Type>,
  ) -> Option<Signature<'a>> {
    let is_required = |pat: &&'a Pat| !pat.is_rest() && !Parameter::new(pat).is_optional;
    let count = body.params().into_iter().take_while(is_required).count();
    let mut signatures = vec![];
    for function in functions {
      let signature = self.inference.functions[*function].clone();
      let params = self.arguments(&signature)?;
      // One with fewer parameters does not count.
      if params.rest.is_some() || params.count() >= count {
        signatures.push((*function, signature, params));
      }
    }
    if let [(_, signature, _)] = signatures.as_slice() {
      return Some(signature.clone());
    }
    let longest = signatures.iter().map(|(_, _, params)| params.count()).max()?;
    if signatures
      .iter()
      .any(|(_, signature, params)| signature.type_params.is_some() || params.rest.is_some())
    {
      return None;
    }
    let mut params = vec![];
    for index in 0..longest {
      let types = signatures
        .iter()
        .map(|(_, _, params)| params.at(index).unwrap_or(Some(Type::Unknown)));
      let ty = Type::union(types.collect::<Vec<_>>()).or_else(|| unknown.clone())?;
      let is_optional = signatures.iter().all(|(_, _, params)| index >= params.required());
      params.push(Parameter::with_type(ty, is_optional));
    }
    let results: Vec<_> = signatures
      .iter()
      .map(|(function, ..)| self.return_type(*function))
      .collect();
    let result = self.common_place(results);
    Some(Signature {
      params,
      result: Some(result),
      ..Default::default()
    })
  }

  /// Whether TypeScript still looks for the signature of the call that gets a function, also in the result of another one.
  /// Without a call around the function, there is nothing to wait for.
  pub(super) fn is_waiting_for_call(&self, function: usize) -> bool {
    self.is_resolving_call_of(function).unwrap_or(true)
  }

  /// The same, but there is no result without a call around the function.
  fn is_resolving_call_of(&self, function: usize) -> Option<bool> {
    let mut address_of_function = function;
    while let Some((_, place)) = self.flow.function_places.get(&address_of_function) {
      let mut place = &**place;
      while let Destination::Awaited(outer) | Destination::Element(outer, _) | Destination::Property(outer, _) = place {
        place = outer;
      }
      match place {
        Destination::Argument(call, _) => return Some(self.inference.resolving.contains(&address(call.callee))),
        Destination::Returned(body) => address_of_function = body.address(),
        _ => return None,
      }
    }
    None
  }

  /// The first use of the result of a function decides about it. While TypeScript looks for the signature of the call that
  /// gets the function, no place tells anything.
  pub(super) fn use_result(&mut self, function: usize) {
    let body = self.inference.functions[function].body.map(|body| body.address());
    if body.is_some_and(|body| self.is_resolving_call_of(body) == Some(true)) {
      self.mark_compared_function(function, None);
    }
  }

  /// Read a part of each type that a place accepts, as far as it has the part.
  fn part_of_destination(
    &mut self,
    ty: Option<Type>,
    mut part: impl FnMut(&mut Self, &Type) -> Option<Option<Type>>,
  ) -> Option<Option<Type>> {
    let Some(ty) = ty else { return Some(None) };
    if ty.is_any() {
      return Some(Some(ty));
    }
    let mut types = vec![];
    for ty in ty.members() {
      types.extend(part(self, ty));
    }
    (!types.is_empty()).then(|| Type::union(types))
  }

  /// The declared type of a member that an assignment writes.
  fn target_member(&mut self, block: usize, object: &Type, prop: &'a MemberProp) -> Option<Type> {
    let name = match prop {
      MemberProp::Computed(key) => match self.names(block, &key.expr) {
        Names::Known(name) => name,
        _ => return None,
      },
      MemberProp::Ident(name) => return self.named_member(object, &name.sym),
      MemberProp::PrivateName(_) => return None,
    };
    self.member(object, &name)
  }

  /// The type of a parameter without a type of its own, which follows from the place of the function.
  pub(super) fn contextual_parameter(&mut self, function: usize, index: usize) -> Option<Type> {
    let (block, place) = self.flow.function_places.get(&function)?.clone();
    let signature = self.contextual_signature(block, &place, function)?;
    if signature.type_params.is_some() {
      return None;
    }
    let ty = self.arguments(&signature)?.at(index)??;
    if ty == Type::deferred(None, None) {
      return None;
    }
    let names = self.type_parameters_of_call(block, &place);
    if (ty.members().iter()).any(|ty| ty.as_parameter().is_some_and(|name| self.is_unsettled(name, &names))) {
      return None;
    }
    // The type arguments of the object and the ones of its method both apply to a type such as `value: T` in `Array<T>`.
    let annotation = signature.params.get(index).and_then(|param| param.annotation);
    Some(match (names, annotation) {
      (Some(names), Some(annotation)) if !super::calls::uses_any(annotation, &names) => self.instantiated(ty),
      _ => ty,
    })
  }

  /// The type of a parameter with a default value if the place of the function tells it. The inner option is none for an unknown
  /// type.
  pub(super) fn contextual_default(
    &mut self,
    function: usize,
    index: usize,
    scope: usize,
    value: &'a Expr,
  ) -> Option<Option<Type>> {
    let (block, place) = self.flow.function_places.get(&function)?.clone();
    if !has_call(&place) && !matches!(*place, Destination::Argument(..)) && self.function_place(block, &place).is_none()
    {
      // Nothing tells the type there, e.g. for the result of a function without a written type.
      return None;
    }
    let Some(ty) = self.function_context(block, &place, function) else {
      return Some(None);
    };
    let functions = self.signatures_of(&ty.without_nullish(), SignatureKind::Call);
    let [function_type] = functions.as_deref()? else {
      return None;
    };
    let signature = self.inference.functions[*function_type].clone();
    let Some(params) = self.arguments(&signature) else {
      return Some(None);
    };
    params.at(index)?;
    let ty = self.contextual_parameter(function, index);
    Some(ty.and_then(|ty| self.type_with_default(scope, ty, value)))
  }

  /// The type of a parameter with a default value that does not have the type that the place of the function tells. TypeScript
  /// uses the wider type of the value if all other values belong to it.
  fn type_with_default(&mut self, scope: usize, ty: Type, value: &'a Expr) -> Option<Type> {
    let own = self.destructured_type(scope, value, Some(ty.clone()))?;
    if self.is_assignable(&own, &ty)? {
      return Some(ty);
    }
    let wider = own.widen();
    Some(if self.is_assignable(&ty, &wider)? { wider } else { ty })
  }

  /// The type of a parameter with a default value at the start of the function. It is never `undefined` there, unless the
  /// default value can also be it. A type that is only `void` is another one.
  pub(super) fn type_after_default(&mut self, block: usize, ty: &Type, value: &'a Expr) -> Option<Type> {
    let undefined = Type::fixed(Literal::Undefined);
    let has_undefined = |ty: &Type| ty.members().iter().any(|ty| ty.is_same(&undefined));
    if !has_undefined(ty) {
      return Some(ty.clone());
    }
    let own = self.initializer(block, value, Some(Some(ty.clone())))?;
    Some(if has_undefined(&own) {
      ty.clone()
    } else {
      ty.without(Type::is_undefined)
    })
  }

  /// The type parameters of the generic function that gets a value as an argument.
  fn type_parameters_of_call(&mut self, block: usize, place: &Destination<'a>) -> Option<Vec<Id>> {
    let call = match place {
      Destination::Argument(call, _) => call,
      Destination::Element(outer, _) | Destination::Property(outer, _) => {
        return self.type_parameters_of_call(block, outer);
      }
      _ => return None,
    };
    let ty = self.expression_type(block, call.callee)?.without_nullish();
    let mut functions = vec![];
    for ty in ty.members() {
      functions.extend(self.signatures_of(ty, SignatureKind::Call)?);
    }
    let params = functions
      .iter()
      .filter_map(|function| self.inference.functions[*function].type_params);
    let names: Vec<_> = params
      .flat_map(|params| params.params.iter().map(|param| param.name.to_id()))
      .collect();
    (!names.is_empty()).then_some(names)
  }

  /// The type of a rest parameter without a type of its own: the list of the parameters from an index on.
  pub(super) fn contextual_rest(&mut self, function: usize, index: usize) -> Option<Type> {
    let (block, place) = self.flow.function_places.get(&function)?.clone();
    let signature = self.contextual_signature(block, &place, function)?;
    if signature.type_params.is_some() {
      return None;
    }
    self.inference.spend()?;
    let signature = self.inference.add_signature(signature);
    let ty = self.rest_of_parameters(signature, index)?;
    let names = self.type_parameters_of_call(block, &place);
    let is_known = !(self.parameters_of(&ty).iter()).any(|name| self.is_unsettled(name, &names));
    is_known.then_some(ty)
  }

  /// Whether a type parameter belongs to the call that gets a function. The ones of the functions around the call are types of
  /// their own.
  fn is_unsettled(&self, name: &Id, names: &Option<Vec<Id>>) -> bool {
    names.as_ref().is_some_and(|names| names.contains(name)) || self.is_open_parameter(name)
  }

  /// The type of the parameter for an argument.
  fn argument_type(&mut self, block: usize, call: Call<'a>, index: usize, arguments: TypeArguments) -> Option<Type> {
    let ty = self.expression_type(block, call.callee)?;
    let ty = self.non_nullish(&ty)?;
    if ty.is_any() {
      return Some(Type::Any);
    }
    let kind = if call.is_new {
      SignatureKind::Construct
    } else {
      SignatureKind::Call
    };
    if let Type::Union(types) = ty.plain()
      && kind == SignatureKind::Call
    {
      let functions = self.union_signatures(&ordered_functions(types))?;
      if functions.is_empty() {
        let method = self.shared_array_method(block, call.callee)?;
        let functions = self.signatures_of(&method, kind)?;
        return self.argument_type_of(block, call, index, arguments, &functions);
      }
      return self.argument_type_of(block, call, index, arguments, &functions);
    }
    let functions = self.signatures_of(&ty, kind)?;
    self.argument_type_of(block, call, index, arguments, &functions)
  }

  /// The type of a place that asks for all of these types. Next to another type, a type parameter says nothing.
  fn common_place(&mut self, mut types: Vec<Option<Type>>) -> Option<Type> {
    let is_open = |ty: &Option<Type>| *ty == Some(Type::Unknown);
    if !types.iter().all(is_open) {
      types.retain(|ty| !is_open(ty));
    }
    let is_parameter = |ty: &Option<Type>| {
      let ty = ty.as_ref().map(Type::without_nullish);
      matches!(ty, Some(Type::Parameter(_)))
    };
    if !types.iter().all(is_parameter) {
      types.retain(|ty| !is_parameter(ty));
    }
    if let [Some(first), others @ ..] = types.as_slice() {
      let results = others.iter().map(|other| self.is_identical(first, other.as_ref()?));
      if results.collect::<Vec<_>>().iter().all(|result| *result == Some(true)) {
        return Some(first.clone());
      }
    }
    self.intersection(types)
  }

  /// The type of the parameter for an argument of one of these functions.
  fn argument_type_of(
    &mut self,
    block: usize,
    call: Call<'a>,
    index: usize,
    arguments: TypeArguments,
    functions: &[usize],
  ) -> Option<Type> {
    let ty = self.declared_argument_type(block, call, index, arguments, functions)?;
    Some(self.without_barrier(ty))
  }

  fn declared_argument_type(
    &mut self,
    block: usize,
    call: Call<'a>,
    index: usize,
    arguments: TypeArguments,
    functions: &[usize],
  ) -> Option<Type> {
    let index = self.argument_position(block, call.args, index);
    let site = CallSite {
      open_function: match arguments {
        TypeArguments::Inferred(function) => Some(function),
        TypeArguments::Own => None,
      },
      skipped: Skipped::From(index),
      ..self.call_site(block, call)
    };
    let selected = self.inference.selected_functions.get(&address(call.callee)).copied();
    let function = match functions {
      [function] => *function,
      // The call already has its signature.
      functions
        if arguments == TypeArguments::Own
          && let Some(function) = selected
          && functions.contains(&function) =>
      {
        function
      }
      functions => self.selected_signature(&site, functions)?.function,
    };
    let mut signature = self.inference.functions[function].clone();
    let (block_of_signature, type_params) = (signature.block, signature.type_params);
    if let Some(params) = signature.type_params.take() {
      let is_inherited = signature.inherited.is_some();
      let is_used = signature
        .params
        .get(index)
        .or(signature.params.last())
        .is_some_and(|param| {
          let names: Vec<_> = params.params.iter().map(|param| param.name.to_id()).collect();
          is_inherited || param.annotation.is_none_or(|ty| super::calls::uses_any(ty, &names))
        });
      let scope = if call.type_args.is_none() && (arguments == TypeArguments::Own || !is_used) {
        // The parameter does not depend on the arguments.
        self.parameter_scope(signature.block, params)
      } else {
        self.selected_signature(&site, &[function])?.scope
      };
      signature.block = self.parameter_block(&signature, scope);
    }
    if let Some(type_params) = type_params
      && let Some(param) = signature.params.get(index)
      && let Some(annotation) = param.annotation
      && let is_result = arguments == TypeArguments::Own
      && let Some(ty) = self.mapped_place(block_of_signature, signature.block, annotation, type_params, is_result)
    {
      return Some(ty);
    }
    // The rest parameter can also be a type parameter itself.
    let rest = signature
      .params
      .last()
      .filter(|param| param.is_rest && arguments == TypeArguments::Own);
    let rest = rest.and_then(|param| self.parameter_type(&signature, param));
    let whole = rest.clone().filter(|ty| matches!(ty, Type::Parameter(_)));
    let lists = whole.clone().or_else(|| self.rest_list(&signature));
    // `[...T]` has the elements of the type parameter, too.
    let lists = lists.or_else(|| rest.filter(|ty| self.has_spread_element(ty)));
    if let Some(lists) = lists
      && let Some(position) = (index + 1).checked_sub(signature.params.len())
    {
      let length = site.args.len() + 1 - signature.params.len();
      let ty = match whole {
        Some(Type::Parameter(name)) => Type::Spread(name),
        _ => self.expected_of_list(&lists, position, length)?,
      };
      if arguments == TypeArguments::Own
        && matches!(ty, Type::Spread(_))
        && self.has_other_functions(&site, &lists, index, length)
      {
        return Some(Type::Unknown);
      }
      return Some(ty);
    }
    let ty = self.arguments(&signature)?.at(index)?;
    let param = signature.params.get(index).or(signature.params.last());
    let annotation = param.and_then(|param| match param.annotation {
      Some(annotation) if param.is_rest => self.element_annotation(signature.block, annotation),
      annotation => annotation,
    });
    match annotation {
      Some(annotation) if ty.is_none() => {
        let scope = match type_params {
          Some(params) if arguments != TypeArguments::Own => self.parameter_scope(block_of_signature, params),
          _ => signature.block,
        };
        self.place_type(scope, annotation, arguments == TypeArguments::Own)
      }
      _ => ty,
    }
  }

  /// Whether a list has the elements of a type parameter.
  fn has_spread_element(&mut self, ty: &Type) -> bool {
    let Type::Object(scope) = ty.plain() else { return false };
    let elements = self.list_elements(*scope).unwrap_or_default();
    elements
      .iter()
      .any(|element| matches!(element.ty, Some(Type::Spread(_))))
  }

  /// Whether an argument for a type parameter shares its place with other functions. After the call, TypeScript only knows
  /// that a list before the argument has any number of elements, so that the place has all of the following types. Functions
  /// with different parameters then tell nothing.
  fn has_other_functions(&mut self, site: &CallSite<'a>, lists: &Type, index: usize, length: usize) -> bool {
    let start = site.args.len() - length;
    let is_list = |arg: &Argument| matches!(arg, Argument::List(_));
    let Some(first) = site.args[start..index].iter().position(is_list) else {
      return false;
    };
    let Argument::Expr(expr) = site.args[index] else {
      return false;
    };
    if let Argument::List(Some(list)) = &site.args[start + first]
      && let Some(ty) = self.element(list)
      && self.has_place_of(&ty, expr)
    {
      return true;
    }
    (start + first + 1..site.args.len())
      .filter(|other| *other != index)
      .any(|other| {
        let ty = match self.expected_of_list(lists, other - start, length) {
          // The type parameter also has this argument.
          ty if lists.as_parameter().is_some() || matches!(ty, Some(Type::Spread(_))) => match &site.args[other] {
            Argument::Expr(other) => return has_same_place(expr, other),
            Argument::Element(ty) => ty.clone(),
            Argument::List(_) => None,
          },
          ty => ty,
        };
        ty.is_some_and(|ty| self.has_place_of(&ty, expr))
      })
  }

  /// Whether a type has a function where a value has one.
  fn has_place_of(&mut self, ty: &Type, value: &Expr) -> bool {
    let ty = ty.without_nullish();
    if let Some(params) = params_of(value) {
      let required = required_parameters(&params);
      let signatures = self.signatures_of(&ty, SignatureKind::Call).unwrap_or_default();
      return signatures.into_iter().any(|function| {
        let signature = self.inference.functions[function].clone();
        let arguments = self.arguments(&signature);
        arguments.is_none_or(|arguments| arguments.rest.is_some() || arguments.count() >= required)
      });
    }
    match value.unwrap_parens() {
      Expr::Array(array) => {
        let is_list = |ty: &Type| matches!(ty.plain(), Type::Object(scope) if self.inference.shapes.get(scope).is_some_and(Shape::is_list));
        !array.elems.is_empty() && ty.members().iter().any(is_list)
      }
      Expr::Object(object) => {
        // Only an object with one of these members is a place for the value.
        let types: Vec<_> = ty.members().to_vec();
        types.iter().any(|ty| {
          let scope = match ty.plain() {
            Type::Library(_) | Type::Object(_) => self.object_of(ty),
            _ => None,
          };
          scope.is_some_and(|scope| {
            let names = literal_names(object);
            let has_member = |name| match self.find_property(scope, name) {
              Property::Known(ty) => !ty.is_any(),
              Property::Missing => false,
              Property::Unknown => true,
            };
            names.iter().any(has_member)
          })
        })
      }
      _ => false,
    }
  }

  /// The type of a property of a value for a place. The result is `unknown` if the place does not ask for one.
  pub(super) fn expected_member(&mut self, ty: &Type, name: &Atom) -> Option<Type> {
    self.expected_part(ty, |symbols, scope| match symbols.find_property(scope, name) {
      Property::Known(ty) => Some(symbols.open_place(scope, name).or(Some(ty))),
      Property::Missing => None,
      Property::Unknown => Some(symbols.open_place(scope, name)),
    })
  }

  /// What a property asks of its value if the type waits for the type arguments of a call: a literal for `keyof T`, and
  /// nothing for a mapped type such as `Partial<T>`.
  fn open_place(&mut self, scope: usize, name: &Atom) -> Option<Type> {
    let Some(Field::Signature(block, TsTypeElement::TsPropertySignature(prop))) =
      self.inference.shapes.get(&scope)?.field(name)
    else {
      return None;
    };
    let (block, annotation) = (*block, &*prop.type_ann.as_ref()?.type_ann);
    if super::arguments::has_key_type(annotation) {
      return Some(Type::string(""));
    }
    let names = self.parameters_in(block, annotation);
    if names.is_empty() {
      return None;
    }
    match self.mapping_of(block, annotation, &names) {
      Some(_) => Some(Type::Unknown),
      None => self.open_annotation(block, annotation, &names, &[block], false),
    }
  }

  /// The same for an element of an array literal, whose position is not known after `...`.
  pub(super) fn expected_element(&mut self, ty: &Type, index: Option<usize>) -> Option<Type> {
    self.expected_part(ty, |symbols, scope| {
      let object = Type::Object(scope);
      let is_list = symbols.inference.shapes.get(&scope).is_some_and(Shape::is_list);
      if let Some(index) = index {
        match symbols.find_property(scope, &index.to_string().into()) {
          Property::Known(ty) => return Some(Some(ty)),
          Property::Unknown => return Some(None),
          Property::Missing => {}
        }
      }
      if is_list {
        return Some(symbols.element(&object));
      }
      symbols.iteration(&object, false).map(|iteration| iteration.yielded)
    })
  }

  pub(super) fn expected_part(
    &mut self,
    ty: &Type,
    part: impl Fn(&mut Self, usize) -> Option<Option<Type>>,
  ) -> Option<Type> {
    if ty.is_any() {
      return Some(Type::Any);
    }
    let mut types = vec![];
    for member in self.possible_types(ty)?.members() {
      let scope = match member.plain() {
        Type::Object(scope) => *scope,
        Type::Library(library) => self.library_object(library)?,
        _ => continue,
      };
      let mut found = part(self, scope);
      if matches!(found, None | Some(None)) && self.is_intersection(scope) {
        // The type can have no name, e.g. `T & number`. A literal stays if one of the parts keeps it.
        let parts = self.parts(scope);
        let places: Vec<_> = parts.into_iter().filter_map(|scope| part(self, scope)).collect();
        if found.is_some() || !places.is_empty() {
          found = Some(Type::union(places));
        }
      }
      types.extend(found);
    }
    if types.is_empty() {
      return Some(Type::Unknown);
    }
    // One alternative that accepts anything does not hide what the other ones ask for.
    let is_open = |ty: &Option<Type>| matches!(ty, Some(Type::Any | Type::Unknown));
    if !types.iter().all(is_open) {
      types.retain(|ty| !is_open(ty));
    }
    // A literal type also stays next to its primitive type.
    let known: Option<Vec<_>> = types.iter().cloned().collect();
    match known {
      Some(types) if types.len() > 1 && types.iter().any(Type::is_unit) => {
        let mut members: Vec<Type> = vec![];
        for ty in types.iter().flat_map(|ty| ty.members()) {
          if !members.iter().any(|known| known.is_same(ty)) {
            members.push(ty.clone());
          }
        }
        Some(Type::from_members(members))
      }
      _ => Type::union(types),
    }
  }

  /// A type with the constraints of its type parameters.
  pub(super) fn possible_types(&mut self, ty: &Type) -> Option<Type> {
    let is_open = |ty: &Type| ty.as_parameter().is_some() || matches!(ty, Type::Spread(_));
    if !ty.members().iter().any(is_open) {
      return Some(ty.clone());
    }
    let types: Vec<_> = ty
      .members()
      .iter()
      .map(|ty| match (ty.as_parameter(), ty) {
        (Some(id), Type::Branded(_, scope)) if !self.is_empty_object(*scope) => {
          let constraint = self.constraint_or_unknown(id)?;
          self.intersection([Some(constraint), Some(Type::Object(*scope))])
        }
        (Some(id), _) => self.constraint_or_unknown(id),
        (None, Type::Spread(id)) => self.spread_constraint(id),
        (None, ty) => Some(ty.clone()),
      })
      .collect();
    // A type parameter without a constraint asks for nothing, but the other types still do.
    let has_other = types.iter().any(|ty| !matches!(ty, Some(Type::Unknown)));
    Type::union(
      types
        .into_iter()
        .filter(|ty| !has_other || !matches!(ty, Some(Type::Unknown))),
    )
  }

  /// The type of the elements that a type parameter for a list can have.
  pub(super) fn spread_constraint(&mut self, id: &Id) -> Option<Type> {
    let constraint = self.constraint_or_unknown(id)?;
    if constraint == Type::Unknown {
      return Some(constraint);
    }
    self.element(&constraint)
  }

  /// The type that the target of an assignment asks of the value.
  pub(super) fn assigned_context(&mut self, block: usize, target: &'a AssignTarget) -> Option<Option<Type>> {
    match target {
      AssignTarget::Pat(AssignTargetPat::Array(array)) => Some(self.array_pattern_type(block, array, true)),
      AssignTarget::Pat(AssignTargetPat::Object(object)) => Some(self.object_pattern_type(block, object, true)),
      AssignTarget::Simple(SimpleAssignTarget::Ident(id)) => Some(self.target_type(block, id)),
      _ => None,
    }
  }

  fn target_type(&mut self, block: usize, id: &'a Ident) -> Option<Type> {
    let id = self.binding(block, id)?;
    self.declared(&id)
  }

  pub(super) fn array_pattern_type(&mut self, block: usize, array: &'a ArrayPat, is_assignment: bool) -> Option<Type> {
    let has_rest = matches!(array.elems.last(), Some(Some(Pat::Rest(_))));
    let elements = &array.elems[..array.elems.len() - usize::from(has_rest)];
    if elements.is_empty() {
      // A rest binding copies the input and accepts a readonly source at any nesting depth.
      return Some(self.shape(Shape {
        is_readonly: !is_assignment,
        ..Shape::array(Some(Type::Any))
      }));
    }
    let types: Vec<_> = elements
      .iter()
      .map(|pat| match pat {
        Some(pat) => self.pattern_type(block, pat, is_assignment),
        None => Some(Type::Any),
      })
      .collect();
    let tail = match array.elems.last() {
      Some(Some(Pat::Rest(rest))) => Some(Tail {
        ends: vec![],
        rest: if is_assignment {
          Some(Type::Any)
        } else {
          self.pattern_type(block, &rest.arg, false)
        },
      }),
      _ => None,
    };
    Some(self.shape(Shape {
      tail,
      ..Shape::tuple(types)
    }))
  }

  pub(super) fn object_pattern_type(
    &mut self,
    block: usize,
    object: &'a ObjectPat,
    is_assignment: bool,
  ) -> Option<Type> {
    let mut shape = Shape::object();
    for prop in &object.props {
      let (name, ty) = match prop {
        ObjectPatProp::Assign(assign) => {
          let ty = match assign.value.as_deref() {
            Some(default) => self.expression_type(block, default).map(Type::widen),
            None if is_assignment => self.target_type(block, &assign.key),
            None => Some(Type::Any),
          };
          (assign.key.sym.clone(), ty)
        }
        ObjectPatProp::KeyValue(pair) => {
          let Names::Known(name) = self.object_key(block, &pair.key) else {
            continue;
          };
          (name, self.pattern_type(block, &pair.value, is_assignment))
        }
        ObjectPatProp::Rest(_) => {
          shape.indexes = Indexes::of_strings(Field::Known(Some(Type::Any)));
          continue;
        }
      };
      shape.names.insert(name, Field::Known(ty));
    }
    Some(self.shape(shape))
  }

  /// Whether a value for this type is a tuple. An object with a first element or a known length counts, too.
  pub(super) fn is_tuple_like(&mut self, ty: &Type) -> bool {
    let first: Atom = "0".into();
    let Some(ty) = self.possible_types(ty) else {
      return false;
    };
    ty.members().iter().any(|ty| {
      let Type::Object(scope) = ty.plain() else {
        return false;
      };
      self.lineage(*scope).into_iter().any(|scope| {
        let shape = self.inference.shapes.get(&scope);
        // `[...T]` is a tuple with any number of elements.
        let has_spread = |shape: &Shape| matches!(&shape.element, Some(Some(Type::Spread(_))));
        shape.is_some_and(|shape| shape.kind == Kind::Tuple || has_spread(shape) || shape.names.contains_key(&first))
      })
    })
  }
}

/// Whether a type can be a type parameter itself.
fn has_parameter(ty: &Type) -> bool {
  ty.members().iter().any(|ty| ty.as_parameter().is_some())
}
