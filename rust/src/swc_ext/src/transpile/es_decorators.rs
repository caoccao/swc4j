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

//! Runs the ES decorator transform of SWC, and keeps the evaluation of each
//! class in its place.
//!
//! SWC moves the computed keys and the decorators of a class in front of the
//! statement around it. There they have other variables, run in another order
//! and even if the program never reaches the class, e.g. in
//! `key => class { [key()]() {} }`. A class evaluates its base class first,
//! and then the decorators and the key of each member, so the keys are the
//! places where all of this can happen:
//!
//! ```js
//! class C extends B() { @d() m() {} @e() [k()] = 1; @f() #p; }
//! // becomes
//! class C extends B() {
//!   [(_dec = d(), "m")]() {}
//!   [(_dec1 = e(), _computedKey = _to_property_key(k()), _dec2 = f(), _computedKey)] = ...;
//!   #p = ...;
//! }
//! ```
//!
//! SWC does not move identifiers. So identifiers replace the expressions, which
//! wait next to the class, where SWC transforms the classes in them. They
//! return to the keys afterwards. A class without decorators and accessors
//! gets its keys back unchanged.
//!
//! The variables that SWC generates belong to the statements around a class. A
//! function, a loop, a field or a default value that evaluates a class more
//! than once needs its own statements for them.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::util::take::Take;
use swc_common::{BytePos, DUMMY_SP, Spanned};
use swc_ecma_ast::*;
use swc_ecma_transforms_base::helper_expr;
use swc_ecma_transforms_proposal::decorator_2022_03::decorator_2022_03;
use swc_ecma_utils::number::ToJsString;
use swc_ecma_utils::{ExprFactory, find_pat_ids, is_maybe_branch_directive};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type};

use super::var_decl_imports::{MarkErasedFields, count_directives, erased_member};

/// Transforms the decorators and the accessors of a module, if it has any.
pub(super) fn transform(module: &mut Module) {
  if !has_lowered_class(module) {
    return;
  }
  module.visit_mut_with(&mut MarkErasedFields::default());
  let mut assigned = Assigned::default();
  module.visit_with(&mut assigned);
  let mut classes = Classes {
    assigned: assigned.0,
    count: 0,
    in_params: false,
    marker: Ident::new_private("_class".into(), DUMMY_SP),
    placeholders: HashMap::new(),
    positions: HashMap::new(),
    variables: vec![],
  };
  module.visit_mut_with(&mut classes);
  let mut program = Program::Module(module.take()).apply(decorator_2022_03());
  let mut waiting = Waiting {
    marker: &classes.marker,
    exprs: HashMap::new(),
  };
  program.visit_mut_with(&mut waiting);
  let exprs = waiting.exprs;
  program.visit_mut_with(&mut Restore {
    exprs,
    names: HashMap::new(),
    placeholders: &classes.placeholders,
    positions: &classes.positions,
  });
  if let Program::Module(result) = program {
    *module = result;
  }
}

/// Whether a class needs the transform. Engines do not know `accessor` either.
fn is_lowered(class: &Class) -> bool {
  !class.decorators.is_empty()
    || class.body.iter().any(|member| match member {
      ClassMember::AutoAccessor(_) => true,
      ClassMember::ClassProp(prop) => !prop.decorators.is_empty(),
      ClassMember::Method(method) => !method.function.decorators.is_empty(),
      ClassMember::PrivateMethod(method) => !method.function.decorators.is_empty(),
      ClassMember::PrivateProp(prop) => !prop.decorators.is_empty(),
      _ => false,
    })
}

fn has_lowered_class(node: &impl VisitWith<LoweredClass>) -> bool {
  let mut class = LoweredClass(false);
  node.visit_with(&mut class);
  class.0
}

struct LoweredClass(bool);

impl Visit for LoweredClass {
  noop_visit_type!();

  fn visit_class(&mut self, class: &Class) {
    self.0 |= is_lowered(class);
    class.visit_children_with(self);
  }
}

/// The variables that some code changes after their declaration.
#[derive(Default)]
struct Assigned(HashSet<Id>);

impl Visit for Assigned {
  noop_visit_type!();

  fn visit_assign_expr(&mut self, assign: &AssignExpr) {
    match &assign.left {
      AssignTarget::Pat(pat) => self.0.extend(find_pat_ids::<_, Id>(pat)),
      AssignTarget::Simple(SimpleAssignTarget::Ident(id)) => drop(self.0.insert(id.to_id())),
      AssignTarget::Simple(_) => {}
    }
    assign.visit_children_with(self);
  }

  fn visit_for_head(&mut self, head: &ForHead) {
    if let ForHead::Pat(pat) = head {
      self.0.extend(find_pat_ids::<_, Id>(pat));
    }
    head.visit_children_with(self);
  }

  fn visit_update_expr(&mut self, update: &UpdateExpr) {
    if let Expr::Ident(id) = crate::type_only::value_expr(&update.arg) {
      self.0.insert(id.to_id());
    }
    update.visit_children_with(self);
  }
}

/// What an identifier for a key stands for after its first use.
struct Placeholder {
  key: PropName,
  /// The key as an argument of the decorators.
  name: Expr,
}

/// What a class with decorators needs again after the transform.
#[derive(Default)]
struct Position {
  /// A key that only exists to evaluate decorators, because the class has no other one.
  host: Option<Id>,
  /// The name that an anonymous class with decorators gets from its variable or property.
  label: Option<Expr>,
  /// The name of the class in its own keys, where it has no value yet, and in the functions in them.
  own_name: Option<Id>,
  decorated_name: Option<Id>,
}

