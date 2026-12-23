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

//! The types that TypeScript's ECMAScript library declares for ES2022, as far as their names tell something about them.

use swc_atoms::Atom;

use super::library::{global, is_function_member, is_object_member};
use super::metadata::RuntimeType;
use super::types::Type;

/// An object of the library with the arguments of its type, e.g. `Promise<number>`. Its members are not known.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct LibraryType {
  pub args: Vec<Option<Type>>,
  pub name: Atom,
}

impl LibraryType {
  /// The type with a name of the library, unless something else describes it.
  pub fn new(name: &Atom, args: &[Option<Type>]) -> Option<Self> {
    let is_known = CALLABLE_TYPES.contains(&&**name) || INTERFACES.contains(&&**name);
    is_known.then(|| Self {
      args: args.to_vec(),
      name: name.clone(),
    })
  }

  /// Whether both are the same type. Two arguments that are not known can be different.
  pub fn is_same(&self, other: &Self) -> bool {
    let mut args = self.args.iter().zip(&other.args);
    self.name == other.name
      && self.args.len() == other.args.len()
      && args.all(|(arg, other)| {
        arg
          .as_ref()
          .zip(other.as_ref())
          .is_some_and(|(arg, other)| arg.is_same(other))
      })
  }

  pub fn is_callable(&self) -> bool {
    CALLABLE_TYPES.contains(&&*self.name)
  }

  /// Whether a primitive value has the members of the type, if that is known.
  pub fn accepts(&self, primitive: &Type) -> Option<bool> {
    let base = primitive.base();
    let wrapper = match &base {
      Type::BigInt => "BigInt",
      Type::Number => "Number",
      Type::String => "String",
      Type::Symbol => "Symbol",
      ty if ty.is_same(&Type::boolean()) => "Boolean",
      _ => return None,
    };
    match &*self.name {
      "ImportMeta" | "Object" => Some(true),
      // A string has the members of these.
      "ArrayLike" | "Iterable" => None,
      // All properties of these are optional.
      "BigIntToLocaleStringOptions"
      | "ErrorOptions"
      | "ImportCallOptions"
      | "PropertyDescriptor"
      | "ProxyHandler"
      | "ThisType"
      | "TypedPropertyDescriptor" => None,
      name => Some(name == wrapper),
    }
  }
}

/// The interfaces that nothing can call.
const INTERFACES: &[&str] = &[
  "AggregateError",
  "ArrayBuffer",
  "ArrayBufferConstructor",
  "ArrayBufferView",
  "ArrayIterator",
  "ArrayLike",
  "AsyncGenerator",
  "AsyncIterable",
  "AsyncIterableIterator",
  "AsyncIterator",
  "AsyncIteratorObject",
  "Atomics",
  "BigInt",
  "BigInt64Array",
  "BigInt64ArrayConstructor",
  "BigIntToLocaleStringOptions",
  "BigUint64Array",
  "BigUint64ArrayConstructor",
  "Boolean",
  "CallableFunction",
  "ConcatArray",
  "DataView",
  "DataViewConstructor",
  "Date",
  "Error",
  "ErrorOptions",
  "EvalError",
  "FinalizationRegistry",
  "FinalizationRegistryConstructor",
  "Float32Array",
  "Float32ArrayConstructor",
  "Float64Array",
  "Float64ArrayConstructor",
  "Function",
  "Generator",
  "IArguments",
  "ImportCallOptions",
  "ImportMeta",
  "Int16Array",
  "Int16ArrayConstructor",
  "Int32Array",
  "Int32ArrayConstructor",
  "Int8Array",
  "Int8ArrayConstructor",
  "Iterable",
  "IterableIterator",
  "Iterator",
  "IteratorObject",
  "IteratorReturnResult",
  "IteratorYieldResult",
  "JSON",
  "MapIterator",
  "Math",
  "NewableFunction",
  "Number",
  "Object",
  "Promise",
  "PromiseConstructor",
  "PromiseFulfilledResult",
  "PromiseLike",
  "PromiseRejectedResult",
  "PropertyDescriptor",
  "PropertyDescriptorMap",
  "ProxyConstructor",
  "ProxyHandler",
  "RangeError",
  "ReferenceError",
  "RegExp",
  "RegExpStringIterator",
  "SetIterator",
  "SharedArrayBuffer",
  "SharedArrayBufferConstructor",
  "String",
  "StringIterator",
  "Symbol",
  "SyntaxError",
  "ThisType",
  "TypeError",
  "TypedPropertyDescriptor",
  "URIError",
  "Uint16Array",
  "Uint16ArrayConstructor",
  "Uint32Array",
  "Uint32ArrayConstructor",
  "Uint8Array",
  "Uint8ArrayConstructor",
  "Uint8ClampedArray",
  "Uint8ClampedArrayConstructor",
  "WeakMap",
  "WeakMapConstructor",
  "WeakRef",
  "WeakRefConstructor",
  "WeakSet",
  "WeakSetConstructor",
];

