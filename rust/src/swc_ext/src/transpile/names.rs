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

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::{DUMMY_SP, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_transforms_base::helpers::HELPERS;
use swc_ecma_utils::{ExprFactory, IdentRenamer, find_pat_ids};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith};

pub(super) fn reserve(names: &mut HashSet<Atom>, name: &str) -> Atom {
  reserve_from(names, name, &mut 0)
}

fn reserve_from(names: &mut HashSet<Atom>, name: &str, next: &mut usize) -> Atom {
  loop {
    let candidate = if *next == 0 {
      Atom::from(name)
    } else {
      format!("{name}{next}").into()
    };
    *next += 1;
    if names.insert(candidate.clone()) {
      return candidate;
    }
  }
}

/// Introducing an unresolved global anywhere can make hygiene rename a local even in an unrelated function.
#[derive(Default)]
pub(super) struct HostNames {
  pub names: HashSet<Atom>,
  original: HashSet<Id>,
  helper_globals: HashMap<Atom, Atom>,
  unresolved: SyntaxContext,
}

impl Visit for HostNames {
  fn visit_ident(&mut self, id: &Ident) {
    if id.sym.starts_with('_') {
      self.original.insert(id.to_id());
      self.names.insert(id.sym.clone());
    } else if id.ctxt != self.unresolved
      && matches!(
        id.sym.as_str(),
        "Object"
          | "String"
          | "Number"
          | "BigInt"
          | "Boolean"
          | "Function"
          | "globalThis"
          | "Reflect"
          | "SyntaxError"
          | "Symbol"
          | "Array"
          | "Map"
          | "TypeError"
          | "Error"
      )
    {
      self.names.insert(id.sym.clone());
    }
  }
}

impl HostNames {
  // Hygiene reserves the spelling of an unresolved reference in every scope. Keep helper-only globals separate until it has finished renaming locals.
  fn helper_global(&mut self, name: Atom) -> Ident {
    let name = if self.names.contains(&name) {
      self
        .helper_globals
        .entry(name.clone())
        .or_insert_with(|| reserve(&mut self.names, &format!("_host{name}")))
        .clone()
    } else {
      name
    };
    Ident::new(name, DUMMY_SP, self.unresolved)
  }

  pub fn new(unresolved: SyntaxContext) -> Self {
    Self {
      unresolved,
      ..Default::default()
    }
  }

  /// Use the original IDs to distinguish private decorator variables from source variables, including those declared inside functions.
  pub fn protect_decorators(&mut self, program: &mut Program) {
    let mut vars = PrivateVariables::default();
    if !self.original.is_empty() {
      program.visit_with(&mut vars);
    }
    let mut renames = Vec::new();
    let mut suffixes = HashMap::new();
    for id in vars.0 {
      if self.names.contains(&id.0) && !self.original.contains(&id) {
        let name = reserve_from(&mut self.names, &id.0, suffixes.entry(id.0.clone()).or_default());
        let ctxt = id.1;
        renames.push((id, (name, ctxt)));
      }
    }
    if !renames.is_empty() {
      program.visit_mut_with(&mut IdentRenamer::new(&renames.into_iter().collect()));
    }
  }

  /// Only surviving top-level bindings shadow globals inside injected helper definitions. Metadata arguments run in the decorated class's lexical scope instead.
  pub fn protect_intrinsics(&mut self, program: &mut Program, top_level: SyntaxContext) {
    if self.names.iter().all(|name| name.starts_with('_')) {
      return;
    }
    let helper = HELPERS.with(|helpers| SyntaxContext::empty().apply_mark(helpers.mark()));
    let bindings = swc_ecma_utils::collect_decls_with_ctxt::<Id, _>(program, top_level);
    let mut globals = HelperGlobals {
      helper,
      host: self,
      bindings: bindings.into_iter().map(|(name, _)| name).collect(),
      in_helper: false,
      metadata: false,
      conflicts: HashSet::new(),
    };
    program.visit_mut_with(&mut globals);
  }

  /// Preserve the spelling of user bindings, including names observed by direct eval or a later REPL input.
  pub fn rename_helpers(&mut self, program: &mut Program) {
    let helper = HELPERS.with(|helpers| SyntaxContext::empty().apply_mark(helpers.mark()));
    let mut renames = Vec::new();
    let mut rename = |id: &Ident| {
      if id.ctxt != SyntaxContext::empty() && self.names.contains(&id.sym) {
        let name = reserve(&mut self.names, &id.sym);
        renames.push((id.to_id(), (name, id.ctxt)));
      }
    };
    match program {
      Program::Module(module) => {
        for item in &module.body {
          match item {
            ModuleItem::Stmt(Stmt::Decl(Decl::Fn(f))) if f.ident.ctxt == helper => rename(&f.ident),
            ModuleItem::ModuleDecl(ModuleDecl::Import(import)) if import.span.is_dummy() => {
              for specifier in &import.specifiers {
                rename(specifier.local());
              }
            }
            _ => {}
          }
        }
      }
      Program::Script(script) => {
        for stmt in &script.body {
          match stmt {
            Stmt::Decl(Decl::Fn(f)) if f.ident.ctxt == helper => rename(&f.ident),
            // Automatic JSX loads its runtime with a destructured require in scripts.
            Stmt::Decl(Decl::Var(var)) if var.span.is_dummy() => {
              for decl in &var.decls {
                if let Pat::Object(pattern) = &decl.name
                  && let Some(Expr::Call(call)) = decl.init.as_deref()
                  && let Callee::Expr(callee) = &call.callee
                  && matches!(&**callee, Expr::Ident(id) if id.sym == "require" && id.ctxt == self.unresolved)
                {
                  for id in find_pat_ids::<_, Ident>(pattern) {
                    rename(&id);
                  }
                }
              }
            }
            _ => {}
          }
        }
      }
    }
    if !renames.is_empty() {
      let renames = renames.into_iter().collect();
      program.visit_mut_with(&mut IdentRenamer::new(&renames));
    }
  }

