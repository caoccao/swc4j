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

//! Finds decorators at positions where no JavaScript or TypeScript can have them.
//!
//! The parser reads decorators before any statement and any member of a class, and drops them if the syntax tree has no
//! place for them, e.g. before a constructor.

use std::collections::HashSet;

use swc_common::{BytePos, Span};
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith};

/// The decorators that the syntax tree does not have, of all the ones that start at some positions.
pub(crate) fn dropped_decorators(program: &Program, positions: &[BytePos]) -> Vec<Span> {
  if positions.is_empty() {
    return vec![];
  }
  let mut known = Decorators::default();
  program.visit_with(&mut known);
  let dropped = positions.iter().filter(|position| !known.0.contains(position));
  dropped
    .map(|position| Span::new(*position, *position + BytePos(1)))
    .collect()
}

#[derive(Default)]
struct Decorators(HashSet<BytePos>);

impl Decorators {
  /// Only the functions in a class can have decorators, and so can their parameters.
  fn plain_function(&mut self, function: &Function) {
    for param in &function.params {
      param.pat.visit_with(self);
    }
    function.body.visit_with(self);
  }
}

impl Visit for Decorators {
  fn visit_decorator(&mut self, decorator: &Decorator) {
    self.0.insert(decorator.span.lo);
    decorator.visit_children_with(self);
  }

  fn visit_fn_decl(&mut self, function: &FnDecl) {
    self.plain_function(&function.function);
  }

  fn visit_fn_expr(&mut self, function: &FnExpr) {
    self.plain_function(&function.function);
  }
}
