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

//! Finds the type argument of a call such as `f([() => 1])` in the order in which TypeScript does it.
//!
//! TypeScript reads the result of a function as late as possible, and then only once. What the place of the function says at
//! that moment decides whether `() => 1` stays as it is or becomes `() => number`:
//!
//! * While TypeScript makes the type of the argument, the place is the type of the parameter with its type parameters.
//! * While it matches this type with the parameter, there is no place. So the literal type is lost.
//! * After the call has its type arguments, the place has them, too. This keeps the literal type.
//!
//! So this follows all steps of TypeScript, but only for literals, functions with a single result, calls such as `(() => [1])()`,
//! and variables with a simple type, and for the types that matter here. For all other ones, it has no result, and the rules
//! of the other modules apply.

mod arguments;
mod literals;
mod matching;
mod nodes;
mod relations;

pub(super) use arguments::{ReplayArgument, ReplayCall, ReplayPlace, returns_part, without_const_assertion};
