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

//! What the names in the types of decorated classes refer to.
//!
//! A name can be a type and a value at once, and TypeScript looks for both of them separately. SWC only looks for one, so
//! a variable hides a type with the same name, and an outer interface hides an enum. This gives the names in types their
//! own declarations, and finds out whether the value with the name is the same declaration, because the metadata can only
//! use a class if its name is visible there.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::{BytePos, Span, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::find_pat_ids;
use swc_ecma_visit::{VisitMut, VisitMutWith, VisitWith};

use super::collect::annotated_types;
use crate::decorators::AccessorNames;
use crate::symbols::LocalDeclaration;
use crate::type_only::{HoistedVars, is_instantiated_namespace_body};

/// The declared names of a scope with their contexts.
#[derive(Clone, Default)]
struct Names {
  namespaces: HashMap<Atom, SyntaxContext>,
  types: HashMap<Atom, SyntaxContext>,
  values: HashMap<Atom, SyntaxContext>,
  /// The values that are variables.
  variables: HashSet<Atom>,
}

impl Names {
  fn add_type(&mut self, id: &Ident) {
    self.types.insert(id.sym.clone(), id.ctxt);
  }

  fn add_value(&mut self, id: &Ident) {
    self.values.insert(id.sym.clone(), id.ctxt);
  }

  fn add_variable(&mut self, id: &Ident) {
    self.add_value(id);
    self.variables.insert(id.sym.clone());
  }

  /// A name that can have each meaning, such as the one of an import.
  fn add_any(&mut self, id: &Ident) {
    self.add_type(id);
    self.add_value(id);
    self.namespaces.insert(id.sym.clone(), id.ctxt);
  }

  fn add_pats<T: VisitWith<swc_ecma_utils::DestructuringFinder<Ident>>>(&mut self, pats: &T) {
    let ids: Vec<Ident> = find_pat_ids(pats);
    ids.iter().for_each(|id| self.add_variable(id));
  }

  fn add_type_params(&mut self, params: Option<&TsTypeParamDecl>) {
    let params = params.into_iter().flat_map(|params| &params.params);
    params.for_each(|param| self.add_type(&param.name));
  }

  fn add_decl(&mut self, decl: &Decl) {
    match decl {
      Decl::Class(class) => {
        self.add_type(&class.ident);
        self.add_value(&class.ident);
      }
      Decl::Fn(function) => self.add_value(&function.ident),
      Decl::TsEnum(enumeration) => self.add_any(&enumeration.id),
      Decl::TsInterface(interface) => self.add_type(&interface.id),
      Decl::TsModule(namespace) => {
        if let (TsModuleName::Ident(id), Some(body)) = (&namespace.id, &namespace.body) {
          self.namespaces.insert(id.sym.clone(), id.ctxt);
          if is_instantiated_namespace_body(body) {
            self.add_value(id);
          }
        }
      }
      Decl::TsTypeAlias(alias) => self.add_type(&alias.id),
      Decl::Using(using) => self.add_pats(&using.decls),
      // `var` belongs to the function around the block. See `HoistedVars`.
      Decl::Var(var) if var.kind == VarDeclKind::Var => {}
      Decl::Var(var) => self.add_pats(&var.decls),
    }
  }

  fn add_stmts<'a>(&mut self, stmts: impl IntoIterator<Item = &'a Stmt>) {
    for stmt in stmts {
      if let Stmt::Decl(decl) = stmt {
        self.add_decl(decl);
      }
    }
  }

  /// The names of the statements in a function, which include the ones of `var` in its blocks.
  fn add_body(&mut self, stmts: &[Stmt]) {
    let mut vars = HoistedVars(vec![]);
    stmts.visit_with(&mut vars);
    vars.0.iter().for_each(|id| self.add_variable(id));
    self.add_stmts(stmts);
  }

  fn add_items(&mut self, items: &[ModuleItem]) {
    let mut vars = HoistedVars(vec![]);
    items.visit_with(&mut vars);
    vars.0.iter().for_each(|id| self.add_variable(id));
    for item in items {
      match item {
        ModuleItem::ModuleDecl(ModuleDecl::Import(import)) => {
          let ids = import.specifiers.iter().map(ImportSpecifier::local);
          ids.for_each(|id| self.add_any(id));
        }
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => self.add_any(&import.id),
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => self.add_decl(&export.decl),
        ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultDecl(export)) => match &export.decl {
          DefaultDecl::Class(ClassExpr { ident: Some(id), .. }) => {
            self.add_type(id);
            self.add_value(id);
          }
          DefaultDecl::Fn(FnExpr { ident: Some(id), .. }) => self.add_value(id),
          DefaultDecl::TsInterfaceDecl(interface) => self.add_type(&interface.id),
          _ => {}
        },
        ModuleItem::ModuleDecl(_) => {}
        ModuleItem::Stmt(stmt) => self.add_stmts([stmt]),
      }
    }
  }

  /// The exports of a namespace, which all of its declarations share.
  fn add_exports(&mut self, items: &[ModuleItem], is_ambient: bool) {
    for item in items {
      let decl = match item {
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) if import.is_export => {
          self.add_any(&import.id);
          continue;
        }
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => &export.decl,
        ModuleItem::Stmt(Stmt::Decl(decl)) if is_ambient => decl,
        _ => continue,
      };
      match decl {
        Decl::Var(var) => self.add_pats(&var.decls),
        decl => self.add_decl(decl),
      }
    }
  }
}

