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

//! Finds the computed members of classes and the assigned properties of
//! functions, e.g. `F[k] = 1`.
//!
//! The type of `k` can depend on earlier assignments and conditions. So this
//! follows the statements of the program and of each namespace in the order
//! of execution, as the control flow analysis of TypeScript does. It skips
//! the bodies of functions, whose assignments declare nothing.

use std::collections::HashMap;

use swc_atoms::Atom;
use swc_common::BytePos;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use crate::literal_types::{Binding, Literal, Names, Reference, Type, Widening};
use crate::symbols::{ClassKey, MemberName, Symbols, computed_name, for_each_child};
use crate::type_only::value_expr;

/// More variables with a narrower type than their declared one are not followed, so that the work stays linear.
const MAX_NARROWED: usize = 30;

/// What is known about the variables at a position.
#[derive(Clone)]
pub(crate) struct State {
  pub types: HashMap<Reference, Type>,
  reachable: bool,
}

impl State {
  /// Either of two paths leads to the position.
  fn join(self, other: State) -> State {
    if !self.reachable {
      return other;
    }
    if !other.reachable {
      return self;
    }
    let types = self.types.into_iter().filter_map(|(reference, ty)| {
      let ty = Type::union([Some(ty), Some(other.types.get(&reference)?.clone())])?;
      Some((reference, ty))
    });
    State {
      types: types.collect(),
      reachable: true,
    }
  }

  fn unreachable() -> State {
    State {
      types: HashMap::new(),
      reachable: false,
    }
  }
}

impl<'a> Symbols<'a> {
  /// What a condition tells about the variables if it is true, and if it is false.
  pub fn conditions(&mut self, block: usize, condition: &'a Expr) -> (State, State) {
    let states = self.nested(|symbols| Some(symbols.nested_conditions(block, condition)));
    states.unwrap_or_else(|| {
      let current = State {
        types: self.inference.narrowed.clone(),
        reachable: true,
      };
      (current.clone(), current)
    })
  }

  fn nested_conditions(&mut self, block: usize, condition: &'a Expr) -> (State, State) {
    let current = |symbols: &Self| State {
      types: symbols.inference.narrowed.clone(),
      reachable: true,
    };
    match condition {
      Expr::Bin(bin) => match bin.op {
        BinaryOp::LogicalAnd | BinaryOp::LogicalOr => {
          let (first, operands) = left_operands(condition, true);
          let before = current(self);
          let mut states = self.conditions(block, first);
          for (op, operand) in operands {
            states = match op {
              BinaryOp::LogicalAnd | BinaryOp::LogicalOr => {
                self.short_circuit(op, states, |symbols| symbols.conditions(block, operand))
              }
              _ => (before.clone(), before.clone()),
            };
          }
          self.inference.narrowed = before.types;
          states
        }
        BinaryOp::EqEq | BinaryOp::EqEqEq => self.equality(block, &bin.left, &bin.right, bin.op == BinaryOp::EqEqEq),
        BinaryOp::NotEq | BinaryOp::NotEqEq => {
          let (equal, different) = self.equality(block, &bin.left, &bin.right, bin.op == BinaryOp::NotEqEq);
          (different, equal)
        }
        _ => (current(self), current(self)),
      },
      Expr::Ident(_) | Expr::Member(_) | Expr::OptChain(_) => {
        let Some(reference) = self.reference(block, condition) else {
          return (current(self), current(self));
        };
        let ty = self.expression_type(block, condition);
        [true, false]
          .map(|truthy| match &ty {
            Some(ty) => self.narrow(&reference, ty, ty.with_truthiness(truthy)),
            None => current(self),
          })
          .into()
      }
      Expr::Lit(Lit::Bool(value)) if value.value => (current(self), State::unreachable()),
      Expr::Lit(Lit::Bool(_)) => (State::unreachable(), current(self)),
      Expr::Paren(e) => self.conditions(block, &e.expr),
      Expr::Unary(UnaryExpr {
        op: UnaryOp::Bang, arg, ..
      }) => {
        let (truthy, falsy) = self.conditions(block, arg);
        (falsy, truthy)
      }
      _ => (current(self), current(self)),
    }
  }

  /// The states after `left && right` or `left || right`. The right operand only runs in one of the two states of the left one.
  fn short_circuit(
    &mut self,
    op: BinaryOp,
    (truthy, falsy): (State, State),
    right: impl FnOnce(&mut Self) -> (State, State),
  ) -> (State, State) {
    let is_and = op == BinaryOp::LogicalAnd;
    let (next, done) = if is_and { (truthy, falsy) } else { (falsy, truthy) };
    if !next.reachable {
      return if is_and { (next, done) } else { (done, next) };
    }
    self.inference.narrowed = next.types;
    let (truthy, falsy) = right(self);
    if is_and {
      (truthy, done.join(falsy))
    } else {
      (done.join(truthy), falsy)
    }
  }

