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

//! Keeps the names of functions in blocks.
//!
//! Outside of strict mode, a function in a block can also become a variable
//! of the function around it, unless a lexical declaration between them has
//! the same name:
//!
//! ```js
//! function g() {
//!   { let f = 1; { function f() {} } }
//!   return f; // Not the function.
//! }
//! ```
//!
//! The scope analysis of SWC does not know all of these rules, and engines
//! disagree about some of them. A reference can get the identity of another
//! variable with the same name, and SWC then renames one of them. The names of
//! the source need no changes, so all of these variables get one identity
//! before SWC looks for conflicts. Each engine then sees the original code.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::{Mark, Span, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::find_pat_ids;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type};

use crate::symbols::for_each_child;

/// The names of the functions in blocks.
#[derive(Default)]
pub(super) struct BlockFunctions {
  /// The names of the class expressions.
  classes: HashSet<Id>,
  /// The positions of the names that seem to be global. Generated code can use a global variable with the same name.
  globals: HashSet<Span>,
  /// The identities that each name has in the source.
  names: HashMap<Atom, HashSet<SyntaxContext>>,
  unresolved: SyntaxContext,
}

impl BlockFunctions {
  /// Find the names after the scope analysis. An ES module is strict, so its names are right.
  pub fn find(program: &Module, unresolved: SyntaxContext) -> Self {
    let mut functions = Self {
      unresolved,
      ..Default::default()
    };
    if program.body.iter().any(is_es_declaration) {
      return functions;
    }
    let mut names = Names::default();
    program.visit_with(&mut names);
    if !names.found.is_empty() {
      functions.names = names.found.into_iter().map(|name| (name, HashSet::new())).collect();
      functions.classes = names.classes;
      program.visit_with(&mut functions);
    }
    functions
  }

  /// Give all variables with the same name one identity.
  pub fn unite(mut self, program: &mut Program) {
    if !self.names.is_empty() {
      // The decorator transform moves the name of a class expression out of it, so that it can need another name.
      let mut variables = Variables(vec![]);
      if !self.classes.is_empty() {
        program.visit_with(&mut variables);
      }
      for id in variables.0 {
        if self.classes.contains(&id)
          && let Some(identities) = self.names.get_mut(&id.0)
        {
          identities.remove(&id.1);
        }
      }
      let identity = SyntaxContext::empty().apply_mark(Mark::new());
      program.visit_mut_with(&mut Unite {
        functions: self,
        identity,
      });
    }
  }
}

impl Visit for BlockFunctions {
  noop_visit_type!();

  fn visit_ident(&mut self, id: &Ident) {
    if let Some(identities) = self.names.get_mut(&id.sym) {
      if id.ctxt == self.unresolved {
        self.globals.insert(id.span);
      } else {
        identities.insert(id.ctxt);
      }
    }
  }
}

/// The variables that are declared by a name.
struct Variables(Vec<Id>);

impl Visit for Variables {
  noop_visit_type!();

  fn visit_var_declarator(&mut self, decl: &VarDeclarator) {
    self.0.extend(decl.name.as_ident().map(|id| id.to_id()));
    decl.visit_children_with(self);
  }
}

struct Unite {
  functions: BlockFunctions,
  identity: SyntaxContext,
}

impl VisitMut for Unite {
  noop_visit_mut_type!();

  fn visit_mut_ident(&mut self, id: &mut Ident) {
    if let Some(identities) = self.functions.names.get(&id.sym)
      && (identities.contains(&id.ctxt)
        || (id.ctxt == self.functions.unresolved && self.functions.globals.contains(&id.span)))
    {
      id.ctxt = self.identity;
    }
  }
}

/// Whether an item makes a program an ES module. SWC also stores scripts with TypeScript aliases as modules.
pub(super) fn is_es_declaration(item: &ModuleItem) -> bool {
  matches!(item, ModuleItem::ModuleDecl(declaration)
    if !matches!(declaration, ModuleDecl::TsExportAssignment(_) | ModuleDecl::TsImportEquals(_)))
}

#[derive(Default)]
struct Names {
  /// The class expressions.
  classes: HashSet<Id>,
  found: HashSet<Atom>,
  in_block: bool,
}

impl Names {
  fn visit(&mut self, in_block: bool, node: &impl VisitWith<Self>) {
    let parent = std::mem::replace(&mut self.in_block, in_block);
    node.visit_children_with(self);
    self.in_block = parent;
  }
}

