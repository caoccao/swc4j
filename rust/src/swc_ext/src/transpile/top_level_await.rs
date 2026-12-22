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

//! Finds the name `await` at the top level of a script.
//!
//! In a script, `await` is an ordinary name, so `await (x).y` calls a
//! function. If the output loads the JSX runtime with `import` or
//! `await import()`, the same text waits for `(x).y`, and the parser has to
//! read it again with the rules of a module.

use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

/// Whether code outside of functions, whose own rules do not depend on the top level, uses the name `await`.
pub(crate) fn has_top_level_await_name(program: &Program) -> bool {
  let mut names = AwaitNames(false);
  program.visit_with(&mut names);
  names.0
}

/// Whether the parser recovered from a missing or invalid expression.
pub(crate) fn has_invalid_code(program: &Program) -> bool {
  let mut code = InvalidCode(false);
  program.visit_with(&mut code);
  code.0
}

struct InvalidCode(bool);

impl Visit for InvalidCode {
  fn visit_invalid(&mut self, _: &Invalid) {
    self.0 = true;
  }
}

struct AwaitNames(bool);

impl Visit for AwaitNames {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    arrow.params.visit_with(self);
  }

  fn visit_auto_accessor(&mut self, accessor: &AutoAccessor) {
    accessor.decorators.visit_with(self);
    accessor.key.visit_with(self);
  }

  fn visit_class_prop(&mut self, prop: &ClassProp) {
    prop.decorators.visit_with(self);
    prop.key.visit_with(self);
  }

  fn visit_constructor(&mut self, constructor: &Constructor) {
    for param in &constructor.params {
      match param {
        ParamOrTsParamProp::Param(param) => param.decorators.visit_with(self),
        ParamOrTsParamProp::TsParamProp(param) => param.decorators.visit_with(self),
      }
    }
  }

  /// Decorators run with the code around the class.
  fn visit_function(&mut self, function: &Function) {
    function.decorators.visit_with(self);
    for param in &function.params {
      param.decorators.visit_with(self);
    }
  }

  fn visit_ident(&mut self, id: &Ident) {
    self.0 |= id.sym == "await";
  }

  fn visit_private_prop(&mut self, prop: &PrivateProp) {
    prop.decorators.visit_with(self);
  }

  fn visit_static_block(&mut self, _: &StaticBlock) {}

  /// Enums and namespaces become functions.
  fn visit_ts_enum_decl(&mut self, _: &TsEnumDecl) {}

  fn visit_ts_module_decl(&mut self, _: &TsModuleDecl) {}
}
