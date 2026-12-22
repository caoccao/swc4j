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

//! Reads the targets of aliases that might be only a type.
//!
//! TypeScript removes `import V = F.x` if `x` is only a type. A computed
//! member such as `static [k]() {}` can have the same name, and the type of
//! `k` can come from another file. The generated code then looks for an own
//! property, so that it neither loses a value nor runs an inherited getter:
//!
//! ```js
//! const V = Object.getOwnPropertyDescriptor(F, "x") ? F.x : void 0;
//! ```

use std::collections::HashSet;

use swc_atoms::Atom;
use swc_common::{DUMMY_SP, Span};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

/// SWC keeps the position of the last name of an alias.
pub(super) struct PossibleAliases<'a> {
  pub members: &'a HashSet<Span>,
  pub object: &'a Expr,
}

impl VisitMut for PossibleAliases<'_> {
  noop_visit_mut_type!();

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    if let Expr::Member(MemberExpr {
      obj,
      prop: MemberProp::Ident(name),
      ..
    }) = expr
      && self.members.contains(&name.span)
    {
      let property = self
        .object
        .clone()
        .make_member("getOwnPropertyDescriptor".into())
        .as_call(
          DUMMY_SP,
          vec![obj.clone().as_arg(), Str::from(name.sym.clone()).as_arg()],
        );
      let test = if crate::symbols::is_function_property(&name.sym) {
        is_declared(property)
      } else {
        property
      };
      *expr = CondExpr {
        span: DUMMY_SP,
        test: Box::new(test),
        cons: Box::new(expr.clone()),
        alt: Expr::undefined(DUMMY_SP),
      }
      .into();
    } else {
      expr.visit_mut_children_with(self);
    }
  }
}

/// Each function has a property such as `name`. A member of the class can be changed, and it can have a getter.
fn is_declared(property: Expr) -> Expr {
  let own = Ident::new_private(Atom::from("own"), DUMMY_SP);
  let flag = |name: &str| own.clone().make_member(name.into());
  let is_declared = own.clone().make_bin(
    BinaryOp::LogicalAnd,
    flag("writable").make_bin(BinaryOp::LogicalOr, flag("get")),
  );
  let check = ArrowExpr {
    params: vec![own.into()],
    body: Box::new(ArrowFunctionBody::Expr(Box::new(is_declared))),
    ..Default::default()
  };
  check.as_call(DUMMY_SP, vec![property.as_arg()])
}
