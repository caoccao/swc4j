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

//! Lowers the decorators and the `accessor` members of the current decorators proposal, as TypeScript 5 does.
//!
//! The transform runs after type erasure, so that aliases, namespaces and exports only see ordinary classes. Everything
//! that a class evaluates stays in the class, where it has its order, its `this`, its private names, strict mode and the
//! name of the class without a value. The keys evaluate the decorators, or the first static block does if nobody can
//! notice:
//!
//! ```js
//! class C { @d m() {} [k()] = 1; @e() x = 2; }
//! // becomes
//! let C = (() => {
//!   let _decorators, _extra = [], _init_x = [], _extra_x = [];
//!   return class C {
//!     static {
//!       const _decorators1 = [void 0, e()];
//!       const _metadata = _createMetadata(this);
//!       _applyDecorators(this.prototype, "m", "method", _decorators, _metadata, _extra);
//!       _applyDecorators(this.prototype, "x", "field", _decorators1, _metadata, _extra_x, _init_x);
//!       _defineMetadata(this, _metadata);
//!     }
//!     m() {}
//!     [(_decorators = [void 0, d], k())] = (_runInitializers(this, _extra), 1);
//!     x = _runInitializers(this, _init_x, 2);
//!     #_init = _runInitializers(this, _extra_x);
//!   };
//! })();
//! ```
//!
//! The function gives each evaluation of the class its own variables. If the keys of the class wait or yield, the class
//! cannot be in another function. See `suspended`.
//!
//! The name of a class has no value until all decorators ran, and a decorator of a class can replace it. If the class
//! can notice that, the name becomes a constant after the class, and the static fields and blocks run after it:
//!
//! ```js
//! @d class C { static x = 1; static { f(C); } }
//! // becomes
//! let C = (() => {
//!   let _class, _static, _static1, _classDecorators = [void 0, d], _classExtra = [];
//!   ({ "C": class {
//!     static {
//!       const _metadata = _createMetadata(this);
//!       _class = _applyDecorators(this, "C", "class", _classDecorators, _metadata, _classExtra);
//!       _defineMetadata(_class, _metadata);
//!       _static = class extends _returnObject { x = 1; };
//!       _static1 = this.#_static;
//!     }
//!     static #_static() { { f(C); } }
//!   } })["C"];
//!   const C = _class;
//!   new _static(C);
//!   _call(_static1, C);
//!   _runInitializers(C, _classExtra);
//!   return C;
//! })();
//! ```

mod class;
mod constructor;
mod expressions;
mod function;
mod helpers;
mod legacy;
mod legacy_scopes;
mod loops;
mod members;
mod receivers;
mod scan;
mod statics;
mod super_properties;
mod suspended;
mod transform;

pub(super) use function::use_strict;
pub(super) use helpers::{Helper, UsedHelpers};
pub(super) use legacy_scopes::legacy_class_decorators;
pub(super) use loops::move_head_with;
pub(super) use scan::is_lowered;
pub(super) use transform::{Settings, transform};
