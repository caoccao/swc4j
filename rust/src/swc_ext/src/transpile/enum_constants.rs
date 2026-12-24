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
//! Most members are replaced by their values. If the type of an object is not known, a function compares it with the
//! namespaces that it can be, e.g. for `o.E.A`:
//!
//! ```js
//! function _constant(object) {
//!   return object === N ? 42 : object.E.A;
//! }
//! ```

use std::collections::{HashMap, HashSet};
use std::mem;

use swc_atoms::Atom;
use swc_common::{DUMMY_SP, Spanned, util::take::Take};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::names::{reserve, reserve_from};
use super::var_decl_imports::guard_directive;
use crate::diagnostics::{DiagnosticKind, ParseDiagnostic, ParseDiagnosticsError, span_to_range};
use crate::parse::ParsedSourceInner;
use crate::possible_enums::{ConstantLookup, NamespaceObject, accessed_member_mut};
use crate::symbols::EnumConstants;
use crate::type_only::is_instantiated_namespace_body;

/// Substitute constant enum members before removing the aliases that qualify them.
pub(super) fn inline_constants(
  module: &mut Module,
  constants: &EnumConstants,
  names: &mut HashSet<Atom>,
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
  let has_possible = !constants.possible.uses.is_empty();
  if constants.literals.is_empty() && constants.erased.is_empty() && !has_possible {
    return Ok(());
  }
  let mut inliner = Inliner {
    constants,
    helpers: HashMap::new(),
    functions: vec![],
    is_reference: false,
    is_start: false,
    names,
    namespaces: HashMap::new(),
    next_function: 0,
    next_namespace: 0,
    object: None,
    variables: vec![],
  };
  module.visit_mut_with(&mut inliner);
  if !inliner.namespaces.is_empty() {
    let namespaces = mem::take(&mut inliner.namespaces);
    module.visit_mut_with(&mut RememberedNamespaces(&namespaces));
  }
  let Inliner {
    functions, variables, ..
  } = inliner;
  if !variables.is_empty() {
    let decls = variables.into_iter().map(|id| VarDeclarator {
      span: DUMMY_SP,
      name: id.into(),
      init: None,
      definite: false,
    });
    let var = VarDecl {
      kind: VarDeclKind::Var,
      decls: decls.collect(),
      ..Default::default()
    };
    module.body.push(Stmt::Decl(var.into()).into());
  }
  let functions = functions.into_iter().map(|function| Stmt::Decl(function.into()).into());
  module.body.extend(functions);
  Ok(())
}

/// How an access looks for a constant.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Access {
  /// The index of the constants.
  lookup: usize,
  /// `object?.E.A`
  is_enum_optional: bool,
  /// `object.E?.A`
  is_member_optional: bool,
  /// `(object?.E).A`
  is_split: bool,
}

struct Inliner<'a> {
  constants: &'a EnumConstants,
  /// The functions that look for constants.
  functions: Vec<FnDecl>,
  helpers: HashMap<Access, Ident>,
  /// Whether the next expression is not only read: a function that is called, or the target of `delete` or `++`.
  is_reference: bool,
  /// Whether the next expression is the start of a chain that is already checked.
  is_start: bool,
  names: &'a mut HashSet<Atom>,
  /// The variables for the namespaces without a name outside of their blocks.
  namespaces: HashMap<Id, Ident>,
  /// The number after the last name of a function.
  next_function: usize,
  next_namespace: usize,
  /// The variable for the start of a chain that is split. It is read right after each assignment.
  object: Option<Ident>,
  /// All generated variables.
  variables: Vec<Ident>,
}

/// The expression at the start of a chain, e.g. `a?.b` of `a?.b.c` and `a.b` of `a.b()`.
fn start(expr: &Expr) -> Option<&Expr> {
  match expr {
    Expr::Call(CallExpr {
      callee: Callee::Expr(callee),
      ..
    }) => Some(callee),
    Expr::Member(member) => Some(&member.obj),
    Expr::OptChain(chain) => match &*chain.base {
      OptChainBase::Call(call) => Some(&call.callee),
      OptChainBase::Member(member) => Some(&member.obj),
    },
    Expr::TsNonNull(e) => Some(&e.expr),
    _ => None,
  }
}