struct Classes {
  assigned: HashSet<Id>,
  /// The number of transformed classes in the current statements.
  count: usize,
  /// The function in the calls that hold the expressions next to a class.
  marker: Ident,
  placeholders: HashMap<Id, Placeholder>,
  /// SWC keeps the position of the name of a class, or else the one of the class.
  positions: HashMap<BytePos, Position>,
  /// Whether the current code belongs to the parameters of a function.
  in_params: bool,
  /// The variables of the current statements.
  variables: Vec<Ident>,
}

/// The identifiers of keys, and the expressions that wait for them next to the class.
type Pairs = Vec<(Ident, Expr)>;

/// The last key of a class that can evaluate something.
struct LastKey {
  member: usize,
  pair: Option<usize>,
  /// The value of the key, or an invalid expression if only the class uses it.
  value: Expr,
}

impl Classes {
  fn variable(&mut self, name: &str) -> Ident {
    let id = Ident::new_private(name.into(), DUMMY_SP);
    self.variables.push(id.clone());
    id
  }

  /// `_dec = d()`. A name can stay if it always has the same value.
  fn evaluate_decorators(&mut self, decorators: &mut [Decorator]) -> Vec<Expr> {
    let mut exprs = vec![];
    for decorator in decorators {
      if matches!(&*decorator.expr, Expr::Ident(id) if !self.assigned.contains(&id.to_id())) {
        continue;
      }
      let id = self.variable("_dec");
      let expr = std::mem::replace(&mut decorator.expr, id.clone().into());
      exprs.push(assign(id, *expr));
    }
    exprs
  }

  /// The identifier for a key. A key that is no expression has the same text at each use.
  fn placeholder(&mut self, name: &str, key: PropName, value: Expr) -> Ident {
    let id = Ident::new_private(name.into(), key.span());
    let placeholder = Placeholder { key, name: value };
    self.placeholders.insert(id.to_id(), placeholder);
    id
  }

  /// Replaces the keys of a class by identifiers. Returns the expressions in the order of their evaluation.
  fn class(&mut self, class: &mut Class, position: BytePos, is_declaration: bool) -> Pairs {
    let mut pairs = Pairs::new();
    if !is_lowered(class) {
      for key in class.body.iter_mut().filter_map(public_key) {
        let name = literal_key(key);
        if matches!(key, PropName::Ident(_)) || matches!(key, PropName::Computed(key) if key.expr.is_ident()) {
          continue;
        }
        let span = key.span();
        let original = std::mem::replace(key, PropName::Ident(IdentName::new("_".into(), span)));
        let id = match original {
          PropName::Computed(key) if name.is_none() => {
            let id = self.placeholder("_key", PropName::Ident(IdentName::default()), Expr::dummy());
            pairs.push((id.clone(), *key.expr));
            id
          }
          original => self.placeholder("_key", original, Expr::dummy()),
        };
        *key = computed(span, id.into());
      }
      return pairs;
    }
    self.count += 1;
    // SWC would mix up a class in the base class with this one.
    if let Some(base) = &mut class.super_class
      && has_lowered_class(&**base)
    {
      let id = Ident::new_private("_super".into(), DUMMY_SP);
      pairs.push((id.clone(), std::mem::replace(&mut **base, id.into())));
    }
    // SWC moves the static fields of a decorated class to another class, whose keys run later.
    let has_static_member = class.body.iter().any(|member| match member {
      ClassMember::AutoAccessor(member) => member.is_static,
      ClassMember::ClassProp(member) => member.is_static,
      ClassMember::Method(member) => member.is_static,
      ClassMember::PrivateMethod(member) => member.is_static,
      ClassMember::PrivateProp(member) => member.is_static,
      ClassMember::StaticBlock(_) => true,
      _ => false,
    });
    let is_moved = is_declaration && !class.decorators.is_empty() && has_static_member;
    // The expressions that no key has evaluated yet.
    let mut pending: Vec<Expr> = vec![];
    let mut last: Option<LastKey> = None;
    for (index, member) in class.body.iter_mut().enumerate() {
      if erased_member(member) {
        continue;
      }
      let decorators = match member {
        ClassMember::AutoAccessor(member) => &mut member.decorators,
        ClassMember::ClassProp(member) => &mut member.decorators,
        ClassMember::Method(member) => &mut member.function.decorators,
        ClassMember::PrivateMethod(member) => &mut member.function.decorators,
        ClassMember::PrivateProp(member) => &mut member.decorators,
        _ => continue,
      };
      let is_decorated = !decorators.is_empty();
      pending.extend(self.evaluate_decorators(decorators));
      let needs_name = is_decorated
        || match member {
          ClassMember::AutoAccessor(_) => true,
          ClassMember::ClassProp(prop) => {
            !prop.is_static
              && prop
                .value
                .as_deref()
                .is_some_and(|value| gets_name(self.held_class(value)))
          }
          _ => false,
        };
      let is_elsewhere = is_moved && matches!(member, ClassMember::ClassProp(prop) if prop.is_static);
      let Some(key) = public_key(member) else { continue };
      let span = key.span();
      if let Some(name) = literal_key(key) {
        let text: Expr = Str::from(name.clone()).into();
        if is_elsewhere || pending.is_empty() {
          if !matches!(key, PropName::Ident(_)) {
            let original = std::mem::replace(key, PropName::Ident(IdentName::default()));
            let id = self.placeholder("_computedKey", original, text.clone());
            *key = computed(span, id.into());
          }
          if !is_elsewhere {
            last = Some(LastKey {
              member: index,
              pair: None,
              value: text,
            });
          }
          continue;
        }
        let original = std::mem::replace(key, PropName::Ident(IdentName::default()));
        // The names of the generated variables follow the key.
        let label = if original.is_ident() { &*name } else { "_computedKey" };
        let id = self.placeholder(label, original, text.clone());
        *key = computed(span, id.clone().into());
        pairs.push((id, sequence(pending.split_off(0), text.clone())));
        last = Some(LastKey {
          member: index,
          pair: Some(pairs.len() - 1),
          value: text,
        });
        continue;
      }
      let PropName::Computed(ComputedPropName { expr, .. }) = key else {
        continue;
      };
      let label = match &**expr {
        Expr::Ident(id) => id.sym.clone(),
        _ => Atom::from("_computedKey"),
      };
      let expr = *expr.take();
      if !needs_name && !is_elsewhere {
        let id = self.placeholder(&label, PropName::Ident(IdentName::default()), Expr::dummy());
        *key = computed(span, id.clone().into());
        pairs.push((id, sequence(pending.split_off(0), expr)));
        last = Some(LastKey {
          member: index,
          pair: Some(pairs.len() - 1),
          value: Expr::dummy(),
        });
        continue;
      }
      let variable = self.variable("_computedKey");
      let value: Expr = variable.clone().into();
      let evaluation = assign(variable, to_property_key(expr));
      let id = self.placeholder(&label, computed(span, value.clone()), value.clone());
      *key = computed(span, id.clone().into());
      if is_elsewhere {
        pending.push(evaluation);
      } else {
        pairs.push((id, sequence(pending.split_off(0), evaluation)));
        last = Some(LastKey {
          member: index,
          pair: Some(pairs.len() - 1),
          value,
        });
      }
    }
    if !pending.is_empty() {
      self.evaluate_last(class, position, &mut pairs, last, pending);
    }
    if !class.decorators.is_empty() {
      self.mark_own_name(position, &mut pairs, is_declaration);
    }
    pairs
  }

