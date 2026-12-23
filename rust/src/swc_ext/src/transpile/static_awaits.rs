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

//! Lets V8 read the variable `await` in a static field.
//!
//! `static x = await;` is valid in a script, but V8 reserves the name there, as in a static block. It accepts the name in
//! a function, which has rules of its own.

use swc_common::DUMMY_SP;
use swc_common::util::take::Take;
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type};

use super::es_decorators::{gets_name, literal_key, with_name};

/// `static x = (() => await)();`
pub(super) struct StaticAwaits;

impl StaticAwaits {
  fn wrap(value: &mut Option<Box<Expr>>, name: Option<Str>) {
    let Some(value) = value.as_mut().filter(|value| AwaitName::is_in(value)) else {
      return;
    };
    let mut result = *value.take();
    if let Some(name) = name.filter(|_| gets_name(&result)) {
      result = ParenExpr {
        span: DUMMY_SP,
        expr: Box::new(with_name(result, name.into())),
      }
      .into();
    }
    let function = ArrowExpr {
      body: Box::new(ArrowFunctionBody::Expr(Box::new(result))),
      ..Default::default()
    };
    let function = ParenExpr {
      span: DUMMY_SP,
      expr: Box::new(function.into()),
    };
    **value = function.as_call(DUMMY_SP, vec![]);
  }
}

impl VisitMut for StaticAwaits {
  noop_visit_mut_type!();

  fn visit_mut_class_prop(&mut self, prop: &mut ClassProp) {
    prop.visit_mut_children_with(self);
    if prop.is_static {
      Self::wrap(&mut prop.value, literal_key(&prop.key));
    }
  }

  fn visit_mut_private_prop(&mut self, prop: &mut PrivateProp) {
    prop.visit_mut_children_with(self);
    if prop.is_static {
      Self::wrap(&mut prop.value, Some(format!("#{}", prop.key.name).into()));
    }
  }
}

/// Finds the variable `await` outside of functions.
struct AwaitName(bool);

impl AwaitName {
  fn is_in(value: &Expr) -> bool {
    let mut name = Self(false);
    value.visit_with(&mut name);
    name.0
  }
}

impl Visit for AwaitName {
  noop_visit_type!();

  /// The parameters belong to the code around the function here.
  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    arrow.params.visit_with(self);
  }

  fn visit_class(&mut self, class: &Class) {
    class.super_class.visit_with(self);
    for member in &class.body {
      match member {
        ClassMember::ClassProp(prop) => prop.key.visit_with(self),
        ClassMember::Method(method) => method.key.visit_with(self),
        _ => {}
      }
    }
  }

  fn visit_function(&mut self, _: &Function) {}

  fn visit_ident(&mut self, id: &Ident) {
    self.0 |= id.sym == "await";
  }
}