fn start_mut(expr: &mut Expr) -> Option<&mut Expr> {
  match expr {
    Expr::Call(CallExpr {
      callee: Callee::Expr(callee),
      ..
    }) => Some(callee),
    Expr::Member(member) => Some(&mut member.obj),
    Expr::OptChain(chain) => match &mut *chain.base {
      OptChainBase::Call(call) => Some(&mut call.callee),
      OptChainBase::Member(member) => Some(&mut member.obj),
    },
    Expr::TsNonNull(e) => Some(&mut e.expr),
    _ => None,
  }
}

fn member_of(expr: &Expr) -> Option<&MemberExpr> {
  match expr {
    Expr::Member(member) => Some(member),
    Expr::OptChain(chain) => chain.base.as_member(),
    _ => None,
  }
}

fn is_optional(expr: &Expr) -> bool {
  matches!(expr, Expr::OptChain(chain) if chain.optional)
}

/// Whether the member that names the enum has the `?.`, and whether parentheses end its chain.
fn enum_link(mut expr: &Expr) -> (bool, bool) {
  let mut is_split = false;
  loop {
    expr = match expr {
      Expr::Paren(e) => {
        is_split = true;
        &e.expr
      }
      Expr::TsNonNull(e) => &e.expr,
      Expr::TsSatisfies(e) => {
        is_split = true;
        &e.expr
      }
      _ => return (is_optional(expr), is_split),
    };
  }
}

fn member(obj: Expr, prop: MemberProp, optional: bool, is_chain: bool) -> Expr {
  let member = MemberExpr {
    span: DUMMY_SP,
    obj: Box::new(obj),
    prop,
  };
  if !optional && !is_chain {
    return member.into();
  }
  OptChainExpr {
    span: DUMMY_SP,
    optional,
    base: Box::new(member.into()),
  }
  .into()
}

/// `method?.bind(object)`
fn bind(method: Expr, object: Expr) -> Expr {
  let bind = MemberProp::Ident(IdentName::new("bind".into(), DUMMY_SP));
  let call = OptCall {
    span: DUMMY_SP,
    callee: Box::new(member(method, bind, true, true)),
    args: vec![object.as_arg()],
    ..Default::default()
  };
  OptChainExpr {
    span: DUMMY_SP,
    optional: false,
    base: Box::new(OptChainBase::Call(call)),
  }
  .into()
}

/// The distance of the last `?.` in a chain.
fn optional_link(mut expr: &Expr) -> Option<usize> {
  let mut distance = 0;
  while !is_optional(expr) {
    expr = start(expr)?;
    distance += 1;
  }
  Some(distance)
}