  /// The decorators after the last key run together with it.
  fn evaluate_last(
    &mut self,
    class: &mut Class,
    position: BytePos,
    pairs: &mut Pairs,
    last: Option<LastKey>,
    pending: Vec<Expr>,
  ) {
    let Some(LastKey { member, pair, value }) = last else {
      let id = Ident::new_private("_key".into(), DUMMY_SP);
      self.positions.entry(position).or_default().host = Some(id.to_id());
      pairs.push((id, sequence(pending, Str::from("_").into())));
      return;
    };
    if let Some((_, expr)) = pair.and_then(|pair| pairs.get_mut(pair)) {
      let mut evaluation = expr.take();
      let value = if value.is_invalid() {
        // Nothing else uses this key.
        let variable = self.variable("_computedKey");
        let value: Expr = variable.clone().into();
        evaluation = match evaluation {
          Expr::Seq(mut seq) => {
            let key = seq.exprs.pop().map_or_else(Expr::dummy, |key| *key);
            seq.exprs.push(Box::new(assign(variable, to_property_key(key))));
            Expr::Seq(seq)
          }
          key => assign(variable, to_property_key(key)),
        };
        value
      } else {
        value
      };
      // A literal key is the value of its own expression.
      if value.is_lit()
        && let Expr::Seq(seq) = &mut evaluation
      {
        seq.exprs.pop();
      }
      *expr = sequence(std::iter::once(evaluation).chain(pending), value);
      return;
    }
    // The last key is a literal without any decorators before it.
    let Some(key) = class.body.get_mut(member).and_then(public_key) else {
      return;
    };
    let span = key.span();
    let known = match &*key {
      PropName::Computed(ComputedPropName { expr, .. }) => expr.as_ident().cloned(),
      _ => None,
    };
    let id = known.unwrap_or_else(|| {
      let original = std::mem::replace(key, PropName::Ident(IdentName::default()));
      let label = literal_key(&original).unwrap_or_default();
      let id = self.placeholder(&label, original, value.clone());
      *key = computed(span, id.clone().into());
      id
    });
    pairs.push((id, sequence(pending, value)));
  }

  /// In its keys, the name of a class has no value yet. Functions in them can use the decorated class later.
  fn mark_own_name(&mut self, position: BytePos, pairs: &mut Pairs, is_declaration: bool) {
    let known = self.positions.entry(position).or_default();
    let Some(id) = known.own_name.take() else { return };
    let mut names = OwnName {
      id,
      own: Ident::new_private("_own".into(), DUMMY_SP),
      // SWC renames each other use of a declared class itself.
      decorated: (!is_declaration).then(|| Ident::new_private("_decorated".into(), DUMMY_SP)),
      in_function: false,
    };
    pairs.iter_mut().for_each(|(_, expr)| expr.visit_mut_with(&mut names));
    known.own_name = Some(names.own.to_id());
    known.decorated_name = names.decorated.as_ref().map(Ident::to_id);
  }

