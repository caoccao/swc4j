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

use std::collections::HashSet;

use swc_atoms::Atom;
use swc_common::{DUMMY_SP, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_transforms_base::helpers::HELPERS;
use swc_ecma_utils::{ExprFactory, IdentRenamer, find_pat_ids};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith};

pub(super) fn reserve(names: &mut HashSet<Atom>, name: &str) -> Atom {
  let mut candidate = Atom::from(name);
  let mut suffix = 0;
  while !names.insert(candidate.clone()) {
    suffix += 1;
    candidate = format!("{name}{suffix}").into();
  }
  candidate
}

/// Introducing an unresolved global anywhere can make hygiene rename a local even in an unrelated function.
#[derive(Default)]
pub(super) struct HostNames {
  pub names: HashSet<Atom>,
  original: HashSet<Id>,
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
        "Object" | "globalThis" | "Reflect" | "SyntaxError" | "Symbol" | "Array" | "Map" | "TypeError" | "Error"
      )
    {
      self.names.insert(id.sym.clone());
    }
  }
}

impl HostNames {
  pub fn new(unresolved: SyntaxContext) -> Self {
    Self {
      unresolved,
      ..Default::default()
    }
  }

  /// Use the original IDs to distinguish private decorator variables from source variables, including those declared inside functions.
  pub fn protect_decorators(&mut self, program: &mut Program) {
    let helper = HELPERS.with(|helpers| SyntaxContext::empty().apply_mark(helpers.mark()));
    let mut vars = PrivateVariables::default();
    if !self.original.is_empty() {
      program.visit_with(&mut vars);
    }
    let mut renames = Vec::new();
    for id in vars.0 {
      if self.names.contains(&id.0) && !self.original.contains(&id) {
        let name = reserve(&mut self.names, &id.0);
        let ctxt = id.1;
        renames.push((id, (name, ctxt)));
      }
    }
    if !renames.is_empty() {
      program.visit_mut_with(&mut IdentRenamer::new(&renames.into_iter().collect()));
    }
    let mut globals = HelperGlobals { helper, host: self };
    if let Program::Module(module) = program {
      for item in &mut module.body {
        if let ModuleItem::Stmt(Stmt::Decl(Decl::Fn(f))) = item
          && f.ident.ctxt == helper
        {
          f.function.visit_mut_with(&mut globals);
        }
      }
    }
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
  host: &'a HostNames,
}

impl VisitMut for HelperGlobals<'_> {
  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    let Expr::Ident(id) = expr else {
      return expr.visit_mut_children_with(self);
    };
    if id.ctxt != self.helper || !self.host.names.contains(&id.sym) {
      return;
    }
    if id.sym == "Object" {
      *expr = super::cjs::object_constructor(&self.host.names, self.host.unresolved);
    } else if matches!(
      id.sym.as_str(),
      "Reflect" | "Symbol" | "Array" | "Map" | "TypeError" | "Error"
    ) {
      if !self.host.names.contains(&Atom::from("globalThis")) {
        *expr = Ident::new("globalThis".into(), DUMMY_SP, self.host.unresolved)
          .make_member(id.sym.clone().into())
          .into();
      } else if id.sym == "Reflect" {
        // With both names shadowed the optional reflection API is unavailable. Use the helper's own decorator loop.
        *expr = *Expr::undefined(DUMMY_SP);
      }
    }
  }
}