impl Inliner<'_> {
  fn lookup(&self, expr: &Expr) -> Option<(usize, &ConstantLookup)> {
    let index = *self.constants.possible.uses.get(&member_of(expr)?.span)?;
    Some((index, self.constants.possible.lookups.get(index)?))
  }

  /// A function cannot end a chain that starts before its argument and goes on after its call. The result is the distance
  /// of the last `?.` before the enum, where the chain has to be split.
  fn last_link(&self, expr: &Expr) -> Option<usize> {
    let mut distance = 0;
    let mut expr = expr;
    let lookup = loop {
      if let Some((_, lookup)) = self.lookup(expr) {
        break lookup;
      }
      expr = start(expr)?;
      distance += 1;
    };
    // `O?.E.A` alone can end in the function, unless the key after `?.` has to run before.
    let mut can_end = distance == 0 && lookup.is_named;
    while can_end {
      expr = start(expr)?;
      distance += 1;
      can_end = matches!(expr, Expr::TsNonNull(_));
    }
    let start = start(expr)?;
    optional_link(start).map(|rest| distance + 1 + rest)
  }

  /// `a?.b.E.A.c` becomes `(_object = a) === null || _object === void 0 ? void 0 : _object.b.E.A.c`.
  fn split(&mut self, expr: &mut Expr, distance: usize) {
    let mut link = &mut *expr;
    for _ in 0..distance {
      let Some(next) = start_mut(link) else { return };
      link = next;
    }
    let object = match &self.object {
      Some(object) => object.clone(),
      None => {
        let object = Ident::new_private(reserve(self.names, "_object"), DUMMY_SP);
        self.variables.push(object.clone());
        self.object.insert(object).clone()
      }
    };
    let Expr::OptChain(chain) = link else { return };
    let value = match &mut *chain.base {
      OptChainBase::Member(member) => {
        chain.optional = false;
        mem::replace(&mut member.obj, object.clone().into())
      }
      OptChainBase::Call(call) => {
        chain.optional = false;
        let callee = mem::replace(&mut call.callee, object.clone().into());
        Box::new(self.bound_function(*callee))
      }
    };
    let is_null = value
      .make_assign_to(AssignOp::Assign, object.clone().into())
      .make_bin(BinaryOp::EqEqEq, Expr::from(Null { span: DUMMY_SP }));
    let is_undefined = object.make_bin(BinaryOp::EqEqEq, *Expr::undefined(DUMMY_SP));
    *expr = CondExpr {
      span: expr.span(),
      test: Box::new(is_null.make_bin(BinaryOp::LogicalOr, is_undefined)),
      cons: Expr::undefined(DUMMY_SP),
      alt: Box::new(expr.take()),
    }
    .into();
  }

  /// The function that `callee?.()` calls, with its receiver.
  fn bound_function(&mut self, mut callee: Expr) -> Expr {
    if let Some(distance) = optional_link(&callee) {
      self.split(&mut callee, distance);
      if let Expr::Cond(chain) = &mut callee {
        *chain.alt = self.bound_function(*chain.alt.take());
      }
      return callee;
    }
    let member = match callee {
      Expr::Member(member) => member,
      Expr::OptChain(OptChainExpr { base, .. }) if base.is_member() => base.expect_member(),
      Expr::Paren(e) => return self.bound_function(*e.expr),
      Expr::SuperProp(_) => return bind(callee, ThisExpr { span: DUMMY_SP }.into()),
      Expr::TsNonNull(e) => return self.bound_function(*e.expr),
      _ => return callee,
    };
    let [object, key] = ["object", "key"].map(|name| Ident::new_private(name.into(), DUMMY_SP));
    let mut params = vec![object.clone()];
    let mut args = vec![member.obj.as_arg()];
    let mut prop = member.prop;
    if let MemberProp::Computed(computed) = &mut prop {
      params.push(key.clone());
      args.push(mem::replace(&mut computed.expr, key.into()).as_arg());
    }
    let method = self::member(object.clone().into(), prop, false, false);
    let function = ArrowExpr {
      params: params.into_iter().map(Pat::from).collect(),
      body: Box::new(ArrowFunctionBody::Expr(Box::new(bind(method, object.into())))),
      ..Default::default()
    };
    function.as_call(DUMMY_SP, args)
  }

  /// Replace an access by a call of its function.
  fn find_constant(&mut self, expr: &mut Expr) {
    let Some((index, lookup)) = self.lookup(expr) else {
      return;
    };
    let is_named = lookup.is_named;
    let is_member_optional = is_optional(expr);
    let span = expr.span();
    let access = match expr {
      Expr::Member(member) => member,
      Expr::OptChain(chain) => match &mut *chain.base {
        OptChainBase::Member(member) => member,
        OptChainBase::Call(_) => return,
      },
      _ => return,
    };
    let (is_enum_optional, is_parenthesized) = enum_link(&access.obj);
    let kind = Access {
      lookup: index,
      is_enum_optional,
      is_member_optional,
      is_split: is_enum_optional && is_parenthesized,
    };
    let Some(owner) = accessed_member_mut(&mut access.obj) else {
      return;
    };
    let mut args = vec![owner.obj.take().as_arg()];
    if !is_named && let MemberProp::Computed(key) = &mut owner.prop {
      args.push(key.expr.take().as_arg());
    }
    let function = match self.helpers.get(&kind) {
      Some(function) => function.clone(),
      None => self.function(kind, owner.prop.clone(), access.prop.clone()),
    };
    *expr = function.as_call(span, args);
  }

  /// `function _constant(object) { return object === N ? 42 : object.E.A; }`. The key of an enum without a name in the
  /// program is another parameter.
  fn function(&mut self, kind: Access, mut enumeration: MemberProp, name: MemberProp) -> Ident {
    let [object, key] = ["object", "key"].map(|name| Ident::new_private(name.into(), DUMMY_SP));
    let mut params = vec![object.clone()];
    let lookup = &self.constants.possible.lookups[kind.lookup];
    if !lookup.is_named {
      params.push(key.clone());
      enumeration = MemberProp::Computed(ComputedPropName {
        span: DUMMY_SP,
        expr: key.clone().into(),
      });
    }
    let mut owner = member(object.clone().into(), enumeration, kind.is_enum_optional, false);
    if kind.is_split {
      owner = ParenExpr {
        span: DUMMY_SP,
        expr: Box::new(owner),
      }
      .into();
    }
    let is_chain = kind.is_enum_optional && !kind.is_split;
    let mut result = member(owner, name, kind.is_member_optional, is_chain);
    for constant in lookup.constants.iter().rev() {
      let mut test = self.is_namespace(object.clone(), &constant.namespace);
      if !lookup.is_named {
        let name = Str::from(constant.enumeration.clone());
        test = test.make_bin(BinaryOp::LogicalAnd, key.clone().make_bin(BinaryOp::EqEqEq, name));
      }
      result = CondExpr {
        span: DUMMY_SP,
        test: Box::new(test),
        cons: Box::new(constant.value.clone()),
        alt: Box::new(result),
      }
      .into();
    }
    let ident = Ident::new_private(reserve_from(self.names, "_constant", &mut self.next_function), DUMMY_SP);
    self.functions.push(FnDecl {
      ident: ident.clone(),
      declare: false,
      function: Box::new(Function {
        params: params.into_iter().map(|id| Pat::from(id).into()).collect(),
        body: Some(FunctionBody {
          span: DUMMY_SP,
          stmts: vec![result.into_return_stmt().into()],
        }),
        ..Default::default()
      }),
    });
    self.helpers.insert(kind, ident.clone());
    ident
  }

  /// `object === A?.B`. The function can run before the namespace exists.
  fn is_namespace(&mut self, object: Ident, namespace: &NamespaceObject) -> Expr {
    let (names, is_ambient) = match namespace {
      NamespaceObject::Path { is_ambient, names } => (names.as_slice(), *is_ambient),
      NamespaceObject::Block(id) => {
        let variable = self.namespaces.entry(id.to_id()).or_insert_with(|| {
          let name = reserve_from(self.names, "_namespace", &mut self.next_namespace);
          let variable = Ident::new_private(name, DUMMY_SP);
          self.variables.push(variable.clone());
          variable
        });
        return object.make_bin(BinaryOp::EqEqEq, variable.clone());
      }
    };
    let mut names = names.iter();
    let Some(root) = names.next() else {
      return false.into();
    };
    let root = Ident::new(root.sym.clone(), DUMMY_SP, root.ctxt);
    let mut path = Expr::from(root.clone());
    for name in names {
      let prop = MemberProp::Ident(IdentName::new(name.sym.clone(), DUMMY_SP));
      path = member(path, prop, true, true);
    }
    let test = object.make_bin(BinaryOp::EqEqEq, path);
    if !is_ambient {
      return test;
    }
    let kind = UnaryExpr {
      span: DUMMY_SP,
      op: UnaryOp::TypeOf,
      arg: Box::new(root.into()),
    };
    let is_defined = kind.make_bin(BinaryOp::NotEqEq, Str::from("undefined"));
    is_defined.make_bin(BinaryOp::LogicalAnd, test)
  }
}

