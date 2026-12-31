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

use std::collections::{BTreeMap, HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::util::take::Take;
use swc_common::{BytePos, DUMMY_SP, Span, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::{ExprFactory, is_maybe_branch_directive};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type};

use super::class::{ClassValue, Lowered, lower};
use super::expressions::{Name, assign, call, computed, declare, literal_key, names_value};
use super::helpers::{Helper, UsedHelpers};
use super::legacy::Around;
use super::loops::move_head;
use super::members::private_text;
use super::scan::{PrivateNames, anonymous_class, declared_private_names, is_lowered};
use crate::transpile::key_annotations::KeyAnnotations;
use crate::transpile::names::reserve_from;
use crate::transpile::output_syntax::is_prototype;
use crate::transpile::var_decl_imports::count_directives;

/// The properties of a module that the classes in it need.
pub(in crate::transpile) struct Settings {
  pub annotations: KeyAnnotations,
  /// The names in strings that a direct `eval()` can use.
  pub evaluated: HashSet<Atom>,
  /// The functions that the calls of legacy decorators use.
  pub helpers: UsedHelpers,
  /// Whether all code has strict mode.
  pub is_module: bool,
  /// The variables for the keys of members with legacy decorators, if the classes have such ones.
  pub legacy_keys: Option<HashMap<BytePos, Ident>>,
  pub unresolved: SyntaxContext,
  pub wrapped_class_targets: HashSet<Span>,
}

/// Lowers the classes of a module with decorators or accessors. Returns the variables with the names of classes, which
/// have to keep them for `eval()` and for the property `name`.
pub(in crate::transpile) fn transform(module: &mut Module, settings: Settings) -> Vec<Id> {
  let mut search = LoweredClass(false);
  module.visit_with(&mut search);
  if !search.0 {
    return vec![];
  }
  let Settings {
    annotations,
    evaluated,
    helpers,
    is_module,
    legacy_keys,
    wrapped_class_targets,
    unresolved,
  } = settings;
  let mut private_names = PrivateNames::of(module);
  private_names.extend(evaluated);
  let mut classes = Classes {
    annotations,
    around: Around::default(),
    class_names: vec![],
    helpers,
    is_module,
    is_reentrant: false,
    legacy_keys,
    outer_private_names: vec![],
    private_names,
    shared_key: Ident::new_private("_key".into(), DUMMY_SP),
    suffixes: HashMap::new(),
    temporary_keys: BTreeMap::new(),
    temporaries: vec![],
    unresolved,
    uses_shared_key: false,
    wrapped_class_targets,
  };
  module.visit_mut_with(&mut classes);
  let mut stmts = classes.helpers.declarations();
  let shared_key = classes.uses_shared_key.then_some(classes.shared_key);
  let variables = shared_key.into_iter().chain(classes.temporaries).map(|id| (id, None));
  let keys = classes.temporary_keys.into_iter();
  let keys = keys.map(|(key, id)| (id, Some(Str::from(key).into())));
  let variables: Vec<_> = variables.chain(keys).collect();
  if !variables.is_empty() {
    stmts.push(declare(VarDeclKind::Var, variables));
  }
  let directives = count_directives(&module.body);
  module
    .body
    .splice(directives..directives, stmts.into_iter().map(ModuleItem::from));
  classes.class_names
}

struct LoweredClass(bool);

impl Visit for LoweredClass {
  fn visit_class(&mut self, class: &Class) {
    self.0 = self.0 || is_lowered(class);
    if !self.0 {
      class.visit_children_with(self);
    }
  }
}

pub(super) struct Classes {
  pub annotations: KeyAnnotations,
  /// What the current statement of a list gets around it.
  pub around: Around,
  /// The variables with the names of classes.
  pub class_names: Vec<Id>,
  helpers: UsedHelpers,
  pub is_module: bool,
  /// Whether the code at the current position can run again before it ends, although it has no variables of its own: the
  /// value of a field, or the default value of a parameter.
  pub is_reentrant: bool,
  pub legacy_keys: Option<HashMap<BytePos, Ident>>,
  /// The private names of the classes around the current one.
  pub outer_private_names: Vec<HashSet<Atom>>,
  private_names: HashSet<Atom>,
  /// A variable of the file for a key that the next expression uses.
  shared_key: Ident,
  /// The numbers after the last private names.
  suffixes: HashMap<Atom, usize>,
  /// The variables with the temporary keys of methods.
  temporary_keys: BTreeMap<Atom, Ident>,
  /// The variables that the function around the current position has to declare. See `Suspended`.
  pub temporaries: Vec<Ident>,
  pub unresolved: SyntaxContext,
  uses_shared_key: bool,
  wrapped_class_targets: HashSet<Span>,
}

impl Classes {
  /// Annotates a string as a key, for each of its uses in the same way. Tools do not agree about an annotation before the
  /// bracket of `["x"]`, or about one that belongs to a property.
  pub fn unify_annotation(&mut self, key: &mut PropName) {
    if !self.annotations.has(key) {
      return;
    }
    let mut value = match key {
      PropName::Computed(key) => match key.expr.unwrap_parens() {
        Expr::Lit(Lit::Str(value)) if self.annotations.is_annotated_string(value) => return,
        Expr::Lit(Lit::Str(value)) => value.clone(),
        _ => return,
      },
      PropName::Str(value) => value.clone(),
      _ => return,
    };
    value.span = self.annotations.string_span();
    self.annotations.add(value.span);
    // The brackets do not have the position of the original annotation.
    *key = computed(DUMMY_SP, value.into());
  }

  /// A variable of the file with a temporary key.
  pub fn key_variable(&mut self, key: Atom) -> Ident {
    let keys = &mut self.temporary_keys;
    let variable = keys
      .entry(key)
      .or_insert_with_key(|key| Ident::new_private(format!("{key}Key").into(), DUMMY_SP));
    variable.clone()
  }

  /// Another use of the same key, with its annotation.
  pub fn copied_key(&self, key: &PropName) -> PropName {
    let mut copy = key.clone();
    if self.annotations.has(key) {
      match &mut copy {
        PropName::Computed(key) => {
          while let Expr::Paren(paren) = &mut *key.expr {
            key.expr = paren.expr.take();
          }
          key.expr.set_span(self.annotations.string_span());
          // This is the position of the original annotation.
          key.span = DUMMY_SP;
        }
        PropName::Ident(name) => name.span = self.annotations.span("@__MANGLE_PROP__"),
        PropName::Str(name) => name.span = self.annotations.string_span(),
        _ => {}
      }
    }
    copy
  }

  pub fn helper(&mut self, helper: Helper) -> Expr {
    self.helpers.get(helper).into()
  }

  /// A private name that no class of the file has.
  pub fn private_name(&mut self, name: &str) -> PrivateName {
    let suffix = self.suffixes.entry(name.into()).or_default();
    PrivateName {
      span: DUMMY_SP,
      name: reserve_from(&mut self.private_names, name, suffix),
    }
  }

  pub fn shared_key(&mut self) -> Ident {
    self.uses_shared_key = true;
    self.shared_key.clone()
  }

  /// The conversion of a key happens once, although the class and its decorators use it. The class does not check a key
  /// that moves, so the conversion does for the one of a static member.
  pub fn convert_key(&mut self, expr: Expr, is_moved_static: bool) -> Expr {
    if matches!(expr.unwrap_parens(), Expr::Tpl(_)) && !is_moved_static {
      return expr;
    }
    let is_static = is_moved_static.then(|| true.into());
    call(self.helper(Helper::ToKey), std::iter::once(expr).chain(is_static))
  }

  /// Visits the body of a loop. Each iteration has its own variables there.
  fn visit_loop_body(&mut self, body: &mut Stmt) {
    let variables = self.visit_code(|this| body.visit_mut_with(this));
    declare_in(body, variables);
  }

  /// Visits the code of a function. Returns the variables that it has to declare.
  fn visit_code(&mut self, visit: impl FnOnce(&mut Self)) -> Vec<Ident> {
    let parent = std::mem::take(&mut self.temporaries);
    let is_reentrant = std::mem::take(&mut self.is_reentrant);
    visit(self);
    self.is_reentrant = is_reentrant;
    std::mem::replace(&mut self.temporaries, parent)
  }

  /// Visits code that can run again before it ends. See `is_reentrant`.
  fn visit_reentrant(&mut self, is_reentrant: bool, visit: impl FnOnce(&mut Self)) {
    let parent = self.is_reentrant;
    self.is_reentrant |= is_reentrant;
    visit(self);
    self.is_reentrant = parent;
  }

  /// Visits a value whose position names an anonymous class.
  fn named(&mut self, value: &mut Expr, name: impl FnOnce() -> Name) {
    if anonymous_class(value).is_none() {
      return value.visit_mut_with(self);
    }
    self.class_expr(value, Some(name()), None);
  }

  /// Returns whether the class is no longer a class expression, which gets its name from its position.
  fn class_expr(&mut self, expr: &mut Expr, name: Option<Name>, shared_name: Option<(Ident, Ident)>) -> bool {
    let mut expr = expr;
    while let Expr::Paren(paren) = expr {
      expr = &mut paren.expr;
    }
    let Expr::Class(ClassExpr { ident, class }) = expr else {
      return false;
    };
    let value = ClassValue {
      name: ident.as_ref().map(text).or(name),
      ident: ident.clone(),
      shared_name,
    };
    if let Some(mut calls) = self.legacy_calls(class) {
      let ident = ident.take();
      ident.iter().for_each(|id| calls.move_into(class, id));
      let class = match self.class(class.take(), value.clone()) {
        Lowered::Class(class) => ClassExpr { ident, class }.into(),
        Lowered::Value(value) => value,
      };
      *expr = self.decorate_expression(class, value, calls);
      return true;
    }
    match self.class(class.take(), value) {
      Lowered::Class(lowered) => {
        *class = lowered;
        false
      }
      Lowered::Value(value) => {
        *expr = value;
        true
      }
    }
  }

  /// `export default class {}`, which can become a variable and an export of it.
  fn default_class(&mut self, span: Span, class: ClassExpr) -> Vec<ModuleItem> {
    let ClassExpr { ident, mut class } = class;
    let name = ident.as_ref().map_or_else(|| "default".into(), |id| id.sym.clone());
    let name = Name::new(Str::from(name), false);
    let mut variable = ident.clone();
    if let Some(calls) = self.legacy_calls(&mut class) {
      let id = variable.get_or_insert_with(|| Ident::new_private("_default".into(), DUMMY_SP));
      self.decorate_declaration(&mut class, id, calls);
    }
    let value = ClassValue {
      name: Some(name.clone()),
      ident: ident.clone(),
      shared_name: None,
    };
    let value = match self.class(class, value) {
      Lowered::Class(class) if ident.is_some() || variable.is_none() => {
        let export = ExportDefaultDecl {
          span,
          decl: DefaultDecl::Class(ClassExpr { ident, class }),
        };
        return vec![ModuleItem::ModuleDecl(export.into())];
      }
      Lowered::Class(class) => self.with_name(ClassExpr { ident: None, class }.into(), &name),
      Lowered::Value(value) => value,
    };
    let Some(id) = variable else {
      let expr = Box::new(value);
      return vec![ModuleItem::ModuleDecl(ExportDefaultExpr { span, expr }.into())];
    };
    // A later assignment to the name changes the export.
    let variable = VarDecl {
      span,
      ..value.into_var_decl(VarDeclKind::Let, id.clone().into())
    };
    let specifier = ExportNamedSpecifier {
      span: DUMMY_SP,
      orig: id.into(),
      exported: Some(ModuleExportName::Ident(Ident::new_no_ctxt("default".into(), DUMMY_SP))),
      is_type_only: false,
    };
    let export = NamedExport {
      span: DUMMY_SP,
      specifiers: vec![specifier.into()],
      src: None,
      type_only: false,
      with: None,
    };
    vec![
      ModuleItem::Stmt(variable.into()),
      ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(export)),
    ]
  }

  /// Visits a statement, and puts what it needs around it into the list.
  fn visit_item<T: From<Stmt>>(&mut self, items: &mut Vec<T>, visit: impl FnOnce(&mut Self, &mut Vec<T>)) {
    let start = items.len();
    let parent = std::mem::take(&mut self.around);
    visit(self, items);
    let around = std::mem::replace(&mut self.around, parent);
    items.splice(start..start, around.before.into_iter().map(T::from));
    items.extend(around.after.into_iter().map(T::from));
  }

  fn class(&mut self, mut class: Box<Class>, value: ClassValue) -> Lowered {
    let is_changed = is_lowered(&class);
    class.decorators.visit_mut_with(self);
    class.super_class.visit_mut_with(self);
    self.outer_private_names.push(declared_private_names(&class));
    let mut keys = HashMap::new();
    for (index, member) in class.body.iter_mut().enumerate() {
      let (key, value, is_static) = match member {
        ClassMember::AutoAccessor(accessor) => {
          accessor.decorators.visit_mut_with(self);
          (&mut accessor.key, &mut accessor.value, accessor.is_static)
        }
        ClassMember::ClassProp(prop) => {
          prop.decorators.visit_mut_with(self);
          prop.key.visit_mut_with(self);
          let Some(value) = &mut prop.value else { continue };
          self.visit_reentrant(!prop.is_static, |this| {
            this.field(index, &mut prop.key, value, &mut keys)
          });
          continue;
        }
        ClassMember::PrivateProp(prop) => {
          prop.decorators.visit_mut_with(self);
          if let Some(value) = &mut prop.value {
            self.visit_reentrant(!prop.is_static, |this| this.named(value, || private_text(&prop.key)));
          }
          continue;
        }
        member => {
          member.visit_mut_with(self);
          continue;
        }
      };
      key.visit_mut_with(self);
      self.visit_reentrant(!is_static, |this| match (key, value) {
        (Key::Private(key), Some(value)) => this.named(value, || private_text(key)),
        (Key::Public(key), Some(value)) => this.field(index, key, value, &mut keys),
        _ => {}
      });
    }
    self.outer_private_names.pop();
    if is_changed || !keys.is_empty() {
      lower(self, class, value, keys)
    } else {
      Lowered::Class(class)
    }
  }

  /// The value of a field. An anonymous class in it can need the key, which then needs a variable.
  fn field(&mut self, index: usize, key: &mut PropName, value: &mut Expr, keys: &mut HashMap<usize, Ident>) {
    if anonymous_class(value).is_none() {
      return value.visit_mut_with(self);
    }
    if let Some(name) = literal_key(key) {
      return self.keyed_class(key, name, value);
    }
    let id = Ident::new_private("_key".into(), DUMMY_SP);
    if self.class_expr(value, Some(Name::new(id.clone(), false)), None) {
      keys.insert(index, id);
    }
  }

  /// An anonymous class as the value of a property. If the generated code uses the key again, both need the annotation.
  fn keyed_class(&mut self, key: &mut PropName, name: Str, value: &mut Expr) {
    let name = Name::new(name, self.annotations.applies_to(key));
    if self.class_expr(value, Some(name), None) {
      self.unify_annotation(key);
    }
  }
}