/// The types that something can call.
const CALLABLE_TYPES: &[&str] = &[
  "AggregateErrorConstructor",
  "ArrayConstructor",
  "AsyncGeneratorFunction",
  "AsyncGeneratorFunctionConstructor",
  "BigIntConstructor",
  "BooleanConstructor",
  "ClassDecorator",
  "DateConstructor",
  "ErrorConstructor",
  "EvalErrorConstructor",
  "FunctionConstructor",
  "GeneratorFunction",
  "GeneratorFunctionConstructor",
  "MethodDecorator",
  "NumberConstructor",
  "ObjectConstructor",
  "ParameterDecorator",
  "PropertyDecorator",
  "RangeErrorConstructor",
  "ReferenceErrorConstructor",
  "RegExpConstructor",
  "StringConstructor",
  "SuppressedErrorConstructor",
  "SymbolConstructor",
  "SyntaxErrorConstructor",
  "TypeErrorConstructor",
  "URIErrorConstructor",
];

/// Whether the library declares a type with `type`, and not as an interface.
pub(crate) fn is_library_alias(name: &str) -> bool {
  matches!(
    name,
    "ArrayBufferLike"
      | "Awaited"
      | "BuiltinIteratorReturn"
      | "Capitalize"
      | "ClassDecorator"
      | "ClassMemberDecoratorContext"
      | "ConstructorParameters"
      | "DecoratorContext"
      | "DecoratorMetadata"
      | "DecoratorMetadataObject"
      | "Exclude"
      | "Extract"
      | "FlatArray"
      | "InstanceType"
      | "IteratorResult"
      | "Lowercase"
      | "MethodDecorator"
      | "NoInfer"
      | "NonNullable"
      | "Omit"
      | "OmitThisParameter"
      | "ParameterDecorator"
      | "Parameters"
      | "Partial"
      | "Pick"
      | "PromiseConstructorLike"
      | "PromiseSettledResult"
      | "PropertyDecorator"
      | "PropertyKey"
      | "Readonly"
      | "Record"
      | "Required"
      | "ReturnType"
      | "ThisParameterType"
      | "Uncapitalize"
      | "Uppercase"
      | "WeakKey"
  )
}

