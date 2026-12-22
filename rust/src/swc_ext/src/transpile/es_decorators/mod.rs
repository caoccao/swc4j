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

//! Lowers the decorators and the `accessor` members of the current decorators proposal, as TypeScript 5 does.
//!
//! The transform runs after type erasure, so that aliases, namespaces and exports only see ordinary classes. Everything
//! that a class evaluates stays in the class, where it has its order, its `this`, its private names and the name of the
//! class without a value. The keys evaluate the decorators, or the first static block does if nobody can notice:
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
//! The function gives each evaluation of the class its own variables. A decorator of a class can replace it, so the
//! static fields and blocks of such a class become a method that runs for the final class, and the name of the class is a
//! constant with that value.

mod class;
mod expressions;
mod finish;
mod helpers;
mod members;
mod scan;
mod transform;

pub(super) use transform::transform;
