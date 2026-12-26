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

//! What the types of the ECMAScript library have, as far as TypeScript declares them for ES2022.
//!
//! A line without an indentation starts one or several interfaces, with their type parameters and their bases. The lines
//! after it group the members with the same type: first their names, and then the type. A line without a name is a
//! signature, and `Self` is the name of the interface without `Constructor`. A name such as `@iterator` stands for the
//! symbol. `type` declares an alias. A type parameter with `in` only belongs to the parameters of methods, so TypeScript
//! compares its arguments in either direction, and one with `in out` in both of them. `ThisType` has no type parameter
//! here, because nothing uses it, so its argument has no effect.
//!
//! `~` is in front of the names that later versions of the library add. They might exist. `+` is in front of an overload that
//! another declaration of the same interface adds. TypeScript tries it before the other ones.
//!
//! Qualified declarations are scoped to their namespace. In particular, the constructors of Intl are not globals.

pub(super) const LIBRARY: &str = r#"
type ArrayBufferLike = ArrayBuffer | SharedArrayBuffer
type BuiltinIteratorReturn = undefined
type ClassDecorator = <F extends Function>(a: F) => void | F
type ClassMemberDecoratorContext = ClassMethodDecoratorContext | ClassGetterDecoratorContext | ClassSetterDecoratorContext | ClassFieldDecoratorContext | ClassAccessorDecoratorContext
type DecoratorContext = ClassDecoratorContext | ClassMemberDecoratorContext
type DecoratorMetadata = DecoratorMetadataObject | undefined
type DecoratorMetadataObject = Record<PropertyKey, unknown> & object
type IteratorResult<T, R = any> = IteratorYieldResult<T> | IteratorReturnResult<R>
type MethodDecorator = <T>(a: Object, b: string | symbol, c: TypedPropertyDescriptor<T>) => void | TypedPropertyDescriptor<T>
type OmitThisParameter<F> = unknown extends ThisParameterType<F> ? F : F extends (...a: infer A) => infer R ? (...a: A) => R : F
type ParameterDecorator = (a: Object, b: string | symbol | undefined, c: number) => void
type PromiseConstructorLike = new <T>(a: (a: (a: T | PromiseLike<T>) => void, b: (a?: any) => void) => void) => PromiseLike<T>
type PromiseSettledResult<T> = PromiseFulfilledResult<T> | PromiseRejectedResult
type PropertyDecorator = (a: Object, b: string | symbol) => void
type ThisParameterType<F> = F extends (this: infer A, ...b: never) => any ? A : unknown
type WeakKey = object

globalThis
  Infinity NaN: number
  decodeURI decodeURIComponent encodeURI escape unescape(a: string): string
  encodeURIComponent(a: string | number | boolean): string
  eval(a: string): any
  isFinite isNaN(a: number): boolean
  parseFloat(a: string): number
  parseInt(a: string, b?: number): number

Object
  constructor: Function
  hasOwnProperty propertyIsEnumerable(a: PropertyKey): boolean
  isPrototypeOf(a: Object): boolean
  toLocaleString toString(): string
  valueOf(): Object

ObjectConstructor
  ~ groupBy
  (): any
  (a: any): any
  new (a?: any): Object
  assign<T extends {}, U>(a: T, b: U): T & U
  assign<T extends {}, U, V>(a: T, b: U, c: V): T & U & V
  assign<T extends {}, U, V, W>(a: T, b: U, c: V, d: W): T & U & V & W
  assign(a: object, ...b: any[]): any
  create(a: object | null): any
  create(a: object | null, b: PropertyDescriptorMap & ThisType<any>): any
  defineProperties<T>(a: T, b: PropertyDescriptorMap & ThisType<any>): T
  defineProperty<T>(a: T, b: PropertyKey, c: PropertyDescriptor & ThisType<any>): T
  entries<T>(a: { [k: string]: T } | ArrayLike<T>): [string, T][]
  entries(a: {}): [string, any][]
  freeze<T extends Function>(a: T): T
  freeze<T extends { [k: string]: U | null | undefined | object }, U extends string | bigint | number | boolean | symbol>(a: T): Readonly<T>
  freeze<T>(a: T): Readonly<T>
  fromEntries<T = any>(a: Iterable<readonly [PropertyKey, T]>): { [k: string]: T }
  fromEntries(a: Iterable<readonly any[]>): any
  getOwnPropertyDescriptor(a: any, b: PropertyKey): PropertyDescriptor | undefined
  getOwnPropertyDescriptors<T>(a: T): { [P in keyof T]: TypedPropertyDescriptor<T[P]> } & { [k: string]: PropertyDescriptor }
  getOwnPropertyNames(a: any): string[]
  getOwnPropertySymbols(a: any): symbol[]
  getPrototypeOf(a: any): any
  hasOwn(a: object, b: PropertyKey): boolean
  is(a: any, b: any): boolean
  isExtensible isFrozen isSealed(a: any): boolean
  keys(a: object): string[]
  keys(a: {}): string[]
  preventExtensions seal<T>(a: T): T
  prototype: Object
  setPrototypeOf(a: any, b: object | null): any
  values<T>(a: { [k: string]: T } | ArrayLike<T>): T[]
  values(a: {}): any[]

Function
  ~ @metadata
  apply(this: Function, a: any, b?: any): any
  arguments prototype: any
  bind call(this: Function, a: any, ...b: any[]): any
  caller: Function
  length: number
  name: string
  toString(): string
  @hasInstance(a: any): boolean

CallableFunction : Function
  apply<T, R>(this: (this: T) => R, a: T): R
  apply<T, A extends any[], R>(this: (this: T, ...a: A) => R, a: T, b: A): R
  call<T, A extends any[], R>(this: (this: T, ...a: A) => R, a: T, ...b: A): R
  bind<T>(this: T, a: ThisParameterType<T>): OmitThisParameter<T>
  bind<T, A extends any[], B extends any[], R>(this: (this: T, ...a: [...A, ...B]) => R, a: T, ...b: A): (...a: B) => R

NewableFunction : Function
  apply<T>(this: new () => T, a: T): void
  apply<T, A extends any[]>(this: new (...a: A) => T, a: T, b: A): void
  call<T, A extends any[]>(this: new (...a: A) => T, a: T, ...b: A): void
  bind<T>(this: T, a: any): T
  bind<A extends any[], B extends any[], R>(this: new (...a: [...A, ...B]) => R, a: any, ...b: A): new (...a: B) => R

FunctionConstructor
  (...a: string[]): Function
  new (...a: string[]): Function
  prototype: Function

AsyncGeneratorFunction
  (...a: any[]): AsyncGenerator
  new (...a: any[]): AsyncGenerator
  length: number
  name: string
  prototype: AsyncGenerator

GeneratorFunction
  (...a: any[]): Generator
  new (...a: any[]): Generator
  length: number
  name: string
  prototype: Generator
  @toStringTag: string

AsyncGeneratorFunctionConstructor GeneratorFunctionConstructor
  (...a: string[]): Self
  new (...a: string[]): Self
  length: number
  name: string
  prototype: Self

Boolean
  valueOf(): boolean

BooleanConstructor
  new (a?: any): Boolean
  <T>(a?: T): boolean
  prototype: Boolean

Number
  toExponential toFixed toPrecision toString(a?: number): string
  toLocaleString(a?: string | string[], b?: Intl.NumberFormatOptions): string
  toLocaleString(a?: Intl.LocalesArgument, b?: Intl.NumberFormatOptions): string
  valueOf(): number

