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

//! The layer between swc4j and swc: parsing with optional token capture,
//! scope analysis, transpiling, code generation, and error messages.
//!
//! It is written for swc4j and depends only on the swc crates that swc4j uses.

// Panics must not be caught. See `clippy.toml`.
#![deny(clippy::disallowed_methods)]

mod comments;
mod diagnostics;
mod emit;
mod media_type;
mod parse;
mod tokens;
mod transpile;

pub use comments::ParsedComments;
pub use diagnostics::{ParseDiagnostic, ParseDiagnosticsError};
pub use emit::{EmitOptions, EmittedSourceText, SourceMapOption, SourceMapSettings};
pub use media_type::MediaType;
pub use parse::{ParseMode, ParseParams, ParsedSource, ProgramRef, parse};
pub use tokens::TokenAndSpan;
pub use transpile::{
  DecoratorsTranspileOption, ImportsNotUsedAsValues, JsxAutomaticOptions, JsxClassicOptions, JsxPrecompileOptions,
  JsxRuntime, ModuleKind, TranspileOptions,
};

/// The specifier of a source file, such as `file:///main.ts`.
pub type ModuleSpecifier = url::Url;

/// The swc crates that swc4j uses directly.
pub mod swc {
  pub use swc_atoms as atoms;
  pub use swc_common as common;
  pub use swc_ecma_ast as ast;
  pub use swc_ecma_codegen as codegen;
  pub mod parser {
    pub use swc_ecma_parser::error;
    pub use swc_ecma_parser::unstable::{Token, TokenValue};
  }
}
