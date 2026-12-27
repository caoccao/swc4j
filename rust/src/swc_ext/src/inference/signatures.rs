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

//! The signatures of functions, constructors and objects that a program can call, and how TypeScript compares them.

use std::collections::HashSet;

use swc_atoms::Atom;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use super::declarations::{
  Base, Comparison, Field, FunctionBody, Kind, Names, Parameter, Property, Relation, Shape, Signature,
};
use super::lists::{Element, ElementKind, MAX_ELEMENTS, Part};
use super::overloads::{Argument as CallArgument, CallSite, accepts_type_arguments};
use super::receivers::annotation_mentions_receiver;
use super::relations::{all, any};
use super::substitution::WaitingValue;
use super::types::{Literal, MAX_TYPES, Type};
use crate::symbols::Symbols;

/// What a signature is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum SignatureKind {
  Call,
  /// A call with `new`.
  Construct,
}

/// How TypeScript compares two callbacks.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum Callback {
  /// The results can match in either direction.
  Bivariant,
  Strict,
}

/// What a function tells about an argument, or about `this`.
pub(super) struct Predicate<'a> {
  pub block: usize,
  /// Whether the function only returns if the test is true.
  pub is_assertion: bool,
  pub param: Option<usize>,
  pub ty: Option<&'a TsType>,
}

/// A parameter of a signature that is compared with one at the same position. The type is unknown without an annotation.
struct Argument {
  is_optional: bool,
  ty: Option<Type>,
}

/// The parameters of a signature.
pub(super) struct Arguments {
  /// Whether some parameters come after the ones that `rest` stands for, which then has all of their types. Only the whole
  /// list tells which one an argument belongs to.
  pub has_end: bool,
  list: Vec<Argument>,
  /// The number of arguments that a call needs, if the list does not tell it.
  required: Option<usize>,
  /// The type of all further arguments. The inner option is an unknown type.
  pub rest: Option<Option<Type>>,
  /// The types of the further arguments if several lists of them are possible. The last one counts for all that follow.
  choices: Vec<Option<Type>>,
}

impl Arguments {
  /// The number of parameters, of which the last one can stand for all further arguments.
  pub fn count(&self) -> usize {
    self.list.len() + usize::from(self.rest.is_some())
  }

  /// The number of arguments that a call needs. The last ones with the type `void` can be missing, too.
  pub fn required(&self) -> usize {
    let is_required = |argument: &Argument| !argument.is_optional;
    let count = || self.list.iter().rposition(is_required).map_or(0, |last| last + 1);
    let mut count = self.required.unwrap_or_else(count);
    if self.rest.is_none() {
      count = count.min(self.list.len());
    }
    let void = Type::fixed(Literal::Void);
    let accepts_nothing = |index: &usize| self.at(*index).flatten().is_some_and(|ty| ty.has(&void));
    while count > 0 && accepts_nothing(&(count - 1)) {
      count -= 1;
    }
    count
  }

  /// The type of the argument at a position, if there can be one.
  pub fn at(&self, index: usize) -> Option<Option<Type>> {
    if let Some(argument) = self.list.get(index) {
      return Some(argument.ty.clone());
    }
    let choice = self.choices.get(index - self.list.len()).or(self.choices.last());
    choice.cloned().or_else(|| self.rest.clone())
  }
}

/// Finds `this` and `super` in code, except in functions and classes with a `this` of their own.
struct Receivers(bool);

impl Visit for Receivers {
  noop_visit_type!();

  fn visit_class(&mut self, _: &Class) {}

  fn visit_function(&mut self, _: &Function) {}

  fn visit_super_prop_expr(&mut self, _: &SuperPropExpr) {
    self.0 = true;
  }

  fn visit_this_expr(&mut self, _: &ThisExpr) {
    self.0 = true;
  }
}

fn mentions_receiver(expr: &Expr) -> bool {
  let mut receivers = Receivers(false);
  expr.visit_with(&mut receivers);
  receivers.0
}

pub(super) fn body_mentions_receiver(body: FunctionBody) -> bool {
  let mut receivers = Receivers(false);
  match body {
    FunctionBody::Arrow(arrow) => arrow.visit_with(&mut receivers),
    FunctionBody::Constructor(constructor) => constructor.visit_children_with(&mut receivers),
    FunctionBody::Function(function) => function.visit_children_with(&mut receivers),
  }
  receivers.0
}

/// Whether the type of a function can have the type `this`.
pub(super) fn has_this_type(signature: &Signature) -> bool {
  let params = signature.params.iter().filter_map(|param| param.annotation);
  let type_params = signature.type_params.iter().flat_map(|params| &params.params);
  let constraints = type_params.filter_map(|param| param.constraint.as_deref());
  let mut types = params.chain(constraints).chain(signature.annotation);
  if types.any(annotation_mentions_receiver) {
    return true;
  }
  signature.annotation.is_none() && signature.body.is_some_and(body_mentions_receiver)
}

impl<'a> Symbols<'a> {
  /// A class inherits static members but never its base's ordinary call signatures. Its implicit constructor forwards
  /// the arguments of the base and constructs the derived instance.
  fn class_signatures(&mut self, scope: usize) -> Option<Vec<usize>> {
    let known = &self.inference.shapes.get(&scope)?.constructs;
    if !known.is_empty() {
      return Some(known.clone());
    }
    let (block, class) = *self.inference.classes.get(&scope)?;
    let instance = *self.inference.instances.get(&scope)?;
    let mut constructors = class
      .body
      .iter()
      .filter_map(|member| member.as_constructor())
      .peekable();
    let mut signatures = vec![];
    if constructors.peek().is_none() {
      if self.inference.shapes.get(&scope)?.bases.is_empty() {
        signatures.push(Signature {
          block,
          ..Default::default()
        });
      } else {
        let base = self.base(scope, 0)?;
        let inherited =
          self.declaration(|symbols| symbols.signatures_of(&Type::Object(base), SignatureKind::Construct))?;
        for id in inherited {
          let mut signature = self.inference.functions[id].clone();
          signature.inherited = Some(id);
          signature.block = block;
          if class.type_params.is_none() {
            signature.block = self.constructor_scope(scope, block, id)?;
            signature.inherited = None;
          }
          signatures.push(signature);
        }
      }
    } else {
      for constructor in constructors {
        if matches!(
          constructor.accessibility,
          Some(Accessibility::Private | Accessibility::Protected)
        ) {
          return Some(vec![]);
        }
        if constructor.body.is_some() && !signatures.is_empty() {
          continue;
        }
        signatures.push(Signature {
          block,
          params: constructor.params.iter().map(Parameter::of_constructor).collect(),
          ..Default::default()
        });
      }
    }
    let functions: Vec<_> = signatures
      .into_iter()
      .map(|mut signature| {
        signature.class = Some(scope);
        signature.is_abstract = class.is_abstract;
        signature.type_params = class.type_params.as_deref();
        signature.result = Some(Some(Type::Object(instance)));
        self.inference.add_signature(signature)
      })
      .collect();
    self.inference.shapes.get_mut(&scope)?.constructs.clone_from(&functions);
    for &id in &functions {
      self.constructor_defaults(id);
    }
    Some(functions)
  }

