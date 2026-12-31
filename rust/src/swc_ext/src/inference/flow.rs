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

//! The order in which the code of a file runs, as a graph.
//!
//! The type of a variable can depend on earlier assignments and conditions.
//! TypeScript records the possible paths through the code first, and follows
//! them backwards when it needs the type of a variable at a position. This
//! builds the same graph, and `narrowing` follows it. Each function,
//! namespace and initialized class field has paths of its own. The body of a
//! function is only read when its result matters.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::contexts::{Call, Destination};
use super::declarations::FunctionBody;
use super::receivers::Receiver;
use super::types::Type;

/// An index in the graph.
pub(crate) type Node = usize;

pub(crate) const UNREACHABLE: Node = 0;

/// The part of a variable that code assigns or tests.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Part {
  /// The variable itself. For a test, this includes all of its members.
  All,
  /// A member whose name depends on a type.
  Computed,
  Member(Atom),
}

/// A variable or a member of one, such as `k` or `K.key`.
pub(crate) type Reference = (Id, Vec<Atom>);

/// What an assignment writes.
#[derive(Clone)]
pub(crate) enum Place<'a> {
  Expr(&'a Expr),
  Id(Id),
  Member(&'a MemberExpr),
}

/// The value that an assignment writes.
#[derive(Clone, Copy)]
pub(crate) enum Assigned<'a> {
  /// `a += b` or `a++`, which depends on the previous value.
  Compound,
  /// The value of a declaration.
  Declared,
  /// `delete a.b`.
  Deleted,
  /// An element of the iterated object in `for...of`, or in `for await`.
  Element(&'a Expr, bool),
  /// A key in `for...in`.
  Key,
  /// A part of the pattern with this index. The address identifies the target.
  Pattern(usize, usize),
  Value(&'a Expr),
}

/// The targets of `[a, b.c] = value`.
#[derive(Clone, Copy)]
pub(crate) enum Targets<'a> {
  Assign(&'a AssignTargetPat),
  Pat(&'a Pat),
}

pub(crate) struct Pattern<'a> {
  pub block: usize,
  pub targets: Targets<'a>,
  pub value: Assigned<'a>,
}

#[derive(Clone, Copy)]
pub(crate) enum Test<'a> {
  /// `a ||= b` as a condition.
  Assign(&'a AssignExpr),
  Expr(&'a Expr),
  /// The left side of a logical assignment.
  Target(&'a SimpleAssignTarget),
}

/// Code that adds elements to an array.
#[derive(Clone, Copy)]
pub(crate) enum Mutation<'a> {
  Assign(&'a MemberExpr, &'a Expr),
  Call(&'a Expr, &'a [ExprOrSpread]),
}

/// The paths that lead to a position.
#[derive(Clone, Default)]
pub(crate) struct Paths {
  pub nodes: Vec<Node>,
  /// The `try` blocks and handlers that can end after each of their assignments.
  pub thrown: Vec<usize>,
}

/// The assignments in a `try` block or a handler, but not the ones in the `try` statements there.
#[derive(Default)]
pub(crate) struct Thrown {
  pub all: Vec<Node>,
  pub by_id: HashMap<Id, Vec<Node>>,
  /// The variables that a `try` statement there changes. Their types can be new at each of the assignments.
  pub nested: HashSet<Id>,
}

impl Thrown {
  pub fn nodes(&self, id: &Id) -> &[Node] {
    if self.nested.contains(id) {
      return &self.all;
    }
    self.by_id.get(id).map_or(&[], Vec::as_slice)
  }
}

impl Paths {
  pub fn extend(&mut self, other: &Paths) {
    self.nodes.extend(&other.nodes);
    self.thrown.extend(&other.thrown);
  }

  pub fn is_empty(&self) -> bool {
    self.nodes.is_empty()
  }
}

#[derive(Clone)]
pub(crate) enum Event<'a> {
  Assignment {
    target: Place<'a>,
    value: Assigned<'a>,
  },
  /// Paths join, e.g. after `if`.
  Branch(Paths),
  /// A call that can assert something, and the function if it does.
  Call(Call<'a>, Option<usize>),
  /// The test is true or false, or, before `??` and `?.`, not nullish or nullish.
  Condition {
    test: Test<'a>,
    holds: bool,
    is_presence: bool,
  },
  /// A call that never returns.
  Ended,
  /// `a.push(b)`, `a.unshift(b)` or `a[0] = b` for a variable that starts with `[]`.
  Mutation(Mutation<'a>),
  /// The start of a loop. The first path enters it, the others repeat it.
  Loop(Vec<Node>),
  /// The code after `finally` continues only some of the paths into it.
  Reduced {
    label: Node,
    paths: Paths,
    /// The end of the `finally` block.
    end: Node,
    /// The last step of the block. A loop can end before its body.
    last: Node,
  },
  Start,
  /// One of these clauses matches, or none if the range is empty.
  Switch {
    switch: usize,
    clauses: Range<usize>,
  },
  Unreachable,
}

pub(crate) struct Step<'a> {
  pub event: Event<'a>,
  pub block: usize,
  pub container: usize,
  /// The previous step. For a branch, the one before the whole statement.
  pub before: Node,
  /// The step before a sequence of assignments and calls.
  pub head: Node,
  /// The first step of the statement that a branch completes. For a loop, the end of its statement.
  bound: Node,
  /// Whether another assignment or call directly follows in the same sequence.
  is_continued: bool,
  /// The first step of the sequence of assignments and calls without a branch.
  sequence: Node,
}

/// Code with paths of its own.
pub(crate) struct Container {
  /// Where a function expression is created. It knows the variables that cannot change afterwards.
  pub outer: Option<Node>,
  /// Whether it belongs to an arrow function, which has the receiver of the code around it.
  pub is_arrow: bool,
  pub parent: usize,
}

pub(crate) struct Switch<'a> {
  pub block: usize,
  pub stmt: &'a SwitchStmt,
}

/// A function in the code that was read.
pub(crate) struct NestedFunction<'a> {
  pub block: usize,
  pub body: FunctionBody<'a>,
  /// The type parameters of the class around it.
  pub params: Option<&'a TsTypeParamDecl>,
  /// The type of `this`, unless the function belongs to the `this` around it.
  pub receiver: Option<Type>,
}

/// The parts of the code whose types something asks for later.
#[derive(Default)]
pub(crate) struct Operands<'a> {
  /// The objects and the computed keys of members by their addresses, and their scopes.
  pub expressions: HashMap<usize, (usize, &'a Expr)>,
  /// The functions whose bodies nothing has read yet.
  pub functions: Vec<NestedFunction<'a>>,
}

/// The paths through the body of a function.
#[derive(Default)]
pub(crate) struct FunctionFlow<'a> {
  /// The position after the last statement.
  pub end: Node,
  /// The position after a constructor, also after each `return`.
  pub exit: Node,
  /// Whether a `return` has no value.
  pub returns_nothing: bool,
  pub returns: Vec<&'a Expr>,
  pub yields: Vec<Yield<'a>>,
}

