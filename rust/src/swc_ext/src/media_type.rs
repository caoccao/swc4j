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

use swc_ecma_parser::{EsSyntax, Syntax, TsSyntax};

/// The kind of a source file. The order matches `Swc4jMediaType` in Java.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaType {
  JavaScript,
  Jsx,
  Mjs,
  Cjs,
  TypeScript,
  Mts,
  Cts,
  Dts,
  Dmts,
  Dcts,
  Tsx,
  Css,
  Json,
  Jsonc,
  Json5,
  Html,
  Markdown,
  Sql,
  Wasm,
  SourceMap,
  #[default]
  Unknown,
}

impl MediaType {
  /// Whether the file has TypeScript types, or is data that has a type.
  pub fn is_typed(&self) -> bool {
    matches!(
      self,
      MediaType::TypeScript
        | MediaType::Mts
        | MediaType::Cts
        | MediaType::Dts
        | MediaType::Dmts
        | MediaType::Dcts
        | MediaType::Tsx
        | MediaType::Json
        | MediaType::Jsonc
        | MediaType::Json5
        | MediaType::Wasm
    )
  }

  /// Whether the file is a TypeScript declaration file, such as `.d.ts`.
  pub fn is_declaration(&self) -> bool {
    matches!(self, MediaType::Dts | MediaType::Dmts | MediaType::Dcts)
  }

  /// Whether the file may contain JSX.
  pub fn is_jsx(&self) -> bool {
    matches!(self, MediaType::Jsx | MediaType::Tsx)
  }

  /// The syntax that swc parses the file with. Every kind that is not
  /// TypeScript is parsed as JavaScript.
  pub(crate) fn syntax(&self) -> Syntax {
    match self {
      MediaType::TypeScript
      | MediaType::Mts
      | MediaType::Cts
      | MediaType::Dts
      | MediaType::Dmts
      | MediaType::Dcts
      | MediaType::Tsx => Syntax::Typescript(TsSyntax {
        decorators: true,
        disallow_ambiguous_jsx_like: matches!(self, MediaType::Mts | MediaType::Cts),
        dts: matches!(self, MediaType::Dts | MediaType::Dmts | MediaType::Dcts),
        no_early_errors: false,
        tsx: *self == MediaType::Tsx,
      }),
      _ => Syntax::Es(EsSyntax {
        allow_return_outside_function: true,
        allow_super_outside_method: true,
        auto_accessors: true,
        decorators: true,
        decorators_before_export: true,
        explicit_resource_management: true,
        export_default_from: true,
        fn_bind: false,
        import_attributes: true,
        jsx: *self == MediaType::Jsx,
      }),
    }
  }
}
