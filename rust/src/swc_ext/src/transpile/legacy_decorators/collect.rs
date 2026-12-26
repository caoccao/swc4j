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

//! Moves the decorators of members and parameters to their class, as calls in the order that TypeScript has.

use std::collections::HashMap;

use swc_atoms::Atom;
use swc_common::{BytePos, DUMMY_SP};
use swc_ecma_ast::*;
use swc_ecma_transforms_base::helper;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::metadata::{TypeValues, intrinsic, parameter_type, property_type};
use crate::decorators::{AccessorNames, accessor_name};
use crate::symbols::ProgramScope;
use crate::transpile::es_decorators::UsedHelpers;
use crate::transpile::key_annotations::KeyAnnotations;
use crate::type_only::value_expr;

/// Whether a method or one of its parameters has a decorator.
fn is_decorated_method(function: &Function) -> bool {
  !function.decorators.is_empty() || function.params.iter().any(|param| !param.decorators.is_empty())
}

fn has_decorated_params(constructor: &Constructor) -> bool {
  constructor.params.iter().any(|param| match param {
    ParamOrTsParamProp::Param(param) => !param.decorators.is_empty(),
    ParamOrTsParamProp::TsParamProp(param) => !param.decorators.is_empty(),
  })
}

/// Whether a class, one of its members or a parameter there has a decorator.
fn is_decorated(class: &Class) -> bool {
  let is_decorated_member = |member: &ClassMember| match member {
    ClassMember::AutoAccessor(accessor) => !accessor.decorators.is_empty(),
    ClassMember::ClassProp(prop) => !prop.decorators.is_empty(),
    ClassMember::Constructor(constructor) => has_decorated_params(constructor),
    ClassMember::Method(method) => is_decorated_method(&method.function),
    _ => false,
  };
  !class.decorators.is_empty() || class.body.iter().any(is_decorated_member)
}

/// The types that the metadata of a class uses, and the type parameters of the methods around them.
pub(super) fn annotated_types<'a>(
  class: &'a Class,
  names: &AccessorNames,
) -> Vec<(&'a TsType, Option<&'a TsTypeParamDecl>)> {
  if !is_decorated(class) {
    return vec![];
  }
  let accessors = accessors(&class.body, names);
  let mut types = vec![];
  for (index, member) in class.body.iter().enumerate() {
    match member {
      ClassMember::AutoAccessor(accessor) if !accessor.decorators.is_empty() => {
        types.extend(accessor.type_ann.as_ref().map(|ty| (&*ty.type_ann, None)));
      }
      ClassMember::ClassProp(prop) if !prop.decorators.is_empty() => {
        types.extend(prop.type_ann.as_ref().map(|ty| (&*ty.type_ann, None)));
      }
      ClassMember::Constructor(constructor) if !class.decorators.is_empty() || has_decorated_params(constructor) => {
        types.extend(constructor.params.iter().filter_map(|param| {
          let ty = match param {
            ParamOrTsParamProp::Param(param) => parameter_type(&param.pat),
            ParamOrTsParamProp::TsParamProp(param) => property_type(param),
          };
          Some((ty?, None))
        }));
      }
      ClassMember::Method(method) => {
        // The decorators of an accessor also belong to the other one with the same name.
        let is_decorated = match accessors.get(&index) {
          Some(accessors) => [accessors.getter, accessors.setter]
            .into_iter()
            .any(|index| method_at(&class.body, index).is_some_and(is_decorated_method)),
          None => is_decorated_method(&method.function),
        };
        if is_decorated {
          let function = &method.function;
          let params = function.params.iter().filter_map(|param| parameter_type(&param.pat));
          let result = function.return_type.as_ref().map(|ty| &*ty.type_ann);
          types.extend(params.chain(result).map(|ty| (ty, function.type_params.as_deref())));
        }
      }
      _ => {}
    }
  }
  types
}

/// Makes the calls of all decorators. Returns the variables for the keys of members by the positions of the keys, and the
/// functions that the calls use.
pub(in crate::transpile) fn collect(
  module: &mut Module,
  emit_metadata: bool,
  annotations: &KeyAnnotations,
  names: &AccessorNames,
  scope: ProgramScope,
) -> (HashMap<BytePos, Ident>, UsedHelpers) {
  let mut collector = Collector {
    annotations,
    keys: HashMap::new(),
    names,
    types: emit_metadata.then(|| TypeValues::read(module, names, scope)),
  };
  module.visit_mut_with(&mut collector);
  let helpers = collector.types.map(|types| types.helpers);
  (collector.keys, helpers.unwrap_or_default())
}

