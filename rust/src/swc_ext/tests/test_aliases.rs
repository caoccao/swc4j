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

//! Aliases such as `import V = F.x`, where a computed member of `F` can have
//! the name of a type. TypeScript 5.9 gave the expected results.

use swc_ext::*;

fn transpile(code: &str) -> String {
  let params = ParseParams::new(
    ModuleSpecifier::parse("file:///a.ts").unwrap(),
    code.to_owned(),
    MediaType::TypeScript,
  );
  let parsed = parse(params, ParseMode::Program, |program, _| program).unwrap();
  let emit = EmitOptions {
    inline_sources: false,
    remove_comments: true,
    source_map: SourceMapOption::None,
  };
  match parsed.transpile(&Default::default(), &emit) {
    Ok(emitted) => emitted.text,
    Err(error) => format!("error: {error}"),
  }
}

fn export(code: &str, name: &str) -> String {
  transpile(&format!(
    "{code} namespace F {{export interface {name} {{}}}} import V = F.{name}; export = V;"
  ))
}

/// Each row has some code, the name of a type in the namespace, and whether the code declares a member with this name.
fn check_aliases(rows: &[(&str, &str, bool)]) {
  for (code, name, is_value) in rows {
    let js = export(code, name);
    let is_expected = if *is_value {
      js.ends_with(&format!("const V = F.{name};\nmodule.exports = V;\n"))
    } else {
      !js.contains(&format!("F.{name}")) && !js.contains("module.exports")
    };
    assert!(is_expected, "{code} {name} {is_value}\n{js}");
  }
}

