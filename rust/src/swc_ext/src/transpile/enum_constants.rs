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
//! The values of constant enums, which do not exist at runtime.
//!
//! Most members are replaced by their values. If the type of an object is not known, as in `o.E.A`, the object can still be
//! a namespace of the program. Such a read then looks for the values in a table, and all other objects keep their own members:
//!
//! ```js
//! (function(N) {
//!   _addEnums(N, { __proto__: null, E: { __proto__: null, A: 42 } });
//!   N.v = 1;
//! })(N || (N = {}));
//! _enumOf(o, "E", "A").A;
//! ```
//!
//! The function cannot get an object in the middle of an optional chain such as `x?.n.E.A`, which is a condition then. See
//! `enum_constants.js` for the functions.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Span};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::DecoratorsTranspileOption;
use super::constant_helpers::ConstantHelpers;
use super::es_decorators::legacy_class_decorators;
use super::namespaces::key_value;
use super::optional_chains::{asserted_value, is_chain, is_chain_in_parens, part_before, without_chain};
use super::output_syntax::is_es_decorator;
use super::var_decl_imports::guard_directive;
use crate::diagnostics::{DiagnosticKind, ParseDiagnostic, ParseDiagnosticsError, span_to_range};
use crate::inference::skip_assertions;
use crate::parse::ParsedSourceInner;
use crate::possible_enums::HiddenEnums;
use crate::symbols::{EnumConstants, written_name};
use crate::type_only::is_instantiated_namespace_body;

/// Substitute constant enum members before removing the aliases that qualify them. Returns the code that the bodies of
/// ordinary enums have to start with, by the positions of their declarations.
pub(super) fn inline_constants(
  module: &mut Module,
  constants: &EnumConstants,
  names: &mut HashSet<Atom>,
  decorators: &DecoratorsTranspileOption,
  source: &ParsedSourceInner,
) -> Result<HashMap<Span, Expr>, ParseDiagnosticsError> {
  if let Some(span) = constants.unresolved {
    return Err(ParseDiagnosticsError(vec![ParseDiagnostic::new(
      DiagnosticKind::Invalid("Cannot resolve const enum member".into()),
      span_to_range(span),
      &source.specifier,
      &source.text,
    )]));
  }
  let hidden = &constants.hidden;
  let has_reads = !hidden.reads.is_empty();
  let mut helpers = has_reads.then(|| {
    let script = hidden.is_shared.then(|| &*source.text);
    ConstantHelpers::new(names, script)
  });
  if !constants.literals.is_empty() || !constants.erased.is_empty() || has_reads {
    let helpers = helpers.as_mut();
    module.visit_mut_with(&mut Inliner { constants, helpers });
  }
  let Some(mut helpers) = helpers else {
    return Ok(HashMap::new());
  };
  let (values, shared) = shared_values(hidden, &mut helpers, names);
  let mut members = HiddenMembers {
    entries: HashMap::new(),
    enums: hidden,
    helpers: &mut helpers,
    is_legacy: matches!(decorators, DecoratorsTranspileOption::LegacyTypeScript { .. }),
    names,
    text: &source.text,
    values,
  };
  module.visit_mut_with(&mut DerivedClasses(&mut members));
  members.add_to(&mut module.body);
  let entries = members.entries;
  let mut added = helpers.declarations();
  added.extend(shared);
  insert_first(&mut module.body, added);
  Ok(entries)
}

/// The values of each enum, and the variables for the ones that several places use.
fn shared_values(
  enums: &HiddenEnums,
  helpers: &mut ConstantHelpers,
  names: &mut HashSet<Atom>,
) -> (Vec<Expr>, Vec<ModuleItem>) {
  let mut uses = vec![0; enums.values.len()];
  for (_, values) in enums.owners.values().flatten() {
    uses[*values] += 1;
  }
  let values = enums
    .values
    .iter()
    .map(|members| Expr::from(plain_object(members.iter().cloned())));
  let mut values: Vec<_> = values.collect();
  let is_shared = |index: &usize| uses[*index] > 1;
  let indexes: Vec<_> = (0..values.len()).filter(is_shared).collect();
  let shared = indexes.iter().map(|index| values[*index].take()).collect();
  let (shared, declarations) = helpers.share(shared, names);
  for (index, name) in indexes.into_iter().zip(shared) {
    values[index] = name;
  }
  (values, declarations)
}