impl VisitMut for Inliner<'_> {
  noop_visit_mut_type!();

  fn visit_mut_callee(&mut self, callee: &mut Callee) {
    self.is_reference = callee.is_expr();
    callee.visit_mut_children_with(self);
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    let is_reference = mem::take(&mut self.is_reference);
    let is_start = mem::take(&mut self.is_start);
    if let Some(value) = member_of(expr).and_then(|member| self.constants.literals.get(&member.span)) {
      *expr = value.clone();
      return;
    }
    if !is_reference
      && !is_start
      && let Some(distance) = self.last_link(expr)
    {
      self.split(expr, distance);
    }
    if let Some(start) = start(expr) {
      self.is_start = true;
      // The constant exists, but another object can have no such enum.
      let has_optional_start = is_optional(start) && self.lookup(start).is_some();
      if let Expr::OptChain(chain) = expr {
        chain.optional |= has_optional_start;
      }
    }
    self.is_reference = is_reference && is_wrapper(expr);
    expr.visit_mut_children_with(self);
    if !is_reference {
      self.find_constant(expr);
    }
  }

  fn visit_mut_opt_call(&mut self, call: &mut OptCall) {
    self.is_reference = true;
    call.visit_mut_children_with(self);
  }

  fn visit_mut_pat(&mut self, pat: &mut Pat) {
    self.is_reference = pat.is_expr();
    pat.visit_mut_children_with(self);
  }

  fn visit_mut_simple_assign_target(&mut self, target: &mut SimpleAssignTarget) {
    self.is_reference = matches!(
      target,
      SimpleAssignTarget::Paren(_)
        | SimpleAssignTarget::TsAs(_)
        | SimpleAssignTarget::TsInstantiation(_)
        | SimpleAssignTarget::TsNonNull(_)
        | SimpleAssignTarget::TsSatisfies(_)
        | SimpleAssignTarget::TsTypeAssertion(_)
    );
    target.visit_mut_children_with(self);
  }

  fn visit_mut_stmt(&mut self, stmt: &mut Stmt) {
    // A synthesized string must end the directive prologue even before TypeScript stripping.
    let was_member = matches!(stmt, Stmt::Expr(stmt) if member_of(&stmt.expr).is_some());
    stmt.visit_mut_children_with(self);
    if was_member {
      guard_directive(Some(stmt));
    }
  }

  fn visit_mut_tagged_tpl(&mut self, template: &mut TaggedTpl) {
    self.is_reference = true;
    template.visit_mut_children_with(self);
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

  fn visit_mut_unary_expr(&mut self, expr: &mut UnaryExpr) {
    self.is_reference = expr.op == UnaryOp::Delete;
    expr.visit_mut_children_with(self);
  }

  fn visit_mut_update_expr(&mut self, expr: &mut UpdateExpr) {
    self.is_reference = true;
    expr.visit_mut_children_with(self);
  }
}