/// A type in a decorated class that the metadata uses, and the namespace around it.
pub(super) struct Annotation {
  pub namespace: Option<Span>,
  pub ty: TsType,
}

/// Everything that tells about the types of decorated classes.
#[derive(Default)]
pub(super) struct Annotations {
  pub found: Vec<Annotation>,
  /// The positions of the names of a class expression in its own code.
  pub classes: HashSet<BytePos>,
  /// The positions of the names whose value is another declaration, or none.
  pub hidden: HashSet<BytePos>,
  /// The positions of the names that are also variables of the same scope, e.g. of `type A = InstanceType<typeof A>`, and
  /// the contexts of the variables.
  pub merged: HashMap<BytePos, SyntaxContext>,
  /// The types, the classes and the variables with the names of types in functions, and the namespaces around them.
  pub nested: Vec<(Option<Span>, LocalDeclaration)>,
  /// The constraints of the type parameters.
  pub params: HashMap<Id, Option<TsType>>,
  /// The positions of the names of type parameters that belong to a method. TypeScript does not find them.
  pub unknown: HashSet<BytePos>,
}

/// Resolves the names in all types of a module, and finds the ones in decorated classes.
pub(super) fn read_annotations(module: &mut Module, names: &AccessorNames, unresolved: SyntaxContext) -> Annotations {
  let mut exports = HashMap::new();
  find_exports(&module.body, "", false, &mut exports);
  let mut scopes = Scopes {
    annotations: Annotations::default(),
    accessor_names: names,
    exports,
    in_annotation: None,
    in_function: false,
    namespace: None,
    path: String::new(),
    scopes: vec![],
    unresolved,
  };
  module.visit_mut_with(&mut scopes);
  scopes.annotations
}

/// The exports of the namespaces by their paths. Only a program and a namespace can have a namespace.
fn find_exports(items: &[ModuleItem], path: &str, is_ambient: bool, exports: &mut HashMap<String, Names>) {
  for item in items {
    let namespace = match item {
      ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(ExportDecl {
        decl: Decl::TsModule(namespace),
        ..
      }))
      | ModuleItem::Stmt(Stmt::Decl(Decl::TsModule(namespace))) => namespace,
      _ => continue,
    };
    let (TsModuleName::Ident(id), Some(body)) = (&namespace.id, &namespace.body) else {
      continue;
    };
    let is_ambient = is_ambient || namespace.declare;
    let mut path = format!("{path}.{}", id.sym);
    let mut body = body;
    loop {
      match body {
        TsNamespaceBody::TsModuleBlock(block) => {
          exports
            .entry(path.clone())
            .or_default()
            .add_exports(&block.body, is_ambient);
          find_exports(&block.body, &path, is_ambient, exports);
          break;
        }
        TsNamespaceBody::TsNamespaceDecl(child) => {
          let names = exports.entry(path.clone()).or_default();
          names.namespaces.insert(child.id.sym.clone(), child.id.ctxt);
          path = format!("{path}.{}", child.id.sym);
          body = &child.body;
        }
      }
    }
  }
}

/// The declaration that a name refers to.
#[derive(Clone, Copy)]
struct Found {
  context: SyntaxContext,
  /// Whether it is an export of another declaration of the namespace.
  is_shared: bool,
  /// The index of the scope that has the name.
  scope: usize,
}