  /// The class in a call that also holds the expressions of its keys, or another value itself.
  fn held_class<'e>(&self, value: &'e Expr) -> &'e Expr {
    match value.unwrap_parens() {
      Expr::Call(CallExpr {
        callee: Callee::Expr(callee),
        args,
        ..
      }) if callee.as_ident().is_some_and(|id| id.to_id() == self.marker.to_id()) => {
        args.first().map_or(value, |class| &class.expr)
      }
      value => value,
    }
  }

  /// The call that holds a class expression and the expressions of its keys.
  fn hold(&self, class: Option<Expr>, pairs: Pairs) -> Expr {
    let pairs = pairs.into_iter().flat_map(|(id, expr)| [id.into(), expr]);
    let args = class.into_iter().chain(pairs);
    let args = args.map(|expr| ExprOrSpread::from(Box::new(expr))).collect();
    self.marker.clone().as_call(DUMMY_SP, args)
  }

  fn declaration(&mut self, id: Option<&Ident>, class: &mut Class) -> Option<Stmt> {
    let position = id.map_or(class.span.lo, |id| id.span.lo);
    if let Some(id) = id
      && !class.decorators.is_empty()
    {
      self.positions.entry(position).or_default().own_name = Some(id.to_id());
    }
    let pairs = self.class(class, position, true);
    (!pairs.is_empty()).then(|| self.hold(None, pairs).into_stmt())
  }

  /// Runs `visit` for statements with variables of their own, and declares them.
  fn statements<T>(
    &mut self,
    stmts: &mut Vec<T>,
    visit: impl FnOnce(&mut Self, &mut Vec<T>),
    directives: impl Fn(&[T]) -> usize,
  ) where
    T: From<Stmt>,
  {
    let count = std::mem::take(&mut self.count);
    let variables = std::mem::take(&mut self.variables);
    visit(self, stmts);
    self.count = count;
    let variables = std::mem::replace(&mut self.variables, variables);
    if !variables.is_empty() {
      stmts.insert(directives(stmts), declare(variables).into());
    }
  }

  /// `(() => { return value; })()`, if the value has a transformed class. A class without a name gets the one of its
  /// field or variable.
  fn isolate(&mut self, value: &mut Expr, name: Option<Expr>) {
    let is_anonymous = Self::is_anonymous(value);
    if let Some(name) = &name {
      self.name_class(value, || name.clone());
    }
    let Some(variables) = self.repeated(|this| value.visit_mut_with(this)) else {
      return;
    };
    let mut result = value.take();
    if let Some(name) = name.filter(|_| is_anonymous) {
      result = with_name(result, name);
    }
    let mut stmts = vec![];
    if !variables.is_empty() {
      stmts.push(declare(variables));
    }
    stmts.push(result.into_return_stmt().into());
    *value = ArrowExpr {
      body: Box::new(ArrowFunctionBody::FunctionBody(FunctionBody { span: DUMMY_SP, stmts })),
      ..Default::default()
    }
    .as_call(DUMMY_SP, vec![]);
  }

  /// SWC returns a class with decorators as the last value of a sequence, which has no name.
  fn name_class(&mut self, value: &Expr, name: impl FnOnce() -> Expr) {
    if let Expr::Class(ClassExpr { ident: None, class }) = value.unwrap_parens()
      && !class.decorators.is_empty()
    {
      self.positions.entry(class.span.lo).or_default().label = Some(name());
    }
  }

  /// Whether a class gets its name from its variable or property, and keeps it after the transform.
  fn is_anonymous(value: &Expr) -> bool {
    matches!(value.unwrap_parens(), Expr::Class(class) if class.ident.is_none() && class.class.decorators.is_empty())
  }

  /// The value of a field runs for each object. SWC also mixes up a class in it with the one around it.
  fn field(&mut self, key: Option<&mut PropName>, private: Option<&Atom>, value: &mut Option<Box<Expr>>) {
    let Some(value) = value else { return };
    if !has_lowered_class(&**value) {
      return value.visit_mut_with(self);
    }
    let name = match (key, private) {
      (Some(key), _) => match literal_key(key) {
        Some(name) => Some(Str::from(name).into()),
        None => match key {
          // The name of an anonymous class is the value of the key.
          PropName::Computed(key)
            if value
              .unwrap_parens()
              .as_class()
              .is_some_and(|class| class.ident.is_none()) =>
          {
            let variable = self.variable("_computedKey");
            let expr = to_property_key(*key.expr.take());
            *key.expr = assign(variable.clone(), expr);
            Some(variable.into())
          }
          _ => None,
        },
      },
      (None, Some(name)) => Some(Str::from(format!("#{name}")).into()),
      (None, None) => None,
    };
    self.isolate(value, name);
  }

  /// Visits code that can run more than once. Returns the variables that it needs each time, if it has a transformed class.
  fn repeated(&mut self, visit: impl FnOnce(&mut Self)) -> Option<Vec<Ident>> {
    let count = std::mem::take(&mut self.count);
    let variables = std::mem::take(&mut self.variables);
    visit(self);
    let is_changed = std::mem::replace(&mut self.count, count) > 0;
    let variables = std::mem::replace(&mut self.variables, variables);
    (is_changed || !variables.is_empty()).then_some(variables)
  }

  fn loop_body(&mut self, body: &mut Stmt) {
    if let Some(variables) = self.repeated(|this| body.visit_mut_with(this)) {
      let declaration = (!variables.is_empty()).then(|| declare(variables));
      *body = BlockStmt {
        stmts: declaration.into_iter().chain([body.take()]).collect(),
        ..Default::default()
      }
      .into();
    }
  }
}

impl VisitMut for Classes {
  noop_visit_mut_type!();

  fn visit_mut_arrow_expr(&mut self, arrow: &mut ArrowExpr) {
    let parent = std::mem::replace(&mut self.in_params, true);
    arrow.params.visit_mut_with(self);
    self.in_params = false;
    match &mut *arrow.body {
      ArrowFunctionBody::Expr(expr) => {
        if let Some(variables) = self.repeated(|this| expr.visit_mut_with(this)) {
          let result = Stmt::from(expr.take().into_return_stmt());
          let mut stmts = vec![];
          if !variables.is_empty() {
            stmts.push(declare(variables));
          }
          stmts.push(result);
          *arrow.body = ArrowFunctionBody::FunctionBody(FunctionBody { span: DUMMY_SP, stmts });
        }
      }
      ArrowFunctionBody::FunctionBody(body) => body.visit_mut_with(self),
    }
    self.in_params = parent;
  }