  fn equality(&mut self, block: usize, left: &'a Expr, right: &'a Expr, strict: bool) -> (State, State) {
    let current = State {
      types: self.inference.narrowed.clone(),
      reachable: true,
    };
    for (operand, value) in [(left, right), (right, left)] {
      let operand = operand.unwrap_parens();
      let Some(Type::Literal(value, widening)) = self.expression_type(block, value) else {
        continue;
      };
      if let Expr::Unary(UnaryExpr {
        op: UnaryOp::TypeOf,
        arg,
        ..
      }) = operand
      {
        let (Some(reference), Literal::String(name)) = (self.reference(block, arg), value) else {
          break;
        };
        let Some(ty) = self.expression_type(block, arg) else {
          break;
        };
        return [true, false]
          .map(|equal| {
            let members = self.expand(&ty).into_iter();
            let members = members.filter(|ty| type_name(ty).is_none_or(|known| (name == known) == equal));
            self.narrow(&reference, &ty, Type::from_members(members.collect()))
          })
          .into();
      }
      let Some(reference) = self.reference(block, operand) else {
        continue;
      };
      let literal = Type::Literal(value.clone(), Widening::None);
      let Some(ty) = self.expression_type(block, operand) else {
        // Only a string or a union with this value can be compared to it.
        let mut equal = current.clone();
        equal.types.insert(reference, literal);
        return (equal, current);
      };
      let is_equal = |known: &Literal| *known == value || (!strict && known.is_nullish() && value.is_nullish());
      let members = self.expand(&ty);
      let equal: Vec<_> = members
        .iter()
        .filter_map(|ty| match (ty, &value) {
          (Type::Literal(known, _), _) => is_equal(known).then(|| ty.clone()),
          (Type::String, Literal::String(_)) | (Type::Number, Literal::Number(_)) => Some(literal.clone()),
          (Type::Other | Type::Auto, _) => Some(ty.clone()),
          _ => None,
        })
        .collect();
      // The member of an enum has another type than a string with the same value.
      let is_enum = |widening: &Widening| matches!(widening, Widening::Enum(_));
      let different = members.iter().filter(
        |ty| !matches!(ty, Type::Literal(known, other) if is_equal(known) && is_enum(other) == is_enum(&widening)),
      );
      let different: Vec<_> = different.cloned().collect();
      return [equal, different]
        .map(|members| self.narrow(&reference, &ty, Type::from_members(members)))
        .into();
    }
    (current.clone(), current)
  }

  /// The current state with another type of a variable.
  fn narrow(&self, reference: &Reference, ty: &Type, narrowed: Type) -> State {
    let mut types = self.inference.narrowed.clone();
    if narrowed != *ty && types.len() < MAX_NARROWED {
      types.insert(reference.clone(), narrowed);
    }
    State { types, reachable: true }
  }

  /// The variable or its member that an expression reads or writes.
  fn reference(&mut self, block: usize, mut expr: &'a Expr) -> Option<Reference> {
    let mut path = vec![];
    loop {
      let member = match value_expr(expr) {
        Expr::Ident(id) => {
          path.reverse();
          return Some((self.binding(block, id)?, path));
        }
        Expr::Member(member) => member,
        Expr::OptChain(OptChainExpr { base, .. }) => match &**base {
          OptChainBase::Member(member) => member,
          OptChainBase::Call(_) => return None,
        },
        _ => return None,
      };
      path.push(match &member.prop {
        MemberProp::Computed(key) => match self.names(block, &key.expr) {
          Names::Known(name) => name,
          _ => return None,
        },
        MemberProp::Ident(name) => name.sym.clone(),
        MemberProp::PrivateName(_) => return None,
      });
      expr = &member.obj;
    }
  }

  /// The type of a variable or its member, without the effect of assignments.
  fn reference_type(&mut self, (id, path): &Reference) -> Option<Type> {
    let mut ty = self.declared(id)?;
    for name in path {
      ty = self.member(&ty, name)?;
    }
    Some(ty)
  }
}

/// Splits a chain such as `a && b && c`, which nests on the left, into its first operand and the others.
fn left_operands(mut expr: &Expr, is_logical: bool) -> (&Expr, Vec<(BinaryOp, &Expr)>) {
  let mut operands = vec![];
  while let Expr::Bin(bin) = expr
    && bin.op.may_short_circuit() == is_logical
  {
    operands.push((bin.op, &*bin.right));
    expr = &bin.left;
  }
  operands.reverse();
  (expr, operands)
}

/// The result of `typeof`, if it is the same for all values of a type.
fn type_name(ty: &Type) -> Option<&'static str> {
  Some(match ty {
    Type::Function(_) => "function",
    Type::Literal(value, _) => match value {
      Literal::BigInt(_) => "bigint",
      Literal::Boolean(_) => "boolean",
      Literal::Null => "object",
      Literal::Number(_) => "number",
      Literal::String(_) => "string",
      Literal::Undefined => "undefined",
    },
    Type::Number => "number",
    Type::String => "string",
    _ => return None,
  })
}

/// A statement that `break` or `continue` can leave.
struct Target {
  kind: TargetKind,
  labels: Vec<Atom>,
  /// The state after `break`.
  exit: State,
  /// The state after `continue`.
  next: State,
}

#[derive(Clone, Copy, PartialEq)]
enum TargetKind {
  Block,
  Loop,
  Switch,
}

impl Target {
  fn new(kind: TargetKind, labels: Vec<Atom>, exit: State) -> Self {
    Self {
      kind,
      labels,
      exit,
      next: State::unreachable(),
    }
  }

  fn matches(&self, label: &Option<Ident>) -> bool {
    match label {
      Some(label) => self.labels.contains(&label.sym),
      None => self.kind != TargetKind::Block,
    }
  }
}

struct Flow<'s, 'a> {
  symbols: &'s mut Symbols<'a>,
  block: usize,
  /// Whether an assignment declares a property here.
  declares: bool,
  reachable: bool,
  targets: Vec<Target>,
}

/// Records each computed member name that TypeScript knows from its type.
pub(crate) fn find_members<'a>(symbols: &mut Symbols<'a>, body: &'a [ModuleItem]) {
  let mut assignments = Assignments {
    closures: true,
    ..Default::default()
  };
  body.visit_with(&mut assignments);
  for Assignment { id, in_closure, .. } in assignments.variables {
    let position = if in_closure { BytePos(u32::MAX) } else { id.span.lo };
    let last = symbols.inference.last_assignments.entry(id.to_id()).or_insert(position);
    *last = position.max(*last);
  }
  Flow {
    symbols,
    block: 0,
    declares: true,
    reachable: true,
    targets: vec![],
  }
  .items(body);
}

