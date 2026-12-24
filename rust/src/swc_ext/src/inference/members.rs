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
//! functions, e.g. `F[k] = 1`, with the names that TypeScript knows from
//! their types.

use std::collections::{HashMap, HashSet};

use swc_common::{BytePos, Spanned};
use swc_ecma_ast::*;
use swc_ecma_utils::find_pat_ids;
use swc_ecma_visit::{Visit, VisitWith};

use super::builder::{Builder, Declaration};
use super::declarations::{FunctionBody, Names, TypeName};
use super::flow::NestedFunction;
use crate::symbols::Symbols;

/// Finds the paths through a program and the declarations in it. `functions` has the addresses of the functions whose bodies
/// are read, too, and then `Operands` has the parts of the code whose types something asks for later.
pub(crate) fn read_program<'a>(
  symbols: &mut Symbols<'a>,
  body: &'a [ModuleItem],
  functions: Option<&HashSet<usize>>,
) -> Vec<Declaration<'a>> {
  symbols.flow.operands = functions.is_some().then(Default::default);
  symbols.inference.last_assignments = last_assignments(body);
  let mut builder = Builder::new(symbols, 0);
  builder.program(body);
  let declarations = builder.declarations;
  symbols.flow_types.set_work(symbols.flow.steps.len());
  if let Some(functions) = functions {
    symbols.read_nested_functions(functions);
    symbols.flow_types.set_work(symbols.flow.steps.len());
  }
  declarations
}

/// Reads the declarations of a program and records each computed member. Types only matter if there is one, or if `is_typed`
/// tells that something else needs them.
pub(crate) fn find_members<'a>(symbols: &mut Symbols<'a>, declarations: &[Declaration<'a>], is_typed: bool) {
  if !is_typed
    && !declarations
      .iter()
      .any(|declaration| matches!(declaration, Declaration::Key(..)))
  {
    return;
  }
  for declaration in declarations {
    let Declaration::Key(scope, key) = declaration else {
      symbols.read_declaration(declaration);
      continue;
    };
    symbols.add_computed_static(*scope);
    match symbols.request(|symbols| symbols.names(key.block, key.expr)) {
      Names::Known(name) => symbols.add_static(*scope, name),
      Names::None => {}
      Names::OneOf(names) => {
        // A class member can have a name of any type, which declares nothing. An assignment to one of several names is only valid if they exist or if TypeScript knows more about the type.
        if key.is_assigned {
          names
            .into_iter()
            .for_each(|name| symbols.add_possible_static(*scope, name));
        }
      }
      Names::Unknown => symbols.add_unknown_static(*scope),
    }
  }
}

impl<'a> Symbols<'a> {
  /// Read the bodies of some functions, from the outer ones to the ones in them.
  fn read_nested_functions(&mut self, functions: &HashSet<usize>) {
    while let Some(function) = self
      .flow
      .operands
      .as_mut()
      .and_then(|operands| operands.functions.pop())
    {
      let NestedFunction {
        mut block,
        body,
        params,
        receiver,
      } = function;
      if !functions.contains(&body.address()) {
        continue;
      }
      // An arrow function has the receiver of the code around it.
      if !matches!(body, FunctionBody::Arrow(_)) {
        let receiver = match body.receiver() {
          Some(annotation) => {
            annotation.and_then(|annotation| self.request(|symbols| symbols.type_of(block, annotation)))
          }
          None => receiver,
        };
        block = self.receiver_scope(block, receiver);
      }
      for param in params.iter().flat_map(|params| &params.params) {
        let name = TypeName::Parameter(block, param.constraint.as_deref());
        self.inference.type_names.entry(param.name.to_id()).or_insert(name);
      }
      self.read_function(block, body);
    }
  }
}

/// For each variable the end of the last statement that assigns it. The end of the file stands for an assignment in another function.
fn last_assignments(body: &[ModuleItem]) -> HashMap<Id, BytePos> {
  let mut assignments = Assignments::default();
  body.visit_with(&mut assignments);
  let mut last = HashMap::new();
  for assignment in assignments.found {
    let declaration = assignments.declared.get(&assignment.id);
    let position = match declaration {
      Some((function, start)) if *function == assignment.function => {
        let mut position = assignment.position;
        let mut statement = assignment.statement;
        while let Some(index) = statement {
          let (parent, span) = assignments.statements[index];
          if span.lo > *start {
            position = span.hi;
          }
          statement = parent;
        }
        position
      }
      _ => BytePos(u32::MAX),
    };
    let known = last.entry(assignment.id).or_insert(position);
    *known = position.max(*known);
  }
  last
}