  fn visit_mut_assign_expr(&mut self, assign: &mut AssignExpr) {
    if matches!(
      assign.op,
      AssignOp::Assign | AssignOp::AndAssign | AssignOp::NullishAssign | AssignOp::OrAssign
    ) && let Some(id) = assign.left.as_ident()
    {
      self.name_class(&assign.right, || Str::from(id.sym.clone()).into());
    }
    assign.visit_mut_children_with(self);
  }

  fn visit_mut_assign_pat(&mut self, pat: &mut AssignPat) {
    let name: Option<Expr> = pat.left.as_ident().map(|id| Str::from(id.sym.clone()).into());
    if !self.in_params {
      if let Some(name) = name {
        self.name_class(&pat.right, || name);
      }
      return pat.visit_mut_children_with(self);
    }
    pat.left.visit_mut_with(self);
    self.isolate(&mut pat.right, name);
  }

  fn visit_mut_assign_pat_prop(&mut self, prop: &mut AssignPatProp) {
    let name = Str::from(prop.key.sym.clone());
    let Some(value) = &mut prop.value else { return };
    if self.in_params {
      self.isolate(value, Some(name.into()));
    } else {
      self.name_class(value, || name.into());
      value.visit_mut_with(self);
    }
  }

  fn visit_mut_auto_accessor(&mut self, accessor: &mut AutoAccessor) {
    accessor.decorators.visit_mut_with(self);
    accessor.key.visit_mut_with(self);
    match &mut accessor.key {
      Key::Private(name) => self.field(None, Some(&name.name), &mut accessor.value),
      Key::Public(key) => self.field(Some(key), None, &mut accessor.value),
    }
  }

  fn visit_mut_class_prop(&mut self, prop: &mut ClassProp) {
    prop.decorators.visit_mut_with(self);
    prop.key.visit_mut_with(self);
    self.field(Some(&mut prop.key), None, &mut prop.value);
  }

  fn visit_mut_constructor(&mut self, constructor: &mut Constructor) {
    let parent = std::mem::replace(&mut self.in_params, true);
    constructor.params.visit_mut_with(self);
    self.in_params = false;
    constructor.body.visit_mut_with(self);
    self.in_params = parent;
  }

  fn visit_mut_do_while_stmt(&mut self, stmt: &mut DoWhileStmt) {
    stmt.test.visit_mut_with(self);
    self.loop_body(&mut stmt.body);
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    expr.visit_mut_children_with(self);
    let Expr::Class(ClassExpr { ident, class }) = expr else {
      return;
    };
    let position = ident.as_ref().map_or(class.span.lo, |id| id.span.lo);
    if let Some(id) = ident
      && !class.decorators.is_empty()
    {
      self.positions.entry(position).or_default().own_name = Some(id.to_id());
    }
    let decorators = self.evaluate_decorators(&mut class.decorators);
    let pairs = self.class(class, position, false);
    if !pairs.is_empty() {
      *expr = self.hold(Some(expr.take()), pairs);
    }
    if !decorators.is_empty() {
      *expr = sequence(decorators, expr.take());
    }
  }

  fn visit_mut_for_in_stmt(&mut self, stmt: &mut ForInStmt) {
    stmt.left.visit_mut_with(self);
    stmt.right.visit_mut_with(self);
    self.loop_body(&mut stmt.body);
  }

  fn visit_mut_for_of_stmt(&mut self, stmt: &mut ForOfStmt) {
    stmt.left.visit_mut_with(self);
    stmt.right.visit_mut_with(self);
    self.loop_body(&mut stmt.body);
  }

  fn visit_mut_for_stmt(&mut self, stmt: &mut ForStmt) {
    stmt.init.visit_mut_with(self);
    stmt.test.visit_mut_with(self);
    stmt.update.visit_mut_with(self);
    self.loop_body(&mut stmt.body);
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    function.decorators.visit_mut_with(self);
    let parent = std::mem::replace(&mut self.in_params, true);
    function.params.visit_mut_with(self);
    self.in_params = false;
    function.body.visit_mut_with(self);
    self.in_params = parent;
  }

  fn visit_mut_key_value_prop(&mut self, prop: &mut KeyValueProp) {
    if let Some(name) = literal_key(&prop.key).filter(|_| !super::output_syntax::is_prototype(&prop.key)) {
      self.name_class(&prop.value, || Str::from(name).into());
    }
    prop.visit_mut_children_with(self);
  }