impl<'a> Flow<'_, 'a> {
  fn add_name(&mut self, scope: usize, key: ClassKey<'a>) {
    self.symbols.add_computed_static(scope);
    let narrowed = self.symbols.inference.narrowed.clone();
    if key.is_isolated {
      self.symbols.inference.narrowed.clear();
    }
    let names = self.symbols.names(key.block, key.expr);
    self.symbols.inference.narrowed = narrowed;
    match names {
      Names::Known(name) => self.symbols.add_static(scope, name),
      Names::None => {}
      Names::OneOf(names) => {
        // A method can have a name of any type. A field or an assignment is only valid if TypeScript knows more about it.
        if !key.is_method {
          names.into_iter().for_each(|name| self.symbols.add_static(scope, name));
        }
      }
      Names::Unknown => self.symbols.add_unknown_static(scope),
    }
  }

  fn assign(&mut self, target: &'a AssignTarget, value: &'a Expr) {
    match target {
      AssignTarget::Pat(pat) => {
        let ty = self.symbols.destructured_type(self.block, value);
        match pat {
          AssignTargetPat::Array(array) => self.assign_array(array, ty),
          AssignTargetPat::Object(object) => self.assign_object(object, ty),
          AssignTargetPat::Invalid(_) => {}
        }
      }
      AssignTarget::Simple(target) => {
        if let Some(reference) = self.simple_target(target) {
          let declared = self.symbols.reference_type(&reference);
          let ty = self.symbols.assigned_value(self.block, value, declared);
          self.set(reference, ty);
        }
      }
    }
  }

  fn assign_array(&mut self, array: &'a ArrayPat, ty: Option<Type>) {
    for (index, pat) in array.elems.iter().enumerate() {
      if let Some(pat) = pat {
        let ty = self.member(&ty, &index.to_string().into());
        self.assign_pattern(pat, ty);
      }
    }
  }

  fn assign_object(&mut self, object: &'a ObjectPat, ty: Option<Type>) {
    for prop in &object.props {
      match prop {
        ObjectPatProp::Assign(assign) => {
          let mut ty = self.member(&ty, &assign.key.sym);
          if assign.value.is_some() {
            ty = None;
          }
          if let Some(id) = self.symbols.binding(self.block, &assign.key) {
            self.set((id, vec![]), ty);
          }
        }
        ObjectPatProp::KeyValue(pair) => {
          let ty = match &pair.key {
            PropName::Ident(name) => self.member(&ty, &name.sym),
            _ => None,
          };
          self.assign_pattern(&pair.value, ty);
        }
        ObjectPatProp::Rest(rest) => self.assign_pattern(&rest.arg, None),
      }
    }
  }

  fn assign_pattern(&mut self, pat: &'a Pat, ty: Option<Type>) {
    match pat {
      Pat::Array(array) => self.assign_array(array, ty),
      Pat::Assign(assign) => self.assign_pattern(&assign.left, None),
      Pat::Expr(expr) => {
        if let Some(reference) = self.symbols.reference(self.block, expr) {
          self.set(reference, ty);
        }
      }
      Pat::Ident(id) => {
        if let Some(id) = self.symbols.binding(self.block, id) {
          self.set((id, vec![]), ty);
        }
      }
      Pat::Object(object) => self.assign_object(object, ty),
      Pat::Rest(rest) => self.assign_pattern(&rest.arg, None),
      Pat::Invalid(_) => {}
    }
  }

  /// A function that is called at once runs with the code around it. Its assignments declare nothing.
  fn called_function(&mut self, stmts: &'a [Stmt]) {
    let before = self.state();
    let declares = std::mem::replace(&mut self.declares, false);
    let targets = std::mem::take(&mut self.targets);
    self.statements(stmts);
    self.targets = targets;
    self.declares = declares;
    if !self.reachable {
      self.set_state(before);
      self.repeat(stmts.iter(), |_| {});
    }
  }

  /// Visit the initializers of a class, which run with the class declaration.
  fn class(&mut self, id: Option<&'a Ident>, class: &'a Class) {
    if let Some(base) = &class.super_class {
      self.expression(base);
    }
    let declares = std::mem::replace(&mut self.declares, false);
    for member in &class.body {
      let (key, value, is_static) = match member {
        ClassMember::AutoAccessor(accessor) => {
          let key = match &accessor.key {
            swc_ecma_ast::Key::Private(_) => None,
            swc_ecma_ast::Key::Public(key) => Some(key),
          };
          (key, accessor.value.as_deref(), accessor.is_static)
        }
        ClassMember::ClassProp(prop) => (Some(&prop.key), prop.value.as_deref(), prop.is_static),
        ClassMember::Method(method) => (Some(&method.key), None, false),
        ClassMember::PrivateProp(prop) => (None, prop.value.as_deref(), prop.is_static),
        ClassMember::StaticBlock(block) => {
          self.statements(&block.body.stmts);
          continue;
        }
        _ => continue,
      };
      if let Some(PropName::Computed(key)) = key {
        self.expression(&key.expr);
      }
      if let Some(value) = value.filter(|_| is_static) {
        self.expression(value);
      }
    }
    self.declares = declares;
    if let Some(id) = id {
      let (scope, keys) = self.symbols.class_keys(id);
      for key in keys {
        self.add_name(scope, key);
      }
    }
  }

  fn declaration(&mut self, decl: &'a Decl) {
    match decl {
      Decl::Class(class) => self.class(Some(&class.ident), &class.class),
      Decl::TsModule(namespace) => {
        if let Some(body) = &namespace.body {
          self.namespace(body);
        }
      }
      Decl::Using(using) => using.decls.iter().for_each(|decl| self.initializer(decl)),
      Decl::Var(var) => {
        for decl in &var.decls {
          self.initializer(decl);
          self.initialize(&decl.name);
        }
      }
      _ => {}
    }
  }

  // Expressions nest deeply, so the larger parts have functions of their own to keep the stack small.
  fn expression(&mut self, expr: &'a Expr) {
    match expr {
      Expr::Array(array) => {
        let elements = array.elems.iter().flatten();
        elements.for_each(|element| self.expression(&element.expr));
      }
      Expr::Assign(assign) => self.assign_expression(assign),
      Expr::Await(e) => self.expression(&e.arg),
      Expr::Bin(_) => self.binary(expr),
      Expr::Call(call) => self.call(call),
      Expr::Class(class) => self.class(None, &class.class),
      Expr::Cond(cond) => self.conditional(cond),
      Expr::Member(_) => self.member_chain(expr),
      Expr::New(new) => {
        self.expression(&new.callee);
        self.arguments(new.args.as_deref().unwrap_or_default());
      }
      Expr::Object(object) => self.object(object),
      Expr::OptChain(chain) => match &*chain.base {
        OptChainBase::Call(call) => {
          self.expression(&call.callee);
          self.arguments(&call.args);
        }
        OptChainBase::Member(member) => self.expression(&member.obj),
      },
      Expr::Paren(e) => self.expression(&e.expr),
      Expr::Seq(seq) => seq.exprs.iter().for_each(|expr| self.expression(expr)),
      Expr::TaggedTpl(template) => {
        self.expression(&template.tag);
        template.tpl.exprs.iter().for_each(|expr| self.expression(expr));
      }
      Expr::Tpl(template) => template.exprs.iter().for_each(|expr| self.expression(expr)),
      Expr::TsAs(e) => self.expression(&e.expr),
      Expr::TsConstAssertion(e) => self.expression(&e.expr),
      Expr::TsInstantiation(e) => self.expression(&e.expr),
      Expr::TsNonNull(e) => self.expression(&e.expr),
      Expr::TsSatisfies(e) => self.expression(&e.expr),
      Expr::TsTypeAssertion(e) => self.expression(&e.expr),
      Expr::Unary(unary) => self.expression(&unary.arg),
      Expr::Update(update) => {
        self.expression(&update.arg);
        if let Some(reference) = self.symbols.reference(self.block, &update.arg) {
          self.set(reference, None);
        }
      }
      _ => {}
    }
  }

  fn arguments(&mut self, args: &'a [ExprOrSpread]) {
    args.iter().for_each(|arg| self.expression(&arg.expr));
  }

  #[inline(never)]
  fn assign_expression(&mut self, assign: &'a AssignExpr) {
    let property = self.assigned_property(assign);
    self.target_expressions(&assign.left);
    let is_logical = matches!(
      assign.op,
      AssignOp::AndAssign | AssignOp::NullishAssign | AssignOp::OrAssign
    );
    let before = is_logical.then(|| self.state());
    self.expression(&assign.right);
    if let Some(before) = before {
      let after = self.state();
      self.set_state(before.join(after));
    }
    if assign.op == AssignOp::Assign {
      self.assign(&assign.left, &assign.right);
    } else if let AssignTarget::Simple(target) = &assign.left
      && let Some(reference) = self.simple_target(target)
    {
      if is_logical {
        self.assign_logical(assign.op, reference, &assign.right);
      } else {
        self.set(reference, None);
      }
    }
    if let Some((scope, key)) = property {
      self.symbols.add_static(scope, key);
    }
  }

  #[inline(never)]
  fn binary(&mut self, expr: &'a Expr) {
    let is_logical = matches!(expr, Expr::Bin(bin) if bin.op.may_short_circuit());
    let (first, operands) = left_operands(expr, is_logical);
    self.expression(first);
    if !is_logical {
      operands.into_iter().for_each(|(_, operand)| self.expression(operand));
      return;
    }
    let (mut truthy, mut falsy) = self.conditions(first);
    for (op, operand) in operands {
      let (run, skip) = match op {
        BinaryOp::LogicalAnd => (truthy, falsy),
        BinaryOp::LogicalOr => (falsy, truthy),
        _ => (self.state(), self.state()),
      };
      self.set_state(run);
      self.expression(operand);
      (truthy, falsy) = self.conditions(operand);
      if op != BinaryOp::LogicalAnd {
        truthy = skip.clone().join(truthy);
      }
      if op != BinaryOp::LogicalOr {
        falsy = skip.clone().join(falsy);
      }
      let state = self.state();
      self.set_state(skip.join(state));
    }
  }

  #[inline(never)]
  fn call(&mut self, call: &'a CallExpr) {
    let Callee::Expr(callee) = &call.callee else {
      return self.arguments(&call.args);
    };
    self.expression(callee);
    self.arguments(&call.args);
    match callee.unwrap_parens() {
      Expr::Arrow(ArrowExpr {
        body, is_async: false, ..
      }) => match &**body {
        ArrowFunctionBody::Expr(expr) => {
          let declares = std::mem::replace(&mut self.declares, false);
          self.expression(expr);
          self.declares = declares;
        }
        ArrowFunctionBody::FunctionBody(body) => self.called_function(&body.stmts),
      },
      Expr::Fn(function) if !function.function.is_async && !function.function.is_generator => {
        if let Some(body) = &function.function.body {
          self.called_function(&body.stmts);
        }
      }
      _ => {}
    }
  }

  #[inline(never)]
  fn conditional(&mut self, mut cond: &'a CondExpr) {
    let mut done = State::unreachable();
    loop {
      self.expression(&cond.test);
      let (truthy, falsy) = self.conditions(&cond.test);
      self.set_state(truthy);
      self.expression(&cond.cons);
      done = done.join(self.state());
      self.set_state(falsy);
      match &*cond.alt {
        Expr::Cond(alternate) => cond = alternate,
        alternate => {
          self.expression(alternate);
          break;
        }
      }
    }
    let state = self.state();
    self.set_state(done.join(state));
  }

  #[inline(never)]
  fn if_statement(&mut self, mut stmt: &'a IfStmt) {
    let mut done = State::unreachable();
    loop {
      self.expression(&stmt.test);
      let (truthy, falsy) = self.conditions(&stmt.test);
      self.set_state(truthy);
      self.statement(&stmt.cons);
      done = done.join(self.state());
      self.set_state(falsy);
      match stmt.alt.as_deref() {
        Some(Stmt::If(alternate)) => stmt = alternate,
        Some(alternate) => {
          self.statement(alternate);
          break;
        }
        None => break,
      }
    }
    let state = self.state();
    self.set_state(done.join(state));
  }

  fn member_chain(&mut self, mut expr: &'a Expr) {
    let mut keys = vec![];
    while let Expr::Member(member) = expr {
      if let MemberProp::Computed(key) = &member.prop {
        keys.push(&key.expr);
      }
      expr = &member.obj;
    }
    self.expression(expr);
    keys.into_iter().rev().for_each(|key| self.expression(key));
  }

  #[inline(never)]
  fn object(&mut self, object: &'a ObjectLit) {
    // Assignments inside of an object literal declare nothing.
    let declares = std::mem::replace(&mut self.declares, false);
    for prop in &object.props {
      match prop {
        PropOrSpread::Prop(prop) => {
          if let Prop::KeyValue(pair) = &**prop {
            self.expression(&pair.value);
          }
        }
        PropOrSpread::Spread(spread) => self.expression(&spread.expr),
      }
    }
    self.declares = declares;
  }

  /// `a ||= b` keeps a truthy value, and so on.
  fn assign_logical(&mut self, op: AssignOp, reference: Reference, value: &'a Expr) {
    let current = match self.symbols.inference.narrowed.get(&reference) {
      Some(ty) => Some(ty.clone()),
      None => self.symbols.reference_type(&reference),
    };
    let value = self.symbols.expression_type(self.block, value);
    let kept = current.map(|ty| match op {
      AssignOp::AndAssign => ty.with_truthiness(false),
      AssignOp::OrAssign => ty.with_truthiness(true),
      _ => ty.without(Literal::is_nullish),
    });
    self.set(reference, Type::union([kept, value]));
  }

  /// The property that an assignment adds to a function. It evaluates a computed name before the value.
  fn assigned_property(&mut self, assign: &'a AssignExpr) -> Option<(usize, Atom)> {
    let AssignTarget::Simple(SimpleAssignTarget::Member(member)) = &assign.left else {
      return None;
    };
    if !self.declares || assign.op != AssignOp::Assign || is_void(&assign.right) {
      return None;
    }
    let scope = self.symbols.assigned_function(self.block, &member.obj)?;
    match &member.prop {
      MemberProp::Computed(key) => match computed_name(&key.expr) {
        MemberName::Known(name) => Some((scope, name)),
        MemberName::Entity(expr) => {
          let key = ClassKey {
            block: self.block,
            expr,
            is_isolated: false,
            is_method: false,
          };
          self.add_name(scope, key);
          None
        }
        MemberName::Other => {
          self.symbols.add_computed_static(scope);
          None
        }
      },
      MemberProp::Ident(name) => Some((scope, name.sym.clone())),
      MemberProp::PrivateName(_) => None,
    }
  }

  fn conditions(&mut self, condition: &'a Expr) -> (State, State) {
    if !self.reachable {
      return (State::unreachable(), State::unreachable());
    }
    self.symbols.conditions(self.block, condition)
  }

  /// `continue` skips the rest of a body, but not the condition or the update after it.
  fn finish_body(&mut self) {
    let next = self
      .targets
      .last_mut()
      .map(|target| std::mem::replace(&mut target.next, State::unreachable()));
    if let Some(next) = next {
      let state = self.state();
      self.set_state(state.join(next));
    }
  }

  /// `for...of` and `for...in` can skip the body or repeat it.
  fn for_each(&mut self, left: &'a ForHead, right: &'a Expr, element: bool, body: &'a Stmt, labels: Vec<Atom>) {
    self.expression(right);
    self.repeat(std::iter::once(body), |assignments| left.visit_with(assignments));
    let before = self.state();
    match left {
      ForHead::Pat(pat) => {
        let ty = if element {
          self.symbols.element_type(self.block, right)
        } else {
          Some(Type::String)
        };
        self.assign_pattern(pat, ty);
      }
      ForHead::UsingDecl(_) => {}
      ForHead::VarDecl(var) => var.decls.iter().for_each(|decl| self.initialize(&decl.name)),
    }
    let target = Target::new(TargetKind::Loop, labels, before);
    let exit = self.with_target(target, |this| this.statement(body));
    self.set_state(exit);
  }

  fn initialize(&mut self, pat: &'a Pat) {
    for id in swc_ecma_utils::find_pat_ids::<_, Id>(pat) {
      match self.symbols.inference.bindings.get(&id) {
        Some(Binding::Object(scope)) => {
          let scope = *scope;
          let position = swc_common::Spanned::span_lo(pat);
          self.symbols.inference.capture(scope, position);
        }
        Some(Binding::Variable(index)) => {
          let index = *index;
          self.symbols.read_variable(index);
        }
        _ => {}
      }
      self.forget(&(id.clone(), vec![]));
      if let Some(ty) = self.symbols.inference.initial.get(&id).cloned() {
        self.insert((id, vec![]), ty);
      }
    }
  }

  fn initializer(&mut self, decl: &'a VarDeclarator) {
    if let Some(init) = &decl.init {
      self.expression(init);
    }
  }

  fn insert(&mut self, reference: Reference, ty: Type) {
    let types = &mut self.symbols.inference.narrowed;
    if self.reachable && types.len() < MAX_NARROWED {
      types.insert(reference, ty);
    }
  }

  fn items(&mut self, items: &'a [ModuleItem]) {
    for item in items {
      match item {
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => self.declaration(&export.decl),
        ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultDecl(export)) => {
          if let DefaultDecl::Class(class) = &export.decl {
            self.class(class.ident.as_ref(), &class.class);
          }
        }
        ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultExpr(export)) => self.expression(&export.expr),
        ModuleItem::ModuleDecl(ModuleDecl::TsExportAssignment(export)) => self.expression(&export.expr),
        ModuleItem::ModuleDecl(_) => {}
        ModuleItem::Stmt(stmt) => self.statement(stmt),
      }
    }
  }

  /// An assignment to a variable also replaces its members.
  fn forget(&mut self, (id, path): &Reference) {
    let types = &mut self.symbols.inference.narrowed;
    types.retain(|(other, other_path), _| other != id || !other_path.starts_with(path));
  }

  fn member(&mut self, ty: &Option<Type>, name: &Atom) -> Option<Type> {
    self.symbols.member(ty.as_ref()?, name)
  }

  /// A namespace is a function of its own, so nothing is known about outer variables.
  fn namespace(&mut self, body: &'a TsNamespaceBody) {
    let body = match body {
      TsNamespaceBody::TsModuleBlock(body) => body,
      TsNamespaceBody::TsNamespaceDecl(child) => return self.namespace(&child.body),
    };
    if let Some(block) = self.symbols.namespace_block(body) {
      let state = self.state();
      self.symbols.inference.narrowed.clear();
      let parent = std::mem::replace(&mut self.block, block);
      let targets = std::mem::take(&mut self.targets);
      self.items(&body.body);
      self.targets = targets;
      self.block = parent;
      self.set_state(state);
    }
  }

  /// Any number of runs of some statements can happen before a position, so their assignments can have an effect there.
  fn repeat(&mut self, stmts: impl Iterator<Item = &'a Stmt>, collect: impl FnOnce(&mut Assignments)) {
    if self.symbols.inference.narrowed.is_empty() {
      return;
    }
    let mut assignments = Assignments::default();
    collect(&mut assignments);
    let mut values = HashMap::new();
    for stmt in stmts {
      stmt.visit_with(&mut assignments);
      assigned_values(stmt, &mut values);
    }
    for Assignment { id: target, .. } in assignments.variables {
      let Some(id) = self.symbols.binding(self.block, &target) else {
        continue;
      };
      let reference = (id, vec![]);
      let known = self.symbols.inference.narrowed.get(&reference).cloned();
      let joined = known.and_then(|known| {
        let declared = self.symbols.reference_type(&reference)?;
        let value = values.get(&target.span.lo).copied()?;
        // The value can depend on the other assignments.
        let narrowed = std::mem::take(&mut self.symbols.inference.narrowed);
        let value = self.symbols.assigned_value(self.block, value, Some(declared.clone()));
        self.symbols.inference.narrowed = narrowed;
        let value = self.symbols.assigned(&declared, &value?)?;
        Type::union([Some(known), Some(value)])
      });
      self.forget(&reference);
      if let Some(ty) = joined {
        self.insert(reference, ty);
      }
    }
  }

  fn set(&mut self, reference: Reference, value: Option<Type>) {
    self.forget(&reference);
    let Some(declared) = self.symbols.reference_type(&reference) else {
      return;
    };
    if let Some(value) = value
      && let Some(ty) = self.symbols.assigned(&declared, &value)
      && ty != declared
    {
      self.insert(reference, ty);
    }
  }

  fn set_state(&mut self, state: State) {
    self.symbols.inference.narrowed = state.types;
    self.reachable = state.reachable;
  }

  fn simple_target(&mut self, target: &'a SimpleAssignTarget) -> Option<Reference> {
    match target {
      SimpleAssignTarget::Ident(id) => Some((self.symbols.binding(self.block, id)?, vec![])),
      SimpleAssignTarget::Member(member) => {
        let (id, mut path) = self.symbols.reference(self.block, &member.obj)?;
        path.push(match &member.prop {
          MemberProp::Computed(key) => match self.symbols.names(self.block, &key.expr) {
            Names::Known(name) => name,
            _ => return None,
          },
          MemberProp::Ident(name) => name.sym.clone(),
          MemberProp::PrivateName(_) => return None,
        });
        Some((id, path))
      }
      SimpleAssignTarget::Paren(e) => self.symbols.reference(self.block, &e.expr),
      SimpleAssignTarget::TsAs(e) => self.symbols.reference(self.block, &e.expr),
      SimpleAssignTarget::TsNonNull(e) => self.symbols.reference(self.block, &e.expr),
      SimpleAssignTarget::TsSatisfies(e) => self.symbols.reference(self.block, &e.expr),
      SimpleAssignTarget::TsTypeAssertion(e) => self.symbols.reference(self.block, &e.expr),
      _ => None,
    }
  }

  fn state(&self) -> State {
    State {
      types: self.symbols.inference.narrowed.clone(),
      reachable: self.reachable,
    }
  }

  fn statement(&mut self, stmt: &'a Stmt) {
    self.labeled_statement(stmt, vec![]);
  }

  fn labeled_statement(&mut self, stmt: &'a Stmt, mut labels: Vec<Atom>) {
    match stmt {
      Stmt::Block(block) => self.statements(&block.stmts),
      Stmt::Break(stmt) => {
        let state = self.state();
        let mut targets = self.targets.iter_mut().rev();
        if let Some(target) = targets.find(|target| target.matches(&stmt.label)) {
          let exit = std::mem::replace(&mut target.exit, State::unreachable());
          target.exit = exit.join(state);
        }
        self.set_state(State::unreachable());
      }
      Stmt::Continue(stmt) => {
        let state = self.state();
        let mut targets = self.targets.iter_mut().rev();
        if let Some(target) = targets.find(|target| target.kind == TargetKind::Loop && target.matches(&stmt.label)) {
          let next = std::mem::replace(&mut target.next, State::unreachable());
          target.next = next.join(state);
        }
        self.set_state(State::unreachable());
      }
      Stmt::Decl(decl) => self.declaration(decl),
      Stmt::DoWhile(stmt) => {
        self.repeat(std::iter::once(&*stmt.body), |assignments| {
          stmt.test.visit_with(assignments)
        });
        let target = Target::new(TargetKind::Loop, labels, State::unreachable());
        let exit = self.with_target(target, |this| {
          this.statement(&stmt.body);
          this.finish_body();
          this.expression(&stmt.test);
          let (_, falsy) = this.conditions(&stmt.test);
          this.set_state(falsy);
        });
        self.set_state(exit);
      }
      Stmt::Expr(stmt) => self.expression(&stmt.expr),
      Stmt::For(stmt) => {
        match &stmt.init {
          Some(VarDeclOrExpr::Expr(init)) => self.expression(init),
          Some(VarDeclOrExpr::VarDecl(var)) => {
            for decl in &var.decls {
              self.initializer(decl);
              self.initialize(&decl.name);
            }
          }
          None => {}
        }
        self.repeat(std::iter::once(&*stmt.body), |assignments| {
          stmt.test.visit_with(assignments);
          stmt.update.visit_with(assignments);
        });
        let mut done = State::unreachable();
        if let Some(test) = &stmt.test {
          self.expression(test);
          let (truthy, falsy) = self.conditions(test);
          self.set_state(truthy);
          done = falsy;
        }
        let target = Target::new(TargetKind::Loop, labels, done);
        let exit = self.with_target(target, |this| {
          this.statement(&stmt.body);
          this.finish_body();
          if let Some(update) = &stmt.update {
            this.expression(update);
          }
          this.set_state(State::unreachable());
        });
        self.set_state(exit);
      }
      Stmt::ForIn(stmt) => {
        self.for_each(&stmt.left, &stmt.right, false, &stmt.body, labels);
      }
      Stmt::ForOf(stmt) => {
        self.for_each(&stmt.left, &stmt.right, true, &stmt.body, labels);
      }
      Stmt::If(stmt) => self.if_statement(stmt),
      Stmt::Labeled(stmt) => {
        labels.push(stmt.label.sym.clone());
        if matches!(
          &*stmt.body,
          Stmt::DoWhile(_) | Stmt::For(_) | Stmt::ForIn(_) | Stmt::ForOf(_) | Stmt::Labeled(_) | Stmt::While(_)
        ) {
          self.labeled_statement(&stmt.body, labels);
        } else {
          let target = Target::new(TargetKind::Block, labels, State::unreachable());
          let exit = self.with_target(target, |this| this.statement(&stmt.body));
          self.set_state(exit);
        }
      }
      Stmt::Return(stmt) => {
        if let Some(arg) = &stmt.arg {
          self.expression(arg);
        }
        self.set_state(State::unreachable());
      }
      Stmt::Switch(stmt) => self.switch(stmt),
      Stmt::Throw(stmt) => {
        self.expression(&stmt.arg);
        self.set_state(State::unreachable());
      }
      Stmt::Try(stmt) => self.try_statement(stmt),
      Stmt::While(stmt) => {
        self.repeat(std::iter::once(&*stmt.body), |assignments| {
          stmt.test.visit_with(assignments)
        });
        self.expression(&stmt.test);
        let (truthy, falsy) = self.conditions(&stmt.test);
        self.set_state(truthy);
        let target = Target::new(TargetKind::Loop, labels, falsy);
        let exit = self.with_target(target, |this| {
          this.statement(&stmt.body);
          this.set_state(State::unreachable());
        });
        self.set_state(exit);
      }
      Stmt::With(stmt) => {
        self.expression(&stmt.obj);
        self.statement(&stmt.body);
      }
      Stmt::Debugger(_) | Stmt::Empty(_) => {}
    }
  }

  fn statements(&mut self, stmts: &'a [Stmt]) {
    stmts.iter().for_each(|stmt| self.statement(stmt));
  }

  fn switch(&mut self, stmt: &'a SwitchStmt) {
    self.expression(&stmt.discriminant);
    let is_condition = matches!(&*stmt.discriminant, Expr::Lit(Lit::Bool(value)) if value.value);
    let mut entries = vec![];
    for case in &stmt.cases {
      entries.push(case.test.as_deref().map(|test| {
        self.expression(test);
        if !self.reachable {
          return State::unreachable();
        }
        let (equal, different) = if is_condition {
          self.symbols.conditions(self.block, test)
        } else {
          self.symbols.equality(self.block, &stmt.discriminant, test, true)
        };
        self.set_state(different);
        equal
      }));
    }
    let unmatched = self.state();
    let has_default = entries.iter().any(Option::is_none);
    let exit = if has_default {
      State::unreachable()
    } else {
      unmatched.clone()
    };
    self.set_state(State::unreachable());
    let target = Target::new(TargetKind::Switch, vec![], exit);
    let exit = self.with_target(target, |this| {
      for (case, entry) in stmt.cases.iter().zip(entries) {
        let state = this.state();
        this.set_state(state.join(entry.unwrap_or_else(|| unmatched.clone())));
        this.statements(&case.cons);
      }
    });
    self.set_state(exit);
  }

  fn target_expressions(&mut self, target: &'a AssignTarget) {
    if let AssignTarget::Simple(SimpleAssignTarget::Member(member)) = target {
      self.expression(&member.obj);
      if let MemberProp::Computed(key) = &member.prop {
        self.expression(&key.expr);
      }
    }
  }

  fn try_statement(&mut self, stmt: &'a TryStmt) {
    let before = self.state();
    self.statements(&stmt.block.stmts);
    let mut after = self.state();
    // An exception can happen between any two assignments.
    self.set_state(before);
    self.repeat(stmt.block.stmts.iter(), |_| {});
    if let Some(handler) = &stmt.handler {
      self.statements(&handler.body.stmts);
      after = after.join(self.state());
      self.repeat(handler.body.stmts.iter(), |_| {});
    }
    if let Some(finalizer) = &stmt.finalizer {
      let state = self.state();
      self.set_state(state.join(after.clone()));
      self.statements(&finalizer.stmts);
      let is_reachable = self.reachable;
      self.set_state(after);
      self.repeat(finalizer.stmts.iter(), |_| {});
      self.reachable &= is_reachable;
    } else {
      self.set_state(after);
    }
  }

  /// Runs a statement and returns the state after it, which `break` can also lead to.
  fn with_target(&mut self, target: Target, run: impl FnOnce(&mut Self)) -> State {
    self.targets.push(target);
    run(self);
    let state = self.state();
    match self.targets.pop() {
      Some(target) => target.exit.join(state),
      None => state,
    }
  }
}