struct Collector<'a> {
  annotations: &'a KeyAnnotations,
  keys: HashMap<BytePos, Ident>,
  names: &'a AccessorNames,
  /// The values for the metadata, if the options ask for it.
  types: Option<TypeValues>,
}

/// The getter and the setter of a property. They share one descriptor.
#[derive(Clone, Copy, Default)]
struct Accessors {
  getter: Option<usize>,
  setter: Option<usize>,
}

/// What the metadata says about a member.
#[derive(Default)]
struct Metadata {
  params: Option<Vec<Expr>>,
  result: Option<Expr>,
  ty: Option<Expr>,
}

fn method_at(members: &[ClassMember], index: Option<usize>) -> Option<&Function> {
  match members.get(index?)? {
    ClassMember::Method(method) => Some(&method.function),
    _ => None,
  }
}

/// The accessors with a body by the index of each of them. A computed key without a known name belongs to no other one.
fn accessors(members: &[ClassMember], names: &AccessorNames) -> HashMap<usize, Accessors> {
  let mut named: HashMap<(bool, Atom), Accessors> = HashMap::new();
  let mut found = HashMap::new();
  for (index, member) in members.iter().enumerate() {
    let ClassMember::Method(method) = member else { continue };
    if method.kind == MethodKind::Method || method.function.body.is_none() {
      continue;
    }
    let mut own = Accessors::default();
    let accessors = match accessor_name(&method.key, names) {
      Some(name) => named.entry((method.is_static, name)).or_default(),
      None => &mut own,
    };
    match method.kind {
      MethodKind::Getter => accessors.getter = Some(index),
      _ => accessors.setter = Some(index),
    }
    let accessors = *accessors;
    for index in [accessors.getter, accessors.setter].into_iter().flatten() {
      found.insert(index, accessors);
    }
  }
  found
}

