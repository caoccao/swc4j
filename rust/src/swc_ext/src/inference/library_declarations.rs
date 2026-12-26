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

//! Reads the declarations of `LIBRARY`. The names in them have no context, so no program can declare them.

use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};

use swc_atoms::Atom;
use swc_common::BytePos;
use swc_common::input::StringInput;
use swc_ecma_ast::*;
use swc_ecma_parser::{Lexer, Parser, Syntax, TsSyntax};
use swc_ecma_visit::{VisitMut, VisitMutWith};

use super::library_table::LIBRARY;
use super::types::UniqueSymbol;

/// The declaration of a type of the library.
pub(super) enum Declaration {
  Alias(Box<TsTypeAliasDecl>),
  Interface(Box<TsInterfaceDecl>),
}

/// The lines of the table for a type. Most programs need only a few of them, so each one is parsed when it is needed.
struct Source {
  declaration: OnceLock<Option<Declaration>>,
  /// The type parameters and the bases of an interface, or everything after the name of an alias.
  head: &'static str,
  is_alias: bool,
  /// The positions of the members that another declaration of the interface adds later.
  later: Vec<usize>,
  members: Vec<&'static str>,
  /// The names of the members that later versions add.
  recent: Vec<&'static str>,
}

static SOURCES: LazyLock<HashMap<&'static str, Source>> = LazyLock::new(sources);

/// The names that only stand for values.
const NAMESPACES: &[&str] = &["Intl", "Reflect", "globalThis"];

fn sources() -> HashMap<&'static str, Source> {
  let mut sources = HashMap::new();
  let mut lines = LIBRARY.lines().peekable();
  while let Some(line) = lines.next() {
    let mut members: Vec<&str> = vec![];
    let (mut later, mut recent) = (vec![], vec![]);
    while let Some(member) = lines.next_if(|line| line.starts_with(' ')) {
      let member = member.trim_start();
      if let Some(names) = member.strip_prefix("~ ") {
        recent.extend(names.split_ascii_whitespace());
        continue;
      }
      let overload = member.strip_prefix("+ ");
      let member = overload.unwrap_or(member);
      if overload.is_some() {
        later.push(members.iter().map(|member| count_names(member)).sum());
      }
      members.push(member);
    }
    let (is_alias, line) = match line.strip_prefix("type ") {
      Some(alias) => (true, alias),
      None => (false, line),
    };
    let end = if is_alias {
      line.find(['<', ' '])
    } else {
      [line.find('<'), line.find(" :")].into_iter().flatten().min()
    };
    let (names, head) = line.split_at(end.unwrap_or(line.len()));
    for name in names.split_ascii_whitespace() {
      let source = Source {
        declaration: OnceLock::new(),
        head,
        is_alias,
        later: later.clone(),
        members: members.clone(),
        recent: recent.clone(),
      };
      sources.insert(name, source);
    }
  }
  sources
}

/// The number of members in a line. A signature without a name is one, too.
fn count_names(member: &str) -> usize {
  let end = member.find(['(', '<', '?', ':', '[']).unwrap_or_default();
  member[..end].split_ascii_whitespace().count().max(1)
}

impl Source {
  /// The declaration in TypeScript.
  fn text(&self, name: &str) -> String {
    let local = name.rsplit('.').next().unwrap_or(name);
    if self.is_alias {
      return format!("type {local}{}", self.head);
    }
    let head = match self.head.rsplit_once(" : ") {
      Some((params, base)) => format!("{params} extends {base}"),
      None => self.head.to_owned(),
    };
    let mut text = format!("interface {local}{head} {{");
    for member in &self.members {
      let end = member.find(['(', '<', '?', ':', '[']).unwrap_or_default();
      let (names, ty) = member.split_at(end);
      if names.is_empty() || names == "new " {
        text += &format!("{member};");
      } else {
        for name in names.split_ascii_whitespace() {
          // A number is another key than the same text.
          text += &match name.parse::<usize>() {
            Ok(number) => format!("{number}{ty};"),
            Err(_) => format!("\"{name}\"{ty};"),
          };
        }
      }
    }
    text.push('}');
    replace_self(&text, name.strip_suffix("Constructor").unwrap_or(name))
  }

