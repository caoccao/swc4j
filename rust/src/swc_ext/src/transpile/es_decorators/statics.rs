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

//! The static code of a class that waits until the class has its name, which is after all decorators ran. A decorator can
//! even replace the class.
//!
//! The fields become the ones of another class, whose constructor returns the final class. So they keep their keys, and
//! their values have the same `this` and the same rules as before.

use swc_common::DUMMY_SP;
use swc_common::util::take::Take;
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type};

use super::class::{Lowering, private_ident, private_method};
use super::expressions::{assign, call, computed, sequence, this};
use super::helpers::Helper;
use super::scan::{OuterCode, PrivateNames};
use crate::type_only::HoistedVars;

/// A part of the static code, in the order of the source.
enum Part {
  /// The statements of static blocks without a direct `eval()`, or of one that has it. See `static_code`.
  Blocks { has_direct_eval: bool, stmts: Vec<Stmt> },
  /// Public fields.
  Fields(Vec<ClassMember>),
  /// The initializers that a decorator added to the field before them.
  Initializers(Ident),
  /// A private field, which has to work for the code of the original class.
  Private(PrivateName, Option<Expr>),
}

#[derive(Default)]
pub(super) struct LateStatics(Vec<Part>);

impl LateStatics {
  /// The initializers that nothing else runs yet.
  pub fn take_initializers(&mut self) -> Option<Ident> {
    match self.0.pop() {
      Some(Part::Initializers(id)) => Some(id),
      Some(part) => {
        self.0.push(part);
        None
      }
      None => None,
    }
  }

  pub fn add_block(&mut self, block: StaticBlock) {
    let mut vars = HoistedVars(vec![]);
    block.body.stmts.visit_with(&mut vars);
    let stmts = block.body.stmts;
    let stmt = if vars.0.is_empty() {
      BlockStmt {
        span: block.span,
        stmts,
        ..Default::default()
      }
      .into()
    } else {
      // Its variables need a function.
      call(function(stmts), []).into_stmt()
    };
    let has_direct_eval = OuterCode::of(&stmt).has_direct_eval;
    match self.0.last_mut() {
      Some(Part::Blocks {
        has_direct_eval: false,
        stmts,
      }) if !has_direct_eval => stmts.push(stmt),
      _ => self.0.push(Part::Blocks {
        has_direct_eval,
        stmts: vec![stmt],
      }),
    }
  }

  pub fn add_field(&mut self, field: ClassProp) {
    let field = ClassMember::ClassProp(ClassProp {
      is_static: false,
      ..field
    });
    match self.0.last_mut() {
      Some(Part::Fields(fields)) => fields.push(field),
      _ => self.0.push(Part::Fields(vec![field])),
    }
  }

  pub fn add_initializers(&mut self, id: Ident) {
    self.0.push(Part::Initializers(id));
  }

  pub fn add_private(&mut self, key: PrivateName, value: Option<Expr>) {
    self.0.push(Part::Private(key, value));
  }
}

/// Something that runs static code for an object.
enum Run {
  /// `new _static(object)`
  Fields(Ident),
  /// `_runInitializers(object, _extra)`
  Initializers(Ident),
  /// `_call(_static, object)`
  Method(Ident),
}

fn function(stmts: Vec<Stmt>) -> Expr {
  ArrowExpr {
    body: Box::new(ArrowFunctionBody::FunctionBody(FunctionBody { span: DUMMY_SP, stmts })),
    ..Default::default()
  }
  .into()
}

/// `new id(object)`
fn new_object(id: Ident, object: Expr) -> Expr {
  NewExpr {
    callee: Box::new(id.into()),
    args: Some(vec![object.as_arg()]),
    ..Default::default()
  }
  .into()
}

/// A class whose constructor returns its argument, so that the members of its objects become the ones of the argument.
fn members_of_argument(base: Expr, body: Vec<ClassMember>) -> Expr {
  let class = Class {
    super_class: Some(Box::new(base)),
    body,
    ..Default::default()
  };
  ClassExpr {
    ident: None,
    class: Box::new(class),
  }
  .into()
}

/// A class that adds private static members of another one to an object, which can be the final class.
pub(super) struct PrivateStatics {
  base: Expr,
  id: Ident,
  pub members: Vec<ClassMember>,
}

impl PrivateStatics {
  fn new(base: Expr, name: &str, members: Vec<ClassMember>) -> Self {
    Self {
      base,
      id: private_ident(name),
      members,
    }
  }