NumberConstructor
  (a?: any): number
  new (a?: any): Number
  EPSILON MAX_SAFE_INTEGER MAX_VALUE MIN_SAFE_INTEGER MIN_VALUE NEGATIVE_INFINITY NaN POSITIVE_INFINITY: number
  isFinite isInteger isNaN isSafeInteger(a: unknown): boolean
  parseFloat(a: string): number
  parseInt(a: string, b?: number): number
  prototype: Number

BigInt
  toLocaleString(a?: Intl.LocalesArgument, b?: BigIntToLocaleStringOptions): string
  toString(a?: number): string
  valueOf(): bigint
  @toStringTag: "BigInt"

BigIntConstructor
  (a: bigint | boolean | number | string): bigint
  asIntN asUintN(a: number, b: bigint): bigint
  prototype: BigInt

BigIntToLocaleStringOptions
  compactDisplay currency currencyDisplay localeMatcher notation numberingSystem style unit unitDisplay?: string
  maximumFractionDigits minimumFractionDigits?: 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20
  maximumSignificantDigits minimumIntegerDigits minimumSignificantDigits?: 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20 | 21
  useGrouping?: boolean

Symbol
  description: string | undefined
  toString(): string
  valueOf(): symbol
  @toPrimitive(a: string): symbol
  @toStringTag: string

SymbolConstructor
  ~ asyncDispose dispose metadata
  (a?: string | number): symbol
  for(a: string): symbol
  keyFor(a: symbol): string | undefined
  prototype: Symbol
  asyncIterator: typeof Symbol.asyncIterator
  hasInstance: typeof Symbol.hasInstance
  isConcatSpreadable: typeof Symbol.isConcatSpreadable
  iterator: typeof Symbol.iterator
  match: typeof Symbol.match
  matchAll: typeof Symbol.matchAll
  replace: typeof Symbol.replace
  search: typeof Symbol.search
  species: typeof Symbol.species
  split: typeof Symbol.split
  toPrimitive: typeof Symbol.toPrimitive
  toStringTag: typeof Symbol.toStringTag
  unscopables: typeof Symbol.unscopables

String
  ~ isWellFormed toWellFormed
  [n: number]: string
  anchor fontcolor link(a: string): string
  at(a: number): string | undefined
  big blink bold fixed italics small strike sub sup toLowerCase toString toUpperCase trim trimEnd trimLeft trimRight trimStart valueOf(): string
  charAt repeat(a: number): string
  charCodeAt(a: number): number
  codePointAt(a: number): number | undefined
  concat(...a: string[]): string
  endsWith includes startsWith(a: string, b?: number): boolean
  fontsize(a: number): string
  fontsize(a: string): string
  indexOf lastIndexOf(a: string, b?: number): number
  length: number
  localeCompare(a: string): number
  localeCompare(a: string, b?: string | string[], c?: Intl.CollatorOptions): number
  localeCompare(a: string, b?: Intl.LocalesArgument, c?: Intl.CollatorOptions): number
  match(a: string | RegExp): RegExpMatchArray | null
  match(a: { "@match"(a: string): RegExpMatchArray | null }): RegExpMatchArray | null
  matchAll(a: RegExp): RegExpStringIterator<RegExpExecArray>
  normalize(a: "NFC" | "NFD" | "NFKC" | "NFKD"): string
  normalize(a?: string): string
  padEnd padStart(a: number, b?: string): string
  replace(a: string | RegExp, b: string): string
  replace(a: string | RegExp, b: (a: string, ...b: any[]) => string): string
  replace(a: { "@replace"(a: string, b: string): string }, b: string): string
  replace(a: { "@replace"(a: string, b: (a: string, ...b: any[]) => string): string }, b: (a: string, ...b: any[]) => string): string
  replaceAll(a: string | RegExp, b: string): string
  replaceAll(a: string | RegExp, b: (a: string, ...b: any[]) => string): string
  search(a: string | RegExp): number
  search(a: { "@search"(a: string): number }): number
  slice(a?: number, b?: number): string
  split(a: string | RegExp, b?: number): string[]
  split(a: { "@split"(a: string, b?: number): string[] }, b?: number): string[]
  substr substring(a: number, b?: number): string
  toLocaleLowerCase toLocaleUpperCase(a?: string | string[]): string
  toLocaleLowerCase toLocaleUpperCase(a?: Intl.LocalesArgument): string
  @iterator(): StringIterator<string>

StringConstructor
  (a?: any): string
  new (a?: any): String
  fromCharCode fromCodePoint(...a: number[]): string
  prototype: String
  raw(a: { raw: readonly string[] | ArrayLike<string> }, ...b: any[]): string

TemplateStringsArray : ReadonlyArray<string>
  raw: readonly string[]

ReadonlyArray<T>
  ~ findLast findLastIndex toReversed toSorted toSpliced with
  [n: number]: T
  at(a: number): T | undefined
  concat(...a: ConcatArray<T>[]): T[]
  concat(...a: (T | ConcatArray<T>)[]): T[]
  entries(): ArrayIterator<[number, T]>
  every<S extends T>(a: (a: T, b: number, c: readonly T[]) => a is S, b?: any): this is readonly S[]
  every(a: (a: T, b: number, c: readonly T[]) => unknown, b?: any): boolean
  filter<S extends T>(a: (a: T, b: number, c: readonly T[]) => a is S, b?: any): S[]
  filter(a: (a: T, b: number, c: readonly T[]) => unknown, b?: any): T[]
  find<S extends T>(a: (a: T, b: number, c: readonly T[]) => a is S, b?: any): S | undefined
  find(a: (a: T, b: number, c: readonly T[]) => unknown, b?: any): T | undefined
  findIndex(a: (a: T, b: number, c: readonly T[]) => unknown, b?: any): number
  flat<A, D extends number = 1>(this: A, a?: D): FlatArray<A, D>[]
  flatMap<U, W = undefined>(a: (this: W, a: T, b: number, c: T[]) => U | readonly U[], b?: W): U[]
  forEach(a: (a: T, b: number, c: readonly T[]) => void, b?: any): void
  includes(a: T, b?: number): boolean
  indexOf lastIndexOf(a: T, b?: number): number
  join(a?: string): string
  keys(): ArrayIterator<number>
  length: number
  map<U>(a: (a: T, b: number, c: readonly T[]) => U, b?: any): U[]
  reduce reduceRight(a: (a: T, b: T, c: number, d: readonly T[]) => T): T
  reduce reduceRight(a: (a: T, b: T, c: number, d: readonly T[]) => T, b: T): T
  reduce reduceRight<U>(a: (a: U, b: T, c: number, d: readonly T[]) => U, b: U): U
  slice(a?: number, b?: number): T[]
  some(a: (a: T, b: number, c: readonly T[]) => unknown, b?: any): boolean
  toLocaleString(): string
  toLocaleString(a: string | string[], b?: Intl.NumberFormatOptions & Intl.DateTimeFormatOptions): string
  toString(): string
  values @iterator(): ArrayIterator<T>
  @unscopables: { [K in keyof readonly any[]]?: boolean }

