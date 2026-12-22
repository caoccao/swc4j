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

use std::collections::HashMap;

use swc_common::DUMMY_SP;
use swc_ecma_ast::*;
use swc_ecma_utils::{ExprFactory, IdentRenamer};
use swc_ecma_visit::VisitMutWith;

use super::expressions::{assign, call, computed, declare, sequence, this, with_name};
use super::helpers::Helper;
use super::members::{InstanceCode, decorator_list};
use super::scan::{OuterCode, PrivateNames, declared_private_names, error, is_decorated, mentions};
use super::transform::Classes;

/// Where a class is.
pub(super) struct ClassValue {
  pub ident: Option<Ident>,
  pub is_declaration: bool,
  /// The name of the class, which can come from its position. It has no side effects.
  pub name: Option<Expr>,
}

pub(super) enum Lowered {
  /// The class stays where it is.
  Class(Box<Class>),
  Value(Expr),
}

/// An expression of a class that runs before the class exists, and its variable.
pub(super) struct Pending {
  pub id: Ident,
  /// Whether only the first static block uses the variable.
  pub is_local: bool,
  pub value: Expr,
}

/// A part of the static code that waits for the final class. A private field ends it.
#[derive(Default)]
pub(super) struct StaticPart {
  pub field: Option<(PrivateName, Expr)>,
  pub stmts: Vec<Stmt>,
}

/// The order in which the decorators of the members run.
#[derive(Clone, Copy)]
pub(super) enum Group {
  StaticMethods,
  Methods,
  StaticFields,
  Fields,
}

pub(super) struct Lowering<'a> {
  pub classes: &'a mut Classes,
  /// The calls of the decorators by `Group`.
  pub applications: [Vec<Stmt>; 4],
  /// The members of the lowered class.
  pub body: Vec<ClassMember>,
  /// The values that the function around the class receives, because they can suspend the code around it.
  pub hoisted: Vec<(Ident, Expr)>,
  pub instance: InstanceCode,
  /// The static code, if a decorator can replace the class.
  pub late: Option<Vec<StaticPart>>,
  /// The initializers of the static methods.
  pub static_extra: Option<Ident>,
  pub metadata: Ident,
  /// What the next key evaluates before its own value.
  pub pending: Vec<Pending>,
  /// The private static methods of a class that a decorator can replace. They have to work for both classes.
  pub private_methods: Vec<ClassMember>,
  /// The variables that an anonymous class in a field already uses for the key of the field.
  pub saved_keys: HashMap<usize, Ident>,
  /// The variables of one evaluation of the class.
  pub variables: Vec<(Ident, Option<Expr>)>,
}

/// The variable of a base class that runs before the class.
pub(super) const SUPER: &str = "_super";

pub(super) fn private_ident(name: &str) -> Ident {
  Ident::new_private(name.into(), DUMMY_SP)
}

pub(super) fn empty_list() -> Expr {
  ArrayLit::default().into()
}

impl Lowering<'_> {
  pub fn helper(&mut self, helper: Helper, args: impl IntoIterator<Item = Expr>) -> Expr {
    call(self.classes.helper(helper), args)
  }

  pub fn variable(&mut self, name: &str, value: Option<Expr>) -> Ident {
    let id = private_ident(name);
    self.variables.push((id.clone(), value));
    id
  }

  /// The pending expressions, and then a key.
  pub fn flush(&mut self, key: Expr) -> Expr {
    let pending = std::mem::take(&mut self.pending);
    let exprs = pending.into_iter().map(|Pending { id, value, .. }| {
      self.variables.push((id.clone(), None));
      assign(id, value)
    });
    sequence(exprs.collect::<Vec<_>>(), key)
  }

  /// Evaluates what follows the last key. Returns the first statements of the class.
  fn finish_pending(&mut self, own_name: Option<&Ident>) -> Vec<Stmt> {
    let is_movable = self.pending.iter().all(|pending| {
      !OuterCode::of(&pending.value).is_bound && own_name.is_none_or(|name| !mentions(&pending.value, name))
    });
    if !is_movable {
      // A method that only exists to evaluate them.
      let host = self.variable("_host", None);
      let key = self.helper(Helper::HiddenKey, []);
      let key = self.flush(assign(host.clone(), key));
      let method = method(computed(DUMMY_SP, key), MethodKind::Method, true, vec![], vec![]);
      self.body.push(ClassMember::Method(method));
      let delete = UnaryExpr {
        span: DUMMY_SP,
        op: UnaryOp::Delete,
        arg: Box::new(this().computed_member(Expr::from(host)).into()),
      };
      return vec![delete.into_stmt()];
    }
    let mut stmts = vec![];
    let mut constants = vec![];
    for Pending { id, is_local, value } in std::mem::take(&mut self.pending) {
      if is_local {
        constants.push((id, Some(value)));
        continue;
      }
      if !constants.is_empty() {
        stmts.push(declare(VarDeclKind::Const, std::mem::take(&mut constants)));
      }
      self.variables.push((id.clone(), None));
      stmts.push(assign(id, value).into_stmt());
    }
    if !constants.is_empty() {
      stmts.push(declare(VarDeclKind::Const, constants));
    }
    stmts
  }

  /// `_runInitializers(receiver, initializers)`
  pub fn run(&mut self, receiver: Expr, initializers: Ident, value: Option<Expr>) -> Expr {
    let args = [receiver, initializers.into()].into_iter().chain(value);
    let args: Vec<_> = args.collect();
    self.helper(Helper::RunInitializers, args)
  }
}