/// Declares variables at the start of a statement, which becomes a block.
fn declare_in(stmt: &mut Stmt, variables: Vec<Ident>) {
  if variables.is_empty() {
    return;
  }
  let variables = declare(VarDeclKind::Let, variables.into_iter().map(|id| (id, None)));
  if let Stmt::Block(block) = stmt {
    block.stmts.insert(0, variables);
  } else {
    let block = BlockStmt {
      stmts: vec![variables, stmt.take()],
      ..Default::default()
    };
    *stmt = block.into();
  }
}

fn text(id: &Ident) -> Name {
  Name::new(Str::from(id.sym.clone()), false)
}

impl VisitMut for Classes {
  noop_visit_mut_type!();

  fn visit_mut_arrow_expr(&mut self, arrow: &mut ArrowExpr) {
    self.visit_reentrant(true, |this| arrow.params.visit_mut_with(this));
    arrow.body.visit_mut_with(self);
  }

  /// An expression as the body of an arrow function can need variables, too.
  fn visit_mut_arrow_function_body(&mut self, body: &mut ArrowFunctionBody) {
    let ArrowFunctionBody::Expr(expr) = body else {
      return body.visit_mut_children_with(self);
    };
    let variables = self.visit_code(|this| expr.visit_mut_with(this));
    if !variables.is_empty() {
      let variables = declare(VarDeclKind::Let, variables.into_iter().map(|id| (id, None)));
      *body = ArrowFunctionBody::FunctionBody(FunctionBody {
        span: DUMMY_SP,
        stmts: vec![variables, expr.take().into_return_stmt().into()],
      });
    }
  }