Array<T>
  ~ findLast findLastIndex toReversed toSorted toSpliced with
  [n: number]: T
  at(a: number): T | undefined
  concat(...a: ConcatArray<T>[]): T[]
  concat(...a: (T | ConcatArray<T>)[]): T[]
  copyWithin(a: number, b: number, c?: number): this
  entries(): ArrayIterator<[number, T]>
  every<S extends T>(a: (a: T, b: number, c: T[]) => a is S, b?: any): this is S[]
  every(a: (a: T, b: number, c: T[]) => unknown, b?: any): boolean
  fill(a: T, b?: number, c?: number): this
  filter<S extends T>(a: (a: T, b: number, c: T[]) => a is S, b?: any): S[]
  filter(a: (a: T, b: number, c: T[]) => unknown, b?: any): T[]
  find<S extends T>(a: (a: T, b: number, c: T[]) => a is S, b?: any): S | undefined
  find(a: (a: T, b: number, c: T[]) => unknown, b?: any): T | undefined
  findIndex(a: (a: T, b: number, c: T[]) => unknown, b?: any): number
  flat<A, D extends number = 1>(this: A, a?: D): FlatArray<A, D>[]
  flatMap<U, W = undefined>(a: (this: W, a: T, b: number, c: T[]) => U | readonly U[], b?: W): U[]
  forEach(a: (a: T, b: number, c: T[]) => void, b?: any): void
  includes(a: T, b?: number): boolean
  indexOf lastIndexOf(a: T, b?: number): number
  join(a?: string): string
  keys(): ArrayIterator<number>
  length: number
  map<U>(a: (a: T, b: number, c: T[]) => U, b?: any): U[]
  pop shift(): T | undefined
  push unshift(...a: T[]): number
  reduce reduceRight(a: (a: T, b: T, c: number, d: T[]) => T): T
  reduce reduceRight(a: (a: T, b: T, c: number, d: T[]) => T, b: T): T
  reduce reduceRight<U>(a: (a: U, b: T, c: number, d: T[]) => U, b: U): U
  reverse(): T[]
  slice(a?: number, b?: number): T[]
  some(a: (a: T, b: number, c: T[]) => unknown, b?: any): boolean
  sort(a?: (a: T, b: T) => number): this
  splice(a: number, b?: number): T[]
  splice(a: number, b: number, ...c: T[]): T[]
  toLocaleString(): string
  toLocaleString(a: string | string[], b?: Intl.NumberFormatOptions & Intl.DateTimeFormatOptions): string
  toString(): string
  values @iterator(): ArrayIterator<T>
  @unscopables: { [K in keyof any[]]?: boolean }

ArrayConstructor
  ~ fromAsync
  (a?: number): any[]
  <T>(a: number): T[]
  <T>(...a: T[]): T[]
  new (a?: number): any[]
  new <T>(a: number): T[]
  new <T>(...a: T[]): T[]
  from<T>(a: ArrayLike<T>): T[]
  from<T, U>(a: ArrayLike<T>, b: (a: T, b: number) => U, c?: any): U[]
  + from<T>(a: Iterable<T> | ArrayLike<T>): T[]
  + from<T, U>(a: Iterable<T> | ArrayLike<T>, b: (a: T, b: number) => U, c?: any): U[]
  isArray(a: any): a is any[]
  of<T>(...a: T[]): T[]
  prototype: any[]
  @species: ArrayConstructor

ArrayLike<T>
  [n: number]: T
  length: number

ConcatArray<T>
  [n: number]: T
  join(a?: string): string
  length: number
  slice(a?: number, b?: number): T[]

IArguments
  [n: number]: any
  callee: Function
  length: number
  @iterator(): ArrayIterator<any>

Map<K, V>
  clear(): void
  delete has(a: K): boolean
  entries @iterator(): MapIterator<[K, V]>
  forEach(a: (a: V, b: K, c: Map<K, V>) => void, b?: any): void
  get(a: K): V | undefined
  keys(): MapIterator<K>
  set(a: K, b: V): this
  size: number
  values(): MapIterator<V>
  @toStringTag: string

MapConstructor
  ~ groupBy
  new (): Map<any, any>
  new <K, V>(a?: readonly (readonly [K, V])[] | null): Map<K, V>
  new (): Map<any, any>
  new <K, V>(a?: Iterable<readonly [K, V]> | null): Map<K, V>
  prototype: Map<any, any>
  @species: MapConstructor

ReadonlyMap<K, V>
  entries @iterator(): MapIterator<[K, V]>
  forEach(a: (a: V, b: K, c: ReadonlyMap<K, V>) => void, b?: any): void
  get(a: K): V | undefined
  has(a: K): boolean
  keys(): MapIterator<K>
  size: number
  values(): MapIterator<V>

ReadonlySet<T>
  ~ difference intersection isDisjointFrom isSubsetOf isSupersetOf symmetricDifference union
  entries(): SetIterator<[T, T]>
  forEach(a: (a: T, b: T, c: ReadonlySet<T>) => void, b?: any): void
  has(a: T): boolean
  keys values @iterator(): SetIterator<T>
  size: number

Set<T>
  ~ difference intersection isDisjointFrom isSubsetOf isSupersetOf symmetricDifference union
  add(a: T): this
  clear(): void
  delete has(a: T): boolean
  entries(): SetIterator<[T, T]>
  forEach(a: (a: T, b: T, c: Set<T>) => void, b?: any): void
  keys values @iterator(): SetIterator<T>
  size: number
  @toStringTag: string

SetConstructor
  new <T = any>(a?: readonly T[] | null): Set<T>
  new <T>(a?: Iterable<T> | null): Set<T>
  prototype: Set<any>
  @species: SetConstructor

WeakMap<in K, V>
  delete has(a: K): boolean
  get(a: K): V | undefined
  set(a: K, b: V): this
  @toStringTag: string

WeakMapConstructor
  new <K extends WeakKey = WeakKey, V = any>(a?: readonly (readonly [K, V])[] | null): WeakMap<K, V>
  new <K extends WeakKey, V>(a: Iterable<readonly [K, V]>): WeakMap<K, V>
  prototype: WeakMap<WeakKey, any>

WeakRef<T>
  deref(): T | undefined
  @toStringTag: "WeakRef"

WeakRefConstructor
  new <T extends WeakKey>(a: T): WeakRef<T>
  prototype: WeakRef<any>

WeakSet<in T>
  add(a: T): this
  delete has(a: T): boolean
  @toStringTag: string

WeakSetConstructor
  new <T extends WeakKey = WeakKey>(a?: readonly T[] | null): WeakSet<T>
  new <T extends WeakKey = WeakKey>(a: Iterable<T>): WeakSet<T>
  prototype: WeakSet<WeakKey>

FinalizationRegistry<in T>
  register(a: WeakKey, b: T, c?: WeakKey): void
  unregister(a: WeakKey): boolean
  @toStringTag: "FinalizationRegistry"

FinalizationRegistryConstructor
  new <T>(a: (a: T) => void): FinalizationRegistry<T>
  prototype: FinalizationRegistry<any>

Iterable<T, R = any, in N = any>
  @iterator(): Iterator<T, R, N>

Iterator<T, R = any, in N = any>
  next(...a: [] | [N]): IteratorResult<T, R>
  return?(a?: R): IteratorResult<T, R>
  throw?(a?: any): IteratorResult<T, R>

IterableIterator<T, R = any, in N = any> : Iterator<T, R, N>
  @iterator(): IterableIterator<T, R, N>

IteratorObject<T, R = unknown, in N = unknown> : Iterator<T, R, N>
  ~ @dispose @toStringTag drop every filter find flatMap forEach map reduce some take toArray
  @iterator(): IteratorObject<T, R, N>

Generator<T = unknown, R = any, in N = any> : IteratorObject<T, R, N>
  next(...a: [] | [N]): IteratorResult<T, R>
  return(a: R): IteratorResult<T, R>
  throw(a: any): IteratorResult<T, R>
  @iterator(): Generator<T, R, N>

ArrayIterator MapIterator RegExpStringIterator SetIterator StringIterator<T> : IteratorObject<T, undefined, unknown>
  @iterator(): Self<T>

IteratorReturnResult<R>
  done: true
  value: R

