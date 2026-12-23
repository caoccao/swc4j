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

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::comments::{Comment, CommentKind, Comments, SingleThreadedComments};
use swc_common::util::take::Take;
use swc_common::{BytePos, DUMMY_SP, Span, Spanned, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::{ExprFactory, is_maybe_branch_directive};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type};

use super::class::{ClassValue, Lowered, lower};
use super::expressions::{Name, assign, call, declare, literal_key};
use super::helpers::{Helper, UsedHelpers};
use super::members::private_text;
use super::scan::{PrivateNames, anonymous_class, declared_private_names, is_lowered};
use crate::transpile::names::reserve_from;
use crate::transpile::output_syntax::is_prototype;
use crate::transpile::var_decl_imports::count_directives;

/// The properties of a module that the classes in it need.
pub(in crate::transpile) struct Settings {
  /// The positions of the properties that a tool can rename, because an annotation tells so.
  pub annotated: HashSet<BytePos>,
  pub comments: SingleThreadedComments,
  /// The names in strings that a direct `eval()` can use.
  pub evaluated: HashSet<Atom>,
  /// Whether all code has strict mode.
  pub is_module: bool,
  pub unresolved: SyntaxContext,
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
    annotated,
    comments,
    evaluated,
    is_module,
    unresolved,
  } = settings;
  let mut private_names = PrivateNames::of(module);
  private_names.extend(evaluated);
  let mut classes = Classes {
    annotated,
    class_names: vec![],
    comments,
    helpers: UsedHelpers::default(),
    is_module,
    outer_private_names: vec![],
    private_names,
    shared_key: Ident::new_private("_key".into(), DUMMY_SP),
    suffixes: HashMap::new(),
    temporaries: vec![],
    unresolved,
    uses_shared_key: false,
  };
  module.visit_mut_with(&mut classes);
  let mut stmts = classes.helpers.declarations();
  let shared_key = classes.uses_shared_key.then_some(classes.shared_key);
  let variables: Vec<_> = shared_key.into_iter().chain(classes.temporaries).collect();
  if !variables.is_empty() {
    stmts.push(declare(VarDeclKind::Var, variables.into_iter().map(|id| (id, None))));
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
  annotated: HashSet<BytePos>,
  /// The variables with the names of classes.
  pub class_names: Vec<Id>,
  comments: SingleThreadedComments,
  helpers: UsedHelpers,
  pub is_module: bool,
  /// The private names of the classes around the current one.
  pub outer_private_names: Vec<HashSet<Atom>>,
  private_names: HashSet<Atom>,
  /// A variable of the file for a key that the next expression uses.
  shared_key: Ident,
  /// The numbers after the last private names.
  suffixes: HashMap<Atom, usize>,
  /// The variables that the function around the current position has to declare. See `Suspended`.
  pub temporaries: Vec<Ident>,
  pub unresolved: SyntaxContext,
  uses_shared_key: bool,
}

impl Classes {
  /// A new position with an annotation.
  pub fn annotated_span(&self, annotation: &str) -> Span {
    let span = Span::dummy_with_cmt();
    let comment = Comment {
      kind: CommentKind::Block,
      span: DUMMY_SP,
      text: annotation.into(),
    };
    self.comments.add_leading(span.lo, comment);
    span
  }

  /// Another use of the same key, with its annotation.
  pub fn copied_key(&self, key: &PropName) -> PropName {
    let mut copy = key.clone();
    if self.is_annotated(key) {
      match &mut copy {
        PropName::Computed(key) => {
          while let Expr::Paren(paren) = &mut *key.expr {
            key.expr = paren.expr.take();
          }
          key.expr.set_span(self.annotated_span("@__KEY__"));
          // This is the position of the original annotation.
          key.span = DUMMY_SP;
        }
        PropName::Ident(name) => name.span = self.annotated_span("@__MANGLE_PROP__"),
        PropName::Str(name) => name.span = self.annotated_span("@__KEY__"),
        _ => {}
      }
    }
    copy
  }