  fn visit_mut_assign_expr(&mut self, assign: &mut AssignExpr) {
    assign.left.visit_mut_with(self);
    match assign.left.as_ident() {
      Some(id) if names_value(assign.op) && !self.wrapped_class_targets.contains(&assign.span) => {
        self.named(&mut assign.right, || text(id))
      }
      _ => assign.right.visit_mut_with(self),
    }
  }

  fn visit_mut_assign_pat(&mut self, pat: &mut AssignPat) {
    pat.left.visit_mut_with(self);
    match pat.left.as_ident() {
      Some(id) => self.named(&mut pat.right, || text(id)),
      None => pat.right.visit_mut_with(self),
    }
  }

  fn visit_mut_assign_pat_prop(&mut self, prop: &mut AssignPatProp) {
    if let Some(value) = &mut prop.value {
      self.named(value, || text(&prop.key));
    }
  }

  fn visit_mut_constructor(&mut self, constructor: &mut Constructor) {
    self.visit_reentrant(true, |this| constructor.params.visit_mut_with(this));
    constructor.body.visit_mut_with(self);
  }

  fn visit_mut_decl(&mut self, decl: &mut Decl) {
    let Decl::Class(ClassDecl { ident, declare, class }) = decl else {
      return decl.visit_mut_children_with(self);
    };
    if *declare {
      return;
    }
    if let Some(calls) = self.legacy_calls(class) {
      self.decorate_declaration(class, ident, calls);
    }
    let value = ClassValue {
      name: Some(text(ident)),
      ident: Some(ident.clone()),
      shared_name: None,
    };
    let span = class.span;
    match self.class(class.take(), value) {
      Lowered::Class(lowered) => *class = lowered,
      Lowered::Value(value) => {
        *decl = VarDecl {
          span,
          kind: VarDeclKind::Let,
          decls: vec![VarDeclarator {
            span,
            name: ident.take().into(),
            init: Some(Box::new(value)),
            definite: false,
          }],
          ..Default::default()
        }
        .into();
      }
    }
  }

