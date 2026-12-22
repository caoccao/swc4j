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

//! Keeps functions in their blocks.
//!
//! Outside of strict mode, a function in a block also becomes a variable of
//! the function around it, unless a lexical declaration between them has the
//! same name:
//!
//! ```js
//! function g() {
//!   { let f = 1; { function f() {} } }
//!   return f; // Not the function.
//! }
//! ```
//!
//! The scope analysis of SWC does not know this exception. References in the
//! block would refer to the `let` variable, which SWC also renames, so that
//! nothing keeps the function in its block. So it becomes
//! `let f = function() {}` first, which means the same.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::DUMMY_SP;
use swc_ecma_ast::*;
use swc_ecma_utils::find_pat_ids;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

/// Returns whether the program changed. The names of an ES module are right, because it is strict.
pub(super) fn keep_in_blocks(program: &mut Program) -> bool {
  let is_es_declaration = |item: &ModuleItem| {
    matches!(item, ModuleItem::ModuleDecl(declaration)
      if !matches!(declaration, ModuleDecl::TsExportAssignment(_) | ModuleDecl::TsImportEquals(_)))
  };
  if matches!(program, Program::Module(module) if module.body.iter().any(is_es_declaration)) {
    return false;
  }
  let mut functions = BlockFunctions::default();
  program.visit_mut_with(&mut functions);
  functions.has_changes
}

#[derive(Default)]
struct BlockFunctions {
  has_changes: bool,
  /// The number of blocks around the current one in the same function that declare a name.
  lexical: HashMap<Atom, usize>,
}

impl BlockFunctions {
  /// Whether a declaration of the same name around the block keeps the function in it.
  fn is_blocked(&self, stmt: &Stmt) -> bool {
    matches!(stmt, Stmt::Decl(Decl::Fn(function))
      if !function.declare
        && function.function.body.is_some()
        && self.lexical.get(&function.ident.sym).is_some_and(|count| *count > 0))
  }

  /// The body of a function starts without the declarations around it.
  fn in_function(&mut self, visit: impl FnOnce(&mut Self)) {
    let parent = std::mem::take(&mut self.lexical);
    visit(self);
    self.lexical = parent;
  }

  fn with_names(&mut self, names: Vec<Id>, visit: impl FnOnce(&mut Self)) {
    for (name, _) in &names {
      *self.lexical.entry(name.clone()).or_default() += 1;
    }
    visit(self);
    for (name, _) in &names {
      if let Some(count) = self.lexical.get_mut(name) {
        *count -= 1;
      }
    }
  }
}

/// The names that statements declare for their block, so without `var`.
fn lexical_names<'a>(stmts: impl IntoIterator<Item = &'a Stmt>) -> Vec<Id> {
  let mut names = vec![];
  for stmt in stmts {
    match stmt {
      Stmt::Decl(Decl::Class(class)) => names.push(class.ident.to_id()),
      Stmt::Decl(Decl::Fn(function)) => names.push(function.ident.to_id()),
      Stmt::Decl(Decl::Using(using)) => names.extend(find_pat_ids::<_, Id>(&using.decls)),
      Stmt::Decl(Decl::Var(var)) if var.kind != VarDeclKind::Var => names.extend(find_pat_ids::<_, Id>(&var.decls)),
      _ => {}
    }
  }
  names
}

fn head_names(head: &ForHead) -> Vec<Id> {
  match head {
    ForHead::UsingDecl(using) => find_pat_ids(&using.decls),
    ForHead::VarDecl(var) if var.kind != VarDeclKind::Var => find_pat_ids(&var.decls),
    _ => vec![],
  }
}

/// `let f = function() {}`. The function gets its name from the variable.
fn declare(function: FnDecl) -> Stmt {
  let span = function.function.span;
  let init = Expr::Fn(FnExpr {
    ident: None,
    function: function.function,
  });
  VarDecl {
    span,
    kind: VarDeclKind::Let,
    decls: vec![VarDeclarator {
      span: DUMMY_SP,
      name: function.ident.into(),
      init: Some(Box::new(init)),
      definite: false,
    }],
    ..Default::default()
  }
  .into()
}

impl VisitMut for BlockFunctions {
  noop_visit_mut_type!();

  fn visit_mut_arrow_expr(&mut self, arrow: &mut ArrowExpr) {
    self.in_function(|this| arrow.visit_mut_children_with(this));
  }

  fn visit_mut_block_stmt(&mut self, block: &mut BlockStmt) {
    let names = lexical_names(&block.stmts);
    if block.stmts.iter().any(|stmt| self.is_blocked(stmt)) {
      self.has_changes = true;
      // The functions exist before the first statement, and the last one with a name counts.
      let (functions, others): (Vec<_>, Vec<_>) = std::mem::take(&mut block.stmts)
        .into_iter()
        .partition(|stmt| self.is_blocked(stmt));
      let mut declared = HashSet::new();
      for stmt in functions.into_iter().rev() {
        if let Stmt::Decl(Decl::Fn(function)) = stmt
          && declared.insert(function.ident.sym.clone())
        {
          block.stmts.push(declare(function));
        }
      }
      block.stmts.reverse();
      block.stmts.extend(others);
    }
    self.with_names(names, |this| block.visit_mut_children_with(this));
  }

  fn visit_mut_catch_clause(&mut self, clause: &mut CatchClause) {
    // A variable can have the name of a simple parameter.
    let names = match &clause.param {
      Some(Pat::Ident(_)) | None => vec![],
      Some(pat) => find_pat_ids(pat),
    };
    self.with_names(names, |this| clause.visit_mut_children_with(this));
  }

  fn visit_mut_class(&mut self, class: &mut Class) {
    self.in_function(|this| class.visit_mut_children_with(this));
  }

  fn visit_mut_for_in_stmt(&mut self, stmt: &mut ForInStmt) {
    self.with_names(head_names(&stmt.left), |this| stmt.visit_mut_children_with(this));
  }

  fn visit_mut_for_of_stmt(&mut self, stmt: &mut ForOfStmt) {
    self.with_names(head_names(&stmt.left), |this| stmt.visit_mut_children_with(this));
  }

  fn visit_mut_for_stmt(&mut self, stmt: &mut ForStmt) {
    let names = match &stmt.init {
      Some(VarDeclOrExpr::VarDecl(var)) if var.kind != VarDeclKind::Var => find_pat_ids(&var.decls),
      _ => vec![],
    };
    self.with_names(names, |this| stmt.visit_mut_children_with(this));
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    self.in_function(|this| function.visit_mut_children_with(this));
  }

  fn visit_mut_if_stmt(&mut self, stmt: &mut IfStmt) {
    // `if (a) function f() {}` has a block of its own.
    for branch in std::iter::once(&mut stmt.cons).chain(&mut stmt.alt) {
      if self.is_blocked(branch) {
        let function = std::mem::take(&mut **branch);
        **branch = Stmt::Block(BlockStmt {
          stmts: vec![function],
          ..Default::default()
        });
      }
    }
    stmt.visit_mut_children_with(self);
  }

  /// The functions of a `switch` statement stay, because `let` would not work for the other cases.
  fn visit_mut_switch_stmt(&mut self, stmt: &mut SwitchStmt) {
    stmt.discriminant.visit_mut_with(self);
    let names = lexical_names(stmt.cases.iter().flat_map(|case| &case.cons));
    self.with_names(names, |this| stmt.cases.visit_mut_with(this));
  }
}