/// `void 0` removes a property instead of declaring it.
fn is_void(mut value: &Expr) -> bool {
  while let Expr::Assign(AssignExpr {
    op: AssignOp::Assign,
    right,
    ..
  }) = value
  {
    value = right;
  }
  matches!(value, Expr::Unary(UnaryExpr { op: UnaryOp::Void, arg, .. })
    if matches!(&**arg, Expr::Lit(Lit::Num(value)) if value.value == 0.0))
}

/// The variables that some code assigns.
#[derive(Default)]
struct Assignments {
  /// Whether to include the bodies of functions. They can run at any time.
  closures: bool,
  in_closure: bool,
  variables: Vec<Assignment>,
}

struct Assignment {
  id: Ident,
  in_closure: bool,
}

/// The values of the assignment statements by the positions of their variables.
fn assigned_values<'a>(stmt: &'a Stmt, values: &mut HashMap<BytePos, &'a Expr>) {
  if let Stmt::Expr(stmt) = stmt
    && let Expr::Assign(AssignExpr {
      op: AssignOp::Assign,
      left: AssignTarget::Simple(SimpleAssignTarget::Ident(id)),
      right,
      ..
    }) = stmt.expr.unwrap_parens()
  {
    values.insert(id.span.lo, right);
  }
  for_each_child(stmt, &mut |stmt| assigned_values(stmt, values));
}

