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

//! The function around a class, which has the variables of each evaluation.

use swc_common::DUMMY_SP;
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_utils::function::FnEnvHoister;

use super::expressions::{call, this};
use super::helpers::Helper;
use super::scan::OuterCode;
use super::transform::Classes;

/// A function that is called in its place. The code of the class that belongs to the code around it can wait or yield,
/// so the function does, too.
pub(super) struct Around<'a> {
  /// Something that the function receives.
  pub arg: Option<(Ident, Ident)>,
  /// Whether it has code of the class that needs strict mode, which the code around the class does not always have.
  pub is_strict: bool,
  /// The code of the class that belongs to the code around it.
  pub outer: &'a OuterCode,
  pub stmts: Vec<Stmt>,
  pub value: Expr,
}

fn arrow(params: Vec<Pat>, body: ArrowFunctionBody, is_async: bool) -> Expr {
  ArrowExpr {
    params,
    body: Box::new(body),
    is_async,
    ..Default::default()
  }
  .into()
}

/// `[value]`, because the result of an asynchronous function cannot be a class with a static method `then`.
fn wrap(value: Expr) -> Expr {
  ArrayLit {
    span: DUMMY_SP,
    elems: vec![Some(value.as_arg())],
  }
  .into()
}

fn unwrap(value: Expr) -> Expr {
  value.computed_member(0.0).into()
}

impl Around<'_> {
  pub fn into_call(self, classes: &mut Classes) -> Expr {
    let Self {
      arg,
      is_strict,
      outer,
      mut stmts,
      value,
    } = self;
    let is_async = if outer.yields { classes.in_async } else { outer.awaits };
    let value = if is_async { wrap(value) } else { value };
    stmts.push(value.into_return_stmt().into());
    let mut body = FunctionBody { span: DUMMY_SP, stmts };
    let (mut params, mut args): (Vec<_>, Vec<_>) = arg.into_iter().map(|(id, arg)| (Pat::from(id), arg.into())).unzip();
    if outer.yields {
      // A generator has a receiver and arguments of its own.
      for variable in FnEnvHoister::new(classes.unresolved).capture_inline(&mut body) {
        params.push(variable.name);
        args.extend(variable.init.map(|init| *init));
      }
    }
    if is_strict {
      body.stmts.insert(0, Expr::from(Str::from("use strict")).into_stmt());
    }
    let result: Expr = if outer.yields {
      let generator = |params: Vec<Pat>| -> Expr {
        let function = Function {
          params: params.into_iter().map(Param::from).collect(),
          body: Some(body),
          is_async,
          is_generator: true,
          ..Default::default()
        };
        FnExpr {
          ident: None,
          function: Box::new(function),
        }
        .into()
      };
      let generator = if outer.has_direct_eval {
        let arguments = Ident::new("arguments".into(), DUMMY_SP, classes.unresolved);
        let spread = ExprOrSpread {
          spread: Some(DUMMY_SP),
          expr: Box::new(arguments.into()),
        };
        let mut inner = call(classes.helper(Helper::Call), [generator(vec![]), this()]);
        if let Expr::Call(inner) = &mut inner {
          inner.args.push(spread);
        }
        call(arrow(params, ArrowFunctionBody::Expr(Box::new(inner)), false), args)
      } else {
        call(generator(params), args)
      };
      YieldExpr {
        span: DUMMY_SP,
        arg: Some(Box::new(generator)),
        delegate: true,
      }
      .into()
    } else {
      let function = call(arrow(params, ArrowFunctionBody::FunctionBody(body), is_async), args);
      if is_async {
        AwaitExpr {
          span: DUMMY_SP,
          arg: Box::new(function),
        }
        .into()
      } else {
        function
      }
    };
    if is_async { unwrap(result) } else { result }
  }
}