pub(super) fn method(
  key: PropName,
  kind: MethodKind,
  is_static: bool,
  params: Vec<Ident>,
  stmts: Vec<Stmt>,
) -> ClassMethod {
  ClassMethod {
    key,
    kind,
    is_static,
    function: function(params, stmts),
    ..Default::default()
  }
}

pub(super) fn private_method(
  key: PrivateName,
  kind: MethodKind,
  is_static: bool,
  params: Vec<Ident>,
  stmts: Vec<Stmt>,
) -> ClassMember {
  ClassMember::PrivateMethod(PrivateMethod {
    key,
    kind,
    is_static,
    function: function(params, stmts),
    ..Default::default()
  })
}

fn function(params: Vec<Ident>, stmts: Vec<Stmt>) -> Box<Function> {
  let params = params.into_iter().map(|id| Param::from(Pat::from(id)));
  Box::new(Function {
    params: params.collect(),
    body: Some(FunctionBody { span: DUMMY_SP, stmts }),
    ..Default::default()
  })
}

/// The position of the last part of a class that can suspend the code around it. The decorators of the class come first,
/// then its base class and its members.
fn last_suspending_part(class: &Class) -> Option<usize> {
  let suspends = |code: OuterCode| code.suspends;
  let is_suspending = |member: &ClassMember| match member {
    ClassMember::AutoAccessor(accessor) => {
      suspends(OuterCode::of(&accessor.decorators)) || suspends(OuterCode::of(&accessor.key))
    }
    ClassMember::ClassProp(prop) => suspends(OuterCode::of(&prop.decorators)) || suspends(OuterCode::of(&prop.key)),
    ClassMember::Method(method) => {
      suspends(OuterCode::of(&method.function.decorators)) || suspends(OuterCode::of(&method.key))
    }
    ClassMember::PrivateMethod(method) => suspends(OuterCode::of(&method.function.decorators)),
    ClassMember::PrivateProp(prop) => suspends(OuterCode::of(&prop.decorators)),
    _ => false,
  };
  if let Some(index) = class.body.iter().rposition(is_suspending) {
    Some(index + 2)
  } else if suspends(OuterCode::of(&class.super_class)) {
    Some(1)
  } else {
    suspends(OuterCode::of(&class.decorators)).then_some(0)
  }
}