  /// Earlier parameters are available by their resolved bindings inside a default initializer. Only their types inside the constructor count, without the optional undefined of the call site.
  fn constructor_defaults(&mut self, function: usize) {
    let signature = &self.inference.functions[function];
    if signature.type_params.is_some()
      || !signature
        .params
        .iter()
        .any(|param| param.initializer.is_some() && param.inferred.is_none())
    {
      return;
    }
    let mut signature = signature.clone();
    let block = self.type_scope(signature.block);
    signature.block = block;
    if let Some(Some(Type::Object(instance))) = &signature.result {
      self
        .inference
        .initializer_receivers
        .insert(block, Type::This(*instance));
    }
    for (index, param) in signature.params.iter().enumerate() {
      let mut ty = self.declaration(|symbols| symbols.parameter_type(&signature, param));
      if let Some(init) = param.initializer {
        if param.annotation.is_none() {
          self.inference.functions[function].params[index].inferred = ty.clone();
        } else if let Some(declared) = &ty
          && declared.members().iter().any(Type::is_undefined)
          && let Some(value) = self.expression_type(block, init)
          && !value
            .members()
            .iter()
            .any(|ty| ty.is_undefined() || matches!(ty, Type::Any | Type::Unknown))
        {
          // The caller can still omit the argument or pass undefined. Only later defaults see the narrowed binding.
          ty = Some(declared.without(Type::is_undefined));
        }
      }
      if let Some(id) = param.name {
        self
          .inference
          .initializer_parameters
          .entry(block)
          .or_default()
          .insert(id.to_id(), ty);
      } else if let Some(pattern) = param.pattern {
        let bindings = self.parameter_bindings(block, pattern, ty);
        self
          .inference
          .initializer_parameters
          .entry(block)
          .or_default()
          .extend(bindings);
      }
    }
  }

  /// The scope for the parameters of a signature whose type arguments are in another scope. An implicit constructor has the
  /// parameters of the base class.
  pub(super) fn parameter_block(&mut self, signature: &Signature<'a>, scope: usize) -> usize {
    match (signature.class, signature.inherited) {
      (Some(class), Some(inherited)) => self.constructor_scope(class, scope, inherited).unwrap_or(scope),
      _ => scope,
    }
  }

  /// Resolve each extends clause in the derived scope and bind its arguments in the base scope.
  fn constructor_scope(&mut self, mut class: usize, mut block: usize, mut base: usize) -> Option<usize> {
    loop {
      let signature = &self.inference.functions[base];
      let (parent, params, inherited, owner) = (
        signature.block,
        signature.type_params,
        signature.inherited,
        signature.class,
      );
      let Some(params) = params else { return Some(parent) };
      let (_, decl) = *self.inference.classes.get(&class)?;
      let args = decl
        .super_type_params
        .iter()
        .flat_map(|args| &args.params)
        .map(|arg| self.type_of(block, arg))
        .collect::<Vec<_>>();
      block = self.apply(parent, params, &args);
      let Some(next) = inherited else { return Some(block) };
      class = owner?;
      base = next;
    }
  }

  /// The signatures that a value of a type has, if all of them are known.
  pub(super) fn signatures_of(&mut self, ty: &Type, kind: SignatureKind) -> Option<Vec<usize>> {
    let scope = match ty.plain() {
      Type::Function(function) if kind == SignatureKind::Call => return Some(vec![*function]),
      Type::Global(name) => {
        let ty = self.declared_global(name)?;
        return self.signatures_of(&ty, kind);
      }
      Type::Library(library) => self.library_object(library)?,
      // A method is no constructor, whatever its parameters are.
      Type::Method(..) if kind == SignatureKind::Construct => return Some(vec![]),
      Type::Method(..) => {
        let ty = self.method_type(ty)?;
        return self.signatures_of(&ty, kind);
      }
      Type::Object(scope) if self.inference.instances.contains_key(scope) => {
        return match kind {
          SignatureKind::Call => Some(vec![]),
          SignatureKind::Construct => self.class_signatures(*scope),
        };
      }
      Type::Object(scope) => match self.collection_type(ty) {
        Some(library) => self.library_object(&library)?,
        None => self.augmented_list(*scope).unwrap_or(*scope),
      },
      // A primitive type has no signatures, unlike the value of a type parameter.
      Type::Branded(primitive, scope) if super::facts::is_primitive(primitive) => {
        return self.signatures_of(&Type::Object(*scope), kind);
      }
      // The signatures of these are not known.
      Type::Branded(..) | Type::Other | Type::Parameter(_) => return None,
      ty if ty.is_any() || *ty == Type::Unknown => return None,
      _ => return Some(vec![]),
    };
    self.read_enum(scope);
    if let Some(shape) = self.inference.shapes.get(&scope)
      && shape.is_instantiated
    {
      return Some(match kind {
        SignatureKind::Call => shape.calls.clone(),
        SignatureKind::Construct => shape.constructs.clone(),
      });
    }
    let mut signatures = vec![];
    for scope in self.lineage(scope) {
      let functions = self.inference.signatures(scope);
      if !functions.is_empty() {
        if kind == SignatureKind::Call {
          signatures.extend(self.inference.visible_signatures(functions));
        }
        continue;
      }
      let is_class = self.inference.instances.contains_key(&scope);
      let shape = self.inference.shapes.get(&scope)?;
      let has_unknown_base = shape.bases.iter().any(|(_, base)| matches!(base, Base::Unknown));
      if shape.is_open || has_unknown_base || (is_class && kind == SignatureKind::Construct) {
        return None;
      }
      signatures.extend(match kind {
        SignatureKind::Call => &shape.calls,
        SignatureKind::Construct => &shape.constructs,
      });
    }
    if signatures.len() > 1 && signatures.len() <= MAX_TYPES && self.is_intersection(scope) {
      return self.different_signatures(&signatures);
    }
    Some(signatures)
  }