IteratorYieldResult<T>
  done?: false
  value: T

AsyncIterable<T, R = any, in N = any>
  @asyncIterator(): AsyncIterator<T, R, N>

AsyncIterator<T, R = any, in N = any>
  next(...a: [] | [N]): Promise<IteratorResult<T, R>>
  return?(a?: R | PromiseLike<R>): Promise<IteratorResult<T, R>>
  throw?(a?: any): Promise<IteratorResult<T, R>>

AsyncIterableIterator<T, R = any, in N = any> : AsyncIterator<T, R, N>
  @asyncIterator(): AsyncIterableIterator<T, R, N>

AsyncIteratorObject<T, R = unknown, in N = unknown> : AsyncIterator<T, R, N>
  ~ @asyncDispose
  @asyncIterator(): AsyncIteratorObject<T, R, N>

AsyncGenerator<T = unknown, R = any, in N = any> : AsyncIteratorObject<T, R, N>
  next(...a: [] | [N]): Promise<IteratorResult<T, R>>
  return(a: R | PromiseLike<R>): Promise<IteratorResult<T, R>>
  throw(a: any): Promise<IteratorResult<T, R>>
  @asyncIterator(): AsyncGenerator<T, R, N>

Promise<T>
  catch<R = never>(a?: ((a: any) => R | PromiseLike<R>) | null): Promise<T | R>
  finally(a?: (() => void) | null): Promise<T>
  then<A = T, B = never>(a?: ((a: T) => A | PromiseLike<A>) | null, b?: ((a: any) => B | PromiseLike<B>) | null): Promise<A | B>
  @toStringTag: string

PromiseLike<T>
  then<A = T, B = never>(a?: ((a: T) => A | PromiseLike<A>) | null, b?: ((a: any) => B | PromiseLike<B>) | null): PromiseLike<A | B>

PromiseConstructor
  ~ try withResolvers
  new <T>(a: (a: (a: T | PromiseLike<T>) => void, b: (a?: any) => void) => void): Promise<T>
  all<T>(a: Iterable<T | PromiseLike<T>>): Promise<Awaited<T>[]>
  + all<T extends readonly unknown[] | []>(a: T): Promise<{ -readonly [P in keyof T]: Awaited<T[P]> }>
  allSettled<T extends readonly unknown[] | []>(a: T): Promise<{ -readonly [P in keyof T]: PromiseSettledResult<Awaited<T[P]>> }>
  allSettled<T>(a: Iterable<T | PromiseLike<T>>): Promise<PromiseSettledResult<Awaited<T>>[]>
  any<T extends readonly unknown[] | []>(a: T): Promise<Awaited<T[number]>>
  any race<T>(a: Iterable<T | PromiseLike<T>>): Promise<Awaited<T>>
  + race<T extends readonly unknown[] | []>(a: T): Promise<Awaited<T[number]>>
  prototype: Promise<any>
  reject<T = never>(a?: any): Promise<T>
  resolve(): Promise<void>
  resolve<T>(a: T): Promise<Awaited<T>>
  resolve<T>(a: T | PromiseLike<T>): Promise<Awaited<T>>
  @species: PromiseConstructor

PromiseFulfilledResult<T>
  status: "fulfilled"
  value: T

PromiseRejectedResult
  reason: any
  status: "rejected"

Error
  cause?: unknown
  message name: string
  stack?: string

ErrorOptions
  cause?: unknown

ErrorConstructor
  ~ isError
  (a?: string): Error
  (a?: string, b?: ErrorOptions): Error
  new (a?: string): Error
  new (a?: string, b?: ErrorOptions): Error
  prototype: Error

EvalError RangeError ReferenceError SyntaxError TypeError URIError : Error

EvalErrorConstructor RangeErrorConstructor ReferenceErrorConstructor SyntaxErrorConstructor TypeErrorConstructor URIErrorConstructor : ErrorConstructor
  (a?: string): Self
  (a?: string, b?: ErrorOptions): Self
  new (a?: string): Self
  new (a?: string, b?: ErrorOptions): Self
  prototype: Self

AggregateError : Error
  errors: any[]

AggregateErrorConstructor
  (a: Iterable<any>, b?: string): AggregateError
  (a: Iterable<any>, b?: string, c?: ErrorOptions): AggregateError
  new (a: Iterable<any>, b?: string): AggregateError
  new (a: Iterable<any>, b?: string, c?: ErrorOptions): AggregateError
  prototype: AggregateError

Date
  getDate getDay getFullYear getHours getMilliseconds getMinutes getMonth getSeconds getTime getTimezoneOffset getUTCDate getUTCDay getUTCFullYear getUTCHours getUTCMilliseconds getUTCMinutes getUTCMonth getUTCSeconds valueOf(): number
  setDate setMilliseconds setTime setUTCDate setUTCMilliseconds(a: number): number
  setFullYear setMinutes setUTCFullYear setUTCMinutes(a: number, b?: number, c?: number): number
  setHours setUTCHours(a: number, b?: number, c?: number, d?: number): number
  setMonth setSeconds setUTCMonth setUTCSeconds(a: number, b?: number): number
  toDateString toISOString toString toTimeString toUTCString(): string
  toJSON(a?: any): string
  toLocaleDateString toLocaleString toLocaleTimeString(): string
  toLocaleDateString toLocaleString toLocaleTimeString(a?: string | string[], b?: Intl.DateTimeFormatOptions): string
  toLocaleDateString toLocaleString toLocaleTimeString(a?: Intl.LocalesArgument, b?: Intl.DateTimeFormatOptions): string
  @toPrimitive(a: "default"): string
  @toPrimitive(a: "string"): string
  @toPrimitive(a: "number"): number
  @toPrimitive(a: string): string | number

DateConstructor
  (): string
  new (): Date
  new (a: number | string): Date
  new (a: number, b: number, c?: number, d?: number, e?: number, f?: number, g?: number): Date
  new (a: number | string | Date): Date
  UTC(a: number, b: number, c?: number, d?: number, e?: number, f?: number, g?: number): number
  UTC(a: number, b?: number, c?: number, d?: number, e?: number, f?: number, g?: number): number
  now(): number
  parse(a: string): number
  prototype: Date

RegExp
  ~ unicodeSets
  compile(a: string, b?: string): this
  dotAll global hasIndices ignoreCase multiline sticky unicode: boolean
  exec(a: string): RegExpExecArray | null
  flags source: string
  lastIndex: number
  test(a: string): boolean
  @match(a: string): RegExpMatchArray | null
  @matchAll(a: string): RegExpStringIterator<RegExpMatchArray>
  @replace(a: string, b: string): string
  @replace(a: string, b: (a: string, ...b: any[]) => string): string
  @search(a: string): number
  @split(a: string, b?: number): string[]

RegExpConstructor
  (a: RegExp | string): RegExp
  (a: string, b?: string): RegExp
  (a: RegExp | string, b?: string): RegExp
  new (a: RegExp | string): RegExp
  new (a: string, b?: string): RegExp
  new (a: RegExp | string, b?: string): RegExp
  $& $' $+ $1 $2 $3 $4 $5 $6 $7 $8 $9 $_ $` input lastMatch lastParen leftContext rightContext: string
  prototype: RegExp
  @species: RegExpConstructor

RegExpExecArray : Array<string>
  0 input: string
  groups?: { [k: string]: string }
  index: number
  indices?: RegExpIndicesArray

RegExpIndicesArray : Array<[number, number]>
  groups?: { [k: string]: [number, number] }

