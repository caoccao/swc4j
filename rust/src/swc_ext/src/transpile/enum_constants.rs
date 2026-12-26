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
//! a namespace of the program. Such a read then looks for the values in a map, and all other objects keep their own members:
//!
//! ```js
//! (function(N) {
//!   _constants.set(N, { __proto__: null, E: { __proto__: null, A: 42 } });
//!   N.v = 1;
//! })(N || (N = {}));
//! _withConstants(o, "E", "A").E.A;
//! ```
//!
//! The function cannot get an object in the middle of an optional chain such as `x?.n.E.A`, which is a condition then.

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

use super::names::{reserve, reserve_from};
use super::namespaces::key_value;
use super::optional_chains::{ChainNames, is_chain, part_before};
use super::var_decl_imports::guard_directive;
use crate::diagnostics::{DiagnosticKind, ParseDiagnostic, ParseDiagnosticsError, span_to_range};
use crate::inference::skip_assertions;
use crate::parse::ParsedSourceInner;
use crate::possible_enums::HiddenEnums;
use crate::symbols::{EnumConstants, written_name};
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
  let mut lookup = (!hidden.reads.is_empty()).then(|| Lookup {
    chains: ChainNames {
      has_link: false,
      has_method: false,
      link: reserve(names, "_link"),
      method: reserve(names, "_methodOf"),
    },
    function: reserve(names, "_withConstants"),
    has_key: false,
    key: reserve(names, "_key"),
    map: reserve(names, "_constants"),
  });
  if !constants.literals.is_empty() || !constants.erased.is_empty() || lookup.is_some() {
    let lookup = lookup.as_mut();
    module.visit_mut_with(&mut Inliner { constants, lookup });
  }
  if let Some(lookup) = lookup {
    let (values, shared) = shared_values(hidden, names);
    let global = |name: &str| global_value(name, names, unresolved);
    let mut added = lookup.declarations(hidden.is_shared, global("WeakMap"), global("Reflect"));
    added.extend(shared);
    let mut hidden = HiddenMembers {
      enums: hidden,
      map: Ident::new_no_ctxt(lookup.map, DUMMY_SP).into(),
      values,
    };
    module.visit_mut_with(&mut DerivedClasses(&hidden));
    hidden.add_to(&mut module.body);
    insert_first(&mut module.body, added);
  }
  Ok(())
}

/// The names of the function that looks for the constants of an object, of the map with them, and of the variable for a key
/// that the code must not calculate twice.
struct Lookup {
  chains: ChainNames,
  function: Atom,
  has_key: bool,
  key: Atom,
  map: Atom,
}

static FUNCTIONS: LazyLock<Vec<FnDecl>> = LazyLock::new(|| {
  let source_map = Lrc::new(SourceMap::default());
  let name = FileName::Custom("enum_constants.js".into()).into();
  let file = source_map.new_source_file(name, include_str!("enum_constants.js"));
  let script = parse_file_as_script(&file, Default::default(), EsVersion::latest(), None, &mut vec![]);
  let functions = script.map(|script| script.body).unwrap_or_default().into_iter();
  let functions = functions.filter_map(|stmt| match stmt {
    Stmt::Decl(Decl::Fn(mut function)) => {
      function.visit_mut_with(&mut DropSpan);
      Some(function)
    }
    _ => None,
  });
  functions.collect()
});

impl Lookup {
  /// The map, which the scripts of a program share if they have the same name for it, and the functions.
  fn declarations(&self, is_shared: bool, weak_map: Expr, reflect: Expr) -> Vec<ModuleItem> {
    let variable = |name: &Atom, init: Option<Expr>| VarDeclarator {
      span: DUMMY_SP,
      name: Ident::new_no_ctxt(name.clone(), DUMMY_SP).into(),
      init: init.map(Box::new),
      definite: false,
    };
    let mut map = Expr::from(NewExpr {
      callee: Box::new(weak_map),
      args: Some(vec![]),
      ..Default::default()
    });
    if is_shared {
      let known = Ident::new_no_ctxt(self.map.clone(), DUMMY_SP);
      map = known.make_bin(BinaryOp::NullishCoalescing, map);
    }
    let mut variables = vec![variable(&self.map, Some(map))];
    if self.has_key {
      variables.push(variable(&self.key, None));
    }
    if self.chains.has_link {
      variables.push(variable(&self.chains.link, None));
    }
    let variables = Decl::Var(Box::new(VarDecl {
      kind: VarDeclKind::Var,
      decls: variables,
      ..Default::default()
    }));
    let is_used = |function: &&FnDecl| &*function.ident.sym != "_methodOf" || self.chains.has_method;
    let functions = FUNCTIONS.iter().filter(is_used).cloned().map(|mut function| {
      let lookup = self;
      let reflect = &reflect;
      function.visit_mut_with(&mut LookupNames { lookup, reflect });
      Decl::Fn(function)
    });
    let declarations = std::iter::once(variables).chain(functions);
    declarations.map(|decl| Stmt::Decl(decl).into()).collect()
  }

