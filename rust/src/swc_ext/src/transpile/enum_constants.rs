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
//! If a class has static fields or blocks that run code, its first static block defines them, so that this code can use them.

use std::collections::HashSet;
use std::mem;

use swc_atoms::Atom;
use swc_common::{DUMMY_SP, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::cjs::object_constructor;
use super::namespaces::{descriptor_object, key_value};
use super::var_decl_imports::guard_directive;
use crate::diagnostics::{DiagnosticKind, ParseDiagnostic, ParseDiagnosticsError, span_to_range};
use crate::parse::ParsedSourceInner;
use crate::possible_enums::{HiddenEnum, HiddenEnums, declaration};
use crate::symbols::EnumConstants;
use crate::type_only::is_instantiated_namespace_body;

/// Substitute constant enum members before removing the aliases that qualify them.
pub(super) fn inline_constants(
  module: &mut Module,
  constants: &EnumConstants,
  names: &HashSet<Atom>,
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
  if !constants.literals.is_empty() || !constants.erased.is_empty() {
    module.visit_mut_with(&mut Inliner { constants });
  }
  if !constants.hidden.is_empty() {
    let (define, can_throw) = define_property(names, unresolved);
    let mut hidden = HiddenProperties {
      can_throw,
      define,
      enums: &constants.hidden,
    };
    hidden.add_to(&mut module.body);
  }
  Ok(())
}

struct Inliner<'a> {
  constants: &'a EnumConstants,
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

/// Defines the hidden properties as soon as their object exists.
struct HiddenProperties<'a> {
  can_throw: bool,
  define: Expr,
  enums: &'a HiddenEnums,
}

impl HiddenProperties<'_> {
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

  /// The properties for the enums of an object. The aliases of an enum share its value, as in TypeScript with
  /// `preserveConstEnums`.
  fn definitions(&self, id: &Ident, owner: &Expr) -> Vec<Stmt> {
    let mut definitions = vec![];
    for hidden in self.enums.get(&id.span).into_iter().flatten() {
      let Some((first, aliases)) = hidden.names.split_first() else {
        continue;
      };
      definitions.push(self.definition(owner, first, members_object(hidden)));
      for alias in aliases {
        let value = if Ident::verify_symbol(first).is_ok() {
          owner.clone().make_member(first.clone().into())
        } else {
          owner.clone().computed_member(Str::from(first.clone()))
        };
        definitions.push(self.definition(owner, alias, value.into()));
      }
    }
    definitions
  }

  fn definitions_after(&self, id: &Ident) -> Vec<ModuleItem> {
    let owner = Ident::new(id.sym.clone(), DUMMY_SP, id.ctxt).into();
    self.definitions(id, &owner).into_iter().map(ModuleItem::Stmt).collect()
  }

  fn add_to_class(&self, class: &mut ClassDecl) {
    let this = ThisExpr { span: DUMMY_SP }.into();
    let stmts = self.definitions(&class.ident, &this);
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
      definitions.extend(self.definitions_after(id));
    }
    let mut body = body;
    let block = loop {
      body = match body {
        TsNamespaceBody::TsModuleBlock(block) => break block,
        TsNamespaceBody::TsNamespaceDecl(child) => {
          if is_instantiated_namespace_body(&child.body) {
            definitions.extend(self.definitions_after(&child.id));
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
      let mut runs_code = false;
      if let Some(Decl::Class(class)) = declaration_mut(&mut item) {
        runs_code = class.class.body.iter().any(is_static_code);
        if runs_code {
          self.add_to_class(class);
        }
      }
      let definitions = match declaration(&item) {
        // A decorator can replace the class.
        Some(Decl::Class(class)) if !runs_code || !class.class.decorators.is_empty() => {
          self.definitions_after(&class.ident)
        }
        Some(Decl::Fn(function)) => {
          functions.extend(self.definitions_after(&function.ident));
          vec![]
        }
        Some(Decl::TsEnum(enumeration)) => self.definitions_after(&enumeration.id),
        _ => vec![],
      };
      items.push(item);
      items.extend(definitions);
    }
    insert_first(items, functions);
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

/// `{ A: 42 }`
fn members_object(hidden: &HiddenEnum) -> Expr {
  let members = hidden.members.iter().map(|(name, value)| {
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
  let members = ObjectLit {
    span: DUMMY_SP,
    props: members.collect(),
  };
  members.into()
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