/// Whether an expression refers to the same place as the one in it.
fn is_wrapper(expr: &Expr) -> bool {
  matches!(
    expr,
    Expr::Paren(_)
      | Expr::TsAs(_)
      | Expr::TsConstAssertion(_)
      | Expr::TsInstantiation(_)
      | Expr::TsNonNull(_)
      | Expr::TsSatisfies(_)
      | Expr::TsTypeAssertion(_)
  )
}

/// Stores namespaces in variables, `_namespace = N`, at the start of their blocks.
struct RememberedNamespaces<'a>(&'a HashMap<Id, Ident>);

impl RememberedNamespaces<'_> {
  fn remember(&self, id: &Ident, body: &mut TsNamespaceBody) {
    let Some(variable) = self.0.get(&id.to_id()) else {
      return;
    };
    if !is_instantiated_namespace_body(body) {
      return;
    }
    let mut body = body;
    let block = loop {
      body = match body {
        TsNamespaceBody::TsModuleBlock(block) => break block,
        TsNamespaceBody::TsNamespaceDecl(child) => &mut child.body,
      };
    };
    let is_directive = |item: &&ModuleItem| matches!(item, ModuleItem::Stmt(Stmt::Expr(stmt)) if matches!(&*stmt.expr, Expr::Lit(Lit::Str(_))));
    let start = block.body.iter().take_while(is_directive).count();
    let namespace = Ident::new(id.sym.clone(), DUMMY_SP, id.ctxt);
    let assignment = namespace.make_assign_to(AssignOp::Assign, variable.clone().into());
    block.body.insert(start, assignment.into_stmt().into());
  }
}

impl VisitMut for RememberedNamespaces<'_> {
  noop_visit_mut_type!();

  fn visit_mut_expr(&mut self, _: &mut Expr) {}

  fn visit_mut_ts_module_decl(&mut self, decl: &mut TsModuleDecl) {
    if let (TsModuleName::Ident(id), Some(body)) = (&decl.id, &mut decl.body) {
      self.remember(id, body);
    }
    decl.visit_mut_children_with(self);
  }

  fn visit_mut_ts_namespace_decl(&mut self, decl: &mut TsNamespaceDecl) {
    self.remember(&decl.id, &mut decl.body);
    decl.visit_mut_children_with(self);
  }
}
