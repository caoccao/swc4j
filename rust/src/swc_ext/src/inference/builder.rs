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

//! Builds the graph of `flow` from the statements of a program.
//!
//! This follows the binder of TypeScript, because its paths decide the types,
//! not the ones at runtime. For example, assignments in a class field do not
//! count after the class, and the ones in a static block do. It also finds
//! the computed members of classes and the assigned properties of functions,
//! e.g. `F[k] = 1`.

use std::rc::Rc;

use swc_atoms::Atom;
use swc_common::Span;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith};

use super::calls::called_function;
use super::contexts::{Call, Destination};
use super::declarations::{Field, FunctionBody, Shape, Value};
use super::flow::{
  Assigned, Event, FunctionFlow, Mutation, NestedFunction, Node, Part, Paths, Pattern, Place, Switch, Targets, Test,
  UNREACHABLE, Yield, address, reference_expr,
};
use super::receivers::{LiteralReceiver, Receiver};
use super::references::{pattern_id, pattern_ids, private_name, super_id, this_id};
use super::types::Type;
use crate::symbols::{ClassKey, MemberName, Symbols, computed_name};

/// A declaration in the order of the program. Types are read in this order, so that references to earlier ones do not nest.
pub(crate) enum Declaration<'a> {
  Assignment(Node),
  Class(usize),
  Enum(usize),
  /// A computed member of a class or a function.
  Key(usize, ClassKey<'a>),
  Variable(usize),
}

/// A position that several paths can lead to.
struct Label {
  paths: Paths,
  before: Node,
  first: Node,
}

#[derive(Clone, Copy)]
enum Next {
  Label(usize),
  Loop(Node),
  None,
}

/// A statement that `break` or `continue` can leave.
struct Target {
  is_block: bool,
  labels: Vec<Atom>,
  exit: usize,
  next: Next,
}

pub(crate) struct Builder<'s, 'a> {
  pub symbols: &'s mut Symbols<'a>,
  pub declarations: Vec<Declaration<'a>>,
  block: usize,
  /// The function whose results have a place, unless it is a generator.
  body: Option<FunctionBody<'a>>,
  container: usize,
  current: Node,
  /// Whether an assignment declares a property here.
  declares: bool,
  /// Where the value of the next expression goes.
  destination: Option<Rc<Destination<'a>>>,
  lexical: Option<Span>,
  /// Whether an expression had an assignment or a call that can change a type.
  has_effects: bool,
  exception_target: Option<usize>,
  function: FunctionFlow<'a>,
  /// The function whose body is read, if it is a generator.
  generator: Option<FunctionBody<'a>>,
  /// Whether the code belongs to a constructor or a static block itself, not to a function in it.
  is_constructing: bool,
  labels: Vec<Label>,
  /// What `this` stands for.
  receiver: Option<Receiver<'a>>,
  return_target: Option<usize>,
  /// The declared type of the values that the function returns.
  return_type: Option<&'a TsType>,
  targets: Vec<Target>,
}

/// Whether `this` is an object of a class, which can also be one of a derived class.
fn is_object(receiver: &Receiver) -> bool {
  matches!(receiver, Receiver::Class { is_static: false, .. })
}

impl<'s, 'a> Builder<'s, 'a> {
  pub fn new(symbols: &'s mut Symbols<'a>, block: usize) -> Self {
    Self {
      symbols,
      declarations: vec![],
      block,
      body: None,
      container: 0,
      current: UNREACHABLE,
      declares: false,
      destination: None,
      lexical: None,
      has_effects: false,
      exception_target: None,
      function: Default::default(),
      generator: None,
      is_constructing: false,
      labels: vec![],
      receiver: None,
      return_target: None,
      return_type: None,
      targets: vec![],
    }
  }

  /// Read the statements outside of functions.
  pub fn program(&mut self, body: &'a [ModuleItem]) {
    self.current = self.symbols.flow.add_container(self.block, None, 0);
    self.declares = true;
    self.items(body);
  }

  /// Read the body of a function that is not called at once.
  pub fn function(&mut self, function: FunctionBody<'a>) {
    let outer = self.symbols.flow.positions.get(&function.address()).copied();
    let parent = outer.map_or(0, |outer| self.symbols.flow.steps[outer].container);
    self.current = self.symbols.flow.add_container(self.block, outer, parent);
    self.container = self.symbols.flow.containers.len() - 1;
    self.symbols.flow.containers[self.container].is_arrow = matches!(function, FunctionBody::Arrow(_));
    self.generator = function.is_generator().then_some(function);
    self.receiver = self.symbols.flow.receivers.get(&function.address()).cloned();
    self.is_constructing = matches!(function, FunctionBody::Constructor(_));
    let exit = self.is_constructing.then(|| self.label());
    self.return_target = exit;
    // The parameters without a type can stand for a list together.
    let pattern = pattern_id(function.address());
    self.symbols.flow.declared_in.insert(pattern, self.container);
    self.function_body(function);
    self.function.end = self.current;
    if let Some(exit) = exit {
      self.add(exit, self.current);
      self.function.exit = self.finish(exit);
    }
    let flow = std::mem::take(&mut self.function);
    self.symbols.flow.functions.insert(function.address(), flow);
  }

  /// Remember a function for `Operands`. A method has the current receiver.
  fn nested_function(
    &mut self,
    body: FunctionBody<'a>,
    class: Option<&'a Class>,
    receiver: Option<Type>,
    is_method: bool,
  ) {
    let block = self.block;
    let own = match body.receiver() {
      Some(annotation) => annotation.map(|annotation| Receiver::Annotation(block, annotation)),
      None if matches!(body, FunctionBody::Function(_)) && !is_method => None,
      None => self.receiver.clone(),
    };
    if let Some(own) = own {
      // Something can use the type of an arrow function before its code is read.
      if !self.symbols.inference.has_receivers && matches!(body, FunctionBody::Arrow(_)) && is_object(&own) {
        self.symbols.inference.has_receivers = super::signatures::body_mentions_receiver(body);
      }
      self.symbols.flow.receivers.insert(body.address(), own);
    }
    if let Some(operands) = &mut self.symbols.flow.operands {
      operands.functions.push(NestedFunction {
        block,
        body,
        params: class.and_then(|class| class.type_params.as_deref()),
        receiver,
      });
    }
  }

  /// A function that belongs to an expression. Its parameters can get their types from the place of the expression.
  fn function_expression(&mut self, body: FunctionBody<'a>, destination: Option<Rc<Destination<'a>>>, is_method: bool) {
    if let Some(destination) = destination {
      let place = (self.block, destination);
      self.symbols.flow.function_places.insert(body.address(), place);
    }
    self.nested_function(body, None, None, is_method);
  }

  /// Remember the object and the computed key of a member for `Operands`.
  fn operands_of(&mut self, member: &'a MemberExpr) {
    let block = self.block;
    if let Some(operands) = &mut self.symbols.flow.operands {
      let key = member.prop.as_computed().map(|key| &key.expr);
      for expr in [Some(&member.obj), key].into_iter().flatten() {
        operands.expressions.insert(address(&**expr), (block, expr));
      }
    }
  }

  fn function_body(&mut self, function: FunctionBody<'a>) {
    self.body = (!function.is_generator()).then_some(function);
    self.return_type = function
      .return_type()
      .filter(|_| !function.is_async() && !function.is_generator());
    if let FunctionBody::Constructor(constructor) = function {
      for param in &constructor.params {
        if let ParamOrTsParamProp::TsParamProp(param) = param
          && let TsParamPropParam::Assign(assign) = &param.param
        {
          self.expression(&assign.right);
        }
      }
    }
    for pat in function.params() {
      self.declare(pat);
      let (before, first) = (self.current, self.symbols.flow.steps.len());
      if let Pat::Assign(assign) = pat {
        self.expression(&assign.right);
      }
      self.pattern(pat);
      if self.current != before {
        let label = self.label_from(before, first);
        self.add(label, before);
        self.add(label, self.current);
        self.current = self.finish(label);
      }
    }
    match function {
      FunctionBody::Arrow(arrow) => match &*arrow.body {
        ArrowFunctionBody::Expr(expr) => {
          self.returned_expression(expr);
          self.function.returns.push(expr);
        }
        ArrowFunctionBody::FunctionBody(body) => self.statements(&body.stmts),
      },
      FunctionBody::Constructor(constructor) => {
        if let Some(body) = &constructor.body {
          self.statements(&body.stmts);
        }
      }
      FunctionBody::Function(function) => {
        if let Some(body) = &function.body {
          self.statements(&body.stmts);
        }
      }
    }
  }

  fn returned_expression(&mut self, expr: &'a Expr) {
    let destination = match (self.return_type, self.body) {
      (Some(ty), _) => Some(Destination::Annotation(ty).into()),
      (None, Some(body)) => Some(Destination::Returned(body).into()),
      (None, None) => None,
    };
    self.expression_for(expr, destination);
  }

  /// A function that is called at once runs with the code around it. Its assignments declare nothing.
  fn called_function(&mut self, function: FunctionBody<'a>, args: &'a [ExprOrSpread]) {
    self.symbols.function_locals(self.block, function, Some(args));
    let parent = std::mem::take(&mut self.function);
    let (body, return_type) = (self.body, self.return_type);
    let is_arrow_expr = matches!(function, FunctionBody::Arrow(arrow) if arrow.body.is_expr());
    let end = self.immediate(|this| {
      this.function_body(function);
      this.current
    });
    let mut flow = std::mem::replace(&mut self.function, parent);
    (self.body, self.return_type) = (body, return_type);
    flow.end = if is_arrow_expr { UNREACHABLE } else { end };
    self.symbols.flow.functions.insert(function.address(), flow);
  }

