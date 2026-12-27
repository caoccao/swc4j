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

use swc_atoms::{Atom, Wtf8Atom};
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Span};
use swc_ecma_ast::*;
use swc_ecma_utils::number::ToJsString;
use swc_ecma_utils::{ExprFactory, StmtLike};
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::constant_helpers::{ConstantHelpers, temporary};
use super::es_decorators::legacy_class_decorators;
use super::names::{HostNames, reserve_from};
use super::namespaces::key_value;
use super::optional_chains::{CallVariable, asserted_value, is_chain, is_chain_in_parens, part_before, without_chain};
use super::output_syntax::is_es_decorator;
use super::var_decl_imports::guard_directive;
use super::{DecoratorsTranspileOption, ModuleKind, TranspileOptions};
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
  host: &mut HostNames,
  options: &TranspileOptions,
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
  let names = &mut host.names;
  let hidden = &constants.hidden;
  let has_reads = !hidden.reads.is_empty();
  let mut helpers = has_reads.then(|| {
    // The options can ask for a module, although its code has no import and no export.
    let script = (hidden.is_shared && options.module_kind != Some(ModuleKind::Esm)).then(|| &*source.text);
    let eval_name = host
      .has_direct_eval
      .then(|| super::constant_helpers::hash(&source.text));
    ConstantHelpers::new(names, script, eval_name)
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
    bases: vec![],
    global: true,
    in_parameter: false,
    names,
    next_base: 0,
    next_key: 0,
    entries: HashMap::new(),
    enums: hidden,
    helpers: &mut helpers,
    is_legacy: matches!(options.decorators, DecoratorsTranspileOption::LegacyTypeScript { .. }),
    text: &source.text,
    values,
  };
  module.visit_mut_with(&mut members);
  members.add_to(&mut module.body);
  let entries = members.entries;
  let bases = members.bases;
  let mut added = helpers.declarations();
  added.extend(bases.into_iter().map(ModuleItem::from));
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

impl Inliner<'_> {
  /// Visit a part of the code with another place for the variable of an optional call.
  fn visit_in<T>(&mut self, place: CallVariable, visit: impl FnOnce(&mut Self) -> T) -> T {
    let previous = self
      .helpers
      .as_deref_mut()
      .map(|helpers| std::mem::replace(&mut helpers.call_variable, place));
    let result = visit(self);
    if let (Some(helpers), Some(previous)) = (self.helpers.as_deref_mut(), previous) {
      helpers.call_variable = previous;
    }
    result
  }

  /// Visit the body of a function, and return the variable that its code needs.
  fn visit_body(&mut self, body: &mut impl VisitMutWith<Self>) -> Option<Stmt> {
    let is_needed = |this: &mut Self, value: bool| {
      let helpers = this.helpers.as_deref_mut();
      helpers.is_some_and(|helpers| std::mem::replace(&mut helpers.has_function_call, value))
    };
    let previous = is_needed(self, false);
    self.visit_in(CallVariable::Function, |this| body.visit_mut_with(this));
    let has_call = is_needed(self, previous);
    let helpers = self.helpers.as_deref().filter(|_| has_call)?;
    Some(temporary(&helpers.call))
  }

  fn visit_function_body(&mut self, body: &mut Option<FunctionBody>) {
    if let Some(body) = body
      && let Some(variable) = self.visit_body(&mut body.stmts)
    {
      insert_first(&mut body.stmts, vec![variable]);
    }
  }
}