/// `yield` in a generator, and where its result goes, if that place has a type.
#[derive(Clone)]
pub(crate) struct Yield<'a> {
  pub expr: &'a YieldExpr,
  pub destination: Option<Rc<Destination<'a>>>,
}

type Mentions = HashMap<(usize, Id, Part), Vec<Node>>;

pub(crate) struct Graph<'a> {
  pub steps: Vec<Step<'a>>,
  /// Where the results of functions such as the one in `(() => [1])()` go, by the addresses of the functions, and their scopes.
  pub called_places: HashMap<usize, (usize, Rc<Destination<'a>>)>,
  /// The addresses of `this` in constructors and static blocks, but not in the functions there.
  pub constructing: HashSet<usize>,
  pub containers: Vec<Container>,
  /// The container of the declaration of each variable.
  pub declared_in: HashMap<Id, usize>,
  /// The calls that never return.
  ended: Vec<Node>,
  pub functions: HashMap<usize, FunctionFlow<'a>>,
  /// The function expressions and the methods of object literals by their addresses. Only these can have the result `never`
  /// without an expression of this type.
  pub function_expressions: HashSet<usize>,
  /// The generator around each `yield` by the address of that expression.
  pub generators: HashMap<usize, FunctionBody<'a>>,
  /// Where the function expressions with parameters without a type go, by their addresses, and their scopes.
  pub function_places: HashMap<usize, (usize, Rc<Destination<'a>>)>,
  /// Only code with constant enums needs them.
  pub operands: Option<Operands<'a>>,
  /// The position of each name, member and function expression by its address.
  pub positions: HashMap<usize, Node>,
  pub patterns: Vec<Pattern<'a>>,
  /// The calls in each container whose functions nothing has looked up yet, because this needs types.
  pub pending: HashMap<usize, Vec<Node>>,
  /// What `this` stands for, by the addresses of the functions, of `this`, of `super.a` and of names such as `#a`.
  pub receivers: HashMap<usize, Receiver<'a>>,
  pub switches: Vec<Switch<'a>>,
  pub thrown: Vec<Thrown>,
  assigned: Mentions,
  /// The variables that the value of each constant in a condition tests.
  constants: HashMap<Id, HashSet<Id>>,
  /// The constants that stand for a condition about a variable, such as `const isX = k === "x"`.
  dependents: HashMap<(Id, Part), Vec<Id>>,
  tested: Mentions,
  /// The conditions that use a constant about a variable, for the variables that something reads.
  tested_by_constants: HashMap<(usize, Id, Part), Rc<[Node]>>,
  /// The same for a list of constants, which many variables can share.
  tested_constants: HashMap<(usize, Vec<Id>), Rc<[Node]>>,
}

impl Default for Graph<'_> {
  fn default() -> Self {
    let unreachable = Step {
      event: Event::Unreachable,
      block: 0,
      container: 0,
      before: UNREACHABLE,
      head: UNREACHABLE,
      bound: UNREACHABLE,
      is_continued: false,
      sequence: UNREACHABLE,
    };
    Self {
      steps: vec![unreachable],
      constructing: HashSet::new(),
      containers: vec![],
      declared_in: HashMap::new(),
      ended: vec![],
      functions: HashMap::new(),
      function_expressions: HashSet::new(),
      called_places: HashMap::new(),
      function_places: HashMap::new(),
      operands: None,
      generators: HashMap::new(),
      positions: HashMap::new(),
      patterns: vec![],
      pending: HashMap::new(),
      receivers: HashMap::new(),
      switches: vec![],
      thrown: vec![],
      assigned: HashMap::new(),
      constants: HashMap::new(),
      dependents: HashMap::new(),
      tested: HashMap::new(),
      tested_by_constants: HashMap::new(),
      tested_constants: HashMap::new(),
    }
  }
}