impl Visit for Names {
  noop_visit_type!();

  fn visit_block_stmt(&mut self, block: &BlockStmt) {
    self.visit(true, block);
  }

  fn visit_class_expr(&mut self, class: &ClassExpr) {
    self.classes.extend(class.ident.iter().map(Ident::to_id));
    class.visit_children_with(self);
  }

  fn visit_fn_decl(&mut self, function: &FnDecl) {
    if self.in_block {
      self.found.insert(function.ident.sym.clone());
    }
    function.visit_children_with(self);
  }

  fn visit_function_body(&mut self, body: &FunctionBody) {
    self.visit(false, body);
  }

  fn visit_if_stmt(&mut self, stmt: &IfStmt) {
    // `if (a) function f() {}` has a block of its own.
    self.visit(true, stmt);
  }

  fn visit_switch_case(&mut self, case: &SwitchCase) {
    self.visit(true, case);
  }

  fn visit_ts_module_block(&mut self, block: &TsModuleBlock) {
    self.visit(false, block);
  }
}

/// The functions in the blocks of a function that also become its variables outside of strict mode.
pub(super) fn hoisted<'a>(stmts: impl IntoIterator<Item = &'a Stmt>) -> Vec<Id> {
  let mut functions = Hoisted::default();
  stmts.into_iter().for_each(|stmt| functions.children(stmt));
  functions.found
}

#[derive(Default)]
struct Hoisted {
  found: Vec<Id>,
  /// The number of declarations around the current statement that keep a function in its block.
  lexical: HashMap<Atom, usize>,
}

impl Hoisted {
  fn add(&mut self, stmt: &Stmt) {
    if let Stmt::Decl(Decl::Fn(function)) = stmt
      && !function.function.is_async
      && !function.function.is_generator
      && self.lexical.get(&function.ident.sym).is_none_or(|count| *count == 0)
    {
      self.found.push(function.ident.to_id());
    }
    self.children(stmt);
  }

  fn children(&mut self, stmt: &Stmt) {
    if let Stmt::Try(stmt) = stmt {
      // Only the handler sees its parameter. A variable can have the name of a simple one.
      let names = match stmt.handler.as_ref().and_then(|handler| handler.param.as_ref()) {
        Some(Pat::Ident(_)) | None => vec![],
        Some(pat) => find_pat_ids(pat),
      };
      let handler = stmt.handler.as_ref().map(|handler| &handler.body);
      for (block, names) in [
        (Some(&stmt.block), vec![]),
        (handler, names),
        (stmt.finalizer.as_ref(), vec![]),
      ] {
        let Some(block) = block else { continue };
        let names = names.into_iter().chain(lexical_names(&block.stmts)).collect();
        self.with_names(names, |this| block.stmts.iter().for_each(|stmt| this.add(stmt)));
      }
      return;
    }
    let names = match stmt {
      Stmt::Block(block) => lexical_names(&block.stmts),
      Stmt::For(ForStmt {
        init: Some(VarDeclOrExpr::VarDecl(var)),
        ..
      }) => variable_names(var),
      Stmt::ForIn(ForInStmt { left, .. }) | Stmt::ForOf(ForOfStmt { left, .. }) => match left {
        ForHead::UsingDecl(using) => find_pat_ids(&using.decls),
        ForHead::VarDecl(var) => variable_names(var),
        ForHead::Pat(_) => vec![],
      },
      Stmt::Switch(stmt) => lexical_names(stmt.cases.iter().flat_map(|case| &case.cons)),
      _ => vec![],
    };
    self.with_names(names, |this| for_each_child(stmt, &mut |stmt| this.add(stmt)));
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

/// The names that statements declare for their block. A function is no obstacle for another one.
fn lexical_names<'a>(stmts: impl IntoIterator<Item = &'a Stmt>) -> Vec<Id> {
  let mut names = vec![];
  for stmt in stmts {
    match stmt {
      Stmt::Decl(Decl::Class(class)) => names.push(class.ident.to_id()),
      Stmt::Decl(Decl::Using(using)) => names.extend(find_pat_ids::<_, Id>(&using.decls)),
      Stmt::Decl(Decl::Var(var)) => names.extend(variable_names(var)),
      _ => {}
    }
  }
  names
}

/// The names of `let` and `const`.
fn variable_names(var: &VarDecl) -> Vec<Id> {
  if var.kind == VarDeclKind::Var {
    vec![]
  } else {
    find_pat_ids(&var.decls)
  }
}