impl VisitMut for Inliner<'_> {
  noop_visit_mut_type!();

  fn visit_mut_arrow_expr(&mut self, arrow: &mut ArrowExpr) {
    self.visit_in(CallVariable::None, |this| arrow.params.visit_mut_with(this));
    match &mut *arrow.body {
      ArrowFunctionBody::Expr(value) => {
        if let Some(variable) = self.visit_body(value) {
          let result = ReturnStmt {
            span: DUMMY_SP,
            arg: Some(value.take()),
          };
          *arrow.body = ArrowFunctionBody::FunctionBody(FunctionBody {
            span: DUMMY_SP,
            stmts: vec![variable, result.into()],
          });
        }
      }
      ArrowFunctionBody::FunctionBody(body) => {
        if let Some(variable) = self.visit_body(&mut body.stmts) {
          insert_first(&mut body.stmts, vec![variable]);
        }
      }
    }
  }

  fn visit_mut_auto_accessor(&mut self, accessor: &mut AutoAccessor) {
    accessor.decorators.visit_mut_with(self);
    accessor.key.visit_mut_with(self);
    self.visit_in(CallVariable::None, |this| accessor.value.visit_mut_with(this));
  }

  fn visit_mut_call_expr(&mut self, call: &mut CallExpr) {
    match &mut call.callee {
      Callee::Expr(callee) => self.visit_callee(callee),
      callee => callee.visit_mut_with(self),
    }
    call.args.visit_mut_with(self);
  }

  fn visit_mut_class_prop(&mut self, property: &mut ClassProp) {
    property.decorators.visit_mut_with(self);
    property.key.visit_mut_with(self);
    self.visit_in(CallVariable::None, |this| property.value.visit_mut_with(this));
  }

  fn visit_mut_constructor(&mut self, constructor: &mut Constructor) {
    self.visit_in(CallVariable::None, |this| constructor.params.visit_mut_with(this));
    self.visit_function_body(&mut constructor.body);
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

  fn visit_mut_function(&mut self, function: &mut Function) {
    function.decorators.visit_mut_with(self);
    for param in &mut function.params {
      param.decorators.visit_mut_with(self);
      self.visit_in(CallVariable::None, |this| param.pat.visit_mut_with(this));
    }
    self.visit_function_body(&mut function.body);
  }

  fn visit_mut_private_prop(&mut self, property: &mut PrivateProp) {
    property.decorators.visit_mut_with(self);
    self.visit_in(CallVariable::None, |this| property.value.visit_mut_with(this));
  }

  fn visit_mut_static_block(&mut self, block: &mut StaticBlock) {
    if let Some(variable) = self.visit_body(&mut block.body.stmts) {
      block.body.stmts.insert(0, variable);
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
    self.visit_in(CallVariable::None, |this| body.visit_mut_children_with(this));
  }
}

/// Keeps the values as soon as their object exists.
struct HiddenMembers<'a> {
  /// Temporaries for base classes and the keys of fields that need a named evaluation.
  bases: Vec<Stmt>,
  global: bool,
  in_parameter: bool,
  names: &'a mut HashSet<Atom>,
  next_base: usize,
  next_key: usize,
  /// The code for enums, by their positions.
  entries: HashMap<Span, Expr>,
  enums: &'a HiddenEnums,
  helpers: &'a mut ConstantHelpers,
  is_legacy: bool,
  text: &'a str,
  values: Vec<Expr>,
}

