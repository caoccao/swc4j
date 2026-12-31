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
//! Members of constant enums that the types do not tell, e.g. of `o.E.A` if the type of `o` is not known.
//!
//! The object `o` can still be a namespace of the program, whose constant enums do not exist at runtime. The program must not
//! see them, so the values are in a table that only the generated code knows, with the namespace as the key. A read that could
//! find an enum looks there first, and otherwise reads the member of the object. See `transpile::enum_constants` for the code.

use std::collections::{BTreeMap, HashMap, HashSet};

use swc_atoms::{Atom, Wtf8Atom};
use swc_common::Span;
use swc_ecma_ast::*;

use crate::namespace_uses::NamespaceUses;
use crate::symbols::{Symbols, Target};
use crate::type_only::is_instantiated_namespace_body;

#[derive(Default)]
pub(crate) struct HiddenEnums {
  /// The classes that inherit the enums of their base class, by their positions.
  pub derived: HashSet<Span>,
  /// Whether other scripts can have the same map.
  pub is_shared: bool,
  /// The names of the enums and the indexes of their values, by the position of the name in the declaration that creates
  /// their namespace.
  pub owners: HashMap<Span, Vec<(Atom, usize)>>,
  /// The reads such as `o.E` that have to look for a namespace, with the name of the member of the enum.
  pub reads: HashMap<Span, Wtf8Atom>,
  /// The members of the enums that a program can read.
  pub values: Vec<Vec<(Wtf8Atom, Expr)>>,
}

/// The read of a member such as `o.E.A`.
#[derive(Eq, Hash, PartialEq)]
struct UnknownRead {
  /// The names that the enum can have. Without any, only the running program knows the name.
  enums: Vec<Atom>,
  member: Atom,
}

/// The members that objects without a known type can have.
#[derive(Default)]
pub(crate) struct UnknownReads {
  /// The positions of the objects, e.g. of `o.E`.
  reads: HashMap<UnknownRead, Vec<Span>>,
}

impl UnknownReads {
  /// Remember the read of a member. There are no names if only the running program knows the one of the enum.
  pub fn add(&mut self, enums: Vec<Atom>, owner: &MemberExpr, member: Atom) {
    let read = UnknownRead { enums, member };
    self.reads.entry(read).or_default().push(owner.span);
  }

  /// The enums that these reads can find.
  pub fn hidden_enums(
    self,
    symbols: &mut Symbols,
    cache: &mut HashMap<(usize, Atom), Target>,
    body: &[ModuleItem],
  ) -> HiddenEnums {
    let mut hidden = HiddenEnums::default();
    // The names of the members by the name of the enum, and the ones for which only the running program knows this name.
    let mut named: HashMap<&Atom, HashSet<&Atom>> = HashMap::new();
    let mut unnamed: HashSet<&Atom> = HashSet::new();
    for UnknownRead { enums, member } in self.reads.keys() {
      if enums.is_empty() {
        unnamed.insert(member);
      }
      for name in enums {
        named.entry(name).or_default().insert(member);
      }
    }
    if self.reads.is_empty() {
      return hidden;
    }
    let mut enums = symbols.constant_enums_of_namespaces(cache);
    enums.retain(|((_, name), _)| !unnamed.is_empty() || named.contains_key(name));
    if enums.is_empty() {
      return hidden;
    }
    enums.sort_unstable();
    let owners = owners(symbols, body);
    let passed = NamespaceUses::find(symbols, cache, body);
    enums.retain(|((namespace, _), _)| passed.contains(*namespace) && owners.contains_key(namespace));
    // The namespaces share the values of an enum, so that many aliases do not repeat them.
    let mut names: BTreeMap<usize, HashSet<&Atom>> = BTreeMap::new();
    for ((_, name), scope) in &enums {
      names.entry(*scope).or_default().insert(name);
    }
    let mut indexes = HashMap::new();
    let mut spellings = HashMap::new();
    let mut found: HashSet<(Option<&Atom>, Atom)> = HashSet::new();
    for (scope, names) in names {
      let mut members = HashMap::new();
      for (index, (name, spelling)) in symbols.enum_member_names(scope).into_iter().enumerate() {
        spellings.insert(name.clone(), spelling);
        members.insert(name, index);
      }
      let mut requested = BTreeMap::new();
      for name in names {
        for member in named.get(name).into_iter().flatten() {
          if let Some(index) = members.get(*member) {
            requested.insert(*index, *member);
            found.insert((Some(name), (*member).clone()));
          }
        }
      }
      for member in &unnamed {
        if let Some(index) = members.get(*member) {
          requested.insert(*index, *member);
          found.insert((None, (*member).clone()));
        }
      }
      let values = requested
        .into_values()
        .filter_map(|member| Some((spellings[member].clone(), symbols.enum_literal(scope, member)?)));
      let values: Vec<_> = values.collect();
      if !values.is_empty() {
        indexes.insert(scope, hidden.values.len());
        hidden.values.push(values);
      }
    }
    let scopes: HashMap<_, _> = enums.iter().map(|(key, scope)| (key.clone(), *scope)).collect();
    let mut parents: HashMap<&Atom, Vec<usize>> = HashMap::new();
    for ((namespace, name), _) in &enums {
      parents.entry(name).or_default().push(*namespace);
    }
    // Several names have to lead to the same enum. Otherwise, TypeScript reads the member at runtime, too.
    let has_enum = |names: &[Atom], member: &Atom| match names {
      [] => found.contains(&(None, member.clone())),
      [name] => found.contains(&(Some(name), member.clone())),
      [first, others @ ..] => {
        let mut parents = parents.get(first).into_iter().flatten();
        parents.any(|namespace| {
          let scope = scopes.get(&(*namespace, first.clone()));
          let mut others = others.iter().map(|name| scopes.get(&(*namespace, name.clone())));
          scope.is_some() && others.all(|other| other == scope) && found.contains(&(Some(first), member.clone()))
        })
      }
    };
    for (UnknownRead { enums, member }, spans) in &self.reads {
      if has_enum(enums, member) {
        hidden
          .reads
          .extend(spans.iter().map(|span| (*span, spellings[member].clone())));
      }
    }
    if hidden.reads.is_empty() {
      return HiddenEnums::default();
    }
    let mut classes: HashSet<usize> = HashSet::new();
    for ((namespace, name), scope) in enums {
      if let Some(values) = indexes.get(&scope) {
        let owner = &owners[&namespace];
        hidden.owners.entry(owner.name).or_default().push((name, *values));
        classes.insert(namespace);
      }
    }
    hidden.is_shared = symbols.is_script();
    // Only the running program knows the base class if the code has no name of a declaration.
    let has_classes = hidden.is_shared || classes.iter().any(|scope| owners[scope].is_constructor);
    let mut derived = passed.derived;
    loop {
      let count = derived.len();
      derived.retain(|class| {
        let is_derived = class.base.map_or(has_classes, |base| classes.contains(&base));
        if is_derived {
          hidden.derived.insert(class.span);
          classes.extend(class.scope);
        }
        !is_derived
      });
      if derived.len() == count {
        break;
      }
    }
    hidden
  }
}

