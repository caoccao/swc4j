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
//! The values of constant enums, which do not exist at runtime.
//!
//! Most members are replaced by their values. If the type of an object is not known, as in `o.E.A`, the member stays as it is
//! for any object. A namespace that the object can be keeps the values in a property that only reflection shows:
//!
//! ```js
//! (function(N) {
//!   Reflect.defineProperty(N, "E", { __proto__: null, value: { A: 42 }, configurable: true, writable: true });
//!   N.v = 1;
//! })(N || (N = {}));
//! ```
//!
//! A property would replace the name of a function `N` for an enum `name`, or a member of a base class. The code of a class
//! would also see a property that exists before it. In these cases, the values are in a list instead, and `o.name.A` becomes
//! `_withConstants(o, "name", "A").name.A`:
//!
//! ```js
//! _constants = { owner: N, name: "name", values: { __proto__: null, A: 42 }, next: _constants };
//! ```

use std::collections::HashSet;
use std::mem;
use std::sync::LazyLock;

use swc_atoms::Atom;
use swc_common::sync::Lrc;
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, FileName, SourceMap, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_parser::parse_file_as_script;
use swc_ecma_utils::{DropSpan, ExprFactory};
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::cjs::object_constructor;
use super::names::{reserve, reserve_from};
use super::namespaces::{descriptor_object, key_value};
use super::var_decl_imports::guard_directive;
use crate::diagnostics::{DiagnosticKind, ParseDiagnostic, ParseDiagnosticsError, span_to_range};
use crate::parse::ParsedSourceInner;
use crate::possible_enums::{HiddenEnum, HiddenEnums, declaration, runs_code};
use crate::symbols::EnumConstants;
use crate::type_only::is_instantiated_namespace_body;

/// Substitute constant enum members before removing the aliases that qualify them.
pub(super) fn inline_constants(
  module: &mut Module,
  constants: &EnumConstants,
  names: &mut HashSet<Atom>,
  unresolved: SyntaxContext,
  source: &ParsedSourceInner,
) -> Result<(), ParseDiagnosticsError> {
  if let Some(span) = constants.unresolved {
    return Err(ParseDiagnosticsError(vec![ParseDiagnostic::new(
      DiagnosticKind::Invalid("Cannot resolve const enum member".into()),
      span_to_range(span),
      &source.specifier,
      &source.text,
    )]));
  }
  let hidden = &constants.hidden;
  let lookup = (!hidden.reads.is_empty()).then(|| Lookup {
    function: reserve(names, "_withConstants"),
    list: reserve(names, "_constants"),
  });
  if !constants.literals.is_empty() || !constants.erased.is_empty() || lookup.is_some() {
    let lookup = lookup.as_ref();
    module.visit_mut_with(&mut Inliner { constants, lookup });
  }
  if !hidden.is_empty() {
    let (define, can_throw) = define_property(names, unresolved);
    let (values, shared) = shared_values(hidden, names);
    let object = object_constructor(names, unresolved);
    let mut added = lookup
      .as_ref()
      .map(|lookup| lookup.declarations(&object))
      .unwrap_or_default();
    added.extend(shared);
    let mut hidden = HiddenMembers {
      can_throw,
      define,
      enums: hidden,
      lookup: lookup.as_ref(),
      values,
    };
    hidden.add_to(&mut module.body);
    insert_first(&mut module.body, added);
  }
  Ok(())
}

/// The names of the function that looks for the constants of an object, and of the list with them.
struct Lookup {
  function: Atom,
  list: Atom,
}

static FUNCTION: LazyLock<Option<FnDecl>> = LazyLock::new(|| {
  let source_map = Lrc::new(SourceMap::default());
  let name = FileName::Custom("enum_constants.js".into()).into();
  let file = source_map.new_source_file(name, include_str!("enum_constants.js"));
  let script = parse_file_as_script(&file, Default::default(), EsVersion::latest(), None, &mut vec![]);
  let mut function = script.ok()?.body.into_iter().find_map(|stmt| match stmt {
    Stmt::Decl(Decl::Fn(function)) => Some(function),
    _ => None,
  })?;
  function.visit_mut_with(&mut DropSpan);
  Some(function)
});