  /// The signatures of an intersection. Several parts can have the same one, of which only the first counts. The result is
  /// none if it is not known which one that is and only one of them has a type for `this`.
  fn different_signatures(&mut self, signatures: &[usize]) -> Option<Vec<usize>> {
    let mut known: Vec<usize> = vec![];
    for signature in signatures {
      let mut is_known = false;
      for other in &known {
        let params = self.inference.functions[*other].type_params;
        let functions = match params {
          Some(params) => [*other, *signature].map(|function| self.shared_signature(function, params)),
          None => [Some(*other), Some(*signature)],
        };
        let [Some(first), Some(second)] = functions else {
          continue;
        };
        let has_receiver = |function: usize| self.inference.functions[function].receiver.is_some();
        let is_alike = has_receiver(first) == has_receiver(second);
        match self.has_identical_signature(first, second) {
          Some(true) => is_known = true,
          None if !is_alike => return None,
          _ => {}
        }
        if is_known {
          break;
        }
      }
      if !is_known {
        known.push(*signature);
      }
    }
    Some(known)
  }

  /// Whether a value has the signatures of an object type.
  pub(super) fn has_signatures(&mut self, source: &Type, target: usize) -> Option<bool> {
    let mut results = vec![];
    for kind in [SignatureKind::Call, SignatureKind::Construct] {
      let expected = self.signatures_of(&Type::Object(target), kind)?;
      if expected.is_empty() {
        continue;
      }
      let signatures = self.signatures_of(source, kind);
      results.push(signatures.and_then(|signatures| self.has_each_signature(&signatures, &expected)));
    }
    all(results)
  }

  /// Whether each expected signature accepts one of the others.
  pub(super) fn has_each_signature(&mut self, signatures: &[usize], expected: &[usize]) -> Option<bool> {
    if signatures.len() * expected.len() > MAX_TYPES * MAX_TYPES {
      return None;
    }
    let mut pairs = signatures.iter().zip(expected);
    let is_same_declaration = |(signature, expected): (&usize, &usize)| {
      let functions = [signature, expected].map(|function| &self.inference.functions[*function]);
      signature != expected && functions[0].type_params.is_some() && functions[0].identity() == functions[1].identity()
    };
    if signatures.len() == expected.len() && !signatures.is_empty() && pairs.all(is_same_declaration) {
      // These are the same signatures for other type arguments around them, so that their own type parameters are the same.
      let results = signatures.iter().zip(expected).map(|(signature, expected)| {
        let functions = [signature, expected].map(|function| self.erased_signature(*function));
        self.is_assignable_signature(functions[0]?, functions[1]?, None)
      });
      return all(results.collect::<Vec<_>>());
    }
    if let ([signature], [expected]) = (signatures, expected) {
      if self.accepts_functions(*expected) {
        return self.is_assignable_signature(*signature, *expected, None);
      }
      let params = [signature, expected].map(|function| self.inference.functions[*function].type_params);
      if params == [None; 2] {
        return self.is_assignable_signature(*signature, *expected, None);
      }
      // TypeScript finds arguments for the first function here. The type parameters of the other one can be some of them, or
      // the constraints.
      let known = match params[1] {
        Some(params) => [signature, expected].map(|function| self.shared_signature(*function, params)),
        None => {
          let result = self.return_type(*expected);
          let known = self.signature_in_context(*signature, *expected, result, None);
          if let Some(known) = known
            && let Some(result) = self.is_assignable_signature(known, *expected, None)
          {
            return Some(result);
          }
          [self.base_signature(*signature), Some(*expected)]
        }
      };
      if let [Some(signature), Some(expected)] = known
        && self.is_assignable_signature(signature, expected, None) == Some(true)
      {
        return Some(true);
      }
      // Erasure would also erase a constraint on a direct constructor parameter. No instantiation
      // of that parameter can accept an argument outside its constraint.
      let from = self.inference.functions[*signature].clone();
      let to = self.inference.functions[*expected].clone();
      if let Some(class) = from.class
        && to.type_params.is_none()
        && let Some(params) = from.type_params
      {
        // Follow inherited type arguments without erasing the identity of the derived parameters.
        let scope = self.parameter_scope(from.block, params);
        let scope = match from.inherited {
          Some(base) => self.constructor_scope(class, scope, base)?,
          None => scope,
        };
        for (param, required) in from.params.iter().zip(&to.params) {
          if !param.is_rest
            && !required.is_rest
            && let Some(annotation) = param.annotation
            && let Some(Type::Parameter(name)) = self.type_of(scope, annotation)
            && let Some(constraint) = params
              .params
              .iter()
              .find(|ty| ty.name.to_id() == name)
              .and_then(|ty| ty.constraint.as_deref())
            && let Some(limit) = self.type_of(from.block, constraint)
            && let Some(argument) = self.parameter_type(&to, required)
            && self.is_assignable(&argument, &limit) == Some(false)
          {
            return Some(false);
          }
        }
      }
      // If not even `any` fits, nothing does.
      let functions = [signature, expected].map(|function| self.erased_signature(*function));
      let result = self.is_assignable_signature(functions[0]?, functions[1]?, None);
      return result.filter(|result| !result);
    }
    let erase = |symbols: &mut Self, functions: &[usize]| {
      let functions = functions.iter().map(|function| symbols.erased_signature(*function));
      functions.collect::<Option<Vec<_>>>()
    };
    let (signatures, expected) = (erase(self, signatures)?, erase(self, expected)?);
    all(expected.iter().map(|expected| {
      any(
        signatures
          .iter()
          .map(|signature| self.is_assignable_signature(*signature, *expected, None)),
      )
    }))
  }

  /// A signature with `any` for its type parameters.
  fn erased_signature(&mut self, function: usize) -> Option<usize> {
    self.applied_signature(function, |_, _, _| Some(Type::Any))
  }

  /// The result of a signature with `any` for its type parameters.
  pub(super) fn erased_result(&mut self, function: usize) -> Option<Type> {
    let function = self.erased_signature(function)?;
    self.return_type(function)
  }

  /// A signature with the constraints of its type parameters instead of them, which `infer` compares with.
  pub(super) fn base_signature(&mut self, function: usize) -> Option<usize> {
    self.applied_signature(function, |symbols, scope, param| match &param.constraint {
      Some(constraint) => symbols.type_of(scope, constraint),
      None => Some(Type::Unknown),
    })
  }

  /// A signature with the type arguments that follow from the parameters and the result of another one. The types of this one
  /// can need the type arguments of a scope.
  pub(super) fn signature_in_context(
    &mut self,
    function: usize,
    context: usize,
    result: Option<Type>,
    scope: Option<usize>,
  ) -> Option<usize> {
    let signature = self.inference.functions[function].clone();
    let Some(type_params) = signature.type_params else {
      return Some(function);
    };
    let known = self.inference.functions[context].clone();
    let params = self.arguments(&known)?;
    let apply = |symbols: &mut Self, ty: Option<Type>| match scope {
      Some(scope) => symbols.with_arguments(&ty?, scope),
      None => ty,
    };
    let mut args = vec![];
    for argument in params.list {
      args.push(CallArgument::Element(apply(self, argument.ty)));
    }
    if let Some(ty) = params.rest {
      let ty = apply(self, ty);
      args.push(CallArgument::List(Some(self.shape(Shape::array(ty)))));
    }
    let site = CallSite::with_types(known.block, args.into(), result);
    let args = self.infer_arguments(&site, &signature, type_params);
    self.applied_signature(function, |_, _, param| {
      let index = type_params.params.iter().position(|other| std::ptr::eq(other, param))?;
      args.get(index).cloned().flatten()
    })
  }

