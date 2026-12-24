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
//! Members of constant enums that the types do not tell, e.g. of `o.n.E.A` if the type of `o` is not known.
//!
//! The object `o.n` can still be a namespace of the program, whose constant enums do not exist at runtime. The running program
//! finds out whether it is one, and takes the constant then. Any other object keeps its own member, and the namespace does
//! not get another one. See `transpile::enum_constants` for the code.

use std::collections::HashMap;

use swc_atoms::Atom;
use swc_common::Span;
use swc_ecma_ast::*;

use crate::symbols::{Symbols, Target};
use crate::type_only::is_instantiated_namespace_body;

/// How the running program finds a namespace.
#[derive(Clone)]
pub(crate) enum NamespaceObject {
  /// The names from the outermost namespace to this one.
  Path { is_ambient: bool, names: Vec<Ident> },
  /// Only its own block can always name it. This is the name in its declaration.
  Block(Ident),
}

/// A constant of a namespace that a member can be.
pub(crate) struct PossibleConstant {
  /// The name of the enum, or of its alias in the namespace.
  pub enumeration: Atom,
  pub namespace: NamespaceObject,
  pub value: Expr,
}

/// What a member can be, e.g. each constant `E.A` of a namespace.
pub(crate) struct ConstantLookup {
  pub constants: Vec<PossibleConstant>,
  /// Whether the enum has a name in the program. Otherwise only the running program knows it.
  pub is_named: bool,
}

#[derive(Default)]
pub(crate) struct PossibleConstants {
  pub lookups: Vec<ConstantLookup>,
  /// The index of the lookup for each member.
  pub uses: HashMap<Span, usize>,
}

/// The constant enums of all namespaces that exist at runtime. Many members can share a lookup.
pub(crate) struct PossibleEnums {
  /// The scopes of the namespaces and the enums by the names of the enums.
  enums: Option<HashMap<Atom, Vec<(usize, usize)>>>,
  /// The lookups by the names of the enum and its member. There is none if no constant has the names.
  known: HashMap<(Option<Atom>, Atom), Option<usize>>,
  lookups: Vec<ConstantLookup>,
  /// The namespaces and the names in their declarations.
  namespaces: Vec<(Ident, NamespaceObject)>,
  /// The namespaces by their scopes.
  objects: HashMap<usize, NamespaceObject>,
}

impl PossibleEnums {
  pub fn new(body: &[ModuleItem]) -> Self {
    let mut namespaces = vec![];
    add_items(body, Some(&[]), true, false, &mut namespaces);
    Self {
      enums: None,
      known: HashMap::new(),
      lookups: vec![],
      namespaces,
      objects: HashMap::new(),
    }
  }

  pub fn into_lookups(self) -> Vec<ConstantLookup> {
    self.lookups
  }

  /// The constants for a member with these names.
  pub fn lookup(
    &mut self,
    symbols: &mut Symbols,
    cache: &mut HashMap<(usize, Atom), Target>,
    enumeration: Option<Atom>,
    member: Atom,
  ) -> Option<usize> {
    let key = (enumeration, member);
    if let Some(known) = self.known.get(&key) {
      return *known;
    }
    let enums = self.enums.get_or_insert_with(|| {
      let mut enums: HashMap<Atom, Vec<(usize, usize)>> = HashMap::new();
      for ((namespace, name), scope) in symbols.constant_enums_of_namespaces(cache) {
        enums.entry(name).or_default().push((namespace, scope));
      }
      enums.values_mut().for_each(|scopes| scopes.sort_unstable());
      for (id, object) in self.namespaces.drain(..) {
        if let Some(scope) = symbols.declared_object(&id) {
          let is_ambient = |object: &NamespaceObject| matches!(object, NamespaceObject::Path { is_ambient: true, .. });
          let known = self.objects.entry(scope).or_insert_with(|| object.clone());
          if is_ambient(known) && !is_ambient(&object) {
            *known = object;
          }
        }
      }
      enums
    });
    let names: Vec<_> = match &key.0 {
      Some(name) => vec![name.clone()],
      None => {
        let mut names: Vec<_> = enums.keys().cloned().collect();
        names.sort_unstable();
        names
      }
    };
    let mut constants = vec![];
    for name in names {
      for (namespace, scope) in enums.get(&name).into_iter().flatten() {
        if let Some(namespace) = self.objects.get(namespace)
          && let Some(value) = symbols.enum_literal(*scope, &key.1)
        {
          constants.push(PossibleConstant {
            enumeration: name.clone(),
            namespace: namespace.clone(),
            value,
          });
        }
      }
    }
    let index = (!constants.is_empty()).then_some(self.lookups.len());
    if index.is_some() {
      let is_named = key.0.is_some();
      self.lookups.push(ConstantLookup { constants, is_named });
    }
    self.known.insert(key, index);
    index
  }
}

