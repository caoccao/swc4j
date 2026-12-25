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
//! In which direction TypeScript compares the arguments of two types with the same generic declaration. It finds that out with
//! the declaration, and only if the arguments tell nothing, the members of the types decide.

use std::rc::Rc;

use swc_ecma_ast::*;

use super::annotations::without_parens;
use super::arguments::is_key_type;
use super::calls::uses_any;
use super::declarations::{FunctionBody, Kind, TypeName, pattern_annotation};
use super::library_declarations::{Declaration, declaration};
use super::lists::ElementKind;
use super::signatures::SignatureKind;
use super::substitution::{WaitingType, WaitingValue};
use super::types::{Literal, Type};
use crate::symbols::Symbols;

/// How a type changes with one of its type parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Variance {
  /// Whether the type for a wider argument belongs to the one for a narrower argument.
  backward: bool,
  /// Whether the type for a narrower argument belongs to the one for a wider argument.
  forward: bool,
  /// Whether the members also count, because the arguments do not tell everything.
  is_unreliable: bool,
  /// Whether the type parameter changes anything.
  is_used: bool,
}

/// The variances of a declaration while they are computed, and after that.
#[derive(Clone)]
pub(crate) enum Variances {
  Current,
  Known(Option<Rc<[Variance]>>),
}

impl Variance {
  const BIVARIANT: Self = Self {
    backward: true,
    ..Self::COVARIANT
  };
  const CONTRAVARIANT: Self = Self {
    forward: false,
    ..Self::BIVARIANT
  };
  const COVARIANT: Self = Self {
    backward: false,
    forward: true,
    is_unreliable: false,
    is_used: true,
  };
  const INVARIANT: Self = Self {
    forward: false,
    ..Self::COVARIANT
  };
  const UNUSED: Self = Self {
    is_used: false,
    ..Self::BIVARIANT
  };

  fn and(self, other: Self) -> Self {
    Self {
      backward: self.backward && other.backward,
      forward: self.forward && other.forward,
      is_unreliable: self.is_unreliable || other.is_unreliable,
      is_used: self.is_used || other.is_used,
    }
  }

  /// One direction is enough, e.g. for a parameter of a method.
  fn either(self) -> Self {
    let is_related = self.backward || self.forward;
    Self {
      backward: is_related,
      forward: is_related,
      ..self
    }
  }

  fn reversed(self) -> Self {
    Self {
      backward: self.forward,
      forward: self.backward,
      ..self
    }
  }

  /// The variance of `A<B<T>>` in `T`, if this is the one of `B` and the other one belongs to `A`.
  fn within(self, outer: Self) -> Self {
    if !self.is_used || !outer.is_used {
      return Self::UNUSED;
    }
    let ty = match (outer.forward, outer.backward) {
      (true, true) => self.either(),
      (true, false) => self,
      (false, true) => self.reversed(),
      (false, false) => self.and(self.reversed()),
    };
    Self {
      is_unreliable: self.is_unreliable || outer.is_unreliable,
      ..ty
    }
  }

  fn unreliable(self) -> Self {
    Self {
      is_unreliable: self.is_used,
      ..self
    }
  }
}

/// How TypeScript compares the parameters of functions.
#[derive(Clone, Copy, PartialEq)]
enum Strictness {
  /// A function that is a parameter of a method.
  BivariantCallback,
  /// A method, or a constructor.
  Method,
  Strict,
  /// A function that is a parameter of another function.
  StrictCallback,
}

impl Strictness {
  /// The one for a parameter that is a function itself.
  fn of_callback(self) -> Option<Self> {
    match self {
      Self::BivariantCallback | Self::StrictCallback => None,
      Self::Method => Some(Self::BivariantCallback),
      Self::Strict => Some(Self::StrictCallback),
    }
  }
}

/// The type of a parameter that is a single function.
enum Callback<'a> {
  Known(usize),
  Written(&'a TsFnType),
}

fn merged(variances: impl IntoIterator<Item = Option<Variance>>) -> Option<Variance> {
  let mut merged = Variance::UNUSED;
  for variance in variances {
    merged = merged.and(variance?);
  }
  Some(merged)
}