  pub fn restore_globals(&self, program: &mut Program) {
    if !self.helper_globals.is_empty() {
      let empty = SyntaxContext::empty();
      let renames = self
        .helper_globals
        .iter()
        .map(|(name, alias)| ((alias.clone(), empty), (name.clone(), empty)))
        .collect();
      program.visit_mut_with(&mut IdentRenamer::new(&renames));
    }
  }
}

#[derive(Default)]
struct PrivateVariables(Vec<Id>);

impl Visit for PrivateVariables {
  fn visit_var_declarator(&mut self, decl: &VarDeclarator) {
    if let Pat::Ident(id) = &decl.name
      && id.sym.starts_with('_')
      && id.ctxt != SyntaxContext::empty()
    {
      self.0.push(id.to_id());
    }
    decl.visit_children_with(self);
  }
}

struct HelperGlobals<'a> {
  helper: SyntaxContext,
  host: &'a mut HostNames,
  bindings: HashSet<Atom>,
  in_helper: bool,
  metadata: bool,
  conflicts: HashSet<Atom>,
}

impl VisitMut for HelperGlobals<'_> {
  fn visit_mut_call_expr(&mut self, call: &mut CallExpr) {
    let parent = self.metadata;
    if matches!(&call.callee, Callee::Expr(expr) if matches!(&**expr, Expr::Ident(id) if id.ctxt == self.helper && id.sym == "_ts_metadata"))
    {
      self.metadata = true;
    }
    call.visit_mut_children_with(self);
    self.metadata = parent;
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    let Expr::Ident(id) = expr else {
      return expr.visit_mut_children_with(self);
    };
    // SWC creates intrinsic metadata with empty contexts. Named types retain their resolved identity, even when the name is also a built-in.
    let metadata = self.metadata && id.span.is_dummy() && id.ctxt == SyntaxContext::empty();
    if !(metadata || self.in_helper && id.ctxt == self.helper)
      || id.sym.starts_with('_')
      || !self.host.names.contains(&id.sym)
    {
      return;
    }
    let names = if metadata { &self.host.names } else { &self.bindings };
    if !names.contains(&id.sym) {
      *id = self.host.helper_global(id.sym.clone());
      return;
    }
    if !names.contains(&Atom::from("globalThis")) {
      *expr = self
        .host
        .helper_global("globalThis".into())
        .make_member(id.sym.clone().into())
        .into();
      return;
    }
    // Literal constructors are reachable even when both the constructor and globalThis are shadowed.
    let literal: Expr = match id.sym.as_str() {
      "Object" => ObjectLit::default().into(),
      "Array" => ArrayLit::default().into(),
      "String" => Str::from("").into(),
      "Number" => 0.into(),
      "Boolean" => true.into(),
      "Function" => ObjectLit::default().make_member("constructor".into()).into(),
      "Reflect" => {
        // Reflection is optional. Fall back to the helper's own decorator loop.
        *expr = *Expr::undefined(DUMMY_SP);
        return;
      }
      "Map" | "Symbol" | "Error" | "TypeError" | "BigInt" => {
        if self.conflicts.insert(id.sym.clone()) {
          swc_common::errors::HANDLER.with(|handler| {
            handler
              .struct_err(&format!(
                "Decorator transform cannot access '{}' because both '{}' and 'globalThis' are shadowed",
                id.sym, id.sym
              ))
              .emit()
          });
        }
        return;
      }
      _ => return,
    };
    *expr = literal.make_member("constructor".into()).into();
  }

  fn visit_mut_fn_decl(&mut self, decl: &mut FnDecl) {
    let parent = self.in_helper;
    self.in_helper |= decl.ident.ctxt == self.helper;
    decl.visit_mut_children_with(self);
    self.in_helper = parent;
  }
}

#[test]
fn test_reserve_suffixes() {
  let mut names = HashSet::from([Atom::from("_initClass"), Atom::from("_initClass2")]);
  let mut next = 0;
  for i in 1..=4000 {
    let expected = if i == 1 { i } else { i + 1 };
    assert_eq!(
      reserve_from(&mut names, "_initClass", &mut next),
      format!("_initClass{expected}")
    );
  }
  assert_eq!(next, 4002);
}
