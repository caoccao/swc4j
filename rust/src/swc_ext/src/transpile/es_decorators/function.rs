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

//! The function around a class, which has the variables of each evaluation.

use swc_common::DUMMY_SP;
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;

use super::expressions::call;

/// A function that is called in its place. It keeps `this`, `super`, `arguments` and `new.target` of the code around it.
pub(super) struct Around {
  /// Something that the function receives.
  pub arg: Option<(Ident, Ident)>,
  /// Whether it has code of the class that needs strict mode, which the code around the class does not always have.
  pub is_strict: bool,
  pub stmts: Vec<Stmt>,
}

pub(in crate::transpile) fn use_strict() -> Stmt {
  let directive = Str {
    span: DUMMY_SP,
    value: "use strict".into(),
    raw: Some("\"use strict\"".into()),
  };
  Expr::from(directive).into_stmt()
}

impl Around {
  pub fn into_call(self) -> Expr {
    let Self {
      arg,
      is_strict,
      mut stmts,
    } = self;
    if is_strict {
      stmts.insert(0, use_strict());
    }
    let (params, args): (Vec<_>, Vec<Expr>) = arg.into_iter().map(|(id, arg)| (Pat::from(id), arg.into())).unzip();
    let function = ArrowExpr {
      params,
      body: Box::new(ArrowFunctionBody::FunctionBody(FunctionBody { span: DUMMY_SP, stmts })),
      ..Default::default()
    };
    call(function, args)
  }
}