/// The variances of the generic aliases of the library, which most of them get from a mapped or a conditional type.
fn library_variances(name: &str) -> Option<Vec<Variance>> {
  const BIVARIANT: Variance = Variance::BIVARIANT;
  const CONTRAVARIANT: Variance = Variance::CONTRAVARIANT;
  const COVARIANT: Variance = Variance::COVARIANT;
  const INVARIANT: Variance = Variance::INVARIANT;
  Some(match name {
    "Array" | "Capitalize" | "Lowercase" | "NoInfer" | "NonNullable" | "ReadonlyArray" | "Uncapitalize"
    | "Uppercase" => {
      vec![COVARIANT]
    }
    "ConstructorParameters" | "InstanceType" | "Parameters" | "ReturnType" => vec![BIVARIANT],
    "Exclude" | "Extract" => vec![COVARIANT, INVARIANT],
    "Omit" => vec![COVARIANT.unreliable(), INVARIANT.unreliable()],
    "Partial" | "Readonly" => vec![COVARIANT.unreliable()],
    "Pick" => vec![COVARIANT, CONTRAVARIANT.unreliable()],
    "Record" => vec![CONTRAVARIANT.unreliable(), COVARIANT],
    "Required" => vec![INVARIANT.unreliable()],
    name => match declaration(name)? {
      Declaration::Interface(interface) => {
        let params = interface.type_params.iter().flat_map(|params| &params.params);
        // The table only tells what differs from the usual direction.
        let variances = params.map(|param| match (param.is_in, param.is_out) {
          (false, _) => COVARIANT,
          (true, false) => BIVARIANT,
          (true, true) => INVARIANT,
        });
        variances.collect()
      }
      Declaration::Alias(_) => return None,
    },
  })
}

/// Whether an alias of the library is a conditional type.
fn is_condition(name: &str) -> bool {
  matches!(
    name,
    "Awaited" | "ConstructorParameters" | "Exclude" | "Extract" | "InstanceType" | "Parameters" | "ReturnType"
  )
}

/// The result of a comparison of type arguments.
pub(super) enum Relationship {
  /// The arguments decide.
  Known(bool),
  /// The members decide.
  Members,
  /// Nothing tells how the declaration uses the arguments.
  Unknown,
}

impl<'a> Symbols<'a> {
  /// Whether the arguments of a generic alias, interface or class belong to other ones for the same declaration.
  pub(super) fn compare_by_variance(
    &mut self,
    id: &Id,
    source: &[Option<Type>],
    target: &[Option<Type>],
    is_part: bool,
  ) -> Relationship {
    let Some(variances) = self.variances(id) else {
      return Relationship::Unknown;
    };
    let [source, target] = [source, target].map(|args| self.complete_arguments(id, args));
    let mut result = Some(true);
    let mut has_void = false;
    for (variance, (source, target)) in variances.iter().zip(source.iter().zip(&target)) {
      if !variance.is_used {
        continue;
      }
      let (Some(source), Some(target)) = (source, target) else {
        result = result.filter(|result| !result);
        continue;
      };
      has_void |= variance.forward && !variance.backward && target.is_same(&Type::fixed(Literal::Void));
      let forward = |symbols: &mut Self| symbols.is_assignable_argument(source, target, is_part);
      let backward = |symbols: &mut Self| symbols.is_assignable_argument(target, source, is_part);
      let is_related = match (variance.forward, variance.backward) {
        (true, false) => forward(self),
        (false, true) => backward(self),
        (true, true) => super::relations::any([backward(self), forward(self)]),
        (false, false) => super::relations::all([forward(self), backward(self)]),
      };
      match is_related {
        Some(true) => {}
        Some(false) => result = Some(false),
        None => result = result.filter(|result| !result),
      }
    }
    let has_members = has_void || variances.iter().any(|variance| variance.is_unreliable);
    match result {
      Some(false) if has_members => Relationship::Members,
      Some(is_related) => Relationship::Known(is_related),
      None => Relationship::Unknown,
    }
  }

  /// The arguments of an alias, also the ones that the program leaves out.
  fn complete_arguments(&mut self, id: &Id, args: &[Option<Type>]) -> Vec<Option<Type>> {
    let mut args = args.to_vec();
    if let Some(TypeName::Alias(block, alias)) = self.inference.type_names.get(id)
      && let Some(params) = &alias.type_params
      && args.len() < params.params.len()
    {
      let scope = self.apply(*block, params, &args);
      let rest = params.params[args.len()..].iter();
      args.extend(rest.map(|param| self.type_argument(scope, &param.name.to_id()).flatten()));
    }
    args
  }

  /// The variances of the type parameters of a declaration. The name of a class is the one of its first type parameter.
  fn variances(&mut self, id: &Id) -> Option<Rc<[Variance]>> {
    match self.inference.variances.get(id) {
      Some(Variances::Known(variances)) => return variances.clone(),
      // TypeScript only counts the uses outside of the recursion.
      Some(Variances::Current) => return Some(Rc::new([])),
      None => {}
    }
    self.inference.variances.insert(id.clone(), Variances::Current);
    let variances = self.declaration(|symbols| symbols.declared_variances(id)).map(Rc::from);
    let known = Variances::Known(variances.clone());
    self.inference.variances.insert(id.clone(), known);
    variances
  }