struct Inliner<'a> {
  constants: &'a EnumConstants,
  helpers: Option<&'a mut ConstantHelpers>,
}

fn member_of(expr: &Expr) -> Option<&MemberExpr> {
  match expr {
    Expr::Member(member) => Some(member),
    Expr::OptChain(chain) => chain.base.as_member(),
    _ => None,
  }
}

impl Inliner<'_> {
  /// Replaces the constants in a chain. The members after one are ordinary members then, unless they are optional.
  fn inline(&self, expr: &mut Expr) {
    if let Some(value) = member_of(expr).and_then(|member| self.constants.literals.get(&member.span)) {
      *expr = value.clone();
      return;
    }
    match expr {
      Expr::OptChain(chain) => {
        let before = part_before(&mut chain.base);
        self.inline(before);
        if !chain.optional && !is_chain(before) {
          *expr = without_chain(chain);
        }
      }
      Expr::TsNonNull(assertion) => self.inline(&mut assertion.expr),
      _ => {}
    }
  }

  /// Whether a chain reads an enum that needs a condition for the parts before it.
  fn needs_condition(&self, expr: &Expr) -> bool {
    match expr {
      Expr::OptChain(chain) => {
        let is_read = |member: &MemberExpr| self.constants.hidden.reads.contains_key(&member.span);
        chain.base.as_member().is_some_and(is_read)
          || self.needs_condition(match &*chain.base {
            OptChainBase::Call(call) => &call.callee,
            OptChainBase::Member(member) => &member.obj,
          })
      }
      Expr::TsNonNull(assertion) => self.needs_condition(&assertion.expr),
      _ => false,
    }
  }

  /// Visit the parts of a chain that is complete.
  fn visit_chain(&mut self, expr: &mut Expr) {
    match expr {
      Expr::OptChain(chain) => match &mut *chain.base {
        OptChainBase::Call(call) => {
          call.args.visit_mut_with(self);
          self.visit_callee(&mut call.callee);
        }
        OptChainBase::Member(member) => {
          member.prop.visit_mut_with(self);
          self.visit_chain(&mut member.obj);
        }
      },
      Expr::TsNonNull(assertion) => self.visit_chain(&mut assertion.expr),
      _ => expr.visit_mut_with(self),
    }
  }

  /// Visit the part of a call before its arguments. Even in parentheses, the end of a chain knows its object.
  fn visit_callee(&mut self, callee: &mut Expr) {
    if is_chain(callee) {
      return self.visit_chain(callee);
    }
    if is_chain_in_parens(callee)
      && self.needs_condition(skip_assertions(callee))
      && let Some(helpers) = self.helpers.as_deref_mut()
    {
      helpers.bind_call(callee);
    }
    callee.visit_mut_with(self);
  }

  /// `delete x?.n.E.A.v` is true without a value before the `?.`. Only the rest of the chain has something to delete.
  fn split_delete(&mut self, expr: &mut Expr) -> bool {
    let Expr::Unary(unary) = expr else { return false };
    if unary.op != UnaryOp::Delete || !self.needs_condition(skip_assertions(&unary.arg)) {
      return false;
    }
    while let Some(value) = asserted_value(&mut unary.arg) {
      unary.arg = value.take();
    }
    let Some(helpers) = self.helpers.as_deref_mut() else {
      return false;
    };
    let Some(rest) = helpers.split(&mut unary.arg) else {
      return false;
    };
    *rest = UnaryExpr {
      span: DUMMY_SP,
      op: UnaryOp::Delete,
      arg: rest.take().into(),
    }
    .into();
    *expr = *unary.arg.take();
    if let Expr::Paren(ParenExpr { expr, .. }) = expr
      && let Expr::Cond(condition) = &mut **expr
    {
      condition.cons = Lit::from(true).into();
    }
    true
  }
}

