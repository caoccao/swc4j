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

use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use swc_common::sync::Lrc;
use swc_common::{DUMMY_SP, FileName, SourceMap, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_parser::parse_file_as_script;
use swc_ecma_transforms_base::helpers::HELPERS;
use swc_ecma_utils::DropSpan;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

/// A function that the output calls.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::transpile) enum Helper {
  ApplyDecorators,
  Bind,
  Call,
  ConstructorOf,
  CreateMetadata,
  CreateReference,
  DefineMetadata,
  DefineMethod,
  Iterate,
  ReadLocal,
  ReadName,
  ReturnObject,
  RunInitializers,
  SetName,
  TakeMethod,
  ToKey,
  WithSuper,
}

impl Helper {
  fn name(self) -> &'static str {
    match self {
      Self::ApplyDecorators => "_applyDecorators",
      Self::Bind => "_bind",
      Self::Call => "_call",
      Self::ConstructorOf => "_constructorOf",
      Self::CreateMetadata => "_createMetadata",
      Self::CreateReference => "_createReference",
      Self::DefineMetadata => "_defineMetadata",
      Self::DefineMethod => "_defineMethod",
      Self::Iterate => "_iterate",
      Self::ReadLocal => "_readLocal",
      Self::ReadName => "_readName",
      Self::ReturnObject => "_returnObject",
      Self::RunInitializers => "_runInitializers",
      Self::SetName => "_setName",
      Self::TakeMethod => "_takeMethod",
      Self::ToKey => "_toKey",
      Self::WithSuper => "_withSuper",
    }
  }
}

static FUNCTIONS: LazyLock<HashMap<String, FnDecl>> = LazyLock::new(|| {
  let source_map = Lrc::new(SourceMap::default());
  let file = source_map.new_source_file(
    FileName::Custom("es_decorators/helpers.js".into()).into(),
    include_str!("helpers.js"),
  );
  let script = parse_file_as_script(&file, Default::default(), EsVersion::latest(), None, &mut vec![]);
  let stmts = script.map(|script| script.body).unwrap_or_default();
  let functions = stmts.into_iter().filter_map(|stmt| match stmt {
    Stmt::Decl(Decl::Fn(mut function)) => {
      function.visit_mut_with(&mut DropSpan);
      Some((function.ident.sym.to_string(), function))
    }
    _ => None,
  });
  functions.collect()
});

/// The helpers that a file needs. They follow the rules of the ones of SWC, whose names and globals are protected.
#[derive(Default)]
pub(in crate::transpile) struct UsedHelpers(BTreeSet<Helper>);

impl UsedHelpers {
  pub(super) fn context() -> SyntaxContext {
    HELPERS.with(|helpers| SyntaxContext::empty().apply_mark(helpers.mark()))
  }

  pub fn get(&mut self, helper: Helper) -> Ident {
    self.0.insert(helper);
    Ident::new(helper.name().into(), DUMMY_SP, Self::context())
  }

  pub fn declarations(&self) -> Vec<Stmt> {
    let mut context = SetContext(Self::context());
    let functions = self.0.iter().filter_map(|helper| FUNCTIONS.get(helper.name()));
    functions
      .cloned()
      .map(|mut function| {
        function.visit_mut_with(&mut context);
        function.into()
      })
      .collect()
  }
}

struct SetContext(SyntaxContext);

impl VisitMut for SetContext {
  noop_visit_mut_type!();

  fn visit_mut_ident(&mut self, id: &mut Ident) {
    id.ctxt = self.0;
  }
}

#[test]
fn test_helpers() {
  use Helper::*;
  let helpers = [
    ApplyDecorators,
    Bind,
    Call,
    ConstructorOf,
    CreateMetadata,
    CreateReference,
    DefineMetadata,
    DefineMethod,
    Iterate,
    ReadLocal,
    ReadName,
    ReturnObject,
    RunInitializers,
    SetName,
    TakeMethod,
    ToKey,
    WithSuper,
  ];
  assert_eq!(FUNCTIONS.len(), helpers.len());
  assert!(helpers.iter().all(|helper| FUNCTIONS.contains_key(helper.name())));
}