impl Collector<'_> {
  /// `_ts_param(index, decorator)` for each decorator of a parameter. `this` is no parameter at runtime.
  fn params<'a>(params: impl Iterator<Item = (bool, &'a mut Vec<Decorator>)>, list: &mut Vec<Expr>) {
    let params = params.filter(|(is_this, _)| !is_this);
    for (index, (_, decorators)) in params.enumerate() {
      list.extend(decorators.drain(..).map(|decorator| {
        let callee = helper!(ts, ts_param);
        callee.into_call(vec![index.as_arg(), decorator.expr.as_arg()])
      }));
    }
  }

  fn method_params(function: &mut Function, list: &mut Vec<Expr>) {
    let params = function.params.iter_mut();
    let params = params.map(|param| (is_this(&param.pat), &mut param.decorators));
    Self::params(params, list);
  }

  fn add_metadata(metadata: Metadata, list: &mut Vec<Expr>) {
    let params = metadata.params.map(|params| {
      let elems = params.into_iter().map(|param| Some(param.as_arg())).collect();
      Expr::from(ArrayLit { span: DUMMY_SP, elems })
    });
    let entries = [
      ("design:type", metadata.ty),
      ("design:paramtypes", params),
      ("design:returntype", metadata.result),
    ];
    for (name, value) in entries {
      list.extend(value.map(|value| helper!(ts, ts_metadata).into_call(vec![name.as_arg(), value.as_arg()])));
    }
  }

  fn param_types(types: &TypeValues, function: Option<&Function>) -> Vec<Expr> {
    let params = function.into_iter().flat_map(|function| &function.params);
    let params = params.filter(|param| !is_this(&param.pat));
    params.map(|param| types.get(parameter_type(&param.pat))).collect()
  }

  /// The metadata of the member at an index.
  fn metadata(&self, members: &[ClassMember], index: usize, accessors: Option<&Accessors>) -> Metadata {
    let Some(types) = &self.types else {
      return Metadata::default();
    };
    let field = |ty: &Option<Box<TsTypeAnn>>| Metadata {
      ty: Some(types.get(ty.as_ref().map(|ty| &*ty.type_ann))),
      ..Default::default()
    };
    let method = match &members[index] {
      ClassMember::AutoAccessor(accessor) => return field(&accessor.type_ann),
      ClassMember::ClassProp(prop) => return field(&prop.type_ann),
      ClassMember::Method(method) => method,
      _ => return Metadata::default(),
    };
    let result = method.function.return_type.as_ref().map(|ty| &*ty.type_ann);
    if let Some(accessors) = accessors {
      let [getter, setter] = [accessors.getter, accessors.setter].map(|index| method_at(members, index));
      let annotation = setter.and_then(|setter| parameter_type(&setter.params.first()?.pat));
      let annotation = annotation.or_else(|| getter?.return_type.as_ref().map(|ty| &*ty.type_ann));
      return Metadata {
        params: Some(Self::param_types(types, setter)),
        result: None,
        ty: Some(types.get(annotation)),
      };
    }
    Metadata {
      params: Some(Self::param_types(types, Some(&method.function))),
      result: Some(match result {
        None if method.function.is_async && !method.function.is_generator => intrinsic("Promise"),
        None => *Expr::undefined(DUMMY_SP),
        result => types.get(result),
      }),
      ty: Some(intrinsic("Function")),
    }
  }

  /// The key of a member for its call. `is_erased` tells that the class does not evaluate it.
  fn key(&mut self, key: &PropName, is_erased: bool) -> Expr {
    let mut value: Expr = match key {
      PropName::BigInt(value) => value.clone().into(),
      // The brackets can also have types and parentheses around the text.
      PropName::Computed(key) if value_expr(&key.expr).is_lit() => value_expr(&key.expr).clone(),
      PropName::Computed(key) if is_erased => (*key.expr).clone(),
      PropName::Computed(key) => {
        let id = Ident::new_private("_key".into(), DUMMY_SP);
        self.keys.insert(key.span.lo, id.clone());
        id.into()
      }
      PropName::Ident(id) => Str::from(id.sym.clone()).into(),
      PropName::Num(value) => value.clone().into(),
      PropName::Str(value) => value.clone().into(),
    };
    if value.is_lit() {
      // The comments at its position belong to the class.
      let is_marked = matches!(value, Expr::Lit(Lit::Str(_))) && self.annotations.applies_to(key);
      value.set_span(if is_marked {
        self.annotations.string_span()
      } else {
        DUMMY_SP
      });
    }
    value
  }

  /// The call of the decorators of a member, if it has any.
  fn member(&mut self, members: &mut [ClassMember], index: usize, accessors: Option<&Accessors>) -> Option<Expr> {
    let mut list = vec![];
    // A field has no descriptor before the class creates objects.
    let (key, is_erased, has_descriptor) = match &mut members[index] {
      ClassMember::AutoAccessor(accessor) => {
        list.extend(take(&mut accessor.decorators));
        let Key::Public(key) = &accessor.key else { return None };
        (key.clone(), accessor.is_abstract, !accessor.is_abstract)
      }
      ClassMember::ClassProp(prop) => {
        list.extend(take(&mut prop.decorators));
        (prop.key.clone(), prop.declare || prop.is_abstract, false)
      }
      ClassMember::Method(method) => {
        list.extend(take(&mut method.function.decorators));
        (method.key.clone(), false, true)
      }
      _ => return None,
    };
    match accessors {
      Some(accessors) => {
        let other = [accessors.getter, accessors.setter]
          .into_iter()
          .flatten()
          .find(|other| *other != index);
        let other = method_at(members, other);
        let has_other = other.is_some_and(|other| !other.decorators.is_empty());
        let is_setter = accessors.setter == Some(index);
        // The parameter belongs to the decorators of the pair, wherever they are.
        if (!list.is_empty() || is_setter && !has_other)
          && let Some(ClassMember::Method(setter)) = accessors.setter.and_then(|setter| members.get_mut(setter))
        {
          Self::method_params(&mut setter.function, &mut list);
        }
      }
      None => {
        if let ClassMember::Method(method) = &mut members[index] {
          Self::method_params(&mut method.function, &mut list);
        }
      }
    }
    if list.is_empty() {
      return None;
    }
    Self::add_metadata(self.metadata(members, index, accessors), &mut list);
    let is_static = match &members[index] {
      ClassMember::AutoAccessor(accessor) => accessor.is_static,
      ClassMember::ClassProp(prop) => prop.is_static,
      ClassMember::Method(method) => method.is_static,
      _ => false,
    };
    let this = ThisExpr { span: DUMMY_SP };
    let target: Expr = if is_static {
      this.into()
    } else {
      this.make_member("prototype".into()).into()
    };
    let descriptor = if has_descriptor {
      Lit::Null(Null { span: DUMMY_SP }).into()
    } else {
      *Expr::undefined(DUMMY_SP)
    };
    let args = [target, self.key(&key, is_erased), descriptor];
    Some(decorate(list, args))
  }

  /// The call of the decorators of a class and of the parameters of its constructor.
  fn class(&mut self, class: &mut Class) -> Option<Expr> {
    let mut list: Vec<_> = take(&mut class.decorators).collect();
    let constructor = class.body.iter_mut().find_map(|member| match member {
      ClassMember::Constructor(constructor) if constructor.body.is_some() => Some(constructor),
      _ => None,
    });
    let mut metadata = Metadata::default();
    if let Some(constructor) = constructor {
      let params = constructor.params.iter_mut().map(|param| match param {
        ParamOrTsParamProp::Param(param) => (is_this(&param.pat), &mut param.decorators),
        ParamOrTsParamProp::TsParamProp(param) => (false, &mut param.decorators),
      });
      Self::params(params, &mut list);
      metadata.params = self.types.as_ref().map(|types| {
        let types = constructor.params.iter().map(|param| {
          types.get(match param {
            ParamOrTsParamProp::Param(param) => parameter_type(&param.pat),
            ParamOrTsParamProp::TsParamProp(param) => property_type(param),
          })
        });
        types.collect()
      });
    }
    if list.is_empty() {
      return None;
    }
    Self::add_metadata(metadata, &mut list);
    Some(decorate(list, [ThisExpr { span: DUMMY_SP }.into()]))
  }
}