  /// Code in a function or a static block that runs at once. Returns the end of its last statement.
  fn immediate(&mut self, run: impl FnOnce(&mut Self) -> Node) -> Node {
    let label = self.label();
    let declares = std::mem::replace(&mut self.declares, false);
    let targets = std::mem::take(&mut self.targets);
    let return_target = self.return_target.replace(label);
    let exception_target = self.exception_target.take();
    let end = run(self);
    self.exception_target = exception_target;
    self.return_target = return_target;
    self.targets = targets;
    self.declares = declares;
    self.add(label, self.current);
    self.current = self.finish(label);
    end
  }

  /// Code whose assignments do not count outside of it, such as a namespace or a class field with a value.
  fn isolated(&mut self, run: impl FnOnce(&mut Self)) {
    let parent = self.container;
    let current = self.current;
    self.current = self.symbols.flow.add_container(self.block, None, parent);
    self.container = self.symbols.flow.containers.len() - 1;
    let targets = std::mem::take(&mut self.targets);
    let return_target = self.return_target.take();
    let exception_target = self.exception_target.take();
    run(self);
    self.exception_target = exception_target;
    self.return_target = return_target;
    self.targets = targets;
    self.container = parent;
    self.current = current;
  }

  fn record<T>(&mut self, node: &T) {
    self.symbols.flow.positions.insert(address(node), self.current);
  }

  fn step(&mut self, event: Event<'a>, before: Node, bound: Node) -> Node {
    self
      .symbols
      .flow
      .add_step(event, self.block, self.container, before, bound)
  }

  fn label(&mut self) -> usize {
    self.label_from(self.current, self.symbols.flow.steps.len())
  }

  /// A label for a statement that started earlier, with the step before it and its first one.
  fn label_from(&mut self, before: Node, first: Node) -> usize {
    self.labels.push(Label {
      paths: Default::default(),
      before,
      first,
    });
    self.labels.len() - 1
  }

  fn add(&mut self, label: usize, node: Node) {
    let nodes = &mut self.labels[label].paths.nodes;
    if node != UNREACHABLE && nodes.last() != Some(&node) {
      nodes.push(node);
    }
  }

  fn finish(&mut self, label: usize) -> Node {
    let Label { paths, before, first } = &mut self.labels[label];
    let (paths, before, first) = (std::mem::take(paths), *before, *first);
    match paths.nodes.as_slice() {
      [] => UNREACHABLE,
      [node] if paths.thrown.is_empty() => *node,
      _ => self.step(Event::Branch(paths), before, first),
    }
  }

  fn assignment(&mut self, target: Place<'a>, value: Assigned<'a>) {
    let key = match &target {
      Place::Expr(expr) => self.key(expr),
      Place::Id(id) => Some((id.clone(), Part::All)),
      Place::Member(member) => self.member_key(member),
    };
    let Some((id, part)) = key else { return };
    if self.current == UNREACHABLE {
      return;
    }
    self.has_effects = true;
    self.current = self.step(Event::Assignment { target, value }, self.current, UNREACHABLE);
    self.throw_after(&id);
    self.symbols.flow.add_assigned(id, part, self.current);
    self.declarations.push(Declaration::Assignment(self.current));
  }

  /// The code around a `try` block can run after each change of a variable there.
  fn throw_after(&mut self, id: &Id) {
    if let Some(label) = self.exception_target
      && let Some(thrown) = self.labels[label].paths.thrown.first()
    {
      let thrown = &mut self.symbols.flow.thrown[*thrown];
      thrown.all.push(self.current);
      thrown.by_id.entry(id.clone()).or_default().push(self.current);
    }
  }

  /// The variable and the first member that an expression refers to.
  fn key(&self, expr: &Expr) -> Option<(Id, Part)> {
    let mut part = Part::All;
    let mut expr = reference_expr(expr);
    loop {
      let member = match expr {
        Expr::Ident(id) => return Some((self.symbols.binding(self.block, id)?, part)),
        Expr::Member(member) => member,
        Expr::OptChain(chain) => chain.base.as_member()?,
        Expr::SuperProp(member) => return Some((super_id(), super_part(&member.prop))),
        Expr::This(_) => return Some((this_id(), part)),
        _ => return None,
      };
      part = member_part(&member.prop);
      expr = reference_expr(&member.obj);
    }
  }

  fn member_key(&self, member: &MemberExpr) -> Option<(Id, Part)> {
    match self.key(&member.obj)? {
      (id, Part::All) => Some((id, member_part(&member.prop))),
      key => Some(key),
    }
  }

  /// The variables that a condition can tell something about.
  fn tested(&mut self, expr: &'a Expr, found: &mut Vec<(Id, Part)>) {
    match reference_expr(expr) {
      Expr::Assign(assign) => {
        if let AssignTarget::Simple(target) = &assign.left {
          found.extend(self.target_key(target));
        }
        self.tested(&assign.right, found);
      }
      Expr::Bin(_) => {
        let mut expr = expr;
        while let Expr::Bin(bin) = reference_expr(expr) {
          self.tested(&bin.right, found);
          expr = &bin.left;
        }
        self.tested(expr, found);
      }
      Expr::Call(call) => {
        call.args.iter().for_each(|arg| self.tested(&arg.expr, found));
        if let Callee::Expr(callee) = &call.callee {
          self.tested(callee, found);
        }
      }
      Expr::OptChain(chain) if let OptChainBase::Call(call) = &*chain.base => {
        call.args.iter().for_each(|arg| self.tested(&arg.expr, found));
        self.tested(&call.callee, found);
      }
      Expr::Seq(seq) => {
        if let Some(expr) = seq.exprs.last() {
          self.tested(expr, found);
        }
      }
      Expr::Unary(unary) => self.tested(&unary.arg, found),
      expr => {
        let key = self.key(expr);
        // The other variables of the same pattern belong to it.
        if let (Expr::Ident(_), Some((id, _))) = (expr, &key) {
          let patterns = self.symbols.patterns_of(id).into_iter();
          found.extend(patterns.map(|pattern| (pattern, Part::All)));
        }
        found.extend(key);
      }
    }
  }

  /// A constant such as `const isX = k === "x"` can stand for a condition. Read the values of the ones that a condition
  /// uses, and of the ones that these use.
  fn constants(&mut self, tested: &[(Id, Part)]) {
    let of = |tested: &[(Id, Part)]| {
      let whole = tested.iter().filter(|(_, part)| *part == Part::All);
      whole.map(|(id, _)| id.clone()).collect::<Vec<_>>()
    };
    let mut constants = of(tested);
    while let Some(id) = constants.pop() {
      if let Some(Value::Expr(init)) = self.symbols.constant_value(&id)
        && self.symbols.flow.is_new_constant(&id)
      {
        let mut tested = vec![];
        self.tested(init, &mut tested);
        constants.extend(of(&tested));
        self.symbols.flow.add_constant(&id, tested);
      }
    }
  }

  fn target_key(&self, target: &SimpleAssignTarget) -> Option<(Id, Part)> {
    match target {
      SimpleAssignTarget::SuperProp(member) => Some((super_id(), super_part(&member.prop))),
      SimpleAssignTarget::Ident(id) => Some((self.symbols.binding(self.block, id)?, Part::All)),
      SimpleAssignTarget::Member(member) => self.member_key(member),
      SimpleAssignTarget::Paren(e) => self.key(&e.expr),
      SimpleAssignTarget::TsNonNull(e) => self.key(&e.expr),
      _ => None,
    }
  }

  /// A step for a condition that tells something about a variable.
  fn test(&mut self, before: Node, test: Test<'a>, holds: bool, is_presence: bool) -> Node {
    if before == UNREACHABLE {
      return before;
    }
    let mut found = vec![];
    match test {
      Test::Assign(assign) => {
        if let AssignTarget::Simple(target) = &assign.left {
          found.extend(self.target_key(target));
        }
        self.tested(&assign.right, &mut found);
      }
      Test::Expr(expr) => {
        if let Expr::Lit(Lit::Bool(value)) = expr
          && !is_presence
        {
          return if value.value == holds { before } else { UNREACHABLE };
        }
        self.tested(expr, &mut found);
      }
      Test::Target(target) => found.extend(self.target_key(target)),
    }
    if found.is_empty() {
      return before;
    }
    let event = Event::Condition {
      test,
      holds,
      is_presence,
    };
    let node = self.step(event, before, UNREACHABLE);
    self.constants(&found);
    for (id, part) in found {
      self.symbols.flow.add_tested(id, part, node);
    }
    node
  }

