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
 * Tests for the text of numbers, lists, objects and errors in compiled programs.
 */
public class TestByteCodeCompilerText extends BaseTestCompilePrograms {
    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testEnumMembersInText(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                enum D {
                  Up = "UP", Down = "DOWN"
                }
                const T: Record<string, number> = {
                  [D.Up]: 1, [D.Down]: -1
                };
                export function f(): Object {
                  const d: D = D.Up;
                  return [T[d], d === D.Up, `${d}!`, JSON.stringify({d})]
                }""")).hasToString("[1.0, true, UP!, {\"d\":\"UP\"}]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testInstancesInJson(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: string;
                  age: number
                }
                export function f(): string {
                  const u: User = {name: "Ada", age: 36};
                  return JSON.stringify(u)
                }""")).isEqualTo("{\"name\":\"Ada\",\"age\":36}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: string
                }
                export function f(): string {
                  const users: Array<User> = [{name: "Ada"}];
                  return JSON.stringify({users})
                }""")).isEqualTo("{\"users\":[{\"name\":\"Ada\"}]}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface B {
                  b: number
                }
                interface A {
                  a: B
                }
                export function f(): string {
                  const x: A = {a: {b: 1}};
                  return JSON.stringify(x)
                }""")).isEqualTo("{\"a\":{\"b\":1}}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number
                }
                class Point {
                  x: number = 1
                }
                export function f(): string {
                  const p: P = new Point();
                  return JSON.stringify(p)
                }""")).isEqualTo("{\"x\":1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface User {
                  name: string;
                  age: number;
                  tags: Array<string>;
                  greet(): string
                }
                export function f(): Object {
                  const u: User = {name: "Ada", age: 36, tags: ["x"], greet() {
                    return "hi "+this.name
                  }
                  };
                  return JSON.stringify(u)+u.greet()
                }""")).isEqualTo("{\"name\":\"Ada\",\"age\":36,\"tags\":[\"x\"]}hi Ada");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface P {
                  x: number;
                  y?: number
                }
                export function f(): Object {
                  const p: P = {x: 1};
                  return JSON.stringify(p, ["x", "y"])+JSON.stringify({p, q: null})
                }""")).isEqualTo("{\"x\":1}{\"p\":{\"x\":1},\"q\":null}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface A {
                  v: number
                }
                class B {
                  v: number = 2;
                  w: string = "w";
                  private s: number = 1
                }
                export function f(): Object {
                  const a: A = new B();
                  const o = {...a, z: 1};
                  return JSON.stringify(o)
                }""")).isEqualTo("{\"v\":2,\"w\":\"w\",\"z\":1}");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface N {
                  v: number;
                  p?: N;
                  kids: Array<N>
                }
                export function f(): Object {
                  const r: N = {v: 1, kids: []};
                  const c: N = {v: 2, kids: [], p: r};
                  r.kids.push(c);
                  let e = "";
                  try {
                    JSON.stringify(r)
                  } catch (x) {
                    e = x instanceof TypeError?"T": "?"
                  }
                  return [e, c.p!.v, r.kids[0].p === r]
                }""")).hasToString("[T, 1.0, true]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class T {
                  private s: number = 5;
                  d: number = 1;
                  toJSON() {
                    return {secs: this.s, d: [this.d, null]}
                  }
                }
                export function f(): Object {
                  return JSON.stringify([new T(), {t: new T()}])
                }""")).isEqualTo("[{\"secs\":5,\"d\":[1,null]},{\"t\":{\"secs\":5,\"d\":[1,null]}}]");
        Assertions.assertThat(run(jdkVersion, "$", """
                interface I {
                  a: number;
                  f(): number;
                  g: (x: number) => number
                }
                export function f(): Object {
                  const i: I = {a: 1, f: () => 2, g: x => x};
                  const o = {a: 1, h: (x: number) => x, l: [1, (x: number) => x]};
                  return JSON.stringify(i)+JSON.stringify(o)
                }""")).isEqualTo("{\"a\":1}{\"a\":1,\"l\":[1,null]}");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testListsAndObjects(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return `${[1,2]}`
                }""")).isEqualTo("1,2");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<int> = [1, 2];
                  return "x"+a
                }""")).isEqualTo("x1,2");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return [1, [2, [3, 4]]].join()
                }""")).isEqualTo("1,2,3,4");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return ""+ {
                    a: 1
                  }
                }""")).isEqualTo("[object Object]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testLoneSurrogatesInJson(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  return JSON.stringify("\\ud800").length
                }""")).isEqualTo(8);
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNamesOfErrors(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                class E1 extends Error {
                  constructor(m: string) {
                    super(m);
                    this.name = "E1"
                  }
                }
                export function f(): string {
                  try {
                    throw new E1("x")
                  } catch (e) {
                    return e.name
                  }
                }""")).isEqualTo("E1");
        Assertions.assertThat(run(jdkVersion, "$", """
                class E1 extends Error {
                  name: string = "E1"
                }
                export function f(): string {
                  try {
                    throw new E1("x")
                  } catch (e) {
                    return e.name
                  }
                }""")).isEqualTo("E1");
        Assertions.assertThat(run(jdkVersion, "$", """
                class E1 extends Error {
                  constructor(m: string, public code: number) {
                    super(m);
                    this.name = "E1"
                  }
                }
                function g(c: number): void {
                  if (c>1) {
                    throw new E1("big", c)
                  }
                  if (c>0) {
                    throw new TypeError("t")
                  }
                }
                export function f(): Object {
                  const r: Array<string> = [];
                  for (const c of [0, 1, 2]) {
                    try {
                      g(c);
                      r.push("ok")
                    } catch (e) {
                      if (e instanceof E1) {
                        r.push(e.name+e.code+e.message)
                      } else if (e instanceof Error) {
                        r.push(e.name+e.message)
                      }
                    }
                  }
                  return r
                }""")).hasToString("[ok, TypeErrort, E12big]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  return [new Error("a").name, new TypeError("a").name, new RangeError("a").name, new SyntaxError("a").name, new ReferenceError("a").name, new EvalError("a").name, new URIError("a").name]
                }""")).hasToString("[Error, TypeError, RangeError, SyntaxError, ReferenceError, EvalError, URIError]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const e = new RangeError("a");
                  e.name = "X";
                  e.message = "b";
                  return [`${e}`, e.name, e.message, `${new URIError("u")}`]
                }""")).hasToString("[X: b, X, b, URIError: u]");
        Assertions.assertThat(run(jdkVersion, "$", """
                class E1 extends TypeError {
                  constructor(m: string) {
                    super(m)
                  }
                }
                export function f(): Object {
                  const e = new E1("q");
                  const a = `${e}`;
                  e.name = "E1";
                  return [a, `${e}`]
                }""")).hasToString("[TypeError: q, E1: q]");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testNumbers(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const t: number = 5;
                  return `Total: ${t}`
                }""")).isEqualTo("Total: 5");
        Assertions.assertThat(run(jdkVersion, "$", """
                function pct(a: number, b: number): string {
                  return a/b*100+"%"
                }
                export function f(): string {
                  return pct(1, 20)
                }""")).isEqualTo("5%");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const a: Array<number> = [1, 2];
                  return a.join()
                }""")).isEqualTo("1,2");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const t: number = 10000000;
                  return ""+t
                }""")).isEqualTo("10000000");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const t: number = 0.00001;
                  return ""+t
                }""")).isEqualTo("0.00001");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): int {
                  const t: number = 100;
                  return (""+t).length
                }""")).isEqualTo(3);
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const t: number = 5;
                  return ""+(""+t === "5")
                }""")).isEqualTo("true");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const t: number = 5;
                  const o = {"5": "x"};
                  return o[t]
                }""")).isEqualTo("x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  const t: number = 5;
                  const o: Record<string, string> = {
                    "5": "x"
                  };
                  return o[t]
                }""")).isEqualTo("x");
    }

    @ParameterizedTest
    @EnumSource(JdkVersion.class)
    public void testTextOfErrors(JdkVersion jdkVersion) throws Exception {
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  try {
                    throw new Error("x")
                  } catch (e) {
                    return `${e}`
                  }
                }""")).isEqualTo("Error: x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return new Error("x").toString()
                }""")).isEqualTo("Error: x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return new TypeError("x").toString()
                }""")).isEqualTo("TypeError: x");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): string {
                  return new Error().message
                }""")).isEqualTo("");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  const r: Array<string> = [];
                  for (const s of ["{", "[1,", "1"]) {
                    try {
                      r.push(String2(JSON.parse(s)))
                    } catch (e: any) {
                      r.push(e.name)
                    }
                  }
                  return r
                }
                function String2(x: any): string {
                  return ""+x
                }""")).hasToString("[SyntaxError, SyntaxError, 1]");
        Assertions.assertThat(run(jdkVersion, "$", """
                export function f(): Object {
                  let r = "";
                  try {
                    try {
                      throw new RangeError("a")
                    } finally {
                      r += "f"
                    }
                  } catch (e) {
                    r += e instanceof RangeError?"R": "?";
                    r += `${e}`
                  }
                  return r
                }""")).isEqualTo("fRRangeError: a");
    }
}