  fn parse(&self, name: &str) -> Option<Declaration> {
    let text = self.text(name);
    let input = StringInput::new(&text, BytePos(1), BytePos(1 + text.len() as u32));
    let lexer = Lexer::new(Syntax::Typescript(TsSyntax::default()), EsVersion::EsNext, input, None);
    let module = Parser::new_from(lexer).parse_module().ok()?;
    match module.body.into_iter().next()? {
      ModuleItem::Stmt(Stmt::Decl(Decl::TsInterface(mut interface))) => {
        interface.visit_mut_with(&mut SymbolNames);
        interface.visit_mut_with(&mut TypeParameterNames::new(name));
        Some(Declaration::Interface(interface))
      }
      ModuleItem::Stmt(Stmt::Decl(Decl::TsTypeAlias(alias))) => Some(Declaration::Alias(alias)),
      _ => None,
    }
  }
}

/// Replaces the word `Self`.
fn replace_self(text: &str, name: &str) -> String {
  let is_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
  let mut parts = text.split("Self");
  let mut result = parts.next().unwrap_or_default().to_owned();
  for part in parts {
    result += if is_word(part.chars().next()) { "Self" } else { name };
    result += part;
  }
  result
}

/// Gives the names of symbols, e.g. `"@iterator"`, the form that they have as members.
struct SymbolNames;

impl VisitMut for SymbolNames {
  fn visit_mut_expr(&mut self, key: &mut Expr) {
    let name = match key {
      Expr::Lit(Lit::Str(key)) => key.value.as_str().and_then(|key| key.strip_prefix('@')),
      _ => None,
    };
    if let Some(name) = name {
      *key = Ident::new_no_ctxt(UniqueSymbol::WellKnown(name.into()).name(), Default::default()).into();
    }
  }
}

/// Gives the type parameters of each signature names of their own. The overloads of a function are tried one after the other,
/// and what is known about `T` in one of them must not reach the next one.
struct TypeParameterNames<'a> {
  count: usize,
  /// The names around the current type and the new ones.
  known: Vec<(Atom, Atom)>,
  owner: &'a str,
}

impl<'a> TypeParameterNames<'a> {
  fn new(owner: &'a str) -> Self {
    Self {
      count: 0,
      known: vec![],
      owner,
    }
  }

  fn rename(&self, id: &mut Ident) {
    if let Some((_, name)) = self.known.iter().rfind(|(name, _)| *name == id.sym) {
      id.sym = name.clone();
    }
  }

  fn signature(&mut self, params: Option<&TsTypeParamDecl>, visit: impl FnOnce(&mut Self)) {
    let start = self.known.len();
    if let Some(params) = params {
      self.count += 1;
      for param in &params.params {
        let name = &param.name.sym;
        let own = format!("{name} {}{}", self.owner, self.count);
        self.known.push((name.clone(), own.into()));
      }
    }
    visit(self);
    self.known.truncate(start);
  }
}

impl VisitMut for TypeParameterNames<'_> {
  fn visit_mut_ts_call_signature_decl(&mut self, call: &mut TsCallSignatureDecl) {
    self.signature(call.type_params.clone().as_deref(), |this| {
      call.visit_mut_children_with(this)
    });
  }

  fn visit_mut_ts_construct_signature_decl(&mut self, construct: &mut TsConstructSignatureDecl) {
    self.signature(construct.type_params.clone().as_deref(), |this| {
      construct.visit_mut_children_with(this);
    });
  }

  fn visit_mut_ts_entity_name(&mut self, name: &mut TsEntityName) {
    if let TsEntityName::Ident(id) = name {
      self.rename(id);
    }
  }

  fn visit_mut_ts_method_signature(&mut self, method: &mut TsMethodSignature) {
    self.signature(method.type_params.clone().as_deref(), |this| {
      method.visit_mut_children_with(this);
    });
  }

  fn visit_mut_ts_type_param(&mut self, param: &mut TsTypeParam) {
    self.rename(&mut param.name);
    param.visit_mut_children_with(self);
  }
}

