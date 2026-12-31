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

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::DUMMY_SP;
use swc_ecma_ast::*;
use swc_ecma_utils::{ExprFactory, IdentRenamer};
use swc_ecma_visit::VisitMutWith;

use super::expressions::{
  Name, assign, call, computed, declare, gets_name, literal_key, sequence, static_block, this, without_name,
};
use super::function::Around;
use super::helpers::Helper;
use super::members::InstanceCode;
use super::scan::{
  OuterCode, can_decorators_mention, depends_on_strict_mode, has_static_name, is_decorated, mentions, mentions_name,
};
use super::statics::{LateStatics, PrivateStatics, Statics};
use super::suspended::Suspended;
use super::transform::Classes;
use crate::transpile::names::{reserve, reserve_from};

/// Where a class is.
#[derive(Clone)]
pub(super) struct ClassValue {
  pub ident: Option<Ident>,
  /// The name of the class, which can come from its position.
  pub name: Option<Name>,
  /// The variable in `name`, and the one of the file that has its value when the evaluation of the class starts.
  pub shared_name: Option<(Ident, Ident)>,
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

/// What the next key evaluates before its own value.
#[derive(Default)]
pub(super) struct PendingExprs {
  exprs: Vec<Pending>,
  /// Whether one of them cannot run in a static block.
  is_bound: bool,
}

impl PendingExprs {
  pub fn is_movable(&self) -> bool {
    !self.is_bound
  }

  pub fn push(&mut self, id: Ident, is_local: bool, value: Expr) {
    self.is_bound |= !OuterCode::of(&value).is_movable();
    self.exprs.push(Pending { id, is_local, value });
  }

  /// Takes back the last one.
  pub fn pop(&mut self) -> Option<Pending> {
    self.exprs.pop()
  }
}

/// The keys that a temporary one cannot have. Each of them is in a variable of the file, so that a tool that renames
/// properties cannot tell its uses apart.
#[derive(Default)]
pub(super) struct TemporaryKeys {
  keys: HashSet<Atom>,
  /// The number after the last key of a method.
  next: usize,
}

impl TemporaryKeys {
  pub fn new(keys: HashSet<Atom>) -> Self {
    Self { keys, next: 0 }
  }

  /// A key for a method that only evaluates something.
  pub fn host(&mut self) -> Atom {
    reserve(&mut self.keys, "_host")
  }

  pub fn method(&mut self) -> Atom {
    reserve_from(&mut self.keys, "_method", &mut self.next)
  }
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
  pub instance: InstanceCode,
  /// Whether a decorator can replace the class.
  pub is_replaceable: bool,
  /// Whether the evaluation of the class waits or yields. See `Suspended`.
  pub is_suspended: bool,
  /// The static code, if it has to wait until the class has its name.
  pub late: Option<LateStatics>,
  /// The initializers of the static methods.
  pub static_extra: Option<Ident>,
  pub metadata: Ident,
  pub pending: PendingExprs,
  /// The private static methods of a class that a decorator can replace. They have to work for both classes.
  pub private_methods: Vec<ClassMember>,
  /// Provides the private static methods without decorators, which the decorators of other members can already use.
  pub ready_methods: Vec<Stmt>,
  /// The variables that an anonymous class in a field already uses for the key of the field.
  pub saved_keys: HashMap<usize, Ident>,
  /// The constants with the methods that had a temporary key.
  pub taken_methods: Vec<(Ident, Option<Expr>)>,
  pub temporary_keys: TemporaryKeys,
  /// The variables of one evaluation of the class.
  pub variables: Vec<(Ident, Option<Expr>)>,
  /// The ones that only have a value for a moment.
  temporaries: Vec<Ident>,
}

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

  /// The same variable for each use of a name.
  pub fn temporary(&mut self, name: &str) -> Ident {
    if let Some(id) = self.temporaries.iter().find(|id| id.sym == name) {
      return id.clone();
    }
    let id = self.variable(name, None);
    self.temporaries.push(id.clone());
    id
  }