  pub fn helper(&mut self, helper: Helper) -> Expr {
    self.helpers.get(helper).into()
  }

  /// The annotation can also be before the brackets or before parentheses around the key.
  pub fn is_annotated(&self, key: &PropName) -> bool {
    if self.annotated.contains(&key.span_lo()) {
      return true;
    }
    let PropName::Computed(key) = key else { return false };
    let mut expr = &key.expr;
    loop {
      if self.annotated.contains(&expr.span_lo()) {
        return true;
      }
      let Expr::Paren(paren) = &**expr else { return false };
      expr = &paren.expr;
    }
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

  fn class(&mut self, mut class: Box<Class>, value: ClassValue) -> Lowered {
    let is_changed = is_lowered(&class);
    class.decorators.visit_mut_with(self);
    class.super_class.visit_mut_with(self);
    self.outer_private_names.push(declared_private_names(&class));
    let mut keys = HashMap::new();
    for (index, member) in class.body.iter_mut().enumerate() {
      let (key, value) = match member {
        ClassMember::AutoAccessor(accessor) => {
          accessor.decorators.visit_mut_with(self);
          (&mut accessor.key, &mut accessor.value)
        }
        ClassMember::ClassProp(prop) => {
          prop.decorators.visit_mut_with(self);
          prop.key.visit_mut_with(self);
          let Some(value) = &mut prop.value else { continue };
          self.field(index, &prop.key, value, &mut keys);
          continue;
        }
        ClassMember::PrivateProp(prop) => {
          prop.decorators.visit_mut_with(self);
          if let Some(value) = &mut prop.value {
            self.named(value, || private_text(&prop.key));
          }
          continue;
        }
        member => {
          member.visit_mut_with(self);
          continue;
        }
      };
      key.visit_mut_with(self);
      match (key, value) {
        (Key::Private(key), Some(value)) => self.named(value, || private_text(key)),
        (Key::Public(key), Some(value)) => self.field(index, key, value, &mut keys),
        _ => {}
      }
    }
    self.outer_private_names.pop();
    if is_changed || !keys.is_empty() {
      lower(self, class, value, keys)
    } else {
      Lowered::Class(class)
    }
  }

  /// The value of a field. An anonymous class in it can need the key, which then needs a variable.
  fn field(&mut self, index: usize, key: &PropName, value: &mut Expr, keys: &mut HashMap<usize, Ident>) {
    if let Some(name) = literal_key(key) {
      let name = Name::new(name, self.is_annotated(key));
      return self.named(value, || name);
    }
    if anonymous_class(value).is_none() {
      return value.visit_mut_with(self);
    }
    let id = Ident::new_private("_key".into(), DUMMY_SP);
    if self.class_expr(value, Some(Name::new(id.clone(), false)), None) {
      keys.insert(index, id);
    }
  }
}

fn text(id: &Ident) -> Name {
  Name::new(Str::from(id.sym.clone()), false)
}

impl VisitMut for Classes {
  noop_visit_mut_type!();