  /// Parentheses around a class do not change its name.
  fn visit_mut_export_default_expr(&mut self, export: &mut ExportDefaultExpr) {
    self.named(&mut export.expr, || Name::new(Str::from("default"), false));
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    if expr.is_class() {
      self.class_expr(expr, None, None);
    } else {
      expr.visit_mut_children_with(self);
    }
  }

  fn visit_mut_do_while_stmt(&mut self, stmt: &mut DoWhileStmt) {
    self.visit_loop_body(&mut stmt.body);
    stmt.test.visit_mut_with(self);
  }

  fn visit_mut_for_in_stmt(&mut self, stmt: &mut ForInStmt) {
    stmt.left.visit_mut_with(self);
    stmt.right.visit_mut_with(self);
    self.visit_loop_body(&mut stmt.body);
  }

  fn visit_mut_for_of_stmt(&mut self, stmt: &mut ForOfStmt) {
    stmt.left.visit_mut_with(self);
    stmt.right.visit_mut_with(self);
    self.visit_loop_body(&mut stmt.body);
  }

  fn visit_mut_for_stmt(&mut self, stmt: &mut ForStmt) {
    stmt.init.visit_mut_with(self);
    stmt.test.visit_mut_with(self);
    stmt.update.visit_mut_with(self);
    self.visit_loop_body(&mut stmt.body);
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    function.decorators.visit_mut_with(self);
    self.visit_reentrant(true, |this| function.params.visit_mut_with(this));
    function.body.visit_mut_with(self);
  }