/// The address of a part of the program, which identifies it.
pub(crate) fn address<T>(node: &T) -> usize {
  std::ptr::from_ref(node) as usize
}

impl<'a> Graph<'a> {
  /// Record that a step assigns a variable, or that a call can narrow it.
  pub fn add_assigned(&mut self, id: Id, part: Part, node: Node) {
    let container = self.steps[node].container;
    self.assigned.entry((container, id, part)).or_default().push(node);
  }

  pub fn add_container(&mut self, block: usize, outer: Option<Node>, parent: usize) -> Node {
    self.containers.push(Container {
      outer,
      is_arrow: false,
      parent,
    });
    self.add_step(Event::Start, block, self.containers.len() - 1, UNREACHABLE, UNREACHABLE)
  }

  pub fn add_step(&mut self, event: Event<'a>, block: usize, container: usize, before: Node, bound: Node) -> Node {
    let node = self.steps.len();
    let is_linear = |event: &Event| matches!(event, Event::Assignment { .. } | Event::Call(..) | Event::Mutation(_));
    let previous = &mut self.steps[before];
    let (mut head, mut sequence) = (before, node);
    // Several paths can start after the same step, e.g. in a loop and after it. Only one of them continues the sequence.
    if is_linear(&event) && is_linear(&previous.event) && !previous.is_continued {
      previous.is_continued = true;
      (head, sequence) = (previous.head, previous.sequence);
    }
    self.steps.push(Step {
      event,
      block,
      container,
      before,
      head,
      bound,
      is_continued: false,
      sequence,
    });
    node
  }

