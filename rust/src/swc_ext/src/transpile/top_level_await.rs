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

//! Reads `await (x)` like a module does.
//!
//! In a script, `await` is an ordinary name, so `await (x).y` calls a
//! function. If the output loads the JSX runtime with `import` or
//! `await import()`, the same text waits for `(x).y`. The syntax tree has to
//! say so, or the printed code would have other parentheses than its meaning
//! needs.

use swc_common::util::take::Take;
use swc_common::{BytePos, Span, Spanned};
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_type};

/// Whether a script uses the name `await`.
pub(super) fn has_await(program: &Program) -> bool {
  let mut names = AwaitNames(false);
  program.visit_with(&mut names);
  names.0
}

struct AwaitNames(bool);

impl Visit for AwaitNames {
  noop_visit_type!();

  fn visit_ident(&mut self, id: &Ident) {
    self.0 |= is_await_name(id);
  }
}

fn is_await_name(id: &Ident) -> bool {
  id.sym == "await"
}

/// Changes the expressions at the top level. The name stays where a module allows no `await` expression, so that it is
/// reported. The top level of a script has no other `await` expressions.
pub(super) struct TopLevelAwait;

impl VisitMut for TopLevelAwait {
  fn visit_mut_arrow_expr(&mut self, _: &mut ArrowExpr) {}

  fn visit_mut_auto_accessor(&mut self, accessor: &mut AutoAccessor) {
    accessor.decorators.visit_mut_with(self);
    accessor.key.visit_mut_with(self);
  }

  fn visit_mut_class(&mut self, class: &mut Class) {
    class.visit_mut_children_with(self);
    class.super_class.iter_mut().for_each(|base| restore_name(base));
  }

  fn visit_mut_class_prop(&mut self, prop: &mut ClassProp) {
    prop.decorators.visit_mut_with(self);
    prop.key.visit_mut_with(self);
  }

  fn visit_mut_constructor(&mut self, constructor: &mut Constructor) {
    for param in &mut constructor.params {
      match param {
        ParamOrTsParamProp::Param(param) => param.decorators.visit_mut_with(self),
        ParamOrTsParamProp::TsParamProp(param) => param.decorators.visit_mut_with(self),
      }
    }
  }

  fn visit_mut_decorator(&mut self, decorator: &mut Decorator) {
    decorator.visit_mut_children_with(self);
    restore_name(&mut decorator.expr);
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    expr.visit_mut_children_with(self);
    match expr {
      Expr::Bin(bin) if bin.op == BinaryOp::Exp => restore_name(&mut bin.left),
      Expr::Bin(sum) if is_name(&sum.left) => {
        let op = match sum.op {
          BinaryOp::Add => UnaryOp::Plus,
          BinaryOp::Sub => UnaryOp::Minus,
          _ => return,
        };
        let start = sum.left.span_lo();
        // The sign only applies to the first operand, e.g. in `await + x * 2`.
        let Some(operand) = first_factor(&mut sum.right) else {
          return;
        };
        let span = operand.span().with_lo(start);
        let arg = operand.take();
        **operand = await_expr(span, UnaryExpr { span, op, arg }.into());
        *expr = *sum.right.take();
      }
      _ => {
        let span = expr.span();
        let Some(object) = object_of(expr) else { return };
        if is_name(object) {
          if let Some(operand) = first_operand(expr) {
            *expr = await_expr(span, operand);
          }
        } else if let Expr::Await(inner) = &mut **object {
          // The rest of `await (x).y` belongs to the operand.
          *object = inner.arg.take();
          *expr = await_expr(span, expr.take());
        }
      }
    }
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    // Decorators run with the code around the class.
    function.decorators.visit_mut_with(self);
    for param in &mut function.params {
      param.decorators.visit_mut_with(self);
    }
  }

  fn visit_mut_new_expr(&mut self, new: &mut NewExpr) {
    new.visit_mut_children_with(self);
    restore_name(&mut new.callee);
  }