  /// An expression as the body of an arrow function can need variables, too.
  fn visit_mut_arrow_function_body(&mut self, body: &mut ArrowFunctionBody) {
    let ArrowFunctionBody::Expr(expr) = body else {
      return body.visit_mut_children_with(self);
    };
    let parent = std::mem::take(&mut self.temporaries);
    expr.visit_mut_with(self);
    let variables = std::mem::replace(&mut self.temporaries, parent);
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
    let is_named = matches!(
      assign.op,
      AssignOp::Assign | AssignOp::AndAssign | AssignOp::NullishAssign | AssignOp::OrAssign
    );
    match assign.left.as_ident() {
      Some(id) if is_named => self.named(&mut assign.right, || text(id)),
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

  fn visit_mut_decl(&mut self, decl: &mut Decl) {
    let Decl::Class(ClassDecl { ident, declare, class }) = decl else {
      return decl.visit_mut_children_with(self);
    };
    if *declare {
      return;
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

  /// The variables of the function come after its directives.
  fn visit_mut_function_body(&mut self, body: &mut FunctionBody) {
    let parent = std::mem::take(&mut self.temporaries);
    body.visit_mut_children_with(self);
    let variables = std::mem::replace(&mut self.temporaries, parent);
    if !variables.is_empty() {
      let directives = body.stmts.iter().take_while(|stmt| is_maybe_branch_directive(stmt));
      let index = directives.count();
      let variables = variables.into_iter().map(|id| (id, None));
      body.stmts.insert(index, declare(VarDeclKind::Let, variables));
    }
  }

  fn visit_mut_key_value_prop(&mut self, prop: &mut KeyValueProp) {
    prop.key.visit_mut_with(self);
    if is_prototype(&prop.key) {
      return prop.value.visit_mut_with(self);
    }
    if let Some(name) = literal_key(&prop.key) {
      let name = Name::new(name, self.is_annotated(&prop.key));
      return self.named(&mut prop.value, || name);
    }
    let PropName::Computed(key) = &mut prop.key else {
      return prop.value.visit_mut_with(self);
    };
    if anonymous_class(&prop.value).is_none() {
      return prop.value.visit_mut_with(self);
    }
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
      let ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultDecl(export)) = &mut item else {
        item.visit_mut_with(self);
        items.push(item);
        continue;
      };
      let DefaultDecl::Class(ClassExpr { ident, class }) = &mut export.decl else {
        item.visit_mut_with(self);
        items.push(item);
        continue;
      };
      let name = ident.as_ref().map_or_else(|| "default".into(), |id| id.sym.clone());
      let value = ClassValue {
        name: Some(Name::new(Str::from(name), false)),
        ident: ident.clone(),
        shared_name: None,
      };
      match self.class(class.take(), value) {
        Lowered::Class(lowered) => {
          *class = lowered;
          items.push(item);
        }
        Lowered::Value(value) => match ident.take() {
          // A later assignment to the name changes the export.
          Some(id) => {
            items.push(
              Stmt::from(VarDecl {
                span: export.span,
                ..value.into_var_decl(VarDeclKind::Let, id.clone().into())
              })
              .into(),
            );
            let specifier = ExportNamedSpecifier {
              span: DUMMY_SP,
              orig: id.into(),
              exported: Some(ModuleExportName::Ident(Ident::new_no_ctxt("default".into(), DUMMY_SP))),
              is_type_only: false,
            };
            items.push(ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(NamedExport {
              span: DUMMY_SP,
              specifiers: vec![specifier.into()],
              src: None,
              type_only: false,
              with: None,
            })));
          }
          None => items.push(ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultExpr(
            ExportDefaultExpr {
              span: export.span,
              expr: Box::new(value),
            },
          ))),
        },
      }
    }
  }

  /// The object of the statement can have properties with the names of the variables, so they belong into its body.
  fn visit_mut_with_stmt(&mut self, stmt: &mut WithStmt) {
    stmt.obj.visit_mut_with(self);
    let parent = std::mem::take(&mut self.temporaries);
    stmt.body.visit_mut_with(self);
    let variables = std::mem::replace(&mut self.temporaries, parent);
    if !variables.is_empty() {
      let variables = declare(VarDeclKind::Let, variables.into_iter().map(|id| (id, None)));
      let block = BlockStmt {
        stmts: vec![variables, *stmt.body.take()],
        ..Default::default()
      };
      *stmt.body = block.into();
    }
  }

  fn visit_mut_var_declarator(&mut self, decl: &mut VarDeclarator) {
    decl.name.visit_mut_with(self);
    match (&decl.name, &mut decl.init) {
      (Pat::Ident(id), Some(value)) => self.named(value, || text(id)),
      (_, value) => value.visit_mut_with(self),
    }
  }
}