  /// Mark a call that never returns.
  pub fn end_path(&mut self, call: Node) {
    self.steps[call].event = Event::Ended;
    let position = self.ended.partition_point(|node| *node < call);
    self.ended.insert(position, call);
  }

  /// The step before the assignments and calls that lead to a step, or the last call there that never returns.
  pub fn head(&self, node: Node) -> Node {
    let step = &self.steps[node];
    let mut ended = nodes_in(&self.ended, &(step.sequence..node)).iter().copied();
    let ended = ended.rfind(|ended| self.steps[*ended].sequence == step.sequence);
    ended.unwrap_or(step.head)
  }

  /// Record that a condition tests a variable.
  pub fn add_tested(&mut self, id: Id, part: Part, node: Node) {
    let container = self.steps[node].container;
    for part in with_all(part) {
      let nodes = self.tested.entry((container, id.clone(), part)).or_default();
      if nodes.last() != Some(&node) {
        nodes.push(node);
      }
    }
  }

  /// Record that the value of a constant tests variables.
  pub fn add_constant(&mut self, constant: &Id, tested: Vec<(Id, Part)>) {
    for (id, part) in tested {
      for part in with_all(part) {
        let constants = self.dependents.entry((id.clone(), part)).or_default();
        if constants.last() != Some(constant) {
          constants.push(constant.clone());
        }
      }
      self.constants.entry(constant.clone()).or_default().insert(id);
    }
  }

  /// Whether the value of a constant still has to be read. Each one is read once, however many conditions use it.
  pub fn is_new_constant(&mut self, constant: &Id) -> bool {
    let is_new = !self.constants.contains_key(constant);
    self.constants.entry(constant.clone()).or_default();
    is_new
  }

  /// The variables that an expression tests, including the ones behind constants.
  pub fn tested_variables(&self, tested: Vec<(Id, Part)>) -> HashSet<Id> {
    let mut next: Vec<_> = tested.into_iter().map(|(id, _)| id).collect();
    let mut found = HashSet::new();
    while let Some(id) = next.pop() {
      if !found.contains(&id) {
        next.extend(self.constants.get(&id).into_iter().flatten().cloned());
        found.insert(id);
      }
    }
    found
  }

  /// The number of entries for the variables in conditions.
  #[cfg(test)]
  pub fn mentions(&self) -> usize {
    let tested: usize = self.tested.values().map(Vec::len).sum();
    let dependents: usize = self.dependents.values().map(Vec::len).sum();
    tested + dependents
  }

  pub fn finish_loop(&mut self, node: Node) {
    self.steps[node].bound = self.steps.len();
  }

  /// The last assignment in a range that can change a variable or its member, and that a function accepts.
  fn last_assigned(
    &self,
    container: usize,
    (id, path): &Reference,
    range: Range<Node>,
    accepts: impl Fn(Node) -> bool,
  ) -> Option<Node> {
    let last = |part| {
      let nodes = self.assigned.get(&(container, id.clone(), part))?;
      nodes_in(nodes, &range).iter().copied().rfind(|node| accepts(*node))
    };
    let last_of_all = last(Part::All);
    match path.first() {
      Some(name) => last_of_all
        .max(last(Part::Member(name.clone())))
        .max(last(Part::Computed)),
      None => last_of_all,
    }
  }