impl Found {
  /// Whether a type and a value with a name belong together. SWC can give them different contexts.
  fn is_same(ty: Option<Self>, value: Option<Self>) -> bool {
    let place = |found: Option<Self>| found.map(|found| (found.scope, found.is_shared));
    place(ty) == place(value)
  }
}

struct Scope {
  /// Whether it only has the name of a class expression.
  is_class: bool,
  names: Names,
  /// The path of the namespace that the scope belongs to.
  path: Option<String>,
}

struct Scopes<'a> {
  accessor_names: &'a AccessorNames,
  annotations: Annotations,
  exports: HashMap<String, Names>,
  /// The type parameters of the method around the current type, if the metadata uses the type.
  in_annotation: Option<HashSet<Atom>>,
  /// Whether the current position is in a function, whose declarations nothing else reads.
  in_function: bool,
  namespace: Option<Span>,
  path: String,
  scopes: Vec<Scope>,
  unresolved: SyntaxContext,
}

impl Scopes<'_> {
  fn find(&self, id: &Ident, names: impl Fn(&Names) -> &HashMap<Atom, SyntaxContext>) -> Option<Found> {
    let find = |found: &Names| names(found).get(&id.sym).copied();
    self.scopes.iter().enumerate().rev().find_map(|(scope, known)| {
      let own = find(&known.names).map(|context| (context, false));
      let shared = || Some((find(self.exports.get(known.path.as_ref()?)?)?, true));
      let (context, is_shared) = own.or_else(shared)?;
      Some(Found {
        context,
        is_shared,
        scope,
      })
    })
  }

  /// The names around a declaration.
  fn names_of(&self, found: Found) -> Option<&Names> {
    let scope = &self.scopes[found.scope];
    if found.is_shared {
      self.exports.get(scope.path.as_ref()?)
    } else {
      Some(&scope.names)
    }
  }

  /// Gives the first name of a type the context of its declaration.
  fn resolve(&mut self, id: &mut Ident, is_qualified: bool) {
    let found = self.find(id, |names| if is_qualified { &names.namespaces } else { &names.types });
    let value = self.find(id, |names| &names.values);
    match (found, value) {
      (Some(found), _) => id.ctxt = found.context,
      // A value is no type.
      (None, Some(value)) if value.context == id.ctxt => id.ctxt = self.unresolved,
      _ => {}
    }
    let Some(params) = &self.in_annotation else { return };
    let position = id.span.lo;
    let is_unknown = found.is_none() && params.contains(&id.sym);
    let is_same = Found::is_same(found, value);
    let names = found.and_then(|found| self.names_of(found));
    let is_variable = names.is_some_and(|names| names.variables.contains(&id.sym));
    let is_class = found.is_some_and(|found| self.scopes[found.scope].is_class);
    if is_unknown {
      self.annotations.unknown.insert(position);
    } else if !is_same {
      self.annotations.hidden.insert(position);
    } else if is_class {
      self.annotations.classes.insert(position);
    } else if let Some(value) = value.filter(|_| is_variable) {
      self.annotations.merged.insert(position, value.context);
    }
  }

  fn resolve_entity(&mut self, mut name: &mut TsEntityName) {
    let is_qualified = !name.is_ident();
    loop {
      match name {
        TsEntityName::Ident(id) => return self.resolve(id, is_qualified),
        TsEntityName::TsQualifiedName(qualified) => name = &mut qualified.left,
      }
    }
  }

  fn with_scope(&mut self, scope: Scope, visit: impl FnOnce(&mut Self)) {
    self.scopes.push(scope);
    visit(self);
    self.scopes.pop();
  }

  fn with_names(&mut self, names: Names, visit: impl FnOnce(&mut Self)) {
    let scope = Scope {
      is_class: false,
      names,
      path: None,
    };
    self.with_scope(scope, visit);
  }

  fn with_function(&mut self, names: Names, visit: impl FnOnce(&mut Self)) {
    let parent = std::mem::replace(&mut self.in_function, true);
    self.with_names(names, visit);
    self.in_function = parent;
  }

  /// Copies the parameters that share their name with a type in the body.
  fn add_params(&mut self, names: &Names, params: impl Iterator<Item = LocalDeclaration>) {
    let is_type = |param: &LocalDeclaration| match param {
      LocalDeclaration::Param(pat) => {
        let ids: Vec<Ident> = find_pat_ids(pat);
        ids.iter().any(|id| names.types.contains_key(&id.sym))
      }
      LocalDeclaration::Stmt(_) => false,
    };
    let params = params.filter(is_type).map(|param| (self.namespace, param));
    self.annotations.nested.extend(params);
  }

  fn with_type_params(&mut self, params: Option<&TsTypeParamDecl>, visit: impl FnOnce(&mut Self)) {
    let mut names = Names::default();
    names.add_type_params(params);
    self.with_names(names, visit);
  }

  fn with_namespace(&mut self, name: &Atom, visit: impl FnOnce(&mut Self)) {
    let length = self.path.len();
    self.path = format!("{}.{name}", self.path);
    visit(self);
    self.path.truncate(length);
  }

  /// Copies the types of a class that its decorators can see. TypeScript looks for their names in the class.
  fn add_annotations(&mut self, class: &Class) {
    for (ty, params) in annotated_types(class, self.accessor_names) {
      let mut ty = ty.clone();
      let params = params.into_iter().flat_map(|params| &params.params);
      self.in_annotation = Some(params.map(|param| param.name.sym.clone()).collect());
      ty.visit_mut_with(self);
      self.in_annotation = None;
      self.annotations.found.push(Annotation {
        namespace: self.namespace,
        ty,
      });
    }
  }
}