  /// The variables of the function come after its directives.
  fn visit_mut_function_body(&mut self, body: &mut FunctionBody) {
    let variables = self.visit_code(|this| body.visit_mut_children_with(this));
    if !variables.is_empty() {
      let directives = body.stmts.iter().take_while(|stmt| is_maybe_branch_directive(stmt));
      let index = directives.count();
      let variables = variables.into_iter().map(|id| (id, None));
      body.stmts.insert(index, declare(VarDeclKind::Let, variables));
    }
  }

  fn visit_mut_key_value_prop(&mut self, prop: &mut KeyValueProp) {
    prop.key.visit_mut_with(self);
    if is_prototype(&prop.key) || anonymous_class(&prop.value).is_none() {
      return prop.value.visit_mut_with(self);
    }
    if let Some(name) = literal_key(&prop.key) {
      return self.keyed_class(&mut prop.key, name, &mut prop.value);
    }
    let PropName::Computed(key) = &mut prop.key else {
      return prop.value.visit_mut_with(self);
    };
    // The evaluation of the class can evaluate this expression again, so it has a variable of its own.
    let name = Ident::new_private("_name".into(), DUMMY_SP);
    let shared_name = (name.clone(), self.shared_key.clone());
    if self.class_expr(&mut prop.value, Some(Name::new(name, false)), Some(shared_name)) {
      let id = self.shared_key();
      *key.expr = assign(id, self.convert_key(*key.expr.take(), false));
    }
  }

