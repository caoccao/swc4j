/*
 * Copyright (c) 2026-2027. caoccao.com Sam Cao
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.caoccao.swc4j.compiler;

import org.assertj.core.api.Assertions;
import org.junit.jupiter.params.ParameterizedTest;
import org.junit.jupiter.params.provider.EnumSource;

/**
 * Tests for longer programs that combine many features in compiled programs.
 */
public class TestByteCodeCompilerPrograms extends BaseTestCompilePrograms {
    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testClosures(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                function memo(fn: (n: number) => number): (n: number) => number {
                  const cache: Record<number, number> = {};
                  return n => {
                    if (n in cache) {
                      return cache[n]
                    }
                    const r = fn(n);
                    cache[n] = r;
                    return r
                  }
                }
                export function f(): Object {
                  let calls = 0;
                  const sq = memo(n => {
                    calls++;
                    return n*n
                  });
                  return [sq(4), sq(4), sq(3), calls]
                }""")).hasToString("[16.0, 16.0, 9.0, 2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Handler<T> = (e: T) => void;
                class Emitter<T> {
                  private hs: Array<Handler<T>> = [];
                  on(h: Handler<T>): () => void {
                    this.hs.push(h);
                    return () => {
                      this.hs = this.hs.filter(x => x !== h)
                    }
                  }
                  emit(e: T): void {
                    for (const h of this.hs) {
                      h(e)
                    }
                  }
                }
                export function f(): Object {
                  const e = new Emitter< {
                    n: number
                  }
                  >();
                  let s = 0;
                  const off = e.on(x => {
                    s += x.n
                  });
                  e.on(({n}) => {
                    s += n*10
                  });
                  e.emit({n: 1});
                  off();
                  e.emit({n: 2});
                  return s
                }""")).isEqualTo(31.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const data = [{g: "a", v: 1}, {g: "b", v: 2}, {g: "a", v: 3.5}];
                  const r = data.reduce((acc: Record<string, number>, {g, v}) => {
                    acc[g] = (acc[g] ?? 0)+v;
                    return acc
                  }, {});
                  return JSON.stringify(r)
                }""")).isEqualTo("{\"a\":4.5,\"b\":2}");
        Assertions.assertThat(run(jdkVersion, "$", """
                enum Level {
                  Debug, Info, Warn = 10, Error
                }
                class Log {
                  private out: Array<string> = [];
                  constructor(private min: Level = Level.Info) {}
                  log(l: Level, m: string): this {
                    if (l >= this.min) {
                      this.out.push(`[${l}] ${m}`)
                    }
                    return this
                  }
                  get text(): string {
                    return this.out.join("|")
                  }
                }
                export function f(): Object {
                  return new Log().log(Level.Debug, "d").log(Level.Warn, "w").log(Level.Error, "e").text
                }""")).isEqualTo("[10] w|[11] e");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const pipe = [(s: string) => s.trim(), (s: string) => s.toUpperCase(), (s: string) => s+"!"];
                  let v = "  hi ";
                  for (const p of pipe) {
                    v = p(v)
                  }
                  return v
                }""")).isEqualTo("HI!");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDataStructures(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class Queue<T> {
                  private items: Array<T> = [];
                  enqueue(x: T): void {
                    this.items.push(x)
                  }
                  dequeue(): T|undefined {
                    return this.items.shift()
                  }
                  peek(): T|undefined {
                    return this.items[0]
                  }
                  get size(): number {
                    return this.items.length
                  }
                }
                export function f(): Object {
                  const q = new Queue< {
                    id: number;
                    p?: string
                  }
                  >();
                  q.enqueue({id: 1});
                  q.enqueue({id: 2, p: "x"});
                  const a = q.dequeue();
                  return [a?.id, a?.p ?? "none", q.peek()?.p?.length, q.size]
                }""")).hasToString("[1.0, none, 1, 1.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Temp {
                  static #count = 0;
                  #c = 0;
                  static make(c: number): Temp {
                    const t = new Temp();
                    t.#c = c;
                    Temp.#count++;
                    return t
                  }
                  get f(): number {
                    return this.#c*9/5+32
                  }
                  set f(v: number) {
                    this.#c = (v-32)*5/9
                  }
                  get c(): number {
                    return this.#c
                  }
                  static get count(): number {
                    return Temp.#count
                  }
                }
                export function f(): Object {
                  const t = Temp.make(100);
                  const a = t.f;
                  t.f = 32;
                  return [a, t.c, Temp.count]
                }""")).hasToString("[212.0, 0.0, 1.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Acc {
                  private bal = 0;
                  private hist: Array< {
                    t: string;
                    v: number
                  }
                  >= [];
                  dep(v: number): this {
                    if (v <= 0) {
                      throw new RangeError("bad "+v)
                    }
                    this.bal += v;
                    this.hist.push({t: "d", v});
                    return this
                  }
                  get b(): number {
                    return this.bal
                  }
                  sum(): string {
                    return this.hist.map(({t, v}) => t+v).join()
                  }
                }
                export function f(): Object {
                  const a = new Acc().dep(10).dep(0.5);
                  let m = "";
                  try {
                    a.dep(-1)
                  } catch (e) {
                    if (e instanceof RangeError) {
                      m = e.message
                    }
                  }
                  return [a.b, a.sum(), m]
                }""")).hasToString("[10.5, d10,d0.5, bad -1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Node2<K, V> {
                  l: Node2<K, V>|null = null;
                  r: Node2<K, V>|null = null;
                  constructor(public k: K, public v: V) {}
                }
                class Tree<K, V> {
                  root: Node2<K, V>|null = null;
                  constructor(private cmp: (a: K, b: K) => number) {}
                  set(k: K, v: V): void {
                    const n = new Node2(k, v);
                    if (!this.root) {
                      this.root = n;
                      return
                    }
                    let c = this.root;
                    while (true) {
                      const d = this.cmp(k, c.k);
                      if (d === 0) {
                        c.v = v;
                        return
                      }
                      if (d<0) {
                        if (!c.l) {
                          c.l = n;
                          return
                        }
                        c = c.l
                      } else {
                        if (!c.r) {
                          c.r = n;
                          return
                        }
                        c = c.r
                      }
                    }
                  }
                  walk(g: (k: K, v: V) => void, n: Node2<K, V>|null = this.root): void {
                    if (n) {
                      this.walk(g, n.l);
                      g(n.k, n.v);
                      this.walk(g, n.r)
                    }
                  }
                }
                export function f(): Object {
                  const t = new Tree<number, string>((a, b) => a-b);
                  for (const x of [3, 1, 2, 5, 4]) {
                    t.set(x, "v"+x)
                  }
                  t.set(2, "z");
                  let s = "";
                  t.walk((k, v) => {
                    s += k+v+" "
                  });
                  return s
                }""")).isEqualTo("1v1 2z 3v3 4v4 5v5 ");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const nums = [1, 2, 3, 4, 5, 6];
                  const {ev, od} = nums.reduce((a, n) => {
                    (n%2 === 0?a.ev: a.od).push(n);
                    return a
                  }, {ev: [] as Array<number>, od: [] as Array<number>});
                  return [ev, od]
                }""")).hasToString("[[2.0, 4.0, 6.0], [1.0, 3.0, 5.0]]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testDynamicValues(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const debounce: {[k: string]: Array<number>} = {};
                  const add = (k: string, v: number) => {
                    debounce[k] ||= [];
                    debounce[k].push(v)
                  };
                  add("a", 1);
                  add("a", 2.5);
                  add("b", 3);
                  let t = 0;
                  for (const k in debounce) {
                    for (const v of debounce[k]) {
                      t += v
                    }
                  }
                  return [t, debounce]
                }""")).hasToString("[6.5, {a=[1.0, 2.5], b=[3.0]}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const x: unknown = JSON.parse('{"a":[1,{"b":"c"}],"n":null,"t":true}');
                  const o = x as any;
                  return [o.a[1].b, o.a[0]+1, o.n === null, o.t, o.zz === undefined, o.a.length]
                }""")).hasToString("[c, 2, true, true, true, 2]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const o: any = {n: 1};
                  o.n += 1.5;
                  o.s = "a";
                  o.s += o.n;
                  o.l = [1];
                  o.l[1] = 2;
                  o["k"+1] = {z: 0};
                  o.k1.z--;
                  delete o.n;
                  return JSON.stringify(o)
                }""")).isEqualTo("{\"s\":\"a2.5\",\"l\":[1,2],\"k1\":{\"z\":-1}}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Pt {
                  x: number;
                  y: number
                }
                export function f(): Object {
                  const m: any = {x: 1, y: 2};
                  const p: Pt = m;
                  p.x = 10;
                  const q = p as any;
                  m.y = 7;
                  return [m.x, p.y, q.x, JSON.stringify(p), p === m]
                }""")).hasToString("[10.0, 7.0, 10.0, {\"x\":10,\"y\":7}, true]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Pt {
                  x: number;
                  y?: number
                }
                function s(p: Pt): number {
                  return p.x+(p.y ?? 100)
                }
                export function f(): Object {
                  const o = {x: 1, z: 9};
                  const u: any = JSON.parse('{"x":2,"y":3}');
                  return [s(o), s(u), s({x: 3})]
                }""")).hasToString("[101.0, 5.0, 103.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const o: {a?: number;b: number} = {a: 1, b: 2};
                  delete o.a;
                  const e: Array<string> = [];
                  for (const k in o) {
                    e.push(k)
                  }
                  return [e, o.a, JSON.stringify(o)]
                }""")).hasToString("[[b], null, {\"b\":2}]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInterpreters(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type J = string|number|boolean|null|Array<J>| {
                  [k: string]: J
                };
                function size(j: J): number {
                  if (Array.isArray(j)) {
                    let s = 0;
                    for (const x of j)s += size(x);
                    return s
                  }
                  if (j !== null && typeof j === "object") {
                    let s = 0;
                    for (const k in j)s += size(j[k]);
                    return s
                  }
                  return 1
                }
                export function f(): Object {
                  return size([1, "a", [true, null], {a: 1, b: [2, 3]}])
                }""")).isEqualTo(7.0D);
        Assertions.assertThat(run(jdkVersion, "$", """
                type T = {kind: "leaf", v: number}| {
                  kind: "node", l: T, r: T
                };
                function sum(t: T): number {
                  return t.kind === "leaf"?t.v: sum(t.l)+sum(t.r)
                }
                function depth(t: T): number {
                  switch (t.kind) {
                    case "leaf": return 1;
                    case "node": {
                      const a = depth(t.l), b = depth(t.r);
                      return 1+(a>b?a: b)
                    }
                  }
                }
                export function f(): Object {
                  const t: T = {kind: "node", l: {kind: "leaf", v: 1}, r: {kind: "node", l: {kind: "leaf", v: 2.5}, r: {kind: "leaf", v: 3}}};
                  return [sum(t), depth(t)]
                }""")).hasToString("[6.5, 3.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type Tok = {t: "num", v: number}| {
                  t: "op", v: string
                };
                function lex(s: string): Array<Tok> {
                  const r: Array<Tok> = [];
                  let i = 0;
                  while (i<s.length) {
                    const c = s[i];
                    if (c >= "0" && c <= "9") {
                      let n = 0;
                      while (i<s.length && s[i] >= "0" && s[i] <= "9") {
                        n = n*10+s.charCodeAt(i)-48;
                        i++
                      }
                      r.push({t: "num", v: n})
                    } else {
                      if (c !== " ")r.push({t: "op", v: c});
                      i++
                    }
                  }
                  return r
                }
                export function f(): Object {
                  return lex("12 + 3*4").map(t => t.t === "num"?t.v/2+"": "<"+t.v.trim()+">").join("")
                }""")).isEqualTo("6<+>1.5<*>2");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Visitor<R> {
                  num(n: number): R;
                  add(a: Expr, b: Expr): R
                }
                interface Expr {
                  accept<R>(v: Visitor<R>): R
                }
                class Num implements Expr {
                  constructor(private n: number) {}
                  accept<R>(v: Visitor<R>): R {
                    return v.num(this.n)
                  }
                }
                class Add implements Expr {
                  constructor(private a: Expr, private b: Expr) {}
                  accept<R>(v: Visitor<R>): R {
                    return v.add(this.a, this.b)
                  }
                }
                class Ev2 implements Visitor<number> {
                  num(n: number): number {
                    return n
                  }
                  add(a: Expr, b: Expr): number {
                    return a.accept(this)+b.accept(this)
                  }
                }
                class Sh implements Visitor<string> {
                  num(n: number): string {
                    return ""+n
                  }
                  add(a: Expr, b: Expr): string {
                    return "("+a.accept(this)+"+"+b.accept(this)+")"
                  }
                }
                export function f(): Object {
                  const e = new Add(new Num(1), new Add(new Num(2.5), new Num(3)));
                  return [e.accept(new Ev2()), e.accept(new Sh())]
                }""")).hasToString("[6.5, (1+(2.5+3))]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testPolymorphism(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Shape = {kind: "circle";r: number}| {
                  kind: "rect";
                  w: number;
                  h: number
                };
                function area(s: Shape): number {
                  switch (s.kind) {
                    case "circle": return s.r*s.r;
                    case "rect": return s.w*s.h;
                    default: {
                      const n: never = s;
                      return n
                    }
                  }
                }
                export function f(): Object {
                  return [area({kind: "circle", r: 2}), area({kind: "rect", w: 2, h: 3})]
                }""")).hasToString("[4.0, 6.0]");
        Assertions.assertThat(run(jdkVersion, "$", """
                abstract class Ex {
                  abstract ev(e: Record<string, number>): number
                }
                class Num extends Ex {
                  constructor(readonly v: number) {
                    super()
                  }
                  ev(e: Record<string, number>): number {
                    return this.v
                  }
                }
                class Var extends Ex {
                  constructor(readonly n: string) {
                    super()
                  }
                  ev(e: Record<string, number>): number {
                    const v = e[this.n];
                    if (v === undefined) {
                      throw new ReferenceError(this.n)
                    }
                    return v
                  }
                }
                class Bin extends Ex {
                  constructor(readonly op: "+"|"*", readonly l: Ex, readonly r: Ex) {
                    super()
                  }
                  ev(e: Record<string, number>): number {
                    const a = this.l.ev(e), b = this.r.ev(e);
                    return this.op === "+"?a+b: a*b
                  }
                }
                export function f(): Object {
                  const x = new Bin("+", new Num(1.5), new Bin("*", new Var("x"), new Num(2)));
                  let m = "";
                  try {
                    x.ev({})
                  } catch (e) {
                    m = `${e}`
                  }
                  return [x.ev({x: 4}), m]
                }""")).hasToString("[9.5, ReferenceError: x]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Animal {
                  name: string;
                  speak(): string
                }
                class Dog implements Animal {
                  constructor(public name: string) {}
                  speak(): string {
                    return this.name+"!"
                  }
                }
                const cat: Animal = {name: "C", speak() {
                  return this.name+"?"
                }
                };
                export function f(): Object {
                  const l: Array<Animal> = [new Dog("D"), cat];
                  return l.map(a => a.speak()).join("")
                }""")).isEqualTo("D!C?");
        Assertions.assertThat(run(jdkVersion, "$", """
                type A = {k: "a";v: number};
                type B = {k: "b";s: string};
                type C = {k: "c"};
                function g(x: A|B|C): string {
                  if (x.k === "a") {
                    return "A"+x.v
                  }
                  if (x.k === "b") {
                    return x.s.toUpperCase()
                  }
                  return x.k
                }
                export function f(): Object {
                  return [g({k: "a", v: 1}), g({k: "b", s: "q"}), g({k: "c"})]
                }""")).hasToString("[A1, Q, c]");
        Assertions.assertThat(run(jdkVersion, "$", """
                type A = {a: number};
                type B = {b: string};
                function g(x: A|B): Object {
                  if ("a" in x) {
                    return x.a+1
                  }
                  return x.b.length
                }
                export function f(): Object {
                  return [g({a: 1}), g({b: "xyz"})]
                }""")).hasToString("[2.0, 3]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Cat {
                  meow() {
                    return "m"
                  }
                }
                class Dog {
                  bark() {
                    return "b"
                  }
                }
                function g(x: Cat|Dog|null): string {
                  if (!x) {
                    return "-"
                  }
                  if (x instanceof Cat) {
                    return x.meow()
                  }
                  return x.bark()
                }
                export function f(): Object {
                  return g(new Cat())+g(new Dog())+g(null)
                }""")).isEqualTo("mb-");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Base {
                  n: string = "base";
                  who(): string {
                    return this.n
                  }
                }
                class D extends Base {
                  n = "d"
                }
                class E extends D {
                  n: string = "e";
                  sup(): string {
                    return super.who()+this.n
                  }
                }
                export function f(): Object {
                  return [new Base().who(), new D().who(), new E().sup()]
                }""")).hasToString("[base, d, ee]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class A {
                  get v() {
                    return 1
                  }
                }
                class B extends A {
                  get v() {
                    return super.v+1
                  }
                }
                class C extends B {
                  get v() {
                    return super.v*10
                  }
                }
                export function f(): Object {
                  return new C().v
                }""")).isEqualTo(20);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testReducers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Act = {type: "inc", by: number}| {
                  type: "set", to: number
                }
                | {
                  type: "reset"
                };
                interface St {
                  n: number;
                  log: Array<string>
                }
                function red(s: St, a: Act): St {
                  switch (a.type) {
                    case "inc": return {...s, n: s.n+a.by, log: [...s.log, "inc"]};
                    case "set": return {...s, n: a.to};
                    case "reset": return {n: 0, log: []}
                  }
                }
                export function f(): Object {
                  const as: Array<Act> = [{type: "inc", by: 2}, {type: "inc", by: 0.5}, {type: "set", to: 7}, {type: "inc", by: 1}];
                  const s = as.reduce(red, {n: 0, log: []});
                  return [s.n/2, s.log.join()]
                }""")).hasToString("[4.0, inc,inc,inc]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Store<S> {
                  get(): S;
                  set(s: S): void;
                  sub(f: (s: S) => void): () => void
                }
                function create<S>(init: S): Store<S> {
                  let s = init;
                  const fs: Array<(s: S) => void> = [];
                  return {get: () => s, set: n => {
                    s = n;
                    fs.forEach(g => g(s))
                  }, sub: g => {
                    fs.push(g);
                    return () => {
                      const i = fs.indexOf(g);
                      fs.splice(i, 1)
                    }
                  }
                  }
                }
                export function f(): Object {
                  const st = create< {
                    n: number
                  }
                  >({n: 1});
                  const log: Array<number> = [];
                  const un = st.sub(s => {
                    log.push(s.n/2)
                  });
                  st.set({n: 3});
                  un();
                  st.set({n: 9});
                  return [st.get().n, log.join()]
                }""")).hasToString("[9.0, 1.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface T {
                  id: number;
                  done: boolean;
                  title: string
                }
                function toggle(l: Array<T>, id: number): Array<T> {
                  return l.map(t => t.id === id?{...t, done: !t.done}: t)
                }
                export function f(): Object {
                  const l: Array<T> = [{id: 1, done: false, title: "a"}, {id: 2, done: false, title: "b"}];
                  const m = toggle(l, 2);
                  return [m.filter(t => t.done).map(t => t.title.toUpperCase()).join(), l[1].done, JSON.stringify(m)]
                }""")).hasToString("[B, false, [{\"id\":1,\"done\":false,\"title\":\"a\"},{\"id\":2,\"done\":true,\"title\":\"b\"}]]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testRepositories(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                type Node2 = {v: number, l?: Node2, r?: Node2};
                function ins(n: Node2|undefined, v: number): Node2 {
                  if (!n)return {v};
                  if (v<n.v)return {...n, l: ins(n.l, v)};
                  return {...n, r: ins(n.r, v)}
                }
                function walk(n: Node2|undefined, o: Array<number>): Array<number> {
                  if (n) {
                    walk(n.l, o);
                    o.push(n.v);
                    walk(n.r, o)
                  }
                  return o
                }
                export function f(): Object {
                  let t: Node2|undefined = undefined;
                  for (const x of [5, 2.5, 8, 1, 9])t = ins(t, x);
                  return walk(t, []).join("|")
                }""")).isEqualTo("1|2.5|5|8|9");
        Assertions.assertThat(run(jdkVersion, "$", """
                class Emitter {
                  private m: Record<string, Array<(x: number) => void>> = {};
                  on(n: string, cb: (x: number) => void): this {
                    (this.m[n] ??= []).push(cb);
                    return this
                  }
                  emit(n: string, x: number): number {
                    const l = this.m[n] || [];
                    l.forEach(c => c(x));
                    return l.length
                  }
                }
                export function f(): Object {
                  let s = 0;
                  const e = new Emitter().on("a", x => {
                    s += x
                  }).on("a", x => {
                    s += x*2
                  });
                  return [e.emit("a", 1.5), e.emit("b", 1), s]
                }""")).hasToString("[2.0, 0.0, 4.5]");
        Assertions.assertThat(run(jdkVersion, "$", """
                function groupBy<T, K extends string>(l: Array<T>, k: (x: T) => K): Record<K, Array<T>> {
                  const r = {} as Record<K, Array<T>>;
                  for (const x of l) {
                    const n = k(x);
                    if (!r[n])r[n] = [];
                    r[n].push(x)
                  }
                  return r
                }
                export function f(): Object {
                  const g = groupBy([{t: "a", n: 1}, {t: "b", n: 2}, {t: "a", n: 3.5}], x => x.t);
                  return Object2(g)
                }
                function Object2(g: Record<string, Array<{t: string, n: number}>>): string {
                  let s = "";
                  for (const k in g)s += k+g[k].map(x => x.n).join("+");
                  return s
                }""")).isEqualTo("a1+3.5b2");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface Repo<T extends {
                  id: number
                }
                > {
                  all(): Array<T>;
                  get(id: number): T|undefined
                }
                class Mem<T extends {
                  id: number
                }
                > implements Repo<T> {
                  private d: Array<T> = [];
                  add(x: T): this {
                    this.d.push(x);
                    return this
                  }
                  all(): Array<T> {
                    return this.d
                  }
                  get(id: number): T|undefined {
                    return this.d.find(x => x.id === id)
                  }
                }
                export function f(): Object {
                  const r = new Mem< {
                    id: number, n: string
                  }
                  >().add({id: 1, n: "a"}).add({id: 2, n: "b"});
                  const x = r.get(2);
                  return [x?.n, r.get(3)?.n === undefined, r.all().length]
                }""")).hasToString("[b, true, 2]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testText(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  id: number;
                  name: string;
                  email?: string
                }
                function fmt(u: User): string {
                  const {name, email = "n/a"} = u;
                  return `${name}<${email}>`
                }
                export function f(): Object {
                  const us: Array<User> = [{id: 1, name: "A"}, {id: 2, name: "B", email: "b@x"}];
                  return us.map(fmt).join(";")
                }""")).isEqualTo("A<n/a>;B<b@x>");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const words = ["apple", "bob", "cat", "apple", "cat", "apple"];
                  const c: Record<string, number> = {};
                  for (const w of words) {
                    c[w] = (c[w] ?? 0)+1
                  }
                  let best = "";
                  for (const w in c) {
                    if (best === "" || c[w]>c[best]) {
                      best = w
                    }
                  }
                  return [best, c[best], c]
                }""")).hasToString("[apple, 3.0, {apple=3.0, bob=1.0, cat=2.0}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const s = "Hello, World";
                  let r = "";
                  for (let i = s.length-1;i >= 0;i--) {
                    r += s[i]
                  }
                  const v: Array<string> = [];
                  for (const ch of s.toLowerCase()) {
                    if ("aeiou".includes(ch) && !v.includes(ch)) {
                      v.push(ch)
                    }
                  }
                  return [r, v.sort().join("")]
                }""")).hasToString("[dlroW ,olleH, eo]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const a: Array<number|string|null> = [1, "a", null, 2.5];
                  let n = 0;
                  let s = "";
                  let z = 0;
                  for (const x of a) {
                    if (x === null) {
                      z++
                    } else if (typeof x === "number") {
                      n += x
                    } else {
                      s += x.toUpperCase()
                    }
                  }
                  return [n, s, z]
                }""")).hasToString("[3.5, A, 1]");
    }
}