impl HiddenMembers<'_> {
  /// `{ __proto__: null, E: { __proto__: null, A: 42 } }`, if the namespace has any enums.
  fn table(&self, id: &Ident) -> Option<Expr> {
    let enums = self.enums.owners.get(&id.span)?.iter();
    let enums = enums.map(|(name, values)| (name.clone().into(), self.values[*values].clone()));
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
    let place = if self.enums.derived.contains(&class.span) {
      self.keep_base(class)
    } else {
      None
    };
    if table.is_none() && place.is_none() {
      return;
    }
    let is_decorated = self.decorate(class, &mut table, place.as_ref());
    if is_decorated && !self.is_legacy {
      return;
    }
    // Only a class with a base class needs its enums.
    let add = if place.is_some() { "_inheritEnums" } else { "_addEnums" };
    let class_value = std::iter::once(ThisExpr { span: DUMMY_SP }.into());
    let entry = self.helpers.call(add, class_value.chain(place).chain(table));
    let block = StaticBlock {
      span: DUMMY_SP,
      body: BlockStmt {
        stmts: vec![entry.into_stmt()],
        ..Default::default()
      },
    };
    class.body.insert(0, ClassMember::StaticBlock(block));
  }

  /// Keep the enum table in the invocation that evaluates the class. A computed key can reenter,
  /// suspend or throw. No pending record should retain the constructor if the static block never runs.
  fn keep_base(&mut self, class: &mut Class) -> Option<Expr> {
    let base = class.super_class.take()?;
    let place = self.slot(false);
    let save = self
      .helpers
      .call("_extend", [*base])
      .make_assign_to(AssignOp::Assign, place.clone().into());
    let value = SeqExpr {
      span: DUMMY_SP,
      exprs: vec![save.into(), self.helpers.call("_take", []).into()],
    };
    class.super_class = Some(value.wrap_with_paren().into());
    Some(*Box::<Expr>::from(place))
  }

  /// Storage for a base or a field key, local to the function that evaluates the class.
  fn slot(&mut self, is_key: bool) -> SimpleAssignTarget {
    // Dynamic eval can refer to any ordinary name. Use the same reserved space as the script helpers.
    let name = match &mut self.helpers.eval_name {
      Some(next) => super::constant_helpers::reserve_helper(self.names, next),
      None if is_key => reserve_from(self.names, "_field", &mut self.next_key),
      None => reserve_from(self.names, "_base", &mut self.next_base),
    };
    if let Some(script) = self.helpers.script.as_ref().filter(|_| self.global) {
      SimpleAssignTarget::Member(Ident::new_no_ctxt(script.clone(), DUMMY_SP).make_member(name.into()))
    } else {
      self.bases.push(temporary(&name));
      SimpleAssignTarget::Ident(Ident::new_no_ctxt(name, DUMMY_SP).into())
    }
  }

  /// When the initializer needs a wrapper, use the actual property key inside it.
  fn property_name(&mut self, key: &mut PropName) -> Option<Expr> {
    if let Some(name) = field_name(key) {
      return Some(Str::from(name).into());
    }
    let PropName::Computed(computed) = key else { return None };
    let slot = self.slot(true);
    let value = self.helpers.call("_fieldKey", [*computed.expr.take()]);
    computed.expr = value.make_assign_to(AssignOp::Assign, slot.clone().into()).into();
    Some(*Box::<Expr>::from(slot))
  }

  fn decorate(&mut self, class: &mut Class, table: &mut Option<Expr>, place: Option<&Expr>) -> bool {
    if self.is_legacy {
      for decorator in legacy_class_decorators(class) {
        *decorator = self.helpers.call("_keepEnums", [decorator.take()]);
      }
      return true;
    }
    // The last decorator runs first. The check of the output reports the invalid ones.
    let mut place = place.cloned();
    let text = self.text;
    let decorators = class.decorators.iter_mut().rev();
    for decorator in decorators.filter(|decorator| is_es_decorator(decorator, text)) {
      self.helpers.bind(&mut decorator.expr, false);
      let mut args = vec![*decorator.expr.take()];
      args.extend(table.take());
      if let Some(place) = place.take() {
        args.resize_with(2, || *Expr::undefined(DUMMY_SP));
        // The decorator expression can run before the extends expression.
        args.push(
          ArrowExpr {
            body: Box::new(ArrowFunctionBody::Expr(place.into())),
            ..Default::default()
          }
          .into(),
        );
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

  fn parameters(&mut self, params: &mut impl VisitMutWith<Self>) {
    let outer = std::mem::replace(&mut self.in_parameter, true);
    params.visit_mut_with(self);
    self.in_parameter = outer;
  }

  fn local(&mut self, code: &mut impl VisitMutWith<Self>) -> Vec<Stmt> {
    let outer = std::mem::take(&mut self.bases);
    let global = std::mem::take(&mut self.global);
    let in_parameter = std::mem::take(&mut self.in_parameter);
    code.visit_mut_with(self);
    self.in_parameter = in_parameter;
    self.global = global;
    std::mem::replace(&mut self.bases, outer)
  }

  /// A class created in a loop keeps the key of that iteration, including after the loop returns.
  fn loop_body(&mut self, body: &mut Stmt) {
    let mut stmts = self.local(body);
    if stmts.is_empty() {
      return;
    }
    make_lexical(&mut stmts);
    stmts.push(body.take());
    *body = BlockStmt {
      stmts,
      ..Default::default()
    }
    .into();
  }

  /// A field or a default initializer can run again before the first evaluation completes.
  fn initializer(&mut self, value: &mut Expr, name: Option<Atom>) {
    self.named_initializer(value, |_| name.map(|name| Str::from(name).into()));
  }

  fn named_initializer(&mut self, value: &mut Expr, name: impl FnOnce(&mut Self) -> Option<Expr>) {
    // Keep an object literal intact so that the engine supplies the name from its computed key.
    // Moving an object containing direct eval could change the scope of its declarations.
    if self.in_parameter {
      match skip_assertions(value) {
        Expr::Class(_) => {}
        expr if assigns_class(expr) => {}
        Expr::Object(_) if self.helpers.eval_name.is_none() => {}
        _ => return value.visit_mut_with(self),
      }
    }
    let mut stmts = self.local(value);
    if stmts.is_empty() {
      return;
    }
    let mut result = value.take();
    let mut params = vec![];
    let mut args = vec![];
    if matches!(skip_assertions(&result), Expr::Class(class) if class.ident.is_none())
      && let Some(mut key) = name(self)
    {
      // Reentrant evaluation of the class may overwrite the outer slot before the final lookup.
      if !key.is_lit() {
        let saved = Ident::new_no_ctxt(self.helpers.key.clone(), DUMMY_SP);
        args.push(key.as_arg());
        params.push(saved.clone().into());
        key = saved.into();
      }
      // Preserve the name supplied by the initializer without introducing a class binding.
      let prop = Prop::KeyValue(KeyValueProp {
        // Some engines name a computed property only after static initialization.
        key: match &key {
          Expr::Lit(Lit::Str(name)) if name.value != "__proto__" => PropName::Str(name.clone()),
          _ => PropName::Computed(ComputedPropName {
            span: DUMMY_SP,
            expr: key.clone().into(),
          }),
        },
        value: result.into(),
      });
      result = ObjectLit {
        span: DUMMY_SP,
        props: vec![prop.into()],
      }
      .computed_member(key)
      .into();
    }
    stmts.push(
      ReturnStmt {
        span: DUMMY_SP,
        arg: Some(result.into()),
      }
      .into(),
    );
    *value = ArrowExpr {
      params,
      body: Box::new(ArrowFunctionBody::FunctionBody(FunctionBody { span: DUMMY_SP, stmts })),
      ..Default::default()
    }
    .wrap_with_paren()
    .as_call(DUMMY_SP, args);
  }
}

fn make_lexical(stmts: &mut [Stmt]) {
  for stmt in stmts {
    if let Stmt::Decl(Decl::Var(var)) = stmt {
      var.kind = VarDeclKind::Let;
    }
  }
}

/// Keep the assignment with the class so the engine supplies the name after type erasure.
fn assigns_class(expr: &Expr) -> bool {
  matches!(expr, Expr::Assign(assign) if matches!(assign.op,
    AssignOp::Assign | AssignOp::AndAssign | AssignOp::OrAssign | AssignOp::NullishAssign
  ) && skip_assertions(&assign.right).is_class())
}

/// A runtime key retains every UTF-16 code unit, including a leading NUL or a lone surrogate.
fn field_name(key: &PropName) -> Option<Wtf8Atom> {
  Some(match key {
    PropName::Ident(id) => id.sym.clone().into(),
    PropName::Str(s) => s.value.clone(),
    PropName::Num(n) => n.value.to_js_string().into(),
    PropName::BigInt(n) => n.value.to_string().into(),
    PropName::Computed(key) => match &*key.expr {
      Expr::Lit(Lit::Str(s)) => s.value.clone(),
      Expr::Lit(Lit::Num(n)) => n.value.to_js_string().into(),
      Expr::Tpl(t) if t.exprs.is_empty() => t.quasis.first()?.cooked.clone()?,
      _ => return None,
    },
  })
}

impl VisitMut for HiddenMembers<'_> {
  noop_visit_mut_type!();

  fn visit_mut_arrow_expr(&mut self, arrow: &mut ArrowExpr) {
    self.parameters(&mut arrow.params);
    match &mut *arrow.body {
      ArrowFunctionBody::Expr(value) => {
        let mut stmts = self.local(value);
        if !stmts.is_empty() {
          stmts.push(
            ReturnStmt {
              span: DUMMY_SP,
              arg: Some(value.take()),
            }
            .into(),
          );
          *arrow.body = ArrowFunctionBody::FunctionBody(FunctionBody { span: DUMMY_SP, stmts });
        }
      }
      ArrowFunctionBody::FunctionBody(body) => body.visit_mut_with(self),
    }
  }

  fn visit_mut_assign_pat(&mut self, pat: &mut AssignPat) {
    if !self.in_parameter {
      return pat.visit_mut_children_with(self);
    }
    pat.left.visit_mut_with(self);
    self.initializer(&mut pat.right, pat.left.as_ident().map(|id| id.sym.clone()));
  }

  fn visit_mut_assign_pat_prop(&mut self, prop: &mut AssignPatProp) {
    if !self.in_parameter {
      return prop.visit_mut_children_with(self);
    }
    if let Some(value) = &mut prop.value {
      self.initializer(value, Some(prop.key.sym.clone()));
    }
  }

  fn visit_mut_auto_accessor(&mut self, accessor: &mut AutoAccessor) {
    accessor.decorators.visit_mut_with(self);
    accessor.key.visit_mut_with(self);
    if let Some(value) = &mut accessor.value {
      match &mut accessor.key {
        Key::Private(key) => self.initializer(value, Some(format!("#{}", key.name).into())),
        Key::Public(key) => self.named_initializer(value, |this| this.property_name(key)),
      }
    }
  }

  fn visit_mut_stmt(&mut self, stmt: &mut Stmt) {
    let mut target = &mut *stmt;
    while let Stmt::Labeled(label) = target {
      target = &mut label.body;
    }
    // A class in a repeated test, update or binding needs a fresh key on each evaluation.
    // Keep yield, await and direct eval in the surrounding function.
    let (mut head, body) = match target {
      Stmt::DoWhile(stmt) => (self.local(&mut stmt.test), &mut stmt.body),
      Stmt::While(stmt) => (self.local(&mut stmt.test), &mut stmt.body),
      Stmt::For(stmt) => {
        stmt.init.visit_mut_with(self);
        let mut head = self.local(&mut stmt.test);
        head.extend(self.local(&mut stmt.update));
        (head, &mut stmt.body)
      }
      Stmt::ForIn(stmt) => {
        stmt.right.visit_mut_with(self);
        (self.local(&mut stmt.left), &mut stmt.body)
      }
      Stmt::ForOf(stmt) => {
        stmt.right.visit_mut_with(self);
        (self.local(&mut stmt.left), &mut stmt.body)
      }
      _ => return target.visit_mut_children_with(self),
    };
    self.loop_body(body);
    if head.is_empty() {
      return;
    }
    make_lexical(&mut head);
    let next = super::es_decorators::move_head_with(stmt, head, |name| {
      let name = match &mut self.helpers.eval_name {
        Some(next) => super::constant_helpers::reserve_helper(self.names, next),
        None => reserve_from(self.names, name, &mut self.next_key),
      };
      Ident::new_no_ctxt(name, DUMMY_SP)
    });
    if let Some(next) = next {
      let mut stmts = vec![temporary(&next.sym)];
      make_lexical(&mut stmts);
      stmts.push(stmt.take());
      *stmt = BlockStmt {
        stmts,
        ..Default::default()
      }
      .into();
    }
  }

  fn visit_mut_class_decl(&mut self, class: &mut ClassDecl) {
    class.class.visit_mut_children_with(self);
    self.add_to_class(Some(&class.ident), &mut class.class);
  }

  fn visit_mut_class_expr(&mut self, class: &mut ClassExpr) {
    class.class.visit_mut_children_with(self);
    self.add_to_class(None, &mut class.class);
  }

  fn visit_mut_class_prop(&mut self, prop: &mut ClassProp) {
    prop.decorators.visit_mut_with(self);
    prop.key.visit_mut_with(self);
    if let Some(value) = &mut prop.value {
      self.named_initializer(value, |this| this.property_name(&mut prop.key));
    }
  }

  fn visit_mut_private_prop(&mut self, prop: &mut PrivateProp) {
    prop.decorators.visit_mut_with(self);
    if let Some(value) = &mut prop.value {
      self.initializer(value, Some(format!("#{}", prop.key.name).into()));
    }
  }

  fn visit_mut_constructor(&mut self, constructor: &mut Constructor) {
    self.parameters(&mut constructor.params);
    constructor.body.visit_mut_with(self);
  }

  fn visit_mut_param(&mut self, param: &mut Param) {
    param.decorators.visit_mut_with(self);
    self.parameters(&mut param.pat);
  }

  fn visit_mut_static_block(&mut self, block: &mut StaticBlock) {
    let variables = self.local(&mut block.body.stmts);
    insert_first(&mut block.body.stmts, variables);
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    if self.in_parameter && (expr.is_class() || assigns_class(expr)) {
      self.initializer(expr, None);
    } else {
      expr.visit_mut_children_with(self);
    }
  }

  fn visit_mut_key_value_prop(&mut self, prop: &mut KeyValueProp) {
    prop.key.visit_mut_with(self);
    if self.in_parameter {
      if prop.key.is_computed() {
        self.named_initializer(&mut prop.value, |this| this.property_name(&mut prop.key));
      } else {
        let name = field_name(&prop.key).filter(|name| name != "__proto__");
        self.named_initializer(&mut prop.value, |_| name.map(|n| Str::from(n).into()));
      }
    } else {
      prop.value.visit_mut_with(self);
    }
  }

  fn visit_mut_function_body(&mut self, body: &mut FunctionBody) {
    let variables = self.local(&mut body.stmts);
    insert_first(&mut body.stmts, variables);
  }
}

/// `{ __proto__: null, A: 42 }`, which has no members of other objects.
fn plain_object(members: impl IntoIterator<Item = (Wtf8Atom, Expr)>) -> ObjectLit {
  let prototype = key_value("__proto__", Lit::Null(Null { span: DUMMY_SP }).into());
  let members = members.into_iter().map(|(name, value)| {
    let key = if name == "__proto__" {
      // The name alone would set the prototype.
      PropName::Computed(ComputedPropName {
        span: DUMMY_SP,
        expr: Str::from(name).into(),
      })
    } else if let Some(text) = name.as_str().filter(|s| Ident::verify_symbol(s).is_ok()) {
      PropName::Ident(text.into())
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
fn insert_first<T: StmtLike>(items: &mut Vec<T>, added: Vec<T>) {
  let is_directive = |item: &&T| {
    let stmt = item.as_stmt().and_then(Stmt::as_expr);
    stmt.is_some_and(|stmt| matches!(&*stmt.expr, Expr::Lit(Lit::Str(_))))
  };
  let start = items.iter().take_while(is_directive).count();
  items.splice(start..start, added);
}