/// The functions of the global objects.
const FUNCTIONS: &[(&str, &[&str])] = &[
  ("Array", &["from", "isArray", "of"]),
  ("BigInt", &["asIntN", "asUintN"]),
  ("Date", &["UTC", "now", "parse"]),
  ("JSON", &["parse", "stringify"]),
  (
    "Math",
    &[
      "abs", "acos", "acosh", "asin", "asinh", "atan", "atan2", "atanh", "cbrt", "ceil", "clz32", "cos", "cosh", "exp",
      "expm1", "floor", "fround", "hypot", "imul", "log", "log10", "log1p", "log2", "max", "min", "pow", "random",
      "round", "sign", "sin", "sinh", "sqrt", "tan", "tanh", "trunc",
    ],
  ),
  (
    "Number",
    &[
      "isFinite",
      "isInteger",
      "isNaN",
      "isSafeInteger",
      "parseFloat",
      "parseInt",
    ],
  ),
  (
    "Object",
    &[
      "assign",
      "create",
      "defineProperties",
      "defineProperty",
      "entries",
      "freeze",
      "fromEntries",
      "getOwnPropertyDescriptor",
      "getOwnPropertyDescriptors",
      "getOwnPropertyNames",
      "getOwnPropertySymbols",
      "getPrototypeOf",
      "hasOwn",
      "is",
      "isExtensible",
      "isFrozen",
      "isSealed",
      "keys",
      "preventExtensions",
      "seal",
      "setPrototypeOf",
      "values",
    ],
  ),
  (
    "Reflect",
    &[
      "apply",
      "construct",
      "defineProperty",
      "deleteProperty",
      "get",
      "getOwnPropertyDescriptor",
      "getPrototypeOf",
      "has",
      "isExtensible",
      "ownKeys",
      "preventExtensions",
      "set",
      "setPrototypeOf",
    ],
  ),
  ("String", &["fromCharCode", "fromCodePoint", "raw"]),
  ("Symbol", &["for", "keyFor"]),
];

/// The numbers of `Math` and `Number`.
const NUMBERS: &[&str] = &[
  "E",
  "EPSILON",
  "LN10",
  "LN2",
  "LOG10E",
  "LOG2E",
  "MAX_SAFE_INTEGER",
  "MAX_VALUE",
  "MIN_SAFE_INTEGER",
  "MIN_VALUE",
  "NEGATIVE_INFINITY",
  "NaN",
  "PI",
  "POSITIVE_INFINITY",
  "SQRT1_2",
  "SQRT2",
];

/// What the library declares for a member of a global object or function.
pub(super) enum GlobalMember {
  Function,
  Number,
  /// A member that all functions or all objects have.
  Inherited,
  Prototype,
  Unknown,
}

impl GlobalMember {
  pub fn new(object: &str, name: &str) -> Self {
    let functions = FUNCTIONS.iter().find(|(known, _)| *known == object);
    if functions.is_some_and(|(_, names)| names.contains(&name)) {
      Self::Function
    } else if matches!(object, "Math" | "Number") && NUMBERS.contains(&name) {
      Self::Number
    } else if name == "prototype" && is_global_function(object) {
      Self::Prototype
    } else if is_object_member(name) || is_global_function(object) && is_function_member(name) {
      Self::Inherited
    } else {
      Self::Unknown
    }
  }
}

/// Whether a global object or one of its members is a function or a constructor.
fn is_global_function(name: &str) -> bool {
  !matches!(name, "JSON" | "Math" | "Reflect" | "globalThis")
}

/// Whether a global function is no constructor, e.g. `Date.now` or `isNaN`.
pub(super) fn is_plain_function(name: &str) -> bool {
  is_global_function(name) && (name.contains('.') || name.starts_with(|first: char| first.is_ascii_lowercase()))
}

/// Whether a program can call a global object without `new`.
pub(super) fn is_callable_global(name: &str) -> bool {
  is_global_function(name) && !matches!(name, "Map" | "Set")
}

/// Whether a program can call a global object with `new`.
pub(super) fn is_global_constructor(name: &str) -> bool {
  matches!(
    name,
    "Array" | "Boolean" | "Date" | "Map" | "Number" | "Object" | "Set" | "String"
  )
}

/// The object whose type has a name such as `DateConstructor`.
pub(super) fn constructor_type(name: &str) -> Option<Type> {
  let name = name.strip_suffix("Constructor")?;
  global(name).filter(|ty| matches!(ty, Type::Global(name) if is_global_function(name)))
}

/// The constructor of a type of the library that has a name of its own only as a type.
pub(crate) fn library_type(name: &str) -> Option<RuntimeType> {
  match name {
    "Array" | "ReadonlyArray" => Some(RuntimeType::Array),
    // The result of these conditional types is `any` or a type parameter, which can be anything.
    "BuiltinIteratorReturn" | "InstanceType" | "ReturnType" => Some(RuntimeType::Void),
    name => CALLABLE_TYPES.contains(&name).then_some(RuntimeType::Function),
  }
}