  fn declared_variances(&mut self, id: &Id) -> Option<Vec<Variance>> {
    let class = self.inference.class_of_parameter.get(id).copied();
    let class = class.or_else(|| match self.inference.type_names.get(id) {
      Some(TypeName::Interface(scope)) => self.inference.merged_classes.get(scope).copied(),
      _ => None,
    });
    let params = match (class, self.inference.type_names.get(id)) {
      (Some(class), _) => *self.inference.class_params.get(&class)?,
      (None, Some(TypeName::Alias(_, alias))) => alias.type_params.as_deref()?,
      (None, Some(TypeName::Interface(scope))) => {
        let declarations = self.inference.interfaces.get(scope)?;
        declarations.first()?.1.type_params.as_deref()?
      }
      _ => return None,
    };
    let mut variances = vec![];
    for (index, param) in params.params.iter().enumerate() {
      variances.push(match (param.is_in, param.is_out) {
        (true, true) => Variance::INVARIANT,
        (true, false) => Variance::CONTRAVARIANT,
        (false, true) => Variance::COVARIANT,
        (false, false) => self.declared_variance(id, class, params, index)?,
      });
    }
    Some(variances)
  }

  fn declared_variance(
    &mut self,
    id: &Id,
    class: Option<usize>,
    params: &'a TsTypeParamDecl,
    index: usize,
  ) -> Option<Variance> {
    if let Some(class) = class {
      return self.variance_of_class(class, &params.params[index].name.to_id());
    }
    match *self.inference.type_names.get(id)? {
      TypeName::Alias(block, alias) => {
        let scope = self.parameter_scope(block, params);
        self.variance_of(scope, &alias.type_ann, &params.params[index].name.to_id())
      }
      TypeName::Interface(scope) => {
        let mut variances = vec![];
        for (block, interface) in self.inference.interfaces.get(&scope)?.clone() {
          // Each declaration has type parameters of its own.
          let params = interface.type_params.as_deref()?;
          let name = params.params.get(index)?.name.to_id();
          let scope = self.parameter_scope(block, params);
          for base in &interface.extends {
            let args = base.type_args.as_deref().map_or(&[][..], |args| &args.params);
            variances.push(match &*base.expr {
              Expr::Ident(base) => self.variance_of_reference(scope, base, args, &name),
              _ => (!args.iter().any(|arg| uses_any(arg, std::slice::from_ref(&name)))).then_some(Variance::UNUSED),
            });
          }
          variances.push(self.variance_of_members(scope, &interface.body.body, &name));
        }
        merged(variances)
      }
      TypeName::Parameter(..) => None,
    }
  }

