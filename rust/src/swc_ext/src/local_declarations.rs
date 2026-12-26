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

//! The declarations in functions that some names depend on. `Symbols` itself only reads the ones of a program and its
//! namespaces.

use std::collections::{HashMap, HashSet};

use swc_common::{DUMMY_SP, Span};
use swc_ecma_ast::*;
use swc_ecma_utils::find_pat_ids;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith};

/// A copy of something that a function declares.
pub(crate) enum LocalDeclaration {
  Param(Pat),
  Stmt(Stmt),
}

/// The declarations and the namespaces around them.
pub(crate) type LocalDeclarations = Vec<(Option<Span>, LocalDeclaration)>;

/// Copies the declarations with these names, and the ones that they use themselves.
pub(crate) fn local_declarations(module: &Module, names: impl IntoIterator<Item = Id>) -> LocalDeclarations {
  let mut names: Vec<_> = names.into_iter().collect();
  if names.is_empty() {
    return vec![];
  }
  let mut declarations = Declarations::default();
  module.visit_with(&mut declarations);
  let mut needed = HashSet::new();
  while let Some(name) = names.pop() {
    let uses = declarations.owners.get(&name).into_iter().flatten();
    let uses = uses.flat_map(|index| &declarations.uses[*index]);
    if needed.insert(name) {
      names.extend(uses.cloned());
    }
  }
  if needed.iter().all(|name| !declarations.owners.contains_key(name)) {
    return vec![];
  }
  let mut declarations = Declarations {
    needed: Some(needed),
    ..Default::default()
  };
  module.visit_with(&mut declarations);
  declarations.found
}

/// Finds out which names each declaration uses, or copies the needed ones.
#[derive(Default)]
struct Declarations {
  found: LocalDeclarations,
  in_function: bool,
  namespace: Option<Span>,
  needed: Option<HashSet<Id>>,
  /// The innermost declaration around the current position.
  owner: Option<usize>,
  /// The declarations with a name.
  owners: HashMap<Id, Vec<usize>>,
  uses: Vec<Vec<Id>>,
}

impl Declarations {
  fn with_function(&mut self, visit: impl FnOnce(&mut Self)) {
    let parent = std::mem::replace(&mut self.in_function, true);
    visit(self);
    self.in_function = parent;
  }

  fn declare(&mut self, ids: Vec<Id>, copy: impl FnOnce() -> LocalDeclaration, visit: impl FnOnce(&mut Self)) {
    if let Some(needed) = &self.needed {
      if self.in_function && ids.iter().any(|id| needed.contains(id)) {
        self.found.push((self.namespace, copy()));
      }
      return visit(self);
    }
    let index = self.uses.len();
    self.uses.push(vec![]);
    if self.in_function {
      ids
        .into_iter()
        .for_each(|id| self.owners.entry(id).or_default().push(index));
    }
    let parent = self.owner.replace(index);
    visit(self);
    self.owner = parent;
  }

  fn param(&mut self, pat: &Pat) {
    let copy = || LocalDeclaration::Param(pat.clone());
    self.with_function(|this| this.declare(pat_ids(pat), copy, |this| pat.visit_with(this)));
  }

  /// The variable in the head of a loop. The statement stays without its body.
  fn head(&mut self, var: &VarDecl, stmt: impl FnOnce(Box<Stmt>) -> Stmt, visit: impl FnOnce(&mut Self)) {
    let copy = || LocalDeclaration::Stmt(stmt(Box::new(EmptyStmt { span: DUMMY_SP }.into())));
    self.declare(pat_ids(&var.decls), copy, visit);
  }
}

fn pat_ids<T: VisitWith<swc_ecma_utils::DestructuringFinder<Id>>>(pats: &T) -> Vec<Id> {
  find_pat_ids(pats)
}

