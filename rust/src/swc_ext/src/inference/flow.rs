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

//! The order in which the code of a file runs, as a graph.
//!
//! The type of a variable can depend on earlier assignments and conditions.
//! TypeScript records the possible paths through the code first, and follows
//! them backwards when it needs the type of a variable at a position. This
//! builds the same graph, and `narrowing` follows it. Each function,
//! namespace and initialized class field has paths of its own. The body of a
//! function is only read when its result matters.

use std::collections::HashMap;
use std::ops::Range;

use swc_atoms::Atom;
use swc_ecma_ast::*;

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
  /// An element of the iterated object in `for...of`.
  Element(&'a Expr),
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

/// The paths that lead to a position.
#[derive(Clone, Default)]
pub(crate) struct Paths {
  pub nodes: Vec<Node>,
  /// The `try` blocks and handlers that can end after each of their assignments.
  pub thrown: Vec<usize>,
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
  /// A call of a function with this index that asserts something about its arguments.
  Call(&'a CallExpr, usize),
  /// The test is true or false, or, before `??` and `?.`, not nullish or nullish.
  Condition {
    test: Test<'a>,
    holds: bool,
    is_presence: bool,
  },
  /// The start of a loop. The first path enters it, the others repeat it.
  Loop(Vec<Node>),
  /// The code after `finally` continues only some of the paths into it.
  Reduced {
    label: Node,
    paths: Paths,
    /// The end of the `finally` block.
    end: Node,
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
  pub parent: usize,
}

pub(crate) struct Switch<'a> {
  pub block: usize,
  pub stmt: &'a SwitchStmt,
}

/// The paths through the body of a function.
#[derive(Default)]
pub(crate) struct FunctionFlow<'a> {
  /// The position after the last statement.
  pub end: Node,
  /// Whether a `return` has no value.
  pub returns_nothing: bool,
  pub returns: Vec<&'a Expr>,
}

type Mentions = HashMap<(usize, Id, Part), Vec<Node>>;

pub(crate) struct Graph<'a> {
  pub steps: Vec<Step<'a>>,
  pub containers: Vec<Container>,
  /// The container of the declaration of each variable.
  pub declared_in: HashMap<Id, usize>,
  pub functions: HashMap<usize, FunctionFlow<'a>>,
  /// The position of each name, member and function expression by its address.
  pub positions: HashMap<usize, Node>,
  pub patterns: Vec<Pattern<'a>>,
  pub switches: Vec<Switch<'a>>,
  /// The assignments in each `try` block or handler by their variables.
  pub thrown: Vec<HashMap<Id, Vec<Node>>>,
  assigned: Mentions,
  tested: Mentions,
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
      containers: vec![],
      declared_in: HashMap::new(),
      functions: HashMap::new(),
      positions: HashMap::new(),
      patterns: vec![],
      switches: vec![],
      thrown: vec![],
      assigned: HashMap::new(),
      tested: HashMap::new(),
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
    self.containers.push(Container { outer, parent });
    self.add_step(Event::Start, block, self.containers.len() - 1, UNREACHABLE, UNREACHABLE)
  }

  pub fn add_step(&mut self, event: Event<'a>, block: usize, container: usize, before: Node, bound: Node) -> Node {
    let node = self.steps.len();
    let is_linear = |event: &Event| matches!(event, Event::Assignment { .. } | Event::Call(..));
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

  /// Record that a condition tests a variable.
  pub fn add_tested(&mut self, id: Id, part: Part, node: Node) {
    let container = self.steps[node].container;
    if part != Part::All {
      self.tested.entry((container, id.clone(), part)).or_default().push(node);
    }
    let nodes = self.tested.entry((container, id, Part::All)).or_default();
    if nodes.last() != Some(&node) {
      nodes.push(node);
    }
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

  fn is_tested(&self, container: usize, (id, path): &Reference, range: Range<Node>) -> bool {
    let has = |part| {
      let nodes = self.tested.get(&(container, id.clone(), part));
      nodes.is_some_and(|nodes| !nodes_in(nodes, &range).is_empty())
    };
    match path.first() {
      Some(name) => has(Part::Member(name.clone())) || has(Part::Computed),
      None => has(Part::All),
    }
  }

  /// The step before this one, or before the statement that it completes, if it does not affect a variable. An assignment to it in the same sequence comes first.
  pub fn previous(&self, node: Node, reference: &Reference) -> Option<Node> {
    let step = &self.steps[node];
    let range = match step.event {
      Event::Assignment { .. } | Event::Call(..) => {
        let is_before = |other: Node| self.steps[other].sequence == step.sequence;
        let assigned = self.last_assigned(step.container, reference, step.sequence..node + 1, is_before);
        return match assigned {
          Some(assignment) if assignment == node => None,
          Some(assignment) => Some(assignment),
          None => Some(step.head),
        };
      }
      Event::Branch(_) | Event::Reduced { .. } => step.bound..node,
      Event::Condition { .. } | Event::Switch { .. } => node..node + 1,
      Event::Loop(_) => node + 1..step.bound,
      Event::Start | Event::Unreachable => return None,
    };
    let is_affected = self.is_tested(step.container, reference, range.clone())
      || self.last_assigned(step.container, reference, range, |_| true).is_some();
    (!is_affected).then_some(step.before)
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

/// The part of a sorted list that is in a range.
fn nodes_in<'a>(nodes: &'a [Node], range: &Range<Node>) -> &'a [Node] {
  let start = nodes.partition_point(|node| *node < range.start);
  let end = nodes.partition_point(|node| *node < range.end);
  &nodes[start..end]
}
