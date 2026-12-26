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
use swc_ecma_utils::IdentRenamer;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type};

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

/// Finds the parameters that need another name.
struct Parameters<'a> {
  blocks: &'a HashMap<Span, usize>,
  /// The parameters with the name of another declaration in their functions.
  found: HashSet<Id>,
  names: HashSet<Atom>,
  /// The parameters of the functions around the current node, by their names.
  open: HashMap<Atom, Vec<SyntaxContext>>,
}

impl Parameters<'_> {
  fn declare(&mut self, id: &Ident) {
    for ctxt in self.open.get(&id.sym).into_iter().flatten().rev() {
      // The parameters further outside have the same conflict already.
      if *ctxt != id.ctxt && !self.found.insert((id.sym.clone(), *ctxt)) {
        break;
      }
    }
  }
}

impl Visit for Parameters<'_> {
  noop_visit_type!();

  fn visit_binding_ident(&mut self, id: &BindingIdent) {
    self.declare(id);
    id.visit_children_with(self);
  }

  fn visit_class_decl(&mut self, class: &ClassDecl) {
    self.declare(&class.ident);
    class.visit_children_with(self);
  }

  fn visit_class_expr(&mut self, class: &ClassExpr) {
    class.ident.iter().for_each(|id| self.declare(id));
    class.visit_children_with(self);
  }

  fn visit_fn_decl(&mut self, function: &FnDecl) {
    self.declare(&function.ident);
    function.visit_children_with(self);
  }

  fn visit_fn_expr(&mut self, function: &FnExpr) {
    function.ident.iter().for_each(|id| self.declare(id));
    function.visit_children_with(self);
  }

  fn visit_function(&mut self, function: &Function) {
    let Some(id) = parameter(function, self.blocks) else {
      return function.visit_children_with(self);
    };
    self.open.entry(id.sym.clone()).or_default().push(id.ctxt);
    function.visit_children_with(self);
    if let Some(open) = self.open.get_mut(&id.sym) {
      open.pop();
    }
  }

  fn visit_ident(&mut self, id: &Ident) {
    self.names.insert(id.sym.clone());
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

/// Changes the names of the generated parameters that are also the names of other declarations in the same function.
pub(super) fn rename_parameters(program: &mut Program, blocks: &HashMap<Span, usize>) {
  let mut parameters = Parameters {
    blocks,
    found: HashSet::new(),
    names: HashSet::new(),
    open: HashMap::new(),
  };
  program.visit_with(&mut parameters);
  if parameters.found.is_empty() {
    return;
  }
  let mut found: Vec<_> = parameters.found.into_iter().collect();
  found.sort_unstable();
  let mut names = parameters.names;
  let mut suffixes: HashMap<Atom, usize> = HashMap::new();
  let new_names = found.into_iter().map(|id| {
    // SWC adds a number to a name itself.
    let suffix = suffixes.entry(id.0.clone()).or_default();
    let name = loop {
      *suffix += 1;
      let name = Atom::from(format!("{}_{suffix}", id.0));
      if names.insert(name.clone()) {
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
  // The new name of another declaration could be the one of a global then.
  let is_numbered = |name: &Atom| {
    let start = name.trim_end_matches(|c: char| c.is_ascii_digit());
    start.len() < name.len() && locals.contains(&Atom::from(start))
  };
  let is_shared = |id: &&Id| {
    let (name, ctxt) = id;
    *ctxt != SyntaxContext::empty()
      && locals.contains(name)
      && !names.declared.contains(*id)
      && !matches!(&**name, "exports" | "module" | "require")
      // Generated code can be in the scope of a declaration.
      && !names.generated.contains(*id)
      && !is_numbered(name)
  };
  names.used.iter().filter(is_shared).cloned().collect()
}