  fn visit_mut_pat(&mut self, pat: &mut Pat) {
    pat.visit_mut_children_with(self);
    if let Pat::Expr(expr) = pat {
      restore_name(expr);
    }
  }

  fn visit_mut_private_prop(&mut self, prop: &mut PrivateProp) {
    prop.decorators.visit_mut_with(self);
  }

  fn visit_mut_simple_assign_target(&mut self, target: &mut SimpleAssignTarget) {
    target.visit_mut_children_with(self);
    match target {
      SimpleAssignTarget::Member(member) => restore_name(&mut member.obj),
      SimpleAssignTarget::Paren(paren) => restore_name(&mut paren.expr),
      _ => {}
    }
  }

  fn visit_mut_static_block(&mut self, _: &mut StaticBlock) {}

  /// Enums and namespaces become functions.
  fn visit_mut_ts_enum_decl(&mut self, _: &mut TsEnumDecl) {}

  fn visit_mut_ts_module_decl(&mut self, _: &mut TsModuleDecl) {}

  fn visit_mut_update_expr(&mut self, update: &mut UpdateExpr) {
    update.visit_mut_children_with(self);
    restore_name(&mut update.arg);
  }
}

fn await_expr(span: Span, arg: Expr) -> Expr {
  AwaitExpr {
    span,
    arg: Box::new(arg),
  }
  .into()
}

/// The first operand of a product. A sign cannot precede `x ** y`.
fn first_factor(mut expr: &mut Box<Expr>) -> Option<&mut Box<Expr>> {
  while expr.is_bin() {
    expr = match &mut **expr {
      Expr::Bin(product) if product.op != BinaryOp::Exp => &mut product.left,
      _ => return None,
    };
  }
  Some(expr)
}

/// `(x)`, `[x]` or a template right after the name.
fn first_operand(expr: &mut Expr) -> Option<Expr> {
  Some(match expr {
    Expr::Call(CallExpr {
      span,
      args,
      type_args: None,
      ..
    }) if !args.is_empty() && args.iter().all(|arg| arg.spread.is_none()) => {
      let span = span.with_lo(args[0].span_lo());
      let mut exprs: Vec<_> = args.drain(..).map(|arg| arg.expr).collect();
      let expr = if exprs.len() == 1 {
        exprs.remove(0)
      } else {
        SeqExpr { span, exprs }.into()
      };
      ParenExpr { span, expr }.into()
    }
    Expr::Member(MemberExpr {
      prop: MemberProp::Computed(key),
      ..
    }) => {
      let elems = match key.expr.take() {
        elems if elems.is_seq() => elems.expect_seq().exprs,
        elem => vec![elem],
      };
      ArrayLit {
        span: key.span,
        elems: elems.into_iter().map(|elem| Some(elem.into())).collect(),
      }
      .into()
    }
    Expr::TaggedTpl(TaggedTpl {
      tpl, type_params: None, ..
    }) => Expr::Tpl(*tpl.take()),
    _ => return None,
  })
}

fn is_name(expr: &Expr) -> bool {
  matches!(expr, Expr::Ident(id) if is_await_name(id))
}

/// The expression that a call, a member access or a template continues.
fn object_of(expr: &mut Expr) -> Option<&mut Box<Expr>> {
  match expr {
    Expr::Call(CallExpr {
      callee: Callee::Expr(callee),
      ..
    }) => Some(callee),
    Expr::Member(member) => Some(&mut member.obj),
    Expr::OptChain(chain) => Some(match &mut *chain.base {
      OptChainBase::Call(call) => &mut call.callee,
      OptChainBase::Member(member) => &mut member.obj,
    }),
    Expr::TaggedTpl(template) => Some(&mut template.tag),
    Expr::TsNonNull(value) => Some(&mut value.expr),
    _ => None,
  }
}

fn restore_name(expr: &mut Expr) {
  if let Expr::Await(value) = expr {
    let span = value.span;
    *expr = Ident::new_no_ctxt("await".into(), span.with_hi(span.lo + BytePos(5))).into();
  }
}