  /// Follow a condition to the code that runs if it is true or if it is false.
  fn condition(&mut self, condition: &'a Expr, truthy: usize, falsy: usize, is_presence: bool) {
    let destination = self.destination.take();
    let expr = condition.unwrap_parens();
    match expr {
      Expr::Assign(assign) if is_logical_assignment(assign.op) => self.logical_assignment(assign, truthy, falsy),
      Expr::Bin(bin) if bin.op.may_short_circuit() => self.logical(expr, truthy, falsy, destination),
      Expr::OptChain(_) => {
        self.expression(expr);
        let mut roots = vec![];
        let mut part = expr;
        loop {
          part = match part {
            Expr::Call(CallExpr {
              callee: Callee::Expr(callee),
              ..
            }) => callee,
            Expr::Member(member) => &member.obj,
            Expr::OptChain(chain) => {
              let object = match &*chain.base {
                OptChainBase::Call(call) => &*call.callee,
                OptChainBase::Member(member) => &*member.obj,
              };
              if chain.optional {
                roots.push(object);
              }
              object
            }
            Expr::Paren(e) => &e.expr,
            Expr::TsNonNull(e) => &e.expr,
            _ => break,
          };
        }
        let mut node = self.current;
        for root in roots.into_iter().rev() {
          let missing = self.test(node, Test::Expr(root), false, true);
          self.add(falsy, missing);
          node = self.test(node, Test::Expr(root), true, true);
        }
        let (holds, fails) = [true, false]
          .map(|holds| self.test(node, Test::Expr(expr), holds, is_presence))
          .into();
        self.add(truthy, holds);
        self.add(falsy, fails);
      }
      Expr::Unary(UnaryExpr {
        op: UnaryOp::Bang, arg, ..
      }) if is_logical(arg) => self.condition(arg, falsy, truthy, false),
      _ => {
        self.expression_for(expr, destination);
        let (holds, fails) = [true, false]
          .map(|holds| self.test(self.current, Test::Expr(expr), holds, is_presence))
          .into();
        self.add(truthy, holds);
        self.add(falsy, fails);
      }
    }
  }

  /// Follow a chain such as `a && b || c`, which nests on the left.
  fn logical(&mut self, expr: &'a Expr, truthy: usize, falsy: usize, destination: Option<Rc<Destination<'a>>>) {
    let (first, operands) = left_operands(expr, true);
    let mut destinations = Self::operand_destinations(expr, destination);
    let mut targets = (truthy, falsy);
    let mut rest = vec![];
    let mut is_presence = false;
    for (op, operand) in operands.into_iter().rev() {
      let next = self.label();
      rest.push((next, operand, targets, is_presence));
      is_presence = op == BinaryOp::NullishCoalescing;
      targets = if op == BinaryOp::LogicalAnd {
        (next, targets.1)
      } else {
        (targets.0, next)
      };
    }
    self.destination = destinations.pop().flatten();
    self.condition(first, targets.0, targets.1, is_presence);
    for (next, operand, targets, _) in rest.into_iter().rev() {
      self.current = self.finish(next);
      self.destination = destinations.pop().flatten();
      self.condition(operand, targets.0, targets.1, false);
    }
  }