  fn visit_mut_module_items(&mut self, items: &mut Vec<ModuleItem>) {
    let visit = |this: &mut Self, items: &mut Vec<ModuleItem>| {
      for mut item in std::mem::take(items) {
        item.visit_mut_children_with(this);
        let held = match &mut item {
          ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(ExportDecl {
            decl: Decl::Class(class),
            ..
          }))
            if !class.declare =>
          {
            this.declaration(Some(&class.ident), &mut class.class)
          }
          ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultDecl(ExportDefaultDecl {
            decl: DefaultDecl::Class(ClassExpr { ident, class }),
            ..
          })) => {
            if ident.is_none() && !class.decorators.is_empty() {
              // SWC would create a name without a position.
              let span = class.span.with_hi(class.span.lo + BytePos(1));
              *ident = Some(Ident::new_private("_default".into(), span));
            }
            this.declaration(ident.as_ref(), class)
          }
          ModuleItem::Stmt(Stmt::Decl(Decl::Class(class))) if !class.declare => {
            this.declaration(Some(&class.ident), &mut class.class)
          }
          _ => None,
        };
        items.push(item);
        items.extend(held.map(ModuleItem::from));
      }
    };
    self.statements(items, visit, count_directives);
  }

  fn visit_mut_private_prop(&mut self, prop: &mut PrivateProp) {
    prop.decorators.visit_mut_with(self);
    self.field(None, Some(&prop.key.name), &mut prop.value);
  }

  fn visit_mut_stmts(&mut self, stmts: &mut Vec<Stmt>) {
    let visit = |this: &mut Self, stmts: &mut Vec<Stmt>| {
      for mut stmt in std::mem::take(stmts) {
        stmt.visit_mut_children_with(this);
        let held = match &mut stmt {
          Stmt::Decl(Decl::Class(class)) if !class.declare => this.declaration(Some(&class.ident), &mut class.class),
          _ => None,
        };
        stmts.push(stmt);
        stmts.extend(held);
      }
    };
    let directives = |stmts: &[Stmt]| stmts.iter().take_while(|stmt| is_maybe_branch_directive(stmt)).count();
    self.statements(stmts, visit, directives);
  }

  fn visit_mut_var_declarator(&mut self, decl: &mut VarDeclarator) {
    if let (Pat::Ident(id), Some(value)) = (&decl.name, &decl.init) {
      self.name_class(value, || Str::from(id.sym.clone()).into());
    }
    decl.visit_mut_children_with(self);
  }

  fn visit_mut_while_stmt(&mut self, stmt: &mut WhileStmt) {
    stmt.test.visit_mut_with(self);
    self.loop_body(&mut stmt.body);
  }
}

/// Replaces the name of a class in its keys.
struct OwnName {
  id: Id,
  own: Ident,
  decorated: Option<Ident>,
  in_function: bool,
}

impl VisitMut for OwnName {
  noop_visit_mut_type!();

  fn visit_mut_arrow_expr(&mut self, arrow: &mut ArrowExpr) {
    let parent = std::mem::replace(&mut self.in_function, true);
    arrow.visit_mut_children_with(self);
    self.in_function = parent;
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    let parent = std::mem::replace(&mut self.in_function, true);
    function.visit_mut_children_with(self);
    self.in_function = parent;
  }

  fn visit_mut_ident(&mut self, id: &mut Ident) {
    if id.to_id() == self.id {
      let name = if self.in_function {
        self.decorated.as_ref()
      } else {
        Some(&self.own)
      };
      if let Some(name) = name {
        *id = Ident::new(name.sym.clone(), id.span, name.ctxt);
      }
    }
  }

  fn visit_mut_prop(&mut self, prop: &mut Prop) {
    if let Prop::Shorthand(id) = prop
      && id.to_id() == self.id
    {
      *prop = Prop::KeyValue(KeyValueProp {
        key: PropName::Ident(id.clone().into()),
        value: Box::new(id.clone().into()),
      });
    }
    prop.visit_mut_children_with(self);
  }
}

/// Collects the expressions that waited next to their classes.
struct Waiting<'a> {
  marker: &'a Ident,
  exprs: HashMap<Id, Expr>,
}

impl Waiting<'_> {
  fn is_held(&self, expr: &Expr) -> bool {
    matches!(expr, Expr::Call(CallExpr { callee: Callee::Expr(callee), .. })
      if callee.as_ident().is_some_and(|id| id.to_id() == self.marker.to_id()))
  }

  /// Returns the class, if the call has one.
  fn take(&mut self, expr: &mut Expr) -> Option<Expr> {
    let Expr::Call(call) = expr else { return None };
    let mut args: Vec<_> = call.args.drain(..).map(|arg| *arg.expr).collect();
    let class = (args.len() % 2 == 1).then(|| args.remove(0));
    let mut args = args.into_iter();
    while let (Some(Expr::Ident(id)), Some(expr)) = (args.next(), args.next()) {
      self.exprs.insert(id.to_id(), expr);
    }
    class
  }

  fn is_held_stmt(&self, stmt: &Stmt) -> bool {
    matches!(stmt, Stmt::Expr(ExprStmt { expr, .. }) if matches!(&**expr, Expr::Call(call) if call.args.len() % 2 == 0)
      && self.is_held(expr))
  }
}

impl VisitMut for Waiting<'_> {
  noop_visit_mut_type!();

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    expr.visit_mut_children_with(self);
    if self.is_held(expr) {
      *expr = self.take(expr).unwrap_or_else(Expr::dummy);
    }
  }

  fn visit_mut_module_items(&mut self, items: &mut Vec<ModuleItem>) {
    items.retain_mut(|item| match item {
      ModuleItem::Stmt(stmt) if self.is_held_stmt(stmt) => {
        stmt.visit_mut_children_with(&mut *self);
        false
      }
      _ => true,
    });
    items.visit_mut_children_with(self);
  }

  fn visit_mut_stmts(&mut self, stmts: &mut Vec<Stmt>) {
    stmts.retain_mut(|stmt| {
      let is_held = self.is_held_stmt(stmt);
      if is_held {
        stmt.visit_mut_children_with(&mut *self);
      }
      !is_held
    });
    stmts.visit_mut_children_with(self);
  }
}

/// Moves the expressions to the keys of the final classes.
struct Restore<'a> {
  exprs: HashMap<Id, Expr>,
  /// The final names of the classes with decorators.
  names: HashMap<Id, Ident>,
  placeholders: &'a HashMap<Id, Placeholder>,
  positions: &'a HashMap<BytePos, Position>,
}