  /// `new _Statics(target)`
  fn add_to(&self, target: &Ident) -> Expr {
    new_object(self.id.clone(), target.clone().into())
  }

  /// The class with the original one in it, because its code uses the private names.
  pub fn wrap(self, class: Expr) -> (Ident, Expr) {
    let members = std::iter::once(evaluated_in_key(class)).chain(self.members);
    (self.id, members_of_argument(self.base, members.collect()))
  }
}

/// Moves the uses of `super` next to a direct `eval()` to private methods of the original class, whose base class they
/// see. The parts between them stay where they are, as functions: `super[key()] = value()`.
struct SuperProperties<'l, 'a> {
  block: &'l mut Vec<Stmt>,
  lowering: &'l mut Lowering<'a>,
}

impl SuperProperties<'_, '_> {
  /// Replaces a part with a call of a parameter, unless its evaluation does nothing.
  fn part(&mut self, expr: &mut Expr, parts: &mut Vec<(Ident, Expr)>) {
    if matches!(expr, Expr::Lit(value) if !value.is_regex()) {
      return;
    }
    expr.visit_mut_with(self);
    let id = private_ident("_part");
    let value = ArrowExpr {
      body: Box::new(ArrowFunctionBody::Expr(Box::new(expr.take()))),
      ..Default::default()
    };
    *expr = call(id.clone(), []);
    parts.push((id, value.into()));
  }

  fn key(&mut self, member: &mut SuperPropExpr, parts: &mut Vec<(Ident, Expr)>) {
    if let SuperProp::Computed(key) = &mut member.prop {
      self.part(&mut key.expr, parts);
    }
  }

  fn args(&mut self, args: &mut [ExprOrSpread], parts: &mut Vec<(Ident, Expr)>) {
    args.iter_mut().for_each(|arg| self.part(&mut arg.expr, parts));
  }

  /// Takes the parts out of an expression that uses `super` itself.
  fn parts(&mut self, expr: &mut Expr) -> Option<Vec<(Ident, Expr)>> {
    let mut parts = vec![];
    match expr {
      Expr::Assign(AssignExpr {
        left: AssignTarget::Simple(target),
        right,
        ..
      }) => {
        let target = match target {
          SimpleAssignTarget::Paren(paren) => super_property(&mut paren.expr)?,
          SimpleAssignTarget::SuperProp(member) => member,
          _ => return None,
        };
        self.key(target, &mut parts);
        self.part(right, &mut parts);
      }
      Expr::Call(CallExpr {
        callee: Callee::Expr(callee),
        args,
        ..
      }) => {
        self.key(super_property(callee)?, &mut parts);
        self.args(args, &mut parts);
      }
      Expr::OptChain(chain) => {
        let OptChainBase::Call(call) = &mut *chain.base else {
          return None;
        };
        self.key(super_property(&mut call.callee)?, &mut parts);
        self.args(&mut call.args, &mut parts);
      }
      Expr::TaggedTpl(template) => {
        self.key(super_property(&mut template.tag)?, &mut parts);
        for expr in &mut template.tpl.exprs {
          self.part(expr, &mut parts);
        }
      }
      Expr::Unary(UnaryExpr {
        op: UnaryOp::Delete,
        arg,
        ..
      })
      | Expr::Update(UpdateExpr { arg, .. }) => self.key(super_property(arg)?, &mut parts),
      expr => self.key(super_property(expr)?, &mut parts),
    }
    Some(parts)
  }
}

fn super_property(expr: &mut Expr) -> Option<&mut SuperPropExpr> {
  match expr {
    Expr::Paren(paren) => super_property(&mut paren.expr),
    Expr::SuperProp(member) => Some(member),
    _ => None,
  }
}

impl VisitMut for SuperProperties<'_, '_> {
  noop_visit_mut_type!();

  /// Only these parts of another class use the same `super`.
  fn visit_mut_class(&mut self, class: &mut Class) {
    class.super_class.visit_mut_with(self);
    for member in &mut class.body {
      match member {
        ClassMember::AutoAccessor(accessor) => accessor.key.visit_mut_with(self),
        ClassMember::ClassProp(prop) => prop.key.visit_mut_with(self),
        ClassMember::Method(method) => method.key.visit_mut_with(self),
        _ => {}
      }
    }
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    let Some(parts) = self.parts(expr) else {
      return expr.visit_mut_children_with(self);
    };
    let (params, values): (Vec<_>, Vec<_>) = parts.into_iter().unzip();
    let name = self.lowering.classes.private_name("_super");
    let stmts = vec![expr.take().into_return_stmt().into()];
    let method = self
      .lowering
      .private_function("_super", name, params, stmts, self.block);
    let args = [method.into(), this()].into_iter().chain(values);
    *expr = self.lowering.helper(Helper::Call, args.collect::<Vec<_>>());
  }