fn head_names(head: &ForHead) -> Names {
  let mut names = Names::default();
  match head {
    ForHead::Pat(_) => {}
    ForHead::UsingDecl(using) => names.add_pats(&using.decls),
    ForHead::VarDecl(var) => names.add_pats(&var.decls),
  }
  names
}

impl VisitMut for Scopes<'_> {
  fn visit_mut_arrow_expr(&mut self, arrow: &mut ArrowExpr) {
    let mut names = Names::default();
    names.add_type_params(arrow.type_params.as_deref());
    names.add_pats(&arrow.params);
    // The default value of a parameter does not see the declarations of the body.
    self.with_function(names.clone(), |this| {
      arrow.type_params.visit_mut_with(this);
      arrow.params.visit_mut_with(this);
      arrow.return_type.visit_mut_with(this);
    });
    if let ArrowFunctionBody::FunctionBody(body) = &*arrow.body {
      names.add_body(&body.stmts);
      self.add_params(&names, arrow.params.iter().cloned().map(LocalDeclaration::Param));
    }
    self.with_function(names, |this| arrow.body.visit_mut_with(this));
  }

  fn visit_mut_block_stmt(&mut self, block: &mut BlockStmt) {
    let mut names = Names::default();
    names.add_stmts(&block.stmts);
    self.with_names(names, |this| block.visit_mut_children_with(this));
  }

  fn visit_mut_catch_clause(&mut self, clause: &mut CatchClause) {
    let mut names = Names::default();
    names.add_pats(&clause.param);
    self.with_names(names, |this| clause.visit_mut_children_with(this));
  }

  fn visit_mut_class(&mut self, class: &mut Class) {
    class.decorators.visit_mut_with(self);
    let params = class.type_params.clone();
    self.with_type_params(params.as_deref(), |this| {
      this.add_annotations(class);
      class.type_params.visit_mut_with(this);
      class.super_class.visit_mut_with(this);
      class.super_type_params.visit_mut_with(this);
      class.implements.visit_mut_with(this);
      class.body.visit_mut_with(this);
    });
  }

  fn visit_mut_class_expr(&mut self, class: &mut ClassExpr) {
    let mut names = Names::default();
    if let Some(id) = &class.ident {
      names.add_type(id);
      names.add_value(id);
    }
    let scope = Scope {
      is_class: true,
      names,
      path: None,
    };
    self.with_scope(scope, |this| class.visit_mut_children_with(this));
  }

  fn visit_mut_constructor(&mut self, constructor: &mut Constructor) {
    let mut names = Names::default();
    for param in &constructor.params {
      match param {
        ParamOrTsParamProp::Param(param) => names.add_pats(&param.pat),
        ParamOrTsParamProp::TsParamProp(param) => {
          if let Some(id) = crate::inference::parameter_name(param) {
            names.add_variable(id);
          }
        }
      }
    }
    self.with_function(names.clone(), |this| constructor.params.visit_mut_with(this));
    if let Some(body) = &constructor.body {
      names.add_body(&body.stmts);
      self.add_params(&names, constructor.params.iter().map(LocalDeclaration::of_param));
    }
    self.with_function(names, |this| constructor.body.visit_mut_with(this));
  }

  fn visit_mut_fn_expr(&mut self, function: &mut FnExpr) {
    let mut names = Names::default();
    function.ident.iter().for_each(|id| names.add_value(id));
    self.with_names(names, |this| function.visit_mut_children_with(this));
  }

  fn visit_mut_for_in_stmt(&mut self, stmt: &mut ForInStmt) {
    self.with_names(head_names(&stmt.left), |this| stmt.visit_mut_children_with(this));
  }

  fn visit_mut_for_of_stmt(&mut self, stmt: &mut ForOfStmt) {
    self.with_names(head_names(&stmt.left), |this| stmt.visit_mut_children_with(this));
  }

  fn visit_mut_for_stmt(&mut self, stmt: &mut ForStmt) {
    let mut names = Names::default();
    if let Some(VarDeclOrExpr::VarDecl(var)) = &stmt.init {
      names.add_pats(&var.decls);
    }
    self.with_names(names, |this| stmt.visit_mut_children_with(this));
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    let mut names = Names::default();
    names.add_type_params(function.type_params.as_deref());
    names.add_pats(&function.params);
    let mut body = function.body.take();
    self.with_function(names.clone(), |this| function.visit_mut_children_with(this));
    if let Some(body) = &body {
      names.add_body(&body.stmts);
      let params = function.params.iter().map(|param| param.pat.clone());
      self.add_params(&names, params.map(LocalDeclaration::Param));
    }
    self.with_function(names, |this| body.visit_mut_with(this));
    function.body = body;
  }

  fn visit_mut_module(&mut self, module: &mut Module) {
    let mut names = Names::default();
    names.add_items(&module.body);
    self.with_names(names, |this| module.visit_mut_children_with(this));
  }

  fn visit_mut_static_block(&mut self, block: &mut StaticBlock) {
    let mut names = Names::default();
    names.add_body(&block.body.stmts);
    self.with_function(names, |this| block.visit_mut_children_with(this));
  }

  fn visit_mut_stmt(&mut self, stmt: &mut Stmt) {
    stmt.visit_mut_children_with(self);
    if !self.in_function {
      return;
    }
    let copy = match stmt {
      // Only its name counts.
      Stmt::Decl(Decl::Class(class)) => Stmt::Decl(Decl::Class(ClassDecl {
        class: Default::default(),
        declare: class.declare,
        ident: class.ident.clone(),
      })),
      Stmt::Decl(Decl::TsEnum(_) | Decl::TsInterface(_) | Decl::TsTypeAlias(_)) => stmt.clone(),
      // A variable can share its name with a type.
      Stmt::Decl(Decl::Var(var)) => {
        let ids: Vec<Ident> = find_pat_ids(&var.decls);
        let is_type = |id: &Ident| {
          let found = self.find(id, |names| &names.types);
          found.is_some_and(|found| !found.is_shared && found.context == id.ctxt)
        };
        if !ids.iter().any(is_type) {
          return;
        }
        stmt.clone()
      }
      _ => return,
    };
    self
      .annotations
      .nested
      .push((self.namespace, LocalDeclaration::Stmt(copy)));
  }

  fn visit_mut_switch_stmt(&mut self, stmt: &mut SwitchStmt) {
    stmt.discriminant.visit_mut_with(self);
    let mut names = Names::default();
    names.add_stmts(stmt.cases.iter().flat_map(|case| &case.cons));
    self.with_names(names, |this| stmt.cases.visit_mut_with(this));
  }

  fn visit_mut_ts_call_signature_decl(&mut self, signature: &mut TsCallSignatureDecl) {
    let params = signature.type_params.clone();
    self.with_type_params(params.as_deref(), |this| signature.visit_mut_children_with(this));
  }

  fn visit_mut_ts_conditional_type(&mut self, ty: &mut TsConditionalType) {
    let mut inferred = crate::inference::InferredNames::default();
    ty.extends_type.visit_with(&mut inferred);
    let mut names = Names::default();
    for (name, context) in inferred.0 {
      names.types.insert(name, context);
    }
    self.with_names(names, |this| {
      ty.extends_type.visit_mut_with(this);
      ty.true_type.visit_mut_with(this);
    });
    ty.check_type.visit_mut_with(self);
    ty.false_type.visit_mut_with(self);
  }

  fn visit_mut_ts_construct_signature_decl(&mut self, signature: &mut TsConstructSignatureDecl) {
    let params = signature.type_params.clone();
    self.with_type_params(params.as_deref(), |this| signature.visit_mut_children_with(this));
  }

  fn visit_mut_ts_constructor_type(&mut self, ty: &mut TsConstructorType) {
    let params = ty.type_params.clone();
    self.with_type_params(params.as_deref(), |this| ty.visit_mut_children_with(this));
  }

  /// A type after `extends` or `implements`.
  fn visit_mut_ts_expr_with_type_args(&mut self, ty: &mut TsExprWithTypeArgs) {
    ty.type_args.visit_mut_with(self);
    let is_qualified = !ty.expr.is_ident();
    let mut expr = &mut *ty.expr;
    loop {
      match expr {
        Expr::Ident(id) => return self.resolve(id, is_qualified),
        Expr::Member(member) => expr = &mut member.obj,
        _ => return,
      }
    }
  }

  fn visit_mut_ts_fn_type(&mut self, ty: &mut TsFnType) {
    let params = ty.type_params.clone();
    self.with_type_params(params.as_deref(), |this| ty.visit_mut_children_with(this));
  }

  fn visit_mut_ts_interface_decl(&mut self, interface: &mut TsInterfaceDecl) {
    let params = interface.type_params.clone();
    self.with_type_params(params.as_deref(), |this| interface.visit_mut_children_with(this));
  }

  fn visit_mut_ts_mapped_type(&mut self, ty: &mut TsMappedType) {
    let mut names = Names::default();
    names.add_type(&ty.type_param.name);
    self.with_names(names, |this| ty.visit_mut_children_with(this));
  }

  fn visit_mut_ts_method_signature(&mut self, signature: &mut TsMethodSignature) {
    let params = signature.type_params.clone();
    self.with_type_params(params.as_deref(), |this| signature.visit_mut_children_with(this));
  }

  fn visit_mut_ts_module_block(&mut self, body: &mut TsModuleBlock) {
    let parent = self.namespace.replace(body.span);
    let mut names = Names::default();
    names.add_items(&body.body);
    let scope = Scope {
      is_class: false,
      names,
      path: Some(self.path.clone()),
    };
    self.with_scope(scope, |this| body.visit_mut_children_with(this));
    self.namespace = parent;
  }

  fn visit_mut_ts_module_decl(&mut self, namespace: &mut TsModuleDecl) {
    let name = match &namespace.id {
      TsModuleName::Ident(id) => id.sym.clone(),
      TsModuleName::Str(name) => name.value.to_atom_lossy().into_owned(),
    };
    self.with_namespace(&name, |this| namespace.visit_mut_children_with(this));
  }

  fn visit_mut_ts_namespace_decl(&mut self, namespace: &mut TsNamespaceDecl) {
    let mut names = Names::default();
    names.namespaces.insert(namespace.id.sym.clone(), namespace.id.ctxt);
    let name = namespace.id.sym.clone();
    self.with_names(names, |this| {
      this.with_namespace(&name, |this| namespace.visit_mut_children_with(this));
    });
  }

  fn visit_mut_ts_type_alias_decl(&mut self, alias: &mut TsTypeAliasDecl) {
    let params = alias.type_params.clone();
    self.with_type_params(params.as_deref(), |this| alias.visit_mut_children_with(this));
  }

  fn visit_mut_ts_type_param(&mut self, param: &mut TsTypeParam) {
    param.visit_mut_children_with(self);
    let constraint = param.constraint.as_deref().cloned();
    self.annotations.params.insert(param.name.to_id(), constraint);
  }

  /// `typeof a` refers to a value.
  fn visit_mut_ts_type_query(&mut self, query: &mut TsTypeQuery) {
    query.type_args.visit_mut_with(self);
    if let TsTypeQueryExpr::TsEntityName(name) = &mut query.expr_name {
      let mut name = name;
      loop {
        match name {
          TsEntityName::Ident(id) => {
            if let Some(found) = self.find(id, |names| &names.values) {
              id.ctxt = found.context;
            }
            return;
          }
          TsEntityName::TsQualifiedName(qualified) => name = &mut qualified.left,
        }
      }
    }
  }

  fn visit_mut_ts_type_ref(&mut self, reference: &mut TsTypeRef) {
    reference.type_params.visit_mut_with(self);
    self.resolve_entity(&mut reference.type_name);
  }
}