/// The declaration of a type.
pub(super) fn declaration(name: &str) -> Option<&'static Declaration> {
  let source = SOURCES.get(name)?;
  source.declaration.get_or_init(|| source.parse(name)).as_ref()
}

/// The names of the members that only later versions of the library declare in an interface.
pub(super) fn recent_members(name: &str) -> &'static [&'static str] {
  SOURCES.get(name).map_or(&[], |source| &source.recent)
}

/// The positions of the overloads that another declaration of an interface adds later. TypeScript tries them first.
pub(super) fn later_overloads(name: &str) -> &'static [usize] {
  SOURCES.get(name).map_or(&[], |source| &source.later)
}

/// Whether a type parameter of a declaration has a constraint, if the table has the declaration.
pub(super) fn has_constraint(name: &str, index: usize) -> Option<bool> {
  let params = match declaration(name)? {
    Declaration::Alias(alias) => &alias.type_params,
    Declaration::Interface(interface) => &interface.type_params,
  };
  Some(params.as_ref()?.params.get(index)?.constraint.is_some())
}

/// Whether the library declares a type with this name in the table.
pub(super) fn is_declared(name: &str) -> bool {
  SOURCES.contains_key(name) && !NAMESPACES.contains(&name)
}

/// The constructor and namespace values on the global object. Functions and numbers are already in its declaration.
pub(super) fn global_values() -> impl Iterator<Item = &'static str> {
  SOURCES
    .keys()
    .filter_map(|name| value_of_type(name))
    .chain(NAMESPACES.iter().copied())
    .chain(["undefined"])
}

/// Whether this is the value of a namespace instead of an open interface.
pub(crate) fn is_namespace(name: &str) -> bool {
  NAMESPACES.contains(&name)
}

/// The name of the type that a global value has, e.g. `DateConstructor` for `Date`.
pub(super) fn type_of_value(name: &str) -> Option<Atom> {
  match name {
    "Atomics" | "JSON" | "Math" | "Intl" | "Reflect" | "globalThis" => Some(name.into()),
    name if name.contains('.') => None,
    name => {
      let constructor = format!("{name}Constructor");
      let is_value = !matches!(name, "AsyncGeneratorFunction" | "GeneratorFunction") && is_declared(&constructor);
      is_value.then(|| constructor.into())
    }
  }
}

/// The global value whose type has a name such as `DateConstructor`.
pub(super) fn value_of_type(name: &str) -> Option<&str> {
  match name {
    "Atomics" | "JSON" | "Math" => Some(name),
    name => name
      .strip_suffix("Constructor")
      .filter(|name| type_of_value(name).is_some()),
  }
}

/// Whether a function or a number is a member of the global object.
pub(super) fn is_global_name(name: &str) -> bool {
  has_member("globalThis", name)
}

/// Whether a library object already supplies the value of an added type declaration.
pub(crate) fn has_member(namespace: &str, name: &str) -> bool {
  let source = SOURCES.get(namespace);
  source.is_some_and(|source| {
    let mut names = source.members.iter().map(|member| {
      let end = member.find(['(', '<', '?', ':']).unwrap_or_default();
      member[..end].split_ascii_whitespace()
    });
    names.any(|mut names| names.any(|known| known == name))
  })
}

#[test]
fn test_declarations() {
  for (name, source) in SOURCES.iter() {
    assert!(declaration(name).is_some(), "{}", source.text(name));
    if let Some(Declaration::Interface(interface)) = declaration(name) {
      let count: usize = source.members.iter().map(|member| count_names(member)).sum();
      assert_eq!(interface.body.body.len(), count, "{name}");
    }
  }
}
