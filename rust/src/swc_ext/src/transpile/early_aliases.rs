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

//! Finds the aliases, e.g. `import k = K.b`, that code can read before they
//! have a value.
//!
//! TypeScript declares them with `var`, so an early read gives `undefined`.
//! SWC uses `const`, for which it fails. A function declaration can run as
//! soon as something refers to it, and any other code when it is reached.

use std::collections::{HashMap, HashSet};

use swc_common::{BytePos, Span};
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type};

use crate::type_only::entity_root;

#[derive(Default)]
struct References {
  aliases: Vec<(Id, Span)>,
  /// The names that each function declaration uses, and the functions that each namespace exports.
  functions: HashMap<Id, HashSet<Id>>,
  /// The innermost function declaration.
  function: Option<Id>,
  /// The namespaces around the current position.
  namespaces: Vec<Id>,
  /// The first use of each name outside of function declarations.
  uses: HashMap<Id, BytePos>,
}

impl References {
  fn add(&mut self, id: &Ident) {
    if let Some(function) = &self.function {
      if let Some(names) = self.functions.get_mut(function) {
        names.insert(id.to_id());
      }
    } else {
      let first = self.uses.entry(id.to_id()).or_insert(id.span.lo);
      *first = id.span.lo.min(*first);
    }
  }

  /// Follow the calls from the first one on, so that each function is read once.
  fn follow_calls(&mut self) {
    let mut calls: Vec<_> = self
      .functions
      .keys()
      .filter_map(|id| Some((*self.uses.get(id)?, id.clone())))
      .collect();
    calls.sort_unstable();
    calls.reverse();
    while let Some((position, id)) = calls.pop() {
      let Some(names) = self.functions.remove(&id) else {
        continue;
      };
      for name in names {
        let first = self.uses.entry(name.clone()).or_insert(position);
        *first = position.min(*first);
        if self.functions.contains_key(&name) {
          calls.push((position, name));
        }
      }
    }
  }
}

impl Visit for References {
  noop_visit_type!();

  fn visit_export_decl(&mut self, export: &ExportDecl) {
    // The name of the namespace also gives access to the function.
    if let Decl::Fn(function) = &export.decl {
      for namespace in &self.namespaces {
        let names = self.functions.entry(namespace.clone()).or_default();
        names.insert(function.ident.to_id());
      }
    }
    export.visit_children_with(self);
  }

  fn visit_export_specifiers(&mut self, _: &[ExportSpecifier]) {}

  fn visit_fn_decl(&mut self, function: &FnDecl) {
    let id = function.ident.to_id();
    self.functions.entry(id.clone()).or_default();
    let parent = self.function.replace(id);
    function.function.visit_with(self);
    self.function = parent;
  }

  fn visit_ident(&mut self, id: &Ident) {
    self.add(id);
  }

  /// This runs at the end of the module.
  fn visit_ts_export_assignment(&mut self, _: &TsExportAssignment) {}

  fn visit_ts_import_equals_decl(&mut self, import: &TsImportEqualsDecl) {
    if let TsModuleRef::TsEntityName(name) = &import.module_ref
      && !import.is_type_only
    {
      self.aliases.push((import.id.to_id(), import.span));
      self.add(entity_root(name));
    }
  }

  fn visit_ts_module_decl(&mut self, namespace: &TsModuleDecl) {
    if let Some(body) = &namespace.body {
      self.namespace(namespace.id.as_ident(), body);
    }
  }

  fn visit_ts_namespace_decl(&mut self, namespace: &TsNamespaceDecl) {
    self.namespace(Some(&namespace.id), &namespace.body);
  }
}

impl References {
  fn namespace(&mut self, id: Option<&Ident>, body: &TsNamespaceBody) {
    let count = self.namespaces.len();
    self.namespaces.extend(id.map(Ident::to_id));
    body.visit_with(self);
    self.namespaces.truncate(count);
  }
}

/// The spans of the aliases that need `var`.
pub(super) fn find(module: &Module) -> HashSet<Span> {
  let mut references = References::default();
  module.visit_with(&mut references);
  if references.aliases.is_empty() {
    return HashSet::new();
  }
  references.follow_calls();
  let uses = &references.uses;
  references
    .aliases
    .iter()
    .filter(|(id, span)| uses.get(id).is_some_and(|first| *first < span.lo))
    .map(|(_, span)| *span)
    .collect()
}

/// Declares the aliases with `var`. SWC keeps the span of the import on the declaration.
pub(super) struct EarlyAliases(pub HashSet<Span>);

impl VisitMut for EarlyAliases {
  noop_visit_mut_type!();

  fn visit_mut_export_decl(&mut self, export: &mut ExportDecl) {
    if let Decl::Var(var) = &mut export.decl
      && self.0.contains(&export.span)
    {
      var.kind = VarDeclKind::Var;
    }
    export.visit_mut_children_with(self);
  }

  fn visit_mut_var_decl(&mut self, var: &mut VarDecl) {
    if self.0.contains(&var.span) {
      var.kind = VarDeclKind::Var;
    }
    var.visit_mut_children_with(self);
  }
}
