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

mod block_functions;
mod cjs;
mod constant_helpers;
mod early_aliases;
mod enum_constants;
mod enums;
mod es_decorators;
mod jsx;
mod jsx_precompile;
mod key_annotations;
mod legacy_decorators;
mod local_names;
mod names;
mod namespace_members;
mod namespaces;
mod optional_chains;
mod options;
mod output_syntax;
mod possible_aliases;
mod static_awaits;
mod texts;
mod top_level_await;
mod transpiler;
mod var_decl_imports;

pub use options::*;
pub(crate) use top_level_await::{NestedAwaitNames, has_invalid_code, has_top_level_await_name};