  /// `_withConstants(o, "E", "A").E` for `o.E`, or `_withConstants(o, _key = f(), "A")[_key]` for `o[f()]`.
  fn look_for(&mut self, member: &mut MemberExpr, enum_member: &Atom) {
    let name = match (written_name(&member.prop), &mut member.prop) {
      (Some(name), _) => Str::from(name).into(),
      (None, MemberProp::Computed(key)) if is_simple(&key.expr) => (*key.expr).clone(),
      (None, MemberProp::Computed(key)) => {
        self.has_key = true;
        let variable = Ident::new_no_ctxt(self.key.clone(), DUMMY_SP);
        let value = std::mem::replace(&mut key.expr, variable.clone().into());
        value.make_assign_to(AssignOp::Assign, variable.into())
      }
      (None, _) => return,
    };
    let args = vec![
      member.obj.take().as_arg(),
      name.as_arg(),
      Str::from(enum_member.clone()).as_arg(),
    ];
    let function = Ident::new_no_ctxt(self.function.clone(), DUMMY_SP);
    member.obj = function.as_call(DUMMY_SP, args).into();
  }
}

/// Whether an expression is only a name, which code can read twice.
fn is_simple(expr: &Expr) -> bool {
  skip_assertions(expr).is_ident()
}

/// Puts the names of a file into the functions.
struct LookupNames<'a> {
  lookup: &'a Lookup,
  reflect: &'a Expr,
}

impl VisitMut for LookupNames<'_> {
  noop_visit_mut_type!();

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    if matches!(expr, Expr::Ident(id) if &*id.sym == "Reflect") {
      *expr = self.reflect.clone();
    } else {
      expr.visit_mut_children_with(self);
    }
  }

  fn visit_mut_ident(&mut self, id: &mut Ident) {
    match &*id.sym {
      "_constants" => id.sym = self.lookup.map.clone(),
      "_methodOf" => id.sym = self.lookup.chains.method.clone(),
      "_withConstants" => id.sym = self.lookup.function.clone(),
      _ => {}
    }
  }
}

/// A global value, also if the program has something else with its name.
fn global_value(name: &str, names: &HashSet<Atom>, unresolved: SyntaxContext) -> Expr {
  let is_free = |name: &str| !names.contains(&Atom::from(name));
  let global = |name: &str| Ident::new(name.into(), DUMMY_SP, unresolved);
  if !is_free(name) && is_free("globalThis") {
    global("globalThis").make_member(name.into()).into()
  } else {
    global(name).into()
  }
}

/// The values of each enum, and the variables for the ones that several places use.
fn shared_values(enums: &HiddenEnums, names: &mut HashSet<Atom>) -> (Vec<Expr>, Vec<ModuleItem>) {
  let mut uses = vec![0; enums.values.len()];
  for (_, values) in enums.owners.values().flatten() {
    uses[*values] += 1;
  }
  let mut next = 0;
  let mut declarations = vec![];
  let values = enums.values.iter().zip(uses).map(|(members, uses)| {
    let object = Expr::from(plain_object(members.iter().cloned()));
    if uses < 2 {
      return object;
    }
    let name = Ident::new_no_ctxt(reserve_from(names, "_enum", &mut next), DUMMY_SP);
    let decl = object.into_var_decl(VarDeclKind::Var, name.clone().into());
    declarations.push(Stmt::Decl(decl.into()).into());
    name.into()
  });
  (values.collect(), declarations)
}

struct Inliner<'a> {
  constants: &'a EnumConstants,
  lookup: Option<&'a mut Lookup>,
}

fn member_of(expr: &Expr) -> Option<&MemberExpr> {
  match expr {
    Expr::Member(member) => Some(member),
    Expr::OptChain(chain) => chain.base.as_member(),
    _ => None,
  }
}

/// Whether the function can get the object of a member and its key where the member is. In the middle of a chain, this needs a
/// value that can also be missing.
fn is_readable(expr: &Expr) -> bool {
  let Some(member) = member_of(expr) else { return true };
  let is_optional = expr.as_opt_chain().is_some_and(|chain| chain.optional);
  let has_simple_key = match &member.prop {
    MemberProp::Computed(key) => written_name(&member.prop).is_some() || is_simple(&key.expr),
    _ => true,
  };
  if is_optional {
    has_simple_key
  } else {
    !is_chain(&member.obj)
  }
}