  /// The pending expressions, and then a key.
  pub fn flush(&mut self, key: Expr) -> Expr {
    let pending = std::mem::take(&mut self.pending);
    let exprs = pending.exprs.into_iter().map(|Pending { id, value, .. }| {
      self.variables.push((id.clone(), None));
      assign(id, value)
    });
    sequence(exprs.collect::<Vec<_>>(), key)
  }

  /// Evaluates what follows the last key. Returns the first statements of the class.
  fn finish_pending(&mut self) -> Vec<Stmt> {
    if !self.pending.is_movable() {
      // A method that only exists to evaluate them.
      let host = self.temporary_keys.host();
      let host = self.classes.key_variable(host);
      let key = self.flush(host.clone().into());
      let method = method(computed(DUMMY_SP, key), MethodKind::Method, true, vec![], vec![]);
      self.body.push(ClassMember::Method(method));
      let delete = UnaryExpr {
        span: DUMMY_SP,
        op: UnaryOp::Delete,
        arg: Box::new(this().computed_member(host).into()),
      };
      return vec![delete.into_stmt()];
    }
    let mut stmts = vec![];
    let mut constants = vec![];
    for Pending { id, is_local, value } in std::mem::take(&mut self.pending).exprs {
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

  /// Gives the methods with temporary keys their own ones.
  fn take_methods(&mut self, block: &mut Vec<Stmt>) {
    if !self.taken_methods.is_empty() {
      block.push(declare(VarDeclKind::Const, std::mem::take(&mut self.taken_methods)));
    }
  }

  /// The metadata and the calls of all decorators.
  fn apply_all(&mut self, block: &mut Vec<Stmt>) {
    let metadata = self.helper(Helper::CreateMetadata, [this()]);
    block.push(declare(VarDeclKind::Const, [(self.metadata.clone(), Some(metadata))]));
    if let Some(extra) = self.static_extra.clone() {
      if self.late.is_some() {
        self.variables.push((extra, Some(empty_list())));
      } else {
        block.push(declare(VarDeclKind::Const, [(extra, Some(empty_list()))]));
      }
    }
    block.append(&mut self.ready_methods);
    block.extend(std::mem::take(&mut self.applications).into_iter().flatten());
  }

  fn define_metadata(&mut self, target: Expr) -> Stmt {
    let args = [target, self.metadata.clone().into()];
    self.helper(Helper::DefineMetadata, args).into_stmt()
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

/// Whether the evaluation of a class needs variables.
fn has_variables(class: &Class, saved_keys: &HashMap<usize, Ident>) -> bool {
  let has_variable = |member: &ClassMember| match member {
    // The value gets the name of the accessor instead of the one of its storage.
    ClassMember::AutoAccessor(AutoAccessor {
      key: Key::Public(key),
      value: Some(value),
      ..
    }) if gets_name(value) && literal_key(key).is_none() => true,
    member => is_decorated(member),
  };
  !class.decorators.is_empty() || !saved_keys.is_empty() || class.body.iter().any(has_variable)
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
    mut name,
    shared_name,
  } = value;
  classes.class_names.extend(ident.iter().map(Ident::to_id));
  let outer = OuterCode::of(&class);
  let is_suspended = (outer.awaits || outer.yields) && has_variables(&class, &saved_keys);
  let decorators = std::mem::take(&mut class.decorators);
  let is_replaceable = !decorators.is_empty();
  let has_decorated_members = class.body.iter().any(is_decorated);
  let has_own_name = has_static_name(&class);
  // The name of a class has no value yet when the decorators run, but it does in the static blocks of the class. So a
  // constant around the class replaces the name, and the static code of the class runs after it.
  let is_late = is_replaceable
    || is_suspended
    || has_decorated_members && ident.as_ref().is_some_and(|id| can_decorators_mention(&class, id));
  let constant = ident
    .as_ref()
    .filter(|id| is_late && mentions(&class, id))
    .map(|id| private_ident(&id.sym));
  // The decorators of the class see the variables of the code around it, even with the same name.
  let is_shadowed = constant.as_ref().is_some_and(|id| mentions_name(&decorators, &id.sym));
  let mut is_strict = depends_on_strict_mode(&decorators);
  let mut lowering = Lowering {
    classes,
    applications: Default::default(),
    body: vec![],
    instance: InstanceCode::default(),
    is_replaceable,
    is_suspended,
    late: is_late.then(LateStatics::default),
    static_extra: None,
    metadata: private_ident("_metadata"),
    pending: PendingExprs::default(),
    private_methods: vec![],
    ready_methods: vec![],
    saved_keys,
    taken_methods: vec![],
    temporary_keys: TemporaryKeys::default(),
    variables: vec![],
    temporaries: vec![],
  };
  let class_decorators = is_replaceable.then(|| {
    let list = lowering.decorator_list(decorators);
    lowering.variable("_classDecorators", Some(list))
  });
  lowering.members(std::mem::take(&mut class.body), has_decorated_members, &outer);
  let mut block = lowering.finish_pending();
  lowering.finish_instance(&mut class);

  lowering.take_methods(&mut block);
  if is_replaceable || has_decorated_members {
    lowering.apply_all(&mut block);
  } else {
    block.extend(std::mem::take(&mut lowering.applications).into_iter().flatten());
  }
  let mut final_class = None;
  let mut class_extra = None;
  if let Some(class_decorators) = class_decorators {
    let id = lowering.variable("_class", None);
    let extra = lowering.variable("_classExtra", Some(empty_list()));
    // The computed key still indexes the property. Only the class and its decorators share the display name.
    let name = if let Some(key) = name.take_if(|name| name.value.is_ident()) {
      let display = private_ident("_className");
      let args = [this(), key.arg(lowering.classes)];
      let set_name = lowering.helper(Helper::SetName, args);
      block.insert(0, declare(VarDeclKind::Const, [(display.clone(), Some(set_name))]));
      display.into()
    } else {
      name
        .as_ref()
        .map_or_else(|| Str::from("").into(), |name| name.arg(lowering.classes))
    };
    let args = [
      this(),
      name,
      Str::from("class").into(),
      class_decorators.into(),
      lowering.metadata.clone().into(),
      extra.clone().into(),
    ];
    let apply = lowering.helper(Helper::ApplyDecorators, args);
    block.push(assign(id.clone(), apply).into_stmt());
    block.push(lowering.define_metadata(id.clone().into()));
    final_class = Some(id);
    class_extra = Some(extra);
  } else if has_decorated_members {
    block.push(lowering.define_metadata(this()));
    if let Some(extra) = lowering.static_extra.clone().filter(|_| !is_late) {
      block.push(lowering.run(this(), extra, None).into_stmt());
    }
  }

  // Everything after the evaluation of the class.
  let mut stmts = vec![];
  let mut statics = Statics::default();
  if is_suspended && final_class.is_none() {
    final_class = Some(lowering.variable("_class", None));
  }
  let target = constant.clone().or_else(|| final_class.clone());
  if let Some(target) = target.clone().filter(|_| is_late) {
    statics = lowering.finish_statics(&mut class, &mut block, &target);
    if final_class.is_none() && !statics.wrappers.is_empty() {
      final_class = Some(lowering.variable("_class", None));
    }
    stmts.append(&mut statics.before);
    if let (Some(constant), Some(final_class)) = (&constant, &final_class) {
      let variable = (constant.clone(), Some(final_class.clone().into()));
      stmts.push(declare(VarDeclKind::Const, [variable]));
    }
    stmts.append(&mut statics.after);
    if let Some(extra) = class_extra {
      stmts.push(lowering.run(target.into(), extra, None).into_stmt());
    }
  }

  let is_value = is_late || !lowering.variables.is_empty();
  let mut name = name.filter(|_| ident.is_none() || is_late && !is_suspended);
  if is_value
    && let Some(name) = name.take_if(|name| name.needs_computed_key())
    && !has_own_name
  {
    let args = [this(), name.arg(lowering.classes)];
    block.insert(0, lowering.helper(Helper::SetName, args).into_stmt());
  }
  let Lowering {
    body,
    classes,
    mut variables,
    ..
  } = lowering;
  class.body = body;
  if !block.is_empty() {
    class.body.insert(0, static_block(block));
  }
  if !is_value {
    return Lowered::Class(class);
  }
  let Statics { mut base, wrappers, .. } = statics;
  classes.class_names.extend(constant.iter().map(Ident::to_id));
  if let Some(final_class) = final_class.take_if(|_| is_suspended) {
    let suspended = Suspended {
      arg: shared_name,
      base,
      class,
      constant: ident.clone().zip(constant),
      final_class,
      ident,
      is_replaceable,
      name,
      stmts,
      variables,
      wrappers,
    };
    return Lowered::Value(suspended.into_expr(classes));
  }
  if let (Some(id), Some(constant)) = (&ident, &constant) {
    let renames = [(id.to_id(), constant.to_id())].into_iter().collect();
    let mut renamer = IdentRenamer::new(&renames);
    class.visit_mut_with(&mut renamer);
    base.iter_mut().for_each(|(_, base)| base.visit_mut_with(&mut renamer));
  }
  is_strict |= base.as_ref().is_some_and(|(_, base)| depends_on_strict_mode(base));
  let ident = ident.filter(|_| !is_late);
  let mut class: Expr = ClassExpr { ident, class }.into();
  if let Some(name) = name {
    class = classes.with_name(class, &name);
  }
  let value = match (target, final_class) {
    (Some(target), Some(final_class)) if is_late => {
      if !is_replaceable {
        class = assign(final_class, without_name(class));
      }
      let evaluation = match wrap(class, wrappers, &mut variables) {
        (class, Some(id)) => declare(VarDeclKind::Const, [(id, Some(class))]),
        (class, None) => class.into_stmt(),
      };
      stmts.insert(0, evaluation);
      target.into()
    }
    (Some(target), None) if is_late => {
      stmts.insert(
        0,
        declare(VarDeclKind::Const, [(target.clone(), Some(without_name(class)))]),
      );
      target.into()
    }
    _ => class,
  };
  if let Some((id, base)) = base {
    stmts.insert(0, declare(VarDeclKind::Const, [(id, Some(*base))]));
  }
  stmts.push(value.into_return_stmt().into());
  if is_shadowed {
    let block = BlockStmt {
      stmts,
      ..Default::default()
    };
    stmts = vec![block.into()];
  }
  if !variables.is_empty() {
    variables.sort_by_key(|(_, value)| value.is_some());
    stmts.insert(0, declare(VarDeclKind::Let, variables));
  }
  let around = Around {
    arg: shared_name,
    is_strict: is_strict && !classes.is_module,
    stmts,
  };
  Lowered::Value(around.into_call())
}

/// Evaluates a class as a part of the ones with its private static members. Returns the last one and its variable.
pub(super) fn wrap(
  mut class: Expr,
  wrappers: Vec<PrivateStatics>,
  variables: &mut Vec<(Ident, Option<Expr>)>,
) -> (Expr, Option<Ident>) {
  let mut last: Option<Ident> = None;
  for wrapper in wrappers {
    if let Some(id) = last {
      variables.push((id.clone(), None));
      class = assign(id, class);
    }
    let (id, wrapper) = wrapper.wrap(class);
    class = wrapper;
    last = Some(id);
  }
  (class, last)
}