  /// Where the operands of a chain such as `a && b || c` go, from the last one to the first one. The place of `a || b` is
  /// also the one of `a`, and without it, `b` gets the type of `a`.
  fn operand_destinations(
    mut expr: &'a Expr,
    mut destination: Option<Rc<Destination<'a>>>,
  ) -> Vec<Option<Rc<Destination<'a>>>> {
    let mut destinations = vec![];
    while let Expr::Bin(bin) = expr
      && bin.op.may_short_circuit()
    {
      destinations.push(match (&destination, bin.op) {
        (None, BinaryOp::LogicalOr | BinaryOp::NullishCoalescing) => Some(Destination::Operand(&bin.left).into()),
        _ => destination.clone(),
      });
      if bin.op == BinaryOp::LogicalAnd {
        destination = None;
      }
      expr = &bin.left;
    }
    destinations.push(destination);
    destinations
  }

  /// `a ||= b` only evaluates and assigns `b` if `a` is falsy, and so on.
  fn logical_assignment(&mut self, assign: &'a AssignExpr, truthy: usize, falsy: usize) {
    let AssignTarget::Simple(target) = &assign.left else {
      return;
    };
    self.target_expressions(target);
    let next = self.label();
    let is_presence = assign.op == AssignOp::NullishAssign;
    let (holds, fails) = [true, false]
      .map(|holds| self.test(self.current, Test::Target(target), holds, is_presence))
      .into();
    if assign.op == AssignOp::AndAssign {
      self.add(next, holds);
      self.add(falsy, fails);
    } else {
      self.add(truthy, holds);
      self.add(next, fails);
    }
    self.current = self.finish(next);
    let destination = Some(Destination::Assigned(&assign.left).into());
    self.expression_for(&assign.right, destination);
    self.assign_target(target, Assigned::Value(&assign.right));
    let (holds, fails) = [true, false]
      .map(|holds| self.test(self.current, Test::Assign(assign), holds, false))
      .into();
    self.add(truthy, holds);
    self.add(falsy, fails);
  }

  /// An expression with several paths. They only matter afterwards if one of them assigns something.
  fn branches(&mut self, run: impl FnOnce(&mut Self, usize)) {
    let before = self.current;
    let label = self.label();
    let had_effects = std::mem::replace(&mut self.has_effects, false);
    run(self, label);
    self.current = if self.has_effects { self.finish(label) } else { before };
    self.has_effects |= had_effects;
  }

  fn assign_target(&mut self, target: &'a SimpleAssignTarget, value: Assigned<'a>) {
    match target {
      SimpleAssignTarget::Ident(id) => {
        if let Some(id) = self.symbols.binding(self.block, id) {
          self.assignment(Place::Id(id), value);
        }
      }
      SimpleAssignTarget::Member(member) => self.assignment(Place::Member(member), value),
      SimpleAssignTarget::Paren(e) => self.assignment(Place::Expr(&e.expr), value),
      SimpleAssignTarget::TsNonNull(e) => self.assignment(Place::Expr(&e.expr), value),
      _ => {}
    }
  }

  /// Assign the parts of a value to the targets of a pattern.
  fn assign_pattern(&mut self, targets: Targets<'a>, value: Assigned<'a>) {
    let index = self.symbols.flow.patterns.len();
    self.symbols.flow.patterns.push(Pattern {
      block: self.block,
      targets,
      value,
    });
    match targets {
      Targets::Assign(AssignTargetPat::Array(array)) => self.assign_array(array, index),
      Targets::Assign(AssignTargetPat::Object(object)) => self.assign_object(object, index),
      Targets::Assign(AssignTargetPat::Invalid(_)) => {}
      Targets::Pat(pat) => self.assign_part(pat, index),
    }
  }

  fn assign_array(&mut self, array: &'a ArrayPat, index: usize) {
    array
      .elems
      .iter()
      .flatten()
      .for_each(|pat| self.assign_part(pat, index));
  }

  fn assign_object(&mut self, object: &'a ObjectPat, index: usize) {
    for prop in &object.props {
      match prop {
        ObjectPatProp::Assign(assign) => {
          if let Some(id) = self.symbols.binding(self.block, &assign.key) {
            self.assignment(Place::Id(id), Assigned::Pattern(index, address(&assign.key.id)));
          }
        }
        ObjectPatProp::KeyValue(pair) => self.assign_part(&pair.value, index),
        ObjectPatProp::Rest(rest) => self.assign_part(&rest.arg, index),
      }
    }
  }

  fn assign_part(&mut self, pat: &'a Pat, index: usize) {
    match pat {
      Pat::Array(array) => self.assign_array(array, index),
      Pat::Assign(assign) => self.assign_part(&assign.left, index),
      Pat::Expr(expr) => self.assignment(Place::Expr(expr), Assigned::Pattern(index, address(&**expr))),
      Pat::Ident(id) => {
        if let Some(name) = self.symbols.binding(self.block, id) {
          self.assignment(Place::Id(name), Assigned::Pattern(index, address(&id.id)));
        }
      }
      Pat::Object(object) => self.assign_object(object, index),
      Pat::Rest(rest) => self.assign_part(&rest.arg, index),
      Pat::Invalid(_) => {}
    }
  }

  fn decorators(&mut self, decorators: &'a [Decorator]) {
    decorators.iter().for_each(|decorator| self.expression(&decorator.expr));
  }

  /// Visit the initializers of a class, which run with the class declaration. `scope` is the one of its static members, if
  /// it is known.
  fn class(&mut self, class: &'a Class, scope: Option<usize>, is_expr: bool) {
    self.decorators(&class.decorators);
    if let Some(base) = &class.super_class {
      self.expression(base);
    }
    let instance = scope.and_then(|scope| self.symbols.inference.instances.get(&scope).copied());
    let receiver = |is_static: bool| (if is_static { scope } else { instance }).map(Type::Object);
    let declares = std::mem::replace(&mut self.declares, false);
    let outer = self.receiver.clone();
    let is_constructing = std::mem::replace(&mut self.is_constructing, false);
    for member in &class.body {
      let is_static = match member {
        ClassMember::AutoAccessor(accessor) => accessor.is_static,
        ClassMember::ClassProp(prop) => prop.is_static,
        ClassMember::Method(method) => method.is_static,
        ClassMember::PrivateMethod(method) => method.is_static,
        ClassMember::PrivateProp(prop) => prop.is_static,
        ClassMember::StaticBlock(_) => true,
        _ => false,
      };
      let own = Receiver::Class {
        class: address(class),
        is_static,
      };
      self.receiver = Some(own.clone());
      match member {
        ClassMember::AutoAccessor(accessor) => self.decorators(&accessor.decorators),
        ClassMember::ClassProp(prop) => self.decorators(&prop.decorators),
        ClassMember::Constructor(constructor) => {
          for param in &constructor.params {
            match param {
              ParamOrTsParamProp::Param(param) => self.decorators(&param.decorators),
              ParamOrTsParamProp::TsParamProp(param) => self.decorators(&param.decorators),
            }
          }
          self.nested_function(
            FunctionBody::Constructor(constructor),
            Some(class),
            receiver(false),
            true,
          );
        }
        ClassMember::Method(method) => self.method(&method.function, class, receiver(method.is_static)),
        ClassMember::PrivateMethod(method) => self.method(&method.function, class, receiver(method.is_static)),
        ClassMember::PrivateProp(prop) => self.decorators(&prop.decorators),
        _ => {}
      }
      let block = self.block;
      if self.symbols.flow.operands.is_some()
        && let Some(receiver) = receiver(is_static)
      {
        self.block = self.symbols.receiver_scope(block, Some(receiver));
      }
      match member {
        ClassMember::AutoAccessor(accessor) => {
          let key = match &accessor.key {
            Key::Private(_) => None,
            Key::Public(key) => Some(key),
          };
          self.field(key, accessor.type_ann.as_deref(), accessor.value.as_deref());
        }
        ClassMember::ClassProp(prop) => self.field(Some(&prop.key), prop.type_ann.as_deref(), prop.value.as_deref()),
        ClassMember::Method(method) => {
          if is_expr {
            self.record(&*method.function);
          }
          if let PropName::Computed(key) = &method.key {
            self.receiver = outer.clone();
            self.isolated(|this| this.expression(&key.expr));
          }
        }
        ClassMember::PrivateProp(prop) => self.field(None, prop.type_ann.as_deref(), prop.value.as_deref()),
        ClassMember::StaticBlock(block) => {
          self.symbols.block_locals(self.block, &block.body.stmts);
          self.is_constructing = true;
          self.immediate(|this| {
            this.statements(&block.body.stmts);
            this.current
          });
          self.is_constructing = false;
          self.record(block);
        }
        _ => {}
      }
      self.block = block;
    }
    self.is_constructing = is_constructing;
    self.receiver = outer;
    self.declares = declares;
  }

  fn method(&mut self, function: &'a Function, class: &'a Class, receiver: Option<Type>) {
    self.decorators(&function.decorators);
    function
      .params
      .iter()
      .for_each(|param| self.decorators(&param.decorators));
    self.nested_function(FunctionBody::Function(function), Some(class), receiver, true);
  }

  /// A field with a value has paths of its own, also for its name.
  fn field(&mut self, key: Option<&'a PropName>, annotation: Option<&'a TsTypeAnn>, value: Option<&'a Expr>) {
    let visit = |this: &mut Self| {
      this.annotation(annotation);
      if let Some(PropName::Computed(key)) = key {
        this.expression(&key.expr);
      }
      if let Some(value) = value {
        this.expression(value);
      }
    };
    if value.is_some() {
      self.isolated(visit);
    } else {
      visit(self);
    }
  }

  fn declaration(&mut self, decl: &'a Decl) {
    match decl {
      Decl::Class(class) => self.class_declaration(&class.ident, &class.class),
      Decl::Fn(function) => self.nested_function(FunctionBody::Function(&function.function), None, None, false),
      Decl::TsEnum(enumeration) => {
        let initializers = enumeration.members.iter().filter_map(|member| member.init.as_deref());
        initializers.for_each(|init| self.expression(init));
        if let Some(scope) = self.symbols.declared_object(&enumeration.id) {
          self.declarations.push(Declaration::Enum(scope));
        }
      }
      Decl::TsInterface(interface) => self.annotation(Some(&interface.body)),
      Decl::TsModule(namespace) => {
        if let Some(body) = &namespace.body {
          self.namespace(body);
        }
      }
      Decl::TsTypeAlias(alias) => self.annotation(Some(&*alias.type_ann)),
      Decl::Using(using) => using.decls.iter().for_each(|decl| self.variable(decl)),
      Decl::Var(var) => var.decls.iter().for_each(|decl| self.variable(decl)),
    }
  }

  fn class_declaration(&mut self, id: &'a Ident, class: &'a Class) {
    let scope = self.symbols.declared_object(id);
    self.class(class, scope, false);
    if let Some(scope) = scope {
      let keys = self.symbols.class_keys(scope).into_iter();
      self.declarations.extend(keys.map(|key| Declaration::Key(scope, key)));
      self.declarations.push(Declaration::Class(scope));
    }
  }

  /// The names of a type query such as `typeof k` have a position too.
  fn annotation<T: VisitWith<TypeQueries>>(&mut self, node: Option<&T>) {
    if let Some(node) = node {
      let mut queries = TypeQueries::default();
      node.visit_with(&mut queries);
      for name in queries.0 {
        self.symbols.flow.positions.insert(name, self.current);
      }
    }
  }

  fn annotations(&mut self, args: Option<&'a TsTypeParamInstantiation>) {
    self.annotation(args);
  }

  /// Remember where a variable is declared.
  fn declare(&mut self, pat: &'a Pat) {
    let ids = swc_ecma_utils::find_pat_ids::<_, Id>(pat).into_iter();
    for id in ids.chain(pattern_ids(pat)) {
      self.symbols.flow.declared_in.insert(id, self.container);
    }
  }

  fn variable(&mut self, decl: &'a VarDeclarator) {
    self.declare(&decl.name);
    self.pattern(&decl.name);
    if let Some(init) = &decl.init {
      let destination = match super::declarations::pattern_annotation(&decl.name) {
        Some(annotation) => Some(Destination::Annotation(annotation).into()),
        None if decl.name.is_ident() => None,
        None => Some(Destination::Pattern(&decl.name).into()),
      };
      self.expression_for(init, destination);
    }
    self.declared(&decl.name, decl.init.is_some());
  }

  /// The names of a declaration, which has a value or is the head of a loop.
  fn declared(&mut self, pat: &'a Pat, has_value: bool) {
    let ids = swc_ecma_utils::find_pat_ids::<_, Id>(pat);
    if let Some(index) = ids.first().and_then(|id| self.symbols.variable_index(id)) {
      self.declarations.push(Declaration::Variable(index));
    }
    if has_value {
      ids
        .into_iter()
        .for_each(|id| self.assignment(Place::Id(id), Assigned::Declared));
    }
  }

  /// Visit the default values and the computed names of a pattern.
  fn pattern(&mut self, pat: &'a Pat) {
    match pat {
      Pat::Array(array) => {
        self.annotation(array.type_ann.as_deref());
        array.elems.iter().flatten().for_each(|pat| self.element(pat));
      }
      Pat::Assign(assign) => self.pattern(&assign.left),
      Pat::Expr(expr) => self.expression(expr),
      Pat::Ident(id) => self.annotation(id.type_ann.as_deref()),
      Pat::Object(object) => {
        self.annotation(object.type_ann.as_deref());
        for prop in &object.props {
          match prop {
            ObjectPatProp::Assign(assign) => self.default_value(assign.value.as_deref()),
            ObjectPatProp::KeyValue(pair) => {
              if let PropName::Computed(key) = &pair.key {
                self.expression(&key.expr);
              }
              self.element(&pair.value);
            }
            ObjectPatProp::Rest(rest) => self.pattern(&rest.arg),
          }
        }
      }
      Pat::Rest(rest) => self.pattern(&rest.arg),
      Pat::Invalid(_) => {}
    }
  }

  fn element(&mut self, pat: &'a Pat) {
    if let Pat::Assign(assign) = pat {
      self.default_value(Some(&assign.right));
    }
    self.pattern(pat);
  }

  /// A default value might not run.
  fn default_value(&mut self, value: Option<&'a Expr>) {
    let Some(value) = value else { return };
    self.branches(|this, label| {
      this.add(label, this.current);
      let destination = Some(Destination::Unknown.into());
      this.expression_for(value, destination);
      this.add(label, this.current);
    });
  }

  fn expression_for(&mut self, expr: &'a Expr, destination: Option<Rc<Destination<'a>>>) {
    self.destination = destination;
    self.expression(expr);
  }

  // Expressions nest deeply, so the larger parts have functions of their own to keep the stack small.
  fn expression(&mut self, expr: &'a Expr) {
    let destination = self.destination.take();
    match expr {
      Expr::Array(array) => self.array(array, destination),
      Expr::Arrow(arrow) => {
        self.record(arrow);
        self.function_expression(FunctionBody::Arrow(arrow), destination, false);
      }
      Expr::Assign(assign) => self.assign_expression(assign),
      Expr::Await(e) => {
        let destination = destination.map(|place| Destination::Awaited(place).into());
        self.expression_for(&e.arg, destination);
      }
      Expr::Bin(_) => self.binary(expr, destination),
      Expr::Call(call) => self.call(call, destination),
      Expr::Class(class) => self.class(&class.class, None, true),
      Expr::Cond(cond) => self.conditional(cond, destination),
      Expr::Fn(function) => {
        self.record(&*function.function);
        self
          .symbols
          .flow
          .function_expressions
          .insert(address(&*function.function));
        self.function_expression(FunctionBody::Function(&function.function), destination, false);
      }
      Expr::Ident(id) => self.record(id),
      Expr::JSXElement(element) => self.jsx_element(element),
      Expr::JSXFragment(fragment) => self.jsx_children(&fragment.children),
      Expr::Member(_) => self.member_chain(expr),
      Expr::New(new) => {
        self.expression(&new.callee);
        self.annotations(new.type_args.as_deref());
        let args = new.args.as_deref().unwrap_or_default();
        self.arguments(Some(&new.callee), args, new.type_args.as_deref(), true);
      }
      Expr::Object(object) => self.object(object, destination),
      Expr::OptChain(chain) => self.optional_chain(chain, destination),
      Expr::Paren(e) => self.expression_for(&e.expr, destination),
      Expr::Seq(seq) => {
        for (index, expr) in seq.exprs.iter().enumerate() {
          let is_result = index + 1 == seq.exprs.len();
          self.expression_for(expr, destination.clone().filter(|_| is_result));
          self.effects(expr);
        }
      }
      Expr::SuperProp(member) => {
        self.receiver_of(member);
        if let SuperProp::Computed(key) = &member.prop {
          self.expression(&key.expr);
        }
      }
      Expr::TaggedTpl(template) => {
        self.expression(&template.tag);
        for expr in &template.tpl.exprs {
          let destination = Some(Destination::Unknown.into());
          self.expression_for(expr, destination);
        }
      }
      Expr::Tpl(template) => template.exprs.iter().for_each(|expr| self.expression(expr)),
      Expr::This(this) => {
        self.receiver_of(this);
        if self.is_constructing {
          self.symbols.flow.constructing.insert(address(this));
        }
      }
      Expr::TsAs(e) => {
        let destination = Some(Destination::Annotation(&e.type_ann).into());
        self.expression_for(&e.expr, destination);
        self.annotation(Some(&*e.type_ann));
      }
      Expr::TsConstAssertion(e) => self.expression_for(&e.expr, destination),
      Expr::TsInstantiation(e) => {
        self.expression(&e.expr);
        self.annotations(Some(&e.type_args));
      }
      Expr::TsNonNull(e) => self.expression_for(&e.expr, destination),
      Expr::TsSatisfies(e) => {
        let destination = Some(Destination::Annotation(&e.type_ann).into());
        self.expression_for(&e.expr, destination);
        self.annotation(Some(&*e.type_ann));
      }
      Expr::TsTypeAssertion(e) => {
        self.annotation(Some(&*e.type_ann));
        let destination = Some(Destination::Annotation(&e.type_ann).into());
        self.expression_for(&e.expr, destination);
      }
      Expr::Unary(unary) => {
        self.expression(&unary.arg);
        if unary.op == UnaryOp::Delete && reference_expr(&unary.arg).is_member() {
          self.assignment(Place::Expr(&unary.arg), Assigned::Deleted);
        }
      }
      Expr::Update(update) => {
        self.expression(&update.arg);
        self.assignment(Place::Expr(&update.arg), Assigned::Compound);
      }
      Expr::Yield(e) => {
        if let Some(generator) = self.generator {
          self.symbols.flow.generators.insert(address(e), generator);
        }
        self.function.yields.push(Yield { expr: e, destination });
        if let Some(arg) = &e.arg {
          self.expression(arg);
        }
      }
      _ => {}
    }
  }

  /// Remember the position of an expression that depends on `this`, and what `this` stands for.
  fn receiver_of<T>(&mut self, node: &T) {
    self.record(node);
    if let Some(receiver) = &self.receiver {
      self.symbols.inference.has_receivers |= is_object(receiver);
      self.symbols.flow.receivers.insert(address(node), receiver.clone());
    }
  }

  fn jsx_element(&mut self, element: &'a JSXElement) {
    for attr in &element.opening.attrs {
      match attr {
        JSXAttrOrSpread::JSXAttr(attr) => match &attr.value {
          Some(JSXAttrValue::JSXElement(element)) => self.jsx_element(element),
          Some(JSXAttrValue::JSXExprContainer(container)) => self.jsx_expression(&container.expr),
          Some(JSXAttrValue::JSXFragment(fragment)) => self.jsx_children(&fragment.children),
          Some(JSXAttrValue::Str(_)) | None => {}
        },
        JSXAttrOrSpread::SpreadElement(spread) => self.expression(&spread.expr),
      }
    }
    self.jsx_children(&element.children);
  }

  fn jsx_children(&mut self, children: &'a [JSXElementChild]) {
    for child in children {
      match child {
        JSXElementChild::JSXElement(element) => self.jsx_element(element),
        JSXElementChild::JSXExprContainer(container) => self.jsx_expression(&container.expr),
        JSXElementChild::JSXFragment(fragment) => self.jsx_children(&fragment.children),
        JSXElementChild::JSXSpreadChild(child) => self.expression(&child.expr),
        JSXElementChild::JSXText(_) => {}
      }
    }
  }

  fn jsx_expression(&mut self, expr: &'a JSXExpr) {
    if let JSXExpr::Expr(expr) = expr {
      self.expression_for(expr, Some(Destination::Unknown.into()));
    }
  }

  /// The arguments of a function, unless it is `import()`.
  fn arguments(
    &mut self,
    callee: Option<&'a Expr>,
    args: &'a [ExprOrSpread],
    type_args: Option<&'a TsTypeParamInstantiation>,
    is_new: bool,
  ) {
    for (index, arg) in args.iter().enumerate() {
      let destination = match callee {
        _ if arg.spread.is_some() => None,
        Some(callee) => {
          let call = Call {
            args,
            callee,
            is_new,
            type_args,
          };
          Some(Destination::Argument(call, index).into())
        }
        None => Some(Destination::Unknown.into()),
      };
      self.expression_for(&arg.expr, destination);
    }
  }

  #[inline(never)]
  fn array(&mut self, array: &'a ArrayLit, destination: Option<Rc<Destination<'a>>>) {
    let has_spread = array.elems.iter().flatten().any(|element| element.spread.is_some());
    for (index, element) in array.elems.iter().enumerate() {
      let Some(element) = element else { continue };
      let destination = match &destination {
        None => None,
        Some(_) if element.spread.is_some() => None,
        Some(_) if has_spread => Some(Destination::Unknown.into()),
        Some(place) => Some(Destination::Element(place.clone(), index).into()),
      };
      self.expression_for(&element.expr, destination);
    }
  }

  #[inline(never)]
  fn assign_expression(&mut self, assign: &'a AssignExpr) {
    if is_logical_assignment(assign.op) {
      return self.branches(|this, label| this.logical_assignment(assign, label, label));
    }
    let property = self.assigned_property(assign);
    match &assign.left {
      AssignTarget::Pat(AssignTargetPat::Array(array)) => {
        array.elems.iter().flatten().for_each(|pat| self.element(pat));
      }
      AssignTarget::Pat(AssignTargetPat::Object(object)) => {
        for prop in &object.props {
          match prop {
            ObjectPatProp::Assign(assign) => self.default_value(assign.value.as_deref()),
            ObjectPatProp::KeyValue(pair) => {
              if let PropName::Computed(key) = &pair.key {
                self.expression(&key.expr);
              }
              self.element(&pair.value);
            }
            ObjectPatProp::Rest(rest) => self.pattern(&rest.arg),
          }
        }
      }
      AssignTarget::Pat(AssignTargetPat::Invalid(_)) => {}
      AssignTarget::Simple(target) => self.target_expressions(target),
    }
    self.declarations.extend(property);
    let destination = (assign.op == AssignOp::Assign).then(|| Destination::Assigned(&assign.left).into());
    self.expression_for(&assign.right, destination);
    match (&assign.left, assign.op) {
      (AssignTarget::Pat(pat), _) => self.assign_pattern(Targets::Assign(pat), Assigned::Value(&assign.right)),
      (AssignTarget::Simple(target), AssignOp::Assign) => {
        self.assign_target(target, Assigned::Value(&assign.right));
        if let SimpleAssignTarget::Member(member) = target
          && member.prop.is_computed()
        {
          self.mutation(&member.obj, Mutation::Assign(member, &assign.right));
        }
      }
      (AssignTarget::Simple(target), _) => self.assign_target(target, Assigned::Compound),
    }
  }

  /// The property that an assignment adds to a function.
  fn assigned_property(&mut self, assign: &'a AssignExpr) -> Option<Declaration<'a>> {
    let AssignTarget::Simple(SimpleAssignTarget::Member(member)) = &assign.left else {
      return None;
    };
    if !self.declares || assign.op != AssignOp::Assign {
      return None;
    }
    let scope = self.symbols.assigned_function(self.block, self.lexical, &member.obj)?;
    let shape = self.symbols.inference.shapes.entry(scope).or_insert_with(Shape::object);
    let field = Field::Assigned(self.block, &assign.right);
    match &member.prop {
      MemberProp::Ident(id) => shape.declare(id.sym.clone(), field),
      MemberProp::Computed(key) => shape.computed.push((self.block, &key.expr, field)),
      MemberProp::PrivateName(_) => return None,
    }
    if is_void(&assign.right) {
      return None;
    }
    let name = match &member.prop {
      MemberProp::Computed(key) => match computed_name(&key.expr) {
        MemberName::Known(name) => name,
        MemberName::Entity(expr) => {
          let key = ClassKey {
            block: self.block,
            expr,
            is_assigned: true,
          };
          return Some(Declaration::Key(scope, key));
        }
        MemberName::Other => {
          self.symbols.add_computed_static(scope);
          return None;
        }
      },
      MemberProp::Ident(name) => name.sym.clone(),
      MemberProp::PrivateName(_) => return None,
    };
    self.symbols.add_static(scope, name);
    None
  }

  #[inline(never)]
  fn binary(&mut self, expr: &'a Expr, destination: Option<Rc<Destination<'a>>>) {
    let is_logical = matches!(expr, Expr::Bin(bin) if bin.op.may_short_circuit());
    if is_logical {
      return self.branches(|this, label| this.logical(expr, label, label, destination));
    }
    let (first, operands) = left_operands(expr, false);
    if let Expr::PrivateName(name) = first {
      self.receiver_of(name);
    }
    self.expression(first);
    operands.into_iter().for_each(|(_, operand)| self.expression(operand));
  }

  #[inline(never)]
  fn call(&mut self, call: &'a CallExpr, destination: Option<Rc<Destination<'a>>>) {
    self.annotations(call.type_args.as_deref());
    if let Callee::Expr(callee) = &call.callee {
      self.called_place(callee, destination);
    }
    let function = match &call.callee {
      Callee::Expr(callee) => match callee.unwrap_parens() {
        Expr::Arrow(arrow) if !arrow.is_async && !arrow.is_generator => Some(FunctionBody::Arrow(arrow)),
        Expr::Fn(FnExpr { function, .. }) if !function.is_async && !function.is_generator => {
          Some(FunctionBody::Function(function))
        }
        _ => {
          self.expression(callee);
          None
        }
      },
      _ => None,
    };
    let callee = call.callee.as_expr().map(|callee| &**callee);
    self.arguments(callee, &call.args, call.type_args.as_deref(), false);
    if let Some(function) = function {
      self.called_function(function, &call.args);
    }
    if let Some(callee) = callee
      && let Expr::Member(MemberExpr {
        obj,
        prop: MemberProp::Ident(name),
        ..
      }) = callee
      && matches!(name.sym.as_str(), "push" | "unshift")
    {
      self.mutation(obj, Mutation::Call(obj, &call.args));
    }
  }

  /// What a function returns that a call makes at once goes where the call goes.
  fn called_place(&mut self, callee: &'a Expr, destination: Option<Rc<Destination<'a>>>) {
    if let (Some(destination), Some(body)) = (destination, called_function(callee)) {
      let place = (self.block, destination);
      self.symbols.flow.called_places.insert(body.address(), place);
    }
  }

  /// Code that adds an element to a variable, which decides about its type if it starts with `[]`.
  fn mutation(&mut self, object: &'a Expr, mutation: Mutation<'a>) {
    let Expr::Ident(id) = reference_expr(object) else {
      return;
    };
    let Some(id) = self.symbols.binding(self.block, id) else {
      return;
    };
    let can_grow = self.symbols.variable_of(&id).is_some_and(|variable| {
      let is_open = match variable.value {
        Value::Expr(init) => is_empty_array(init) || is_void(init),
        Value::None => true,
        _ => false,
      };
      is_open && variable.pat.is_ident() && super::pattern_annotation(variable.pat).is_none()
    });
    if can_grow && self.current != UNREACHABLE {
      self.has_effects = true;
      self.current = self.step(Event::Mutation(mutation), self.current, UNREACHABLE);
      self.throw_after(&id);
      self.symbols.flow.add_assigned(id, Part::All, self.current);
    }
  }

  /// A call as a statement can end the path, or assert something about its arguments.
  fn effects(&mut self, expr: &'a Expr) {
    let Some(call) = Call::of(expr) else { return };
    let callee = call.callee;
    if self.current == UNREACHABLE {
      return;
    }
    let function = self.symbols.declared_function(self.block, callee);
    let signature = function.map(|function| &self.symbols.inference.functions[function]);
    let is_known = match signature.map(|signature| (signature.annotation, signature.type_params)) {
      // The call has to give types to the type parameters first.
      Some((Some(TsType::TsTypePredicate(predicate)), type_params)) if predicate.asserts => type_params.is_none(),
      Some((Some(annotation), _)) => match can_be_never(annotation) {
        Some(true) => return self.end_path(),
        Some(false) => return,
        None => false,
      },
      Some((None, _)) => return,
      None if self.symbols.has_explicit_root(self.block, callee) => false,
      None => return,
    };
    self.has_effects = true;
    let event = Event::Call(call, function.filter(|_| is_known));
    self.current = self.step(event, self.current, UNREACHABLE);
    if !is_known {
      let pending = &mut self.symbols.flow.pending;
      pending.entry(self.container).or_default().push(self.current);
    }
    let mut found = vec![];
    call.args.iter().for_each(|arg| self.tested(&arg.expr, &mut found));
    if let Some(object) = super::conditions::receiver(callee) {
      // The method can also assert something about its object.
      self.tested(object, &mut found);
    }
    self.constants(&found);
    for id in self.symbols.flow.tested_variables(found) {
      self.symbols.flow.add_assigned(id, Part::All, self.current);
    }
  }

  #[inline(never)]
  fn conditional(&mut self, cond: &'a CondExpr, destination: Option<Rc<Destination<'a>>>) {
    self.branches(|this, label| {
      let mut cond = cond;
      loop {
        let truthy = this.label();
        let falsy = this.label();
        this.condition(&cond.test, truthy, falsy, false);
        this.current = this.finish(truthy);
        this.expression_for(&cond.cons, destination.clone());
        this.add(label, this.current);
        this.current = this.finish(falsy);
        match &*cond.alt {
          Expr::Cond(alternate) => cond = alternate,
          alternate => {
            this.expression_for(alternate, destination);
            this.add(label, this.current);
            break;
          }
        }
      }
    });
  }

  fn member_chain(&mut self, mut expr: &'a Expr) {
    let mut keys = vec![];
    let mut members = vec![];
    while let Expr::Member(member) = expr {
      self.record(member);
      self.operands_of(member);
      members.push(address(member));
      if let MemberProp::PrivateName(name) = &member.prop
        && let Some(receiver) = &self.receiver
      {
        // The class around it decides which member the name stands for.
        let key = address(name);
        self.symbols.flow.receivers.insert(key, receiver.clone());
      }
      if let MemberProp::Computed(key) = &member.prop {
        keys.push(&key.expr);
      }
      expr = &member.obj;
    }
    if expr.unwrap_parens().is_this()
      && let Some(receiver) = &self.receiver
    {
      let receivers = members.into_iter().map(|member| (member, receiver.clone()));
      self.symbols.flow.receivers.extend(receivers);
    }
    self.expression(expr);
    keys.into_iter().rev().for_each(|key| self.expression(key));
  }

  /// The rest of an optional chain might not run.
  #[inline(never)]
  fn optional_chain(&mut self, chain: &'a OptChainExpr, destination: Option<Rc<Destination<'a>>>) {
    if let OptChainBase::Call(call) = &*chain.base {
      self.called_place(&call.callee, destination);
    }
    if let OptChainBase::Member(member) = &*chain.base {
      self.record(member);
      self.operands_of(member);
    }
    self.branches(|this, label| {
      match &*chain.base {
        OptChainBase::Call(call) => {
          this.expression(&call.callee);
          this.add(label, this.current);
          this.arguments(Some(&call.callee), &call.args, call.type_args.as_deref(), false);
        }
        OptChainBase::Member(member) => {
          this.expression(&member.obj);
          this.add(label, this.current);
          if let MemberProp::Computed(key) = &member.prop {
            this.expression(&key.expr);
          }
        }
      }
      this.add(label, this.current);
    });
  }

  #[inline(never)]
  fn object(&mut self, object: &'a ObjectLit, destination: Option<Rc<Destination<'a>>>) {
    // Assignments inside of an object literal declare nothing.
    let declares = std::mem::replace(&mut self.declares, false);
    let receiver = Receiver::Object(Rc::new(LiteralReceiver {
      block: self.block,
      destination: destination.clone(),
      object,
    }));
    for prop in &object.props {
      let prop = match prop {
        PropOrSpread::Prop(prop) => &**prop,
        PropOrSpread::Spread(spread) => {
          self.expression_for(&spread.expr, destination.clone());
          continue;
        }
      };
      let key = match prop {
        Prop::Assign(_) => continue,
        Prop::Getter(getter) => {
          self.record(&*getter.function);
          let body = FunctionBody::Function(&getter.function);
          self.with_receiver(&receiver, |this| this.nested_function(body, None, None, true));
          &getter.key
        }
        Prop::KeyValue(pair) => &pair.key,
        Prop::Method(method) => {
          self.record(&*method.function);
          self
            .symbols
            .flow
            .function_expressions
            .insert(address(&*method.function));
          let place = destination.clone();
          let place = place.map(|place| Destination::Property(place, &method.key).into());
          let body = FunctionBody::Function(&method.function);
          self.with_receiver(&receiver, |this| this.function_expression(body, place, true));
          &method.key
        }
        Prop::Setter(setter) => {
          let body = FunctionBody::Function(&setter.function);
          self.with_receiver(&receiver, |this| this.nested_function(body, None, None, true));
          &setter.key
        }
        Prop::Shorthand(id) => {
          self.record(id);
          continue;
        }
      };
      if let PropName::Computed(key) = key {
        self.expression(&key.expr);
      }
      if let Prop::KeyValue(pair) = prop {
        let place = destination.clone();
        let destination = place.map(|place| Destination::Property(place, &pair.key).into());
        self.expression_for(&pair.value, destination);
        if let Expr::Fn(function) = pair.value.unwrap_parens()
          && function.function.this_param.is_none()
        {
          // A function that is the value of a property has the receiver of a method.
          let receivers = &mut self.symbols.flow.receivers;
          receivers.insert(address(&*function.function), receiver.clone());
        }
      }
    }
    self.declares = declares;
  }

  fn with_receiver(&mut self, receiver: &Receiver<'a>, visit: impl FnOnce(&mut Self)) {
    let outer = self.receiver.replace(receiver.clone());
    visit(self);
    self.receiver = outer;
  }

  fn target_expressions(&mut self, target: &'a SimpleAssignTarget) {
    let expr = match target {
      SimpleAssignTarget::Member(member) => {
        self.record(member);
        self.operands_of(member);
        self.expression(&member.obj);
        if let MemberProp::Computed(key) = &member.prop {
          self.expression(&key.expr);
        }
        return;
      }
      SimpleAssignTarget::Paren(e) => &e.expr,
      SimpleAssignTarget::TsAs(e) => &e.expr,
      SimpleAssignTarget::TsNonNull(e) => &e.expr,
      SimpleAssignTarget::TsSatisfies(e) => &e.expr,
      SimpleAssignTarget::TsTypeAssertion(e) => &e.expr,
      _ => return,
    };
    self.expression(expr);
  }

  fn items(&mut self, items: &'a [ModuleItem]) {
    for item in items {
      match item {
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => self.declaration(&export.decl),
        ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultDecl(export)) => match &export.decl {
          DefaultDecl::Class(class) => match &class.ident {
            Some(id) => self.class_declaration(id, &class.class),
            None => self.class(&class.class, None, false),
          },
          DefaultDecl::Fn(function) => {
            self.nested_function(FunctionBody::Function(&function.function), None, None, false)
          }
          DefaultDecl::TsInterfaceDecl(_) => {}
        },
        ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultExpr(export)) => self.expression(&export.expr),
        ModuleItem::ModuleDecl(ModuleDecl::TsExportAssignment(export)) => self.expression(&export.expr),
        ModuleItem::ModuleDecl(_) => {}
        ModuleItem::Stmt(stmt) => self.statement(stmt),
      }
    }
  }

  /// A namespace is a function of its own, so nothing is known about outer variables.
  fn namespace(&mut self, body: &'a TsNamespaceBody) {
    let body = match body {
      TsNamespaceBody::TsModuleBlock(body) => body,
      TsNamespaceBody::TsNamespaceDecl(child) => return self.namespace(&child.body),
    };
    if let Some(block) = self.symbols.namespace_block(body.span) {
      let parent = std::mem::replace(&mut self.block, block);
      self.isolated(|this| this.items(&body.body));
      self.block = parent;
    }
  }

  fn statement(&mut self, stmt: &'a Stmt) {
    self.labeled_statement(stmt, vec![]);
  }

  fn statements(&mut self, stmts: &'a [Stmt]) {
    stmts.iter().for_each(|stmt| self.statement(stmt));
  }

  /// Visit the body of a statement that `break` can leave.
  fn body(&mut self, body: &'a Stmt, labels: Vec<Atom>, exit: usize, next: Next) {
    self.targets.push(Target {
      is_block: matches!(next, Next::None),
      labels,
      exit,
      next,
    });
    self.statement(body);
    self.targets.pop();
  }

  fn start_loop(&mut self) -> Option<Node> {
    if self.current == UNREACHABLE {
      return None;
    }
    let before = self.current;
    self.current = self.step(Event::Loop(vec![before]), before, UNREACHABLE);
    Some(self.current)
  }

  /// Another path to the start of a loop.
  fn repeat(&mut self, node: Option<Node>, path: Node) {
    if let Some(node) = node
      && path != UNREACHABLE
      && let Event::Loop(paths) = &mut self.symbols.flow.steps[node].event
      && paths.last() != Some(&path)
    {
      paths.push(path);
    }
  }

  /// The paths of a label repeat a loop.
  fn repeat_label(&mut self, node: Option<Node>, label: usize) {
    for path in std::mem::take(&mut self.labels[label].paths).nodes {
      self.repeat(node, path);
    }
  }

  fn finish_loop(&mut self, node: Option<Node>, exit: usize) {
    self.current = self.finish(exit);
    if let Some(node) = node {
      self.symbols.flow.finish_loop(node);
    }
  }

  fn labeled_statement(&mut self, stmt: &'a Stmt, labels: Vec<Atom>) {
    match stmt {
      Stmt::Block(block) => {
        let parent = self.lexical.replace(block.span);
        self.statements(&block.stmts);
        self.lexical = parent;
      }
      Stmt::Break(stmt) => {
        let label = stmt.label.as_ref();
        let target = self.targets.iter().rev().find(|target| match label {
          Some(label) => target.labels.contains(&label.sym),
          None => !target.is_block,
        });
        if let Some(target) = target {
          self.add(target.exit, self.current);
        }
        self.end_path();
      }
      Stmt::Continue(stmt) => {
        let label = stmt.label.as_ref();
        let target = self.targets.iter().rev().find(|target| match (label, target.next) {
          (Some(label), _) => target.labels.contains(&label.sym),
          (None, Next::Label(_) | Next::Loop(_)) => !target.is_block,
          (None, Next::None) => false,
        });
        match target.map(|target| target.next) {
          Some(Next::Label(label)) => self.add(label, self.current),
          Some(Next::Loop(node)) => self.repeat(Some(node), self.current),
          Some(Next::None) | None => {}
        }
        self.end_path();
      }
      Stmt::Decl(decl) => self.declaration(decl),
      Stmt::DoWhile(stmt) => self.do_while_statement(stmt, labels),
      Stmt::Expr(stmt) => {
        self.expression(&stmt.expr);
        self.effects(&stmt.expr);
      }
      Stmt::For(stmt) => self.for_statement(stmt, labels),
      Stmt::ForIn(stmt) => self.for_each(&stmt.left, &stmt.right, Assigned::Key, &stmt.body, labels),
      Stmt::ForOf(stmt) => {
        let value = Assigned::Element(&stmt.right, stmt.is_await);
        self.for_each(&stmt.left, &stmt.right, value, &stmt.body, labels);
      }
      Stmt::If(stmt) => self.if_statement(stmt),
      Stmt::Labeled(stmt) => {
        let mut labels = labels;
        labels.push(stmt.label.sym.clone());
        if matches!(
          &*stmt.body,
          Stmt::DoWhile(_) | Stmt::For(_) | Stmt::ForIn(_) | Stmt::ForOf(_) | Stmt::Labeled(_) | Stmt::While(_)
        ) {
          self.labeled_statement(&stmt.body, labels);
        } else {
          let exit = self.label();
          self.body(&stmt.body, labels, exit, Next::None);
          self.add(exit, self.current);
          self.current = self.finish(exit);
        }
      }
      Stmt::Return(stmt) => {
        match &stmt.arg {
          Some(arg) => {
            self.returned_expression(arg);
            self.function.returns.push(arg);
          }
          None => self.function.returns_nothing = true,
        }
        if let Some(label) = self.return_target {
          self.add(label, self.current);
        }
        self.end_path();
      }
      Stmt::Switch(stmt) => self.switch(stmt),
      Stmt::Throw(stmt) => {
        self.expression(&stmt.arg);
        self.end_path();
      }
      Stmt::Try(stmt) => self.try_statement(stmt),
      Stmt::While(stmt) => self.while_statement(stmt, labels),
      Stmt::With(stmt) => {
        self.expression(&stmt.obj);
        self.statement(&stmt.body);
      }
      Stmt::Debugger(_) | Stmt::Empty(_) => {}
    }
  }

  fn end_path(&mut self) {
    self.has_effects = true;
    self.current = UNREACHABLE;
  }

  fn do_while_statement(&mut self, stmt: &'a DoWhileStmt, labels: Vec<Atom>) {
    let start = self.start_loop();
    let next = self.label();
    let exit = self.label();
    self.body(&stmt.body, labels, exit, Next::Label(next));
    self.add(next, self.current);
    self.current = self.finish(next);
    let truthy = self.label();
    self.condition(&stmt.test, truthy, exit, false);
    self.repeat_label(start, truthy);
    self.finish_loop(start, exit);
  }

  fn for_statement(&mut self, stmt: &'a ForStmt, labels: Vec<Atom>) {
    match &stmt.init {
      Some(VarDeclOrExpr::Expr(init)) => self.expression(init),
      Some(VarDeclOrExpr::VarDecl(var)) => var.decls.iter().for_each(|decl| self.variable(decl)),
      None => {}
    }
    let start = self.start_loop();
    let exit = self.label();
    let next = self.label();
    if let Some(test) = &stmt.test {
      let truthy = self.label();
      self.condition(test, truthy, exit, false);
      self.current = self.finish(truthy);
    }
    self.body(&stmt.body, labels, exit, Next::Label(next));
    self.add(next, self.current);
    self.current = self.finish(next);
    if let Some(update) = &stmt.update {
      self.expression(update);
    }
    self.repeat(start, self.current);
    self.finish_loop(start, exit);
  }

  /// `for...of` and `for...in` can skip the body or repeat it.
  fn for_each(&mut self, left: &'a ForHead, right: &'a Expr, value: Assigned<'a>, body: &'a Stmt, labels: Vec<Atom>) {
    self.expression(right);
    let start = self.start_loop();
    let exit = self.label();
    self.add(exit, self.current);
    match left {
      ForHead::Pat(pat) => {
        self.pattern(pat);
        match &**pat {
          Pat::Ident(id) => {
            if let Some(id) = self.symbols.binding(self.block, id) {
              self.assignment(Place::Id(id), value);
            }
          }
          Pat::Expr(expr) => self.assignment(Place::Expr(expr), value),
          pat => self.assign_pattern(Targets::Pat(pat), value),
        }
      }
      ForHead::UsingDecl(using) => using.decls.iter().for_each(|decl| self.head(&decl.name)),
      ForHead::VarDecl(var) => var.decls.iter().for_each(|decl| self.head(&decl.name)),
    }
    self.body(body, labels, exit, start.map_or(Next::Label(exit), Next::Loop));
    self.repeat(start, self.current);
    self.finish_loop(start, exit);
  }

  /// The declaration in the head of a loop.
  fn head(&mut self, pat: &'a Pat) {
    self.declare(pat);
    self.pattern(pat);
    self.declared(pat, true);
  }

  #[inline(never)]
  fn if_statement(&mut self, mut stmt: &'a IfStmt) {
    let label = self.label();
    loop {
      let truthy = self.label();
      let falsy = self.label();
      self.condition(&stmt.test, truthy, falsy, false);
      self.current = self.finish(truthy);
      self.statement(&stmt.cons);
      self.add(label, self.current);
      self.current = self.finish(falsy);
      match stmt.alt.as_deref() {
        Some(Stmt::If(alternate)) => stmt = alternate,
        Some(alternate) => {
          self.statement(alternate);
          break;
        }
        None => break,
      }
    }
    self.add(label, self.current);
    self.current = self.finish(label);
  }

  fn switch(&mut self, stmt: &'a SwitchStmt) {
    self.expression(&stmt.discriminant);
    let (start, first_step) = (self.current, self.symbols.flow.steps.len());
    let exit = self.label();
    let switch = self.symbols.flow.switches.len();
    self.symbols.flow.switches.push(Switch {
      block: self.block,
      stmt,
    });
    let mut found = vec![];
    if matches!(stmt.discriminant.unwrap_parens(), Expr::Lit(Lit::Bool(value)) if value.value) {
      let tests = stmt.cases.iter().filter_map(|case| case.test.as_deref());
      tests.for_each(|test| self.tested(test, &mut found));
    } else {
      self.tested(&stmt.discriminant, &mut found);
    }
    self.constants(&found);
    let clause = |this: &mut Self, clauses| {
      if start == UNREACHABLE {
        return start;
      }
      let node = this.step(Event::Switch { switch, clauses }, start, UNREACHABLE);
      for (id, part) in found.iter().cloned() {
        this.symbols.flow.add_tested(id, part, node);
      }
      node
    };
    self.targets.push(Target {
      is_block: false,
      labels: vec![],
      exit,
      next: Next::None,
    });
    let mut previous = UNREACHABLE;
    let mut first = 0;
    for (index, case) in stmt.cases.iter().enumerate() {
      self.current = start;
      if let Some(test) = &case.test {
        self.expression(test);
      }
      if case.cons.is_empty() && index + 1 < stmt.cases.len() {
        self.current = previous;
        continue;
      }
      // The previous clause can continue here.
      let label = self.label_from(start, first_step);
      let entry = if found.is_empty() {
        start
      } else {
        clause(self, first..index + 1)
      };
      self.add(label, entry);
      self.add(label, previous);
      self.current = self.finish(label);
      self.statements(&case.cons);
      previous = self.current;
      first = index + 1;
    }
    self.targets.pop();
    self.add(exit, if stmt.cases.is_empty() { start } else { previous });
    if stmt.cases.iter().all(|case| case.test.is_some()) {
      let unmatched = clause(self, 0..0);
      self.add(exit, unmatched);
    }
    self.current = self.finish(exit);
  }

  fn try_statement(&mut self, stmt: &'a TryStmt) {
    let (before, first) = (self.current, self.symbols.flow.steps.len());
    let normal = self.label();
    let returned = self.label();
    let return_target = self.return_target;
    let exception_target = self.exception_target;
    if stmt.finalizer.is_some() {
      self.return_target = Some(returned);
    }
    let blocks = self.symbols.flow.thrown.len();
    let mut thrown = self.exceptions();
    self.statements(&stmt.block.stmts);
    self.add(normal, self.current);
    if let Some(handler) = &stmt.handler {
      self.current = self.finish(thrown);
      thrown = self.exceptions();
      if let Some(param) = &handler.param {
        self.declare(param);
        self.pattern(param);
      }
      self.statements(&handler.body.stmts);
      self.add(normal, self.current);
    }
    self.return_target = return_target;
    self.exception_target = exception_target;
    self.change_nested(blocks);
    let Some(finalizer) = &stmt.finalizer else {
      self.current = self.finish(normal);
      return;
    };
    let [normal, thrown, returned] = [normal, thrown, returned].map(|label| self.labels[label].paths.clone());
    let mut paths = normal.clone();
    paths.extend(&thrown);
    paths.extend(&returned);
    let label = if paths.is_empty() {
      UNREACHABLE
    } else {
      self.step(Event::Branch(paths), before, first)
    };
    self.current = label;
    self.statements(&finalizer.stmts);
    let end = self.current;
    if end == UNREACHABLE {
      return;
    }
    let last = self.symbols.flow.steps.len() - 1;
    let leave = |this: &mut Self, paths| {
      let event = Event::Reduced {
        label,
        paths,
        end,
        last,
      };
      this.step(event, before, first)
    };
    if let Some(target) = self.return_target
      && !returned.is_empty()
    {
      let node = leave(self, returned);
      self.add(target, node);
    }
    if let Some(target) = self.exception_target
      && !thrown.is_empty()
    {
      let node = leave(self, thrown);
      self.add(target, node);
    }
    self.current = if normal.is_empty() {
      UNREACHABLE
    } else {
      leave(self, normal)
    };
  }

  /// The code around a `try` statement also sees the changes that the statement does not pass on itself.
  fn change_nested(&mut self, first: usize) {
    if let Some(label) = self.exception_target
      && let Some(outer) = self.labels[label].paths.thrown.first()
    {
      let (before, blocks) = self.symbols.flow.thrown.split_at_mut(first);
      let nested = &mut before[*outer].nested;
      for block in blocks {
        nested.extend(block.by_id.keys().cloned());
      }
    }
  }

  /// The label that each assignment from here on can lead to.
  fn exceptions(&mut self) -> usize {
    let label = self.label();
    self.add(label, self.current);
    self.symbols.flow.thrown.push(Default::default());
    let index = self.symbols.flow.thrown.len() - 1;
    self.labels[label].paths.thrown.push(index);
    self.exception_target = Some(label);
    label
  }

  fn while_statement(&mut self, stmt: &'a WhileStmt, labels: Vec<Atom>) {
    let start = self.start_loop();
    let exit = self.label();
    let truthy = self.label();
    self.condition(&stmt.test, truthy, exit, false);
    self.current = self.finish(truthy);
    self.body(&stmt.body, labels, exit, start.map_or(Next::Label(truthy), Next::Loop));
    self.repeat(start, self.current);
    self.finish_loop(start, exit);
  }
}