fn is_this(pat: &Pat) -> bool {
  pat.as_ident().is_some_and(|id| id.sym == "this")
}

fn take(decorators: &mut Vec<Decorator>) -> impl Iterator<Item = Expr> + '_ {
  decorators.drain(..).map(|decorator| *decorator.expr)
}

/// `_ts_decorate([decorators], target, key, descriptor)`
fn decorate(list: Vec<Expr>, args: impl IntoIterator<Item = Expr>) -> Expr {
  let elems = list.into_iter().map(|decorator| Some(decorator.as_arg())).collect();
  let list = ArrayLit { span: DUMMY_SP, elems };
  let args = [list.into()].into_iter().chain(args).map(|arg: Expr| arg.as_arg());
  helper!(ts, ts_decorate).into_call(args.collect())
}

/// `callee(args)`
trait IntoCall {
  fn into_call(self, args: Vec<ExprOrSpread>) -> Expr;
}

impl IntoCall for Callee {
  fn into_call(self, args: Vec<ExprOrSpread>) -> Expr {
    CallExpr {
      span: DUMMY_SP,
      callee: self,
      args,
      ..Default::default()
    }
    .into()
  }
}

impl VisitMut for Collector<'_> {
  noop_visit_mut_type!();

  fn visit_mut_class(&mut self, class: &mut Class) {
    class.visit_mut_children_with(self);
    if !is_decorated(class) {
      return;
    }
    let mut members = std::mem::take(&mut class.body);
    let accessors = accessors(&members, self.names);
    // The members of the objects come before the static ones.
    let mut calls: [Vec<Expr>; 2] = Default::default();
    for index in 0..members.len() {
      let is_static = match &members[index] {
        ClassMember::AutoAccessor(accessor) => accessor.is_static,
        ClassMember::ClassProp(prop) => prop.is_static,
        ClassMember::Method(method) => method.is_static,
        _ => continue,
      };
      calls[usize::from(is_static)].extend(self.member(&mut members, index, accessors.get(&index)));
    }
    class.body = members;
    let calls = calls
      .into_iter()
      .flatten()
      .chain(self.class(class))
      .map(|call| Decorator {
        span: DUMMY_SP,
        expr: Box::new(call),
      });
    class.decorators = calls.collect::<Vec<_>>();
  }
}
