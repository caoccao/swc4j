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

//! The layer between swc4j and swc: parsing with optional token capture,
//! scope analysis, transpiling, code generation, and error messages.
//!
//! It is written for swc4j and depends only on the swc crates that swc4j uses.

// Panics must not be caught. See `clippy.toml`.
#![deny(clippy::disallowed_methods)]

mod comments;
mod decorators;
mod diagnostics;
mod emit;
mod emit_comments;
mod emit_literals;
mod inference;
mod joined_awaits;
mod local_declarations;
mod media_type;
mod namespace_uses;
mod parse;
mod possible_enums;
mod single_visits;
mod skipped_lines;
pub mod swc;
mod symbols;
mod tokens;
mod transpile;
mod type_only;

pub use comments::ParsedComments;
pub use diagnostics::{DiagnosticKind, ParseDiagnostic, ParseDiagnosticsError};
pub use emit::{EmitOptions, EmittedSourceText, SourceMapOption, SourceMapSettings, source_map_for};
pub use media_type::MediaType;
pub use parse::{ModuleSpecifier, ParseMode, ParseParams, ParsedSource, ProgramRef, parse};
pub use tokens::TokenAndSpan;
pub use transpile::{
  DecoratorsTranspileOption, ImportsNotUsedAsValues, JsxAutomaticOptions, JsxClassicOptions, JsxPrecompileOptions,
  JsxRuntime, ModuleKind, TranspileOptions,
};
