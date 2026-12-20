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

//! The swc crates that swc4j uses directly.

pub use swc_atoms as atoms;
pub use swc_common as common;
pub use swc_ecma_ast as ast;
pub use swc_ecma_codegen as codegen;
pub use swc_ecma_visit as visit;
pub mod parser {
  pub use swc_ecma_parser::error;
  pub use swc_ecma_parser::unstable::{Token, TokenValue};
}
