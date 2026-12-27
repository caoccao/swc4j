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
//! The names of the declarations inside a program, which its code can see, e.g. with `f.name` or `eval("E")`.
//!
//! SWC renames one of two declarations if they have the same name and the code uses both. This has to be the generated
//! parameter of a namespace or an enum:
//!
//! ```js
//! (function(N_1) {
//!   class N {
//!   }
//!   N_1.N = N;
//! })(N || (N = {}));
//! ```

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::{Span, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::{IdentRenamer, find_pat_ids};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type};

use super::texts::{read_words, split_texts, template_text};

/// The parameter of the function for a namespace or an enum. SWC keeps the position of the body of a namespace, and it
/// generates the parameter of an enum.
fn parameter<'f>(function: &'f Function, blocks: &HashMap<Span, usize>) -> Option<&'f BindingIdent> {
  let [param] = &*function.params else { return None };
  let id = param.pat.as_ident()?;
  let is_namespace = function
    .body
    .as_ref()
    .is_some_and(|body| blocks.contains_key(&body.span));
  (is_namespace || id.span.is_dummy() && id.ctxt != SyntaxContext::empty()).then_some(id)
}

/// A part of the code with its own declarations.
#[derive(Default)]
struct Scope {
  /// The declarations with the name of a parameter around them.
  declared: Vec<Id>,
  /// Whether a `var` in a block of this scope is a variable of the scope.
  has_vars: bool,
  /// The parameters that the code uses.
  used: HashSet<Id>,
}

/// Finds the parameters that need another name, because code uses them where another declaration has the same name.
struct Parameters<'a> {
  blocks: &'a HashMap<Span, usize>,
  found: HashSet<Id>,
  /// The parameters of the functions around the current node, by their names.
  open: HashMap<Atom, Vec<SyntaxContext>>,
  scopes: Vec<Scope>,
}

impl Parameters<'_> {
  fn is_open(&self, name: &Atom) -> bool {
    self.open.get(name).is_some_and(|open| !open.is_empty())
  }

  fn declare(&mut self, id: Id, is_var: bool) {
    if self.is_open(&id.0)
      && let Some(scope) = self.scopes.iter_mut().rfind(|scope| scope.has_vars || !is_var)
    {
      scope.declared.push(id);
    }
  }

  fn with_scope(&mut self, has_vars: bool, ids: impl IntoIterator<Item = Id>, visit: impl FnOnce(&mut Self)) {
    self.scopes.push(Scope {
      has_vars,
      ..Default::default()
    });
    ids.into_iter().for_each(|id| self.declare(id, false));
    visit(self);
    let Some(scope) = self.scopes.pop() else { return };
    for (name, ctxt) in scope.declared {
      let open = self.open.get(&name).into_iter().flatten();
      let others = open.filter(|open| **open != ctxt).map(|open| (name.clone(), *open));
      self.found.extend(others.filter(|id| scope.used.contains(id)));
    }
    if let Some(parent) = self.scopes.last_mut() {
      parent.used.extend(scope.used);
    }
  }
}