/// Add the namespaces that exist at runtime. The names lead to the block of the items. There are none if other code cannot
/// use them.
fn add_items(
  items: &[ModuleItem],
  names: Option<&[Ident]>,
  is_program: bool,
  is_ambient: bool,
  namespaces: &mut Vec<(Ident, NamespaceObject)>,
) {
  // Without an explicit list of exports, an ambient namespace exports all of its declarations.
  let exports_all = is_ambient
    && !items.iter().any(|item| {
      matches!(
        item,
        ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(_) | ModuleDecl::TsExportAssignment(_))
      )
    });
  for item in items {
    let (decl, is_exported) = match item {
      ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => (&export.decl, true),
      ModuleItem::Stmt(Stmt::Decl(decl)) => (decl, false),
      _ => continue,
    };
    let Decl::TsModule(module) = decl else { continue };
    let (TsModuleName::Ident(id), Some(body), false) = (&module.id, &module.body, module.global) else {
      continue;
    };
    let names = names.filter(|_| is_program || is_exported || exports_all);
    add_namespace(id, body, names, is_ambient || module.declare, namespaces);
  }
}

fn add_namespace(
  id: &Ident,
  body: &TsNamespaceBody,
  names: Option<&[Ident]>,
  is_ambient: bool,
  namespaces: &mut Vec<(Ident, NamespaceObject)>,
) {
  if !is_instantiated_namespace_body(body) {
    return;
  }
  let names: Option<Vec<_>> = names.map(|names| names.iter().chain([id]).cloned().collect());
  match &names {
    Some(names) => {
      let names = names.clone();
      namespaces.push((id.clone(), NamespaceObject::Path { is_ambient, names }));
    }
    // An ambient namespace has no block at runtime.
    None if is_ambient => {}
    None => namespaces.push((id.clone(), NamespaceObject::Block(id.clone()))),
  }
  match body {
    TsNamespaceBody::TsModuleBlock(block) => add_items(&block.body, names.as_deref(), false, is_ambient, namespaces),
    TsNamespaceBody::TsNamespaceDecl(child) => {
      add_namespace(&child.id, &child.body, names.as_deref(), is_ambient, namespaces);
    }
  }
}

/// The member that names the enum of an access, also after `?.` and in parentheses or assertions that keep its type.
pub(crate) fn accessed_member(mut expr: &Expr) -> Option<&MemberExpr> {
  loop {
    expr = match expr {
      Expr::Member(member) => return Some(member),
      Expr::OptChain(chain) => return chain.base.as_member(),
      Expr::Paren(e) => &e.expr,
      Expr::TsNonNull(e) => &e.expr,
      Expr::TsSatisfies(e) => &e.expr,
      _ => return None,
    };
  }
}

/// The same as `accessed_member`, to change it.
pub(crate) fn accessed_member_mut(mut expr: &mut Expr) -> Option<&mut MemberExpr> {
  loop {
    expr = match expr {
      Expr::Member(member) => return Some(member),
      Expr::OptChain(chain) => return chain.base.as_mut_member(),
      Expr::Paren(e) => &mut e.expr,
      Expr::TsNonNull(e) => &mut e.expr,
      Expr::TsSatisfies(e) => &mut e.expr,
      _ => return None,
    };
  }
}