impl Visit for Declarations {
  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    arrow.type_params.visit_with(self);
    arrow.params.iter().for_each(|pat| self.param(pat));
    arrow.return_type.visit_with(self);
    self.with_function(|this| arrow.body.visit_with(this));
  }

  fn visit_constructor(&mut self, constructor: &Constructor) {
    for param in &constructor.params {
      match param {
        ParamOrTsParamProp::Param(param) => {
          param.decorators.visit_with(self);
          self.param(&param.pat);
        }
        ParamOrTsParamProp::TsParamProp(param) => {
          param.decorators.visit_with(self);
          self.param(&match &param.param {
            TsParamPropParam::Assign(assign) => assign.clone().into(),
            TsParamPropParam::Ident(id) => id.clone().into(),
          });
        }
      }
    }
    self.with_function(|this| constructor.body.visit_with(this));
  }

  fn visit_for_in_stmt(&mut self, stmt: &ForInStmt) {
    if let ForHead::VarDecl(var) = &stmt.left {
      let copy = |body| {
        let (left, right) = (stmt.left.clone(), stmt.right.clone());
        let span = stmt.span;
        ForInStmt {
          span,
          left,
          right,
          body,
        }
        .into()
      };
      self.head(var, copy, |this| {
        stmt.left.visit_with(this);
        stmt.right.visit_with(this);
      });
      return stmt.body.visit_with(self);
    }
    stmt.visit_children_with(self);
  }

  fn visit_for_of_stmt(&mut self, stmt: &ForOfStmt) {
    if let ForHead::VarDecl(var) = &stmt.left {
      let copy = |body| {
        let (left, right) = (stmt.left.clone(), stmt.right.clone());
        ForOfStmt {
          span: stmt.span,
          is_await: stmt.is_await,
          left,
          right,
          body,
        }
        .into()
      };
      self.head(var, copy, |this| {
        stmt.left.visit_with(this);
        stmt.right.visit_with(this);
      });
      return stmt.body.visit_with(self);
    }
    stmt.visit_children_with(self);
  }

  fn visit_for_stmt(&mut self, stmt: &ForStmt) {
    if let Some(VarDeclOrExpr::VarDecl(var)) = &stmt.init {
      let copy = |body| {
        ForStmt {
          span: stmt.span,
          init: stmt.init.clone(),
          test: None,
          update: None,
          body,
        }
        .into()
      };
      self.head(var, copy, |this| var.visit_with(this));
    } else {
      stmt.init.visit_with(self);
    }
    stmt.test.visit_with(self);
    stmt.update.visit_with(self);
    stmt.body.visit_with(self);
  }

  fn visit_function(&mut self, function: &Function) {
    function.decorators.visit_with(self);
    function.type_params.visit_with(self);
    for param in &function.params {
      param.decorators.visit_with(self);
      self.param(&param.pat);
    }
    function.return_type.visit_with(self);
    self.with_function(|this| function.body.visit_with(this));
  }

  fn visit_ident(&mut self, id: &Ident) {
    if let (Some(owner), None) = (self.owner, &self.needed) {
      self.uses[owner].push(id.to_id());
    }
  }

  fn visit_static_block(&mut self, block: &StaticBlock) {
    self.with_function(|this| block.visit_children_with(this));
  }

  fn visit_stmt(&mut self, stmt: &Stmt) {
    let ids = match stmt {
      Stmt::Decl(Decl::Class(class)) => vec![class.ident.to_id()],
      Stmt::Decl(Decl::Fn(function)) => vec![function.ident.to_id()],
      Stmt::Decl(Decl::TsEnum(enumeration)) => vec![enumeration.id.to_id()],
      Stmt::Decl(Decl::TsInterface(interface)) => vec![interface.id.to_id()],
      Stmt::Decl(Decl::TsTypeAlias(alias)) => vec![alias.id.to_id()],
      Stmt::Decl(Decl::Var(var)) => pat_ids(&var.decls),
      _ => return stmt.visit_children_with(self),
    };
    let copy = || {
      let mut copy = stmt.clone();
      copy.visit_mut_children_with(&mut OwnCode);
      LocalDeclaration::Stmt(copy)
    };
    self.declare(ids, copy, |this| stmt.visit_children_with(this));
  }

  fn visit_ts_module_block(&mut self, body: &TsModuleBlock) {
    let parent = self.namespace.replace(body.span);
    body.visit_children_with(self);
    self.namespace = parent;
  }

  /// A type parameter only leads to the names in its constraint.
  fn visit_ts_type_param(&mut self, param: &TsTypeParam) {
    if self.needed.is_none() {
      let parent = self.in_function;
      self.in_function = true;
      let copy = || LocalDeclaration::Stmt(EmptyStmt { span: DUMMY_SP }.into());
      self.declare(vec![param.name.to_id()], copy, |this| param.visit_children_with(this));
      self.in_function = parent;
    }
  }
}

/// Leaves out the declarations in a copy that have copies of their own, and the decorators.
struct OwnCode;

impl VisitMut for OwnCode {
  fn visit_mut_decorators(&mut self, decorators: &mut Vec<Decorator>) {
    decorators.clear();
  }

  fn visit_mut_stmt(&mut self, stmt: &mut Stmt) {
    match stmt {
      Stmt::Decl(Decl::Var(_)) => stmt.visit_mut_children_with(self),
      Stmt::Decl(_) => *stmt = EmptyStmt { span: DUMMY_SP }.into(),
      _ => stmt.visit_mut_children_with(self),
    }
  }
}