RegExpMatchArray : Array<string>
  0: string
  groups?: { [k: string]: string }
  index?: number
  indices?: RegExpIndicesArray
  input?: string

JSON
  parse(a: string, b?: (this: any, a: string, b: any) => any): any
  stringify(a: any, b?: (this: any, a: string, b: any) => any, c?: string | number): string
  stringify(a: any, b?: (number | string)[] | null, c?: string | number): string
  @toStringTag: string

Math
  ~ f16round
  E LN10 LN2 LOG10E LOG2E PI SQRT1_2 SQRT2: number
  abs acos acosh asin asinh atan atanh cbrt ceil clz32 cos cosh exp expm1 floor fround log log10 log1p log2 round sign sin sinh sqrt tan tanh trunc(a: number): number
  atan2 imul pow(a: number, b: number): number
  hypot max min(...a: number[]): number
  random(): number
  @toStringTag: string

Intl
  Collator: Intl.CollatorConstructor
  DateTimeFormat: Intl.DateTimeFormatConstructor
  DisplayNames: Intl.DisplayNamesConstructor
  ListFormat: Intl.ListFormatConstructor
  Locale: Intl.LocaleConstructor
  NumberFormat: Intl.NumberFormatConstructor
  PluralRules: Intl.PluralRulesConstructor
  RelativeTimeFormat: Intl.RelativeTimeFormatConstructor
  Segmenter: Intl.SegmenterConstructor
  getCanonicalLocales(locales?: string | readonly string[]): string[]
  supportedValuesOf(key: "calendar" | "collation" | "currency" | "numberingSystem" | "timeZone" | "unit"): string[]

type Intl.UnicodeBCP47LocaleIdentifier = string
type Intl.LocalesArgument = string | Intl.Locale | readonly (string | Intl.Locale)[] | undefined
type Intl.LDMLPluralRule = "zero" | "one" | "two" | "few" | "many" | "other"
type Intl.PluralRuleType = "cardinal" | "ordinal"
type Intl.RelativeTimeFormatUnitSingular = "year" | "quarter" | "month" | "week" | "day" | "hour" | "minute" | "second"
type Intl.RelativeTimeFormatUnit = Intl.RelativeTimeFormatUnitSingular | "years" | "quarters" | "months" | "weeks" | "days" | "hours" | "minutes" | "seconds"
Intl.NumberFormatPartTypeRegistry
  currency decimal exponentInteger exponentMinusSign exponentSeparator fraction group infinity integer literal minusSign nan percent percentSign plusSign unit compact unknown: never
type Intl.NumberFormatPartTypes = keyof Intl.NumberFormatPartTypeRegistry
Intl.DateTimeFormatPartTypesRegistry
  day dayPeriod era hour literal minute month second timeZoneName weekday year fractionalSecond: any
  unknown: never
type Intl.DateTimeFormatPartTypes = keyof Intl.DateTimeFormatPartTypesRegistry
type Intl.LocaleHourCycleKey = "h11" | "h12" | "h23" | "h24"
type Intl.LocaleCollationCaseFirst = "upper" | "lower" | "false"
type Intl.DisplayNamesFallback = "code" | "none"
type Intl.DisplayNamesType = "language" | "region" | "script" | "currency" | "calendar" | "dateTimeField"
type Intl.DisplayNamesLanguageDisplay = "dialect" | "standard"
type Intl.ListFormatType = "conjunction" | "disjunction" | "unit"
type Intl.ListFormatStyle = "long" | "short" | "narrow"
type Intl.RelativeTimeFormatStyle = "long" | "short" | "narrow"
type Intl.RelativeTimeFormatNumeric = "always" | "auto"
type Intl.ListFormatLocaleMatcher = "lookup" | "best fit"
type Intl.RelativeTimeFormatLocaleMatcher = "lookup" | "best fit"
Intl.NumberFormatOptionsCurrencyDisplayRegistry
  code symbol name narrowSymbol: never
type Intl.NumberFormatOptionsCurrencyDisplay = keyof Intl.NumberFormatOptionsCurrencyDisplayRegistry
Intl.NumberFormatOptionsStyleRegistry
  decimal percent currency unit: never
type Intl.NumberFormatOptionsStyle = keyof Intl.NumberFormatOptionsStyleRegistry
Intl.NumberFormatOptionsSignDisplayRegistry
  auto never always exceptZero: never
type Intl.NumberFormatOptionsSignDisplay = keyof Intl.NumberFormatOptionsSignDisplayRegistry
Intl.NumberFormatOptionsUseGroupingRegistry
type Intl.NumberFormatOptionsUseGrouping = {} extends Intl.NumberFormatOptionsUseGroupingRegistry ? boolean : keyof Intl.NumberFormatOptionsUseGroupingRegistry | "true" | "false" | boolean
type Intl.ResolvedNumberFormatOptionsUseGrouping = {} extends Intl.NumberFormatOptionsUseGroupingRegistry ? boolean : keyof Intl.NumberFormatOptionsUseGroupingRegistry | false

Intl.CollatorConstructor
  new (locales?: Intl.LocalesArgument, options?: Intl.CollatorOptions): Self
  (locales?: Intl.LocalesArgument, options?: Intl.CollatorOptions): Self
  supportedLocalesOf(locales: Intl.LocalesArgument, options?: Intl.CollatorOptions): string[]
Intl.DateTimeFormatConstructor
  new (locales?: Intl.LocalesArgument, options?: Intl.DateTimeFormatOptions): Self
  (locales?: Intl.LocalesArgument, options?: Intl.DateTimeFormatOptions): Self
  supportedLocalesOf(locales: Intl.LocalesArgument, options?: Intl.DateTimeFormatOptions): string[]
  prototype: Self
Intl.DisplayNamesConstructor
  new (locales: Intl.LocalesArgument, options: Intl.DisplayNamesOptions): Self
  supportedLocalesOf(locales?: Intl.LocalesArgument, options?: {localeMatcher?: Intl.ListFormatLocaleMatcher}): string[]
  prototype: Self
Intl.ListFormatConstructor
  new (locales?: Intl.LocalesArgument, options?: Intl.ListFormatOptions): Self
  supportedLocalesOf(locales: Intl.LocalesArgument, options?: {localeMatcher?: Intl.ListFormatLocaleMatcher}): string[]
  prototype: Self
Intl.LocaleConstructor
  new (tag: string | Intl.Locale, options?: Intl.LocaleOptions): Self
Intl.NumberFormatConstructor
  new (locales?: Intl.LocalesArgument, options?: Intl.NumberFormatOptions): Self
  (locales?: Intl.LocalesArgument, options?: Intl.NumberFormatOptions): Self
  supportedLocalesOf(locales: Intl.LocalesArgument, options?: Intl.NumberFormatOptions): string[]
  prototype: Self
Intl.PluralRulesConstructor
  new (locales?: Intl.LocalesArgument, options?: Intl.PluralRulesOptions): Self
  (locales?: Intl.LocalesArgument, options?: Intl.PluralRulesOptions): Self
  supportedLocalesOf(locales: Intl.LocalesArgument, options?: {localeMatcher?: Intl.ListFormatLocaleMatcher}): string[]
Intl.RelativeTimeFormatConstructor
  new (locales?: Intl.LocalesArgument, options?: Intl.RelativeTimeFormatOptions): Self
  supportedLocalesOf(locales?: Intl.LocalesArgument, options?: Intl.RelativeTimeFormatOptions): string[]
Intl.SegmenterConstructor
  new (locales?: Intl.LocalesArgument, options?: Intl.SegmenterOptions): Self
  supportedLocalesOf(locales: Intl.LocalesArgument, options?: {localeMatcher?: Intl.ListFormatLocaleMatcher}): string[]
  prototype: Self