#[test]
fn test_alias_keys_with_union_and_intersection_types() {
  check_aliases(&[
    (r#"const k = "x" as "x" | never; class F {static [k]() {}}"#, "x", true),
    (r#"const k = "x" as never | "x"; class F {static [k]() {}}"#, "x", true),
    (
      r#"type N = never; const k = "x" as "x" | N; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (r#"const k = "x" as "x" | "z"; class F {static [k]() {}}"#, "x", false),
    (
      r#"const k = "name" as "name" & string; class F {static [k]() {}}"#,
      "name",
      true,
    ),
    (
      r#"const k = "x" as "x" & string; class F {static [k]() {}}"#,
      "z",
      false,
    ),
    (
      r#"const k = "x" as ("x" | "z") & "x"; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (r#"const k = "x" as "x" & {}; class F {static [k]() {}}"#, "x", true),
    (
      r#"const k = "x" as "x" & {brand: 1}; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = "x" as Extract<"x" | "z", "x">; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = "x" as Extract<"x" | "z", "x">; class F {static [k]() {}}"#,
      "z",
      false,
    ),
    (
      r#"const k = "x" as Exclude<"x" | "z", "z">; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = Object.keys({x: 1})[0]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"enum E {a = "x"} const k = Math.random() ? E.a : "x" as const; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"enum E {a = "x"} enum T {a = "x"} const k = Math.random() ? E.a : T.a; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"enum E {a = "x", b = "x"} const k = Math.random() ? E.a : E.b; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"enum E {a = "x"} const k = null! as E.a & string; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"declare const o: {k: "x"; q: "x"} & {t: 1} & {q: "x"}; const {k} = o; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"declare const o: {k: "x"; q: "x"} & {t: 1} & {q: "z"}; const {k = "z"} = o; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"declare const o: {k: "x"; q: "x"} & {t: 1} & {q: "z"}; const {k = "z"} = o; class F {static [k]() {}}"#,
      "z",
      true,
    ),
    (
      r#"interface A {k: "x"; q: "x"} interface B extends A {t: 1} declare const o: B & {q: "z"}; const {k = "z"} = o; class F {static [k]() {}}"#,
      "z",
      true,
    ),
    (
      r#"declare const o: {k: "x"; q: number} & {q: "z"}; const {k = "z"} = o; class F {static [k]() {}}"#,
      "z",
      true,
    ),
    (
      r#"declare const o: {k: "x"; q: never} & {q: "z"}; const {k} = o; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"declare const o: {k: "x"; q: string} & {q: number}; const {k} = o; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"declare const o: {k: "x"; q: object} & {q: "z"}; const {k = "z"} = o; class F {static [k]() {}}"#,
      "z",
      true,
    ),
    (
      r#"declare const o: {k: "x"; q: () => 1} & {q: "z"}; const {k} = o; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"declare const o: Partial<{k: "x"} | {k: "x"; t: 1}>; const k = o.k!; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"declare const o: {k: "x"; q: {a: 1}} & {q: {a: 2}} & {q: "z"}; const {k} = o; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"declare const o: {k: "x"; q: 1} & {q: 2; r: any} & {r: 1}; const {k = "z"} = o; class F {static [k]() {}}"#,
      "z",
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_with_keyof() {
  check_aliases(&[
    (
      r#"const k = "x" as keyof {set x(a: number)}; function F() {} F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"const k = "x" as keyof {get x(): number; set x(a: number)}; function F() {} F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"const k = "x" as keyof {x: number; set z(v: number)}; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = "x" as keyof {x: number; [Symbol.iterator](): Iterator<number>}; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = "x" as keyof {x: number; [Symbol.iterator](): Iterator<number>} & string; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"interface P {x: 1} interface I extends P {} const k = "x" as keyof I; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = "x" as keyof Pick<{x: 1; z: 2}, "x">; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = "x" as keyof ({x: 1} | {x: 2; z: 3}); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"class C {x = 1; private z = 2} const k = "x" as keyof C; class F {static [k]() {}}"#,
      "x",
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_from_lists() {
  check_aliases(&[
    (
      r#"const k = (["x"] as const).slice()[0]; function F() {} F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"const k = (["x"] as const).slice()[0]; class F {static [k] = 42}"#,
      "x",
      true,
    ),
    (
      r#"const k = (["x", "z"] as const).slice()[0]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (r#"const k = (["x"] as const)[0]; class F {static [k]() {}}"#, "x", true),
    (
      r#"const k = (["a"] as const).map(a => "x" as const)[0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = (["a"] as const).map(a => "x")[0]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = (["x", "z"] as const).find(a => a === "x")!; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = [...new Set(["x"] as const)][0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = Object.values({a: "x"} as const)[0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_with_generic_types() {
  check_aliases(&[
    (
      r#"type G<T, U = T> = U; const k: G<"x"> = "x"; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type G<T, U = T> = U; const k: G<"x"> = "x"; class F {static [k]() {}}"#,
      "z",
      false,
    ),
    (
      r#"type G<T, U = T, V = U> = {k: V}; const k: G<"x">["k"] = "x"; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type G<T, U = T> = U; const k: G<"x", "z"> = "z"; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"type G<T> = {f(): T}; const o: G<"x"> = {f() {return "x"}}; const k = o.f(); class F {static [k]() {}}"#,
      "z",
      false,
    ),
    (
      r#"type G<T> = {f(): T}; const p: G<"z"> = null!, o: G<"x"> = null!; p.f(); const k = o.f(); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"interface G<T> {k: T} const k = (null! as G<"x">).k; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"class G<T> {k!: T} const k = new G<"x">().k; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type D<A> = A extends {k: infer U} ? U : never; const k = null! as D<{k: "x"}>; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type D<A> = A extends "z" ? never : A; const k = null! as D<"x" | "z">; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = null! as {[K in "a"]: "x"}["a"]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_from_functions() {
  check_aliases(&[
    (
      r#"function f() {const v = "x"; return v;} const k = f(); class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"function f() {return "x" as const;} const k = f(); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"function f() {const v = "x" as const; return v;} const k = f(); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"function f() {if (Math.random()) return "x" as const;} const k = f()!; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"function id<T>(t: T): T {return t} const k = id("x"); class F {static [k]() {}}"#,
      "z",
      false,
    ),
    (
      r#"function id<T>(t: T): T {return t} const k = id("x"); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"function id<T>(t: T): T {return t} let k = id("x"); class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"function id<T extends string>(t: T[]): T {return t[0]} const k = id(["x"]); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"function f(x: 1): "x"; function f(x: 2): "z"; function f(x: any): any {} const k = f(1); class F {static [k]() {}}"#,
      "z",
      false,
    ),
    (
      r#"function f(x: 1): "x"; function f(x: 2): "z"; function f(x: any): any {} const k = f(2); class F {static [k]() {}}"#,
      "z",
      true,
    ),
    (
      r#"function f(x: number): "x"; function f(x: 2): "z"; function f(x: any): any {} const k = f(2); class F {static [k]() {}}"#,
      "x",
      false,
    ),
  ]);
}

#[test]
fn test_alias_keys_after_assignments() {
  check_aliases(&[
    (
      r#"let k: "x" | "z" = "z"; enum E {n = (k = "x", 1)} function F() {} F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"let k: "x" | "z" = "z"; enum E {n = (k = "x", 1)} function F() {} F[k] = 42;"#,
      "z",
      false,
    ),
    (
      r#"let k: "x" | "z" = "z"; class C {static a = k = "x"} function F() {} F[k] = 42;"#,
      "x",
      false,
    ),
    (
      r#"let k: "x" | "z" = "z"; class C {static a = k = "x"} function F() {} F[k] = 42;"#,
      "z",
      true,
    ),
    (
      r#"let k: "x" | "z" = "z"; class C {[k = "x"]() {}} function F() {} F[k] = 42;"#,
      "x",
      false,
    ),
    (
      r#"let k: "x" | "z" = "z"; class C {static {k = "x"}} function F() {} F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"let k: "x" | "z" = "z"; class C {static {k = "x"}} function F() {} F[k] = 42;"#,
      "z",
      false,
    ),
    (r#"let k: "x" | "z" = "x"; class F {static [k] = 42}"#, "x", false),
    (r#"let k: "x" | "z" = "x"; class F {static [k] = 42}"#, "z", false),
    (
      r#"let k: "x" | "z" = "z"; (() => {k = "x"; return 1})(); function F() {} F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"let k: "x" | "z" = "z"; (() => {k = "x"; return 1})(); function F() {} F[k] = 42;"#,
      "z",
      false,
    ),
    (
      r#"let k: "x" | "z" = "z"; (() => {if (Math.random()) {k = "x"; return} k = "x"})(); function F() {} F[k] = 42;"#,
      "z",
      false,
    ),
    (
      r#"let k: "x" | "z" = "z"; switch (1) {case 1: k = "x"; break} function F() {} F[k] = 42;"#,
      "z",
      false,
    ),
    (
      r#"let k: "x" | "z" = "z"; switch (1) {case 1: k = "x"; break} function F() {} F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"let k: "x" | "z" = "z"; while (false) {k = "x"} function F() {} F[k] = 42;"#,
      "x",
      false,
    ),
    (
      r#"let k: "x" | "z" = "z"; while (false) {k = "x"} function F() {} F[k] = 42;"#,
      "z",
      true,
    ),
    (
      r#"let k: "x" | "z" = "z"; do {k = "x"} while (false) function F() {} F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"let k: "x" | "z" = "z"; try {} finally {k = "x"} function F() {} F[k] = 42;"#,
      "z",
      false,
    ),
    (
      r#"let k: "x" | "z" = "z"; try {} finally {k = "x"} function F() {} F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"let k: "x" | "z" = "z"; try {k = "x"} finally {} function F() {} F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"declare const c: any; let j: "x" | "z" = "z", k: "x" | "z" = "x"; while (c) {j = k; k = "z"} const l = j; function F() {} if (k === "x") F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"declare const c: any; let k: "x" | "z" = "z"; if (c) {k = "x"; throw 1} const l = 1; function F() {} F[k] = 42;"#,
      "z",
      true,
    ),
    (
      r#"declare const c: any; let k: "x" | "z" = "z"; if (c) {k = "x"; throw 1} const l = 1; function F() {} F[k] = 42;"#,
      "x",
      false,
    ),
    (
      r#"let k: "x" | "z" = "x", j: "x" | "z" = "x"; for (const i of [1]) {k = j; j = "z"} if (k === "z") F[k] = 42; function F() {}"#,
      "z",
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_with_type_guards() {
  check_aliases(&[
    (
      r#"function is(v: string): v is "x" {return true} declare const k: string; function F() {} if (is(k)) F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"function must(v: string): asserts v is "x" {} declare const k: string; function F() {} must(k); F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"function die(): never {throw 1} let k: "x" | "z" = "z"; if (Math.random()) k = "x"; else die(); function F() {} F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"declare const k: "x" | "z"; const c = k === "x"; function F() {} if (c) F[k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"declare const o: {t: 1; k: "x"} | {t: 2; k: "z"}; function F() {} if (o.t === 1) F[o.k] = 42;"#,
      "x",
      true,
    ),
    (
      r#"let k: "x" | "z" = "z"; const get = () => k; const j = get(); function F() {} F[j] = 42;"#,
      "z",
      true,
    ),
  ]);
}

#[test]
fn test_alias_in_large_file() {
  let repeat = |count: usize, part: &dyn Fn(usize) -> String| (0..count).map(part).collect::<String>();
  // The declarations around a name do not change its type, however many there are.
  for count in [0, 29, 30, 49, 50, 1000] {
    let generics = repeat(count, &|i| format!("const x{i}: T<'x'> = 'x';"));
    let unions = repeat(count, &|i| format!("let x{i}: 'x' | 'z' = 'x';"));
    check_aliases(&[
      (
        &format!("type T<X> = X; {generics} const k: T<'x'> = 'x'; class F {{static [k]() {{}}}}"),
        "z",
        false,
      ),
      (
        &format!("{unions} let k: 'x' | 'z' = 'x'; function F() {{}} F[k] = 42;"),
        "z",
        false,
      ),
      (
        &format!("{unions} let k: 'x' | 'z' = 'x'; function F() {{}} F[k] = 42;"),
        "x",
        true,
      ),
    ]);
  }
  // The order of a hash table does not matter.
  let fields = repeat(150, &|i| format!("p{i}: Id<T>;"));
  let code = format!(
    "type Id<T> = T; type G<T> = {{{fields}}}; const o = {{p0: 'z'}} as G<'z'>; class F {{static [o.p0]() {{}}}}"
  );
  for _ in 0..20 {
    check_aliases(&[(&code, "x", false), (&code, "z", true)]);
  }
  // Each step of these uses the one before it twice, or refers to itself.
  for (code, name) in [
    (
      format!(
        "type A0<T> = {{k: T}}; {} const k = null! as A40<'x'>; class F {{static [k as any]() {{}}}}",
        repeat(40, &|i| format!("type A{}<T> = A{i}<A{i}<T>>;", i + 1))
      ),
      "x",
    ),
    (
      "type R<T> = {next: R<[T]>; k: 'x'}; const o: R<1> = null!; class F {static [o.next.next as any]() {}}".into(),
      "x",
    ),
  ] {
    check_aliases(&[(&code, name, false)]);
  }
  // The variables depend on each other in each loop and in each `finally` block.
  let names = ["a", "b", "c", "d", "e", "f", "g", "h"];
  let shift = |offset: usize| {
    let pairs = names.iter().zip(names.iter().cycle().skip(offset));
    pairs.map(|(a, b)| format!("{a} = {b};")).collect::<String>()
  };
  let mut code = shift(1);
  for depth in 0..12 {
    let (first, second) = (shift(depth % 7 + 1), shift(depth % 5 + 2));
    code = format!(
      "while (q()) {{ {first} if (a === b) continue; try {{ {code} }} finally {{ {second} }} {code2} }}",
      code2 = if depth < 3 { code.as_str() } else { "" }
    );
  }
  let variables = names.map(|name| format!("let {name}: 'x' | 'z' = 'z';")).concat();
  let js = export(
    &format!("declare function q(): any; function F() {{}} {variables} {code} F[a] = 42;"),
    "z",
  );
  // If this is too complex, the generated code looks for the member.
  assert!(js.contains("F.z") && js.contains("module.exports = V;"), "{js}");
  // These took quadratic or exponential time.
  let count = 4000;
  let names = |separator: &str| repeat(count, &|i| format!("k{i}{separator}"));
  let writes = repeat(count, &|i| format!("F[k{i}] = 1;"));
  for (code, name, is_value) in [
    (
      format!(
        "function F() {{}} const [{}] = [{}] as const; {writes}",
        names(","),
        "'z',".repeat(count)
      ),
      "z",
      true,
    ),
    (
      format!(
        "function F() {{}} {} [{}] = [{}]; {writes}",
        repeat(count, &|i| format!("let k{i}: 'x' | 'z' = 'z';")),
        names(","),
        "'x',".repeat(count)
      ),
      "z",
      false,
    ),
    (
      format!(
        "function F() {{}} declare const c: boolean; let k: 'x' | 'z' = 'z'; {} F[k] = 1;",
        "if (c) k = 'x';".repeat(count)
      ),
      "y",
      false,
    ),
    (
      format!(
        "function F() {{}} const list = ['x'] as const; {}",
        "for (const k of list) F[k] = 1;".repeat(count)
      ),
      "x",
      true,
    ),
  ] {
    check_aliases(&[(&code, name, is_value)]);
  }
}

#[test]
fn test_alias_with_unrelated_names() {
  // Only a use of the alias itself shows that it is a value.
  let code = "const k = 'z'; class F {static [k]() {}}";
  for other in [
    "function f(o: {V: number}) {return o.V}",
    "function f(o: {V: number}) {return o?.V}",
    "function f(o: {V: number}) {return o['V']}",
    "function f(V: number) {return V}",
    "function f({V}: {V: number}) {return V}",
    "namespace N {export const V = 1} N.V;",
  ] {
    check_aliases(&[(&format!("{code} {other}"), "caller", false)]);
  }
  // The key is a union, so only the use tells that the member exists.
  let class = "const k = 'x' as 'x' | 'z'; class F {static [k]() {}} namespace F {export interface x {}}";
  for (rest, expected) in [
    ("import V = F.x; export = V?.name;", "module.exports = V?.name;"),
    ("import V = F.x; export = V.length;", "module.exports = V.length;"),
    ("import V = F.x; export = V();", "module.exports = V();"),
    (
      "import V = F.x; import W = V; export = {W};",
      "const W = V;\nmodule.exports = {\n  W\n};",
    ),
    (
      "namespace N {export import V = F.x} function f(o: any) {return o.V} export = N.V.name;",
      "N.V = F.x;",
    ),
    (
      "namespace N {export import V = F.x} export = N['V'].name;",
      "N.V = F.x;",
    ),
    (
      "namespace N {export import V = F.x} const {V} = N; export = V;",
      "N.V = F.x;",
    ),
    ("import V = F.x; export default V?.name;", "export default V?.name;"),
    ("import V = F.x; export default V.length;", "export default V.length;"),
  ] {
    let js = transpile(&format!("{class} {rest}"));
    assert!(js.contains("= F.x;") && js.contains(expected), "{rest}\n{js}");
  }
  for rest in [
    "import V = F.x; export = V;",
    "import V = F.x; export default V;",
    "import V = F.x; export {V};",
    "namespace N {export import V = F.x} function f(o: any) {return o.V}",
  ] {
    let js = transpile(&format!("{class} {rest}"));
    assert!(!js.contains("F.x"), "{rest}\n{js}");
  }
}

#[test]
fn test_alias_with_unknown_names() {
  let import = "import {k} from './k'; class B {static get x() {throw 1}} class F extends B {static [k]() {}} namespace F {export interface x {}}";
  let read = "Object.getOwnPropertyDescriptor(F, \"x\") ? F.x : void 0;";
  // No inherited getter runs.
  for (rest, expected) in [
    ("import V = F.x; export default V;", format!("const V = {read}")),
    ("export import V = F.x;", format!("export const V = {read}")),
    (
      "namespace N {export import V = F.x} import W = N.V; export {W};",
      format!("N.V = {read}"),
    ),
    (
      "namespace N {import V = F.x; export const v = V}",
      "const V = F.x;".into(),
    ),
  ] {
    let js = transpile(&format!("{import} {rest}"));
    assert!(js.contains(&expected), "{rest}\n{js}");
  }
  let js = transpile(&format!("const Object = 1; {import} import V = F.x; export default V;"));
  assert!(
    js.contains("globalThis.Object.getOwnPropertyDescriptor(F, \"x\") ? F.x : void 0;"),
    "{js}"
  );
}
