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

//! Finds the name `await` at the top level of a script.
//!
//! In a script, `await` is an ordinary name, so `await (x).y` calls a
//! function. If the output loads the JSX runtime with `import` or
//! `await import()`, the same text waits for `(x).y`, and the parser has to
//! read it again with the rules of a module.

use std::collections::HashMap;

use swc_atoms::Atom;
use swc_common::BytePos;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitMut, VisitWith, noop_visit_mut_type, noop_visit_type};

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

/// The names `await` in ordinary functions, which are valid if the top level can wait, unless the code is a module.
/// Other names of the same length replace them while the parser reads the code with the rules of a module.
pub(crate) struct NestedAwaitNames {
  in_function: bool,
  /// The start and the end of each name, which can have escape sequences.
  positions: HashMap<BytePos, BytePos>,
  replacement: Atom,
}

impl NestedAwaitNames {
  pub fn find(program: &Program) -> Self {
    let mut names = Self {
      in_function: false,
      positions: HashMap::new(),
      replacement: Atom::default(),
    };
    program.visit_with(&mut names);
    names
  }

  /// The text without the names. All positions stay the same.
  pub fn hide(&mut self, text: &str) -> String {
    let mut bytes = text.as_bytes().to_vec();
    if self.positions.is_empty() {
      return text.into();
    }
    let candidates = (0..10_000).map(|index| format!("_{index:04}"));
    let replacement = candidates.into_iter().find(|name| !text.contains(name));
    self.replacement = replacement.unwrap_or_else(|| "await".into()).into();
    self.positions.retain(|start, end| {
      // A plugin can create a name with another position.
      let name = bytes.get_mut(start.0 as usize - 1..end.0 as usize - 1);
      let Some(name) = name.filter(|name| **name == *b"await" || name.contains(&b'\\')) else {
        return false;
      };
      name.fill(b'_');
      name[..self.replacement.len()].copy_from_slice(self.replacement.as_bytes());
      true
    });
    String::from_utf8(bytes).unwrap_or_else(|_| text.into())
  }

  fn with_function(&mut self, in_function: bool, visit: impl FnOnce(&mut Self)) {
    let parent = std::mem::replace(&mut self.in_function, in_function);
    visit(self);
    self.in_function = parent;
  }
}

impl Visit for NestedAwaitNames {
  noop_visit_type!();

  /// The parameters follow the rules of the code around the arrow function.
  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    arrow.params.visit_with(self);
    self.with_function(!arrow.is_async, |this| arrow.body.visit_with(this));
  }

  fn visit_constructor(&mut self, constructor: &Constructor) {
    self.with_function(true, |this| constructor.visit_children_with(this));
  }

  /// The name of a function expression follows its own rules.
  fn visit_fn_expr(&mut self, function: &FnExpr) {
    self.with_function(!function.function.is_async, |this| function.ident.visit_with(this));
    function.function.visit_with(self);
  }

  fn visit_function(&mut self, function: &Function) {
    function.decorators.visit_with(self);
    self.with_function(!function.is_async, |this| {
      function.params.visit_with(this);
      function.body.visit_with(this);
    });
  }

  fn visit_ident(&mut self, id: &Ident) {
    if self.in_function && id.sym == "await" {
      self.positions.insert(id.span.lo, id.span.hi);
    }
  }
}

impl VisitMut for NestedAwaitNames {
  noop_visit_mut_type!();

  fn visit_mut_ident(&mut self, id: &mut Ident) {
    if id.sym.starts_with(&*self.replacement) && self.positions.contains_key(&id.span.lo) {
      id.sym = "await".into();
    }
  }
}