struct Assignment {
  id: Id,
  function: usize,
  position: BytePos,
  statement: Option<usize>,
}

#[derive(Default)]
struct Assignments {
  /// The function and the position of each declaration.
  declared: HashMap<Id, (usize, BytePos)>,
  found: Vec<Assignment>,
  function: usize,
  functions: usize,
  /// The innermost statement.
  statement: Option<usize>,
  /// Each statement and the one around it.
  statements: Vec<(Option<usize>, swc_common::Span)>,
}

impl Assignments {
  fn add(&mut self, id: &Ident) {
    self.found.push(Assignment {
      id: id.to_id(),
      function: self.function,
      position: id.span.lo,
      statement: self.statement,
    });
  }

  fn add_target(&mut self, target: &Expr) {
    if let Expr::Ident(id) = crate::type_only::value_expr(target) {
      self.add(id);
    }
  }

  fn declare(&mut self, pat: &Pat) {
    for id in find_pat_ids::<_, Ident>(pat) {
      self.declared.insert(id.to_id(), (self.function, id.span.lo));
    }
  }

  fn in_function(&mut self, visit: impl FnOnce(&mut Self)) {
    self.functions += 1;
    let function = std::mem::replace(&mut self.function, self.functions);
    visit(self);
    self.function = function;
  }
}

impl Visit for Assignments {
  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    self.in_function(|this| {
      arrow.params.iter().for_each(|pat| this.declare(pat));
      arrow.visit_children_with(this);
    });
  }

  fn visit_assign_expr(&mut self, assign: &AssignExpr) {
    assign.visit_children_with(self);
    match &assign.left {
      AssignTarget::Pat(pat) => {
        for id in find_pat_ids::<_, Ident>(pat) {
          self.add(&id);
        }
      }
      AssignTarget::Simple(SimpleAssignTarget::Ident(id)) => self.add(id),
      AssignTarget::Simple(SimpleAssignTarget::Paren(e)) => self.add_target(&e.expr),
      AssignTarget::Simple(SimpleAssignTarget::TsAs(e)) => self.add_target(&e.expr),
      AssignTarget::Simple(SimpleAssignTarget::TsNonNull(e)) => self.add_target(&e.expr),
      AssignTarget::Simple(SimpleAssignTarget::TsSatisfies(e)) => self.add_target(&e.expr),
      AssignTarget::Simple(SimpleAssignTarget::TsTypeAssertion(e)) => self.add_target(&e.expr),
      AssignTarget::Simple(_) => {}
    }
  }

  /// Other modules can only read an exported variable, but TypeScript treats it as one that changes.
  fn visit_export_named_specifier(&mut self, specifier: &ExportNamedSpecifier) {
    if let ModuleExportName::Ident(id) = &specifier.orig {
      self.in_function(|this| this.add(id));
    }
  }

  fn visit_for_head(&mut self, head: &ForHead) {
    head.visit_children_with(self);
    if let ForHead::Pat(pat) = head {
      match &**pat {
        Pat::Expr(expr) => self.add_target(expr),
        pat => find_pat_ids::<_, Ident>(pat).iter().for_each(|id| self.add(id)),
      }
    }
  }

  fn visit_function(&mut self, function: &Function) {
    self.in_function(|this| {
      function.params.iter().for_each(|param| this.declare(&param.pat));
      function.visit_children_with(this);
    });
  }

  fn visit_stmt(&mut self, stmt: &Stmt) {
    // A block has no end of its own.
    let is_counted = !matches!(
      stmt,
      Stmt::Block(_) | Stmt::Labeled(_) | Stmt::Return(_) | Stmt::Throw(_)
    );
    let parent = self.statement;
    if is_counted {
      self.statements.push((parent, stmt.span()));
      self.statement = Some(self.statements.len() - 1);
    }
    stmt.visit_children_with(self);
    self.statement = parent;
  }

  fn visit_update_expr(&mut self, update: &UpdateExpr) {
    update.visit_children_with(self);
    self.add_target(&update.arg);
  }

  fn visit_var_declarator(&mut self, decl: &VarDeclarator) {
    self.declare(&decl.name);
    decl.visit_children_with(self);
  }
}