  fn visit_mut_module_items(&mut self, items: &mut Vec<ModuleItem>) {
    for mut item in std::mem::take(items) {
      self.visit_item(items, |this, items| match item {
        ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultDecl(ExportDefaultDecl {
          span,
          decl: DefaultDecl::Class(class),
        })) => items.extend(this.default_class(span, class)),
        _ => {
          item.visit_mut_with(this);
          items.push(item);
        }
      });
    }
  }

  fn visit_mut_stmt(&mut self, stmt: &mut Stmt) {
    self.temporaries.extend(move_head(stmt));
    stmt.visit_mut_children_with(self);
  }

  fn visit_mut_stmts(&mut self, stmts: &mut Vec<Stmt>) {
    for mut stmt in std::mem::take(stmts) {
      self.visit_item(stmts, |this, stmts| {
        stmt.visit_mut_with(this);
        stmts.push(stmt);
      });
    }
  }

  /// The object of the statement can have properties with the names of the variables, so they belong into its body.
  fn visit_mut_with_stmt(&mut self, stmt: &mut WithStmt) {
    stmt.obj.visit_mut_with(self);
    let parent = std::mem::take(&mut self.temporaries);
    stmt.body.visit_mut_with(self);
    let variables = std::mem::replace(&mut self.temporaries, parent);
    declare_in(&mut stmt.body, variables);
  }

  fn visit_mut_var_declarator(&mut self, decl: &mut VarDeclarator) {
    decl.name.visit_mut_with(self);
    match (&decl.name, &mut decl.init) {
      (Pat::Ident(id), Some(value)) => self.named(value, || text(id)),
      (_, value) => value.visit_mut_with(self),
    }
  }

  fn visit_mut_while_stmt(&mut self, stmt: &mut WhileStmt) {
    stmt.test.visit_mut_with(self);
    self.visit_loop_body(&mut stmt.body);
  }
}