  fn visit_mut_function(&mut self, _: &mut Function) {}

  /// A target in a pattern has to stay one.
  fn visit_mut_pat(&mut self, pat: &mut Pat) {
    if let Pat::Expr(expr) = pat
      && let Some(member) = super_property(expr)
    {
      member.prop.visit_mut_with(self);
    } else {
      pat.visit_mut_children_with(self);
    }
  }
}

/// `static [(expr, "_")];`, which evaluates an expression in a class, but as a part of the code around the class.
pub(super) fn evaluated_in_key(expr: Expr) -> ClassMember {
  ClassMember::ClassProp(ClassProp {
    key: computed(DUMMY_SP, sequence([expr], Str::from("_").into())),
    is_static: true,
    ..Default::default()
  })
}

/// Whether the value of a field uses `super`, so that it has to stay in a method of its class. The code of an `eval()`
/// would find the `arguments` of the method.
pub(super) fn needs_home_object(value: &Expr) -> bool {
  let code = OuterCode::of(value);
  code.has_super && !code.has_direct_eval
}

/// What a class with late static code needs around it.
#[derive(Default)]
pub(super) struct Statics {
  /// The statements before and after the final class has its name.
  pub before: Vec<Stmt>,
  pub after: Vec<Stmt>,
  /// The base class, if it has to run before all of the class.
  pub base: Option<(Ident, Box<Expr>)>,
  /// Each of them is a part of the next one.
  pub wrappers: Vec<PrivateStatics>,
}