  fn variance_of_class(&mut self, class: usize, name: &Id) -> Option<Variance> {
    let (block, declared) = *self.inference.classes.get(&class)?;
    let instance = *self.inference.instances.get(&class)?;
    let scope = self.parameter_scope(block, self.inference.class_params.get(&class).copied()?);
    let mut variances = vec![];
    if let Some(args) = &declared.super_type_params {
      variances.push(match declared.super_class.as_deref() {
        Some(Expr::Ident(base)) => self.variance_of_reference(scope, base, &args.params, name),
        _ => (!args.params.iter().any(|arg| uses_any(arg, std::slice::from_ref(name)))).then_some(Variance::UNUSED),
      });
    }
    let own = Type::Object(instance);
    // The type of a member without a written one.
    let inferred = |symbols: &mut Self, key: &PropName| {
      let ty = match key {
        PropName::Ident(key) => symbols.member(&own, &key.sym)?,
        PropName::Str(key) => symbols.member(&own, &key.value.as_str()?.into())?,
        _ => return None,
      };
      symbols.variance_of_type(&ty, name)
    };
    for member in &declared.body {
      variances.push(match member {
        ClassMember::AutoAccessor(accessor) if !accessor.is_static => match (&accessor.type_ann, &accessor.key) {
          (Some(ty), _) => self.variance_of(scope, &ty.type_ann, name),
          (None, Key::Public(key)) => inferred(self, key),
          (None, Key::Private(_)) => None,
        },
        ClassMember::ClassProp(prop) if !prop.is_static => match &prop.type_ann {
          Some(ty) => self.variance_of(scope, &ty.type_ann, name),
          None => inferred(self, &prop.key),
        },
        ClassMember::Constructor(constructor) => {
          let mut variances = vec![];
          for param in &constructor.params {
            let ParamOrTsParamProp::TsParamProp(param) = param else {
              continue;
            };
            let annotation = match &param.param {
              TsParamPropParam::Ident(id) => id.type_ann.as_deref(),
              TsParamPropParam::Assign(assign) => assign.left.as_ident().and_then(|id| id.type_ann.as_deref()),
            };
            variances.push(match annotation {
              Some(ty) => self.variance_of(scope, &ty.type_ann, name),
              // The value of such a property can only be a constant.
              None => Some(Variance::UNUSED),
            });
          }
          merged(variances)
        }
        ClassMember::Method(method) if !method.is_static => {
          let function = &*method.function;
          let written = function.return_type.is_some()
            && function
              .params
              .iter()
              .all(|param| pattern_annotation(&param.pat).is_some());
          match method.kind {
            MethodKind::Method if !written => {
              let function = self.inference.add_function(block, FunctionBody::Function(function));
              self.variance_of_signature(function, name, Strictness::Method)
            }
            MethodKind::Getter if !written => inferred(self, &method.key),
            MethodKind::Setter => {
              let annotation = function.params.first().and_then(|param| pattern_annotation(&param.pat));
              annotation.map_or(Some(Variance::UNUSED), |ty| self.variance_of(scope, ty, name))
            }
            kind => {
              let result = function.return_type.as_ref().map(|ty| &*ty.type_ann);
              if kind == MethodKind::Getter {
                self.variance_of(scope, result?, name)
              } else {
                let receiver = function.this_param.as_deref().and_then(|id| id.type_ann.as_deref());
                let receiver = receiver.map(|ty| FnParam::Receiver(&ty.type_ann));
                let params = function.params.iter().map(|param| FnParam::Pattern(&param.pat));
                let params: Vec<_> = receiver.into_iter().chain(params).collect();
                self.variance_of_params(scope, &params, result, name, Strictness::Method)
              }
            }
          }
        }
        ClassMember::PrivateMethod(method) if !method.is_static => {
          let body = FunctionBody::Function(&method.function);
          let function = self.inference.add_function(block, body);
          self.variance_of_signature(function, name, Strictness::Method)
        }
        ClassMember::PrivateProp(prop) if !prop.is_static => match (&prop.type_ann, &prop.value) {
          (Some(ty), _) => self.variance_of(scope, &ty.type_ann, name),
          (None, None) => Some(Variance::UNUSED),
          (None, Some(value)) => {
            let ty = self.expression_type(scope, value)?;
            self.variance_of_type(&ty, name)
          }
        },
        ClassMember::TsIndexSignature(index) if !index.is_static => match &index.type_ann {
          Some(ty) => self.variance_of(scope, &ty.type_ann, name),
          None => Some(Variance::UNUSED),
        },
        _ => Some(Variance::UNUSED),
      });
    }
    merged(variances)
  }

  fn variance_of_members(&mut self, block: usize, members: &'a [TsTypeElement], name: &Id) -> Option<Variance> {
    let mut variances = vec![];
    for member in members {
      let annotation = |ty: &'a Option<Box<TsTypeAnn>>| ty.as_ref().map(|ty| &*ty.type_ann);
      let pats = |params: &'a [TsFnParam]| params.iter().map(FnParam::Written).collect::<Vec<_>>();
      let (params, result, strictness) = match member {
        TsTypeElement::TsCallSignatureDecl(call) => {
          (pats(&call.params), annotation(&call.type_ann), Strictness::Strict)
        }
        TsTypeElement::TsConstructSignatureDecl(construct) => (
          pats(&construct.params),
          annotation(&construct.type_ann),
          Strictness::Strict,
        ),
        TsTypeElement::TsMethodSignature(method) => {
          (pats(&method.params), annotation(&method.type_ann), Strictness::Method)
        }
        TsTypeElement::TsGetterSignature(getter) => (vec![], annotation(&getter.type_ann), Strictness::Strict),
        TsTypeElement::TsIndexSignature(index) => (vec![], annotation(&index.type_ann), Strictness::Strict),
        TsTypeElement::TsPropertySignature(prop) => (vec![], annotation(&prop.type_ann), Strictness::Strict),
        TsTypeElement::TsSetterSignature(setter) => {
          let param = FnParam::Written(&setter.param).annotation();
          variances.push(param.map_or(Some(Variance::UNUSED), |ty| self.variance_of(block, ty, name)));
          continue;
        }
      };
      variances.push(self.variance_of_params(block, &params, result, name, strictness));
    }
    merged(variances)
  }