/// Splits a chain such as `a && b && c`, which nests on the left, into its first operand and the others.
pub(super) fn left_operands(mut expr: &Expr, is_logical: bool) -> (&Expr, Vec<(BinaryOp, &Expr)>) {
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

/// Whether a condition has several parts.
fn is_logical(expr: &Expr) -> bool {
  match expr.unwrap_parens() {
    Expr::Bin(bin) => bin.op.may_short_circuit(),
    Expr::Unary(UnaryExpr {
      op: UnaryOp::Bang, arg, ..
    }) => is_logical(arg),
    _ => false,
  }
}

/// The part of an object that the key of a member names.
fn member_part(prop: &MemberProp) -> Part {
  match prop {
    MemberProp::Computed(key) => key_part(key),
    MemberProp::Ident(name) => Part::Member(name.sym.clone()),
    MemberProp::PrivateName(name) => Part::Member(private_name(name)),
  }
}

fn super_part(prop: &SuperProp) -> Part {
  match prop {
    SuperProp::Computed(key) => key_part(key),
    SuperProp::Ident(name) => Part::Member(name.sym.clone()),
  }
}

fn key_part(key: &ComputedPropName) -> Part {
  match computed_name(&key.expr) {
    MemberName::Known(name) => Part::Member(name),
    _ => Part::Computed,
  }
}

pub(super) fn is_logical_assignment(op: AssignOp) -> bool {
  matches!(op, AssignOp::AndAssign | AssignOp::NullishAssign | AssignOp::OrAssign)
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

/// The addresses of the names in type queries.
#[derive(Default)]
struct TypeQueries(Vec<usize>);

impl Visit for TypeQueries {
  // A signature is like a function of its own, so the code before it tells nothing.
  fn visit_ts_call_signature_decl(&mut self, _: &TsCallSignatureDecl) {}

  fn visit_ts_construct_signature_decl(&mut self, _: &TsConstructSignatureDecl) {}

  fn visit_ts_constructor_type(&mut self, _: &TsConstructorType) {}

  fn visit_ts_fn_type(&mut self, _: &TsFnType) {}

  fn visit_ts_index_signature(&mut self, _: &TsIndexSignature) {}

  fn visit_ts_method_signature(&mut self, _: &TsMethodSignature) {}

  fn visit_ts_type_query(&mut self, query: &TsTypeQuery) {
    if let TsTypeQueryExpr::TsEntityName(name) = &query.expr_name {
      self.0.push(address(crate::type_only::entity_root(name)));
    }
    query.visit_children_with(self);
  }
}

/// Whether an expression is `[]`.
pub(super) fn is_empty_array(expr: &Expr) -> bool {
  matches!(expr, Expr::Array(array) if array.elems.is_empty())
}

/// Whether a type is surely `never`, or surely not. Only the types behind names tell more.
fn can_be_never(ty: &TsType) -> Option<bool> {
  match super::annotations::without_parens(ty) {
    TsType::TsKeywordType(keyword) => Some(keyword.kind == TsKeywordTypeKind::TsNeverKeyword),
    TsType::TsConditionalType(_)
    | TsType::TsIndexedAccessType(_)
    | TsType::TsTypeOperator(_)
    | TsType::TsTypeQuery(_)
    | TsType::TsTypeRef(_)
    | TsType::TsUnionOrIntersectionType(_) => None,
    _ => Some(false),
  }
}