impl Restore<'_> {
  fn class(&mut self, id: Option<&Ident>, class: &mut Class) {
    let position = id.map_or(class.span.lo, |id| id.span.lo);
    // The class around the static fields has another name, or none.
    if let Some(position) = self.positions.get(&position) {
      if let (Some(own), Some(id)) = (&position.own_name, id) {
        self.names.insert(own.clone(), id.clone());
      }
      if let Some(expr) = position.host.as_ref().and_then(|host| self.exprs.remove(host)) {
        let field = ClassProp {
          key: computed(DUMMY_SP, expr),
          is_static: true,
          ..Default::default()
        };
        let delete = UnaryExpr {
          span: DUMMY_SP,
          op: UnaryOp::Delete,
          arg: Box::new(ThisExpr { span: DUMMY_SP }.make_member("_".into()).into()),
        };
        if let Some(ClassMember::StaticBlock(block)) = class.body.first_mut() {
          block.body.stmts.insert(0, delete.into_stmt());
        }
        class.body.insert(0, ClassMember::ClassProp(field));
      }
    }
    class.visit_mut_children_with(self);
  }
}

impl VisitMut for Restore<'_> {
  noop_visit_mut_type!();

  fn visit_mut_block_stmt(&mut self, block: &mut BlockStmt) {
    block.visit_mut_children_with(self);
    // A class in a loop has its own variables each time.
    block.stmts.iter_mut().for_each(scope_variables);
  }

  fn visit_mut_class_decl(&mut self, class: &mut ClassDecl) {
    self.class(Some(&class.ident), &mut class.class);
  }

  fn visit_mut_class_expr(&mut self, class: &mut ClassExpr) {
    self.class(class.ident.as_ref(), &mut class.class);
  }

  /// SWC runs other code before the value of a field, e.g. `(_initProto(this), () => {})`, so that a function in it gets
  /// no name.
  fn visit_mut_class_prop(&mut self, prop: &mut ClassProp) {
    prop.visit_mut_children_with(self);
    if let Some(Expr::Seq(SeqExpr { span: DUMMY_SP, exprs })) = prop.value.as_deref_mut()
      && let Some(value) = exprs.last_mut().filter(|value| gets_name(value))
      && let Some(name) = key_value(&prop.key)
    {
      **value = with_name(value.take(), name);
    }
  }

  fn visit_mut_module_items(&mut self, items: &mut Vec<ModuleItem>) {
    items.visit_mut_children_with(self);
    merge_variables(items.iter_mut().filter_map(ModuleItem::as_mut_stmt));
    items.retain(|item| !item.as_stmt().is_some_and(is_empty_declaration));
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    match expr {
      Expr::Ident(id) => {
        let id = id.to_id();
        if let Some(Placeholder { name, .. }) = self.placeholders.get(&id) {
          *expr = name.clone();
          return;
        }
        if let Some(waiting) = self.exprs.remove(&id) {
          *expr = waiting;
        }
      }
      // SWC returns the decorated class after the original one.
      Expr::Seq(SeqExpr { exprs, .. }) => {
        if let [.., first, second] = exprs.as_slice()
          && let (Expr::Class(ClassExpr { ident: Some(id), .. }), Expr::Ident(decorated)) = (&**first, &**second)
          && let Some(Position {
            decorated_name: Some(name),
            ..
          }) = self.positions.get(&id.span.lo)
        {
          self.names.insert(name.clone(), decorated.clone());
        }
      }
      _ => {}
    }
    expr.visit_mut_children_with(self);
    if let Expr::Seq(SeqExpr { exprs, .. }) = expr
      && let [.., first, _] = exprs.as_mut_slice()
      && let Expr::Class(ClassExpr { ident: None, class }) = &**first
      && let Some(Position { label: Some(name), .. }) = self.positions.get(&class.span.lo)
    {
      let mut name = name.clone();
      name.visit_mut_with(self);
      **first = with_name(first.take(), name);
    }
    if let Expr::Seq(SeqExpr { exprs, .. }) = expr
      && let Some(Expr::Seq(last)) = exprs.last_mut().map(|last| &mut **last)
    {
      let last = std::mem::take(&mut last.exprs);
      exprs.pop();
      exprs.extend(last);
    }
  }

  fn visit_mut_ident(&mut self, id: &mut Ident) {
    if let Some(name) = self.names.get(&id.to_id()) {
      *id = Ident::new(name.sym.clone(), id.span, name.ctxt);
    }
  }

  fn visit_mut_prop_name(&mut self, key: &mut PropName) {
    if let PropName::Computed(ComputedPropName { span, expr }) = key
      && let Expr::Ident(id) = &**expr
    {
      let id = id.to_id();
      if let Some(expr) = self.exprs.remove(&id) {
        *key = computed(*span, expr);
      } else if let Some(placeholder) = self.placeholders.get(&id) {
        *key = placeholder.key.clone();
        return;
      }
    }
    key.visit_mut_children_with(self);
  }

  fn visit_mut_stmts(&mut self, stmts: &mut Vec<Stmt>) {
    stmts.visit_mut_children_with(self);
    merge_variables(stmts.iter_mut());
    stmts.retain(|stmt| !is_empty_declaration(stmt));
  }

  fn visit_mut_switch_case(&mut self, case: &mut SwitchCase) {
    case.visit_mut_children_with(self);
    case.cons.iter_mut().for_each(scope_variables);
  }
}