impl Visit for Parameters<'_> {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    self.with_scope(true, find_pat_ids(&arrow.params), |this| {
      arrow.visit_children_with(this)
    });
  }

  fn visit_block_stmt(&mut self, block: &BlockStmt) {
    self.with_scope(false, [], |this| block.visit_children_with(this));
  }

  fn visit_catch_clause(&mut self, clause: &CatchClause) {
    self.with_scope(false, find_pat_ids(&clause.param), |this| {
      clause.visit_children_with(this)
    });
  }

  fn visit_class_decl(&mut self, class: &ClassDecl) {
    self.declare(class.ident.to_id(), false);
    class.visit_children_with(self);
  }

  fn visit_class_expr(&mut self, class: &ClassExpr) {
    let id = class.ident.as_ref().map(Ident::to_id);
    self.with_scope(false, id, |this| class.visit_children_with(this));
  }

  fn visit_constructor(&mut self, constructor: &Constructor) {
    self.with_scope(true, find_pat_ids(&constructor.params), |this| {
      constructor.visit_children_with(this)
    });
  }

  fn visit_fn_decl(&mut self, function: &FnDecl) {
    self.declare(function.ident.to_id(), false);
    // Code that is not strict can also use it outside of a block.
    self.declare(function.ident.to_id(), true);
    function.visit_children_with(self);
  }

  fn visit_fn_expr(&mut self, function: &FnExpr) {
    let id = function.ident.as_ref().map(Ident::to_id);
    self.with_scope(false, id, |this| function.visit_children_with(this));
  }

  fn visit_for_in_stmt(&mut self, stmt: &ForInStmt) {
    self.with_scope(false, [], |this| stmt.visit_children_with(this));
  }

  fn visit_for_of_stmt(&mut self, stmt: &ForOfStmt) {
    self.with_scope(false, [], |this| stmt.visit_children_with(this));
  }

  fn visit_for_stmt(&mut self, stmt: &ForStmt) {
    self.with_scope(false, [], |this| stmt.visit_children_with(this));
  }

  fn visit_function(&mut self, function: &Function) {
    let generated = parameter(function, self.blocks);
    if let Some(id) = generated {
      self.open.entry(id.sym.clone()).or_default().push(id.ctxt);
    }
    self.with_scope(true, find_pat_ids(&function.params), |this| {
      function.visit_children_with(this)
    });
    if let Some(id) = generated
      && let Some(open) = self.open.get_mut(&id.sym)
    {
      open.pop();
    }
  }

  fn visit_ident(&mut self, id: &Ident) {
    if self.is_open(&id.sym)
      && let Some(scope) = self.scopes.last_mut()
    {
      scope.used.insert(id.to_id());
    }
  }

  fn visit_static_block(&mut self, block: &StaticBlock) {
    self.with_scope(true, [], |this| block.visit_children_with(this));
  }

  fn visit_var_decl(&mut self, variable: &VarDecl) {
    let is_var = variable.kind == VarDeclKind::Var;
    for id in find_pat_ids::<_, Id>(&variable.decls) {
      self.declare(id, is_var);
    }
    variable.visit_children_with(self);
  }
}

/// All names that code can use, also with `eval("N_1")` or as properties of the global object.
#[derive(Default)]
struct UsedNames(HashSet<Atom>);

impl UsedNames {
  fn add_text(&mut self, text: &str) {
    read_words(text, |word| {
      self.0.insert(word.into());
    });
  }
}

impl Visit for UsedNames {
  noop_visit_type!();

  fn visit_bin_expr(&mut self, bin: &BinExpr) {
    let (texts, others) = split_texts(bin);
    texts.iter().for_each(|text| self.add_text(text));
    others.into_iter().for_each(|other| other.visit_with(self));
  }

  fn visit_ident(&mut self, id: &Ident) {
    self.0.insert(id.sym.clone());
  }

  fn visit_ident_name(&mut self, name: &IdentName) {
    self.0.insert(name.sym.clone());
  }

  fn visit_str(&mut self, text: &Str) {
    self.add_text(&text.value.to_string_lossy());
  }

  fn visit_tpl(&mut self, template: &Tpl) {
    if let Some(text) = template_text(template) {
      self.add_text(&text);
    }
    template.visit_children_with(self);
  }

  fn visit_tpl_element(&mut self, element: &TplElement) {
    self.add_text(&element.raw);
  }
}

/// Uses the new names in the functions of the parameters. The variable outside of a namespace is the same one for SWC.
struct NewNames<'a> {
  blocks: &'a HashMap<Span, usize>,
  names: HashMap<Id, Atom>,
}