impl Inliner<'_> {
  /// Whether a chain has a constant that needs a condition for the parts before it.
  fn needs_condition(&self, expr: &Expr) -> bool {
    match expr {
      Expr::OptChain(chain) => {
        let is_read = |member: &MemberExpr| self.constants.hidden.reads.contains_key(&member.span);
        if chain.base.as_member().is_some_and(is_read) && !is_readable(expr) {
          return true;
        }
        self.needs_condition(match &*chain.base {
          OptChainBase::Call(call) => &call.callee,
          OptChainBase::Member(member) => &member.obj,
        })
      }
      Expr::TsNonNull(assertion) => self.needs_condition(&assertion.expr),
      _ => false,
    }
  }

  /// Visit a chain whose value has to stay the one of a chain, e.g. in `delete x?.n.v` and `(x?.n.m)()`.
  fn visit_chain(&mut self, expr: &mut Expr) {
    match expr {
      Expr::OptChain(chain) => {
        match &mut *chain.base {
          OptChainBase::Call(call) => call.args.visit_mut_with(self),
          OptChainBase::Member(member) => member.prop.visit_mut_with(self),
        }
        self.visit_chain(part_before(&mut chain.base));
      }
      expr => match asserted_value(expr) {
        Some(value) => self.visit_chain(value),
        None => expr.visit_mut_with(self),
      },
    }
  }
}

/// The value in parentheses or with an assertion.
fn asserted_value(expr: &mut Expr) -> Option<&mut Box<Expr>> {
  match expr {
    Expr::Paren(ParenExpr { expr, .. })
    | Expr::TsAs(TsAsExpr { expr, .. })
    | Expr::TsConstAssertion(TsConstAssertion { expr, .. })
    | Expr::TsNonNull(TsNonNullExpr { expr, .. })
    | Expr::TsSatisfies(TsSatisfiesExpr { expr, .. })
    | Expr::TsTypeAssertion(TsTypeAssertion { expr, .. }) => Some(expr),
    _ => None,
  }
}

/// Whether an expression is only a chain in parentheses.
fn is_chain_in_parens(expr: &Expr) -> bool {
  matches!(expr, Expr::Paren(_)) && skip_assertions(expr).is_opt_chain()
}