impl Assignments {
  fn add(&mut self, id: Ident) {
    self.variables.push(Assignment {
      id,
      in_closure: self.in_closure,
    });
  }

  fn add_pattern(&mut self, pat: &impl VisitWith<swc_ecma_utils::DestructuringFinder<Ident>>) {
    for id in swc_ecma_utils::find_pat_ids::<_, Ident>(pat) {
      self.add(id);
    }
  }

  fn add_target(&mut self, mut target: &Expr) {
    while let Expr::Member(member) = value_expr(target) {
      target = &member.obj;
    }
    if let Expr::Ident(id) = value_expr(target) {
      self.add(id.clone());
    }
  }

  fn closure(&mut self, function: &impl VisitWith<Self>) {
    if self.closures {
      let in_closure = std::mem::replace(&mut self.in_closure, true);
      function.visit_children_with(self);
      self.in_closure = in_closure;
    }
  }
}

impl Visit for Assignments {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    self.closure(arrow);
  }

  fn visit_assign_expr(&mut self, assign: &AssignExpr) {
    assign.visit_children_with(self);
    match &assign.left {
      AssignTarget::Pat(pat) => self.add_pattern(pat),
      AssignTarget::Simple(SimpleAssignTarget::Ident(id)) => self.add(id.id.clone()),
      AssignTarget::Simple(SimpleAssignTarget::Member(member)) => self.add_target(&member.obj),
      AssignTarget::Simple(SimpleAssignTarget::Paren(e)) => self.add_target(&e.expr),
      AssignTarget::Simple(SimpleAssignTarget::TsAs(e)) => self.add_target(&e.expr),
      AssignTarget::Simple(SimpleAssignTarget::TsNonNull(e)) => self.add_target(&e.expr),
      AssignTarget::Simple(SimpleAssignTarget::TsSatisfies(e)) => self.add_target(&e.expr),
      AssignTarget::Simple(SimpleAssignTarget::TsTypeAssertion(e)) => self.add_target(&e.expr),
      AssignTarget::Simple(_) => {}
    }
  }

  fn visit_for_head(&mut self, head: &ForHead) {
    match head {
      ForHead::Pat(pat) => self.add_pattern(pat),
      ForHead::UsingDecl(_) => {}
      ForHead::VarDecl(var) => self.add_pattern(var),
    }
  }

  fn visit_function(&mut self, function: &Function) {
    self.closure(function);
  }

  fn visit_update_expr(&mut self, update: &UpdateExpr) {
    self.add_target(&update.arg);
  }

  fn visit_var_declarator(&mut self, decl: &VarDeclarator) {
    decl.visit_children_with(self);
    self.add_pattern(&decl.name);
  }
}
