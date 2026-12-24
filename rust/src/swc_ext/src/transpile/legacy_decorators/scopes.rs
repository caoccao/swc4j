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
//!
//! As in TypeScript, each scope has one table of names, and all declarations of a namespace share another one with their
//! exports. A type and a value belong together if they are in the same table.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::{BytePos, Span, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::find_pat_ids;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith};

use super::collect::annotated_types;
use crate::decorators::AccessorNames;
use crate::local_declarations::{LocalDeclarations, local_declarations};
use crate::type_only::{HoistedVars, is_instantiated_namespace_body};

/// The declared names of a scope with their contexts.
#[derive(Clone, Default)]
struct Names {
  namespaces: HashMap<Atom, SyntaxContext>,
  /// The types that are type parameters.
  type_params: HashSet<Atom>,
  types: HashMap<Atom, SyntaxContext>,
  values: HashMap<Atom, SyntaxContext>,
  /// The values that are variables.
  variables: HashSet<Atom>,
}

impl Names {
  /// Adds an interface, an alias or a type parameter. A class with the name stays the main declaration.
  fn add_type(&mut self, id: &Ident) {
    self.types.entry(id.sym.clone()).or_insert(id.ctxt);
  }

  fn add_value(&mut self, id: &Ident) {
    self.values.insert(id.sym.clone(), id.ctxt);
  }

  /// Adds a class or an enum.
  fn add_class(&mut self, id: &Ident) {
    self.types.insert(id.sym.clone(), id.ctxt);
    self.add_value(id);
  }

  fn add_variable(&mut self, id: &Ident) {
    self.add_value(id);
    self.variables.insert(id.sym.clone());
  }

  /// A name that can have each meaning, such as the one of an import.
  fn add_any(&mut self, id: &Ident) {
    self.add_class(id);
    self.namespaces.insert(id.sym.clone(), id.ctxt);
  }

  /// Adds a namespace, which is only a value if it has code.
  fn add_namespace(&mut self, id: &Ident, body: &TsNamespaceBody) {
    self.namespaces.insert(id.sym.clone(), id.ctxt);
    if is_instantiated_namespace_body(body) {
      self.values.entry(id.sym.clone()).or_insert(id.ctxt);
    }
  }

  fn add_pats<T: VisitWith<swc_ecma_utils::DestructuringFinder<Ident>>>(&mut self, pats: &T) {
    let ids: Vec<Ident> = find_pat_ids(pats);
    ids.iter().for_each(|id| self.add_variable(id));
  }

  fn add_type_params(&mut self, params: Option<&TsTypeParamDecl>) {
    let params = params.into_iter().flat_map(|params| &params.params);
    for param in params {
      self.add_type(&param.name);
      self.type_params.insert(param.name.sym.clone());
    }
  }