impl VisitMut for Inliner<'_> {
  noop_visit_mut_type!();

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    if let Some(value) = member_of(expr).and_then(|member| self.constants.literals.get(&member.span)) {
      *expr = value.clone();
      return;
    }
    match expr {
      Expr::Call(call) if matches!(&call.callee, Callee::Expr(callee) if is_chain_in_parens(callee)) => {
        if let Callee::Expr(callee) = &mut call.callee {
          self.visit_chain(callee);
        }
        return call.args.visit_mut_with(self);
      }
      Expr::Unary(unary) if unary.op == UnaryOp::Delete && self.needs_condition(skip_assertions(&unary.arg)) => {
        // Only the rest of the chain has something to delete.
        while let Some(value) = asserted_value(&mut unary.arg) {
          unary.arg = value.take();
        }
        let Some(lookup) = self.lookup.as_deref_mut() else {
          return;
        };
        let Some(rest) = lookup.chains.split(&mut unary.arg) else {
          return self.visit_chain(&mut unary.arg);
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
        return self.visit_mut_expr(expr);
      }
      _ => {}
    }
    let mut rest = &mut *expr;
    while self.needs_condition(rest)
      && let Some(lookup) = self.lookup.as_deref_mut()
    {
      rest = match lookup.chains.split(rest) {
        Some(rest) => rest,
        // Nothing can take the chain apart.
        None => return self.visit_chain(expr),
      };
    }
    expr.visit_mut_children_with(self);
  }

  fn visit_mut_member_expr(&mut self, member: &mut MemberExpr) {
    let read = self.constants.hidden.reads.get(&member.span);
    member.visit_mut_children_with(self);
    if let (Some(enum_member), Some(lookup)) = (read, self.lookup.as_deref_mut()) {
      lookup.look_for(member, enum_member);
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

/// Keeps the values as soon as their object exists.
struct HiddenMembers<'a> {
  enums: &'a HiddenEnums,
  map: Expr,
  values: Vec<Expr>,
}

impl HiddenMembers<'_> {
  fn call(&self, method: &str, args: Vec<Expr>) -> Expr {
    let args = args.into_iter().map(ExprFactory::as_arg).collect();
    self.map.clone().make_member(method.into()).as_call(DUMMY_SP, args)
  }

  /// `_constants.set(N, { __proto__: null, E: { __proto__: null, A: 42 } })`, if the namespace has any enums. A class also has
  /// the ones of its base class.
  fn entry(&self, id: Option<&Ident>, owner: Expr, base: Option<&Expr>) -> Option<Expr> {
    let enums = id.and_then(|id| self.enums.owners.get(&id.span));
    let inherited = base.map(|base| self.call("get", vec![base.clone()]));
    let table = match (enums, inherited) {
      (None, inherited) => inherited?,
      (Some(enums), inherited) => {
        let enums = enums.iter();
        let mut table = plain_object(enums.map(|(name, values)| (name.clone(), self.values[*values].clone())));
        if let Some(inherited) = inherited {
          table.props[0] = key_value("__proto__", inherited);
        }
        table.into()
      }
    };
    Some(self.call("set", vec![owner, table]))
  }

  fn entry_of(&self, id: &Ident) -> Option<Expr> {
    let owner = Ident::new(id.sym.clone(), DUMMY_SP, id.ctxt);
    self.entry(Some(id), owner.into(), None)
  }

  /// The first code of a class adds the entry, so that all other code of the class and its decorators can use it.
  fn add_to_class(&self, id: Option<&Ident>, class: &mut Class) {
    let base = class.super_class.as_deref();
    let base = base.filter(|_| self.enums.derived.contains(&class.span));
    let Some(entry) = self.entry(id, ThisExpr { span: DUMMY_SP }.into(), base) else {
      return;
    };
    let block = StaticBlock {
      span: DUMMY_SP,
      body: BlockStmt {
        stmts: vec![entry.into_stmt()],
        ..Default::default()
      },
    };
    class.body.insert(0, ClassMember::StaticBlock(block));
  }

  /// The entry of a namespace comes before its own statements, which can already use it.
  fn add_to_namespace(&mut self, id: &Ident, body: &mut TsNamespaceBody) {
    let mut entries = vec![];
    if is_instantiated_namespace_body(body) {
      entries.extend(self.entry_of(id));
    }
    let mut body = body;
    let block = loop {
      body = match body {
        TsNamespaceBody::TsModuleBlock(block) => break block,
        TsNamespaceBody::TsNamespaceDecl(child) => {
          if is_instantiated_namespace_body(&child.body) {
            entries.extend(self.entry_of(&child.id));
          }
          &mut child.body
        }
      };
    };
    self.add_to(&mut block.body);
    let entries = entries.into_iter().map(|entry| entry.into_stmt().into());
    insert_first(&mut block.body, entries.collect());
  }

  /// The initializers of an enum can already use its entry.
  fn add_to_enum(&self, enumeration: &mut TsEnumDecl) -> Option<Expr> {
    let entry = self.entry_of(&enumeration.id)?;
    let mut values = enumeration.members.iter_mut().filter_map(|member| member.init.as_mut());
    let Some(value) = values.find(|value| runs_code(value)) else {
      return Some(entry);
    };
    let exprs = vec![entry.into(), value.take()];
    **value = SeqExpr { span: DUMMY_SP, exprs }.into();
    None
  }

  fn add_to(&mut self, items: &mut Vec<ModuleItem>) {
    let mut functions = vec![];
    for item in mem::take(items) {
      let mut item = item;
      let mut entry = None;
      match declaration_mut(&mut item) {
        Some(Decl::Class(class)) if self.enums.owners.contains_key(&class.ident.span) => {
          self.add_to_class(Some(&class.ident), &mut class.class);
          // A decorator can replace the class.
          if !class.class.decorators.is_empty() {
            entry = self.entry_of(&class.ident);
          }
        }
        Some(Decl::Fn(function)) => functions.extend(self.entry_of(&function.ident)),
        Some(Decl::TsEnum(enumeration)) => entry = self.add_to_enum(enumeration),
        Some(Decl::TsModule(module)) => {
          if let (TsModuleName::Ident(id), Some(body), false) = (&module.id, &mut module.body, module.declare) {
            self.add_to_namespace(id, body);
          }
        }
        _ => {}
      }
      items.push(item);
      items.extend(entry.map(|entry| entry.into_stmt().into()));
    }
    let functions = functions.into_iter().map(|entry| entry.into_stmt().into());
    insert_first(items, functions.collect());
  }
}

/// Adds the enums of the base classes to all classes that are no declaration of a namespace.
struct DerivedClasses<'h, 'a>(&'h HiddenMembers<'a>);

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

/// Whether the initializer of an enum member can run code of the program.
fn runs_code(value: &Expr) -> bool {
  match value {
    Expr::Bin(bin) => runs_code(&bin.left) || runs_code(&bin.right),
    Expr::Ident(_) | Expr::Lit(_) => false,
    Expr::Paren(paren) => runs_code(&paren.expr),
    Expr::Tpl(template) => template.exprs.iter().any(|expr| runs_code(expr)),
    Expr::Unary(unary) => runs_code(&unary.arg),
    _ => true,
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