  /// The conditions that use a constant about a variable. Nothing adds steps to a container that something reads.
  fn constant_conditions(&mut self, key: &(usize, Id, Part)) -> Rc<[Node]> {
    if let Some(nodes) = self.tested_by_constants.get(key) {
      return nodes.clone();
    }
    let (container, id, part) = key;
    let mut found = HashSet::new();
    let mut next: Vec<&Id> = self
      .dependents
      .get(&(id.clone(), part.clone()))
      .into_iter()
      .flatten()
      .collect();
    while let Some(constant) = next.pop() {
      if found.insert(constant) {
        next.extend(
          self
            .dependents
            .get(&(constant.clone(), Part::All))
            .into_iter()
            .flatten(),
        );
      }
    }
    let mut constants: Vec<Id> = found.into_iter().cloned().collect();
    constants.sort_unstable();
    let shared = (*container, constants);
    let nodes = match self.tested_constants.get(&shared) {
      Some(nodes) => nodes.clone(),
      None => {
        let mentions = shared.1.iter().map(|id| (*container, id.clone(), Part::All));
        let mut nodes: Vec<Node> = mentions
          .filter_map(|mention| self.tested.get(&mention))
          .flatten()
          .copied()
          .collect();
        nodes.sort_unstable();
        nodes.dedup();
        let nodes: Rc<[Node]> = nodes.into();
        self.tested_constants.insert(shared, nodes.clone());
        nodes
      }
    };
    self.tested_by_constants.insert(key.clone(), nodes.clone());
    nodes
  }

  fn is_tested(&mut self, container: usize, (id, path): &Reference, range: Range<Node>) -> bool {
    let mut has = |part| {
      let key = (container, id.clone(), part);
      let is_tested = |nodes: &[Node]| !nodes_in(nodes, &range).is_empty();
      self.tested.get(&key).is_some_and(|nodes| is_tested(nodes)) || is_tested(&self.constant_conditions(&key))
    };
    match path.first() {
      Some(name) => has(Part::Member(name.clone())) || has(Part::Computed),
      None => has(Part::All),
    }
  }

  /// The step before this one, or before the statement that it completes, if it does not affect a variable. An assignment to it in the same sequence comes first.
  pub fn previous(&mut self, node: Node, reference: &Reference) -> Option<Node> {
    let step = &self.steps[node];
    let range = match step.event {
      Event::Assignment { .. } | Event::Call(..) | Event::Mutation(_) => {
        let is_before = |other: Node| self.steps[other].sequence == step.sequence;
        let assigned = self.last_assigned(step.container, reference, step.sequence..node + 1, is_before);
        return match assigned {
          Some(assignment) if assignment == node => None,
          Some(assignment) => Some(assignment.max(self.head(node))),
          None => Some(self.head(node)),
        };
      }
      Event::Branch(_) | Event::Reduced { .. } => step.bound..node,
      Event::Condition { .. } | Event::Switch { .. } => node..node + 1,
      Event::Loop(_) => node + 1..step.bound,
      Event::Ended | Event::Start | Event::Unreachable => return None,
    };
    let (container, before) = (step.container, step.before);
    let is_affected = self
      .last_assigned(container, reference, range.clone(), |_| true)
      .is_some()
      || self.is_tested(container, reference, range);
    (!is_affected).then_some(before)
  }
}

/// The variable or member that an expression refers to. TypeScript does not look through a type assertion.
pub(crate) fn reference_expr(mut expr: &Expr) -> &Expr {
  loop {
    expr = match expr {
      Expr::Paren(e) => &e.expr,
      Expr::TsNonNull(e) => &e.expr,
      _ => return expr,
    };
  }
}

/// A member is also a part of the whole variable.
fn with_all(part: Part) -> impl Iterator<Item = Part> {
  let other = (part != Part::All).then_some(part);
  other.into_iter().chain([Part::All])
}

/// The part of a sorted list that is in a range.
fn nodes_in<'a>(nodes: &'a [Node], range: &Range<Node>) -> &'a [Node] {
  let start = nodes.partition_point(|node| *node < range.start);
  let end = nodes.partition_point(|node| *node < range.end);
  &nodes[start..end]
}