impl Lookup {
  /// The list, which the scripts of a program share if they have the same name for it, and the function.
  fn declarations(&self, object: &Expr) -> Vec<ModuleItem> {
    let list = Decl::Var(Box::new(VarDecl {
      kind: VarDeclKind::Var,
      decls: vec![VarDeclarator {
        span: DUMMY_SP,
        name: Ident::new_no_ctxt(self.list.clone(), DUMMY_SP).into(),
        init: None,
        definite: false,
      }],
      ..Default::default()
    }));
    let function = FUNCTION.clone().map(|mut function| {
      function.visit_mut_with(&mut LookupNames { lookup: self, object });
      Decl::Fn(function)
    });
    let declarations = std::iter::once(list).chain(function);
    declarations.map(|decl| Stmt::Decl(decl).into()).collect()
  }

  /// `_constants = { owner: N, name: "E", values: { __proto__: null, A: 42 }, next: _constants };`
  fn entry(&self, owner: &Expr, name: &Atom, values: Expr) -> Stmt {
    let list = Ident::new_no_ctxt(self.list.clone(), DUMMY_SP);
    let entry = ObjectLit {
      span: DUMMY_SP,
      props: vec![
        key_value("owner", owner.clone()),
        key_value("name", Str::from(name.clone()).into()),
        key_value("values", values),
        key_value("next", list.clone().into()),
      ],
    };
    let entry = Expr::from(entry);
    entry.make_assign_to(AssignOp::Assign, list.into()).into_stmt()
  }
}

/// Puts the names of a file into the function.
struct LookupNames<'a> {
  lookup: &'a Lookup,
  object: &'a Expr,
}

impl VisitMut for LookupNames<'_> {
  noop_visit_mut_type!();

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    if expr.is_ident_ref_to("Object") {
      *expr = self.object.clone();
    } else {
      expr.visit_mut_children_with(self);
    }
  }

  fn visit_mut_ident(&mut self, id: &mut Ident) {
    match &*id.sym {
      "_constants" => id.sym = self.lookup.list.clone(),
      "_withConstants" => id.sym = self.lookup.function.clone(),
      _ => {}
    }
  }
}

/// The values of each enum, and the variables for the ones that several places use.
fn shared_values(enums: &HiddenEnums, names: &mut HashSet<Atom>) -> (Vec<Expr>, Vec<ModuleItem>) {
  let mut uses = vec![0; enums.values.len()];
  for group in enums.owners.values().flatten() {
    uses[group.values] += group.lookups.len() + usize::from(!group.properties.is_empty());
  }
  let has_lookups = enums.owners.values().flatten().any(|group| !group.lookups.is_empty());
  let mut next = 0;
  let mut declarations = vec![];
  let values = enums.values.iter().zip(uses).map(|(members, uses)| {
    let mut object = members_object(members);
    if has_lookups {
      // The function that looks for a member must not find the ones of all objects.
      let prototype = key_value("__proto__", Lit::Null(Null { span: DUMMY_SP }).into());
      object.props.insert(0, prototype);
    }
    if uses < 2 {
      return object.into();
    }
    let name = Ident::new_no_ctxt(reserve_from(names, "_enum", &mut next), DUMMY_SP);
    let decl = Expr::from(object).into_var_decl(VarDeclKind::Var, name.clone().into());
    declarations.push(Stmt::Decl(decl.into()).into());
    name.into()
  });
  (values.collect(), declarations)
}

struct Inliner<'a> {
  constants: &'a EnumConstants,
  lookup: Option<&'a Lookup>,
}

fn member_of(expr: &Expr) -> Option<&MemberExpr> {
  match expr {
    Expr::Member(member) => Some(member),
    Expr::OptChain(chain) => chain.base.as_member(),
    _ => None,
  }
}

