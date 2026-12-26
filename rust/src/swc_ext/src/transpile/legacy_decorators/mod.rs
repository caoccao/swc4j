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

//! Lowers the decorators of TypeScript's option `experimentalDecorators`, as TypeScript does.
//!
//! The metadata needs the types, but the calls belong after the class, whose place is only known after type erasure. So
//! `collect` makes the calls first, and keeps them as decorators of the class. The transform of the classes places them:
//!
//! ```ts
//! @d class C { @d x = 1; @d static [k()](@p a: string) { return new C(); } }
//! // becomes
//! @_ts_decorate([d, _ts_metadata("design:type", Object)], this.prototype, "x", void 0)
//! @_ts_decorate([d, _ts_param(0, p), ...], this, _key, null)
//! @_ts_decorate([d], this)
//! class C { x = 1; static [k()](a: string) { return new C(); } }
//! // and then
//! let _key, _C;
//! class C {
//!   static { _C = this; }
//!   x = 1;
//!   static [_key = k()](a) { return new _C(); }
//! }
//! _ts_decorate([d, _ts_metadata("design:type", Object)], C.prototype, "x", void 0);
//! _ts_decorate([d, _ts_param(0, p), ...], C, _key, null);
//! C = _C = _ts_decorate([d], C);
//! ```

mod collect;
mod metadata;
mod scopes;

pub(super) use collect::collect;