Intl.CollatorOptions
  usage?: "sort" | "search"
  localeMatcher?: Intl.ListFormatLocaleMatcher
  numeric ignorePunctuation?: boolean
  caseFirst?: Intl.LocaleCollationCaseFirst
  sensitivity?: "base" | "accent" | "case" | "variant"
  collation?: "big5han" | "compat" | "dict" | "direct" | "ducet" | "emoji" | "eor" | "gb2312" | "phonebk" | "phonetic" | "pinyin" | "reformed" | "searchjl" | "stroke" | "trad" | "unihan" | "zhuyin"
Intl.ResolvedCollatorOptions
  locale usage sensitivity collation caseFirst: string
  ignorePunctuation numeric: boolean
Intl.DateTimeFormatOptions
  localeMatcher?: Intl.ListFormatLocaleMatcher
  weekday era dayPeriod?: Intl.ListFormatStyle
  year day hour minute second?: "numeric" | "2-digit"
  month?: "numeric" | "2-digit" | Intl.ListFormatStyle
  timeZoneName?: "short" | "long" | "shortOffset" | "longOffset" | "shortGeneric" | "longGeneric"
  formatMatcher?: "best fit" | "basic"
  hour12?: boolean
  timeZone calendar numberingSystem?: string
  dateStyle timeStyle?: "full" | "long" | "medium" | "short"
  hourCycle?: Intl.LocaleHourCycleKey
  fractionalSecondDigits?: 1 | 2 | 3
Intl.ResolvedDateTimeFormatOptions
  locale calendar numberingSystem timeZone: string
  hour12?: boolean
  weekday era year month day hour minute second timeZoneName?: string
  formatMatcher?: "best fit" | "basic"
  dateStyle timeStyle?: "full" | "long" | "medium" | "short"
  hourCycle?: Intl.LocaleHourCycleKey
  dayPeriod?: Intl.ListFormatStyle
  fractionalSecondDigits?: 1 | 2 | 3
Intl.DateTimeFormatPart
  type: Intl.DateTimeFormatPartTypes
  value: string
Intl.DateTimeRangeFormatPart : Intl.DateTimeFormatPart
  source: "startRange" | "endRange" | "shared"
Intl.ResolvedDisplayNamesOptions
  locale: string
  style: Intl.RelativeTimeFormatStyle
  type: Intl.DisplayNamesType
  fallback: Intl.DisplayNamesFallback
  languageDisplay?: Intl.DisplayNamesLanguageDisplay
Intl.ListFormatOptions
  localeMatcher?: Intl.ListFormatLocaleMatcher
  type?: Intl.ListFormatType
  style?: Intl.ListFormatStyle
Intl.ResolvedListFormatOptions
  locale: string
  type: Intl.ListFormatType
  style: Intl.ListFormatStyle
Intl.LocaleOptions
  baseName calendar collation language numberingSystem region script?: string
  caseFirst?: Intl.LocaleCollationCaseFirst
  hourCycle?: Intl.LocaleHourCycleKey
  numeric?: boolean
Intl.NumberFormatOptions
  localeMatcher?: Intl.ListFormatLocaleMatcher
  style?: Intl.NumberFormatOptionsStyle
  currency numberingSystem unit?: string
  currencyDisplay?: Intl.NumberFormatOptionsCurrencyDisplay
  useGrouping?: Intl.NumberFormatOptionsUseGrouping
  minimumIntegerDigits minimumFractionDigits maximumFractionDigits minimumSignificantDigits maximumSignificantDigits?: number
  compactDisplay?: "short" | "long"
  notation?: "standard" | "scientific" | "engineering" | "compact"
  signDisplay?: Intl.NumberFormatOptionsSignDisplay
  unitDisplay?: Intl.ListFormatStyle
  currencySign?: "standard" | "accounting"
Intl.ResolvedNumberFormatOptions
  locale numberingSystem: string
  style: Intl.NumberFormatOptionsStyle
  currency unit?: string
  currencyDisplay?: Intl.NumberFormatOptionsCurrencyDisplay
  minimumIntegerDigits: number
  minimumFractionDigits maximumFractionDigits minimumSignificantDigits maximumSignificantDigits?: number
  useGrouping: Intl.ResolvedNumberFormatOptionsUseGrouping
  compactDisplay?: "short" | "long"
  notation: "standard" | "scientific" | "engineering" | "compact"
  signDisplay: Intl.NumberFormatOptionsSignDisplay
  unitDisplay?: Intl.ListFormatStyle
  currencySign?: "standard" | "accounting"
Intl.NumberFormatPart
  type: Intl.NumberFormatPartTypes
  value: string
Intl.PluralRulesOptions
  localeMatcher?: Intl.ListFormatLocaleMatcher
  type?: Intl.PluralRuleType
  minimumIntegerDigits minimumFractionDigits maximumFractionDigits minimumSignificantDigits maximumSignificantDigits?: number
Intl.ResolvedPluralRulesOptions
  locale: string
  pluralCategories: Intl.LDMLPluralRule[]
  type: Intl.PluralRuleType
  minimumIntegerDigits minimumFractionDigits maximumFractionDigits: number
  minimumSignificantDigits maximumSignificantDigits?: number
Intl.RelativeTimeFormatOptions
  localeMatcher?: Intl.RelativeTimeFormatLocaleMatcher
  numeric?: Intl.RelativeTimeFormatNumeric
  style?: Intl.RelativeTimeFormatStyle
Intl.ResolvedRelativeTimeFormatOptions
  locale numberingSystem: string
  numeric: Intl.RelativeTimeFormatNumeric
  style: Intl.RelativeTimeFormatStyle
type Intl.RelativeTimeFormatPart = {type: "literal", value: string} | {type: Exclude<Intl.NumberFormatPartTypes, "literal">, value: string, unit: Intl.RelativeTimeFormatUnitSingular}
Intl.SegmenterOptions
  localeMatcher?: Intl.ListFormatLocaleMatcher
  granularity?: "grapheme" | "word" | "sentence"
Intl.ResolvedSegmenterOptions
  locale: string
  granularity: "grapheme" | "word" | "sentence"
Intl.SegmentIterator<T> : IteratorObject<T, BuiltinIteratorReturn, unknown>
  @iterator(): Intl.SegmentIterator<T>

Intl.Collator
  compare(a: string, b: string): number
  resolvedOptions(): Intl.ResolvedCollatorOptions
Intl.DateTimeFormat
  format(date?: Date | number): string
  formatToParts(date?: Date | number): Intl.DateTimeFormatPart[]
  formatRange(a: Date | number | bigint, b: Date | number | bigint): string
  formatRangeToParts(a: Date | number | bigint, b: Date | number | bigint): Intl.DateTimeRangeFormatPart[]
  resolvedOptions(): Intl.ResolvedDateTimeFormatOptions
Intl.DisplayNamesOptions
  type: Intl.DisplayNamesType
  style?: Intl.ListFormatStyle
  fallback?: Intl.DisplayNamesFallback
  languageDisplay?: Intl.DisplayNamesLanguageDisplay
  localeMatcher?: Intl.ListFormatLocaleMatcher
Intl.DisplayNames
  of(code: string): string | undefined
  resolvedOptions(): Intl.ResolvedDisplayNamesOptions
Intl.ListFormat
  format(list: Iterable<string>): string
  formatToParts(list: Iterable<string>): {type: "element" | "literal", value: string}[]
  resolvedOptions(): Intl.ResolvedListFormatOptions