impl VisitMut for Inliner<'_> {
  noop_visit_mut_type!();

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    if let Some(value) = member_of(expr).and_then(|member| self.constants.literals.get(&member.span)) {
      *expr = value.clone();
    } else {
      expr.visit_mut_children_with(self);
    }
  }

  fn visit_mut_member_expr(&mut self, member: &mut MemberExpr) {
    let read = self.constants.hidden.reads.get(&member.span);
    member.visit_mut_children_with(self);
    if let (Some((name, enum_member)), Some(lookup)) = (read, self.lookup) {
      let name = name
        .clone()
        .map_or_else(|| *Expr::undefined(DUMMY_SP), |name| Str::from(name).into());
      let args = vec![
        member.obj.take().as_arg(),
        name.as_arg(),
        Str::from(enum_member.clone()).as_arg(),
      ];
      let function = Ident::new_no_ctxt(lookup.function.clone(), DUMMY_SP);
      member.obj = function.as_call(DUMMY_SP, args).into();
    }
  }

  fn visit_mut_stmt(&mut self, stmt: &mut Stmt) {
    // A synthesized string must end the directive prologue even before TypeScript stripping.
    let was_member = matches!(stmt, Stmt::Expr(stmt) if member_of(&stmt.expr).is_some());
    stmt.visit_mut_children_with(self);
    if was_member {
      guard_directive(Some(stmt));
    }
  }

  fn visit_mut_ts_module_block(&mut self, body: &mut TsModuleBlock) {
    body.body.retain_mut(|item| match item {
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(alias)) => {
        if let Some(value) = self.constants.literals.get(&alias.id.span) {
          let decl = Decl::Var(Box::new(
            value.clone().into_var_decl(VarDeclKind::Const, alias.id.clone().into()),
          ));
          *item = if alias.is_export {
            ModuleDecl::ExportDecl(ExportDecl { span: alias.span, decl }).into()
          } else {
            Stmt::Decl(decl).into()
          };
        }
        true
      }
      ModuleItem::Stmt(Stmt::Decl(Decl::TsEnum(decl)))
      | ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(ExportDecl {
        decl: Decl::TsEnum(decl),
        ..
      })) => !self.constants.erased.contains(&decl.id.span),
      _ => true,
    });
    body.visit_mut_children_with(self);
  }
}

/// The function that defines a property, and whether it throws for an object that does not take it, e.g. for a frozen class.
fn define_property(names: &HashSet<Atom>, unresolved: SyntaxContext) -> (Expr, bool) {
  let is_free = |name: &str| !names.contains(&Atom::from(name));
  let global = |name: &str| Expr::from(Ident::new(name.into(), DUMMY_SP, unresolved));
  let (object, can_throw) = if is_free("Reflect") {
    (global("Reflect"), false)
  } else if is_free("globalThis") {
    (global("globalThis").make_member("Reflect".into()).into(), false)
  } else {
    (object_constructor(names, unresolved), true)
  };
  (object.make_member("defineProperty".into()).into(), can_throw)
}

/// Keeps the values as soon as their object exists.
struct HiddenMembers<'a> {
  can_throw: bool,
  define: Expr,
  enums: &'a HiddenEnums,
  lookup: Option<&'a Lookup>,
  values: Vec<Expr>,
}

