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
//! Finds the namespaces that code can have without their name, e.g. after `f(N)`.
//!
//! Too many of them only make the output longer, so this counts each use that could give the object to other code.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::Span;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use crate::inference::skip_assertions;
use crate::symbols::{Symbols, Target, written_name};

/// The namespaces that other expressions can have, with the ones in them.
pub(crate) struct PassedNamespaces {
  /// The classes that other classes of the program can be the base of.
  pub derived: Vec<DerivedClass>,
  /// All of them, e.g. because of `eval()`.
  is_everywhere: bool,
  passed: HashSet<usize>,
}

impl PassedNamespaces {
  pub fn contains(&self, scope: usize) -> bool {
    self.is_everywhere || self.passed.contains(&scope)
  }
}

/// A class with a base class.
pub(crate) struct DerivedClass {
  /// The scope of the base class, if the name in the code leads to a declaration.
  pub base: Option<usize>,
  /// The scope of the class itself, if it has a name.
  pub scope: Option<usize>,
  pub span: Span,
}

/// Finds the namespaces that the program uses as values, e.g. `f(N)` but not `N.x`. All other expressions cannot have them.
pub(crate) struct NamespaceUses<'s, 'a> {
  block: usize,
  cache: &'s mut HashMap<(usize, Atom), Target>,
  derived: Vec<DerivedClass>,
  /// Whether code reads the object of its call.
  has_receivers: bool,
  /// Whether any name can be used, e.g. in `eval()`.
  is_everywhere: bool,
  passed: HashSet<usize>,
  /// The namespaces and classes whose members can get them as `this`.
  received: HashSet<usize>,
  symbols: &'s Symbols<'a>,
}

fn has_decorators(function: &Function) -> bool {
  !function.decorators.is_empty() || function.params.iter().any(|param| !param.decorators.is_empty())
}

/// Whether a decorator gets the class or its prototype.
fn is_decorated(class: &Class) -> bool {
  !class.decorators.is_empty()
    || class.body.iter().any(|member| match member {
      ClassMember::AutoAccessor(accessor) => !accessor.decorators.is_empty(),
      ClassMember::ClassProp(prop) => !prop.decorators.is_empty(),
      ClassMember::Constructor(constructor) => constructor.params.iter().any(|param| match param {
        ParamOrTsParamProp::Param(param) => !param.decorators.is_empty(),
        ParamOrTsParamProp::TsParamProp(param) => !param.decorators.is_empty(),
      }),
      ClassMember::Method(method) => has_decorators(&method.function),
      ClassMember::PrivateMethod(method) => has_decorators(&method.function),
      ClassMember::PrivateProp(prop) => !prop.decorators.is_empty(),
      _ => false,
    })
}

/// Whether a member that JavaScript gives to each object or function leads back to the object.
fn is_object_itself(name: &str) -> bool {
  matches!(name, "__proto__" | "constructor" | "prototype" | "valueOf")
}

impl<'s, 'a> NamespaceUses<'s, 'a> {
  pub fn find(
    symbols: &'s Symbols<'a>,
    cache: &'s mut HashMap<(usize, Atom), Target>,
    body: &[ModuleItem],
  ) -> PassedNamespaces {
    let mut uses = Self {
      block: 0,
      cache,
      derived: vec![],
      has_receivers: false,
      // Another script can use the names of a script.
      is_everywhere: symbols.is_script(),
      passed: HashSet::new(),
      received: HashSet::new(),
      symbols,
    };
    body.visit_with(&mut uses);
    let mut left: Vec<_> = uses.passed.into_iter().collect();
    if uses.has_receivers {
      left.extend(uses.received);
    }
    let mut passed = HashSet::new();
    let children = symbols.child_namespaces();
    while let Some(scope) = left.pop() {
      if passed.insert(scope) {
        left.extend(children.get(&scope).into_iter().flatten());
      }
    }
    PassedNamespaces {
      derived: uses.derived,
      is_everywhere: uses.is_everywhere,
      passed,
    }
  }

  /// The namespace that an expression such as `A.B` stands for.
  fn namespace(&mut self, expr: &Expr) -> Option<usize> {
    self.symbols.namespace_of(self.block, expr, self.cache)
  }

  fn pass_name(&mut self, id: &Ident) {
    let scope = self.namespace(&id.clone().into());
    self.passed.extend(scope);
  }

  /// Whether no class of the program can be the value of an expression, e.g. in `extends Error`.
  fn is_foreign(&self, expr: &Expr) -> bool {
    match expr {
      Expr::Ident(id) => self.symbols.is_foreign(self.block, id),
      Expr::Lit(_) => true,
      _ => false,
    }
  }