/// The declaration that creates a namespace.
#[derive(Clone, Copy)]
struct Owner {
  /// Whether other classes can extend it.
  is_constructor: bool,
  /// Functions exist before all other statements.
  is_function: bool,
  /// The position of its name.
  name: Span,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
  Class,
  Function,
  Object,
}

/// The declarations that create the objects of the namespaces, by their scopes. Several declarations can share an object.
fn owners(symbols: &Symbols, body: &[ModuleItem]) -> BTreeMap<usize, Owner> {
  let mut owners: BTreeMap<usize, Owner> = BTreeMap::new();
  let mut bodies = vec![body];
  // The nested namespaces have to come before the following statements, so that the first declaration is the one that runs first.
  let mut declared = vec![];
  while let Some(items) = bodies.pop() {
    for item in items {
      match declaration(item) {
        Some(Decl::Class(class)) if !class.declare => declared.push((&class.ident, Kind::Class)),
        Some(Decl::Fn(function)) if !function.declare && function.function.body.is_some() => {
          declared.push((&function.ident, Kind::Function));
        }
        Some(Decl::TsEnum(enumeration)) if !enumeration.declare && !enumeration.is_const => {
          declared.push((&enumeration.id, Kind::Object));
        }
        Some(Decl::TsModule(module)) if !module.declare => {
          let (TsModuleName::Ident(id), Some(body)) = (&module.id, &module.body) else {
            continue;
          };
          let (mut id, mut body) = (id, body);
          let block = loop {
            if is_instantiated_namespace_body(body) {
              declared.push((id, Kind::Object));
            }
            match body {
              TsNamespaceBody::TsModuleBlock(block) => break block,
              TsNamespaceBody::TsNamespaceDecl(child) => (id, body) = (&child.id, &child.body),
            }
          };
          bodies.push(&block.body);
        }
        _ => {}
      }
    }
  }
  declared.sort_by_key(|(id, _)| id.span.lo);
  for (id, kind) in declared {
    let Some(scope) = symbols.declared_object(id) else {
      continue;
    };
    let name = id.span;
    let owner = Owner {
      is_constructor: kind != Kind::Object,
      is_function: kind == Kind::Function,
      name,
    };
    let known = owners.entry(scope).or_insert(owner);
    if owner.is_function && !known.is_function {
      *known = owner;
    }
  }
  owners
}

fn declaration(item: &ModuleItem) -> Option<&Decl> {
  match item {
    ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => Some(&export.decl),
    ModuleItem::Stmt(Stmt::Decl(decl)) => Some(decl),
    _ => None,
  }
}