impl VisitMut for NewNames<'_> {
  noop_visit_mut_type!();

  fn visit_mut_function(&mut self, function: &mut Function) {
    let id = parameter(function, self.blocks).map(|id| id.to_id());
    if let Some(id) = id
      && let Some(name) = self.names.get(&id)
    {
      let new_id = (name.clone(), id.1);
      let renames = std::iter::once((id, new_id)).collect();
      let mut renamer = IdentRenamer::new(&renames);
      function.params.visit_mut_with(&mut renamer);
      function.body.visit_mut_with(&mut renamer);
    }
    function.visit_mut_children_with(self);
  }
}

/// Changes the names of the generated parameters that are also the names of other declarations where the code uses them.
pub(super) fn rename_parameters(program: &mut Program, blocks: &HashMap<Span, usize>, numbered: &HashSet<Atom>) {
  let mut parameters = Parameters {
    blocks,
    found: HashSet::new(),
    open: HashMap::new(),
    scopes: vec![],
  };
  program.visit_with(&mut parameters);
  if parameters.found.is_empty() {
    return;
  }
  let mut found: Vec<_> = parameters.found.into_iter().collect();
  found.sort_unstable();
  let mut names = UsedNames::default();
  program.visit_with(&mut names);
  let mut names = names.0;
  let mut suffixes: HashMap<Atom, usize> = HashMap::new();
  let new_names = found.into_iter().map(|id| {
    // SWC adds a number to a name itself.
    let suffix = suffixes.entry(id.0.clone()).or_default();
    let name = loop {
      *suffix += 1;
      let name = Atom::from(format!("{}_{suffix}", id.0));
      // Ambient declarations may already have disappeared from the program.
      if !numbered.contains(&name) && names.insert(name.clone()) {
        break name;
      }
    };
    (id, name)
  });
  program.visit_mut_with(&mut NewNames {
    blocks,
    names: new_names.collect(),
  });
}

/// The declarations of a program, and the names that it uses.
#[derive(Default)]
struct Names {
  declared: HashSet<Id>,
  /// The names in generated code.
  generated: HashSet<Id>,
  used: HashSet<Id>,
}

impl Names {
  fn declare(&mut self, id: &Ident) {
    self.declared.insert(id.to_id());
  }
}

impl Visit for Names {
  noop_visit_type!();

  fn visit_binding_ident(&mut self, id: &BindingIdent) {
    self.declare(id);
  }

  fn visit_class_decl(&mut self, class: &ClassDecl) {
    self.declare(&class.ident);
    class.class.visit_with(self);
  }

  fn visit_class_expr(&mut self, class: &ClassExpr) {
    class.ident.iter().for_each(|id| self.declare(id));
    class.class.visit_with(self);
  }

  fn visit_fn_decl(&mut self, function: &FnDecl) {
    self.declare(&function.ident);
    function.function.visit_with(self);
  }

  fn visit_fn_expr(&mut self, function: &FnExpr) {
    function.ident.iter().for_each(|id| self.declare(id));
    function.function.visit_with(self);
  }

  fn visit_ident(&mut self, id: &Ident) {
    if id.span.is_dummy() {
      self.generated.insert(id.to_id());
    }
    self.used.insert(id.to_id());
  }

  fn visit_import_decl(&mut self, import: &ImportDecl) {
    import
      .specifiers
      .iter()
      .for_each(|specifier| self.declare(specifier.local()));
  }
}

/// The names that the source uses for a global in one place and for a declaration in another one. SWC would rename the
/// declaration, although the source cannot use the global in its scope. The declaration of a global can have been in the file,
/// e.g. `declare const E: number`.
pub(super) fn shared_globals(program: &Program) -> Vec<Id> {
  let mut names = Names::default();
  program.visit_with(&mut names);
  let locals: HashSet<_> = names.declared.iter().map(|(name, _)| name).collect();
  let is_shared = |id: &&Id| {
    let (name, ctxt) = id;
    *ctxt != SyntaxContext::empty()
      && locals.contains(name)
      && !names.declared.contains(*id)
      && !matches!(&**name, "exports" | "module" | "require")
      // Generated code can be in the scope of a declaration.
      && !names.generated.contains(*id)
  };
  names.used.iter().filter(is_shared).cloned().collect()
}