impl VisitMut for Inliner<'_> {
  noop_visit_mut_type!();

  fn visit_mut_call_expr(&mut self, call: &mut CallExpr) {
    match &mut call.callee {
      Callee::Expr(callee) => self.visit_callee(callee),
      callee => callee.visit_mut_with(self),
    }
    call.args.visit_mut_with(self);
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    self.inline(expr);
    self.split_delete(expr);
    let mut rest = &mut *expr;
    while self.needs_condition(rest)
      && let Some(helpers) = self.helpers.as_deref_mut()
    {
      match helpers.split(rest) {
        Some(next) => rest = next,
        None => return,
      }
    }
    if is_chain(expr) {
      return self.visit_chain(expr);
    }
    expr.visit_mut_children_with(self);
    if let Expr::Member(member) = expr
      && let Some(enum_member) = self.constants.hidden.reads.get(&member.span)
      && let Some(helpers) = self.helpers.as_deref_mut()
    {
      let name = match (written_name(&member.prop), &mut member.prop) {
        (Some(name), _) => Str::from(name).into(),
        (None, MemberProp::Computed(key)) => *key.expr.take(),
        (None, _) => return,
      };
      let args = [*member.obj.take(), name, Str::from(enum_member.clone()).into()];
      *expr = helpers.call("_enumOf", args);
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

  fn visit_mut_tagged_tpl(&mut self, tagged: &mut TaggedTpl) {
    self.visit_callee(&mut tagged.tag);
    tagged.tpl.visit_mut_with(self);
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

/// Keeps the values as soon as their object exists.
struct HiddenMembers<'a> {
  /// The code for enums, by their positions.
  entries: HashMap<Span, Expr>,
  enums: &'a HiddenEnums,
  helpers: &'a mut ConstantHelpers,
  is_legacy: bool,
  names: &'a mut HashSet<Atom>,
  text: &'a str,
  values: Vec<Expr>,
}

impl HiddenMembers<'_> {
  /// `{ __proto__: null, E: { __proto__: null, A: 42 } }`, if the namespace has any enums.
  fn table(&self, id: &Ident) -> Option<Expr> {
    let enums = self.enums.owners.get(&id.span)?.iter();
    let enums = enums.map(|(name, values)| (name.clone(), self.values[*values].clone()));
    Some(plain_object(enums).into())
  }

  fn entry(&mut self, id: &Ident) -> Option<Expr> {
    let table = self.table(id)?;
    let owner = Ident::new(id.sym.clone(), DUMMY_SP, id.ctxt);
    Some(self.helpers.call("_addEnums", [owner.into(), table]))
  }

  /// The first code of a class adds the enums, so that all other code of the class can use them. Its decorators can
  /// return another class, which then needs the same enums. They run before the static code, unless they are legacy ones.
  fn add_to_class(&mut self, id: Option<&Ident>, class: &mut Class) {
    let mut table = id.and_then(|id| self.table(id));
    let base = if self.enums.derived.contains(&class.span) {
      self.keep_base(class)
    } else {
      None
    };
    if table.is_none() && base.is_none() {
      return;
    }
    let is_decorated = self.decorate(class, &mut table, base.as_ref());
    if is_decorated && !self.is_legacy {
      return;
    }
    // Only a class with a base class needs its enums.
    let add = if base.is_some() { "_inheritEnums" } else { "_addEnums" };
    let class_value = std::iter::once(ThisExpr { span: DUMMY_SP }.into());
    let entry = self.helpers.call(add, class_value.chain(base).chain(table));
    let block = StaticBlock {
      span: DUMMY_SP,
      body: BlockStmt {
        stmts: vec![entry.into_stmt()],
        ..Default::default()
      },
    };
    class.body.insert(0, ClassMember::StaticBlock(block));
  }

  /// Keeps the value of the base class, because the class itself only leads to it with functions that other code can change.
  fn keep_base(&mut self, class: &mut Class) -> Option<Expr> {
    let base = self.helpers.base(self.names);
    let target = SimpleAssignTarget::try_from(Box::new(base.clone())).ok()?;
    let value = class.super_class.take()?;
    let is_unnamed = match skip_assertions(&value) {
      Expr::Arrow(_) => true,
      Expr::Class(class) => class.ident.is_none(),
      Expr::Fn(function) => function.ident.is_none(),
      _ => false,
    };
    let value = if is_unnamed {
      // The assignment would give it a name.
      Expr::from(SeqExpr {
        span: DUMMY_SP,
        exprs: vec![Number::from(0).into(), value],
      })
      .wrap_with_paren()
      .into()
    } else {
      value
    };
    let assign = value.make_assign_to(AssignOp::Assign, target.into());
    class.super_class = Some(assign.wrap_with_paren().into());
    Some(base)
  }

  fn decorate(&mut self, class: &mut Class, table: &mut Option<Expr>, base: Option<&Expr>) -> bool {
    if self.is_legacy {
      for decorator in legacy_class_decorators(class) {
        *decorator = self.helpers.call("_keepEnums", [decorator.take()]);
      }
      return true;
    }
    // The last decorator runs first. The check of the output reports the invalid ones.
    let mut base = base.cloned();
    let text = self.text;
    let decorators = class.decorators.iter_mut().rev();
    for decorator in decorators.filter(|decorator| is_es_decorator(decorator, text)) {
      self.helpers.bind(&mut decorator.expr);
      let mut args = vec![*decorator.expr.take()];
      args.extend(table.take());
      if let Some(base) = base.take() {
        args.resize_with(2, || *Expr::undefined(DUMMY_SP));
        // The decorator starts before the base class has a value.
        let get_base = ArrowExpr {
          body: Box::new(ArrowFunctionBody::Expr(base.into())),
          ..Default::default()
        };
        args.push(get_base.into());
      }
      *decorator.expr = self.helpers.call("_keepEnums", args);
      decorator.span = DUMMY_SP;
    }
    !class.decorators.is_empty()
  }

  /// The entry of a namespace comes before its own statements, which can already use it.
  fn add_to_namespace(&mut self, id: &Ident, body: &mut TsNamespaceBody) {
    let mut entries = vec![];
    if is_instantiated_namespace_body(body) {
      entries.extend(self.entry(id));
    }
    let mut body = body;
    let block = loop {
      body = match body {
        TsNamespaceBody::TsModuleBlock(block) => break block,
        TsNamespaceBody::TsNamespaceDecl(child) => {
          if is_instantiated_namespace_body(&child.body) {
            entries.extend(self.entry(&child.id));
          }
          &mut child.body
        }
      };
    };
    self.add_to(&mut block.body);
    let entries = entries.into_iter().map(|entry| entry.into_stmt().into());
    insert_first(&mut block.body, entries.collect());
  }

  fn add_to(&mut self, items: &mut Vec<ModuleItem>) {
    let mut functions = vec![];
    for item in items.iter_mut() {
      match declaration_mut(item) {
        Some(Decl::Class(class)) if self.enums.owners.contains_key(&class.ident.span) => {
          self.add_to_class(Some(&class.ident), &mut class.class);
        }
        Some(Decl::Fn(function)) => functions.extend(self.entry(&function.ident)),
        Some(Decl::TsEnum(enumeration)) => {
          let entry = self.entry(&enumeration.id);
          self.entries.extend(entry.map(|entry| (enumeration.span, entry)));
        }
        Some(Decl::TsModule(module)) => {
          if let (TsModuleName::Ident(id), Some(body), false) = (&module.id, &mut module.body, module.declare) {
            self.add_to_namespace(id, body);
          }
        }
        _ => {}
      }
    }
    let functions = functions.into_iter().map(|entry| entry.into_stmt().into());
    insert_first(items, functions.collect());
  }
}

/// Adds the enums of the base classes to all classes that are no declaration of a namespace.
struct DerivedClasses<'h, 'a>(&'h mut HiddenMembers<'a>);

impl VisitMut for DerivedClasses<'_, '_> {
  noop_visit_mut_type!();

  fn visit_mut_class_decl(&mut self, class: &mut ClassDecl) {
    class.class.visit_mut_children_with(self);
    // The other ones get all of their enums at once.
    if !self.0.enums.owners.contains_key(&class.ident.span) {
      self.0.add_to_class(None, &mut class.class);
    }
  }

  fn visit_mut_class_expr(&mut self, class: &mut ClassExpr) {
    class.class.visit_mut_children_with(self);
    self.0.add_to_class(None, &mut class.class);
  }
}

/// `{ __proto__: null, A: 42 }`, which has no members of other objects.
fn plain_object(members: impl IntoIterator<Item = (Atom, Expr)>) -> ObjectLit {
  let prototype = key_value("__proto__", Lit::Null(Null { span: DUMMY_SP }).into());
  let members = members.into_iter().map(|(name, value)| {
    let key = if name == "__proto__" {
      // The name alone would set the prototype.
      PropName::Computed(ComputedPropName {
        span: DUMMY_SP,
        expr: Str::from(name).into(),
      })
    } else if Ident::verify_symbol(&name).is_ok() {
      PropName::Ident(name.into())
    } else {
      PropName::Str(name.into())
    };
    let value = Box::new(value);
    Prop::KeyValue(KeyValueProp { key, value }).into()
  });
  ObjectLit {
    span: DUMMY_SP,
    props: std::iter::once(prototype).chain(members).collect(),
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