  fn class(&mut self, id: Option<&Ident>, class: &Class) {
    let scope = id.and_then(|id| self.symbols.declared_object(id));
    if is_decorated(class) {
      self.passed.extend(scope);
    }
    // The static code has the class as `this`.
    self.received.extend(scope);
    if let Some(base) = class.super_class.as_deref().map(skip_assertions)
      && !self.is_foreign(base)
    {
      let base = self.namespace(base);
      let span = class.span;
      self.derived.push(DerivedClass { base, scope, span });
    }
    class.visit_children_with(self);
  }
}

impl Visit for NamespaceUses<'_, '_> {
  noop_visit_type!();

  fn visit_call_expr(&mut self, call: &CallExpr) {
    self.is_everywhere |=
      matches!(&call.callee, Callee::Expr(callee) if callee.unwrap_parens().is_ident_ref_to("eval"));
    call.visit_children_with(self);
  }

  fn visit_class_decl(&mut self, class: &ClassDecl) {
    self.class(Some(&class.ident), &class.class);
  }

  fn visit_class_expr(&mut self, class: &ClassExpr) {
    self.class(None, &class.class);
  }

  fn visit_export_decl(&mut self, export: &ExportDecl) {
    // Another module can use the name.
    let id = match &export.decl {
      Decl::Class(class) => Some(&class.ident),
      Decl::Fn(function) => Some(&function.ident),
      Decl::TsEnum(enumeration) => Some(&enumeration.id),
      Decl::TsModule(module) => module.id.as_ident(),
      _ => None,
    };
    if let Some(id) = id.filter(|_| self.block == 0) {
      self.pass_name(id);
    }
    export.visit_children_with(self);
  }

  fn visit_export_default_decl(&mut self, export: &ExportDefaultDecl) {
    let id = match &export.decl {
      DefaultDecl::Class(class) => class.ident.as_ref(),
      DefaultDecl::Fn(function) => function.ident.as_ref(),
      DefaultDecl::TsInterfaceDecl(_) => None,
    };
    id.into_iter().for_each(|id| self.pass_name(id));
    match &export.decl {
      DefaultDecl::Class(class) => self.class(class.ident.as_ref(), &class.class),
      _ => export.visit_children_with(self),
    }
  }

  fn visit_export_named_specifier(&mut self, export: &ExportNamedSpecifier) {
    if let ModuleExportName::Ident(id) = &export.orig {
      self.pass_name(id);
    }
  }

  fn visit_expr(&mut self, expr: &Expr) {
    match self.namespace(expr) {
      Some(scope) => {
        self.passed.insert(scope);
        // A function in a namespace can get the namespace as `this`.
        match skip_assertions(expr) {
          Expr::Member(member) => self.visit_member_expr(member),
          Expr::OptChain(chain) => chain.visit_children_with(self),
          _ => {}
        }
      }
      None => expr.visit_children_with(self),
    }
  }

  fn visit_ident(&mut self, id: &Ident) {
    // The function around the code is the value of `arguments.callee`.
    self.is_everywhere |= id.sym == "arguments";
  }

  fn visit_member_expr(&mut self, member: &MemberExpr) {
    let Some(scope) = self.namespace(skip_assertions(&member.obj)) else {
      return member.visit_children_with(self);
    };
    match written_name(&member.prop) {
      Some(name) if is_object_itself(&name) => {
        self.passed.insert(scope);
      }
      Some(name) if self.symbols.is_constant_enum(&(scope, name.clone())) => {}
      None if !member.prop.is_private_name() => {
        // The member can be a nested namespace.
        self.passed.insert(scope);
      }
      _ => {
        self.received.insert(scope);
      }
    }
    member.prop.visit_with(self);
  }

  fn visit_prop(&mut self, prop: &Prop) {
    match prop {
      Prop::Shorthand(id) => self.pass_name(id),
      _ => prop.visit_children_with(self),
    }
  }

  fn visit_super(&mut self, _: &Super) {
    self.has_receivers = true;
  }

  fn visit_this_expr(&mut self, _: &ThisExpr) {
    self.has_receivers = true;
  }

  fn visit_ts_import_equals_decl(&mut self, import: &TsImportEqualsDecl) {
    // The names of other aliases are resolved where the program uses them.
    if import.is_export
      && let TsModuleRef::TsEntityName(name) = &import.module_ref
      && let Some(scope) = self.symbols.namespace_of_name(self.block, name, self.cache)
    {
      self.passed.insert(scope);
    }
  }

  fn visit_ts_module_block(&mut self, body: &TsModuleBlock) {
    let parent = self.block;
    self.block = self.symbols.namespace_block(body.span).unwrap_or(parent);
    body.visit_children_with(self);
    self.block = parent;
  }
}
