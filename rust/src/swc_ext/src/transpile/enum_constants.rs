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
//!   Reflect.defineProperty(N, "E", { value: { A: 42 }, configurable: true, writable: true });
//!   N.v = 1;
//! })(N || (N = {}));
//! ```

use std::collections::HashSet;
use std::mem;

use swc_atoms::Atom;
use swc_common::{DUMMY_SP, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::cjs::object_constructor;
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
    let define = define_property(names, unresolved);
    let mut hidden = HiddenProperties {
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

/// The function that defines a property and returns `false` for an object that does not take it, e.g. a frozen class.
fn define_property(names: &HashSet<Atom>, unresolved: SyntaxContext) -> Expr {
  let is_free = |name: &str| !names.contains(&Atom::from(name));
  let global = |name: &str| Expr::from(Ident::new(name.into(), DUMMY_SP, unresolved));
  let object = if is_free("Reflect") {
    global("Reflect")
  } else if is_free("globalThis") {
    global("globalThis").make_member("Reflect".into()).into()
  } else {
    object_constructor(names, unresolved)
  };
  object.make_member("defineProperty".into()).into()
}

fn property(name: &str, value: impl Into<Box<Expr>>) -> PropOrSpread {
  let property = KeyValueProp {
    key: PropName::Ident(name.into()),
    value: value.into(),
  };
  Prop::KeyValue(property).into()
}

/// Defines the hidden properties right after their object exists.
struct HiddenProperties<'a> {
  define: Expr,
  enums: &'a HiddenEnums,
}

impl HiddenProperties<'_> {
  /// `Reflect.defineProperty(N, "E", { value: { A: 42 }, configurable: true, writable: true });`
  fn definition(&self, owner: &Ident, hidden: &HiddenEnum) -> ModuleItem {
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
    let descriptor = ObjectLit {
      span: DUMMY_SP,
      props: vec![
        property("value", members),
        property("configurable", true),
        property("writable", true),
      ],
    };
    let args = vec![
      Ident::new(owner.sym.clone(), DUMMY_SP, owner.ctxt).as_arg(),
      Str::from(hidden.name.clone()).as_arg(),
      descriptor.as_arg(),
    ];
    self.define.clone().as_call(DUMMY_SP, args).into_stmt().into()
  }

  fn definitions(&self, owner: &Ident) -> Vec<ModuleItem> {
    let hidden = self.enums.get(&owner.span).into_iter().flatten();
    hidden.map(|hidden| self.definition(owner, hidden)).collect()
  }

  /// The properties of a namespace come before its own statements, which can already use them.
  fn add_to_namespace(&mut self, id: &Ident, body: &mut TsNamespaceBody) {
    let mut definitions = vec![];
    if is_instantiated_namespace_body(body) {
      definitions.extend(self.definitions(id));
    }
    let mut body = body;
    let block = loop {
      body = match body {
        TsNamespaceBody::TsModuleBlock(block) => break block,
        TsNamespaceBody::TsNamespaceDecl(child) => {
          if is_instantiated_namespace_body(&child.body) {
            definitions.extend(self.definitions(&child.id));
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
      let definitions = match declaration(&item) {
        Some(Decl::Class(class)) => self.definitions(&class.ident),
        Some(Decl::Fn(function)) => {
          functions.extend(self.definitions(&function.ident));
          vec![]
        }
        Some(Decl::TsEnum(enumeration)) => self.definitions(&enumeration.id),
        _ => vec![],
      };
      items.push(item);
      items.extend(definitions);
    }
    insert_first(items, functions);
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