  /// A signature with the type parameters of another one.
  pub(super) fn shared_signature(&mut self, function: usize, params: &'a TsTypeParamDecl) -> Option<usize> {
    let own = self.inference.functions[function].type_params?;
    if own.params.iter().any(|param| param.constraint.is_some()) {
      return None;
    }
    self.renamed_signature(function, params)
  }

  /// The same for a signature whose type parameters have the same constraints as the other ones.
  pub(super) fn renamed_signature(&mut self, function: usize, params: &'a TsTypeParamDecl) -> Option<usize> {
    let own = self.inference.functions[function].type_params?;
    if own.params.len() != params.params.len() {
      return None;
    }
    self.applied_signature(function, |_, _, param| {
      let index = own
        .params
        .iter()
        .position(|own| own.name.to_id() == param.name.to_id())?;
      Some(Type::Parameter(params.params[index].name.to_id()))
    })
  }

  /// A signature with other types for its type parameters.
  fn applied_signature(
    &mut self,
    function: usize,
    argument: impl Fn(&mut Self, usize, &'a TsTypeParam) -> Option<Type>,
  ) -> Option<usize> {
    let signature = self.inference.functions[function].clone();
    let Some(params) = signature.type_params else {
      return Some(function);
    };
    self.inference.spend()?;
    let scope = self.type_scope(signature.block);
    let mut args = vec![];
    for param in &params.params {
      let ty = argument(self, scope, param);
      if signature.class.is_some() {
        args.push(ty.clone());
      }
      self.bind_type(scope, param.name.to_id(), ty);
    }
    let scope = match (signature.class, signature.inherited) {
      (Some(class), Some(base)) => self.constructor_scope(class, scope, base)?,
      _ => scope,
    };
    let result = match signature.class {
      Some(class) => Some(self.instance(class, args)),
      None if signature.annotation.is_none() && signature.body.is_some() => {
        // The types in the body belong to the type parameters.
        let ty = self.own_return_type(function);
        Some(ty.and_then(|ty| self.with_arguments(&ty, scope)))
      }
      None => None,
    };
    let constructor = signature.class.is_some();
    let function = self.inference.add_signature(Signature {
      block: scope,
      result,
      type_params: None,
      ..signature
    });
    if constructor {
      self.constructor_defaults(function);
    }
    Some(function)
  }

  /// The type of `f<"a">`, which only has the signatures for these type arguments, but all other members of the value.
  pub(super) fn instantiated_value(&mut self, ty: &Type, args: &[Option<Type>]) -> Option<Type> {
    if ty.is_any() {
      return Some(Type::Any);
    }
    if let Type::Union(types) = ty.plain() {
      let types: Vec<_> = types.iter().map(|ty| self.instantiated_value(ty, args)).collect();
      return Type::union(types);
    }
    let mut functions = [vec![], vec![]];
    for (kind, functions) in [SignatureKind::Call, SignatureKind::Construct]
      .into_iter()
      .zip(&mut functions)
    {
      for function in self.signatures_of(ty, kind)? {
        let signature = self.inference.functions[function].clone();
        if signature.type_params.is_none() || !accepts_type_arguments(&signature, Some(args)) {
          continue;
        }
        functions.push(self.applied_signature(function, |symbols, scope, param| {
          let params = &signature.type_params?.params;
          let index = params
            .iter()
            .position(|other| other.name.to_id() == param.name.to_id())?;
          match args.get(index) {
            Some(ty) => ty.clone(),
            None => symbols.type_of(scope, param.default.as_deref()?),
          }
        })?);
      }
    }
    let [calls, constructs] = functions;
    if let (Type::Function(_), [function]) = (ty.plain(), calls.as_slice()) {
      return Some(Type::Function(*function));
    }
    let scope = self.object_of(ty)?;
    Some(self.shape(Shape {
      bases: vec![(0, Base::Object(scope))],
      calls,
      constructs,
      is_instantiated: true,
      ..Shape::object()
    }))
  }

  /// The type `ReturnType<F>` or `InstanceType<F>`, which belongs to the last one of several signatures.
  pub(super) fn result_type(&mut self, ty: &Type, kind: SignatureKind) -> Option<Type> {
    let mut types = vec![];
    for ty in ty.members() {
      types.push(match ty {
        ty if ty.is_any() => Some(Type::Any),
        ty => {
          let function = self.signatures_of(ty, kind)?.last().copied()?;
          let function = self.base_signature(function)?;
          self.return_type(function)
        }
      });
    }
    Type::union(types)
  }

  /// The type of the objects of a class from the library if a program extends it without type arguments.
  pub(super) fn constructed_type(&mut self, name: &Atom) -> Option<Type> {
    let functions = self.signatures_of(&Type::Global(name.clone()), SignatureKind::Construct)?;
    let has_defaults = |function: &usize| {
      let params = self.inference.functions[*function].type_params;
      let mut params = params.iter().flat_map(|params| &params.params);
      params.all(|param| param.default.is_some())
    };
    let function = functions.into_iter().find(has_defaults)?;
    let function = self.applied_signature(function, |symbols, scope, param| {
      symbols.type_of(scope, param.default.as_deref()?)
    })?;
    self.return_type(function)
  }

  /// The type of a rest parameter if only a comparison with all arguments together tells whether it accepts them: several
  /// lists, or one that goes on after a rest element.
  pub(super) fn rest_list(&mut self, signature: &Signature<'a>) -> Option<Type> {
    if let Some(lists) = self.rest_union(signature) {
      return Some(lists);
    }
    let has_end = self.arguments(signature)?.has_end;
    let param = signature.params.last().filter(|_| has_end)?;
    self.parameter_type(signature, param)
  }

  /// The list of the parameters of a function from an index on, for a rest parameter that starts there.
  pub(super) fn rest_of_parameters(&mut self, function: usize, start: usize) -> Option<Type> {
    let signature = self.inference.functions[function].clone();
    let position = signature.params.len().saturating_sub(1);
    if let Some(param) = signature
      .params
      .last()
      .filter(|param| param.is_rest && start >= position)
    {
      let ty = self.parameter_type(&signature, param)?;
      // Unlike a tuple, an array and a choice of several lists do not become single parameters.
      let is_whole = match ty.plain() {
        Type::Object(scope) => self
          .inference
          .shapes
          .get(scope)
          .is_some_and(|shape| shape.kind == Kind::Array),
        Type::Union(_) => true,
        _ => false,
      };
      if is_whole {
        return Some(if start == position {
          ty
        } else {
          let element = self.element(&ty);
          self.shape(Shape::array(element))
        });
      }
    }
    let list = self.parameter_list(function)?;
    self.rest(&list, start)
  }

  /// A rest parameter with several possible tuples is a choice of argument lists, not an array of their elements.
  pub(super) fn rest_union(&mut self, signature: &Signature<'a>) -> Option<Type> {
    let param = signature.params.last().filter(|param| param.is_rest)?;
    let ty = self.parameter_type(signature, param)?;
    matches!(&ty, Type::Union(types) if !types.is_empty()).then_some(ty)
  }

  pub(super) fn has_empty_alternative(&mut self, function: usize) -> Option<bool> {
    let signature = self.inference.functions[function].clone();
    if signature.params.len() != 1 || self.rest_union(&signature).is_none() {
      return Some(false);
    }
    let empty = self.shape(Shape::tuple([]));
    let lists = self.parameter_list(function)?;
    self.is_assignable(&empty, &lists)
  }

  /// The type of the first argument that a function expects, for a comparison with `infer`. The outer option is none if
  /// that is not known, and the inner one if there is none.
  pub(super) fn first_argument(&mut self, function: usize) -> Option<Option<Type>> {
    let function = self.base_signature(function)?;
    let signature = self.inference.functions[function].clone();
    if signature.params.len() == 1
      && let Some(lists) = self.rest_union(&signature)
    {
      let mut types = vec![];
      for list in lists.members() {
        let Type::Object(scope) = list.plain() else { return None };
        types.push(match self.find_property(*scope, &"0".into()) {
          Property::Known(ty) => Some(ty),
          // The library uses `[]` for a call without the argument.
          Property::Missing if self.is_library_block(signature.block) => continue,
          Property::Missing => Some(Type::fixed(Literal::Undefined)),
          Property::Unknown => None,
        });
      }
      return Type::union(types).map(Some);
    }
    match self.arguments(&signature)?.at(0) {
      Some(ty) => ty.map(Some),
      None => Some(None),
    }
  }

  /// Compares two signatures as TypeScript does. `callback` tells that they are parameters of other ones, which it
  /// compares in the other direction.
  fn is_assignable_signature(&mut self, source: usize, target: usize, callback: Option<Callback>) -> Option<bool> {
    let comparison = Comparison::Functions(source, target, callback, self.inference.is_target_part);
    self.compared(comparison, |symbols| {
      symbols.nested(|symbols| symbols.nested_assignable_signature(source, target, callback))
    })
  }

  fn nested_assignable_signature(&mut self, source: usize, target: usize, callback: Option<Callback>) -> Option<bool> {
    if source == target {
      return Some(true);
    }
    let (from, to) = (
      self.inference.functions[source].clone(),
      self.inference.functions[target].clone(),
    );
    if from.is_abstract && !to.is_abstract {
      return Some(false);
    }
    if self.accepts_functions(target) {
      return Some(true);
    }
    if from.type_params.is_some() || to.type_params.is_some() {
      return None;
    }
    self.use_result(target);
    let (receivers, result) = ([self.receiver(&from), self.receiver(&to)], self.return_type(target));
    let lists = [self.rest_list(&from), self.rest_list(&to)];
    let compare_lists = lists.iter().any(Option::is_some);
    if let Some(list) = lists.iter().flatten().next() {
      // A list of parameters that is a type parameter tells less.
      self.mark(list, false);
    }
    let (arguments, expected) = match self.open_lists(&from, &to) {
      Some(lists) => lists,
      None => (self.arguments(&from)?, self.arguments(&to)?),
    };
    let required = if self.inference.relation == Relation::StrictSubtype {
      // Of two functions, the one with fewer parameters is the subtype.
      arguments.count()
    } else {
      arguments.required()
    };
    if expected.rest.is_none() && required > expected.count() {
      return Some(false);
    }
    // The parameters of a method can also have more special types.
    let is_strict = callback.is_none() && !to.is_method;
    let mut results = vec![];
    if let [Some(source), Some(target)] = receivers
      && !source
        .as_ref()
        .is_some_and(|ty| ty.is_same(&Type::fixed(Literal::Void)))
    {
      results.push(self.is_assignable_parameter(source, target, !is_strict));
    }
    let has_open_list = self.open_lists(&from, &to).is_some();
    let count = if has_open_list {
      arguments.count()
    } else if compare_lists && arguments.count() > 0 && expected.count() > 0 {
      if !(expected.list.is_empty()
        && expected
          .rest
          .as_ref()
          .and_then(Option::as_ref)
          .is_some_and(Type::is_any))
      {
        let accepted = self.parameter_list(source);
        let supplied = self.parameter_list(target);
        results.push(self.is_assignable_parameter(accepted, supplied, !is_strict && callback.is_none()));
      }
      0
    } else {
      arguments.count().max(expected.count())
    };
    for index in 0..count {
      let (Some(source), Some(target)) = (arguments.at(index), expected.at(index)) else {
        break;
      };
      let functions = if callback.is_none() {
        self.callbacks(&source, &target)
      } else {
        Some(None)
      };
      let Some(functions) = functions else {
        results.push(None);
        continue;
      };
      results.push(match functions {
        Some([source, target]) => {
          let callback = if is_strict {
            Callback::Strict
          } else {
            Callback::Bivariant
          };
          self.is_assignable_signature(target, source, Some(callback))
        }
        None => self.is_assignable_parameter(source, target, !is_strict && callback.is_none()),
      });
    }
    // Any function can stand for one whose result nobody uses.
    if !result
      .as_ref()
      .is_some_and(|ty| ty.is_any() || ty.is_same(&Type::fixed(Literal::Void)))
    {
      if results.iter().all(|result| *result == Some(true)) {
        self.use_result(source);
      }
      results.push(match self.predicate(&to) {
        Some(expected) => self.has_predicate(source, &expected),
        None => match (self.return_type(source), result) {
          (Some(source), Some(target)) => match self.is_assignable(&source, &target) {
            Some(false) if callback == Some(Callback::Bivariant) => self.is_assignable(&target, &source),
            result => result,
          },
          _ => None,
        },
      });
    }
    all(results)
  }

  /// The parameters of two functions with as many parameters, if the list after the last ones depends on a type parameter.
  /// The list then counts as one parameter.
  fn open_lists(&mut self, source: &Signature<'a>, target: &Signature<'a>) -> Option<(Arguments, Arguments)> {
    if source.params.len() != target.params.len() {
      return None;
    }
    let mut lists = vec![];
    for signature in [source, target] {
      let last = signature.params.last().filter(|param| param.is_rest)?;
      let ty = self.parameter_type(signature, last)?;
      let is_open = self.inference.open.is_active && self.is_open(&ty);
      if !is_open && !ty.is_never() {
        return None;
      }
      if lists.is_empty() {
        self.mark(&ty, false);
      }
      let types = signature
        .params
        .iter()
        .map(|param| self.parameter_type(signature, param));
      let list = types.map(|ty| Argument { is_optional: false, ty }).collect();
      lists.push(Arguments {
        choices: vec![],
        has_end: false,
        list,
        required: None,
        rest: None,
      });
    }
    let target = lists.pop()?;
    Some((lists.pop()?, target))
  }

  /// Whether a function with a parameter of the first type accepts an argument of the second one.
  fn is_assignable_parameter(
    &mut self,
    source: Option<Type>,
    target: Option<Type>,
    is_bivariant: bool,
  ) -> Option<bool> {
    let (source, target) = (source?, target?);
    // The order matters for types that contain themselves, because TypeScript stops after some steps.
    let backward = if is_bivariant {
      self.is_assignable(&source, &target)
    } else {
      Some(false)
    };
    if backward == Some(true) {
      return backward;
    }
    any([backward, self.is_assignable(&target, &source)])
  }

  /// The signatures of two parameters that are functions without a test. TypeScript compares other ones like all types.
  /// The outer option is none if that is not known.
  fn callbacks(&mut self, source: &Option<Type>, target: &Option<Type>) -> Option<Option<[usize; 2]>> {
    let (Some(source), Some(target)) = (source, target) else {
      return Some(None);
    };
    // Both can be missing, or none of them.
    let has = |ty: &Type, value: Literal| ty.has(&Type::fixed(value));
    let is_alike = |value: Literal| has(source, value.clone()) == has(target, value);
    if !is_alike(Literal::Null) || !is_alike(Literal::Undefined) {
      return Some(None);
    }
    let functions = [source, target].map(|ty| self.single_signature(ty));
    let [Some(source), Some(target)] = functions else {
      return Some(None);
    };
    let functions = [source, target];
    let has_test = any(functions.map(|function| self.is_test(function)))?;
    Some((!has_test).then_some(functions))
  }

  /// Whether a function declares or implies a test of a parameter or of `this`, also as an assertion.
  fn is_test(&mut self, function: usize) -> Option<bool> {
    let signature = &self.inference.functions[function];
    if let Some(annotation) = signature.annotation {
      return Some(annotation.is_ts_type_predicate());
    }
    if signature.body.is_none() {
      return Some(false);
    }
    let count = signature.params.len();
    let tests = (0..count).map(|index| Some(self.tested_parameter(function, index)?.1.is_some()));
    any(tests.collect::<Vec<_>>())
  }

  /// The signature of a type that has nothing else.
  pub(super) fn single_signature(&self, ty: &Type) -> Option<usize> {
    match ty.without_nullish().plain() {
      Type::Function(function) => Some(*function),
      Type::Object(scope) => {
        let shape = self.inference.shapes.get(scope)?;
        let is_plain = shape.kind == Kind::Object
          && !shape.is_open
          && shape.bases.is_empty()
          && shape.computed.is_empty()
          && shape.constructs.is_empty()
          && shape.indexes.is_empty()
          && shape.names.is_empty();
        match shape.calls.as_slice() {
          [function] if is_plain => Some(*function),
          _ => None,
        }
      }
      _ => None,
    }
  }

  /// The test that a signature declares, e.g. `x is string`. An assertion has no result that anything compares.
  fn predicate(&self, signature: &Signature<'a>) -> Option<Predicate<'a>> {
    self
      .declared_predicate(signature)
      .filter(|predicate| !predicate.is_assertion)
  }

  /// The same, also for an assertion.
  pub(super) fn declared_predicate(&self, signature: &Signature<'a>) -> Option<Predicate<'a>> {
    let TsType::TsTypePredicate(predicate) = signature.annotation? else {
      return None;
    };
    let param = match &predicate.param_name {
      TsThisTypeOrIdent::Ident(id) => {
        let mut params = signature.params.iter();
        Some(params.position(|param| param.name.map(|name| &name.sym) == Some(&id.sym))?)
      }
      TsThisTypeOrIdent::TsThisType(_) => None,
    };
    Some(Predicate {
      block: signature.block,
      is_assertion: predicate.asserts,
      param,
      ty: predicate.type_ann.as_ref().map(|annotation| &*annotation.type_ann),
    })
  }

  /// Whether a function tests the same as another one. TypeScript also finds the test of a function without an
  /// annotation.
  fn has_predicate(&mut self, function: usize, expected: &Predicate<'a>) -> Option<bool> {
    let signature = self.inference.functions[function].clone();
    let ty = match self.predicate(&signature) {
      Some(predicate) if predicate.param != expected.param => return Some(false),
      Some(predicate) => self.type_of(predicate.block, predicate.ty?),
      None if signature.annotation.is_some() || signature.body.is_none() => return Some(false),
      None => {
        let index = expected.param?;
        match self.tested_parameter(function, index)? {
          (tested, Some(ty)) if tested == index => Some(ty),
          _ => return Some(false),
        }
      }
    };
    let expected = self.type_of(expected.block, expected.ty?);
    self.is_assignable(&ty?, &expected?)
  }

  /// The type that a signature asks of `this`. The inner option is an unknown type.
  pub(super) fn receiver(&mut self, signature: &Signature<'a>) -> Option<Option<Type>> {
    Some(match signature.receiver? {
      Some(annotation) => self.type_of(signature.block, annotation),
      None => Some(Type::Any),
    })
  }

  /// Whether a signature accepts all functions, as `(...args: any[]) => any` does.
  pub(super) fn accepts_functions(&mut self, function: usize) -> bool {
    let signature = self.inference.functions[function].clone();
    if signature.type_params.is_some() {
      return false;
    }
    let receiver = self.receiver(&signature);
    let has_any_receiver = receiver.is_none_or(|ty| ty.is_some_and(|ty| ty.is_any()));
    // The result comes last, because reading it can decide about it.
    has_any_receiver
      && signature.params.last().is_some_and(|param| param.is_rest)
      && self.arguments(&signature).is_some_and(|arguments| {
        let rest = arguments.rest.flatten();
        arguments.list.is_empty() && rest.is_some_and(|ty| ty.is_any() || ty.is_never())
      })
      && self
        .return_type(function)
        .is_some_and(|ty| ty.is_any() || ty == Type::Unknown)
  }

  /// The type `Parameters<F>` or `ConstructorParameters<F>`. It is a tuple, even if the function is not known.
  pub(super) fn parameters_type(&mut self, ty: Option<Type>, kind: SignatureKind) -> Option<Type> {
    if let Some(Type::Union(types)) = &ty {
      let types: Vec<_> = types
        .iter()
        .map(|ty| self.parameters_type(Some(ty.clone()), kind))
        .collect();
      return Type::union(types);
    }
    let list = match ty {
      Some(ty) if ty.is_any() => return Some(self.shape(Shape::array(Some(Type::Unknown)))),
      Some(ty) => match self.signatures_of(&ty, kind).as_deref() {
        Some([]) => return Some(Type::never()),
        // TypeScript takes the last one of several.
        Some([.., function]) => {
          let function = self.base_signature(*function);
          let list = function.and_then(|function| self.rest_of_parameters(function, 0));
          // The library reads the list with `infer P`, which cannot be a readonly array there.
          let is_readonly = |ty: &Type| matches!(ty, Type::Object(_)) && !self.is_mutable_list(ty);
          if (list.iter().flat_map(|list| list.members())).any(is_readonly) {
            return Some(Type::never());
          }
          match self.has_open_defaults(function) {
            Some(false) => list,
            Some(true) => {
              let accepted = list.clone().map(|list| vec![list, Type::never()]);
              return Some(Type::deferred(list, accepted));
            }
            None => return None,
          }
        }
        None => None,
      },
      None => None,
    };
    list.or_else(|| {
      Some(self.shape(Shape {
        is_open: true,
        kind: Kind::Tuple,
        ..Default::default()
      }))
    })
  }

  /// Whether the type of a parameter with a default value depends on `this`, which can be an object of a derived class. The
  /// result is none if that is not known.
  fn has_open_defaults(&mut self, function: Option<usize>) -> Option<bool> {
    let signature = self.inference.functions[function?].clone();
    let mut results = vec![];
    for param in &signature.params {
      let (Some(init), None) = (param.initializer, param.annotation) else {
        continue;
      };
      results.push(match &param.inferred {
        Some(ty) => self.has_receiver(ty),
        None => (!mentions_receiver(init)).then_some(false),
      });
    }
    any(results)
  }

  /// Whether a type has a part that is the type of `this` in a constructor, if that is known.
  pub(super) fn has_receiver(&mut self, ty: &Type) -> Option<bool> {
    let has_receiver = |ty: &Type| matches!(ty, Type::This(_));
    if self.inference.initializer_receivers.values().any(has_receiver) {
      self.nested(|symbols| symbols.has_nested_receiver(ty, &mut HashSet::new()))
    } else {
      Some(false)
    }
  }

  /// The same for `this` in the methods of a class.
  pub(super) fn mentions_receiver_type(&mut self, ty: &Type) -> Option<bool> {
    self.nested(|symbols| symbols.has_nested_receiver(ty, &mut HashSet::new()))
  }

  fn has_nested_receiver(&mut self, ty: &Type, visited: &mut HashSet<Type>) -> Option<bool> {
    let types: Vec<Option<Type>> = match ty {
      Type::Branded(_, scope) => vec![Some(Type::Object(*scope))],
      Type::Deferred(deferred) => vec![deferred.limit.clone()],
      Type::Function(function) if visited.insert(ty.clone()) => {
        let signature = self.inference.functions[*function].clone();
        // A method that remembers its object has no `this` left.
        let is_bound = signature
          .object
          .as_ref()
          .is_some_and(|object| !matches!(object, Type::This(_)));
        if signature.type_params.is_some() || is_bound {
          return Some(false);
        }
        let params = signature.params.iter();
        let mut types: Vec<_> = params
          .filter(|param| param.annotation.is_some() || param.initializer.is_some())
          .map(|param| self.parameter_type(&signature, param))
          .collect();
        let result = self.own_return_type(*function);
        if result.is_none() && signature.annotation.is_none() {
          let body = signature.body?;
          return if body_mentions_receiver(body) {
            None
          } else {
            Some(false)
          };
        }
        types.push(result);
        types
      }
      Type::Library(library) => library.args.clone(),
      Type::Object(scope) if visited.insert(ty.clone()) => {
        let shape = self.inference.shapes.get(scope)?;
        if shape.has_receiver {
          return Some(true);
        }
        if shape.is_instance || shape.is_interface || shape.class.is_some() {
          let object = self.inference.generic_objects.get(scope);
          let args = object.map(|(_, args)| args.clone()).unwrap_or_default();
          let results = args
            .into_iter()
            .flatten()
            .map(|ty| self.has_nested_receiver(&ty, visited));
          return any(results.collect::<Vec<_>>());
        }
        if visited.len() > MAX_TYPES {
          return None;
        }
        let functions: Vec<_> = shape.calls.iter().chain(&shape.constructs).copied().collect();
        let mut types: Vec<_> = shape.element.iter().cloned().collect();
        let tail = shape.tail.iter().flat_map(|tail| tail.ends.iter().chain([&tail.rest]));
        types.extend(tail.cloned());
        let names: Vec<_> = shape.names.keys().cloned().collect();
        types.extend(functions.into_iter().map(|function| Some(Type::Function(function))));
        types.extend(names.iter().map(|name| self.property(*scope, name)));
        types
      }
      Type::Opaque(ty) => vec![Some((**ty).clone())],
      Type::This(_) => return Some(true),
      Type::Union(types) => types.iter().cloned().map(Some).collect(),
      Type::Waiting(_) => match self.waited_value(ty) {
        Some(WaitingValue::Accessed(object, key)) => vec![Some(object), Some(key)],
        Some(WaitingValue::Both(types)) => types.into_iter().map(Some).collect(),
        Some(
          WaitingValue::Awaited(ty)
          | WaitingValue::Flat(ty, _)
          | WaitingValue::Intersection(ty, _)
          | WaitingValue::Keys(ty)
          | WaitingValue::Uninferred(ty),
        ) => vec![Some(ty)],
        None => return Some(false),
      },
      _ => return Some(false),
    };
    let results = types
      .into_iter()
      .flatten()
      .map(|ty| self.has_nested_receiver(&ty, visited));
    any(results.collect::<Vec<_>>())
  }

  pub(super) fn parameter_type(&mut self, signature: &Signature<'a>, param: &Parameter<'a>) -> Option<Type> {
    let ty = self.declared_parameter_type(signature, param)?;
    match &signature.object {
      Some(object) if self.inference.has_receivers && self.mentions_receiver_type(&ty)? => {
        self.with_receiver(&ty, object)
      }
      _ => Some(ty),
    }
  }

  /// Preserve optional pattern members when the body needs ordinary flow analysis.
  fn default_parameter_type(&mut self, block: usize, pattern: &'a Pat, value: &'a Expr) -> Option<Type> {
    let expected = self.pattern_type(block, pattern, false);
    let input = self.initializer(block, value, Some(expected.clone()))?.widen();
    let (Some(Type::Object(context)), Type::Object(scope)) = (expected, &input) else {
      return Some(input);
    };
    let mut shape = self.inference.shapes.get(scope)?.clone();
    match pattern {
      Pat::Array(array) if shape.kind == Kind::Tuple && shape.tail.is_none() => {
        let Some(last) = array.elems.iter().rposition(|pat| matches!(pat, Some(Pat::Assign(_)))) else {
          return Some(input);
        };
        if last >= MAX_ELEMENTS {
          return None;
        }
        for index in shape.names.len()..=last {
          let key = Atom::from(index.to_string());
          let ty = Type::optional(self.property(context, &key));
          shape.names.insert(key, Field::Known(ty));
          shape.optional += 1;
        }
      }
      Pat::Object(object) if shape.is_literal => {
        for prop in &object.props {
          let key = match prop {
            ObjectPatProp::Assign(a) if a.value.is_some() => a.key.sym.clone(),
            ObjectPatProp::KeyValue(pair) if pair.value.is_assign() => {
              let Names::Known(name) = self.object_key(block, &pair.key) else {
                continue;
              };
              name
            }
            _ => continue,
          };
          shape.optionals.insert(key.clone());
          shape
            .names
            .entry(key.clone())
            .or_insert_with(|| Field::Known(Type::optional(self.property(context, &key))));
        }
      }
      _ => return Some(input),
    }
    Some(self.shape(shape))
  }

  fn declared_parameter_type(&mut self, signature: &Signature<'a>, param: &Parameter<'a>) -> Option<Type> {
    if let Some(ty) = &param.inferred {
      return Some(ty.clone());
    }
    match param.annotation {
      Some(annotation) => self.type_of(signature.block, annotation),
      None
        if let Some(body) = signature.body
          && let Some(parent) = self.generic_block(signature.block) =>
      {
        let index = signature.params.iter().position(|other| std::ptr::eq(other, param))?;
        let function = self.inference.add_function(parent, body);
        let own = self.inference.functions[function].clone();
        let ty = self.declared_parameter_type(&own, own.params.get(index)?)?;
        self.with_arguments(&ty, signature.block)
      }
      None if let Some(value) = param.initializer => {
        if let Some(body) = signature.body {
          let index = signature.params.iter().position(|other| std::ptr::eq(other, param))?;
          if let Some(ty) = self.contextual_default(body.address(), index, signature.block, value) {
            return ty;
          }
        }
        if let Some(pattern) = param.pattern {
          self.default_parameter_type(signature.block, pattern, value)
        } else {
          self.expression_type(signature.block, value).map(Type::widen)
        }
      }
      None if let Some(body) = signature.body => {
        // The place of the function can tell the type.
        let index = signature.params.iter().position(|other| std::ptr::eq(other, param))?;
        if param.is_rest {
          self.contextual_rest(body.address(), index)
        } else {
          self.contextual_parameter(body.address(), index)
        }
      }
      None => Some(Type::Any),
    }
  }

  pub(super) fn parameter_list(&mut self, function: usize) -> Option<Type> {
    let signature = self.inference.functions[function].clone();
    if signature.type_params.is_some() {
      return None;
    }
    if self.rest_list(&signature).is_none()
      && let Some(arguments) = self.arguments(&signature)
    {
      // The last parameters with the type `void` are optional, too.
      let required = arguments.required();
      let kind = |index| {
        if index < required {
          ElementKind::Required
        } else {
          ElementKind::Optional
        }
      };
      let list = arguments.list.into_iter().enumerate();
      let elements = list.map(|(index, argument)| Element::new(kind(index), argument.ty));
      let rest = arguments.rest.map(|ty| Element::new(ElementKind::Rest, ty));
      return self.tuple(elements.chain(rest).map(Part::Element).collect(), false);
    }
    let mut parts = vec![];
    for param in &signature.params {
      let ty = self.parameter_type(&signature, param);
      parts.push(if param.is_rest {
        Part::Spread(ty?)
      } else if param.is_optional {
        Part::Element(Element::new(ElementKind::Optional, ty))
      } else {
        Part::Element(Element::new(ElementKind::Required, ty))
      });
    }
    self.tuple(parts, false)
  }

  /// The types at the positions of several lists. The last one also counts for all further positions.
  fn element_types(&mut self, lists: &Type) -> Vec<Option<Type>> {
    let shapes = lists.members().iter().filter_map(|list| match list.plain() {
      Type::Object(scope) => self.inference.shapes.get(scope),
      _ => None,
    });
    let tuples = shapes.filter(|shape| shape.kind == Kind::Tuple);
    let count = tuples.map(|shape| shape.names.len()).max().unwrap_or(0);
    if count * lists.members().len() > MAX_ELEMENTS {
      return vec![None];
    }
    let elements = (0..=count).map(|index| self.element_at(lists, index));
    elements.collect()
  }

  /// The types of the parameters, if the number of them is known.
  pub(super) fn arguments(&mut self, signature: &Signature<'a>) -> Option<Arguments> {
    let mut arguments = Arguments {
      has_end: false,
      list: vec![],
      required: signature.required,
      rest: None,
      choices: vec![],
    };
    for param in &signature.params {
      let ty = self.parameter_type(signature, param);
      if !param.is_rest {
        let ty = if param.is_optional { Type::optional(ty) } else { ty };
        arguments.list.push(Argument {
          is_optional: param.is_optional,
          ty,
        });
        continue;
      }
      let ty = ty?;
      let scope = match ty.plain() {
        Type::Object(scope) => *scope,
        Type::Union(types) if !types.is_empty() => {
          // Any of the lists can have the arguments.
          arguments.rest = Some(self.element(&ty));
          arguments.choices = self.element_types(&ty);
          continue;
        }
        ty if ty.is_any() || ty.is_never() => {
          arguments.rest = Some(Some(ty.clone()));
          continue;
        }
        _ => return None,
      };
      for element in self.list_elements(scope)? {
        if let Some(rest) = arguments.rest.take() {
          arguments.has_end = true;
          arguments.rest = Some(Type::union([rest, element.ty]));
          continue;
        }
        match element.kind {
          ElementKind::Rest => arguments.rest = Some(element.ty),
          kind => arguments.list.push(Argument {
            is_optional: kind == ElementKind::Optional,
            ty: element.ty,
          }),
        }
      }
    }
    Some(arguments)
  }
}