/// Uses `let` for the generated variables of a block.
fn scope_variables(stmt: &mut Stmt) {
  if let Stmt::Decl(Decl::Var(var)) = stmt
    && var.kind == VarDeclKind::Var
    && is_generated(var)
  {
    var.kind = VarDeclKind::Let;
  }
}

/// Whether a statement only declares variables that no code of the program has.
fn is_generated(var: &VarDecl) -> bool {
  let is_private = |id: &BindingIdent| id.sym.starts_with('_');
  let mut decls = var.decls.iter();
  var.span.is_dummy() && decls.all(|decl| decl.init.is_none() && decl.name.as_ident().is_some_and(is_private))
}

/// SWC declares its variables in front of the ones of the keys.
fn merge_variables<'a>(stmts: impl Iterator<Item = &'a mut Stmt>) {
  let mut vars = stmts.filter_map(|stmt| match stmt {
    Stmt::Decl(Decl::Var(var)) if is_generated(var) && var.kind == VarDeclKind::Var => Some(&mut **var),
    _ => None,
  });
  if let (Some(first), Some(second)) = (vars.next(), vars.next()) {
    first.decls.append(&mut second.decls);
  }
}

fn assign(id: Ident, value: Expr) -> Expr {
  value.make_assign_to(AssignOp::Assign, id.into())
}

fn computed(span: swc_common::Span, expr: Expr) -> PropName {
  PropName::Computed(ComputedPropName {
    span,
    expr: Box::new(expr),
  })
}

fn declare(variables: Vec<Ident>) -> Stmt {
  let decls = variables.into_iter().map(|id| VarDeclarator {
    span: DUMMY_SP,
    name: id.into(),
    init: None,
    definite: false,
  });
  VarDecl {
    kind: VarDeclKind::Var,
    decls: decls.collect(),
    ..Default::default()
  }
  .into()
}

fn is_empty_declaration(stmt: &Stmt) -> bool {
  matches!(stmt, Stmt::Decl(Decl::Var(var)) if var.decls.is_empty())
}

/// Whether a value gets the name of its variable or property.
fn gets_name(value: &Expr) -> bool {
  match value.unwrap_parens() {
    Expr::Arrow(_) => true,
    Expr::Class(class) => class.ident.is_none(),
    Expr::Fn(function) => function.ident.is_none(),
    _ => false,
  }
}

/// The value of a key after its evaluation.
fn key_value(key: &PropName) -> Option<Expr> {
  if let Some(name) = literal_key(key) {
    return Some(Str::from(name).into());
  }
  let PropName::Computed(ComputedPropName { expr, .. }) = key else {
    return None;
  };
  let last = match &**expr {
    Expr::Seq(seq) => seq.exprs.last()?,
    _ => expr,
  };
  match &**last {
    Expr::Assign(assign) => Some(assign.left.as_ident()?.id.clone().into()),
    value @ (Expr::Ident(_) | Expr::Lit(_)) => Some(value.clone()),
    _ => None,
  }
}

/// The name of a key whose evaluation does nothing.
fn literal_key(key: &PropName) -> Option<Atom> {
  match key {
    PropName::BigInt(value) => Some(value.value.to_string().into()),
    PropName::Computed(ComputedPropName { expr, .. }) => match &**expr {
      Expr::Lit(Lit::Num(value)) => Some(value.value.to_js_string().into()),
      Expr::Lit(Lit::Str(value)) => value.value.as_atom().cloned(),
      _ => None,
    },
    PropName::Ident(id) => Some(id.sym.clone()),
    PropName::Num(value) => Some(value.value.to_js_string().into()),
    PropName::Str(value) => value.value.as_atom().cloned(),
  }
}

/// The key of a member with a name that other code can use.
fn public_key(member: &mut ClassMember) -> Option<&mut PropName> {
  if erased_member(member) {
    return None;
  }
  match member {
    ClassMember::AutoAccessor(AutoAccessor {
      key: Key::Public(key), ..
    }) => Some(key),
    ClassMember::ClassProp(prop) => Some(&mut prop.key),
    ClassMember::Method(method) => Some(&mut method.key),
    _ => None,
  }
}

/// `(first, second, value)`
fn sequence(exprs: impl IntoIterator<Item = Expr>, value: Expr) -> Expr {
  let mut all: Vec<Box<Expr>> = vec![];
  for expr in exprs.into_iter().chain([value]) {
    match expr {
      Expr::Seq(seq) => all.extend(seq.exprs),
      expr => all.push(Box::new(expr)),
    }
  }
  if all.len() == 1 {
    return *all.remove(0);
  }
  SeqExpr {
    span: DUMMY_SP,
    exprs: all,
  }
  .into()
}

/// `{ [name]: class {} }[name]`, which gives the class its name before its static blocks run.
fn with_name(class: impl Into<Box<Expr>>, name: Expr) -> Expr {
  let prop = KeyValueProp {
    key: computed(DUMMY_SP, name.clone()),
    value: class.into(),
  };
  let object = ObjectLit {
    span: DUMMY_SP,
    props: vec![PropOrSpread::Prop(Box::new(Prop::KeyValue(prop)))],
  };
  object.computed_member(name).into()
}

/// The conversion of a key happens once, although the class and its decorators use it.
fn to_property_key(expr: Expr) -> Expr {
  if matches!(
    expr.unwrap_parens(),
    Expr::Lit(Lit::Num(_) | Lit::Str(_)) | Expr::Tpl(_)
  ) {
    return expr;
  }
  helper_expr!(to_property_key).as_call(DUMMY_SP, vec![expr.as_arg()])
}