  fn variance_of_params(
    &mut self,
    block: usize,
    params: &[FnParam<'a>],
    result: Option<&'a TsType>,
    name: &Id,
    strictness: Strictness,
  ) -> Option<Variance> {
    let mut variances = vec![];
    for param in params {
      let Some(annotation) = param.annotation() else {
        continue;
      };
      if !uses_any(annotation, std::slice::from_ref(name)) {
        continue;
      }
      let callback = match (without_parens(annotation), strictness) {
        (TsType::TsFnOrConstructorType(TsFnOrConstructorType::TsFnType(function)), _)
          if !function.type_ann.type_ann.is_ts_type_predicate() =>
        {
          Some(Callback::Written(function))
        }
        (_, Strictness::Method | Strictness::Strict) => {
          let ty = self.type_of(block, annotation);
          let function = ty.and_then(|ty| self.single_signature(&ty));
          let is_test = |function: &usize| {
            let annotation = self.inference.functions[*function].annotation;
            annotation.is_some_and(TsType::is_ts_type_predicate)
          };
          function.filter(|function| !is_test(function)).map(Callback::Known)
        }
        _ => None,
      };
      let variance = match (callback, strictness.of_callback()) {
        (Some(Callback::Written(function)), Some(strictness)) => {
          let params: Vec<_> = function.params.iter().map(FnParam::Written).collect();
          let result = Some(&*function.type_ann.type_ann);
          self
            .variance_of_params(block, &params, result, name, strictness)?
            .reversed()
        }
        (Some(Callback::Known(function)), Some(strictness)) => {
          self.variance_of_signature(function, name, strictness)?.reversed()
        }
        _ if strictness == Strictness::Method => self.variance_of(block, annotation, name)?.either(),
        _ => self.variance_of(block, annotation, name)?.reversed(),
      };
      // A list of parameters that is a type parameter tells less.
      let is_list = param.is_rest() && !matches!(without_parens(annotation), TsType::TsArrayType(_));
      variances.push(Some(if is_list { variance.unreliable() } else { variance }));
    }
    match result {
      Some(result) => self.with_result(variances, block, result, name, strictness),
      None => merged(variances),
    }
  }

  /// The variance of a type that a program writes.
  fn variance_of(&mut self, block: usize, ty: &'a TsType, name: &Id) -> Option<Variance> {
    if !uses_any(ty, std::slice::from_ref(name)) {
      return Some(Variance::UNUSED);
    }
    self.inference.spend()?;
    self.nested(|symbols| symbols.nested_variance(block, ty, name))
  }

  fn nested_variance(&mut self, block: usize, ty: &'a TsType, name: &Id) -> Option<Variance> {
    let is_used = |ty: &TsType| uses_any(ty, std::slice::from_ref(name));
    match ty {
      TsType::TsArrayType(array) => self.variance_of(block, &array.elem_type, name),
      TsType::TsConditionalType(conditional) => {
        if let Some(ty) = self.type_of(block, ty)
          && !matches!(ty, Type::Waiting(_))
        {
          // The condition does not need the argument.
          return self.variance_of_type(&ty, name);
        }
        if is_used(&conditional.extends_type) {
          // TypeScript only compares conditions with the same type here.
          return Some(Variance::INVARIANT);
        }
        let check = self.variance_of(block, &conditional.check_type, name)?;
        if !check.is_used {
          return None;
        }
        let branches = [&conditional.true_type, &conditional.false_type].map(|ty| self.variance_of(block, ty, name));
        Some(merged(branches)?.and(check.either()))
      }
      TsType::TsFnOrConstructorType(function) => {
        let (params, result) = match function {
          TsFnOrConstructorType::TsConstructorType(ty) => (&ty.params, &ty.type_ann),
          TsFnOrConstructorType::TsFnType(ty) => (&ty.params, &ty.type_ann),
        };
        let params: Vec<_> = params.iter().map(FnParam::Written).collect();
        self.variance_of_params(block, &params, Some(&result.type_ann), name, Strictness::Strict)
      }
      TsType::TsIndexedAccessType(access) => {
        if let TsType::TsMappedType(mapped) = without_parens(&access.obj_type) {
          let index = without_parens(&access.index_type);
          let constraint = mapped.type_param.constraint.as_deref().map(without_parens)?;
          let value = mapped.type_ann.as_deref()?;
          if mapped.name_type.is_some() || !is_key_type(index) || !is_key_type(constraint) {
            return None;
          }
          // The type of the values with all keys.
          let variance = self.variance_of(block, value, name)?;
          let has_key = uses_any(value, &[mapped.type_param.name.to_id()]);
          return Some(if has_key {
            variance.and(self.variance_of(block, index, name)?)
          } else {
            variance
          });
        }
        if is_used(&access.obj_type) && !self.is_generic_name(block, &access.obj_type) {
          let ty = self.type_of(block, ty)?;
          return self.variance_of_type(&ty, name);
        }
        let parts = [&access.obj_type, &access.index_type].map(|ty| self.variance_of(block, ty, name));
        merged(parts)
      }
      TsType::TsMappedType(mapped) => {
        let value = match &mapped.type_ann {
          Some(ty) => self.variance_of(block, ty, name)?,
          None => Variance::UNUSED,
        };
        let constraint = mapped.type_param.constraint.as_deref()?;
        if !is_used(constraint) && !mapped.name_type.as_deref().is_some_and(is_used) {
          return Some(value);
        }
        let keys = if mapped.name_type.as_deref().is_some_and(is_used) || mapped.optional == Some(TruePlusMinus::Minus)
        {
          Variance::INVARIANT
        } else {
          self.variance_of(block, constraint, name)?.reversed()
        };
        Some(value.and(keys).unreliable())
      }
      TsType::TsOptionalType(ty) => self.variance_of(block, &ty.type_ann, name),
      TsType::TsParenthesizedType(ty) => self.variance_of(block, &ty.type_ann, name),
      TsType::TsRestType(ty) => self.variance_of(block, &ty.type_ann, name),
      TsType::TsLitType(TsLitType {
        lit: TsLit::Tpl(template),
        ..
      }) => {
        let parts = template.types.iter().map(|ty| self.variance_of(block, ty, name));
        Some(merged(parts.collect::<Vec<_>>())?.unreliable())
      }
      TsType::TsTupleType(tuple) => {
        let elements = tuple.elem_types.iter();
        let elements = elements.map(|element| self.variance_of(block, &element.ty, name));
        merged(elements.collect::<Vec<_>>())
      }
      TsType::TsTypeLit(literal) => self.variance_of_members(block, &literal.members, name),
      TsType::TsTypeOperator(operator) => match operator.op {
        TsTypeOperatorOp::KeyOf if self.is_generic_name(block, &operator.type_ann) => {
          Some(self.variance_of(block, &operator.type_ann, name)?.reversed())
        }
        TsTypeOperatorOp::KeyOf => {
          let ty = self.type_of(block, ty)?;
          self.variance_of_type(&ty, name)
        }
        _ => self.variance_of(block, &operator.type_ann, name),
      },
      TsType::TsTypePredicate(predicate) => match &predicate.type_ann {
        Some(ty) => self.variance_of(block, &ty.type_ann, name),
        None => Some(Variance::UNUSED),
      },
      TsType::TsTypeRef(reference) => {
        if let TsEntityName::Ident(id) = &reference.type_name
          && is_condition(&id.sym)
          && self.is_unresolved(id)
          && let Some(ty) = self.type_of(block, ty)
        {
          // The argument is a type whose parts are known, e.g. in `ReturnType<() => T>`.
          return self.variance_of_type(&ty, name);
        }
        let args = reference.type_params.as_deref().map_or(&[][..], |args| &args.params);
        match &reference.type_name {
          TsEntityName::Ident(id) => self.variance_of_reference(block, id, args, name),
          TsEntityName::TsQualifiedName(qualified) => {
            let namespace = self.namespace_type(block, &qualified.left)?;
            let Type::Object(scope) = namespace else { return None };
            let key = (scope, qualified.right.sym.clone());
            let id = self.inference.exported_types.get(&key)?.clone();
            let args = args.iter().map(|arg| self.variance_of(block, arg, name));
            let args = args.collect::<Option<Vec<_>>>()?;
            let variances = self.variances(&id)?;
            Some(composed(&variances, &args))
          }
        }
      }
      TsType::TsUnionOrIntersectionType(ty) => {
        let (types, is_union) = match ty {
          TsUnionOrIntersectionType::TsIntersectionType(ty) => (&ty.types, false),
          TsUnionOrIntersectionType::TsUnionType(ty) => (&ty.types, true),
        };
        let is_top = |ty: &TsType| match without_parens(ty) {
          TsType::TsKeywordType(keyword) => match keyword.kind {
            TsKeywordTypeKind::TsAnyKeyword => true,
            TsKeywordTypeKind::TsUnknownKeyword => is_union,
            TsKeywordTypeKind::TsNeverKeyword => !is_union,
            _ => false,
          },
          _ => false,
        };
        if types.iter().any(|ty| is_top(ty)) {
          return Some(Variance::UNUSED);
        }
        let types = types.iter().map(|ty| self.variance_of(block, ty, name));
        merged(types.collect::<Vec<_>>())
      }
      _ => None,
    }
  }

  /// Whether a type is the name of a type parameter.
  fn is_generic_name(&self, block: usize, ty: &TsType) -> bool {
    let TsType::TsTypeRef(TsTypeRef {
      type_name: TsEntityName::Ident(id),
      type_params: None,
      ..
    }) = without_parens(ty)
    else {
      return false;
    };
    matches!(self.type_argument(block, &id.to_id()), Some(Some(Type::Parameter(_))))
  }

  /// The variance of a type such as `A<T>`.
  fn variance_of_reference(
    &mut self,
    block: usize,
    reference: &Ident,
    args: &'a [Box<TsType>],
    name: &Id,
  ) -> Option<Variance> {
    let id = reference.to_id();
    if id == *name {
      return Some(Variance::COVARIANT);
    }
    if let Some(ty) = self.type_argument(block, &id) {
      return self.variance_of_type(&ty?, name);
    }
    if !args.iter().any(|arg| uses_any(arg, std::slice::from_ref(name))) {
      return Some(Variance::UNUSED);
    }
    let args = args.iter().map(|arg| self.variance_of(block, arg, name));
    let args = args.collect::<Option<Vec<_>>>()?;
    let class = self.declared_object(reference);
    let class_id = class.and_then(|class| {
      let params = self.inference.class_params.get(&class)?;
      Some(params.params.first()?.name.to_id())
    });
    let is_declared = |symbols: &Self, id: &Id| {
      matches!(
        symbols.inference.type_names.get(id),
        Some(TypeName::Alias(..) | TypeName::Interface(_))
      )
    };
    let key = self.lookup(block, &reference.sym, false);
    let id = match self.inference.exported_types.get(&key).cloned() {
      _ if is_declared(self, &id) => id,
      _ if let Some(id) = class_id => id,
      Some(id) if self.is_unresolved(reference) && is_declared(self, &id) => id,
      _ if self.is_unresolved(reference) && self.is_global_type(block, &reference.sym) => {
        return Some(composed(&library_variances(&reference.sym)?, &args));
      }
      _ => return None,
    };
    let variances = self.variances(&id)?;
    Some(composed(&variances, &args))
  }

  /// The variance of a type that belongs to no annotation.
  fn variance_of_type(&mut self, ty: &Type, name: &Id) -> Option<Variance> {
    if !self.parameters_of(ty).contains(name) {
      return Some(Variance::UNUSED);
    }
    self.inference.spend()?;
    self.nested(|symbols| symbols.nested_variance_of_type(ty, name))
  }

  fn nested_variance_of_type(&mut self, ty: &Type, name: &Id) -> Option<Variance> {
    match ty {
      Type::Limited(id, _) | Type::Parameter(id) => Some(if id == name {
        Variance::COVARIANT
      } else {
        Variance::UNUSED
      }),
      Type::Branded(plain, scope) => {
        let parts = [(**plain).clone(), Type::Object(*scope)];
        merged(parts.map(|ty| self.variance_of_type(&ty, name)))
      }
      Type::Opaque(ty) => self.variance_of_type(ty, name),
      Type::Union(types) => {
        let types = types.iter().map(|ty| self.variance_of_type(ty, name));
        merged(types.collect::<Vec<_>>())
      }
      Type::Function(function) => self.variance_of_signature(*function, name, Strictness::Strict),
      Type::Library(library) => {
        let args = self.variances_of_types(&library.args, name)?;
        Some(composed(&library_variances(&library.name)?, &args))
      }
      Type::Object(scope) => self.variance_of_object(*scope, name),
      Type::Waiting(index) => match self.inference.waiting[*index].clone() {
        WaitingType::Annotation(block, annotation) => self.variance_of(block, annotation, name),
        WaitingType::Value(WaitingValue::Uninferred(ty)) => self.variance_of_type(&ty, name),
        WaitingType::Value(_) => None,
      },
      _ => None,
    }
  }

  fn variances_of_types(&mut self, types: &[Option<Type>], name: &Id) -> Option<Vec<Variance>> {
    let variances = types.iter().map(|ty| self.variance_of_type(ty.as_ref()?, name));
    variances.collect()
  }

  fn variance_of_object(&mut self, scope: usize, name: &Id) -> Option<Variance> {
    if let Some((id, args)) = self.inference.generic_objects.get(&scope).cloned() {
      let args = self.variances_of_types(&args, name)?;
      let variances = self.variances(&id)?;
      return Some(composed(&variances, &args));
    }
    if let Some(library) = self.collection_type(&Type::Object(scope)) {
      return self.variance_of_type(&Type::Library(library), name);
    }
    let shape = self.inference.shapes.get(&scope)?;
    if let Some(origin) = shape.origin.clone() {
      let args = self.variances_of_types(&origin.args, name)?;
      let variances = if origin.name.1 == Default::default() {
        library_variances(&origin.name.0)?.into()
      } else {
        self.variances(&origin.name)?
      };
      return Some(composed(&variances, &args));
    }
    let is_plain = shape.kind == Kind::Object
      && shape.bases.is_empty()
      && shape.computed.is_empty()
      && shape.mapped.is_none()
      && !shape.is_open
      && !shape.is_interface
      && shape.indexes.is_empty();
    if shape.is_list() {
      let elements = self.list_elements(scope)?;
      let is_known = |kind| matches!(kind, ElementKind::Optional | ElementKind::Required | ElementKind::Rest);
      let elements = elements.into_iter().filter(|element| is_known(element.kind));
      let elements = elements.map(|element| self.variance_of_type(&element.ty?, name));
      return merged(elements.collect::<Vec<_>>());
    }
    if !is_plain {
      return None;
    }
    let names: Vec<_> = shape.names.keys().cloned().collect();
    let mut variances = vec![];
    for member in names {
      let ty = self.property(scope, &member)?;
      variances.push(self.variance_of_type(&ty, name));
    }
    for kind in [SignatureKind::Call, SignatureKind::Construct] {
      for function in self.signatures_of(&Type::Object(scope), kind)? {
        variances.push(self.variance_of_signature(function, name, Strictness::Strict));
      }
    }
    merged(variances)
  }

  /// The variance of the parameters together with the one of a written result.
  fn with_result(
    &mut self,
    mut variances: Vec<Option<Variance>>,
    block: usize,
    result: &'a TsType,
    name: &Id,
    strictness: Strictness,
  ) -> Option<Variance> {
    let variance = self.variance_of(block, result, name)?;
    let is_either = strictness == Strictness::BivariantCallback;
    variances.push(Some(if is_either { variance.either() } else { variance }));
    merged(variances)
  }

  fn variance_of_signature(&mut self, function: usize, name: &Id, strictness: Strictness) -> Option<Variance> {
    let mut signature = self.inference.functions[function].clone();
    if let Some(params) = signature.type_params {
      let scope = self.parameter_scope(signature.block, params);
      signature.block = self.parameter_block(&signature, scope);
    }
    let mut variances = vec![];
    for param in &signature.params {
      let ty = self.parameter_type(&signature, param)?;
      let callback = self.single_signature(&ty);
      let variance = match (callback, strictness.of_callback()) {
        (Some(function), Some(strictness)) => self.variance_of_signature(function, name, strictness)?.reversed(),
        _ if strictness == Strictness::Method => self.variance_of_type(&ty, name)?.either(),
        _ => self.variance_of_type(&ty, name)?.reversed(),
      };
      let is_list = param.is_rest && ty.as_parameter().is_some();
      variances.push(Some(if is_list { variance.unreliable() } else { variance }));
    }
    if let Some(ty) = self.receiver(&signature) {
      let variance = self.variance_of_type(&ty?, name)?;
      let is_either = strictness == Strictness::Method;
      variances.push(Some(if is_either {
        variance.either()
      } else {
        variance.reversed()
      }));
    }
    let result = match signature.annotation {
      Some(annotation) => return self.with_result(variances, signature.block, annotation, name, strictness),
      None => self.own_return_type(function)?,
    };
    let variance = self.variance_of_type(&result, name)?;
    let is_either = strictness == Strictness::BivariantCallback;
    variances.push(Some(if is_either { variance.either() } else { variance }));
    merged(variances)
  }
}

/// The variance of a type with these arguments. The arguments of a declaration that contains itself do not count.
fn composed(variances: &[Variance], args: &[Variance]) -> Variance {
  let parts = args.iter().zip(variances).map(|(arg, outer)| arg.within(*outer));
  parts.fold(Variance::UNUSED, Variance::and)
}

/// A parameter of a function or of a function type.
#[derive(Clone, Copy)]
enum FnParam<'a> {
  Pattern(&'a Pat),
  /// The type of `this`.
  Receiver(&'a TsType),
  Written(&'a TsFnParam),
}

impl<'a> FnParam<'a> {
  fn annotation(self) -> Option<&'a TsType> {
    let annotation = match self {
      Self::Pattern(pat) => return pattern_annotation(pat),
      Self::Receiver(ty) => return Some(ty),
      Self::Written(TsFnParam::Array(pat)) => &pat.type_ann,
      Self::Written(TsFnParam::Ident(id)) => &id.type_ann,
      Self::Written(TsFnParam::Object(pat)) => &pat.type_ann,
      Self::Written(TsFnParam::Rest(pat)) => &pat.type_ann,
    };
    annotation.as_ref().map(|ty| &*ty.type_ann)
  }

  fn is_rest(self) -> bool {
    match self {
      Self::Pattern(pat) => pat.is_rest(),
      Self::Receiver(_) => false,
      Self::Written(param) => param.is_rest(),
    }
  }
}
