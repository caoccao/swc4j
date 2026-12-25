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
//! Members of constant enums that the types do not tell, e.g. of `o.E.A` if the type of `o` is not known.
//!
//! The object `o` can still be a namespace of the program, whose constant enums do not exist at runtime. Such a read stays as
//! it is, so that nothing changes for any other object. Instead, a namespace that can get there keeps the values in a hidden
//! property, `Reflect.defineProperty(N, "E", { value: { A: 42 }, .. })`.
//!
//! A property would replace a member that already means something, e.g. the name of a function, or one of a base class. The
//! code of a class could also see it before TypeScript allows a use of the enum. The values of such an enum are in a list
//! of their own, and only the reads that can find it look there first. See `transpile::enum_constants` for the code.

use std::collections::{BTreeMap, HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::Span;
use swc_ecma_ast::*;

use crate::namespace_uses::NamespaceUses;
use crate::symbols::{Symbols, Target};
use crate::type_only::is_instantiated_namespace_body;

/// A constant enum that a namespace keeps at runtime.
pub(crate) struct HiddenEnum {
  /// The names of the enum and of its aliases in the namespace, for which the generated code looks for the namespace itself.
  pub lookups: Vec<Atom>,
  /// The names that become properties.
  pub properties: Vec<Atom>,
  /// The index of the values in `HiddenEnums`.
  pub values: usize,
}

#[derive(Default)]
pub(crate) struct HiddenEnums {
  /// The enums by the position of the name in the declaration that creates their namespace.
  pub owners: HashMap<Span, Vec<HiddenEnum>>,
  /// The reads such as `o.E` that have to look for a namespace, with the name of the enum, if the code has it, and the one
  /// of its member.
  pub reads: HashMap<Span, (Option<Atom>, Atom)>,
  /// The members of the enums that a program can read.
  pub values: Vec<Vec<(Atom, Expr)>>,
}

impl HiddenEnums {
  pub fn is_empty(&self) -> bool {
    self.owners.is_empty()
  }
}

/// The read of a member such as `o.E.A`.
struct UnknownRead {
  /// The names that the enum can have. Without any, only the running program knows the name.
  enums: Vec<Atom>,
  member: Atom,
  /// The position of `o.E`, unless its object belongs to an optional chain that goes on.
  owner: Option<Span>,
}

/// The members that objects without a known type can have.
#[derive(Default)]
pub(crate) struct UnknownReads {
  /// The names of the members by the name of the enum.
  named: HashMap<Atom, HashSet<Atom>>,
  reads: Vec<UnknownRead>,
  /// The names of the members of an enum that only the running program knows.
  unnamed: HashSet<Atom>,
}

impl UnknownReads {
  /// Remember the read of a member. There are no names if only the running program knows the one of the enum.
  pub fn add(&mut self, enums: Vec<Atom>, owner: &MemberExpr, member: Atom) {
    if enums.is_empty() {
      self.unnamed.insert(member.clone());
    }
    for name in &enums {
      self.named.entry(name.clone()).or_default().insert(member.clone());
    }
    let mut object = &*owner.obj;
    while let Expr::TsNonNull(assertion) = object {
      object = &assertion.expr;
    }
    self.reads.push(UnknownRead {
      enums,
      member,
      owner: (!object.is_opt_chain()).then_some(owner.span),
    });
  }

  /// The enums that these reads can find.
  pub fn hidden_enums(
    self,
    symbols: &mut Symbols,
    cache: &mut HashMap<(usize, Atom), Target>,
    body: &[ModuleItem],
  ) -> HiddenEnums {
    let mut hidden = HiddenEnums::default();
    if self.reads.is_empty() {
      return hidden;
    }
    let mut enums = symbols.constant_enums_of_namespaces(cache);
    enums.retain(|((_, name), _)| !self.unnamed.is_empty() || self.named.contains_key(name));
    if enums.is_empty() {
      return hidden;
    }
    enums.sort_unstable();
    let owners = owners(symbols, body);
    let passed = NamespaceUses::find(symbols, cache, body);
    enums.retain(|((namespace, _), _)| passed.contains(*namespace) && owners.contains_key(namespace));
    // The namespaces share the values of an enum, so that many aliases do not repeat them.
    let mut requested: BTreeMap<usize, HashSet<Atom>> = BTreeMap::new();
    for ((_, name), scope) in &enums {
      let members = requested.entry(*scope).or_default();
      members.extend(self.named.get(name).into_iter().flatten().cloned());
    }
    let mut indexes = HashMap::new();
    for (scope, members) in requested {
      let mut values = vec![];
      for member in symbols.enum_member_names(scope) {
        if (members.contains(&member) || self.unnamed.contains(&member))
          && let Some(value) = symbols.enum_literal(scope, &member)
        {
          values.push((member, value));
        }
      }
      if !values.is_empty() {
        indexes.insert(scope, hidden.values.len());
        hidden.values.push(values);
      }
    }
    let mut groups: BTreeMap<(usize, usize), HiddenEnum> = BTreeMap::new();
    let mut lookups: HashSet<(Option<Atom>, Atom)> = HashSet::new();
    for ((namespace, name), scope) in enums {
      let Some(values) = indexes.get(&scope).copied() else {
        continue;
      };
      let owner = owners[&namespace];
      let group = groups.entry((namespace, scope)).or_insert_with(|| HiddenEnum {
        lookups: vec![],
        properties: vec![],
        values,
      });
      let is_inherited = owner.has_built_in(&name)
        || passed.changed.contains(&namespace)
        || symbols.has_base(namespace)
          && (passed.names.contains(&name) || symbols.has_inherited_member(namespace, &name));
      if is_inherited || owner.runs_code {
        for (member, _) in &hidden.values[values] {
          lookups.insert((Some(name.clone()), member.clone()));
          lookups.insert((None, member.clone()));
        }
        group.lookups.push(name.clone());
      }
      if !is_inherited {
        group.properties.push(name);
      }
    }
    for ((namespace, _), group) in groups {
      hidden.owners.entry(owners[&namespace].name).or_default().push(group);
    }
    for UnknownRead { enums, member, owner } in self.reads {
      let is_found = match enums.as_slice() {
        [] => lookups.contains(&(None, member.clone())),
        names => names
          .iter()
          .any(|name| lookups.contains(&(Some(name.clone()), member.clone()))),
      };
      if let Some(owner) = owner.filter(|_| is_found) {
        let name = <[Atom; 1]>::try_from(enums).ok().map(|[name]| name);
        hidden.reads.insert(owner, (name, member));
      }
    }
    hidden
  }
}

/// The declaration that creates a namespace.
#[derive(Clone, Copy)]
struct Owner {
  /// Whether it is a class or a function.
  is_callable: bool,
  /// Functions exist before all other statements.
  is_function: bool,
  /// The position of its name.
  name: Span,
  /// Whether it is a class whose declaration runs code of the program.
  runs_code: bool,
}

impl Owner {
  /// Whether the object has a member with this name from JavaScript, e.g. `call` for a function. A program can read it from any
  /// object, so an enum with this name does not hide it.
  fn has_built_in(&self, name: &str) -> bool {
    let is_object_member = matches!(
      name,
      "__defineGetter__" | "__defineSetter__" | "__lookupGetter__" | "__lookupSetter__" | "__proto__"
    ) || crate::inference::is_object_member(name);
    let is_function_member = matches!(
      name,
      "apply" | "arguments" | "bind" | "call" | "caller" | "length" | "name" | "prototype"
    );
    is_object_member || self.is_callable && is_function_member
  }
}

/// Whether a member of a class runs code when the program declares the class.
fn is_static_code(member: &ClassMember) -> bool {
  let value = match member {
    ClassMember::AutoAccessor(accessor) if accessor.is_static => &accessor.value,
    ClassMember::ClassProp(prop) if prop.is_static => &prop.value,
    ClassMember::PrivateProp(prop) if prop.is_static => &prop.value,
    ClassMember::StaticBlock(_) => return true,
    _ => return false,
  };
  let is_plain = |value: &Expr| matches!(value.unwrap_parens(), Expr::Arrow(_) | Expr::Fn(_) | Expr::Lit(_));
  value.as_ref().is_some_and(|value| !is_plain(value))
}

pub(crate) fn runs_code(class: &Class) -> bool {
  class.body.iter().any(is_static_code)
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
        Some(Decl::Class(class)) if !class.declare => {
          declared.push((&class.ident, true, false, runs_code(&class.class)))
        }
        Some(Decl::Fn(function)) if !function.declare && function.function.body.is_some() => {
          declared.push((&function.ident, true, true, false));
        }
        Some(Decl::TsEnum(enumeration)) if !enumeration.declare && !enumeration.is_const => {
          declared.push((&enumeration.id, false, false, false));
        }
        Some(Decl::TsModule(module)) if !module.declare => {
          let (TsModuleName::Ident(id), Some(body)) = (&module.id, &module.body) else {
            continue;
          };
          let (mut id, mut body) = (id, body);
          let block = loop {
            if is_instantiated_namespace_body(body) {
              declared.push((id, false, false, false));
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
  declared.sort_by_key(|(id, ..)| id.span.lo);
  for (id, is_callable, is_function, runs_code) in declared {
    let Some(scope) = symbols.declared_object(id) else {
      continue;
    };
    let owner = Owner {
      is_callable,
      is_function,
      name: id.span,
      runs_code,
    };
    let known = owners.entry(scope).or_insert(owner);
    if is_function && !known.is_function {
      *known = owner;
    }
  }
  owners
}

pub(crate) fn declaration(item: &ModuleItem) -> Option<&Decl> {
  match item {
    ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => Some(&export.decl),
    ModuleItem::Stmt(Stmt::Decl(decl)) => Some(decl),
    _ => None,
  }
}