/// Lowers a class whose parts are already lowered.
pub(super) fn lower(
  classes: &mut Classes,
  mut class: Box<Class>,
  value: ClassValue,
  saved_keys: HashMap<usize, Ident>,
) -> Lowered {
  let ClassValue {
    ident,
    is_declaration,
    name,
  } = value;
  let last_hoisted = last_suspending_part(&class);
  let is_hoisted = |part: usize| last_hoisted.is_some_and(|last| part <= last);
  let private_names = declared_private_names(&class);
  let decorators = std::mem::take(&mut class.decorators);
  let has_decorators = !decorators.is_empty();
  let uses_name = ident.as_ref().is_some_and(|id| mentions(&class, id));
  let has_decorated_members = class.body.iter().any(is_decorated);
  let mut lowering = Lowering {
    classes,
    applications: Default::default(),
    body: vec![],
    hoisted: vec![],
    instance: InstanceCode::default(),
    late: has_decorators.then(|| vec![StaticPart::default()]),
    static_extra: None,
    metadata: private_ident("_metadata"),
    pending: vec![],
    private_methods: vec![],
    saved_keys,
    variables: vec![],
  };
  let class_decorators = has_decorators.then(|| {
    let list = decorator_list(decorators);
    if is_hoisted(0) {
      let id = private_ident("_classDecorators");
      lowering.hoisted.push((id.clone(), list));
      id
    } else {
      lowering.variable("_classDecorators", Some(list))
    }
  });
  if let Some(base) = &mut class.super_class
    && is_hoisted(1)
  {
    let id = private_ident(SUPER);
    let expr = std::mem::replace(&mut **base, id.clone().into());
    lowering.hoisted.push((id, expr));
  }
  lowering.members(std::mem::take(&mut class.body), has_decorated_members, |index| {
    is_hoisted(index + 2)
  });
  // Without decorators of its own, a class has its value in its first static block.
  let own_name = ident.as_ref().filter(|_| !has_decorators);
  let mut block = lowering.finish_pending(own_name);
  lowering.finish_instance(&mut class);

  let mut last = vec![];
  let mut result = None;
  let mut wrappers = vec![];
  if has_decorated_members || has_decorators {
    let metadata = lowering.helper(Helper::CreateMetadata, [this()]);
    block.push(declare(
      VarDeclKind::Const,
      [(lowering.metadata.clone(), Some(metadata))],
    ));
  }
  if let Some(extra) = lowering.static_extra.clone() {
    if has_decorators {
      lowering.variables.push((extra, Some(empty_list())));
    } else {
      block.push(declare(VarDeclKind::Const, [(extra, Some(empty_list()))]));
    }
  }
  for application in std::mem::take(&mut lowering.applications) {
    block.extend(application);
  }
  if let Some(class_decorators) = class_decorators {
    let final_class = lowering.variable("_class", None);
    let extra = lowering.variable("_classExtra", Some(empty_list()));
    let args = [
      this(),
      name.clone().unwrap_or_else(|| Str::from("").into()),
      Str::from("class").into(),
      class_decorators.into(),
      lowering.metadata.clone().into(),
      extra.clone().into(),
    ];
    let apply = lowering.helper(Helper::ApplyDecorators, args);
    block.push(assign(final_class.clone(), apply).into_stmt());
    let args = [final_class.clone().into(), lowering.metadata.clone().into()];
    block.push(lowering.helper(Helper::DefineMetadata, args).into_stmt());

    let constant = ident.as_ref().filter(|_| uses_name).map(|id| private_ident(&id.sym));
    let target = constant.clone().unwrap_or_else(|| final_class.clone());
    if let Some(extra) = lowering.static_extra.clone() {
      last.push(lowering.run(target.clone().into(), extra, None).into_stmt());
    }
    let mut before = vec![];
    wrappers = lowering.finish_static(&mut class, &mut block, &mut before, &mut last, &target);
    if let Some(constant) = &constant {
      before.push(declare(
        VarDeclKind::Const,
        [(constant.clone(), Some(final_class.clone().into()))],
      ));
    }
    last.splice(0..0, before);
    last.push(lowering.run(target.clone().into(), extra, None).into_stmt());
    result = Some((target, constant));
  } else if has_decorated_members {
    let args = [this(), lowering.metadata.clone().into()];
    block.push(lowering.helper(Helper::DefineMetadata, args).into_stmt());
    if let Some(extra) = lowering.static_extra.clone() {
      block.push(lowering.run(this(), extra, None).into_stmt());
    }
  }

  let Lowering {
    body,
    hoisted,
    mut variables,
    ..
  } = lowering;
  class.body = body;
  if !block.is_empty() {
    let block = StaticBlock {
      span: DUMMY_SP,
      body: BlockStmt {
        stmts: block,
        ..Default::default()
      },
    };
    class.body.insert(0, block.into());
  }
  for (_, expr) in &hoisted {
    let uses_own = !is_declaration && ident.as_ref().is_some_and(|id| mentions(expr, id));
    if uses_own || !PrivateNames::of(expr).is_disjoint(&private_names) {
      error(
        class.span,
        "The base class, the keys and the decorators of a class with decorators cannot use its own names together with 'await' or 'yield'",
      );
    }
  }
  let mut stmts = vec![];
  if let Some((target, constant)) = result {
    // The value of the name is the final class, which is not the one that has this code.
    if let (Some(id), Some(constant)) = (&ident, constant) {
      let renames = [(id.to_id(), constant.to_id())].into_iter().collect();
      let mut renamer = IdentRenamer::new(&renames);
      class.visit_mut_with(&mut renamer);
      // The decorators of the class run outside of it.
      for (_, value) in variables.iter_mut().filter(|(id, _)| id.sym == SUPER) {
        value.iter_mut().for_each(|value| value.visit_mut_with(&mut renamer));
      }
    }
    let anonymous = ClassExpr { ident: None, class };
    let mut class: Expr = match name {
      Some(name) => with_name(anonymous.into(), name),
      None => anonymous.into(),
    };
    // Each class of private members is a part of the next one, because its code uses their names.
    let last_wrapper = wrappers.pop();
    for wrapper in wrappers {
      let (id, wrapper) = wrapper.wrap(class);
      variables.push((id.clone(), None));
      class = assign(id, wrapper);
    }
    stmts.push(match last_wrapper {
      Some(wrapper) => {
        let (id, wrapper) = wrapper.wrap(class);
        declare(VarDeclKind::Const, [(id, Some(wrapper))])
      }
      None => class.into_stmt(),
    });
    stmts.extend(last);
    stmts.push(Expr::from(target).into_return_stmt().into());
  } else {
    if variables.is_empty() && hoisted.is_empty() {
      return Lowered::Class(class);
    }
    let is_anonymous = ident.is_none();
    let class: Expr = ClassExpr { ident, class }.into();
    let class = match name.filter(|_| is_anonymous) {
      Some(name) => with_name(class, name),
      None => class,
    };
    stmts.push(class.into_return_stmt().into());
  }
  if !variables.is_empty() {
    variables.sort_by_key(|(_, value)| value.is_some());
    stmts.insert(0, declare(VarDeclKind::Let, variables));
  }
  let (params, args): (Vec<_>, Vec<_>) = hoisted.into_iter().unzip();
  let function = ArrowExpr {
    params: params.into_iter().map(Pat::from).collect(),
    body: Box::new(ArrowFunctionBody::FunctionBody(FunctionBody { span: DUMMY_SP, stmts })),
    ..Default::default()
  };
  Lowered::Value(call(function, args))
}