Intl.Locale
  baseName language: string
  calendar collation numberingSystem region script?: string
  hourCycle?: Intl.LocaleHourCycleKey
  caseFirst?: Intl.LocaleCollationCaseFirst
  numeric?: boolean
  maximize minimize(): Intl.Locale
  toString(): string
Intl.NumberFormat
  format(value: number | bigint): string
  formatToParts(value?: number | bigint): Intl.NumberFormatPart[]
  resolvedOptions(): Intl.ResolvedNumberFormatOptions
Intl.PluralRules
  select(n: number): Intl.LDMLPluralRule
  resolvedOptions(): Intl.ResolvedPluralRulesOptions
Intl.RelativeTimeFormat
  format(value: number, unit: Intl.RelativeTimeFormatUnit): string
  formatToParts(value: number, unit: Intl.RelativeTimeFormatUnit): Intl.RelativeTimeFormatPart[]
  resolvedOptions(): Intl.ResolvedRelativeTimeFormatOptions
Intl.Segmenter
  segment(input: string): Intl.Segments
  resolvedOptions(): Intl.ResolvedSegmenterOptions
Intl.Segments
  containing(index?: number): Intl.SegmentData | undefined
  @iterator(): Intl.SegmentIterator<Intl.SegmentData>
Intl.SegmentData
  segment input: string
  index: number
  isWordLike?: boolean

Reflect
  apply<T, A extends readonly any[], R>(a: (this: T, ...a: A) => R, b: T, c: Readonly<A>): R
  apply(a: Function, b: any, c: ArrayLike<any>): any
  construct<A extends readonly any[], R>(a: new (...a: A) => R, b: Readonly<A>, c?: new (...a: any) => any): R
  construct(a: Function, b: ArrayLike<any>, c?: Function): any
  defineProperty(a: object, b: PropertyKey, c: PropertyDescriptor & ThisType<any>): boolean
  deleteProperty has(a: object, b: PropertyKey): boolean
  get<T extends object, P extends PropertyKey>(a: T, b: P, c?: unknown): P extends keyof T ? T[P] : any
  getOwnPropertyDescriptor<T extends object, P extends PropertyKey>(a: T, b: P): TypedPropertyDescriptor<P extends keyof T ? T[P] : any> | undefined
  getPrototypeOf(a: object): object | null
  isExtensible preventExtensions(a: object): boolean
  ownKeys(a: object): (string | symbol)[]
  set<T extends object, P extends PropertyKey>(a: T, b: P, c: P extends keyof T ? T[P] : any, d?: any): boolean
  set(a: object, b: PropertyKey, c: any, d?: any): boolean
  setPrototypeOf(a: object, b: object | null): boolean

PropertyDescriptor
  configurable enumerable writable?: boolean
  get?(): any
  set?(a: any): void
  value?: any

PropertyDescriptorMap
  [k: PropertyKey]: PropertyDescriptor

TypedPropertyDescriptor<in out T>
  configurable enumerable writable?: boolean
  get?: () => T
  set?: (a: T) => void
  value?: T

ThisType

ProxyHandler<in T>
  apply?(a: T, b: any, c: any[]): any
  construct?(a: T, b: any[], c: Function): object
  defineProperty?(a: T, b: string | symbol, c: PropertyDescriptor): boolean
  deleteProperty has?(a: T, b: string | symbol): boolean
  get?(a: T, b: string | symbol, c: any): any
  getOwnPropertyDescriptor?(a: T, b: string | symbol): PropertyDescriptor | undefined
  getPrototypeOf?(a: T): object | null
  isExtensible preventExtensions?(a: T): boolean
  ownKeys?(a: T): ArrayLike<string | symbol>
  set?(a: T, b: string | symbol, c: any, d: any): boolean
  setPrototypeOf?(a: T, b: object | null): boolean

ProxyConstructor
  new <T extends object>(a: T, b: ProxyHandler<T>): T
  revocable<T extends object>(a: T, b: ProxyHandler<T>): { proxy: T, revoke: () => void }

ArrayBuffer
  ~ detached maxByteLength resizable resize transfer transferToFixedLength
  byteLength: number
  slice(a?: number, b?: number): ArrayBuffer
  @toStringTag: "ArrayBuffer"

ArrayBufferConstructor
  new (a: number): ArrayBuffer
  new (): ArrayBuffer
  isView(a: any): a is ArrayBufferView
  prototype: ArrayBuffer
  @species: ArrayBufferConstructor

ArrayBufferView<B = ArrayBufferLike>
  buffer: B
  byteLength byteOffset: number

SharedArrayBuffer
  ~ grow growable maxByteLength
  byteLength: number
  slice(a?: number, b?: number): SharedArrayBuffer
  @toStringTag: "SharedArrayBuffer"

SharedArrayBufferConstructor
  new (a?: number): SharedArrayBuffer
  prototype: SharedArrayBuffer
  @species: SharedArrayBufferConstructor

Atomics
  ~ pause waitAsync
  add and exchange or store sub xor(a: Int16Array | Int32Array | Int8Array | Uint16Array | Uint32Array | Uint8Array, b: number, c: number): number
  add and exchange or store sub xor(a: BigInt64Array | BigUint64Array, b: number, c: bigint): bigint
  compareExchange(a: Int16Array | Int32Array | Int8Array | Uint16Array | Uint32Array | Uint8Array, b: number, c: number, d: number): number
  compareExchange(a: BigInt64Array | BigUint64Array, b: number, c: bigint, d: bigint): bigint
  isLockFree(a: number): boolean
  load(a: Int16Array | Int32Array | Int8Array | Uint16Array | Uint32Array | Uint8Array, b: number): number
  load(a: BigInt64Array | BigUint64Array, b: number): bigint
  notify(a: Int32Array, b: number, c?: number): number
  notify(a: BigInt64Array, b: number, c?: number): number
  wait(a: Int32Array, b: number, c: number, d?: number): "ok" | "not-equal" | "timed-out"
  wait(a: BigInt64Array, b: number, c: bigint, d?: number): "ok" | "not-equal" | "timed-out"
  @toStringTag: "Atomics"

DataView<B = ArrayBufferLike>
  ~ getFloat16 setFloat16
  buffer: B
  byteLength byteOffset: number
  getBigInt64 getBigUint64(a: number, b?: boolean): bigint
  getFloat32 getFloat64 getInt16 getInt32 getUint16 getUint32(a: number, b?: boolean): number
  getInt8 getUint8(a: number): number
  setBigInt64 setBigUint64(a: number, b: bigint, c?: boolean): void
  setFloat32 setFloat64 setInt16 setInt32 setUint16 setUint32(a: number, b: number, c?: boolean): void
  setInt8 setUint8(a: number, b: number): void
  @toStringTag: string

DataViewConstructor
  new <B extends ArrayBufferLike & { BYTES_PER_ELEMENT?: never }>(a: B, b?: number, c?: number): DataView<B>
  prototype: DataView