impl Lowering<'_> {
  fn run_static(&mut self, run: Run, object: Expr) -> Expr {
    match run {
      Run::Fields(id) => new_object(id, object),
      Run::Initializers(id) => self.run(object, id, None),
      Run::Method(id) => self.helper(Helper::Call, [id.into(), object]),
    }
  }

  /// The fields of a class whose objects are the final class.
  fn static_fields(&mut self, mut fields: Vec<ClassMember>, block: &mut Vec<Stmt>) -> Run {
    for field in &mut fields {
      let value = match field {
        ClassMember::ClassProp(ClassProp { value: Some(value), .. })
        | ClassMember::PrivateProp(PrivateProp { value: Some(value), .. }) => value,
        _ => continue,
      };
      if needs_home_object(value) {
        let (run, _) = self.static_code(vec![], Some(*value.take()), block);
        **value = self.run_static(run, this());
      } else if OuterCode::of(&**value).has_super {
        value.visit_mut_with(&mut SuperProperties { block, lowering: self });
      }
    }
    let code = OuterCode::of(&fields);
    let base = self.classes.helper(Helper::ReturnObject);
    let mut class = members_of_argument(base, fields);
    if code.has_direct_eval {
      class = self.helper(Helper::WithSuper, [class, this()]);
    }
    let id = self.variable("_static", None);
    block.push(assign(id.clone(), class).into_stmt());
    Run::Fields(id)
  }

  /// Other static code becomes a method of the original class. A direct `eval()` in it has no `arguments`, which only
  /// the value of a field can tell.
  fn static_code(&mut self, stmts: Vec<Stmt>, result: Option<Expr>, block: &mut Vec<Stmt>) -> (Run, Option<Expr>) {
    let name = self.classes.private_name("_static");
    let result_has_eval = result
      .as_ref()
      .is_some_and(|result| OuterCode::of(result).has_direct_eval);
    if result_has_eval || OuterCode::of(&stmts).has_direct_eval {
      let (value, result) = match result {
        Some(result) => {
          let id = self.variable("_value", None);
          (assign(id.clone(), result), Some(id.into()))
        }
        None => (call(function(stmts), []), None),
      };
      let field = PrivateProp {
        key: name,
        value: Some(Box::new(value)),
        ..Default::default()
      };
      return (self.static_fields(vec![ClassMember::PrivateProp(field)], block), result);
    }
    let mut stmts = stmts;
    stmts.extend(result.map(|result| result.into_return_stmt().into()));
    (
      Run::Method(self.private_function("_static", name, vec![], stmts, block)),
      None,
    )
  }

  /// A variable with a private method of the original class.
  fn private_function(
    &mut self,
    variable: &str,
    name: PrivateName,
    params: Vec<Ident>,
    stmts: Vec<Stmt>,
    block: &mut Vec<Stmt>,
  ) -> Ident {
    let id = self.variable(variable, None);
    let member = MemberExpr {
      span: DUMMY_SP,
      obj: Box::new(this()),
      prop: MemberProp::PrivateName(name.clone()),
    };
    block.push(assign(id.clone(), member.into()).into_stmt());
    self
      .body
      .push(private_method(name, MethodKind::Method, true, params, stmts));
    id
  }

  /// Prepares the late static code in the first static block of the class, and runs it for the final class.
  pub fn finish_statics(&mut self, class: &mut Class, block: &mut Vec<Stmt>, target: &Ident) -> Statics {
    let mut fields = vec![];
    // What runs before the next private field, or after the last one.
    let mut runs = vec![];
    if let Some(extra) = self.static_extra.clone() {
      runs.push(Run::Initializers(extra));
    }
    let mut after = vec![];
    for part in self.late.take().into_iter().flat_map(|late| late.0) {
      match part {
        Part::Blocks { stmts, .. } => {
          let (run, _) = self.static_code(stmts, None, block);
          runs.push(run);
        }
        Part::Fields(members) => runs.push(self.static_fields(members, block)),
        Part::Initializers(extra) => runs.push(Run::Initializers(extra)),
        Part::Private(key, value) => {
          let mut exprs = vec![];
          for run in runs.drain(..) {
            exprs.push(self.run_static(run, this()));
          }
          let value = match value {
            Some(value) if !value.is_lit() => {
              let (run, result) = self.static_code(vec![], Some(value), block);
              let value = self.run_static(run, this());
              match result {
                Some(result) => {
                  exprs.push(value);
                  Some(result)
                }
                None => Some(value),
              }
            }
            value => value,
          };
          let value = match value {
            None if exprs.is_empty() => None,
            value => Some(sequence(exprs, value.unwrap_or_else(|| *Expr::undefined(DUMMY_SP)))),
          };
          fields.push(ClassMember::PrivateProp(PrivateProp {
            key,
            value: value.map(Box::new),
            ..Default::default()
          }));
        }
      }
    }
    let methods = std::mem::take(&mut self.private_methods);
    // The base class can use the same private name of a class around all of them.
    let mut names = PrivateNames::default();
    fields.visit_with(&mut names);
    methods.visit_with(&mut names);
    let outer_names = &self.classes.outer_private_names;
    names
      .0
      .retain(|name| outer_names.iter().any(|names| names.contains(name)));
    let mut base = None;
    if let Some(class_base) = &mut class.super_class
      && !names.0.is_empty()
      && (OuterCode::of(&**class_base).has_direct_eval || !PrivateNames::of(&**class_base).is_disjoint(&names.0))
    {
      let id = private_ident("_super");
      base = Some((id.clone(), class_base.take()));
      **class_base = id.into();
    }
    let mut before = vec![];
    let mut wrappers = vec![];
    // The decorators can already call the original class, so they have to wait until it has the private methods. If the
    // class waits or yields, they also wait for its variables.
    let is_waiting = !methods.is_empty() || self.is_suspended && !block.is_empty();
    let decorate = is_waiting.then(|| function(std::mem::take(block)));
    if !methods.is_empty() {
      let methods = PrivateStatics::new(self.classes.helper(Helper::ReturnObject), "_Methods", methods);
      let original = self.variable("_original", None);
      block.push(assign(original.clone(), this()).into_stmt());
      before.push(methods.add_to(&original).into_stmt());
      let add = IfStmt {
        span: DUMMY_SP,
        test: Box::new(Expr::from(target.clone()).make_bin(BinaryOp::NotEqEq, original)),
        cons: Box::new(methods.add_to(target).into_stmt()),
        alt: None,
      };
      after.push(add.into());
      wrappers.push(methods);
    }
    if let Some(decorate) = decorate {
      let apply = self.variable("_apply", None);
      block.push(assign(apply.clone(), decorate).into_stmt());
      before.push(call(Expr::from(apply), []).into_stmt());
    }
    if !fields.is_empty() {
      let fields = PrivateStatics::new(self.classes.helper(Helper::ReturnObject), "_Statics", fields);
      after.push(fields.add_to(target).into_stmt());
      wrappers.push(fields);
    }
    for run in runs {
      after.push(self.run_static(run, target.clone().into()).into_stmt());
    }
    Statics {
      after,
      base,
      before,
      wrappers,
    }
  }
}