impl HiddenMembers<'_> {
  /// `Reflect.defineProperty(N, "E", { __proto__: null, value: { A: 42 }, configurable: true, writable: true });`
  fn definition(&self, owner: &Expr, name: &Atom, value: Expr) -> Stmt {
    let descriptor = descriptor_object(vec![
      key_value("value", value),
      key_value("configurable", true.into()),
      key_value("writable", true.into()),
    ]);
    let args = vec![
      owner.clone().as_arg(),
      Str::from(name.clone()).as_arg(),
      descriptor.as_arg(),
    ];
    let stmt = self.define.clone().as_call(DUMMY_SP, args).into_stmt();
    if !self.can_throw {
      return stmt;
    }
    let block = |stmts: Vec<Stmt>| BlockStmt {
      stmts,
      ..Default::default()
    };
    let handler = CatchClause {
      span: DUMMY_SP,
      param: None,
      body: block(vec![]),
    };
    Stmt::Try(Box::new(TryStmt {
      span: DUMMY_SP,
      block: block(vec![stmt]),
      handler: Some(handler),
      finalizer: None,
    }))
  }

  fn enums_of(&self, id: &Ident) -> impl Iterator<Item = &HiddenEnum> {
    self.enums.owners.get(&id.span).into_iter().flatten()
  }

  /// The entries for the enums of an object in the list.
  fn entries(&self, id: &Ident, owner: &Expr) -> Vec<Stmt> {
    let mut entries = vec![];
    if let Some(lookup) = self.lookup {
      for hidden in self.enums_of(id) {
        let names = hidden.lookups.iter();
        entries.extend(names.map(|name| lookup.entry(owner, name, self.values[hidden.values].clone())));
      }
    }
    entries
  }

  /// The properties for the enums of an object. The aliases of an enum share its value, as in TypeScript with
  /// `preserveConstEnums`.
  fn properties(&self, id: &Ident, owner: &Expr) -> Vec<Stmt> {
    let mut definitions = vec![];
    for hidden in self.enums_of(id) {
      let Some((first, aliases)) = hidden.properties.split_first() else {
        continue;
      };
      let values = &self.values[hidden.values];
      definitions.push(self.definition(owner, first, values.clone()));
      for alias in aliases {
        let value = if values.is_ident() {
          values.clone()
        } else if Ident::verify_symbol(first).is_ok() {
          owner.clone().make_member(first.clone().into()).into()
        } else {
          owner.clone().computed_member(Str::from(first.clone())).into()
        };
        definitions.push(self.definition(owner, alias, value));
      }
    }
    definitions
  }

  fn definitions_after(&self, id: &Ident, has_entries: bool) -> Vec<ModuleItem> {
    let owner = Ident::new(id.sym.clone(), DUMMY_SP, id.ctxt).into();
    let mut stmts = if has_entries { self.entries(id, &owner) } else { vec![] };
    stmts.extend(self.properties(id, &owner));
    stmts.into_iter().map(ModuleItem::Stmt).collect()
  }

  /// The code of a class can already read its enums, but must not see any property.
  fn add_to_class(&self, class: &mut ClassDecl) {
    let this = ThisExpr { span: DUMMY_SP }.into();
    let stmts = self.entries(&class.ident, &this);
    if !stmts.is_empty() {
      let block = StaticBlock {
        span: DUMMY_SP,
        body: BlockStmt {
          stmts,
          ..Default::default()
        },
      };
      class.class.body.insert(0, ClassMember::StaticBlock(block));
    }
  }

  /// The properties of a namespace come before its own statements, which can already use them.
  fn add_to_namespace(&mut self, id: &Ident, body: &mut TsNamespaceBody) {
    let mut definitions = vec![];
    if is_instantiated_namespace_body(body) {
      definitions.extend(self.definitions_after(id, true));
    }
    let mut body = body;
    let block = loop {
      body = match body {
        TsNamespaceBody::TsModuleBlock(block) => break block,
        TsNamespaceBody::TsNamespaceDecl(child) => {
          if is_instantiated_namespace_body(&child.body) {
            definitions.extend(self.definitions_after(&child.id, true));
          }
          &mut child.body
        }
      };
    };
    self.add_to(&mut block.body);
    insert_first(&mut block.body, definitions);
  }

  fn add_to(&mut self, items: &mut Vec<ModuleItem>) {
    let mut functions = vec![];
    for item in mem::take(items) {
      let mut item = item;
      if let Some(Decl::TsModule(module)) = declaration_mut(&mut item)
        && let (TsModuleName::Ident(id), Some(body), false) = (&module.id, &mut module.body, module.declare)
      {
        self.add_to_namespace(id, body);
      }
      let mut has_entries = true;
      if let Some(Decl::Class(class)) = declaration_mut(&mut item)
        && runs_code(&class.class)
      {
        self.add_to_class(class);
        // A decorator can replace the class.
        has_entries = !class.class.decorators.is_empty();
      }
      let definitions = match declaration(&item) {
        Some(Decl::Class(class)) => self.definitions_after(&class.ident, has_entries),
        Some(Decl::Fn(function)) => {
          functions.extend(self.definitions_after(&function.ident, true));
          vec![]
        }
        Some(Decl::TsEnum(enumeration)) => self.definitions_after(&enumeration.id, true),
        _ => vec![],
      };
      items.push(item);
      items.extend(definitions);
    }
    insert_first(items, functions);
  }
}

/// `{ A: 42 }`
fn members_object(members: &[(Atom, Expr)]) -> ObjectLit {
  let members = members.iter().map(|(name, value)| {
    let key = if name == "__proto__" {
      // The name alone would set the prototype.
      PropName::Computed(ComputedPropName {
        span: DUMMY_SP,
        expr: Str::from(name.clone()).into(),
      })
    } else if Ident::verify_symbol(name).is_ok() {
      PropName::Ident(name.clone().into())
    } else {
      PropName::Str(name.clone().into())
    };
    let property = KeyValueProp {
      key,
      value: Box::new(value.clone()),
    };
    Prop::KeyValue(property).into()
  });
  ObjectLit {
    span: DUMMY_SP,
    props: members.collect(),
  }
}

fn declaration_mut(item: &mut ModuleItem) -> Option<&mut Decl> {
  match item {
    ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => Some(&mut export.decl),
    ModuleItem::Stmt(Stmt::Decl(decl)) => Some(decl),
    _ => None,
  }
}

/// Add statements before all others, but after the directives.
fn insert_first(items: &mut Vec<ModuleItem>, added: Vec<ModuleItem>) {
  let is_directive = |item: &&ModuleItem| matches!(item, ModuleItem::Stmt(Stmt::Expr(stmt)) if matches!(&*stmt.expr, Expr::Lit(Lit::Str(_))));
  let start = items.iter().take_while(is_directive).count();
  items.splice(start..start, added);
}