  fn add_decl(&mut self, decl: &Decl) {
    match decl {
      Decl::Class(class) => self.add_class(&class.ident),
      Decl::Fn(function) => self.add_value(&function.ident),
      Decl::TsEnum(enumeration) => self.add_any(&enumeration.id),
      Decl::TsInterface(interface) => self.add_type(&interface.id),
      Decl::TsModule(namespace) => {
        if let (TsModuleName::Ident(id), Some(body)) = (&namespace.id, &namespace.body) {
          self.add_namespace(id, body);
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

  /// The names of a program, which has no other table for its exports.
  fn add_items(&mut self, items: &[ModuleItem]) {
    let script = items.iter().all(|item| matches!(item, ModuleItem::Stmt(_)));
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
          DefaultDecl::Class(ClassExpr { ident: Some(id), .. }) => self.add_class(id),
          DefaultDecl::Fn(FnExpr { ident: Some(id), .. }) => self.add_value(id),
          DefaultDecl::TsInterfaceDecl(interface) => self.add_type(&interface.id),
          _ => {}
        },
        ModuleItem::ModuleDecl(_) => {}
        ModuleItem::Stmt(Stmt::Decl(Decl::TsInterface(interface)))
          if script && crate::inference::library_value(&interface.id.sym) == Some(true) =>
        {
          self.add_type(&interface.id);
          self.add_value(&interface.id);
        }
        ModuleItem::Stmt(Stmt::Decl(Decl::TsModule(namespace)))
          if script
            && let TsModuleName::Ident(id) = &namespace.id
            && id.sym == "Intl" =>
        {
          self.namespaces.insert(id.sym.clone(), id.ctxt);
          self.add_value(id);
        }
        ModuleItem::Stmt(stmt) => self.add_stmts([stmt]),
      }
    }
  }

  /// The names that only one declaration of a namespace has. All names of an ambient one are exports.
  fn add_private_items(&mut self, items: &[ModuleItem], is_ambient: bool) {
    let is_private = |item: &&ModuleItem| match item {
      ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(_)) => false,
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => !import.is_export,
      ModuleItem::ModuleDecl(_) => true,
      ModuleItem::Stmt(stmt) => !(is_ambient && stmt.is_decl()),
    };
    let mut vars = HoistedVars(vec![]);
    for item in items.iter().filter(is_private) {
      item.visit_with(&mut vars);
      match item {
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => self.add_any(&import.id),
        ModuleItem::ModuleDecl(_) => {}
        ModuleItem::Stmt(stmt) => self.add_stmts([stmt]),
      }
    }
    vars.0.iter().for_each(|id| self.add_variable(id));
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
  /// The declarations in functions that the types use.
  pub nested: LocalDeclarations,
  /// The constraints of the type parameters.
  pub params: HashMap<Id, Option<TsType>>,
  /// The positions of the names of type parameters. SWC can give another type the same context.
  pub type_params: HashSet<BytePos>,
  /// The positions of the names of type parameters that belong to a method. TypeScript does not find them.
  pub unknown: HashSet<BytePos>,
}

/// Resolves the names in all types of a module, and finds the ones in decorated classes.
pub(super) fn read_annotations(module: &mut Module, names: &AccessorNames, unresolved: SyntaxContext) -> Annotations {
  let mut exports = Exports::default();
  exports.collect(&module.body, None, false, &mut HashMap::new());
  let mut scopes = Scopes {
    annotations: Annotations::default(),
    accessor_names: names,
    exports,
    in_annotation: None,
    is_ambient: false,
    namespace: None,
    scopes: vec![],
    unresolved,
  };
  module.visit_mut_with(&mut scopes);
  let mut annotations = scopes.annotations;
  let mut names = UsedNames {
    merged: &annotations.merged,
    names: vec![],
  };
  annotations
    .found
    .iter()
    .for_each(|annotation| annotation.ty.visit_with(&mut names));
  annotations.nested = local_declarations(module, names.names);
  annotations
}

/// The names in the types of decorated classes, and the variables that share them.
struct UsedNames<'a> {
  merged: &'a HashMap<BytePos, SyntaxContext>,
  names: Vec<Id>,
}

impl Visit for UsedNames<'_> {
  fn visit_ident(&mut self, id: &Ident) {
    self.names.push(id.to_id());
    let variable = self.merged.get(&id.span.lo);
    self.names.extend(variable.map(|context| (id.sym.clone(), *context)));
  }
}

/// A namespace shares exports with other declarations in the same scope. A private child belongs to just one block.
#[derive(Default)]
struct Exports {
  global: Option<usize>,
  bodies: HashMap<Span, usize>,
  names: Vec<Names>,
}

impl Exports {
  fn allocate(&mut self) -> usize {
    self.names.push(Names::default());
    self.names.len() - 1
  }