Float32Array Float64Array Int16Array Int32Array Int8Array Uint16Array Uint32Array Uint8Array Uint8ClampedArray<B = ArrayBufferLike>
  ~ findLast findLastIndex toReversed toSorted with
  [n: number]: number
  BYTES_PER_ELEMENT byteLength byteOffset length: number
  at(a: number): number | undefined
  buffer: B
  copyWithin(a: number, b: number, c?: number): this
  entries(): ArrayIterator<[number, number]>
  every some(a: (a: number, b: number, c: this) => unknown, b?: any): boolean
  fill(a: number, b?: number, c?: number): this
  filter(a: (a: number, b: number, c: this) => any, b?: any): Self<ArrayBuffer>
  find(a: (a: number, b: number, c: this) => boolean, b?: any): number | undefined
  findIndex(a: (a: number, b: number, c: this) => boolean, b?: any): number
  forEach(a: (a: number, b: number, c: this) => void, b?: any): void
  includes(a: number, b?: number): boolean
  indexOf lastIndexOf(a: number, b?: number): number
  join(a?: string): string
  keys values @iterator(): ArrayIterator<number>
  map(a: (a: number, b: number, c: this) => number, b?: any): Self<ArrayBuffer>
  reduce reduceRight(a: (a: number, b: number, c: number, d: this) => number): number
  reduce reduceRight(a: (a: number, b: number, c: number, d: this) => number, b: number): number
  reduce reduceRight<U>(a: (a: U, b: number, c: number, d: this) => U, b: U): U
  reverse valueOf(): this
  set(a: ArrayLike<number>, b?: number): void
  slice(a?: number, b?: number): Self<ArrayBuffer>
  sort(a?: (a: number, b: number) => number): this
  subarray(a?: number, b?: number): Self<B>
  toLocaleString(): string
  toLocaleString(a: string | string[], b?: Intl.NumberFormatOptions): string
  toString(): string
  @toStringTag: "Self"

Float32ArrayConstructor Float64ArrayConstructor Int16ArrayConstructor Int32ArrayConstructor Int8ArrayConstructor Uint16ArrayConstructor Uint32ArrayConstructor Uint8ArrayConstructor Uint8ClampedArrayConstructor
  new (a: number): Self<ArrayBuffer>
  new (a: ArrayLike<number>): Self<ArrayBuffer>
  new <B extends ArrayBufferLike = ArrayBuffer>(a: B, b?: number, c?: number): Self<B>
  new (a: ArrayBuffer, b?: number, c?: number): Self<ArrayBuffer>
  new (a: ArrayLike<number> | ArrayBuffer): Self<ArrayBuffer>
  new (a: Iterable<number>): Self<ArrayBuffer>
  new (): Self<ArrayBuffer>
  BYTES_PER_ELEMENT: number
  from(a: ArrayLike<number>): Self<ArrayBuffer>
  from<T>(a: ArrayLike<T>, b: (a: T, b: number) => number, c?: any): Self<ArrayBuffer>
  from(a: Iterable<number>): Self<ArrayBuffer>
  from<T>(a: Iterable<T>, b?: (a: T, b: number) => number, c?: any): Self<ArrayBuffer>
  of(...a: number[]): Self<ArrayBuffer>
  prototype: Self

BigInt64Array BigUint64Array<B = ArrayBufferLike>
  ~ findLast findLastIndex toReversed toSorted with
  [n: number]: bigint
  BYTES_PER_ELEMENT byteLength byteOffset length: number
  at(a: number): bigint | undefined
  buffer: B
  copyWithin(a: number, b: number, c?: number): this
  entries(): ArrayIterator<[number, bigint]>
  every some(a: (a: bigint, b: number, c: Self<B>) => boolean, b?: any): boolean
  fill(a: bigint, b?: number, c?: number): this
  filter(a: (a: bigint, b: number, c: Self<B>) => any, b?: any): Self<ArrayBuffer>
  find(a: (a: bigint, b: number, c: Self<B>) => boolean, b?: any): bigint | undefined
  findIndex(a: (a: bigint, b: number, c: Self<B>) => boolean, b?: any): number
  forEach(a: (a: bigint, b: number, c: Self<B>) => void, b?: any): void
  includes(a: bigint, b?: number): boolean
  indexOf lastIndexOf(a: bigint, b?: number): number
  join(a?: string): string
  keys(): ArrayIterator<number>
  map(a: (a: bigint, b: number, c: Self<B>) => bigint, b?: any): Self<ArrayBuffer>
  reduce reduceRight(a: (a: bigint, b: bigint, c: number, d: Self<B>) => bigint): bigint
  reduce reduceRight<U>(a: (a: U, b: bigint, c: number, d: Self<B>) => U, b: U): U
  reverse(): this
  set(a: ArrayLike<bigint>, b?: number): void
  slice(a?: number, b?: number): Self<ArrayBuffer>
  sort(a?: (a: bigint, b: bigint) => number | bigint): this
  subarray(a?: number, b?: number): Self<B>
  toLocaleString(a?: string | string[], b?: Intl.NumberFormatOptions): string
  toString(): string
  valueOf(): Self<B>
  values @iterator(): ArrayIterator<bigint>
  @toStringTag: "Self"

BigInt64ArrayConstructor BigUint64ArrayConstructor
  new (a?: number): Self<ArrayBuffer>
  new (a: ArrayLike<bigint> | Iterable<bigint>): Self<ArrayBuffer>
  new <B extends ArrayBufferLike = ArrayBuffer>(a: B, b?: number, c?: number): Self<B>
  new (a: ArrayBuffer, b?: number, c?: number): Self<ArrayBuffer>
  new (a: ArrayLike<bigint> | ArrayBuffer): Self<ArrayBuffer>
  BYTES_PER_ELEMENT: number
  from(a: ArrayLike<bigint>): Self<ArrayBuffer>
  from<T>(a: ArrayLike<T>, b: (a: T, b: number) => bigint, c?: any): Self<ArrayBuffer>
  from(a: Iterable<bigint>): Self<ArrayBuffer>
  from<T>(a: Iterable<T>, b?: (a: T, b: number) => bigint, c?: any): Self<ArrayBuffer>
  of(...a: bigint[]): Self<ArrayBuffer>
  prototype: Self

ImportMeta

ImportAssertions ImportAttributes
  [k: string]: string

ImportCallOptions
  assert?: ImportAssertions
  with?: ImportAttributes

ClassAccessorDecoratorContext<in T = unknown, V = unknown>
  access: { get(a: T): V, has(a: T): boolean, set(a: T, b: V): void }
  addInitializer(a: (this: T) => void): void
  kind: "accessor"
  metadata: DecoratorMetadata
  name: string | symbol
  private static: boolean

ClassAccessorDecoratorResult<in T, V>
  get?(this: T): V
  init?(this: T, a: V): V
  set?(this: T, a: V): void

ClassAccessorDecoratorTarget<in T, V>
  get(this: T): V
  set(this: T, a: V): void

ClassDecoratorContext<in C = abstract new (...a: any) => any>
  addInitializer(a: (this: C) => void): void
  kind: "class"
  metadata: DecoratorMetadata
  name: string | undefined

ClassFieldDecoratorContext<in T = unknown, V = unknown>
  access: { get(a: T): V, has(a: T): boolean, set(a: T, b: V): void }
  addInitializer(a: (this: T) => void): void
  kind: "field"
  metadata: DecoratorMetadata
  name: string | symbol
  private static: boolean

ClassGetterDecoratorContext<in T = unknown, V = unknown>
  access: { get(a: T): V, has(a: T): boolean }
  addInitializer(a: (this: T) => void): void
  kind: "getter"
  metadata: DecoratorMetadata
  name: string | symbol
  private static: boolean

ClassMethodDecoratorContext<in T = unknown, V = (this: T, ...a: any) => any>
  access: { get(a: T): V, has(a: T): boolean }
  addInitializer(a: (this: T) => void): void
  kind: "method"
  metadata: DecoratorMetadata
  name: string | symbol
  private static: boolean

ClassSetterDecoratorContext<in T = unknown, in V = unknown>
  access: { has(a: T): boolean, set(a: T, b: V): void }
  addInitializer(a: (this: T) => void): void
  kind: "setter"
  metadata: DecoratorMetadata
  name: string | symbol
  private static: boolean
"#;