  fn collect(
    &mut self,
    items: &[ModuleItem],
    parent: Option<usize>,
    ambient: bool,
    shared: &mut HashMap<(Option<usize>, Atom), usize>,
  ) {
    let mut private = HashMap::new();
    for item in items {
      let (namespace, exported) = match item {
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(ExportDecl {
          decl: Decl::TsModule(namespace),
          ..
        })) => (namespace, true),
        ModuleItem::Stmt(Stmt::Decl(Decl::TsModule(namespace))) => (namespace, ambient || parent.is_none()),
        _ => continue,
      };
      let (TsModuleName::Ident(id), Some(body)) = (&namespace.id, &namespace.body) else {
        continue;
      };
      let ambient = ambient || namespace.declare;
      let table = if exported { &mut *shared } else { &mut private };
      let mut scope = if namespace.global {
        *self.global.get_or_insert_with(|| {
          self.names.push(Names::default());
          self.names.len() - 1
        })
      } else {
        *table.entry((parent, id.sym.clone())).or_insert_with(|| self.allocate())
      };
      let mut body = body;
      loop {
        match body {
          TsNamespaceBody::TsModuleBlock(block) => {
            self.bodies.insert(block.span, scope);
            self.names[scope].add_exports(&block.body, ambient);
            self.collect(&block.body, Some(scope), ambient, shared);
            break;
          }
          TsNamespaceBody::TsNamespaceDecl(child) => {
            self.bodies.insert(child.span, scope);
            self.names[scope].add_namespace(&child.id, &child.body);
            scope = *shared
              .entry((Some(scope), child.id.sym.clone()))
              .or_insert_with(|| self.allocate());
            body = &child.body;
          }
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
  /// The shared names of this declaration.
  exports: Option<usize>,
}

struct Scopes<'a> {
  accessor_names: &'a AccessorNames,
  annotations: Annotations,
  exports: Exports,
  /// The type parameters of the method around the current type, if the metadata uses the type.
  in_annotation: Option<HashSet<Atom>>,
  /// Whether the current namespace is only declared, so that all of its names are exports.
  is_ambient: bool,
  namespace: Option<Span>,
  scopes: Vec<Scope>,
  unresolved: SyntaxContext,
}

impl Scopes<'_> {
  fn find(&self, id: &Ident, names: impl Fn(&Names) -> &HashMap<Atom, SyntaxContext>) -> Option<Found> {
    let find = |found: &Names| names(found).get(&id.sym).copied();
    self.scopes.iter().enumerate().rev().find_map(|(scope, known)| {
      let own = find(&known.names).map(|context| (context, false));
      let shared = || Some((find(self.exports.names.get(known.exports?)?)?, true));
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
      self.exports.names.get(scope.exports?)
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
    if names.is_some_and(|names| names.type_params.contains(&id.sym)) {
      self.annotations.type_params.insert(position);
    }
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
      exports: None,
    };
    self.with_scope(scope, visit);
  }

  fn with_type_params(&mut self, params: Option<&TsTypeParamDecl>, visit: impl FnOnce(&mut Self)) {
    let mut names = Names::default();
    names.add_type_params(params);
    self.with_names(names, visit);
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

/// The variables that only a loop has. `var` belongs to the function around it.
fn head_names(head: &ForHead) -> Names {
  let mut names = Names::default();
  match head {
    ForHead::UsingDecl(using) => names.add_pats(&using.decls),
    ForHead::VarDecl(var) if var.kind != VarDeclKind::Var => names.add_pats(&var.decls),
    ForHead::Pat(_) | ForHead::VarDecl(_) => {}
  }
  names
}

impl VisitMut for Scopes<'_> {
  fn visit_mut_arrow_expr(&mut self, arrow: &mut ArrowExpr) {
    let mut names = Names::default();
    names.add_type_params(arrow.type_params.as_deref());
    names.add_pats(&arrow.params);
    // The default value of a parameter does not see the declarations of the body.
    self.with_names(names.clone(), |this| {
      arrow.type_params.visit_mut_with(this);
      arrow.params.visit_mut_with(this);
      arrow.return_type.visit_mut_with(this);
    });
    if let ArrowFunctionBody::FunctionBody(body) = &*arrow.body {
      names.add_body(&body.stmts);
    }
    self.with_names(names, |this| arrow.body.visit_mut_with(this));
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
    class.ident.iter().for_each(|id| names.add_class(id));
    let scope = Scope {
      is_class: true,
      names,
      exports: None,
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
    self.with_names(names.clone(), |this| constructor.params.visit_mut_with(this));
    if let Some(body) = &constructor.body {
      names.add_body(&body.stmts);
    }
    self.with_names(names, |this| constructor.body.visit_mut_with(this));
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
    if let Some(VarDeclOrExpr::VarDecl(var)) = &stmt.init
      && var.kind != VarDeclKind::Var
    {
      names.add_pats(&var.decls);
    }
    self.with_names(names, |this| stmt.visit_mut_children_with(this));
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    let mut names = Names::default();
    names.add_type_params(function.type_params.as_deref());
    names.add_pats(&function.params);
    let mut body = function.body.take();
    self.with_names(names.clone(), |this| function.visit_mut_children_with(this));
    if let Some(body) = &body {
      names.add_body(&body.stmts);
    }
    self.with_names(names, |this| body.visit_mut_with(this));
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
    self.with_names(names, |this| block.body.stmts.visit_mut_with(this));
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
    names.add_private_items(&body.body, self.is_ambient);
    let scope = Scope {
      is_class: false,
      names,
      exports: self.exports.bodies.get(&body.span).copied(),
    };
    self.with_scope(scope, |this| body.visit_mut_children_with(this));
    self.namespace = parent;
  }

  fn visit_mut_ts_module_decl(&mut self, namespace: &mut TsModuleDecl) {
    let parent = self.is_ambient;
    self.is_ambient |= namespace.declare;
    namespace.visit_mut_children_with(self);
    self.is_ambient = parent;
  }

  /// `namespace A.B {}` is `namespace A { export namespace B {} }`.
  fn visit_mut_ts_namespace_decl(&mut self, namespace: &mut TsNamespaceDecl) {
    let scope = Scope {
      is_class: false,
      names: Names::default(),
      exports: self.exports.bodies.get(&namespace.span).copied(),
    };
    self.with_scope(scope, |this| namespace.visit_mut_children_with(this));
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
