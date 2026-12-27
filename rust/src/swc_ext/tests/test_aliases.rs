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

//! Aliases such as `import V = F.x`, where a computed member of `F` can have
//! the name of a type. TypeScript 5.9 gave the expected results.

use swc_ext::*;

fn transpile(code: &str) -> String {
  transpile_with(code, &Default::default())
}

fn transpile_with(code: &str, options: &TranspileOptions) -> String {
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
  match parsed.transpile(options, &emit) {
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

/// Each row declares a key `k`, and tells whether its type is the literal type `"x"`. `K` starts a row with a key that has
/// the checked type of a conditional type.
fn check_keys(rows: &[(&str, bool)]) {
  for (code, is_value) in rows {
    let code = match code.strip_prefix("K ") {
      Some(code) => format!("type K = \"x\" extends string ? \"x\" : \"y\"; const x: K = \"x\"; {code}"),
      None => code.to_string(),
    };
    check_aliases(&[(&format!("{code} class F {{static [k]() {{}}}}"), "x", *is_value)]);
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
  assert!(js.contains("\"z\"") && js.contains("module.exports = V;"), "{js}");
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
fn test_alias_keys_from_callbacks() {
  check_aliases(&[
    (
      r#"const k = ["x"].filter(v => v === "x")[0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = ["x"].find(v => v === "x")!; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = ["x"].findLast(v => v === "x")!; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = ["x"].filter((v): boolean => v === "x")[0]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = ["x"].filter(v => v !== "z")[0]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = ["x"].filter(Boolean)[0]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = ["x"].filter(function (v) {return v === "x"})[0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = ["x"].filter(v => {if (v === "x") return true; return false})[0]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = [1].map<"x">(() => "x")[0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = [1].map<string>(() => "x" as const)[0]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = [1].map(() => "x")[0]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = [1].flatMap(() => ["x" as const])[0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = (["x"] as const).reduce((a, b) => a); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = (["x" as "x" | "z"] as const).reduce((a, b) => a); class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = (["x"] as const).reduceRight((a, b) => a); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = ["x"].reduce((a, b) => a, "x" as const); class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = [1].reduce<"x">(a => a, "x"); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = [["x"] as const].flat()[0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = [...(["x"] as const).values()][0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = Array.from([1], () => "x" as const)[0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_from_maps() {
  check_aliases(&[
    (
      r#"const k = new Map([["a", "x"]] as const).get("a")!; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = new Map([["a", "x"]]).get("a")!; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = new Map<string, "x">().get("a")!; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const m: ReadonlyMap<string, "x"> = new Map(); const k = [...m.values()][0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = [...new Map([["x", 1]] as const).keys()][0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = [...new Set<"x">().values()][0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_from_tuple_lengths() {
  check_aliases(&[
    (
      r#"const a = [1] as const; const k = (["z", "x"] as const)[a.length]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const a = [1]; const k = (["z", "x"] as const)[a.length]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = (["x", "z"] as const)[([] as const).length]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const a: [1?] = []; const k = (["x", "z"] as const)[a.length]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const a: [1?] = []; const k = (["x", "x"] as const)[a.length]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const a: [1, ...1[]] = [1]; const k = (["z", "x"] as const)[a.length]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const a = [1] as const; const k = "x" as typeof a.length extends 1 ? "x" : "z"; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = "x" as [1, 2] extends [1] ? "z" : "x"; class F {static [k]() {}}"#,
      "x",
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_from_object_functions() {
  check_aliases(&[
    (
      r#"const k = Object.assign([], ["x"] as const)[0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = Object.assign({}, ["x"] as const)[0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = Object.assign(["z"], ["x"] as const)[0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = Object.assign([], ["x"])[0]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = Object.freeze({a: "x"}).a; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = Object.freeze({a: "x"} satisfies {a: string}).a; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const o = {a: "x"}; const k = Object.freeze(o).a; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k = Object.freeze({a: "x"} satisfies {a: "x" | "z"}).a; class F {static [k]() {}}"#,
      "x",
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_with_open_strings() {
  check_aliases(&[
    (
      r#"const o = {key: "x"} satisfies {key: "x" | (string & {})}; const k = o.key; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const o = {key: "x"} satisfies {key: "x" | string}; const k = o.key; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const o = {key: "x"} satisfies {key: string & {}}; const k = o.key; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"const k: Extract<"x" | (string & {}), "x"> = "x"; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (r#"const k = "x" as "x" & {}; class F {static [k]() {}}"#, "x", true),
    (
      r#"const k = "x" as "x" & (string & {}); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = "x" as "x" | (string & {}); class F {static [k]() {}}"#,
      "x",
      false,
    ),
  ]);
}

#[test]
fn test_alias_keys_with_conditional_types() {
  check_aliases(&[
    (
      r#"type K = "x" extends string ? "x" : "z"; const k: K = "x"; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"type K = "x"; const k: K = "x"; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type K = "a" extends string ? "x" : "z"; const k: K = "x"; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type K = "x" extends "x" ? "x" : "z"; const k: K = "x"; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type K = "x" extends unknown ? "x" : "z"; const k: K = "x"; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type K = "x" extends number ? "z" : "x"; const k: K = "x"; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type K = ["x"] extends [string] ? "x" : "z"; const k: K = "x"; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"type K = "x" extends string ? {k: "x"} : 1; const o: K = {k: "x"}; const k = o.k; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"type K<T> = T extends string ? T : never; const k: K<"x"> = "x"; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type K<T> = "x" extends string ? "x" : T; const k: K<1> = "x"; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type K = "x" extends string ? "x" : "z"; const k = "x" as K & string; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"type A = {k: "x"}; type K = A extends object ? A : never; const k = (null! as K).k; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type D<A> = A extends {k: infer U} ? U : "x"; const k = null! as D<1[]>; class F {static [k]() {}}"#,
      "x",
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_with_nested_intersections() {
  check_aliases(&[
    (
      r#"const k = (null! as ({k: "x"; q: 1} & {q: 2}) & {q: never}).k; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = (null! as {q: never} & ({k: "x"; q: 1} & {q: 2})).k; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"const k = (null! as {k: "x"; q: 1} & {q: 2} & {q: never}).k; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type I = {k: "x"; q: 1} & {q: 2}; const k = (null! as I & {q: never}).k; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type I<T> = {k: T; q: 1} & {q: 2}; const k = (null! as I<"x"> & {q: never}).k; class F {static [k]() {}}"#,
      "x",
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_from_generic_calls() {
  check_aliases(&[
    (
      r#"type I<T> = T; function id<T>(v: T): I<T> {return v} const k = id("x"); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type I<T> = T; function id<T>(v: T): I<T> {return v} const k = id(id("x")); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type I<T> = T; type J<T> = I<I<T>>; function id<T>(v: T): J<T> {return v} const k = id("x"); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"type L<T> = T[]; function f<T>(v: T): L<T> {return [v]} const k = f("x")[0]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"type C<T> = T extends string ? T : never; function f<T>(v: T): C<T> {return v as any} const k = f("x"); class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"function f<T>(v: T): Exclude<T, 1> {return v as any} const k = f("x"); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"function f<T>(v: T): NonNullable<T> {return v!} const k = f("x"); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"function f<T, const U = 0>(v: T): T[] {return [v]} const k = f("x")[0]; class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"function f<const T, U = 0>(v: T): T[] {return [v]} const k = f("x")[0]; class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"function f<const T, U>(v: {a: T; b: U}): U {return v.b} const k = f({a: "z", b: "x"}); class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"function f<const T, U>(v: {a: T; b: U}): T {return v.a} const k = f({a: "x", b: "z"}); class F {static [k]() {}}"#,
      "x",
      true,
    ),
    (
      r#"function f<const T>(v: {a: T}): T {return v.a} const s = "x"; const k = f({a: s}); class F {static [k]() {}}"#,
      "x",
      false,
    ),
    (
      r#"function f<T extends "x" | "z">(v: {a: T}): T {return v.a} let k = f({a: "x"}) satisfies string; class F {static [k]() {}}"#,
      "x",
      true,
    ),
  ]);
}

#[test]
fn test_alias_with_unknown_names() {
  let import = "import {k} from './k'; class B {static get x() {throw 1}} class F extends B {static [k]() {}} namespace F {export interface x {}}";
  let own = |name: &str| format!("Object.getOwnPropertyDescriptor(_object, \"{name}\")");
  let read = |object: &str, name: &str| format!("((_object)=>{} ? _object.{name} : void 0)({object});", own(name));
  // No inherited getter runs. An ES module has to export something.
  for (rest, expected) in [
    (
      "import V = F.x; export default V;",
      format!("const V = {}", read("F", "x")),
    ),
    ("export import V = F.x;", format!("export const V = {}", read("F", "x"))),
    (
      "namespace N {export import V = F.x} import W = N.V; export {W};",
      format!("const _object = F;\n    if ({}) N.V = _object.x;", own("x")),
    ),
    (
      "namespace N {export import V = F.x} import W = N.V; export {W};",
      format!("const W = {}", read("N", "V")),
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
  assert!(js.contains(&format!("(_object)=>globalThis.{} ?", own("x"))), "{js}");
}

#[test]
fn test_alias_with_unknown_names_in_commonjs() {
  let class = "import m = require('m'); class F {static [m.k]() {}} namespace F {export interface x {}}";
  let own = "_object = F, _own = Object.getOwnPropertyDescriptor(_object, \"x\"), V = _own ? _object.x : void 0;";
  // The export depends on the property, not on its value.
  for (rest, expected) in [
    (
      "import V = F.x; export = V;",
      format!("const {own}\nif (_own) module.exports = V;"),
    ),
    (
      "export import V = F.x;",
      format!("const {own}\nif (_own) exports.V = V;"),
    ),
    (
      "eval('V'); import V = F.x; export = V;",
      format!("var {own}\nif (_own) module.exports = V;"),
    ),
    (
      "const _own = 1; import V = F.x; export = V;",
      "if (_own1) module.exports = V;".into(),
    ),
  ] {
    let js = transpile(&format!("{class} {rest}"));
    assert!(js.contains(&expected), "{rest}\n{js}");
  }
  let js = transpile(&format!("{class} export import __proto__ = F.x;"));
  assert!(
    js.contains("if (_own) Object.defineProperty(exports, \"__proto__\""),
    "{js}"
  );
  // A getter can return another object each time, so the object is only read once.
  let class = class
    .replace("namespace F", "export namespace F")
    .replace("class F", "namespace A {export class F")
    + "}";
  for (rest, expected) in [
    (
      "import V = A.F.x; export = V;",
      "const _object = A.F, _own = Object.getOwnPropertyDescriptor(_object, \"x\"), V = _own ? _object.x : void 0;",
    ),
    (
      "namespace N {export import V = A.F.x} export = N;",
      "const _object = A.F;\n    if (Object.getOwnPropertyDescriptor(_object, \"x\")) N.V = _object.x;",
    ),
  ] {
    let js = transpile(&format!("{class} {rest}"));
    assert!(js.contains(expected), "{rest}\n{js}");
  }
  let js = transpile(
    "import {k} from './k'; namespace A {export class F {static [k]() {}} export namespace F {export interface x {}}} import V = A.F.x; export {V};",
  );
  assert!(
    js.contains("const V = ((_object)=>Object.getOwnPropertyDescriptor(_object, \"x\") ? _object.x : void 0)(A.F);"),
    "{js}"
  );
}

#[test]
fn test_alias_keys_with_inferred_type_guards() {
  check_keys(&[
    (r#"const k = ["x"].filter(v => v && v === "x")[0];"#, false),
    (r#"const k = ["x"].filter(v => !!v && v === "x")[0];"#, true),
    (r#"const k = ["x"].filter(v => v === "x")[0];"#, true),
    (r#"const k = ["x"].filter((v): boolean => v === "x")[0];"#, false),
    (r#"const k = ["x"].filter((v): v is "x" => v === "x")[0];"#, true),
    (r#"const k = ["x"].find(v => v && v === "x")!;"#, false),
    (
      r#"const k = (["x", "y"] as ("x" | "y")[]).filter(v => v && v === "x")[0];"#,
      true,
    ),
    (
      r#"const k = ["x", null].filter(v => v !== null && v === "x")[0];"#,
      true,
    ),
    (
      r#"const k = ["x", 1].filter(v => typeof v === "string" && v === "x")[0];"#,
      true,
    ),
    (r#"const k = ["x"].filter(v => v === "x" || v === "x")[0];"#, true),
    (r#"const k = ["x"].filter(v => v === "x" ? true : false)[0];"#, false),
    (r#"const k = ["x"].filter(v => v === "x" ? 1 : 0)[0];"#, false),
    (r#"const k = ["x"].filter(v => !(v !== "x"))[0];"#, true),
    (
      r#"function g(v: string) { return v && v === "x"; } declare const s: string; const k = g(s) ? s : 1;"#,
      false,
    ),
    (
      r#"function g(v: string) { return v === "x"; } declare const s: string; const k = g(s) ? s : 1;"#,
      false,
    ),
    (
      r#"function g(a: string, v: string) { return a === "z" && v === "x"; } declare const s: string; const k = g("z", s) ? s : 1;"#,
      false,
    ),
    (
      r#"function g(a: string, v: string) { return v === "x"; } declare const s: string; const k = g("z", s) ? s : 1;"#,
      false,
    ),
    (r#"const k = ["x"].filter(v => (v === "x") as boolean)[0];"#, false),
    (r#"const k = ["x"].filter(v => (v === "x")!)[0];"#, true),
    (
      r#"const k = ["x"].filter(function (v) { return v && v === "x"; })[0];"#,
      false,
    ),
    (
      r#"const k = (["x", ""] as const).filter(v => v && v === "x")[0];"#,
      false,
    ),
    (r#"const k = (["x", "y"] as const).filter(v => v !== "y")[0];"#, true),
    (
      r#"function g(a: boolean, v: string) { return a && v === "x"; } declare const s: string; const k = g(true, s) ? s : 1;"#,
      false,
    ),
    (
      r#"function g(a: "z" | "y", v: "x" | "q") { return a === "z" && v === "x"; } declare const s: "x" | "q"; const k = g("z", s) ? s : 1;"#,
      false,
    ),
    (
      r#"const g = (v: "x" | "z") => { return v === "x"; }; declare const s: "x" | "z"; const k = g(s) ? s : 1;"#,
      false,
    ),
    (
      r#"const g = (v: "x" | "z") => { if (v === "x") return true; return false; }; declare const s: "x" | "z"; const k = g(s) ? s : 1;"#,
      false,
    ),
    (r#"const k = [`x`].filter(v => v === "x")[0];"#, true),
    (r#"let k = [`x`].filter(v => v === "x")[0];"#, true),
    (r#"let k = ["x"].filter(v => v === "x")[0];"#, true),
    (r#"const a = [`x`]; const k = a.filter(v => v === "x")[0];"#, true),
    (r#"const k = [`x`].find(v => v === "x")!;"#, true),
  ]);
}

#[test]
fn test_alias_keys_with_flattened_lists() {
  check_keys(&[
    (r#"K const k = [x].flat()[0];"#, true),
    (r#"K const k = [x].flatMap(v => [v])[0];"#, true),
    (r#"K const k = [x].flatMap(v => v)[0];"#, true),
    (r#"K const k = [[x]].flat()[0];"#, true),
    (r#"K const k = [[x]].flat(1)[0];"#, true),
    (r#"K const k = [[x], x].flat()[0];"#, true),
    (r#"K const k = x;"#, false),
    (r#"K const k = [x][0];"#, false),
    (r#"K const k = [x].concat([x])[0];"#, false),
    (r#"K const k = [x].slice()[0];"#, false),
    (r#"K const k = [x].at(0)!;"#, false),
    (r#"K const k = [x].find(v => v)!;"#, false),
    (r#"K const k = [x].filter(v => v)[0];"#, false),
    (r#"const x = "x" as string & {}; const k = [x].flat()[0];"#, false),
    (r#"const k = ["x" as "x" | (string & {})].flat()[0];"#, false),
    (r#"const k = [["x" as const]].flat()[0];"#, true),
    (r#"const k = [["x" as const, 1 as const]].flat()[0];"#, false),
    (r#"const k = [[["x" as const]]].flat()[0][0];"#, true),
    (r#"const k = ["x" as const, ["x" as const]].flat()[0];"#, true),
  ]);
}

#[test]
fn test_alias_keys_with_callbacks_and_checked_types() {
  check_keys(&[
    (r#"K const k = Array.from([x], v => v)[0];"#, false),
    (r#"K const k = Array.from([x])[0];"#, false),
    (r#"K const k = [x].map(v => v)[0];"#, true),
    (r#"K const k = [x].map((v): K => v)[0];"#, false),
    (r#"K const k = Array.from([x], (v): K => v)[0];"#, false),
    (r#"K const k = Array.from([1], () => x)[0];"#, false),
    (r#"K const k = [1].map(() => x)[0];"#, false),
    (r#"K const k = [1].map(v => x)[0];"#, false),
    (r#"K const k = Array.from([x], v => { return v; })[0];"#, false),
    (r#"K const k = Array.from([x], (v, i) => v)[0];"#, false),
    (r#"K const k = Array.from([x], v => [v])[0][0];"#, false),
    (r#"K const k = [x].map(v => [v])[0][0];"#, true),
    (r#"K const k = Array.from(new Set([x]), v => v)[0];"#, false),
    (r#"K const k = Array.from([x], (v: K) => v)[0];"#, false),
    (r#"K const k = Array.from([{ a: x }], v => v.a)[0];"#, false),
    (r#"K const k = [{ a: x }].map(v => v.a)[0];"#, false),
    (
      r#"K function m<U>(f: () => U): U { return f(); } const k = m(() => x);"#,
      false,
    ),
    (r#"K function m<T>(a: T): T { return a; } const k = m(x);"#, false),
    (r#"K const f = () => x; const k = f();"#, false),
    (r#"const k = Array.from(["x"], v => v)[0];"#, false),
    (r#"const k = Array.from(["x" as const], v => v)[0];"#, true),
    (r#"const k = Array.from(["x"] as const, v => v)[0];"#, true),
    (r#"const k = Array.from([1], () => "x" as const)[0];"#, true),
    (r#"const k = Array.from([1], () => "x")[0];"#, false),
    (r#"const k = Array.from({ length: 1 }, () => "x" as const)[0];"#, true),
    (
      r#"const k = Array.from({ length: 1 }, (_, i) => "x" as const)[0];"#,
      true,
    ),
    (r#"K const k = [1].flatMap(() => [x])[0];"#, false),
    (r#"K const k = [1].flatMap(() => x)[0];"#, true),
    (r#"K const k = [[x]].map(v => v[0])[0];"#, true),
    (r#"K const k = [[x] as [K]].map(v => v[0])[0];"#, true),
    (r#"K const k = [[x] as [K]].map(([v]) => v)[0];"#, true),
    (r#"K const k = [[[x]]].map(v => v[0][0])[0];"#, true),
    (r#"K const k = [x].filter(v => v === "x")[0];"#, false),
    (r#"K const k = [x].reduce((a, b) => b);"#, false),
    (r#"K const k = [x].reduce((a, b) => b, x);"#, false),
    (r#"K const k = [x].reduce((a, b) => b, "x" as const);"#, false),
    (r#"K const k = [x].map((v, i, a) => a[0])[0];"#, true),
    (r#"K const k = [x].map((v: K) => v)[0];"#, false),
    (r#"K const k = [x, null].map(v => v!)[0];"#, true),
    (r#"K const k = [x].map(v => ({ a: v }))[0].a;"#, true),
    (r#"K const k = [x].map(v => v).map(v => v)[0];"#, true),
    (r#"K const k = [1].map(() => x).map(v => v)[0];"#, true),
    (r#"K const k = [[x]].flatMap(v => v)[0];"#, true),
    (r#"K const k = new Map([["a", x]]).get("a")!;"#, false),
    (r#"K const k = [...new Set([x])][0];"#, false),
  ]);
}

#[test]
fn test_alias_keys_with_limited_type_parameters() {
  check_keys(&[
    (
      r#"function f<T>(s: T): NonNullable<T> { return s!; } const k = [f("x")][0];"#,
      true,
    ),
    (
      r#"function f<T>(s: T): NonNullable<T> { return s!; } const k = f("x");"#,
      true,
    ),
    (
      r#"function f<T>(s: T): NonNullable<T> { return s!; } const k = { k: f("x") }.k;"#,
      true,
    ),
    (
      r#"function f<T>(s: T): NonNullable<T> { return s!; } let k = f("x");"#,
      true,
    ),
    (
      r#"function f<T>(s: T): NonNullable<T> { return s!; } function g<T>(v: T): [T] { return [v]; } const k = g(f("x"))[0];"#,
      true,
    ),
    (
      r#"function f<T>(s: T): T & {} { return s!; } const k = [f("x")][0];"#,
      true,
    ),
    (r#"function f<T>(s: T): T & {} { return s!; } const k = f("x");"#, true),
    (r#"function f<T>(s: T): T { return s; } const k = [f("x")][0];"#, false),
    (r#"function f<T>(s: T): T { return s; } const k = f("x");"#, true),
    (
      r#"function f<T>(s: T): T | undefined { return s; } const k = [f("x")!][0];"#,
      false,
    ),
    (
      r#"function f<T>(s: T): Exclude<T, 1> { return s as any; } const k = [f("x")][0];"#,
      false,
    ),
    (
      r#"function f<T>(s: T): T & string { return s as any; } const k = [f("x")][0];"#,
      true,
    ),
    (
      r#"function f<T>(s: T): T & unknown { return s as any; } const k = [f("x")][0];"#,
      false,
    ),
    (
      r#"function f<T>(s: T): Awaited<T> { return s as any; } const k = [f("x")][0];"#,
      false,
    ),
    (
      r#"function f<T>(s: T): NonNullable<T> | null { return s!; } const k = [f("x")!][0];"#,
      true,
    ),
    (
      r#"function f<T extends string>(s: T): NonNullable<T> { return s!; } const k = [f("x")][0];"#,
      true,
    ),
    (
      r#"type NN<T> = T & {}; function f<T>(s: T): NN<T> { return s!; } const k = [f("x")][0];"#,
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_with_indexed_results() {
  check_keys(&[
    (r#"function f<T>(s: T): [T][0] { return s; } const k = f("x");"#, true),
    (
      r#"function f<T>(s: T): { x: T }["x"] { return s; } const k = f("x");"#,
      true,
    ),
    (
      r#"function f<T, U>(s: T, u: U): [U, T][1] { return s; } const k = f("x", "z");"#,
      true,
    ),
    (
      r#"function f<T, U>(s: T, u: U): [U, T][0] { return u; } const k = f("x", "z");"#,
      false,
    ),
    (
      r#"function f<T>(s: T): T[][number] { return s; } const k = f("x");"#,
      true,
    ),
    (
      r#"function f<T, U>(s: T, u: U): [T, U][number] { return s; } const k = f("x", "x");"#,
      true,
    ),
    (
      r#"function f<T>(s: T): { x?: T }["x"] { return s; } const k = f("x")!;"#,
      true,
    ),
    (
      r#"type P<T> = { x: T }; function f<T>(s: T): P<T>["x"] { return s; } const k = f("x");"#,
      true,
    ),
    (
      r#"type P<T> = [T]; function f<T>(s: T): P<T>[0] { return s; } const k = f("x");"#,
      true,
    ),
    (
      r#"interface P<T> { x: T } function f<T>(s: T): P<T>["x"] { return s; } const k = f("x");"#,
      true,
    ),
    (
      r#"function f<T>(s: T): { x: T[] }["x"] { return [s]; } const k = f("x")[0];"#,
      false,
    ),
    (
      r#"function f<T, K extends "x">(s: T, i: K): { x: T }[K] { return s; } const k = f("x", "x");"#,
      false,
    ),
    (r#"function f<T>(s: T): ([T])[0] { return s; } const k = f("x");"#, true),
    (
      r#"function f<T>(s: T): { a: { x: T } }["a"]["x"] { return s; } const k = f("x");"#,
      true,
    ),
    (
      r#"function f<T>(s: T): Record<"x", T>["x"] { return s; } const k = f("x");"#,
      true,
    ),
    (
      r#"function f<T>(s: { a: T }): { x: T }["x"] { return s.a; } const k = f({ a: "x" });"#,
      false,
    ),
  ]);
}

#[test]
fn test_alias_keys_with_conditional_results() {
  check_keys(&[
    (
      r#"function f<T>(s: T): T extends unknown ? T : never { return s as any; } const k = f("x");"#,
      true,
    ),
    (
      r#"function f<T>(s: T): T extends any ? T : never { return s as any; } const k = f("x");"#,
      true,
    ),
    (
      r#"function f<T>(s: T): T extends string ? T : never { return s as any; } const k = f("x");"#,
      false,
    ),
    (
      r#"function f<T extends string>(s: T): T extends string ? T : never { return s as any; } const k = f("x");"#,
      true,
    ),
    (
      r#"function f<T>(s: T): [T] extends [string] ? T : never { return s as any; } const k = f("x");"#,
      false,
    ),
    (
      r#"function f<T>(s: T): [T] extends [unknown] ? T : never { return s as any; } const k = f("x");"#,
      true,
    ),
    (
      r#"function f<T>(s: T): T extends {} ? T : never { return s as any; } const k = f("x");"#,
      false,
    ),
    (
      r#"function f<T>(s: T): T extends infer U ? U : never { return s as any; } const k = f("x");"#,
      false,
    ),
    (
      r#"function f<T>(s: T): T extends infer U ? T : never { return s as any; } const k = f("x");"#,
      false,
    ),
    (
      r#"function f<T>(s: T): T extends number ? never : T { return s as any; } const k = f("x");"#,
      true,
    ),
    (
      r#"function f<T>(s: T): unknown extends T ? T : T { return s as any; } const k = f("x");"#,
      true,
    ),
    (
      r#"function f<T>(s: T): 1 extends 1 ? T : never { return s as any; } const k = f("x");"#,
      true,
    ),
    (
      r#"type A = unknown; function f<T>(s: T): T extends A ? T : never { return s as any; } const k = f("x");"#,
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_with_conflicting_tuple_lengths() {
  check_keys(&[
    (
      r#"const k = Object.assign(["x"] as const, ["x", "y"] as const)[0];"#,
      false,
    ),
    (r#"const k = Object.assign(["x"] as const, ["x"] as const)[0];"#, true),
    (
      r#"const k = Object.assign(["x"] as const, ["x"] as ["x", "y"?])[0];"#,
      true,
    ),
    (
      r#"const k = Object.assign(["x"] as ["x"], ["x"] as ["x", ..."y"[]])[0];"#,
      true,
    ),
    (r#"const k = (null! as ["x"] & ["x", "y"])[0];"#, false),
    (r#"const k = (null! as ["x"] & ["x", "y"?])[0];"#, true),
    (r#"const k = (null! as ["x"] & "x"[])[0];"#, true),
    (r#"const k = (null! as ["x"] & { length: 2 })[0];"#, false),
    (r#"const k = (null! as ["x"] & { length: 1 })[0];"#, true),
    (
      r#"const k = (null! as ["x", "y"?] & ["x", "y", "z", ...1[]])[0];"#,
      true,
    ),
    (r#"const k = (null! as ["x", "y"?] & { length: 3 })[0];"#, false),
    (r#"const k = (null! as "x"[] & { length: 3 })[0];"#, true),
    (
      r#"enum E { a, b } type T0 = ({ k: "x"; q: { a: "x" } } & { q?: () => 1; r: any }); declare const o: T0 & Partial<({ readonly q: "x"; r: "x" } & T0)> & { q: E.b }; const k = o["k"]!;"#,
      false,
    ),
    (
      r#"enum E { a, b } type T0 = { k: "x"; q: { a: "x" } }; declare const o: T0 & Partial<({ q: "x" } & T0)> & { q: E.b }; const k = o["k"]!;"#,
      false,
    ),
    (
      r#"enum E { a, b } type T0 = { k: "x"; q: { a: "x" } }; declare const o: T0 & { q: "x" & { a: "x" } } & { q: E.b }; const k = o["k"]!;"#,
      false,
    ),
    (
      r#"enum E { a, b } type T0 = { k: "x" }; declare const o: T0 & { q: "x" & { a: "x" } } & { q: E.b }; const k = o["k"]!;"#,
      false,
    ),
    (
      r#"enum E { a, b } type T0 = { k: "x" }; declare const o: T0 & { q?: "x" & { a: "x" } } & { q: E.b }; const k = o["k"]!;"#,
      false,
    ),
    (
      r#"enum E { a, b } type T0 = { k: "x" }; declare const o: T0 & { q: ("x" & { a: "x" }) | undefined } & { q: E.b & { a: "x" } }; const k = o["k"]!;"#,
      true,
    ),
    (
      r#"type T0 = { k: "x" }; declare const o: T0 & { q: "x" & { a: "x" } } & { q: "z" & { a: "x" } }; const k = o["k"]!;"#,
      true,
    ),
    (
      r#"type T0 = { k: "x" }; declare const o: T0 & { q: { a: "x" } } & { q: () => 1 } & { q: "z" & { a: "x" } } & { q: 1 }; const k = o["k"]!;"#,
      false,
    ),
    (
      r#"type T0 = { k: "x" }; declare const o: T0 & { q: (() => 1) & "x" } & { q: "z" }; const k = o["k"]!;"#,
      false,
    ),
    (
      r#"type T0 = { k: "x" }; declare const o: T0 & { q: (() => 1) & { a: 1 } & "x" } & { q: "z" }; const k = o["k"]!;"#,
      false,
    ),
  ]);
}

#[test]
fn test_alias_keys_with_object_values() {
  check_keys(&[
    (
      r#"const data: { a: "x"; [key: string]: string } = { a: "x" }; const k = Object.values(data)[0];"#,
      false,
    ),
    (
      r#"const data: { a: "x"; [key: string]: string } = { a: "x" }; const k = Object.entries(data)[0][1];"#,
      false,
    ),
    (
      r#"const data: { a: "x" } = { a: "x" }; const k = Object.values(data)[0];"#,
      true,
    ),
    (
      r#"const data: { [key: string]: "x" } = { a: "x" }; const k = Object.values(data)[0];"#,
      true,
    ),
    (
      r#"const data: { a: "x"; [key: string]: "x" } = { a: "x" }; const k = Object.values(data)[0];"#,
      true,
    ),
    (
      r#"const data: { a: "x"; [key: number]: string } = { a: "x" }; const k = Object.values(data)[0];"#,
      false,
    ),
    (
      r#"const data: { a: "x"; [key: symbol]: string } = { a: "x" }; const k = Object.values(data)[0];"#,
      true,
    ),
    (
      r#"const data: { a: "x"; [key: symbol]: "z" } = { a: "x" }; const k = Object.entries(data)[0][1];"#,
      true,
    ),
    (
      r#"interface D { a: "x"; } const data: D = { a: "x" }; const k = Object.values(data)[0];"#,
      false,
    ),
    (
      r#"interface D { a: "x"; [key: string]: string } const data: D = { a: "x" }; const k = Object.values(data)[0];"#,
      false,
    ),
    (
      r#"interface D { a: "x"; [key: string]: "x" | "z" } const data: D = { a: "x" }; const k = Object.values(data)[0];"#,
      false,
    ),
    (
      r#"const data: { a: "x"; b?: "x" } = { a: "x" }; const k = Object.values(data)[0];"#,
      true,
    ),
    (
      r#"const data: Record<string, "x"> = { a: "x" }; const k = Object.values(data)[0];"#,
      true,
    ),
    (
      r#"const data: Record<"a", "x"> = { a: "x" }; const k = Object.values(data)[0];"#,
      true,
    ),
    (r#"const k = Object.values({ a: "x" })[0];"#, false),
    (r#"const k = Object.values({ a: "x" } as const)[0];"#, true),
    (r#"const k = Object.values(["x"] as const)[0];"#, true),
    (r#"const k = Object.values("x")[0];"#, false),
    (r#"enum E { a = "x" } const k = Object.values(E)[0];"#, true),
    (
      r#"const data: { a: "x"; [key: `b${string}`]: "z" } = { a: "x" }; const k = Object.values(data)[0];"#,
      false,
    ),
    (
      r#"const data: { a: "x"; [key: symbol]: "z" } = { a: "x" }; const k = data.a;"#,
      true,
    ),
    (
      r#"class C { a: "x" = "x"; } const k = Object.values(new C())[0];"#,
      false,
    ),
    (
      r#"const k = Reflect.get({ a: "x" as const } as { a?: "x" }, "a")!;"#,
      true,
    ),
    (
      r#"const k = Reflect.get({ get a() { return "x" as const; } }, "a");"#,
      true,
    ),
    (r#"const k = Reflect.get(null! as any, "a");"#, false),
    (r#"const k = Reflect.get({ "a": "x" as const }, "a", 1);"#, true),
    (
      r#"const k = Object.values({ a: "x" as const, b: "x" as const })[0];"#,
      true,
    ),
    (r#"const k = Object.values(null! as Partial<{ a: "x" }>)[0];"#, true),
    (
      r#"const k = Object.values(null! as Pick<{ a?: "x"; b: 1 }, "a">)[0];"#,
      true,
    ),
    (r#"const k = Object.values(null! as Required<{ a?: "x" }>)[0];"#, true),
    (r#"const k = Object.values(null! as { [P in "a"]?: "x" })[0];"#, true),
    (r#"enum E { a = 1 } const k = Object.values(E)[0];"#, false),
    (
      r#"class C { static a: "x" = "x"; } const k = Object.values(C)[0];"#,
      false,
    ),
    (r#"const k = Object.values(1)[0];"#, false),
    (r#"const k = Object.values(() => 1)[0];"#, false),
    (
      r#"class C { [n: string]: "x"; } const k = Object.values(new C())[0];"#,
      true,
    ),
    (
      r#"interface A { a: "x" } interface D extends A { [n: string]: "x" } const k = Object.values(null! as D)[0];"#,
      true,
    ),
    (r#"const k = new Array(null! as string | number)[0];"#, false),
    (r#"const k = new Array(undefined)[0];"#, false),
    (r#"const k = new Array(...["x"])[0];"#, false),
    (r#"const k = new Array<"x">()[0];"#, true),
    (r#"enum E { a = 1 } const k = new Array(E.a)[0];"#, false),
    (r#"enum E { a = "x" } const k = new Array(E.a)[0];"#, true),
  ]);
}

/// `Object.values()` leaves `undefined` out of an optional property, unless the property has no other value.
#[test]
fn test_alias_keys_with_optional_values() {
  for value in ["Object.values(o)[0]", "Object.entries(o)[0][1]"] {
    for (properties, is_value) in [
      (r#"a: "x"; b?: undefined"#, false),
      (r#"a: "x"; b?: never"#, false),
      (r#"b?: undefined; a: "x""#, false),
      (r#"a: "x"; b?: "x"; c?: never"#, false),
      (r#"a: "x"; b?: void"#, true),
      (r#"a: "x"; b?: void | undefined"#, true),
      (r#"a: "x"; b?: "x" | void"#, true),
      (r#"a: "x"; b?: "x" | undefined"#, true),
      (r#"a: "x"; b: void"#, false),
      (r#"a: "x"; b: undefined"#, false),
      (r#"a: "x"; b: never"#, true),
      (r#"a: "x"; b?: "y""#, false),
    ] {
      let code = format!("type A = {{ {properties} }}; declare const o: A; const k = {value};");
      check_keys(&[(&code, is_value)]);
    }
  }
  check_keys(&[
    (
      r#"type A = { a: "x"; b?: undefined; c: void }; declare const o: A; const k = Object.values(o)[0] ?? "x";"#,
      true,
    ),
    (
      r#"type A = Partial<{ a: "x"; b: never }>; declare const o: A; const k = Object.values(o)[0];"#,
      false,
    ),
    (
      r#"type A = Required<{ a: "x"; b?: void }>; declare const o: A; const k = Object.values(o)[0];"#,
      true,
    ),
    (
      r#"const o = { a: "x", ...({} as { b?: undefined }) } as const; const k = Object.values(o)[0];"#,
      false,
    ),
    (
      r#"const o = { a: "x", ...({} as { b?: void }) } as const; const k = Object.values(o)[0];"#,
      true,
    ),
    (
      r#"type C = { b?: undefined } extends { b: undefined } ? "y" : "x"; declare const k: C;"#,
      true,
    ),
  ]);
}

/// The value of `void` is `undefined` in conditions, but no other type accepts it.
#[test]
fn test_alias_keys_with_void() {
  for ty in [r#""x" | void"#, r#"void | undefined | "x""#, r#"null | void | "x""#] {
    for value in [
      r#"v ?? "x""#,
      r#"v || "x""#,
      "v!",
      r#"v == null ? "x" : v"#,
      r#"v ? v : "x""#,
      r#"v === "x" ? v : "x""#,
      r#"typeof v === "string" ? v : "x""#,
      r#"(v as NonNullable<typeof v>) ?? "x""#,
    ] {
      check_keys(&[(&format!("declare const v: {ty}; const k = {value};"), true)]);
    }
    check_keys(&[(&format!("declare const v: {ty}; const k = v;"), false)]);
  }
  check_keys(&[
    (
      r#"declare const v: "x" | void; const k = v === undefined ? "x" : v;"#,
      true,
    ),
    (
      r#"declare const v: "x" | void; const k = typeof v === "undefined" ? "x" : v;"#,
      true,
    ),
    (r#"declare const v: "x" | void; const k = v ?? "y";"#, false),
    // This is `T & {}`.
    (
      r#"declare const v: "x" | void; const k = v as NonNullable<typeof v>;"#,
      false,
    ),
    (r#"function f() {} const k = f() ?? "x";"#, true),
    (r#"const k = [1].forEach(() => {}) ?? "x";"#, true),
    (r#"declare const o: { a?: void }; const { a: k = "x" } = o;"#, true),
    (
      r#"type U = { t: "a"; v: "x" } | { t: void; v: "y" }; declare const o: U; const k = o.t ? o.v : "x";"#,
      true,
    ),
    (r#"declare const k: undefined extends void ? "x" : string;"#, true),
    (r#"declare const k: void extends undefined ? string : "x";"#, true),
    (r#"declare const k: void extends unknown ? "x" : string;"#, true),
    (
      r#"declare const k: (() => "y") extends (() => void) ? "x" : string;"#,
      true,
    ),
    (r#"declare const k: Exclude<"x" | void, void>;"#, true),
    (r#"declare const k: Exclude<"x" | void, undefined>;"#, false),
  ]);
}

/// The rules around optional properties and unions of results.
#[test]
fn test_alias_keys_with_optional_properties() {
  let opaque = r#"declare const c: boolean; declare const v: "x" extends string ? "x" : "z";"#;
  for (value, is_value) in [
    (r#"c ? v : "x""#, true),
    (r#"c ? "x" : v"#, true),
    (r#"c ? v : v"#, false),
    (r#"c ? v : "y""#, false),
    (r#"[v, "x" as const][0]"#, true),
    (r#"v || "x""#, false),
  ] {
    check_keys(&[(&format!("{opaque} const k = {value};"), is_value)]);
  }
  for (condition, is_value) in [
    // A type whose properties are all optional needs one of them.
    ("{ b: 1 } extends { a?: 1 }", false),
    ("{ a: 1; b: 1 } extends { a?: 1 }", true),
    ("{} extends { a?: 1 }", true),
    ("{ [K in keyof { a?: 1 }]: 1 } extends { a: 1 }", false),
    ("[any] extends [never]", false),
    (r#"["x"] extends [...a: "y"[]]"#, false),
    (r#"["x"] extends [...a: "y"[], b: "x"]"#, true),
  ] {
    let code = format!(r#"declare const k: {condition} ? "x" : string;"#);
    let js = export(&format!("{code} class F {{static [k]() {{}}}}"), "x");
    // Such a rest element is not compared.
    let is_unknown = js.contains("getOwnPropertyDescriptor");
    assert!(is_unknown || is_value == js.contains("module.exports"), "{code}\n{js}");
  }
  check_keys(&[
    (
      r#"type A = Required<{ a: undefined }>; declare const o: A; const k = o.a || "x";"#,
      true,
    ),
    (
      r#"type A = { a: undefined } & { a?: void }; declare const o: A; const k = o.a === undefined ? "x" : o.a;"#,
      true,
    ),
    (
      r#"declare const v: Exclude<any, unknown>; const k = typeof v === "string" ? v : "x";"#,
      true,
    ),
  ]);
}

/// The marks of a labeled element of a tuple are on its label.
#[test]
fn test_alias_keys_with_tuple_labels() {
  for (types, value, is_value) in [
    ([r#"[a?: "x"]"#, r#"["x"?]"#], "o[0]", false),
    ([r#"[a?: "x"]"#, r#"["x"?]"#], "o[0]!", true),
    ([r#"[a?: "x"]"#, r#"["x"?]"#], r#"o[0] ?? "y""#, false),
    ([r#"[a?: "x"]"#, r#"["x"?]"#], r#"o[0] ?? "x""#, true),
    ([r#"[a: "x", b?: "y"]"#, r#"["x", "y"?]"#], "o[0]", true),
    ([r#"[...a: "x"[]]"#, r#"[..."x"[]]"#], "o[0]", true),
    ([r#"[...a: "x"[]]"#, r#"[..."x"[]]"#], "o[5]", true),
    ([r#"[...a: "x"[]]"#, r#"[..."x"[]]"#], r#"o[0] ?? "y""#, true),
    ([r#"[a: "y", ...b: "x"[]]"#, r#"["y", ..."x"[]]"#], "o[1]", true),
    ([r#"[a: "y", ...b: "x"[]]"#, r#"["y", ..."x"[]]"#], "o[0]", false),
    ([r#"[...a: ["x", "y"]]"#, r#"[...["x", "y"]]"#], "o[0]", true),
    ([r#"[...a: ["x", "y"]]"#, r#"[...["x", "y"]]"#], "o[1]", false),
    (
      [r#"[...a: [b?: "x"], ...c: "x"[]]"#, r#"[...["x"?], ..."x"[]]"#],
      "o[0]!",
      true,
    ),
  ] {
    for ty in types {
      check_keys(&[(
        &format!("type A = {ty}; declare const o: A; const k = {value};"),
        is_value,
      )]);
    }
  }
  for (condition, is_value) in [
    (r#"[] extends [a?: "x"]"#, true),
    (r#"[a?: "x"] extends ["x"]"#, false),
    (r#"["x"] extends [...a: "x"[]]"#, true),
    (r#"[...a: "x"[]] extends "x"[]"#, true),
    (r#"[] extends [...a: "x"[], b: "x"]"#, false),
    (r#"[a?: "x"] extends [(infer P)?] ? P extends "x""#, true),
  ] {
    let is_nested = condition.contains("infer");
    let end = if is_nested {
      r#"? "x" : string : string"#
    } else {
      r#"? "x" : string"#
    };
    check_keys(&[(&format!("declare const k: {condition} {end};"), is_value)]);
  }
}

#[test]
fn test_alias_keys_with_array_constructors() {
  check_keys(&[
    (r#"const k = new Array("x")[0];"#, false),
    (r#"const k = new Array<"x">("x")[0];"#, true),
    (r#"const k = new Array(1)[0];"#, false),
    (r#"const k = new Array("x" as const)[0];"#, true),
    (r#"const k = new Array("x", "x")[0];"#, false),
    (r#"const k = new Array("x" as const, "x" as const)[0];"#, true),
    (r#"const k = new Array()[0];"#, false),
    (r#"const k = Array("x")[0];"#, false),
    (r#"const k = Array("x" as const)[0];"#, true),
    (r#"const k = Array(3)[0];"#, false),
    (r#"const k = Array<"x">(3)[0];"#, true),
    (r#"const k = new Array(["x"] as const)[0][0];"#, true),
    (r#"const k = new Array(3).fill("x")[0];"#, false),
    (r#"const k = new Array<"x">(3).fill("x")[0];"#, true),
    (r#"const k = ["x"][0];"#, false),
    (r#"const k = Array.of("x")[0];"#, false),
    (r#"const k = Array.of("x" as const)[0];"#, true),
    (r#"const k = Array.of<"x">("x")[0];"#, true),
    (r#"const k = Array.from<"x">(["x"])[0];"#, true),
  ]);
}

#[test]
fn test_alias_keys_with_primitives_with_members() {
  check_keys(&[
    (r#"const k = Object.assign({ a: "x" } as const, "z").a;"#, true),
    (r#"const k = Object.assign({ a: "x" } as const, 1).a;"#, true),
    (r#"const k = Object.assign({ a: "x" } as const, true).a;"#, true),
    (
      r#"const k = Object.assign({ a: "x" } as const, "z" as string | { b: 1 }).a;"#,
      true,
    ),
    (
      r#"const k = Object.assign({ a: "x" } as const, "z", { b: 1 }).a;"#,
      true,
    ),
    (
      r#"const k = Object.assign({ a: "x" } as const, "z", { b: "x" } as const).b;"#,
      true,
    ),
    (r#"const k = Object.assign({ a: "x" }, "z").a;"#, false),
    (r#"const k = Object.assign("x", { a: 1 });"#, false),
    (r#"const k = null! as "x" & { a: 1 };"#, false),
    (r#"const k = (null! as string & { a: "x" }).a;"#, true),
    (r#"const k = (null! as number & { a: "x" }).a;"#, true),
    (r#"const k = (null! as "z" & { a: "x" }).a;"#, true),
    (r#"const k = (null! as (string & { a: "x" }) & { b: 1 }).a;"#, true),
    (
      r#"type B = string & { a: "x" }; const k = (null! as B & { b: 1 }).a;"#,
      true,
    ),
    (r#"const k = (null! as string & { a: string }).a;"#, false),
    (r#"const k = (null! as string & { a: "x" }).length;"#, false),
    (
      r#"type B = string & { a: "x" }; const b = null! as B; const k = b ? b.a : "x";"#,
      true,
    ),
    (
      r#"type B = string & { a: "x" }; const b = null! as B | null; const k = b ? b.a : "x";"#,
      true,
    ),
    (
      r#"type B = string & { a: "x" }; const b = null! as B | { a: "x" }; const k = b.a;"#,
      true,
    ),
    (r#"type B = string & { a: "x" }; const { a: k } = null! as B;"#, true),
    (
      r#"type B = string & { b: "x" }; function cs<T>(v: T): T extends string ? T : never { return v as any; } const k = cs(null! as B).b;"#,
      true,
    ),
    (
      r#"type B = string & { b: "x" }; const k = Array(null! as B)[0].b;"#,
      true,
    ),
    (
      r#"type B = string & { b: "x" }; const k = (null! as B extends { b: string } ? "x" : "z");"#,
      true,
    ),
    (
      r#"type B = string & { b: "x" }; const k = (null! as B extends number ? "z" : "x");"#,
      true,
    ),
    (
      r#"type B = string & { b: "x" }; const k = (null! as "x" extends B ? "z" : "x");"#,
      true,
    ),
    (
      r#"type B = string & { b: "x" }; const k = (null! as Extract<B | 1, string>).b;"#,
      true,
    ),
    (
      r#"type B = string & { b: "x" }; const k = (null! as Exclude<B | "x", B>);"#,
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_with_global_functions() {
  check_keys(&[
    (r#"declare const k: ReturnType<typeof String>;"#, false),
    (r#"declare const k: ReturnType<typeof Number>;"#, false),
    (r#"declare const k: ReturnType<typeof Symbol>;"#, false),
    (r#"declare const k: ReturnType<typeof Date>;"#, false),
    (r#"declare const k: ReturnType<typeof parseInt>;"#, false),
    (r#"declare const k: ReturnType<typeof Object.keys>[0];"#, false),
    (r#"declare const k: ReturnType<typeof JSON.stringify>;"#, false),
    (r#"declare const k: ReturnType<typeof encodeURI>;"#, false),
    (r#"const k = Reflect.get({ a: "x" as const }, "a");"#, true),
    (r#"const k = Reflect.get({ a: "z" as const }, "a");"#, false),
    (r#"const k = Reflect.get({ a: "x" }, "a");"#, false),
    (r#"const k = Reflect.get({ a: "x" } as const, "a");"#, true),
    (r#"const k = Reflect.get({ a: "x" as const }, "b");"#, false),
    (r#"const n = "a"; const k = Reflect.get({ a: "x" as const }, n);"#, true),
    (
      r#"const n = "a" as string; const k = Reflect.get({ a: "x" as const }, n);"#,
      false,
    ),
    (
      r#"const n = "a" as "a" | "b"; const k = Reflect.get({ a: "x" as const, b: "x" as const }, n);"#,
      true,
    ),
    (r#"const k = Reflect.get(["x"] as const, 0);"#, true),
    (r#"const k = Reflect.get(["x"] as const, "0");"#, true),
    (
      r#"type K = "x" extends string ? "x" : "y"; const k = Reflect.get({ a: null! as K }, "a");"#,
      false,
    ),
    (
      r#"const k = Reflect.get({ a: "x" as const } as { a: "x"; [n: string]: "x" }, "b");"#,
      true,
    ),
    (
      r#"class C { static a = "x" as const; } const k = Reflect.get(C, "a");"#,
      true,
    ),
    (r#"const k = Reflect.ownKeys({ x: 1 })[0];"#, false),
  ]);
}

#[test]
fn test_alias_keys_with_destructured_parameters() {
  check_keys(&[
    (
      r#"const k = Object.entries({ a: "x" as const }).map(([n, v]) => v)[0];"#,
      true,
    ),
    (r#"const k = [{ a: "x" as const }].map(({ a }) => a)[0];"#, true),
    (r#"const k = [{ a: "x" as const }].map(({ a: b }) => b)[0];"#, true),
    (r#"const k = [{ a: "x" as const }].map(({ a: b = 1 }) => b)[0];"#, false),
    (r#"const k = [["x"] as const].map(([a, ...b]) => a)[0];"#, true),
    (r#"const k = [["z", "x"] as const].map(([a, ...b]) => b[0])[0];"#, true),
    (
      r#"const k = [["x", 1] as const].filter(([a, b]) => b === 1).map(([a]) => a)[0];"#,
      true,
    ),
    (r#"const k = ["x" as const].map((v = "x") => v)[0];"#, true),
    (r#"const k = [["x"]].map(([a]) => a)[0];"#, false),
    (
      r#"const k = [{ a: { b: "x" as const } }].map(({ a: { b } }) => b)[0];"#,
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_with_class_constructors() {
  check_keys(&[
    (
      r#"class Box<T> { constructor(public a: T) {} } const k = new Box("x").a;"#,
      false,
    ),
    (
      r#"class Box<T> { constructor(public a: T) {} } const k = new Box("x" as const).a;"#,
      true,
    ),
    (
      r#"class Box<T> { a: T; constructor(v: T) { this.a = v; } } const k = new Box("x" as const).a;"#,
      true,
    ),
    (
      r#"class Box<T extends string> { constructor(public a: T) {} } const k = new Box("x").a;"#,
      true,
    ),
    (
      r#"class Box<T = "x"> { constructor(public a?: T) {} } const k = new Box().a!;"#,
      true,
    ),
    (r#"class Box<T = "x"> { a!: T; } const k = new Box().a;"#, true),
    (r#"class Box<T> { a!: T; } const k = new Box<"x">().a;"#, true),
    (
      r#"class Box<const T> { constructor(public a: T) {} } const k = new Box("x").a;"#,
      true,
    ),
    (
      r#"class Box<T, U = T> { constructor(public a: T) {} b!: U; } const k = new Box("x" as const).b;"#,
      true,
    ),
    (
      r#"class A<T> { constructor(public a: T) {} } class Box<T> extends A<T> { constructor(v: T) { super(v); } } const k = new Box("x" as const).a;"#,
      true,
    ),
    (
      r#"class Box<T> { constructor(public a: T[]) {} } const k = new Box(["x" as const]).a[0];"#,
      true,
    ),
    (
      r#"class Box<T> { constructor(...a: T[]) {} a!: T; } const k = new Box("x" as const).a;"#,
      true,
    ),
    (
      r#"class Box { constructor(public a: "x") {} } const k = new Box("x").a;"#,
      true,
    ),
  ]);
}

#[test]
fn test_alias_keys_with_rest_parameters() {
  check_keys(&[
    (
      r#"function f<T extends unknown[]>(...v: T): T { return v; } const k = f("x")[0];"#,
      false,
    ),
    (
      r#"function f<T extends unknown[]>(...v: T): T { return v; } const k = f("x" as const, 1)[0];"#,
      true,
    ),
    (
      r#"function f<T extends string[]>(...v: T): T { return v; } const k = f("x")[0];"#,
      true,
    ),
    (
      r#"function f<const T extends unknown[]>(...v: T): T { return v; } const k = f("x")[0];"#,
      true,
    ),
    (
      r#"function f<T extends unknown[]>(a: 1, ...v: T): T { return v; } const k = f(1, "z", "x" as const)[1];"#,
      true,
    ),
    (
      r#"function f<T extends unknown[]>(...v: T): T[number] { return v[0]; } const k = f("x" as const, "x" as const);"#,
      true,
    ),
    (
      r#"function f<T extends ("x" | "z")[]>(...v: T): T { return v; } const k = f("x")[0];"#,
      true,
    ),
  ]);
}

/// The generated code looks for the member if another file declares the type of its key.
#[test]
fn test_aliases_of_unknown_members() {
  let class = "import m = require('m'); class F {static [m.k] = 1} namespace F {export interface x {}}";
  let run = |code: &str| {
    let js = transpile(code);
    assert!(!js.starts_with("error"), "{js}");
    js
  };
  // A proxy can change the variable while the code looks for the property.
  let js = run(&format!("{class} import V = F.x; export = V;"));
  assert!(
    js.contains(
      "const _object = F, _own = Object.getOwnPropertyDescriptor(_object, \"x\"), V = _own ? _object.x : void 0;"
    ),
    "{js}"
  );
  // An alias of an alias has a value only if the first one has.
  let shared = "if (_own = Object.getOwnPropertyDescriptor(_object, \"x\")) N.V = _object.x;";
  for (code, expected) in [
    (
      "namespace N {export import V = F.x; export import W = V} export = N;",
      &["let _own;", shared, "if (_own) N.W = N.V;"][..],
    ),
    (
      "namespace N {export import V = F.x} namespace N {export import W = V; import U = W; export import T = U} export = N;",
      &[
        "let _own;",
        shared,
        "if (_own) N.W = N.V;",
        "const U = _own ? N.W : void 0;",
        "if (_own) N.T = U;",
      ],
    ),
    (
      "import V = F.x; namespace N {export import W = V} export = N;",
      &["V = _own ? _object.x : void 0;", "if (_own) N.W = V;"],
    ),
    (
      "namespace N {import V = F.x; export import W = V} export = N;",
      &[
        "const V = ((_object)=>(_own = Object.getOwnPropertyDescriptor(_object, \"x\")) ? _object.x : void 0)(F);",
        "if (_own) N.W = V;",
      ],
    ),
    (
      "export import V = F.x; export import W = V;",
      &["if (_own) exports.V = V;", "const W = V;", "if (_own) exports.W = W;"],
    ),
  ] {
    let js = run(&format!("{class} {code}"));
    for expected in expected {
      assert!(js.contains(expected), "{code} {expected}\n{js}");
    }
  }
  // An object that is only declared might not exist.
  for (declaration, object, expected) in [
    (
      "declare class A {static [m.k]: 1} namespace A {export interface x {}}",
      "A",
      "const _object = typeof A === \"undefined\" ? void 0 : A, _own = _object && Object.getOwnPropertyDescriptor(_object, \"x\"),",
    ),
    (
      "declare namespace N {class A {static [m.k]: 1} namespace A {interface x {}}}",
      "N.A",
      "const _object = typeof N === \"undefined\" ? void 0 : N.A, _own = _object && Object",
    ),
    (
      "namespace N {export declare class A {static [m.k]: 1} export namespace A {export interface x {}} export const a = 1}",
      "N.A",
      "_own = _object && Object",
    ),
  ] {
    let js = run(&format!(
      "import m = require('m'); {declaration} import V = {object}.x; export = V;"
    ));
    assert!(js.contains(expected), "{js}");
  }
  // Before the class, only the type can be meant. TypeScript reports an error for a value there.
  let class = class.replace("import m = require('m'); ", "");
  for code in [
    format!("import V = F.x; {class} export = V;"),
    format!("namespace N {{export import V = F.x; export import W = V}} {class} export = N;"),
    format!("namespace N {{import V = F.x; {class} export import W = V}} export = N;"),
  ] {
    let js = run(&format!("import m = require('m'); {code}"));
    assert!(!js.contains("getOwnPropertyDescriptor(") && !js.contains("F.x"), "{js}");
  }
  // A function exists before its position.
  let js = run(
    "import m = require('m'); import V = F.x; function F() {} F[m.k] = 1; namespace F {export interface x {}} export = V;",
  );
  assert!(js.contains("getOwnPropertyDescriptor(_object, \"x\")"), "{js}");
  // The program can only use a value like this.
  let js = run(&format!(
    "import m = require('m'); {class} import V = F.x; V(); export = V;"
  ));
  assert!(
    js.contains("const V = F.x;") && js.contains("\nmodule.exports = V;"),
    "{js}"
  );
}

/// The numbers of many variables continue after the last one, and a chain of aliases is read once.
#[test]
fn test_many_aliases_of_unknown_members() {
  let class = "import m = require('m'); const _own = 1, _own2 = 2; class F {static [m.k] = 1} namespace F {export interface x {}}";
  let count = 3000;
  let repeat = |count: usize, item: &dyn Fn(usize) -> String| (0..count).map(item).collect::<String>();
  let js = transpile(&format!(
    "{class} {}",
    repeat(count, &|i| format!("export import X{i} = F.x;"))
  ));
  assert!(
    js.contains("if (_own1) exports.X0 = X0;")
      && js.contains("if (_own3) exports.X1 = X1;")
      && js.contains(&format!(
        "if (_own{}) exports.X{} = X{};",
        count + 1,
        count - 1,
        count - 1
      )),
    "{js}"
  );
  let js = transpile(&format!(
    "{class} export import X0 = F.x; {}",
    repeat(count, &|i| format!("export import X{} = X{i};", i + 1))
  ));
  assert_eq!(js.matches("if (_own1) exports.X").count(), count + 1, "{js}");
}

/// `keyof` tells a number from the string with the same text, although both name the same property.
#[test]
fn test_alias_keys_with_number_keys() {
  check_keys(&[
    (
      r#"const obj = { "0": "x" } as const; const k = Reflect.get(obj, 0);"#,
      false,
    ),
    (
      r#"const obj = { "0": "x" } as const; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"const obj = { 0: "x" } as const; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"const obj = { 0: "x" } as const; const k = Reflect.get(obj, "0");"#,
      false,
    ),
    (
      r#"const obj = { [0]: "x" } as const; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"const obj = { [0]: "x" } as const; const k = Reflect.get(obj, "0");"#,
      false,
    ),
    (
      r#"const obj = { ["0"]: "x" } as const; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"const obj = { ["0"]: "x" } as const; const k = Reflect.get(obj, 0);"#,
      false,
    ),
    (
      r#"const n = 0; const obj = { [n]: "x" } as const; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"const n = 0; const obj = { [n]: "x" } as const; const k = Reflect.get(obj, "0");"#,
      false,
    ),
    (
      r#"const n = "0"; const obj = { [n]: "x" } as const; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"const n = "0"; const obj = { [n]: "x" } as const; const k = Reflect.get(obj, 0);"#,
      false,
    ),
    (
      r#"const obj = { a: "x" } as const; const k = Reflect.get(obj, "a");"#,
      true,
    ),
    (
      r#"const obj = { 1.5: "x" } as const; const k = Reflect.get(obj, 1.5);"#,
      true,
    ),
    (
      r#"const obj = { 1.5: "x" } as const; const k = Reflect.get(obj, "1.5");"#,
      false,
    ),
    (
      r#"const obj = { "1.50": "x" } as const; const k = Reflect.get(obj, "1.50");"#,
      true,
    ),
    (r#"const obj = ["x"] as const; const k = Reflect.get(obj, 0);"#, true),
    (r#"const obj = ["x"] as const; const k = Reflect.get(obj, "0");"#, true),
    (r#"const obj: "x"[] = ["x"]; const k = Reflect.get(obj, 0);"#, true),
    (r#"const obj: "x"[] = ["x"]; const k = Reflect.get(obj, "0");"#, false),
    (
      r#"const obj: { [n: number]: "x" } = ["x"]; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"const obj: { [n: number]: "x" } = ["x"]; const k = Reflect.get(obj, "0");"#,
      false,
    ),
    (
      r#"const obj: { [n: number]: "x" } = ["x"]; const k = Reflect.get(obj, "a");"#,
      false,
    ),
    (
      r#"const obj: { [n: string]: "x" } = { 0: "x" }; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"const obj: { [n: string]: "x" } = { 0: "x" }; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"const obj: Record<number, "x"> = { 0: "x" }; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"const obj: Record<number, "x"> = { 0: "x" }; const k = Reflect.get(obj, "0");"#,
      false,
    ),
    (
      r#"const obj: Record<0, "x"> = { 0: "x" }; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"const obj: Record<0, "x"> = { 0: "x" }; const k = Reflect.get(obj, "0");"#,
      false,
    ),
    (
      r#"const obj: Record<"0", "x"> = { 0: "x" }; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"const obj: Record<"0", "x"> = { 0: "x" }; const k = Reflect.get(obj, 0);"#,
      false,
    ),
    (
      r#"const obj: Record<string, "x"> = { 0: "x" }; const k = Reflect.get(obj, 0);"#,
      false,
    ),
    (
      r#"interface I { 0: "x" } declare const obj: I; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"interface I { 0: "x" } declare const obj: I; const k = Reflect.get(obj, "0");"#,
      false,
    ),
    (
      r#"interface I { "0": "x" } declare const obj: I; const k = Reflect.get(obj, 0);"#,
      false,
    ),
    (
      r#"interface I { "0": "x" } interface J extends I {} declare const obj: J; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"interface I { 0: "x" } interface J extends I {} declare const obj: J; const k = Reflect.get(obj, "0");"#,
      false,
    ),
    (
      r#"interface I { 0: string } interface J extends I { "0": "x" } declare const obj: J; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"interface I { 0: string } interface J extends I { "0": "x" } declare const obj: J; const k = Reflect.get(obj, 0);"#,
      false,
    ),
    (
      r#"class A { 0 = "x" as const } const obj = new A(); const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"class A { 0 = "x" as const } const obj = new A(); const k = Reflect.get(obj, "0");"#,
      false,
    ),
    (
      r#"class A { "0" = "x" as const } const obj = new A(); const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"class A { static 0 = "x" as const } const k = Reflect.get(A, 0);"#,
      true,
    ),
    (
      r#"class A { static 0 = "x" as const } const k = Reflect.get(A, "0");"#,
      false,
    ),
    (
      r#"class A { static a = "x" as const } const k = Reflect.get(A, "a");"#,
      true,
    ),
    (
      r#"const a = { "0": "x" } as const; const obj = { ...a } as const; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"const a = { 0: "z" } as const; const obj = { ...a, "0": "x" } as const; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"const a = { 0: "z" } as const; const obj = { ...a, "0": "x" } as const; const k = Reflect.get(obj, 0);"#,
      false,
    ),
    (
      r#"const obj: Partial<{ 0: "x" }> = { 0: "x" }; const k = Reflect.get(obj, 0)!;"#,
      true,
    ),
    (
      r#"const obj: Pick<{ 0: "x"; 1: "z" }, 0> = { 0: "x" }; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"const obj: Pick<{ 0: "x"; 1: "z" }, 0> = { 0: "x" }; const k = Reflect.get(obj, "0");"#,
      false,
    ),
    (
      r#"const obj: { [K in 0 | 1]: "x" } = ["x", "x"]; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"const obj: { [K in 0 | 1]: "x" } = ["x", "x"]; const k = Reflect.get(obj, "0");"#,
      false,
    ),
    (
      r#"const obj: { [K in "0" | "1"]: "x" } = ["x", "x"]; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"const obj = { "0": "x", "1": "z" } as const; const i = 0 as 0 | "0"; const k = Reflect.get(obj, i);"#,
      false,
    ),
    (
      r#"enum E { a = 0 } const obj = { [E.a]: "x" } as const; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"enum E { a = 0 } const obj = { [E.a]: "x" } as const; const k = Reflect.get(obj, E.a);"#,
      true,
    ),
    (
      r#"enum E { a = 0 } const obj = { [E.a]: "x" } as const; const k = Reflect.get(obj, "0");"#,
      false,
    ),
    (r#"const obj = { "0": "x", a: "z" } as const; const k = obj[0];"#, true),
    (
      r#"type K = keyof { 0: 1 }; const n: K = 0; const a = { 0: "x" } as const; const k = a[n];"#,
      true,
    ),
    (
      r#"type G<T, P> = P extends keyof T ? "x" : "z"; declare const k: G<{ 0: 1 }, 0>;"#,
      true,
    ),
    (
      r#"type G<T, P> = P extends keyof T ? "x" : "z"; declare const k: G<{ 0: 1 }, "0">;"#,
      false,
    ),
    (
      r#"type G<T, P> = P extends keyof T ? "x" : "z"; declare const k: G<{ "0": 1 }, "0">;"#,
      true,
    ),
    (
      r#"type G<T, P> = P extends keyof T ? "x" : "z"; declare const k: G<{ "0": 1 }, 0>;"#,
      false,
    ),
    (
      r#"type G<T, P> = P extends keyof T ? "x" : "z"; declare const k: G<{ [n: number]: 1 }, 0>;"#,
      true,
    ),
    (
      r#"type G<T, P> = P extends keyof T ? "x" : "z"; declare const k: G<{ [n: number]: 1 }, "a">;"#,
      false,
    ),
    (
      r#"type G<T, P> = P extends keyof T ? "x" : "z"; declare const k: G<{ [n: string]: 1 }, "a">;"#,
      true,
    ),
    (
      r#"declare const obj: Record<string | number, "x">; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"declare const obj: Record<string | number, "x">; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"declare const obj: { [K in string]: "x" }; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"declare const obj: { [K in string]: "x" }; const k = Reflect.get(obj, 0);"#,
      false,
    ),
    (
      r#"declare const obj: { [K in keyof { [n: string]: 1 }]: "x" }; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"declare const obj: { 0: "x"; [n: string]: "x" }; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"declare const obj: { "0": "x"; [n: number]: "x" }; const k = Reflect.get(obj, "0");"#,
      true,
    ),
    (
      r#"declare const obj: { "0": "x"; [n: number]: "x" }; const k = Reflect.get(obj, 0);"#,
      true,
    ),
    (
      r#"declare const obj: { a: "x"; [n: number]: "x" }; const k = Reflect.get(obj, "a");"#,
      true,
    ),
    (
      r#"declare const obj: { a: "x"; [n: number]: "x" }; const k = Reflect.get(obj, "b");"#,
      false,
    ),
    (
      r#"type G<T, P> = P extends keyof T ? "x" : "z"; declare const k: G<Record<string, 1>, 0>;"#,
      false,
    ),
    (
      r#"type G<T, P> = P extends keyof T ? "x" : "z"; declare const k: G<Record<string, 1>, "a">;"#,
      true,
    ),
    (
      r#"type K = { [P in keyof { 0: 1 }]: P }[0]; declare const o: { 0: "x" }; declare const i: K; const k = o[i];"#,
      true,
    ),
    (r#"declare const k: `${keyof { x: 1 }}`;"#, true),
    (
      r#"type T = { [P in keyof { 0: 1; 1: 1 } as P extends number ? "x" : "z"]: 1 }; declare const k: keyof T;"#,
      true,
    ),
    (
      r#"type T = { [P in keyof { "0": 1 } as P extends number ? "x" : "z"]: 1 }; declare const k: keyof T;"#,
      false,
    ),
    (r#"enum E { a = "x" } const k = Reflect.get(E, "a");"#, true),
    (r#"const k = Reflect.get("abc" as any, 0);"#, false),
    (r#"const k = Reflect.get([["x"]] as const, 0)[0];"#, true),
    (
      r#"declare const o: { a: "x" } & { b: 1 }; const k = Reflect.get(o, "a");"#,
      true,
    ),
  ]);
}

/// `Object.values()` only knows the types of an index signature for all strings, or of a list.
#[test]
fn test_alias_keys_with_index_signatures() {
  check_keys(&[
    (
      r#"interface A { [n: number]: "x" } const a: A = { 0: "x" }; const k = Object.values(a)[0];"#,
      false,
    ),
    (
      r#"interface A { [n: number]: "x"; length: number } declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    // `any` is no subtype of `number`, so TypeScript takes the other overload.
    (
      r#"interface A { [n: number]: "x"; length: any } declare const a: A; const k = Object.values(a)[0];"#,
      false,
    ),
    (
      r#"interface A { [n: number]: "x"; length: any } declare const a: A; const k = Object.entries(a)[0][1];"#,
      false,
    ),
    (
      r#"interface A { [n: number]: "x"; length?: any } declare const a: A; const k = Object.values(a)[0];"#,
      false,
    ),
    (
      r#"interface B { length: any | number } interface A extends B { [n: number]: "x" } declare const a: A; const k = Object.values(a)[0];"#,
      false,
    ),
    (
      r#"interface A { [s: string]: "x"; length: any } declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"interface A { [n: number]: "x"; length: 1 } declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"interface A { [n: number]: "x"; length: string } declare const a: A; const k = Object.values(a)[0];"#,
      false,
    ),
    (
      r#"interface A { [n: number]: "x"; length?: number } declare const a: A; const k = Object.values(a)[0];"#,
      false,
    ),
    (
      r#"interface A { [n: number]: "x"; readonly length: number; b: "z" } declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"interface L { length: number } interface A extends L { [n: number]: "x" } declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"interface L { [n: number]: "x" } interface A extends L { length: number } declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"interface L { [n: number]: "x" } interface A extends L {} declare const a: A; const k = Object.values(a)[0];"#,
      false,
    ),
    (
      r#"interface A { [n: string]: "x" } declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"interface L { [n: string]: "x" } interface A extends L {} declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"interface A { [n: `data-${string}`]: "x" } declare const a: A; const k = Object.values(a)[0];"#,
      false,
    ),
    (
      r#"interface A { [n: string]: "x"; [m: number]: "x" } declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"interface A { [m: number]: "x"; [n: string]: "x" } declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"interface A { [n: string]: "x" | "z"; [m: number]: "x" } declare const a: A; const k = Object.values(a)[0];"#,
      false,
    ),
    (
      r#"interface A { [n: symbol]: "x" } declare const a: A; const k = Object.values(a)[0];"#,
      false,
    ),
    (
      r#"interface A { [n: string | number]: "x" } declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"type S = string; interface A { [n: S]: "x" } declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"type S = number; interface A { [n: S]: "x" } declare const a: A; const k = Object.values(a)[0];"#,
      false,
    ),
    (
      r#"type A = { [n: number]: "x" }; declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"type A = { [n: `data-${string}`]: "x" }; declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"type A = { [n: number]: "x"; b: "x" }; declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"type A = { [n: number]: "x"; length: number }; declare const a: A; const k = Object.values(a)[0];"#,
      false,
    ),
    (
      r#"class A { [n: number]: "x" } declare const a: A; const k = Object.values(a)[0];"#,
      false,
    ),
    (
      r#"class A { [n: string]: "x" } declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"class A { [n: number]: "x"; length = 1 } declare const a: A; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"interface A { [n: number]: "x" } const a: A = { 0: "x" }; const k = Object.entries(a)[0][1];"#,
      false,
    ),
    (
      r#"interface A { [n: string]: "x" } const a: A = { 0: "x" }; const k = Object.entries(a)[0][1];"#,
      true,
    ),
    (
      r#"interface A { [n: number]: "x"; length: number } declare const a: A; const k = Object.entries(a)[0][1];"#,
      true,
    ),
    (
      r#"interface A { [n: `d-${string}`]: "x" } declare const a: A; const k = Object.entries(a)[0][1];"#,
      false,
    ),
    (
      r#"declare const a: Record<number, "x">; const k = Object.values(a)[0];"#,
      true,
    ),
    (
      r#"declare const a: Record<string, "x">; const k = Object.values(a)[0];"#,
      true,
    ),
  ]);
}

/// The decorators of a class change its code, but not its names and its members.
#[test]
fn test_aliases_of_decorated_classes() {
  let options = TranspileOptions {
    decorators: DecoratorsTranspileOption::Ecma,
    ..Default::default()
  };
  for (code, is_value) in [
    ("class F { @d() static x = 42; }", true),
    ("const k = \"x\"; class F { @d static [k] = 42; }", true),
    ("const k = \"x\"; class F { @d() static accessor [k] = 42; }", true),
    ("class F { @d() static \"x\"() {} }", true),
    ("@d class F { static x = 42; }", true),
    ("@d class F { static #x = 1; static get x() { return this.#x; } }", true),
    ("@d class F { static y = 42; }", false),
    ("@d class F { @d x = 42; }", false),
    ("class F { @d [(d, \"x\")] = 42; }", false),
  ] {
    let code = format!("{code} namespace F {{ export interface x {{}} }} import V = F.x; export = V;");
    let js = transpile_with(&code, &options);
    let expected = "const V = F.x;\nmodule.exports = V;\n";
    assert_eq!(is_value, js.ends_with(expected), "{code}\n{js}");
    assert_eq!(is_value, js.contains("module.exports"), "{code}\n{js}");
  }
  // A class and a namespace with values share one variable.
  for (code, expected) in [
    (
      "@d class F { static y = 42; } namespace F { export const x = F.y; } export = F;",
      "(function(F) {\n  F.x = F.y;\n})(F || (F = {}));\nmodule.exports = F;\n",
    ),
    (
      "namespace N { export @d class C { static a = 1; } export const b = C.a; } export = N.b;",
      "  N.C = C;\n  N.b = C.a;\n})(N || (N = {}));\nmodule.exports = N.b;\nvar N;\n",
    ),
    (
      "@d class F { static x = 42; } namespace F { export interface P {} } import V = F.P; export = V;",
      "  return _class;\n})();\n",
    ),
    (
      "@d class F { static x = 42; } function f(F: any) { return F; } import V = F.x; export = f(V);",
      "const V = F.x;\nmodule.exports = f(V);\n",
    ),
  ] {
    let js = transpile_with(code, &options);
    assert!(js.ends_with(expected), "{code}\n{js}");
  }
}

#[test]
fn test_aliases_of_constant_enums_and_globals() {
  let options = TranspileOptions {
    module_kind: Some(ModuleKind::Cjs),
    ..Default::default()
  };
  for code in [
    "declare const enum E { A=42 }; import V=E; import W=V.A; export=W",
    "declare const enum E { A=42 }; namespace M{export import V=E}; export=M.V.A",
    "namespace N {export const enum E {A=42}}; import V=N.E; export=V['A']",
  ] {
    let js = transpile_with(code, &options);
    assert!(
      !js.contains("E") && js.contains("42") && js.contains("module.exports"),
      "{code}\n{js}"
    );
  }
  for kind in [None, Some(ModuleKind::Cjs), Some(ModuleKind::Esm)] {
    let options = TranspileOptions {
      module_kind: kind,
      ..Default::default()
    };
    let js = transpile_with(
      "declare const enum E{A=42} namespace N{export import V=E} const x=N.V?.['A']",
      &options,
    );
    assert!(
      js.contains("const x = 42;") && js.contains("var N;") && !js.contains("N.V"),
      "{js}"
    );
  }
  for code in [
    "declare global {namespace N {type T=number}} import V=globalThis.N.T; export=V",
    "declare global {namespace Intl {type T=number}} export import V=Intl.T",
    "declare global {namespace Reflect {type T=number}} export import V=Reflect.T",
    "import G=globalThis; import H=G; import V=H.Record; export=V",
    "import G=Intl; import V=G.CollatorOptions; export=V",
    "namespace N {namespace X {export const enum E{A=1}}} export=N",
    "namespace N {const enum E{A=1}} export import V=N",
  ] {
    let js = transpile_with(code, &options);
    assert!(!js.contains("exports") && !js.contains("var N"), "{code}\n{js}");
  }
  let js = transpile_with(
    "declare global {var Record:number} export import V=globalThis.Record",
    &options,
  );
  assert!(
    js.contains("exports.V = V;") && js.contains("globalThis.Record"),
    "{js}"
  );
  let js = transpile_with("declare const enum E { A=42 }; import V=E; export=V.B", &options);
  assert!(
    js.contains("Cannot resolve const enum member") && js.contains("file:///a.ts:1:"),
    "{js}"
  );
  let js = transpile_with("declare global { interface Date {tag:1} }; export=Date", &options);
  assert!(js.contains("module.exports = Date;"), "{js}");
}

#[test]
fn test_alias_keys_of_augmented_interfaces() {
  for (decl, source, target, expected) in [
    (
      "declare global { interface Array<T> {7:T} }",
      "'7'",
      "keyof number[]",
      false,
    ),
    (
      "declare global { interface ReadonlyArray<T> {7:T} }",
      "'7'",
      "keyof readonly number[]",
      false,
    ),
    (
      "declare global { interface Array<T> {'7':T} }",
      "'7'",
      "keyof number[]",
      true,
    ),
    (
      "declare global { interface Array<T> {[Symbol.toStringTag]:string} }",
      "typeof Symbol.toStringTag",
      "keyof number[]",
      true,
    ),
    (
      "declare const sym:unique symbol; declare global {interface ReadonlyArray<T> {[sym]:T}}",
      "typeof sym",
      "keyof readonly number[]",
      true,
    ),
    (
      "declare const a:unique symbol, b:unique symbol; declare global {interface Array<T> {[a]:T}}",
      "typeof b",
      "keyof number[]",
      false,
    ),
    (
      "declare global {interface Array<T> {[k:`abc${string}`]:T}}",
      "'abc1'",
      "keyof number[]",
      true,
    ),
    (
      "declare global {interface ReadonlyArray<T> {[k:`abc${string}`]:T}}",
      "'def'",
      "keyof readonly [1]",
      false,
    ),
    (
      "declare global {interface Array<T> {():T}}",
      "number[]",
      "()=>number",
      true,
    ),
    (
      "declare global {interface ReadonlyArray<T> {new():T}}",
      "readonly number[]",
      "new()=>number",
      true,
    ),
    ("", "number[]", "()=>number", false),
    ("", "readonly number[]", "new()=>number", false),
    (
      "declare global {interface Object {foo:number}}",
      "{x:1}['foo']",
      "number",
      true,
    ),
    (
      "declare global {interface Object {foo:number}}",
      "(new()=>number)['foo']",
      "number",
      true,
    ),
    (
      "declare global {interface Object {foo:number}}",
      "{foo:string}['foo']",
      "string",
      true,
    ),
    (
      "declare global {interface Object {foo:number}}",
      "'foo'",
      "keyof {x:1}",
      false,
    ),
    (
      "declare global {interface Array<T> {foo:T}}",
      "'map'",
      "keyof globalThis.Array<number>",
      true,
    ),
    (
      "declare global {interface Array<T> {foo:T}}",
      "globalThis.Array<number>['foo']",
      "number",
      true,
    ),
    (
      "declare global {interface Date {extra:string}}",
      "'getTime'",
      "keyof globalThis.Date",
      true,
    ),
    (
      "declare global {interface Map<K,V> {extra:K}}",
      "'get'",
      "keyof globalThis.Map<string,number>",
      true,
    ),
    (
      "declare global {interface Promise<T> {extra:T}}",
      "'then'",
      "keyof globalThis.Promise<string>",
      true,
    ),
    (
      "declare global {interface Number {extra:number}}",
      "globalThis.Number",
      "Number",
      true,
    ),
  ] {
    assert_eq!(
      is_assignable(decl, source, target),
      expected,
      "{decl} {source} | {target}"
    );
  }
}

#[test]
fn test_alias_keys_of_bound_functions_and_collections() {
  for (decl, source, target, expected) in [
    (
      "function g(this:unknown,x:number){} g.y=1; const h=g.bind(null);",
      "'y'",
      "keyof typeof h",
      true,
    ),
    (
      "function g(this:any,x:number){} g.y=1; const h=g.bind(null);",
      "'y'",
      "keyof typeof h",
      true,
    ),
    (
      "function g(this:number,x:number){} g.y=1; const h=g.bind(2);",
      "'y'",
      "keyof typeof h",
      false,
    ),
    (
      "function g(x:number,...rest:[string]|[boolean]){} const h=g.bind(null,1);",
      "Parameters<typeof h>",
      "[string]",
      true,
    ),
    (
      "function g(x:number,...rest:[boolean]|[string]){} const h=g.bind(null,1);",
      "Parameters<typeof h>",
      "[boolean]",
      true,
    ),
    (
      "function g(x:number,y:string|boolean){} const h=g.bind(null,1);",
      "Parameters<typeof h>",
      "[boolean]",
      false,
    ),
    ("const g=new WeakMap([]);", "typeof g", "WeakMap<WeakKey,number>", false),
    ("const g=new WeakMap([]);", "WeakMap<WeakKey,number>", "typeof g", true),
    (
      "const g=new WeakMap(new Set<never>());",
      "WeakMap<WeakKey,number>",
      "typeof g",
      true,
    ),
    (
      "const g=new WeakMap([[{},1]]);",
      "typeof g",
      "WeakMap<WeakKey,string>",
      false,
    ),
    (
      "const g=new WeakMap(null);",
      "WeakMap<WeakKey,number>",
      "typeof g",
      true,
    ),
    ("const g=new WeakMap(null);", "typeof g", "WeakMap<object,never>", false),
    (
      "const g=new WeakMap(undefined);",
      "typeof g",
      "WeakMap<object,number>",
      true,
    ),
    ("const g=new WeakMap();", "typeof g", "WeakMap<object,number>", true),
    (
      "const g=new WeakMap<object,string>(null);",
      "typeof g",
      "WeakMap<object,number>",
      false,
    ),
  ] {
    assert_eq!(
      is_assignable(decl, source, target),
      expected,
      "{decl} {source} | {target}"
    );
  }
}

#[test]
fn test_alias_keys_of_constructor_defaults() {
  for (params, target, expected) in [
    ("y=this", "D", false),
    ("y=this", "{v:number}", false),
    ("y=()=>this", "()=>D", false),
    ("y=this.v", "number", true),
    ("y=()=>this.v", "()=>number", true),
    ("{p,...r}={p:1,q:1},y=r.q", "any,y:string", false),
    ("{p:a,...r}={p:1,q:1},y=r.q", "any,y:number", true),
    ("{['p']:a,...r}={p:1,q:1},y=r", "any,y:{q:number}", true),
    ("{p,...r}={p:1,q:1},y=r", "any,y:{p:number}", false),
    ("x=1,y=async()=>x", "any,y:()=>number", false),
    ("x=1,y=async()=>Promise.resolve(x)", "any,y:()=>Promise<number>", true),
    ("x=1,y=async():Promise<number>=>x", "any,y:()=>Promise<string>", false),
    ("x=1,y=function*(){yield x}", "any,y:()=>number", false),
    (
      "x=1,y=function*(){yield x}",
      "any,y:()=>Generator<number,void,unknown>",
      true,
    ),
    (
      "x=1,y=function*(){const a:string=yield x;return a}",
      "any,y:()=>Generator<number,string,string>",
      true,
    ),
  ] {
    let code = format!("class D{{v=1;constructor({params}){{}}}}");
    assert_eq!(
      is_assignable(&code, "typeof D", &format!("new(y0:{target})=>any")),
      expected,
      "{code} | {target}"
    );
  }
  let code = "class A {v=1} class D extends A {constructor(y=()=>this){super()}}";
  assert!(!is_assignable(code, "typeof D", "new(y:()=>D)=>any"));
}

#[test]
fn test_alias_keys_of_entry_types() {
  for name in ["Map", "WeakMap"] {
    for entries in [
      "Iterable<[object,number|string]>",
      "([object,number]|[object,string|number])[]",
      "([object,string|number]|[object,number])[]|null",
    ] {
      let code = format!("const h=new {name}([] as {entries});");
      assert!(!is_assignable(&code, "typeof h", &format!("{name}<object,number>")));
      assert!(is_assignable(
        &code,
        "typeof h",
        &format!("{name}<object,number|string>")
      ));
    }
  }
  for entries in [
    "[] as Iterable<number>",
    "[] as readonly number[]|null",
    "[] as number[]|undefined",
    "new Uint8Array(8)",
    "items",
  ] {
    let code = format!("interface I extends Iterable<number>{{}} declare const items:I; const h=new Set({entries});");
    assert!(is_assignable(&code, "typeof h", "Set<number>"));
    assert!(!is_assignable(&code, "typeof h", "Set<string>"));
  }
  assert!(is_assignable(
    "const h=new Set([] as never[]|null);",
    "typeof h",
    "Set<number>"
  ));
  assert!(!is_assignable("const h=new Set(null);", "typeof h", "Set<number>"));
  for entries in ["Iterable<{a:number}>", "{a:number}[]|undefined"] {
    let code = format!("const h=new WeakSet([] as {entries});");
    assert!(!is_assignable(&code, "typeof h", "WeakSet<{b:number}>"));
    assert!(is_assignable(&code, "typeof h", "WeakSet<{a:number}>"));
  }
  for entries in ["null as [object,number][]|null", "[] as [object,number][]|undefined"] {
    let code = format!("const h=new WeakMap({entries});");
    assert!(is_assignable(&code, "typeof h", "WeakMap<object,number>"));
    assert!(!is_assignable(&code, "WeakMap<object,unknown>", "typeof h"));
  }
  let code = "const h=new WeakMap([] as [object,number|string][]);";
  assert!(!is_assignable(code, "typeof h", "WeakMap<object,number>"));
  assert!(is_assignable(code, "WeakMap<object,number>", "typeof h"));
  assert!(is_assignable(
    "const h=new WeakMap(null as null|undefined);",
    "typeof h",
    "WeakMap<object,number>"
  ));
  assert!(is_assignable(
    "const h=new WeakMap([] as [Date|RegExp,string][]);",
    "WeakMap<object,never>",
    "typeof h"
  ));
}

#[test]
fn test_alias_keys_of_global_declarations_and_expressions() {
  assert!(is_assignable(
    "declare global {namespace N {const x:number}}",
    "'N'",
    "keyof typeof globalThis"
  ));
  assert!(!is_assignable(
    "declare global {namespace N {type T=string}}",
    "'N'",
    "keyof typeof globalThis"
  ));
  assert!(is_assignable(
    "declare global {namespace N {const enum E{A}}}",
    "'N'",
    "keyof typeof globalThis"
  ));
  assert!(is_assignable(
    "declare global {namespace N {namespace M {const enum E{A}}}}",
    "'N'",
    "keyof typeof globalThis"
  ));
  assert!(!is_assignable(
    "declare global {namespace N {interface I {}}}",
    "'N'",
    "keyof typeof globalThis"
  ));
  for (assignment, expected) in [
    ("const z=g.y=42", true),
    ("g.y=42,g.y", true),
    ("true && (g.y=42)", true),
    ("if(g.y=42){}", true),
    ("for(g.y=42;false;){}", true),
    ("function f(){g.y=42}", false),
    ("{let g:any={};g.y=42}", false),
    // TypeScript looks in the immediate block and then the declaring container.
    ("for(const g of [{} as any]){g.y=42}", true),
    ("for(const g of [{} as any])g.y=42", false),
  ] {
    let code = format!("function g(){{}} {assignment};");
    assert_eq!(is_assignable(&code, "'y'", "keyof typeof g"), expected, "{code}");
  }
  assert!(is_assignable("function g(){} const z=g.y=42;", "typeof g.y", "number"));
}

#[test]
fn test_alias_keys_of_grouped_intersections() {
  for primitive in ["number", "bigint", "string"] {
    for source in [
      format!("(({primitive} | undefined) & {{}}) & {{}}"),
      format!("(({primitive} | boolean) & {primitive}) & {{}}"),
      format!("(({primitive} & {{}}) & ({{}} & {{}})) & {{}}"),
      format!("{primitive} & ({{}} & {{}})"),
      format!("({primitive} & unknown) & {{}}"),
      format!("{primitive} & ({{}} & unknown)"),
      format!("(({primitive} & {{}}) & {{}}) & {{}}"),
    ] {
      for target in ["object", "{[k:string]:any}"] {
        assert!(is_assignable("", &source, target), "{source} | {target}");
      }
    }
  }
  for source in ["number & {} & {}", "(number & {}) & {}", "(number | string) & {}"] {
    assert!(!is_assignable("", source, "object"), "{source}");
  }
}

/// The three types of a generator without an annotation: what it yields, what it returns and what `next` sends to it.
#[test]
fn test_alias_keys_of_generators() {
  for (declarations, ty, expected) in [
    (
      "function* g(){yield 'x';yield 'y'}",
      "ReturnType<typeof g>",
      "Generator<'x'|'y',void,unknown>",
    ),
    (
      "function* g(){yield 'x'}",
      "ReturnType<typeof g>",
      "Generator<string,void,unknown>",
    ),
    (
      "async function* g(){yield 1;yield 2}",
      "ReturnType<typeof g>",
      "AsyncGenerator<1|2,void,unknown>",
    ),
    (
      "function* g(){let x:number; x=yield 1}",
      "ReturnType<typeof g>",
      "Generator<number,void,number>",
    ),
    (
      "async function* g(){let x:number; x=yield 1}",
      "ReturnType<typeof g>",
      "AsyncGenerator<number,void,number>",
    ),
    (
      "function* g(){const f=(x:number)=>{};f(yield 1)}",
      "ReturnType<typeof g>",
      "Generator<number,void,number>",
    ),
    (
      "function* g(){const x:number=yield 1;const y:string|number=yield 1}",
      "ReturnType<typeof g>",
      "Generator<number,void,number>",
    ),
    (
      "function* g(){const x:number=yield 1;const y:string=yield 1}",
      "ReturnType<typeof g>",
      "Generator<number,void,never>",
    ),
    (
      "function* g(){const x:{a:1}={a:yield 1}}",
      "ReturnType<typeof g>",
      "Generator<number,void,1>",
    ),
    (
      "function* g(){const x:[1,2]=[yield 1,yield 1]}",
      "ReturnType<typeof g>",
      "Generator<number,void,never>",
    ),
    (
      "declare function h():Generator<string,number,boolean>; function* g(){yield* h()}",
      "ReturnType<typeof g>",
      "Generator<string,void,boolean>",
    ),
    (
      "declare function h():AsyncGenerator<string,number,boolean>; async function* g(){yield* h()}",
      "ReturnType<typeof g>",
      "AsyncGenerator<string,void,boolean>",
    ),
    (
      "declare function h():Generator<string,number,boolean>; function* g(){return yield* h()}",
      "ReturnType<typeof g>",
      "Generator<string,number,boolean>",
    ),
    (
      "declare function h():Generator<string,number,boolean>; function* g(){const x=yield* h();return x+1}",
      "ReturnType<typeof g>",
      "Generator<string,number,boolean>",
    ),
    (
      "declare function h():Generator<string,number,boolean>; async function* g(){return yield* h()}",
      "ReturnType<typeof g>",
      "AsyncGenerator<string,number,boolean>",
    ),
    (
      "declare function h():AsyncIterable<string>; async function* g(){yield* h()}",
      "ReturnType<typeof g>",
      "AsyncGenerator<string,void,unknown>",
    ),
    (
      "function* g(){yield* ['x','y']}",
      "ReturnType<typeof g>",
      "Generator<string,void,unknown>",
    ),
    (
      "function* g(){yield* [1,2] as const;return 'E' as const}",
      "ReturnType<typeof g>",
      "Generator<1|2,'E',unknown>",
    ),
    (
      "async function* g(){yield Promise.resolve(1)}",
      "ReturnType<typeof g>",
      "AsyncGenerator<number,void,unknown>",
    ),
    (
      "function* g():Generator<number,void,'E'>{const x=yield 1; f(x)} function f<T>(x:T){return x} const r=g().next('E');",
      "typeof r",
      "IteratorResult<number,void>",
    ),
    (
      "function* g():Generator<number,'E','F'>{return yield* h()} function* h():Generator<number,'E','F'>{const k=yield 1;return 'E'}",
      "ReturnType<typeof h>",
      "ReturnType<typeof g>",
    ),
    (
      "async function f(p:AsyncIterable<'E'>){for await(const x of p)return x;return null}",
      "Awaited<ReturnType<typeof f>>",
      "'E'|null",
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// Calls of generic functions infer from all parts of the arguments.
#[test]
fn test_alias_keys_of_inferred_calls() {
  for (declarations, ty, expected) in [
    (
      "declare function f<T>(x:Map<string,T>):T; const r=f(null! as Map<string,'E'>);",
      "typeof r",
      "'E'",
    ),
    (
      "declare function f<T>(x:{a:T}):T; const r=f({a:1});",
      "typeof r",
      "number",
    ),
    (
      "declare function f<T>(x:(v:T)=>void):T; const r=f((v:'E')=>{});",
      "typeof r",
      "'E'",
    ),
    (
      "declare function f<T extends any[]>(...x:T):T; const r=f(1,'a');",
      "typeof r",
      "[number,string]",
    ),
    (
      "class B<T>{constructor(public v:T){}} const r=new B('E' as const);",
      "typeof r",
      "B<'E'>",
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// `infer` in tuples and template literals.
#[test]
fn test_alias_keys_of_inferred_lists_and_templates() {
  for (declarations, ty, expected) in [
    ("", "['E',1] extends [infer V,...any]?V:never", "'E'"),
    ("", "['x','E'] extends ['x',...infer V]?V:never", "['E']"),
    ("", "[1,2,3] extends [...infer A,infer B]?[A,B]:never", "[[1,2],3]"),
    (
      "",
      "[1,2,3,4] extends [infer A,...infer B,infer C]?[A,B,C]:never",
      "[1,[2,3],4]",
    ),
    (
      "",
      "readonly [1,2] extends readonly [infer A,...infer B]?[A,B]:never",
      "[1,[2]]",
    ),
    ("", "[1,...2[]] extends [infer A,...infer B]?[A,B]:never", "[1,2[]]"),
    (
      "type L<T extends any[]>=T extends [any,...infer R]?R extends []?T[0]:L<R>:never",
      "L<[1,2,3]>",
      "3",
    ),
    ("", "'preE' extends `pre${infer V}`?V:never", "'E'"),
    ("", "'a-b-c' extends `${infer A}-${infer B}`?[A,B]:never", "['a','b-c']"),
    ("", "'abc' extends `${infer A}${infer B}`?[A,B]:never", "['a','bc']"),
    ("", "'42' extends `${infer V extends number}`?V:never", "42"),
    ("", "'true' extends `${infer V extends boolean}`?V:never", "true"),
    ("", "`a${number}` extends `a${infer V}`?V:never", "`${number}`"),
    (
      "type J<T extends string>=T extends `${infer A},${infer B}`?A|J<B>:T",
      "J<'a,b,c'>",
      "'a'|'b'|'c'",
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// `infer` in the parameters of a function, which gets the common subtype of its candidates.
#[test]
fn test_alias_keys_of_inferred_parameters() {
  for (declarations, ty, expected) in [
    ("", "((x:number)=>string) extends ((x:infer V)=>any)?V:never", "number"),
    (
      "",
      "((x:number,y:string)=>boolean) extends ((x:number,y:infer V)=>boolean)?V:never",
      "string",
    ),
    (
      "",
      "((x:number,y:string)=>boolean) extends ((...args:infer V)=>any)?V:never",
      "[number,string]",
    ),
    (
      "",
      "((x:number,...y:string[])=>boolean) extends ((x:number,...args:infer V)=>any)?V:never",
      "string[]",
    ),
    (
      "",
      "((x?:number)=>string) extends ((x:infer V)=>any)?V:never",
      "number|undefined",
    ),
    ("", "(new(x:number)=>{}) extends (new(x:infer V)=>{})?V:never", "number"),
    (
      "class X{constructor(v:'E'){}}",
      "typeof X extends new(v:infer V)=>X?V:never",
      "'E'",
    ),
    (
      "",
      "((x:1|2,y:2|3)=>1) extends ((x:infer V,y:infer V)=>any)?V:never",
      "2",
    ),
    (
      "",
      "{a:(x:1|2)=>void,b:(x:2|3)=>void} extends {a:(x:infer V)=>void,b:(x:infer V)=>void}?V:never",
      "2",
    ),
    ("", "{a:1,b:2} extends {a:infer V,b:infer V}?V:never", "1|2"),
    ("", "((x:1)=>2) extends ((x:infer A)=>infer B)?[A,B]:never", "[1,2]"),
    (
      "",
      "((this:Date,x:1)=>2) extends ((this:infer V,...args:any)=>any)?V:never",
      "Date",
    ),
    (
      "",
      "((x:unknown)=>x is 'E') extends ((x:any)=>x is infer V)?V:never",
      "'E'",
    ),
    (
      "",
      "{(x:1):2;(x:3):4} extends (x:infer A)=>infer B?[A,B]:never",
      "[3,4]",
    ),
    (
      "",
      "(number|((x:'E')=>void)) extends infer T?T extends (x:infer V)=>void?V:0:never",
      "0|'E'",
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// `infer` in the arguments of library types, aliases, interfaces and classes.
#[test]
fn test_alias_keys_of_inferred_type_arguments() {
  for (declarations, ty, expected) in [
    ("", "Promise<'E'> extends Promise<infer V>?V:never", "'E'"),
    ("", "PromiseLike<'E'> extends PromiseLike<infer V>?V:never", "'E'"),
    ("", "Promise<'E'> extends PromiseLike<infer V>?V:never", "'E'"),
    (
      "",
      "Map<number,'E'> extends Map<infer K,infer V>?[K,V]:never",
      "[number,'E']",
    ),
    ("", "ReadonlyMap<1,'E'> extends ReadonlyMap<1,infer V>?V:never", "'E'"),
    (
      "",
      "WeakMap<Date,'E'> extends WeakMap<infer K,infer V>?[K,V]:never",
      "[Date,'E']",
    ),
    (
      "",
      "Generator<1,'E',3> extends Generator<infer A,infer B,infer C>?[A,B,C]:never",
      "[1,'E',3]",
    ),
    (
      "",
      "AsyncGenerator<1,'E',3> extends AsyncGenerator<infer A,infer B,infer C>?[A,B,C]:never",
      "[1,'E',3]",
    ),
    ("", "'E'[] extends Iterable<infer V>?V:never", "'E'"),
    ("type W<T>={v:T}", "W<'E'> extends W<infer V>?V:never", "'E'"),
    ("type W<T>={v:T}", "{v:'E'} extends W<infer V>?V:never", "'E'"),
    ("interface B<T>{v:T}", "B<'E'> extends B<infer V>?V:never", "'E'"),
    (
      "interface B<T>{v:T} interface S extends B<'E'>{}",
      "S extends B<infer V>?V:never",
      "'E'",
    ),
    ("class B<T>{v!:T}", "B<'E'> extends B<infer V>?V:never", "'E'"),
    (
      "class B<T>{v!:T} class S extends B<'E'>{}",
      "S extends B<infer V>?V:never",
      "'E'",
    ),
    ("type F<T>=(x:T)=>void", "F<'E'> extends F<infer V>?V:never", "'E'"),
    ("type U<T>=T|{v:T}", "U<'E'> extends U<infer V>?V:never", "'E'"),
    ("", "Promise<'E'|1> extends Promise<infer V extends string>?V:0", "0"),
    ("", "Promise<'E'> extends Promise<infer V extends string>?V:0", "'E'"),
    ("", "Record<string,'E'> extends Record<string,infer V>?V:never", "'E'"),
    ("", "{[k:string]:'E'} extends {[k:string]:infer V}?V:never", "'E'"),
    ("", "{a:1,b:'E'} extends {[K in 'a'|'b']:infer V}?V:never", "1|'E'"),
    (
      "",
      "({a: 1} & {b: never}) extends (infer V) & {b?: infer V} ? V : 0",
      "0",
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

#[test]
fn test_alias_keys_of_intl_aliases_and_bases() {
  for root in ["Intl", "globalThis.Intl"] {
    let target = format!("Parameters<typeof {root}.supportedValuesOf>");
    for key in [
      "calendar",
      "collation",
      "currency",
      "numberingSystem",
      "timeZone",
      "unit",
    ] {
      assert!(is_assignable("", &format!("['{key}']"), &target));
    }
    for args in ["[]", "[string]", "['invalid']"] {
      assert!(!is_assignable("", args, &target));
    }
  }
  for root in ["N.I", "N.G.Intl"] {
    let decl = "namespace N{export import I=Intl; export import G=globalThis}";
    let target = format!("keyof {root}.Collator");
    assert!(is_assignable(decl, "'compare'", &target));
    assert!(!is_assignable(decl, "'format'", &target));
    assert!(is_assignable(
      &format!("{decl} interface A extends {root}.Collator{{}}"),
      "'compare'",
      "keyof A"
    ));
  }
  for declaration in ["import I=Intl;", "import G=globalThis; import I=G.Intl;"] {
    assert!(!is_assignable(declaration, "'format'", "keyof I.Collator"));
    assert!(is_assignable(declaration, "'compare'", "keyof I.Collator"));
  }
  for key in ["type", "value", "source", "x"] {
    assert_eq!(
      is_assignable("", &format!("'{key}'"), "keyof Intl.DateTimeRangeFormatPart"),
      key != "x"
    );
  }
  assert!(is_assignable(
    "interface N extends Intl.DateTimeFormatPart {}",
    "'type'",
    "keyof N"
  ));
  let target = "Parameters<typeof Intl.RelativeTimeFormat.supportedLocalesOf>";
  assert!(is_assignable("", "[]", target));
  assert!(is_assignable("", "[string,{style:'narrow'}]", target));
  assert!(!is_assignable("", "[string,{style:'wrong'}]", target));
  assert!(!is_assignable(
    "",
    "[]",
    "Parameters<typeof Intl.Collator.supportedLocalesOf>"
  ));
}

#[test]
fn test_alias_keys_of_intl_constructors() {
  assert!(is_assignable(
    "declare global { namespace Intl { interface NumberFormatPartTypeRegistry { custom: never } } }",
    "'custom'",
    "Intl.NumberFormatPartTypes"
  ));
  for (source, target, expected) in [
    ("typeof Intl.DateTimeFormat", "(...a:any[])=>any", true),
    ("'supportedLocalesOf'", "keyof typeof Intl.DateTimeFormat", true),
    ("typeof Intl.DateTimeFormat", "new(x:number)=>any", false),
    ("typeof Intl.DisplayNames", "new()=>any", false),
    ("typeof Intl.Segmenter", "(...a:any[])=>any", false),
    ("'segment'", "keyof InstanceType<typeof Intl.Segmenter>", true),
    ("'language'", "keyof InstanceType<typeof Intl.Locale>", true),
    ("'supportedLocalesOf'", "keyof typeof Intl.Locale", false),
  ] {
    assert_eq!(is_assignable("", source, target), expected, "{source} | {target}");
  }
}

#[test]
fn test_alias_keys_of_merged_declarations_and_signatures() {
  for (decl, source, target, expected) in [
    (
      "declare namespace Intl {interface Collator {extra:number}}",
      "'NumberFormat'",
      "keyof typeof Intl",
      true,
    ),
    (
      "declare namespace Intl {interface Collator {extra:number}}",
      "'supportedLocalesOf'",
      "keyof typeof Intl.Collator",
      true,
    ),
    (
      "namespace Reflect{export type U=string}",
      "'get'",
      "keyof typeof Reflect",
      true,
    ),
    (
      "namespace globalThis{export type U=string}",
      "'Date'",
      "keyof typeof globalThis",
      true,
    ),
    (
      "namespace Intl{export const x=1}",
      "'Collator'",
      "keyof typeof Intl",
      false,
    ),
    ("declare namespace Date{type T=string}", "'getTime'", "keyof Date", true),
    (
      "declare namespace Array{type T=string}",
      "'bad'",
      "keyof Array<number>",
      false,
    ),
    (
      "interface Date {x:42} namespace Date {export type T=string}",
      "'getTime'",
      "keyof Date",
      false,
    ),
    (
      "namespace global { export const tag=1 }; declare global { var hello: number };",
      "'tag'",
      "keyof typeof globalThis",
      false,
    ),
    (
      "declare global { var hello: number }; namespace global { export interface Date {tag:1} };",
      "'tag'",
      "keyof Date",
      false,
    ),
    (
      "declare global { const p: number };",
      "'p'",
      "keyof typeof globalThis",
      false,
    ),
    (
      "declare global { class p {} };",
      "'p'",
      "keyof typeof globalThis",
      false,
    ),
    (
      "declare global { enum prop { A } };",
      "'prop'",
      "keyof typeof globalThis",
      false,
    ),
    ("", "'Intl'", "keyof typeof globalThis", true),
    (
      "declare global { namespace Reflect { const p: 1 } };",
      "'p'",
      "keyof typeof Reflect",
      true,
    ),
    (
      "declare global { interface Array<T> { extra: 1 } };",
      "'extra'",
      "keyof (number[])",
      true,
    ),
    (
      "declare global { interface ReadonlyArray<T> { extra: 1 } };",
      "(readonly number[])",
      "{extra:1}",
      true,
    ),
    (
      "declare global { interface Object { extra: 1 } };",
      "({a:1})",
      "{extra:1}",
      true,
    ),
    (
      "declare global { interface Object { extra: 1 } };",
      "(number)",
      "{extra:1}",
      true,
    ),
    (
      "namespace A { export const tag = 1 }; namespace N { export import tag = A.tag };",
      "'tag'",
      "keyof typeof N",
      true,
    ),
    (
      "enum A {a=1}; namespace A{export import y=A.a};",
      "'y'",
      "keyof typeof A",
      true,
    ),
    ("function f() {}; if (true) f.tag = 1;", "'tag'", "keyof typeof f", true),
    ("function f() {}; f.a = f.b = 1;", "'b'", "keyof typeof f", true),
    (
      "function f() {}; const key = 'tag'; f[key] = 1;",
      "'tag'",
      "keyof typeof f",
      true,
    ),
    (
      "function f(){}; const a=Symbol(); f[a]=1;",
      "typeof a",
      "keyof typeof f",
      true,
    ),
    ("function f(){}; f[1]=42;", "'1'", "keyof typeof f", false),
    ("function f(){}; f[1]=42;", "1", "keyof typeof f", true),
    (
      "function A() {}; A.tag = 1; A.tag = 'two';",
      "typeof A",
      "{tag:string}",
      false,
    ),
    (
      "function g() {}; g.tag = 'two'; g.tag = 1;",
      "typeof g",
      "{tag: number}",
      false,
    ),
    ("class A {private static tag=1};", "typeof A", "{tag:unknown}", false),
    (
      "class A {private static tag=1} class B {private static tag=1};",
      "typeof A",
      "typeof B",
      false,
    ),
    (
      "class B {protected static tag=1} class A extends B {};",
      "typeof A",
      "typeof B",
      true,
    ),
    (
      "class D {constructor(x=1){}};",
      "typeof D",
      "new(x: string)=>any",
      false,
    ),
    (
      "class D {constructor(public x=1){}};",
      "typeof D",
      "new(x: string)=>any",
      false,
    ),
    (
      "class A<T=string>{value!:T};",
      "InstanceType<typeof A>",
      "{value:string}",
      false,
    ),
    (
      "class A<T extends number = 1>{value!:T};",
      "InstanceType<typeof A>",
      "{value:1}",
      false,
    ),
    ("", "(()=>void)", "(...a:[]|[number])=>void", true),
    ("", "((...a:[number]|[number,string])=>void)", "()=>void", true),
    ("", "(Date | string[])[never]", "never", true),
    ("", "(number[] | { [k: string]: string })[never]", "never", true),
    (
      "function g(...a:[number,string]){};const f=g.bind(null,1);",
      "Parameters<typeof f>",
      "[string]",
      true,
    ),
    (
      "function g(...args: [number, string]) {}; const f = g.bind(null, 1, 's');",
      "typeof f",
      "() => void",
      true,
    ),
    (
      "function g(...args: [number, ...string[]]) {}; const f = g.bind(null, 1);",
      "typeof f",
      "(x:number) => void",
      false,
    ),
    (
      "function g(x: string): 1; function g(x: number): 2; function g(x: unknown) { return typeof x === 'string' ? 1 : 2 }; const f = g.bind(null, 1);",
      "typeof f",
      "() => 1",
      false,
    ),
    ("const f = Array.from.bind(null, [1]);", "typeof f", "() => void", false),
    (
      "function g() {}; g.tag = 1; const f = g.bind(null);",
      "'tag'",
      "keyof typeof f",
      true,
    ),
    (
      "class A {static tag = 1}; const f=A.bind(null);",
      "'tag'",
      "keyof typeof f",
      true,
    ),
    ("const g = new Set();", "typeof g", "Set<number>", false),
    ("const g = new Map([]);", "typeof g", "Map<number,number>", false),
    ("class A<T=string>{value!:T};", "A", "{value:string}", true),
    (
      "class A {protected static tag=1}; class B {protected static tag=1};",
      "typeof A",
      "typeof B",
      false,
    ),
    ("function f(){}; f.a=1; f.a='s';", "typeof f", "{a:string|number}", true),
    ("", "(number[]|string[])[never]", "never", false),
    ("const g=new Set<number>();", "typeof g", "Set<number>", true),
    ("const g=new Map();", "typeof g", "Map<number,number>", true),
    (
      "function g(...a:[number,string?]){}; const f=g.bind(null,1);",
      "Parameters<typeof f>",
      "[string?]",
      true,
    ),
  ] {
    assert_eq!(
      expected,
      is_assignable(decl, source, target),
      "{decl} {source} extends {target}"
    );
  }
}

/// The first declaration of a member decides about its type, also if a class and an interface with the same name have it.
#[test]
fn test_alias_keys_of_members_of_classes_and_interfaces() {
  for (declarations, condition, expected) in [
    (
      "class A<T>{f(x:T):void;f(x:any){}} interface A<T>{f:(x:T)=>void}",
      "A<1> extends A<number>",
      true,
    ),
    (
      "class A<T>{f(x:T):void;f(x:any){}} interface A<T>{f:(x:T)=>void}",
      "A<number> extends A<1>",
      true,
    ),
    (
      "class A<T>{f(x:T):void;f(x:any){}} interface A<T>{f:(x:T)=>void}",
      "A<1> extends A<2>",
      false,
    ),
    (
      "class A<T>{f(x:T):void;f(x:any){}} interface A<T>{f:(x:T)=>void}",
      "A<{a:1}> extends A<{a:number}>",
      true,
    ),
    (
      "class A<T>{f(x:T):void;f(x:any){}} interface A<T>{f:(x:T)=>void}",
      "A<{a:number}> extends A<{a:1}>",
      true,
    ),
    (
      "class A<T>{f():T{return null!}} interface A<T>{f(x:string):void}",
      "A<1> extends A<number>",
      true,
    ),
    (
      "class A<T>{f():T{return null!}} interface A<T>{f(x:string):void}",
      "A<number> extends A<1>",
      false,
    ),
    (
      "class A<T>{f():T{return null!}} interface A<T>{f(x:string):void}",
      "A<1> extends A<2>",
      false,
    ),
    (
      "class A<T>{f():T{return null!}} interface A<T>{f(x:string):void}",
      "A<{a:1}> extends A<{a:number}>",
      true,
    ),
    (
      "class A<T>{f():T{return null!}} interface A<T>{f(x:string):void}",
      "A<{a:number}> extends A<{a:1}>",
      false,
    ),
  ] {
    assert_condition(declarations, condition, expected);
  }
}

/// A member that is `never` for every type argument does not depend on the type parameter.
#[test]
fn test_alias_keys_of_members_without_values() {
  for (declarations, condition, expected) in [
    (
      "interface A<T>{x:Exclude<ReturnType<() => T>, T>}",
      "A<1> extends A<number>",
      true,
    ),
    (
      "interface A<T>{f():Exclude<ReturnType<() => T>, T>}",
      "A<1> extends A<number>",
      true,
    ),
    (
      "interface A<T>{f(v:Exclude<ReturnType<() => T>, T>):void}",
      "A<1> extends A<number>",
      true,
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<() => T>, T>)=>void}",
      "A<1> extends A<number>",
      true,
    ),
    (
      "interface A<T>{x:Exclude<ReturnType<() => T>, T>}",
      "A<number> extends A<1>",
      true,
    ),
    (
      "interface A<T>{f():Exclude<ReturnType<() => T>, T>}",
      "A<number> extends A<1>",
      true,
    ),
    (
      "interface A<T>{f(v:Exclude<ReturnType<() => T>, T>):void}",
      "A<number> extends A<1>",
      true,
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<() => T>, T>)=>void}",
      "A<number> extends A<1>",
      true,
    ),
    (
      "interface A<T>{x:Exclude<ReturnType<() => T>, T>}",
      "A<1> extends A<2>",
      true,
    ),
    (
      "interface A<T>{f():Exclude<ReturnType<() => T>, T>}",
      "A<1> extends A<2>",
      true,
    ),
    (
      "interface A<T>{f(v:Exclude<ReturnType<() => T>, T>):void}",
      "A<1> extends A<2>",
      true,
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<() => T>, T>)=>void}",
      "A<1> extends A<2>",
      true,
    ),
    (
      "interface A<T>{x:Exclude<ReturnType<() => T>, T>}",
      "A<1> extends A<never>",
      true,
    ),
    (
      "interface A<T>{f():Exclude<ReturnType<() => T>, T>}",
      "A<1> extends A<never>",
      true,
    ),
    (
      "interface A<T>{f(v:Exclude<ReturnType<() => T>, T>):void}",
      "A<1> extends A<never>",
      true,
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<() => T>, T>)=>void}",
      "A<1> extends A<never>",
      true,
    ),
    (
      "interface A<T>{x:Exclude<ReturnType<() => T>, T>}",
      "A<never> extends A<1>",
      true,
    ),
    (
      "interface A<T>{f():Exclude<ReturnType<() => T>, T>}",
      "A<never> extends A<1>",
      true,
    ),
    (
      "interface A<T>{f(v:Exclude<ReturnType<() => T>, T>):void}",
      "A<never> extends A<1>",
      true,
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<() => T>, T>)=>void}",
      "A<never> extends A<1>",
      true,
    ),
    (
      "interface A<T>{x:Exclude<ReturnType<() => T>, T>}",
      "A<{a:1}> extends A<{a:number}>",
      true,
    ),
    (
      "interface A<T>{f():Exclude<ReturnType<() => T>, T>}",
      "A<{a:1}> extends A<{a:number}>",
      true,
    ),
    (
      "interface A<T>{f(v:Exclude<ReturnType<() => T>, T>):void}",
      "A<{a:1}> extends A<{a:number}>",
      true,
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<() => T>, T>)=>void}",
      "A<{a:1}> extends A<{a:number}>",
      true,
    ),
    (
      "interface A<T>{x:Exclude<ReturnType<() => T>, T>}",
      "A<{a:1,b:2}> extends A<{a:1}>",
      true,
    ),
    (
      "interface A<T>{f():Exclude<ReturnType<() => T>, T>}",
      "A<{a:1,b:2}> extends A<{a:1}>",
      true,
    ),
    (
      "interface A<T>{f(v:Exclude<ReturnType<() => T>, T>):void}",
      "A<{a:1,b:2}> extends A<{a:1}>",
      true,
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<() => T>, T>)=>void}",
      "A<{a:1,b:2}> extends A<{a:1}>",
      true,
    ),
    (
      "interface A<T>{x:Exclude<ReturnType<() => T>, T>}",
      "A<1[]> extends A<number[]>",
      true,
    ),
    (
      "interface A<T>{f():Exclude<ReturnType<() => T>, T>}",
      "A<1[]> extends A<number[]>",
      true,
    ),
    (
      "interface A<T>{f(v:Exclude<ReturnType<() => T>, T>):void}",
      "A<1[]> extends A<number[]>",
      true,
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<() => T>, T>)=>void}",
      "A<1[]> extends A<number[]>",
      true,
    ),
    (
      "interface A<T>{x:Exclude<ReturnType<() => T>, T>}",
      "A<string> extends A<number>",
      true,
    ),
    (
      "interface A<T>{f():Exclude<ReturnType<() => T>, T>}",
      "A<string> extends A<number>",
      true,
    ),
    (
      "interface A<T>{f(v:Exclude<ReturnType<() => T>, T>):void}",
      "A<string> extends A<number>",
      true,
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<() => T>, T>)=>void}",
      "A<string> extends A<number>",
      true,
    ),
    (
      "interface A<T>{x:Exclude<ReturnType<() => T>, T>}",
      r#"A<"a"> extends A<string>"#,
      true,
    ),
    (
      "interface A<T>{f():Exclude<ReturnType<() => T>, T>}",
      r#"A<"a"> extends A<string>"#,
      true,
    ),
    (
      "interface A<T>{f(v:Exclude<ReturnType<() => T>, T>):void}",
      r#"A<"a"> extends A<string>"#,
      true,
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<() => T>, T>)=>void}",
      r#"A<"a"> extends A<string>"#,
      true,
    ),
    (
      "interface A<T>{x:Exclude<ReturnType<() => T>, T>}",
      "A<string[]> extends A<unknown[]>",
      true,
    ),
    (
      "interface A<T>{f():Exclude<ReturnType<() => T>, T>}",
      "A<string[]> extends A<unknown[]>",
      true,
    ),
    (
      "interface A<T>{f(v:Exclude<ReturnType<() => T>, T>):void}",
      "A<string[]> extends A<unknown[]>",
      true,
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<() => T>, T>)=>void}",
      "A<string[]> extends A<unknown[]>",
      true,
    ),
  ] {
    assert_condition(declarations, condition, expected);
  }
}

/// A condition whose branches are both the checked type is this type.
#[test]
fn test_alias_keys_of_extracted_type_parameters() {
  for (declarations, condition, expected) in [
    (
      "interface A<T>{x:Extract<ReturnType<()=>T>, T>}",
      "A<1> extends A<number>",
      true,
    ),
    (
      "interface A<T>{f():Extract<ReturnType<()=>T>, T>}",
      "A<1> extends A<number>",
      true,
    ),
    (
      "interface A<T>{f(v:Extract<ReturnType<()=>T>, T>):void}",
      "A<1> extends A<number>",
      true,
    ),
    (
      "interface A<T>{f(v:Extract<ReturnType<()=>T>, T>):void}",
      "A<number> extends A<1>",
      true,
    ),
    (
      "interface A<T>{f:(v:Extract<ReturnType<()=>T>, T>)=>void}",
      "A<number> extends A<1>",
      true,
    ),
    (
      "interface A<T>{f(v:Extract<ReturnType<()=>T>, T>):void}",
      "A<1> extends A<never>",
      true,
    ),
    (
      "interface A<T>{f:(v:Extract<ReturnType<()=>T>, T>)=>void}",
      "A<1> extends A<never>",
      true,
    ),
    (
      "interface A<T>{x:Extract<ReturnType<()=>T>, T>}",
      "A<never> extends A<1>",
      true,
    ),
    (
      "interface A<T>{f():Extract<ReturnType<()=>T>, T>}",
      "A<never> extends A<1>",
      true,
    ),
    (
      "interface A<T>{f(v:Extract<ReturnType<()=>T>, T>):void}",
      "A<never> extends A<1>",
      true,
    ),
    (
      "interface A<T>{x:Extract<ReturnType<()=>T>, T>}",
      "A<{a:1}> extends A<{a:number}>",
      true,
    ),
    (
      "interface A<T>{f():Extract<ReturnType<()=>T>, T>}",
      "A<{a:1}> extends A<{a:number}>",
      true,
    ),
    (
      "interface A<T>{f(v:Extract<ReturnType<()=>T>, T>):void}",
      "A<{a:1}> extends A<{a:number}>",
      true,
    ),
    (
      "interface A<T>{x:Extract<ReturnType<()=>T>, T>}",
      "A<{a:1,b:2}> extends A<{a:1}>",
      true,
    ),
    (
      "interface A<T>{f():Extract<ReturnType<()=>T>, T>}",
      "A<{a:1,b:2}> extends A<{a:1}>",
      true,
    ),
    (
      "interface A<T>{f(v:Extract<ReturnType<()=>T>, T>):void}",
      "A<{a:1,b:2}> extends A<{a:1}>",
      true,
    ),
    (
      "interface A<T>{x:Extract<ReturnType<()=>T>, T>}",
      "A<1[]> extends A<number[]>",
      true,
    ),
    (
      "interface A<T>{f():Extract<ReturnType<()=>T>, T>}",
      "A<1[]> extends A<number[]>",
      true,
    ),
    (
      "interface A<T>{f(v:Extract<ReturnType<()=>T>, T>):void}",
      "A<1[]> extends A<number[]>",
      true,
    ),
    (
      "interface A<T>{x:Extract<ReturnType<()=>T>, T>}",
      r#"A<"a"> extends A<string>"#,
      true,
    ),
    (
      "interface A<T>{f():Extract<ReturnType<()=>T>, T>}",
      r#"A<"a"> extends A<string>"#,
      true,
    ),
    (
      "interface A<T>{f(v:Extract<ReturnType<()=>T>, T>):void}",
      r#"A<"a"> extends A<string>"#,
      true,
    ),
    (
      "interface A<T>{x:Extract<ReturnType<()=>T>, T>}",
      "A<string[]> extends A<unknown[]>",
      true,
    ),
    (
      "interface A<T>{f():Extract<ReturnType<()=>T>, T>}",
      "A<string[]> extends A<unknown[]>",
      true,
    ),
    (
      "interface A<T>{f(v:Extract<ReturnType<()=>T>, T>):void}",
      "A<string[]> extends A<unknown[]>",
      true,
    ),
  ] {
    assert_condition(declarations, condition, expected);
  }
}

/// `Omit<T, K>` and `Pick<T, K>` without the only member with the type parameter do not depend on it.
#[test]
fn test_alias_keys_of_left_out_members() {
  for (declarations, condition, expected) in [
    (
      r#"interface A<T>{f:(v:Omit<T,"a">)=>void}"#,
      "A<1> extends A<number>",
      true,
    ),
    (r#"interface A<T>{x:Omit<T,"a">}"#, "A<number> extends A<1>", true),
    (r#"interface A<T>{f():Omit<T,"a">}"#, "A<number> extends A<1>", true),
    (r#"interface A<T>{x:Omit<T,"a">}"#, "A<1> extends A<2>", true),
    (r#"interface A<T>{f():Omit<T,"a">}"#, "A<1> extends A<2>", true),
    (r#"interface A<T>{f(v:Omit<T,"a">):void}"#, "A<1> extends A<2>", true),
    (r#"interface A<T>{f:(v:Omit<T,"a">)=>void}"#, "A<1> extends A<2>", true),
    (
      r#"interface A<T>{f:(v:Omit<T,"a">)=>void}"#,
      "A<{a:1}> extends A<{a:number}>",
      true,
    ),
    (
      r#"interface A<T>{f:(v:Omit<T,"a">)=>void}"#,
      r#"A<"a"> extends A<string>"#,
      true,
    ),
  ] {
    assert_condition(declarations, condition, expected);
  }
}

/// The result of `Awaited<ReturnType<F>>` depends on the type parameter in one direction.
#[test]
fn test_alias_keys_of_awaited_results() {
  for (declarations, condition, expected) in [
    (
      "interface A<T>{f:(v:Awaited<ReturnType<()=>T>>)=>void}",
      "A<1> extends A<number>",
      false,
    ),
    (
      "interface A<T>{x:Awaited<ReturnType<()=>T>>}",
      "A<number> extends A<1>",
      false,
    ),
    (
      "interface A<T>{f():Awaited<ReturnType<()=>T>>}",
      "A<number> extends A<1>",
      false,
    ),
    (
      "interface A<T>{x:Awaited<ReturnType<()=>T>>}",
      "A<1> extends A<never>",
      false,
    ),
    (
      "interface A<T>{f():Awaited<ReturnType<()=>T>>}",
      "A<1> extends A<never>",
      false,
    ),
    (
      "interface A<T>{f:(v:Awaited<ReturnType<()=>T>>)=>void}",
      "A<never> extends A<1>",
      false,
    ),
    (
      "interface A<T>{f:(v:Awaited<ReturnType<()=>T>>)=>void}",
      "A<{a:1}> extends A<{a:number}>",
      false,
    ),
    (
      "interface A<T>{f:(v:Awaited<ReturnType<()=>T>>)=>void}",
      "A<{a:1,b:2}> extends A<{a:1}>",
      false,
    ),
    (
      "interface A<T>{f:(v:Awaited<ReturnType<()=>T>>)=>void}",
      "A<1[]> extends A<number[]>",
      false,
    ),
    (
      "interface A<T>{f:(v:Awaited<ReturnType<()=>T>>)=>void}",
      r#"A<"a"> extends A<string>"#,
      false,
    ),
    (
      "interface A<T>{f:(v:Awaited<ReturnType<()=>T>>)=>void}",
      "A<string[]> extends A<unknown[]>",
      false,
    ),
  ] {
    assert_condition(declarations, condition, expected);
  }
}

/// Each alternative of a rest parameter has its own number of arguments.
#[test]
fn test_alias_keys_of_ends_of_rest_tuples() {
  for (declarations, condition, expected) in [
    (
      r#"declare function f(...p:[string,...{a:number}[],"a"]|["a",...("a"|"b")[]]): "E"; declare function f(...a:any[]): "G"; function get() { return f("a") }"#,
      r#"ReturnType<typeof get> extends "E""#,
      true,
    ),
    (
      r#"declare function f(...p:["a",...("a"|"b")[]]|[string,...{a:number}[],"a"]): "E"; declare function f(...a:any[]): "G"; function get() { return f("a") }"#,
      r#"ReturnType<typeof get> extends "E""#,
      true,
    ),
    (
      r#"declare function f(...p:[string,...number[],"a"]|["a",...string[]]): "E"; declare function f(...a:any[]): "G"; function get() { return f("a") }"#,
      r#"ReturnType<typeof get> extends "E""#,
      true,
    ),
    (
      r#"declare function f(...p:[string,...number[],"a"]|["a"]): "E"; declare function f(...a:any[]): "G"; function get() { return f("a") }"#,
      r#"ReturnType<typeof get> extends "E""#,
      true,
    ),
    (
      r#"declare function f(...p:[string,...number[],"a"]|["a",...("a"|"b")[]]): "E"; declare function f(...a:any[]): "G"; function get() { return f("a") }"#,
      r#"ReturnType<typeof get> extends "E""#,
      true,
    ),
    (
      r#"declare function f(...p:[string,...number[],"a"]|["a",...("a"|"b")[]]): "E"; declare function f(...a:any[]): "G"; function get() { return f("a","b") }"#,
      r#"ReturnType<typeof get> extends "E""#,
      true,
    ),
    (
      r#"declare function f(...p:[string,...number[],"a"]|["a",...("a"|"b")[]]): "E"; declare function f(...a:any[]): "G"; function get() { return f("a","a") }"#,
      r#"ReturnType<typeof get> extends "E""#,
      true,
    ),
  ] {
    assert_condition(declarations, condition, expected);
  }
}

/// A default value takes `undefined` from the type of its parameter, and nothing else.
#[test]
fn test_alias_keys_of_values_of_default_parameters() {
  for (declarations, condition, expected) in [
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=1 as any)=>x)}",
      "[void[]] extends [ReturnType<typeof g>]",
      true,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=1 as any)=>x)}",
      "[ReturnType<typeof g>] extends [void[]]",
      true,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=1 as any)=>x)}",
      "[ReturnType<typeof g>] extends [undefined[]]",
      false,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=1 as any)=>x)}",
      "[ReturnType<typeof g>] extends [number[]]",
      false,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=undefined)=>x)}",
      "[void[]] extends [ReturnType<typeof g>]",
      true,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=undefined)=>x)}",
      "[ReturnType<typeof g>] extends [void[]]",
      true,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=undefined)=>x)}",
      "[ReturnType<typeof g>] extends [undefined[]]",
      false,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=undefined)=>x)}",
      "[ReturnType<typeof g>] extends [number[]]",
      false,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map(x=>x)}",
      "[void[]] extends [ReturnType<typeof g>]",
      true,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map(x=>x)}",
      "[ReturnType<typeof g>] extends [void[]]",
      true,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map(x=>x)}",
      "[ReturnType<typeof g>] extends [undefined[]]",
      false,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map(x=>x)}",
      "[ReturnType<typeof g>] extends [number[]]",
      false,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=null!)=>x)}",
      "[void[]] extends [ReturnType<typeof g>]",
      true,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=null!)=>x)}",
      "[ReturnType<typeof g>] extends [void[]]",
      true,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=null!)=>x)}",
      "[ReturnType<typeof g>] extends [undefined[]]",
      false,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=null!)=>x)}",
      "[ReturnType<typeof g>] extends [number[]]",
      false,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=1 as never)=>x)}",
      "[void[]] extends [ReturnType<typeof g>]",
      true,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=1 as never)=>x)}",
      "[ReturnType<typeof g>] extends [void[]]",
      true,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=1 as never)=>x)}",
      "[ReturnType<typeof g>] extends [undefined[]]",
      false,
    ),
    (
      "declare const l:number[][]; function g(){return l.map(()=>{}).map((x=1 as never)=>x)}",
      "[ReturnType<typeof g>] extends [number[]]",
      false,
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>y??1).map(z=>[z]); function get() { return f(["a"]) }"#,
      "number extends ReturnType<typeof get>[number][number]",
      true,
    ),
    (
      r#"const f=<T,>(x:T[])=>x.map(y=>y??1).map(z=>[z]); function get() { return f(["a"]) }"#,
      "number extends ReturnType<typeof get>[number][number]",
      true,
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>y??1); function get() { return f(["a"]) }"#,
      "number extends ReturnType<typeof get>[number]",
      false,
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>y??1).map(z=>z); function get() { return f(["a"]) }"#,
      "number extends ReturnType<typeof get>[number]",
      false,
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>y??1).map(z=>[z] as const); function get() { return f(["a"]) }"#,
      "number extends ReturnType<typeof get>[number][number]",
      false,
    ),
  ] {
    assert_condition(declarations, condition, expected);
  }
}

/// A union of functions with one type parameter in each of them has one signature.
#[test]
fn test_alias_keys_of_calls_of_several_functions() {
  for (declarations, condition, expected) in [
    (
      "declare const f: (<T extends object>(p0:readonly T[])=>{x:T})|(<T extends object>(p0:T|T[])=>T[]); function get() { return f([()=>1]) }",
      "[ReturnType<typeof get>] extends [(() => number)[] | { x: () => number; }]",
      true,
    ),
    (
      "declare const f: (<T extends object>(p0:readonly T[])=>{x:T})|(<T extends object>(p0:T|T[])=>T[]); function get() { return f([()=>1]) }",
      "[(() => number)[] | { x: () => number; }] extends [ReturnType<typeof get>]",
      true,
    ),
    (
      r#"declare const f: (<const T>(p0:Partial<T>,p1?:Promise<T>)=>T|1)|((p0:object)=>"r"); function get() { return f({a:1}) }"#,
      r#"[ReturnType<typeof get>] extends [1 | "r" | { readonly a: 1; }]"#,
      true,
    ),
    (
      r#"declare const f: (<const T>(p0:Partial<T>,p1?:Promise<T>)=>T|1)|((p0:object)=>"r"); function get() { return f({a:1}) }"#,
      r#"[1 | "r" | { readonly a: 1; }] extends [ReturnType<typeof get>]"#,
      true,
    ),
    (
      r#"declare const f: (<const T>(p0:Partial<T>)=>()=>T)|{(p0:boolean):null;(p0:object):2}; function get() { return f({a:"a"}) }"#,
      r#"[ReturnType<typeof get>] extends [2 | (() => { readonly a: "a"; })]"#,
      true,
    ),
    (
      r#"declare const f: (<const T>(p0:Partial<T>)=>()=>T)|{(p0:boolean):null;(p0:object):2}; function get() { return f({a:"a"}) }"#,
      r#"[2 | (() => { readonly a: "a"; })] extends [ReturnType<typeof get>]"#,
      true,
    ),
    (
      "declare const f: {<T extends object>(p0:number,...r:[T,T]):T;(p0:number[]):1}|((p0:(v:string)=>unknown)=>null); function get() { return f(null!) }",
      "[ReturnType<typeof get>] extends [object | null]",
      true,
    ),
    (
      "declare const f: {<T extends object>(p0:number,...r:[T,T]):T;(p0:number[]):1}|((p0:(v:string)=>unknown)=>null); function get() { return f(null!) }",
      "[object | null] extends [ReturnType<typeof get>]",
      true,
    ),
    (
      r#"declare const f: {<T>(p0:T&{a:1},...r:[T,T]):()=>T;(p0:object):"r"}|(<const T>(p0:[T])=>T); function get() { return f(null!) }"#,
      "[ReturnType<typeof get>] extends [() => never]",
      true,
    ),
    (
      r#"declare const f: {<T>(p0:T&{a:1},...r:[T,T]):()=>T;(p0:object):"r"}|(<const T>(p0:[T])=>T); function get() { return f(null!) }"#,
      "[() => never] extends [ReturnType<typeof get>]",
      true,
    ),
    (
      r#"declare const f: ((p0:any)=>1)|{<T extends object>(p0:T):T|1;<T extends unknown[]>(p0:1,...r:[T,T]):T[]}; function get() { return f(()=>"a") }"#,
      "[ReturnType<typeof get>] extends [1 | unknown[][]]",
      true,
    ),
    (
      r#"declare const f: ((p0:any)=>1)|{<T extends object>(p0:T):T|1;<T extends unknown[]>(p0:1,...r:[T,T]):T[]}; function get() { return f(()=>"a") }"#,
      "[1 | unknown[][]] extends [ReturnType<typeof get>]",
      true,
    ),
    (
      r#"declare const f: {<T extends object>(p0:T[],...r:[T,T]):{x:T};<T extends object>(this:void,p0:T[]):"g"}|((p0:any)=>2); function get() { return f({a:1}) }"#,
      "[ReturnType<typeof get>] extends [2 | { x: object; }]",
      true,
    ),
    (
      r#"declare const f: {<T extends object>(p0:T[],...r:[T,T]):{x:T};<T extends object>(this:void,p0:T[]):"g"}|((p0:any)=>2); function get() { return f({a:1}) }"#,
      "[2 | { x: object; }] extends [ReturnType<typeof get>]",
      true,
    ),
    (
      "declare const f: {<T>(this:T,p0:T|undefined):[T];<T extends unknown[]>(p0:any,...r:T):()=>T}|(()=>1); function get() { return f(Promise.resolve(1)) }",
      "[ReturnType<typeof get>] extends [1 | (() => unknown[])]",
      true,
    ),
    (
      "declare const f: {<T>(this:T,p0:T|undefined):[T];<T extends unknown[]>(p0:any,...r:T):()=>T}|(()=>1); function get() { return f(Promise.resolve(1)) }",
      "[1 | (() => unknown[])] extends [ReturnType<typeof get>]",
      true,
    ),
    (
      "declare const f: (<const T>(p0:T&{a:1})=>T)|(<const T>(p0:object,...r:T[])=>{x:T}); function get() { return f({a:1}) }",
      "[ReturnType<typeof get>] extends [{ readonly a: 1; } | { x: { readonly a: 1; }; }]",
      true,
    ),
    (
      "declare const f: (<const T>(p0:T&{a:1})=>T)|(<const T>(p0:object,...r:T[])=>{x:T}); function get() { return f({a:1}) }",
      "[{ readonly a: 1; } | { x: { readonly a: 1; }; }] extends [ReturnType<typeof get>]",
      true,
    ),
    (
      r#"declare const f: (<T>(p0:T)=>()=>T)|{<T>(p0:T&string,...r:[a?:1]):"g";(p0:[1],...r:unknown[]):null}; function get() { return f(null!) }"#,
      r#"[ReturnType<typeof get>] extends ["g" | (() => never)]"#,
      true,
    ),
    (
      r#"declare const f: (<T>(p0:T)=>()=>T)|{<T>(p0:T&string,...r:[a?:1]):"g";(p0:[1],...r:unknown[]):null}; function get() { return f(null!) }"#,
      r#"["g" | (() => never)] extends [ReturnType<typeof get>]"#,
      true,
    ),
    (
      "declare const f: (<T extends object>(p0:T&string)=>T[])|((p0:(v:string)=>unknown)=>null); function get() { return f(null!) }",
      "[ReturnType<typeof get>] extends [object[] | null]",
      true,
    ),
    (
      "declare const f: (<T extends object>(p0:T&string)=>T[])|((p0:(v:string)=>unknown)=>null); function get() { return f(null!) }",
      "[object[] | null] extends [ReturnType<typeof get>]",
      true,
    ),
    (
      r#"declare const f: (<const T>(p0:Partial<T>,...r:[a?:1])=>()=>T)|{():null;(this:unknown,p0:1|2,...r:unknown[]):"r"}; function get() { return f(1) }"#,
      "[ReturnType<typeof get>] extends [null | (()=>{toFixed:(fractionDigits?:number)=>string})]",
      true,
    ),
    (
      r#"declare const f: (<const T>(p0:Partial<T>,...r:[a?:1])=>()=>T)|{():null;(this:unknown,p0:1|2,...r:unknown[]):"r"}; function get() { return f(1) }"#,
      "[null | (()=>{toFixed:(fractionDigits?:number)=>string})] extends [ReturnType<typeof get>]",
      false,
    ),
    (
      r#"declare const f: (<T extends object>(p0:T|null)=>[T])|(<T extends object>(p0:NoInfer<T>)=>1); function get() { return f(()=>"a") }"#,
      r#"[ReturnType<typeof get>] extends [1 | [() => "a"]]"#,
      true,
    ),
    (
      r#"declare const f: (<T extends object>(p0:T|null)=>[T])|(<T extends object>(p0:NoInfer<T>)=>1); function get() { return f(()=>"a") }"#,
      r#"[1 | [() => "a"]] extends [ReturnType<typeof get>]"#,
      true,
    ),
    (
      "declare const f: (<T extends object>(p0:T)=>[T])|(<T extends object>(p0:NoInfer<T>)=>T[]); function get() { return f([()=>1]) }",
      "[ReturnType<typeof get>] extends [[(() => 1)[]] | (() => 1)[][]]",
      true,
    ),
    (
      "declare const f: (<T extends object>(p0:T)=>[T])|(<T extends object>(p0:NoInfer<T>)=>T[]); function get() { return f([()=>1]) }",
      "[[(() => 1)[]] | (() => 1)[][]] extends [ReturnType<typeof get>]",
      true,
    ),
    (
      r#"declare const f: ((p0:()=>"a",p1?:"a")=>2)|((p0:(v:string)=>unknown,...r:number[])=>1)|{<T>(p0:Promise<T>):T[];<T,U=T>(this:void,p0:T|null,p1?:Partial<T>):[T]}; function get() { return f(()=>"a") }"#,
      "[ReturnType<typeof get>] extends [2 | 1 | [unknown]]",
      true,
    ),
    (
      r#"declare const f: ((p0:()=>"a",p1?:"a")=>2)|((p0:(v:string)=>unknown,...r:number[])=>1)|{<T>(p0:Promise<T>):T[];<T,U=T>(this:void,p0:T|null,p1?:Partial<T>):[T]}; function get() { return f(()=>"a") }"#,
      "[2 | 1 | [unknown]] extends [ReturnType<typeof get>]",
      true,
    ),
    (
      r#"declare const f: {(this:unknown,p0:any,...r:number[]):"r";<T extends string|number>(this:T,p0:T|(()=>T)):T|1}|{(this:void):1;(p0:{a:number}):null}; function get() { return f(1 as const) }"#,
      r#"[ReturnType<typeof get>] extends [1 | "r"]"#,
      true,
    ),
    (
      r#"declare const f: {(this:unknown,p0:any,...r:number[]):"r";<T extends string|number>(this:T,p0:T|(()=>T)):T|1}|{(this:void):1;(p0:{a:number}):null}; function get() { return f(1 as const) }"#,
      r#"[1 | "r"] extends [ReturnType<typeof get>]"#,
      true,
    ),
    (
      r#"declare const f: {(this:unknown,p0:unknown,p1:boolean):"r";<T>(p0:Promise<T>,...r:unknown[]):[T]}|((p0:object)=>"r"); function get() { return f(Promise.resolve(1),[1] as const) }"#,
      r#"[ReturnType<typeof get>] extends ["r" | [number]]"#,
      true,
    ),
    (
      r#"declare const f: {(this:unknown,p0:unknown,p1:boolean):"r";<T>(p0:Promise<T>,...r:unknown[]):[T]}|((p0:object)=>"r"); function get() { return f(Promise.resolve(1),[1] as const) }"#,
      r#"["r" | [number]] extends [ReturnType<typeof get>]"#,
      true,
    ),
    (
      r#"declare const f: {(p0:undefined):"r";<T>(p0:NoInfer<T>):1}|(<const T>(p0:T&{},...r:unknown[])=>T); function get() { return f(()=>1,[1] as const) }"#,
      "[ReturnType<typeof get>] extends [1 | (() => 1)]",
      true,
    ),
    (
      r#"declare const f: {(p0:undefined):"r";<T>(p0:NoInfer<T>):1}|(<const T>(p0:T&{},...r:unknown[])=>T); function get() { return f(()=>1,[1] as const) }"#,
      "[1 | (() => 1)] extends [ReturnType<typeof get>]",
      true,
    ),
  ] {
    assert_condition(declarations, condition, expected);
  }
}

/// The body of a callback sees the type of its parameter without `undefined` if there is a default value, and TypeScript keeps what an array knew about literals.
#[test]
fn test_alias_keys_of_callbacks_with_default_values() {
  for (declarations, expected) in [
    ("declare const l:void[]; const r=l.map((x=1 as never)=>x)", "void[]"),
    ("declare const l:(void|1)[]; const r=l.map((x=1)=>x)", "(void | 1)[]"),
    (
      "declare const l:(void|1)[]; const r=l.map((x=1 as never)=>x)",
      "(void | 1)[]",
    ),
    ("declare const l:(undefined|1)[]; const r=l.map((x=1)=>x)", "1[]"),
    (
      "declare const l:(undefined|1)[]; const r=l.map((x=undefined)=>x)",
      "(1 | undefined)[]",
    ),
    (
      "declare const l:(undefined|1)[]; const r=l.map((x=1 as 1|undefined)=>x)",
      "(1 | undefined)[]",
    ),
    (
      "declare const l:undefined[]; const r=l.map((x=undefined)=>x)",
      "undefined[]",
    ),
    (
      "declare const l:undefined[]; const r=l.map((x=1 as never)=>x)",
      "never[]",
    ),
    ("declare const l:void[]; const r=l.map((x=undefined)=>x)", "void[]"),
    ("declare const l:any[]; const r=l.map((x=1)=>x)", "any[]"),
    (
      r#"declare const l:(void|string)[]; const r=l.map((x="b")=>x)"#,
      "(string | void)[]",
    ),
    (
      "declare const l:(void|string)[]; const r=l.map((x=1 as any)=>x)",
      "(string | void)[]",
    ),
    (
      "declare const l:(void|string)[]; const r=l.map((x=undefined)=>x)",
      "(string | void)[]",
    ),
    (
      "declare const l:(undefined|string)[]; const r=l.map((x=void 0)=>x)",
      "(string | undefined)[]",
    ),
    (
      "declare function f<U>(g:(a?:1)=>U):U; const r=f((x=undefined)=>x)",
      "1 | undefined",
    ),
    (
      "declare function f<U>(g:(a:void)=>U):U; const r=f((x=undefined)=>x)",
      "void",
    ),
    ("declare function f<U>(g:(a?:void|1)=>U):U; const r=f((x=1)=>x)", "1"),
    (
      "declare function f<U>(g:(a?:void|1)=>U):U; const r=f((x=undefined)=>x)",
      "void | 1 | undefined",
    ),
    ("declare function f<U>(g:(a:{q?:1})=>U):U; const r=f(({q=1})=>q)", "1"),
    (
      "declare function f<U>(g:(a:{q:void|1})=>U):U; const r=f(({q=1})=>q)",
      "1",
    ),
    (
      "declare function f<U>(g:(a:{q:void})=>U):U; const r=f(({q=undefined})=>q)",
      "undefined",
    ),
    ("function f(x:void|1=1){return x} const r=f()", "void | 1"),
    ("function f(x:1|undefined=1){return x} const r=f()", "1"),
    ("function f(x:1|undefined=1 as any){return x} const r=f()", "1"),
    (
      "function f(x:1|undefined=1){return x} const r:ReturnType<typeof f> extends 1?1:2=null!",
      "1",
    ),
    (
      "function f(x:1|undefined=1){return x} const r:1 extends ReturnType<typeof f>?1:2=null!",
      "1",
    ),
    (
      "function f(x:1|undefined=1){return x} const r:undefined extends ReturnType<typeof f>?1:2=null!",
      "2",
    ),
    ("function f(x:1|2|undefined=1){return x} const r=f()", "1 | 2"),
    (
      "declare function f<U>(g:(a:{q?:1})=>U):U; const r=f(({q=2})=>q)",
      "number",
    ),
    (
      "declare function f<U>(g:(a:{q?:number})=>U):U; const r=f(({q=2})=>q)",
      "number",
    ),
    (
      r#"declare function f<U>(g:(a:{q?:number|"b"})=>U):U; const r=f(({q="b"})=>q)"#,
      r#"number | "b""#,
    ),
    ("declare function f<U>(g:(a:[1?])=>U):U; const r=f(([q=1])=>q)", "1"),
    (
      "declare function f<U>(g:(a:[1?])=>U):U; const r=f(([q=2])=>q)",
      "number",
    ),
    (
      "declare function f<U>(g:(a:{q?:{a:1}})=>U):U; const r=f(({q={a:1}})=>q)",
      "{ a: 1; }",
    ),
    (
      "declare function f<U>(g:(a:{q?:{a:1}})=>U):U; const r=f(({q:{a}={a:1}})=>a)",
      "1",
    ),
    ("declare const o:{q?:1}; const {q=1}=o; const r=q", "1"),
    ("declare const o:{q?:1}; let {q=2}=o; const r=q", "number"),
    (
      "declare function f<U>(g:(a:{q?:1},b?:2)=>U):U; const r=f(({q=1},b=2)=>[q,b])",
      "(1 | 2)[]",
    ),
    ("function f({q=1}:{q?:1}){return q} const r=f({})", "1"),
    (
      "function f({q=undefined}:{q?:1}){return q} const r=f({})",
      "1 | undefined",
    ),
    (
      "function f(x:1|undefined=1){x=undefined; return x} const r=f()",
      "undefined",
    ),
    (
      "function f(x:1|2|undefined=1){if(x===1)return x; return [x]} const r=f()",
      "1 | 2[]",
    ),
    ("function f(x?:number){return x} const r=f()", "number | undefined"),
    (
      "function f(x:number|undefined=1){const g=()=>x; return g()} const r=f()",
      "number",
    ),
    (
      "function f(x:{a?:1}|undefined={}){return x.a} const r=f()",
      "1 | undefined",
    ),
    ("function f(x:{a:1}|undefined={a:1}){return x} const r=f()", "{ a: 1; }"),
    (
      r#"class C{m(x:string|undefined="a"){return x}} const r=new C().m()"#,
      "string",
    ),
    (r#"const f=(x:string|undefined="a")=>x; const r=f()"#, "string"),
    (
      "const f=(x:string|null|undefined=null)=>x; const r=f()",
      "string | null",
    ),
    (
      "const f=(x:string|undefined=void 0)=>x; const r=f()",
      "string | undefined",
    ),
    (r#"const f=(x:string|undefined="a",y=x)=>y; const r=f()"#, "string"),
    (
      "declare const u:string|undefined; const f=(x:string|undefined=u)=>x; const r=f()",
      "string | undefined",
    ),
    (
      r#"const f=(x:string|undefined="a")=>x; const r:Parameters<typeof f>=null!"#,
      "[x?: string | undefined]",
    ),
    (
      "declare const l:(string|undefined)[]; const r=l.map(y=>y??1)",
      "(string | 1)[]",
    ),
    (
      "declare const l:(string|undefined)[]; const r=l.map(y=>y??1).map(z=>[z])",
      "(string | number)[][]",
    ),
    (
      "declare const l:(string|undefined)[]; const r=l.map(y=>y??1).map(z=>({z}))",
      "{ z: string | number; }[]",
    ),
    (
      "declare const l:(string|undefined)[]; const r=l.map(y=>y??1).map(z=>z).map(z=>[z])",
      "(string | number)[][]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>y??1).map(z=>[z]); const r=f(["a"])"#,
      "(string | number)[][]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>y??1).map(z=>({z})); const r=f(["a"])"#,
      "{ z: string | number; }[]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>y??1).map(z=>z); const r=f(["a"])"#,
      "(string | 1)[]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>y??1).map(z=>z).map(z=>[z]); const r=f(["a"])"#,
      "(string | number)[][]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>y??1); const r=f(["a"]).map(z=>[z])"#,
      "(string | number)[][]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>Math.random()>.5?y:1).map(z=>[z]); const r=f(["a"])"#,
      "(string | number)[][]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>Math.random()>.5?y:1).map(z=>{const w=z; return w}); const r=f(["a"])"#,
      "(string | 1)[]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>Math.random()>.5?y:1).map(z=>{let w=z; return w}); const r=f(["a"])"#,
      "(string | number)[]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>Math.random()>.5?[y]:1).map(z=>[z]); const r=f(["a"])"#,
      "(number | string[])[][]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>y||"q").map(z=>[z]); const r=f([1])"#,
      "(string | number)[][]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>1).map(z=>[z]); const r=f(["a"])"#,
      "number[][]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>Math.random()>.5?2:1).map(z=>[z]); const r=f(["a"])"#,
      "number[][]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>y??(1 as const)).map(z=>[z]); const r=f(["a"])"#,
      "(string | 1)[][]",
    ),
    (
      r#"const f=<T,>(x:T)=>[x].map(y=>y??1).map(z=>[z]); const r=f("a")"#,
      "(string | number)[][]",
    ),
    (r#"const f=<T,>(x:T)=>[x??1]; const r=f("a")"#, "(string | number)[]"),
    (r#"const f=<T,>(x:T)=>x??1; const r=f("a")"#, r#"1 | "a""#),
    (
      r#"const f=<T,>(x:T)=>{let z=x??1; return z}; const r=f("a")"#,
      r#"number | "a""#,
    ),
    (
      r#"declare function g<U>(c:()=>U):U; const f=<T,>(x:T)=>[g(()=>x??1)]; const r=f("a")"#,
      "(string | number)[]",
    ),
    (
      r#"declare function g<U>(c:()=>U):U; const f=<T,>(x:T)=>{let q=g(()=>x??1);return q}; const r=f("a")"#,
      r#"number | "a""#,
    ),
    (
      "declare function g<U>(c:()=>U):{u:U}; declare const b:string|undefined; let r=g(()=>b??1).u",
      "string | number",
    ),
    (
      "declare function g<U>(c:()=>U):{u:U}; declare const b:boolean; let r=g(()=>b?1:2).u",
      "number",
    ),
    (
      r#"declare function g<U>(c:()=>U):{u:U}; declare const b:boolean; let r=[g(()=>b?1:"a")]"#,
      r#"{ u: 1 | "a"; }[]"#,
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.flatMap(y=>[y??1]); const r=f(["a"])"#,
      "(string | number)[]",
    ),
    (
      r#"const f=<T,>(x:readonly T[])=>x.map(y=>y??1).flatMap(y=>[y]); const r=f(["a"])"#,
      "(string | number)[]",
    ),
    (
      "class C<T>{x!:T[]; m(){return this.x.map(y=>y??1).map(z=>[z])}} const r=new C<string>().m()",
      "(string | number)[][]",
    ),
    (
      r#"function f<T>(x:T[]){return x.map(y=>y??1).map(z=>[z])} const r=f(["a"])"#,
      "(string | number)[][]",
    ),
    (
      r#"function f<T>(x:T[]){const q=x.map(y=>y??1); return q.map(z=>[z])} const r=f(["a"])"#,
      "(string | number)[][]",
    ),
    (
      r#"function f<T>(x:T[]){return x.map(y=>({y:y??1})).map(z=>[z.y])} const r=f(["a"])"#,
      "(string | number)[][]",
    ),
    (
      "declare const l:(string|undefined)[]; const q=l.map(y=>y??1); let r=q[0]",
      "string | number",
    ),
    (
      "declare const l:(string|undefined)[]; const q=l.map(y=>y??1); let r=q.pop()",
      "string | number | undefined",
    ),
    (
      "declare const l:(string|undefined)[]; const q=l.map(y=>y??1); declare function h<A,B>(a:A[],f:(a:A)=>B):B; let r=h(q,z=>[z])",
      "(string | number)[]",
    ),
    (
      "declare const l:(string|undefined)[]; const q=l.map(y=>y??1); declare function h<A>(a:A[]):A; let r=h(q)",
      "string | number",
    ),
    (
      "declare function g<U>(c:()=>U):U[]; declare const b:string|undefined; let r=g(()=>b??1)[0]",
      "string | number",
    ),
    (
      "declare function g<U>(c:()=>U):U[]; declare const b:string|undefined; let r=g(()=>b??1).map(z=>[z])",
      "(string | number)[][]",
    ),
    (
      "declare function g<U>(c:()=>U):U[]; declare const b:boolean; let r=g(()=>b?1:2).map(z=>[z])",
      "number[][]",
    ),
    (
      "declare function g<U>(c:()=>U):U[]; declare const b:boolean; let r=g(()=>b?1:2).map(z=>z)",
      "(1 | 2)[]",
    ),
    (
      "declare function g<U>(c:()=>U):{u:U}; declare const b:boolean; const q=g(()=>b?1:2); declare function h<A,B>(a:{u:A},f:(a:A)=>B):B; let r=h(q,z=>z)",
      "number",
    ),
    (
      "declare function g<U>(c:()=>U):{u:U,m<B>(f:(a:U)=>B):B}; declare const b:boolean; const q=g(()=>b?1:2); let r=q.m(z=>{let w=z;return w})",
      "number",
    ),
    (
      "declare function g<U>(c:()=>U):Promise<U>; declare const b:boolean; const q=g(()=>b?1:2); let r=q.then(z=>[z])",
      "Promise<number[]>",
    ),
    ("declare const b:boolean; const r=[b?1:2].map(x=>[x])", "number[][]"),
    ("declare const b:boolean; const q=()=>b?1:2; let r=q()", "number"),
    (
      "declare const l:(string|undefined)[]; const [z]=l.map(y=>y??1); let r=z",
      "string | number",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// `Omit<T, K>` and `Pick<T, K>` also exist for unions, primitive types, functions and lists.
#[test]
fn test_alias_keys_of_selected_members() {
  for (declarations, expected) in [
    (
      r#"declare const r: Omit<never,"a">"#,
      "{ [x: string]: never; [x: number]: never; [x: symbol]: never; }",
    ),
    (r#"declare const r: Pick<never,"a">"#, "{ a: never; }"),
    (
      "declare const r: Pick<never,keyof never>",
      "{ [x: string]: never; [x: number]: never; [x: symbol]: never; }",
    ),
    (
      "declare const r: Record<keyof never,1>",
      "{ [x: string]: 1; [x: number]: 1; [x: symbol]: 1; }",
    ),
    (
      "declare const r: Omit<never,string>",
      "{ [x: number]: never; [x: symbol]: never; }",
    ),
    (
      "declare const r: Omit<never,never>",
      "{ [x: string]: never; [x: number]: never; [x: symbol]: never; }",
    ),
    (
      "declare const r: {[K in string|number|symbol]:1}",
      "{ [x: string]: 1; [x: number]: 1; [x: symbol]: 1; }",
    ),
    (
      r#"declare const r: {[K in "a"|number]:never[K]}"#,
      "{ [x: number]: never; a: never; }",
    ),
    (
      r#"declare const r: Omit<any,"a">"#,
      "{ [x: string]: any; [x: number]: any; [x: symbol]: any; }",
    ),
    (r#"declare const r: Pick<any,"a">"#, "{ a: any; }"),
    (r#"declare const r: Omit<unknown,"a">"#, "{}"),
    (
      r#"declare const r: Omit<{[k:string]:1},"a">"#,
      "{ [x: string]: 1; [x: number]: 1; }",
    ),
    (
      r#"declare const r: Omit<{a?:1,readonly b:2},"a">"#,
      "{ readonly b: 2; }",
    ),
    (r#"declare const r: Omit<{a:1}|{b:1},"a">"#, "{}"),
    ("declare const r: Omit<{a:1},string>", "{}"),
    ("declare const r: Omit<{1:1,a:2},1>", "{ a: 2; }"),
    (r#"declare const r: Pick<1[],"length">"#, "{ length: number; }"),
    (
      r#"declare const r: Pick<1[],"push">"#,
      "{ push: (...items: 1[]) => number; }",
    ),
    (
      r#"declare const r: Pick<1[],"concat">"#,
      "{ concat: { (...items: ConcatArray<1>[]): 1[]; (...items: (1 | ConcatArray<1>)[]): 1[]; }; }",
    ),
    (
      r#"declare const r: Pick<1[],"map">"#,
      "{ map: <U>(callbackfn: (value: 1, index: number, array: 1[]) => U, thisArg?: any) => U[]; }",
    ),
    (
      r#"declare const r: Pick<1[],"toString">"#,
      "{ toString: () => string; }",
    ),
    (
      "declare const r: Pick<1[],typeof Symbol.iterator>",
      "{ [Symbol.iterator]: () => ArrayIterator<1>; }",
    ),
    (
      r#"declare const r: Pick<1[],"at">"#,
      "{ at: (index: number) => 1 | undefined; }",
    ),
    (
      r#"declare const r: Pick<1[],"filter">"#,
      "{ filter: { <S extends 1>(predicate: (value: 1, index: number, array: 1[]) => value is S, thisArg?: any): S[]; (predicate: (value: 1, index: number, array: 1[]) => unknown, thisArg?: any): 1[]; }; }",
    ),
    (
      r#"declare const r: Pick<1[],"sort">"#,
      "{ sort: (compareFn?: ((a: 1, b: 1) => number) | undefined) => 1[]; }",
    ),
    (r#"declare const o:Omit<1[],"a">; const r=o.length"#, "number"),
    (r#"declare const o:Omit<1[],"a">; const r=o[0]"#, "1"),
    (r#"declare const o:Omit<1[],"a">; const r=o.map(x=>[x])"#, "1[][]"),
    (r#"declare const r: keyof Omit<1[],"a"> extends keyof 1[]?1:2"#, "1"),
    (r#"declare const r: keyof 1[] extends keyof Omit<1[],"a">?1:2"#, "1"),
    (r#"declare const r: Omit<1[],"a"> extends Omit<number[],"a">?1:2"#, "1"),
    (r#"declare const r: Omit<number[],"a"> extends Omit<1[],"a">?1:2"#, "2"),
    (r#"declare const r: Pick<{a:3,b:2}&{a:1},"a">"#, "{ a: never; }"),
    (
      r#"declare const r: Omit<{a:3,b:2}&{a:1},"a">"#,
      "{ [x: string]: never; [x: number]: never; [x: symbol]: never; }",
    ),
    (r#"declare const r: Pick<1&{a:1},"a">"#, "{ a: 1; }"),
    (
      r#"declare const r: Pick<string&{a:1},"length">"#,
      "{ readonly length: number; }",
    ),
    (
      r#"declare const r: Omit<never&{a:1},"a">"#,
      "{ [x: string]: never; [x: number]: never; [x: symbol]: never; }",
    ),
    (
      "declare const r: keyof (1&{a:1})",
      r#""a" | "toString" | "toLocaleString" | "valueOf" | "toFixed" | "toExponential" | "toPrecision""#,
    ),
    (
      r#"declare const r: (1&{a:1})["toFixed"]"#,
      "(fractionDigits?: number | undefined) => string",
    ),
    (
      r#"declare const r: keyof Omit<1&{a:1},"a">"#,
      r#""toString" | "toLocaleString" | "valueOf" | "toFixed" | "toExponential" | "toPrecision""#,
    ),
    (
      r#"declare const r: Omit<1&{a:1},"a">["toFixed"]"#,
      "(fractionDigits?: number | undefined) => string",
    ),
    (
      r#"declare const r: Omit<1&{a:1},"a">["toString"]"#,
      "(radix?: number | undefined) => string",
    ),
    (r#"declare const r: Omit<1&{a:1},"a">["valueOf"]"#, "() => number"),
    (
      r#"declare const r: Omit<1&{a:1},"a">["toLocaleString"]"#,
      "{ (locales?: string | string[] | undefined, options?: Intl.NumberFormatOptions | undefined): string; (locales?: Intl.LocalesArgument, options?: Intl.NumberFormatOptions | undefined): string; }",
    ),
    (
      r#"declare const r: Omit<1&{a:1},"a">["toPrecision"]"#,
      "(precision?: number | undefined) => string",
    ),
    (
      r#"declare const r: keyof Omit<1&{a:1},"a"> extends keyof number?1:2"#,
      "1",
    ),
    (
      r#"declare const r: keyof number extends keyof Omit<1&{a:1},"a">?1:2"#,
      "1",
    ),
    (r#"declare const r: Omit<1&{a:1},"a"> extends {toFixed:any}?1:2"#, "1"),
    (r#"declare const r: Omit<1&{a:1},"a"> extends {a:any}?1:2"#, "2"),
    (r#"declare const r: Omit<1&{a:1},"a"> extends {a?:any}?1:2"#, "2"),
    (r#"declare const r: 1 extends Omit<1&{a:1},"a">?1:2"#, "1"),
    (r#"declare const r: Omit<1,"a"> extends Omit<1&{a:1},"a">?1:2"#, "1"),
    (r#"declare const r: Omit<1&{a:1},"a"> extends Omit<1,"a">?1:2"#, "1"),
    (
      r#"declare const r: Pick<1&{a:1},"toFixed">"#,
      "{ toFixed: (fractionDigits?: number | undefined) => string; }",
    ),
    (
      r#"declare const r: Pick<1&{a:1},"valueOf"|"toString">"#,
      "{ toString: (radix?: number | undefined) => string; valueOf: () => number; }",
    ),
    (
      r#"declare const r: (1&{a:1})["toLocaleString"]"#,
      "{ (locales?: string | string[] | undefined, options?: Intl.NumberFormatOptions | undefined): string; (locales?: Intl.LocalesArgument, options?: Intl.NumberFormatOptions | undefined): string; }",
    ),
    (
      r#"type P<T>=Pick<T&{a:1},"a"&keyof(T&{a:1})>; declare const r: P<{a:3,b:2}>"#,
      "{ a: never; }",
    ),
    (
      "type P<T>=keyof(T&{a:1}); declare const r: P<{a:3,b:2}>",
      r#""a" | "b""#,
    ),
    (
      r#"interface A<T>{f():Pick<T&{a:1},"a"&keyof(T&{a:1})>} declare const r:ReturnType<A<{a:3,b:2}>["f"]>"#,
      "{ a: never; }",
    ),
    (
      r#"interface A<T>{f():Pick<T&{a:1},"a">} declare const r:ReturnType<A<{a:3,b:2}>["f"]>"#,
      "{ a: never; }",
    ),
    (
      r#"interface A<T>{f():Pick<T&{a:1},"a">} declare const r:A<{a:1,b:2}> extends {f():{a:never}}?1:2"#,
      "2",
    ),
    (
      r#"interface A<T>{f():Pick<T&{a:1},"a">} declare const r:{f():{a:1}} extends A<{a:3,b:2}>?1:2"#,
      "2",
    ),
    (
      r#"declare function f<T>(x:Pick<T,keyof T>):T; const r=f([1,"a"])"#,
      "(string | number)[]",
    ),
    (
      "declare function f<T>(x:Pick<T,keyof T>):T; const r=f([1] as const)",
      "readonly [1]",
    ),
    (
      "declare function f<const T>(x:Pick<T,keyof T>):T; const r=f([1])",
      "readonly [1]",
    ),
    (
      "declare function f<T extends object>(x:Pick<T,keyof T>):T; const r=f([1])",
      "number[]",
    ),
    (
      "declare function f<T,K extends keyof T>(x:Pick<T,K>):T; const r=f([1])",
      "number[]",
    ),
    (
      "declare function f<T extends number[]>(x:Pick<T,keyof T>):T; const r=f([1])",
      "1[]",
    ),
    (
      "declare function f<T extends 1[]>(x:Pick<T,keyof T>):T; const r=f([1])",
      "1[]",
    ),
    (
      "declare function f<T extends unknown[]>(x:Pick<T,keyof T>):T; const r=f([1])",
      "number[]",
    ),
    (
      "declare function f<T extends [number]>(x:Pick<T,keyof T>):T; const r=f([1])",
      "[1]",
    ),
    (
      "declare function f<T extends (()=>number)[]>(x:Pick<T,keyof T>):T; const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare function f<T>(x:Partial<Pick<T,keyof T>>):T; const r=f([1])",
      "[number]",
    ),
    (
      "type P<T>=Pick<T,keyof T>; declare function f<T>(x:P<T>):T; const r=f([1])",
      "number[]",
    ),
    (
      "declare function f<T>(x:Pick<T,keyof T>|null):T; const r=f([1])",
      "number[]",
    ),
    (
      "declare function f<T>(x:Pick<T,keyof T>,...y:T[]):T; const r=f([1],[2])",
      "number[]",
    ),
    (
      "declare function f<T>(x:Pick<T,keyof T>):T; const r=f({a:[1],b:()=>1})",
      "{ a: number[]; b: () => 1; }",
    ),
    (
      "declare const r: number[] extends {readonly [Symbol.unscopables]:number}?1:2",
      "2",
    ),
    (
      r#"type O=Omit<1[],"a">; declare const r: O extends {length:number}?1:2"#,
      "1",
    ),
    (r#"type O=Omit<1[],"a">; declare const r: {} extends O?1:2"#, "2"),
    (
      r#"type O=Omit<1[],"a">; declare const r: O extends {[k:number]:1}?1:2"#,
      "1",
    ),
    (
      r#"type O=Omit<1[],"a">; declare const r: O extends {[k:number]:2}?1:2"#,
      "2",
    ),
    (
      r#"type O=Omit<1[],"a">; declare const r: O extends {push(...a:1[]):number}?1:2"#,
      "1",
    ),
    (r#"type O=Omit<1[],"a">; declare const r: 2[] extends O?1:2"#, "2"),
    (r#"type O=Omit<1[],"a">; declare const r: O extends {q:1}?1:2"#, "2"),
    (r#"type O=Omit<1[],"a">; declare const r: O["length"]"#, "number"),
    (r#"type O=Omit<1[],"a">; declare const r: O[number]"#, "1"),
    (
      r#"type O=Omit<1[],"a">; declare const r: keyof O extends string?1:2"#,
      "2",
    ),
    (
      r#"type O=Omit<1[],"a">; declare const r: "length" extends keyof O?1:2"#,
      "1",
    ),
    (r#"type O=Omit<1[],"a">; declare const r: "a" extends keyof O?1:2"#, "2"),
    (
      r#"type O=Omit<1[],"a">; declare const r: O extends Iterable<1>?1:2"#,
      "1",
    ),
    (
      r#"type O=Omit<1[],"a">; declare const r: O extends {[Symbol.iterator]():ArrayIterator<1>}?1:2"#,
      "1",
    ),
    (
      r#"type O=Omit<1[],"a">; declare const r: {[k:number]:1,length:number} extends O?1:2"#,
      "2",
    ),
    (
      r#"type O=Omit<1[],"a">; declare const r: O extends {readonly [Symbol.unscopables]:unknown}?1:2"#,
      "1",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// `void` and the type of `this` are candidates like all other ones.
#[test]
fn test_alias_keys_of_candidates_for_receivers() {
  for (declarations, expected) in [
    (
      "declare const v:void; declare function f<T>(a:T,b:T):T; const r=f(undefined,v)",
      "void | undefined",
    ),
    (
      "declare const v:void; declare function f<T>(a:T,b:T):T; const r=f(v,null)",
      "void | null",
    ),
    (
      r#"declare const v:void; declare function f<T>(a:T,b:T):T; declare function f(...a:any[]):"z"; const r=f(v,1)"#,
      r#""z""#,
    ),
    (
      r#"declare const v:void; declare function f<T>(a:T,b:T):T; declare function f(...a:any[]):"z"; const r=f(1,v)"#,
      r#""z""#,
    ),
    (
      r#"declare const v:void|1; declare function f<T>(a:T,b:T):T; declare function f(...a:any[]):"z"; const r=f(v,1)"#,
      "void | 1",
    ),
    (
      r#"declare const v:void|{a:1}; declare function f<T>(a:T,b:T):T; declare function f(...a:any[]):"z"; const r=f(v,{a:1})"#,
      "void | { a: 1; }",
    ),
    (
      "declare const v:void; declare function f<T>(a:()=>T,b:()=>T):T; const r=f(()=>v,()=>1)",
      "void",
    ),
    (
      "declare const v:void; declare function f<T>(a:()=>T,b:()=>T):T; const r=f(()=>undefined,()=>{})",
      "void | undefined",
    ),
    (
      "declare const v:void; declare const b:boolean; const r=b?v:undefined",
      "void",
    ),
    (
      "declare const v:void; declare function f<T>(...a:T[]):T; const r=f(undefined,1,null)",
      "1 | null | undefined",
    ),
    (
      "declare const f: {<T>(this:T,p0:T|undefined):[T];<T extends unknown[]>(p0:any,...r:T):()=>T}; const r=f(Promise.resolve(1))",
      "() => []",
    ),
    (
      r#"declare const f: {<T>(this:T,p0:T|undefined):[T];(p0:any):"b"}; const r=f(1)"#,
      r#""b""#,
    ),
    (
      r#"declare const f: {<T>(this:T,p0:T):[T];(p0:any):"b"}; const r=f(1)"#,
      r#""b""#,
    ),
    (
      r#"declare const f: {<T>(this:T,p0:T):[T];(p0:any):"b"}; const r=f(null!)"#,
      "[void]",
    ),
    (
      r#"declare const f: {<T>(this:T,p0:1):[T];(p0:any):"b"}; const r=f(1)"#,
      "[void]",
    ),
    (
      "declare const f: {<T>(this:T,p0:T|undefined):[T];<T extends unknown[]>(p0:any,...r:T):()=>T}|(()=>1); const r=f(1)",
      "1 | (() => unknown[])",
    ),
    (
      "declare const f: (<T extends unknown[]>(p0:any,...r:T)=>()=>T)|(()=>1); const r=f(1)",
      "1 | (() => unknown[])",
    ),
    (
      "declare const f: (<T extends unknown[]>(...r:T)=>()=>T)|(()=>1); const r=f(1,2)",
      "1 | (() => unknown[])",
    ),
    (
      "declare const o:{m:{<T>(this:T,p0:T|undefined):[T];<T extends unknown[]>(p0:any,...r:T):()=>T}|(()=>1),q:1}; const r=o.m(1)",
      "1 | (() => unknown[])",
    ),
    (
      r#"declare const f: {(this:unknown,p0:any):"r";(this:void):1}|{(this:void):2;(p0:{a:number}):null}; const r=f({a:1})"#,
      r#"2 | "r""#,
    ),
    (
      r#"declare const f: {(this:void,p0:any):"r";(p0:1,p1:1):1}|{(this:unknown,p0:any):2;(p0:{a:number}):null}; const r=f({a:1})"#,
      r#"2 | "r""#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A literal keeps its parts for `const T` next to other types and in the signatures of a union.
#[test]
fn test_alias_keys_of_const_type_parameters_in_unions() {
  for (declarations, expected) in [
    (
      "declare const f: (<const T>(p0:Partial<T>)=>T); const r=f({a:1})",
      "{ readonly a: 1; }",
    ),
    (
      "declare const f: (<const T>(p0:Partial<T>&object)=>T); const r=f({a:1})",
      "{ readonly a: 1; }",
    ),
    (
      "declare const f: (<const T>(p0:Partial<T>&{a:1})=>T); const r=f({a:1})",
      "{ readonly a: 1; }",
    ),
    (
      "declare const f: (<const T>(p0:Partial<T>&{})=>T); const r=f({a:1})",
      "{ readonly a: 1; }",
    ),
    (
      "declare const f: (<const T>(p0:Readonly<T>&object)=>T); const r=f({a:1})",
      "{ a: 1; }",
    ),
    (
      "declare const f: (<const T>(p0:{[K in keyof T]:T[K]}&object)=>T); const r=f({a:1})",
      "{ readonly a: 1; }",
    ),
    (
      "declare const f: (<const T>(p0:{q:T}&object)=>T); const r=f({q:{a:1}})",
      "{ readonly a: 1; }",
    ),
    (
      "declare const f: (<const T>(p0:[T]&object)=>T); const r=f([{a:1}])",
      "{ readonly a: 1; }",
    ),
    (
      r#"declare const f: (<T extends object>(p0:NoInfer<T>&T)=>[T]); const r=f(()=>"a")"#,
      r#"[() => "a"]"#,
    ),
    (
      r#"declare const f: (<T extends object>(p0:NoInfer<T>&(T|null))=>[T]); const r=f(()=>"a")"#,
      r#"[() => "a"]"#,
    ),
    (
      r#"declare const f: (<T extends object>(p0:(T&NoInfer<T>)|(null&NoInfer<T>))=>[T]); const r=f(()=>"a")"#,
      r#"[() => "a"]"#,
    ),
    (
      "declare const f: (<T extends object>(p0:T&NoInfer<T>)=>[T]); const r=f([()=>1])",
      "[(() => 1)[]]",
    ),
    ("declare const f: (<T>(p0:T&NoInfer<T>)=>[T]); const r=f(1)", "[1]"),
    (
      "declare const f: (<const T>(p0:NoInfer<T>&T)=>T); const r=f(()=>1)",
      "() => 1",
    ),
    (
      "declare const f: (<const T>(p0:NoInfer<T>&T&{})=>T); const r=f(()=>1)",
      "() => 1",
    ),
    ("declare const f: (<const T>(p0:T&{})=>T); const r=f(()=>1)", "() => 1"),
    (
      "declare const f: (<T>(p0:NoInfer<T>&T&{})=>T); const r=f(()=>1)",
      "() => 1",
    ),
    (
      "declare const f: (<T extends object>(p0:T&string)=>T[]); const r=f(null!)",
      "object[]",
    ),
    (
      "declare const f: (<T extends object>(p0:never)=>T[]); const r=f(null!)",
      "object[]",
    ),
    (
      "declare const f: (<T extends object>(p0:readonly T[]&(T|T[]))=>T[]); const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:readonly T[]&T[])=>T[]); const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:T|T[])=>T[]); const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      r#"declare const f: (<T>(p0:readonly T[]&(T|T[]))=>T[]); const r=f(["a"])"#,
      "string[]",
    ),
    (
      "declare const f: (<T>(p0:Promise<T>&object,...r:unknown[])=>[T]); const r=f(Promise.resolve(1),[1] as const)",
      "[number]",
    ),
    (
      "declare const f: (<T>(p0:Promise<T>&object)=>[T]); const r=f(Promise.resolve(1))",
      "[number]",
    ),
    (
      "declare const f: (<T extends unknown[]>(p0:any,...r:T)=>()=>T); const r=f(1)",
      "() => []",
    ),
    (
      "declare function f<T>(p:number[]&object,t?:T):T; const r=f([1] as const,1)",
      "1",
    ),
    ("declare function f<T>(p:T&number[]):T; const r=f([1] as const)", "[1]"),
    ("declare function f<const T>(p:T&unknown[]):T; const r=f([1])", "[1]"),
    (
      "declare function f<T extends object>(p:T&number[]):T; const r=f([1] as const)",
      "[1]",
    ),
    (
      "declare function f<T extends unknown[]>(p:T&{length:1}):T; const r=f([1] as const)",
      "[1]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(p:T&object):T; const r=f([1] as const)",
      "readonly [1]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(p:T&number[]):T; const r=f([1] as const)",
      "[1]",
    ),
    ("declare function f<T>(p:[T]&{q?:1}):T; const r=f([1] as const)", "1"),
    (
      "declare function f<T>(p:(T&number[])|1):T; const r=f([1] as const)",
      "[1]",
    ),
    (
      "declare function f(p:readonly number[]&number[]):1; declare function f(p:any):2; const r=f([1] as const)",
      "1",
    ),
    (
      "const x:number[]&{q?:1}=[1] as const; const r=x",
      "number[] & { q?: 1 | undefined; }",
    ),
    (
      "declare function f(p:number[]&{q?:1}):1; declare function f(p:any):2; const r=f([1] as const)",
      "1",
    ),
    (
      "declare function f(p:number[]&object):1; declare function f(p:any):2; const r=f([1] as const)",
      "1",
    ),
    (
      "declare function f<T extends unknown[]>(p:T&NoInfer<T>):T; const r=f([1] as const)",
      "[1]",
    ),
    (
      "declare function f<const T extends unknown[]>(p:T&{q?:1}):T; const r=f([[1]])",
      "[readonly [1]]",
    ),
    (
      "declare const f: (<T>(p0:NoInfer<T>&T)=>()=>T); const r=f(undefined)",
      "() => undefined",
    ),
    (
      "declare const f: (<T>(p0:T)=>()=>T); const r=f(undefined)",
      "() => undefined",
    ),
    (
      "declare const f: (<T>(p0:NoInfer<T>&T)=>()=>T); const r=f(1 as 1|undefined)",
      "() => 1 | undefined",
    ),
    (
      r#"declare const f: {<T>(p0:T&NoInfer<T>):T;(p0:any):"z"}; const r=f(undefined)"#,
      "undefined",
    ),
    (
      "declare const f: (<T>(p0:T&(1|undefined))=>()=>T); const r=f(1)",
      "() => 1",
    ),
    (
      "declare const f: (<T>(p0:(T&1)|(T&undefined))=>()=>T); const r=f(1)",
      "() => 1",
    ),
    (
      "declare const f: (<T>(p0?:(T&1))=>()=>T); const r=f(1 as const)",
      "() => unknown",
    ),
    (
      r#"declare const f: (<T>(p0:(T&1)|"a")=>()=>T); const r=f("a")"#,
      r#"() => "a""#,
    ),
    (
      r#"declare const f: {<const T>(p0:{a?:T}&T[]):T;(p0:any):"z"}; const r=f([1])"#,
      r#""z""#,
    ),
    (
      r#"declare const f: {(p0:{a?:1}&number[]):2;(p0:any):"z"}; const r=f([1])"#,
      r#""z""#,
    ),
    (
      r#"declare const f: {(p0:{a?:1}&{b?:2}):2;(p0:any):"z"}; const r=f([1])"#,
      r#""z""#,
    ),
    (
      r#"declare const f: {(p0:{a?:1}&number[]):2;(p0:any):"z"}; declare const n:number[]; const r=f(n)"#,
      r#""z""#,
    ),
    (
      r#"declare const f: {(p0:{a?:1}&readonly number[]):2;(p0:any):"z"}; const r=f([1])"#,
      r#""z""#,
    ),
    (
      r#"declare const f: {(p0:{a?:1}&{length:number}):2;(p0:any):"z"}; const r=f([1])"#,
      r#""z""#,
    ),
    (
      r#"declare const f: {(p0:{a?:1}&Promise<number>):2;(p0:any):"z"}; const r=f(Promise.resolve(1))"#,
      r#""z""#,
    ),
    (
      r#"declare const f: {<T>(p0:Partial<T>&{a?:T}):T;(p0:any):"z"}; const r=f(["a"])"#,
      r#""z""#,
    ),
    (
      "declare const f: (<T>(p0:readonly unknown[]&T)=>[T]); const r=f([()=>1])",
      "[(() => 1)[]]",
    ),
    (
      "declare const f: (<T>(p0:readonly {}[]&T)=>[T]); const r=f([()=>1])",
      "[(() => 1)[]]",
    ),
    (
      "declare const f: (<T>(p0:readonly (()=>number)[]&T)=>[T]); const r=f([()=>1])",
      "[(() => number)[]]",
    ),
    (
      "declare const f: (<T>(p0:Readonly<T>&T&object)=>[T]); const r=f([()=>1])",
      "[[() => number]]",
    ),
    (
      "declare const f: (<T>(p0:Readonly<T>)=>[T]); const r=f([()=>1])",
      "[[() => 1]]",
    ),
    (
      "declare const f: (<T>(p0:Readonly<T>&T)=>[T]); const r=f([()=>1])",
      "[[() => number]]",
    ),
    (
      "declare const f: (<const T extends object>(p0:object&T)=>[T]); const r=f([()=>1])",
      "[readonly [() => 1]]",
    ),
    (
      "declare const f: (<const T extends object>(p0:T,...r:[a?:1])=>[T]); const r=f([()=>1])",
      "[readonly [() => 1]]",
    ),
    (
      "declare const f: (<T,U=T>(p0:NoInfer<T>)=>()=>T)|(<T,U=T>(this:unknown,p0:T)=>()=>T); const r=f(undefined)",
      "() => unknown",
    ),
    (
      "declare const f: (<T>(p0:NoInfer<T>)=>()=>T)|(<T>(p0:T)=>()=>T); const r=f(undefined)",
      "() => unknown",
    ),
    (
      "declare const f: (<T>(p0:NoInfer<T>)=>()=>T)|(<T>(p0:T)=>()=>T); const r=f(1)",
      "() => unknown",
    ),
    (
      "declare const f: (<T>(p0:NoInfer<T>)=>1)|(<T>(p0:T)=>()=>T); const r=f(undefined)",
      "1 | (() => undefined)",
    ),
    (
      "declare const f: (<T>(p0:T)=>()=>T)|(<T>(p0:NoInfer<T>)=>2); const r=f(undefined)",
      "2 | (() => undefined)",
    ),
    (
      "declare const f: (<T>(p0:NoInfer<T>)=>()=>T)|(<T>(p0:T)=>()=>T); const r=f(null)",
      "() => unknown",
    ),
    (
      "declare const f: (<T>(p0:NoInfer<T>)=>()=>T)|(<T>(p0:T)=>()=>T); const r=f({a:1})",
      "() => unknown",
    ),
    (
      "declare const f: (<T>(p0:NoInfer<T>)=>T)|(<T>(p0:T)=>1); const r=f(undefined)",
      "1 | undefined",
    ),
    (
      "declare const f: (<T>(p0:NoInfer<T>)=>[T])|(<T>(p0:T)=>1); let r=f(undefined)",
      "1 | [undefined]",
    ),
    (
      "declare const f: (<const T>(p0:(T&1)|(T&undefined))=>()=>T); const r=f(1)",
      "() => 1",
    ),
    (
      r#"declare const f: (<T>(...r:[a?:1])=>()=>T)|(<T>(p0:T)=>"r"); const r=f(1)"#,
      r#""r" | (() => 1)"#,
    ),
    (
      r#"declare const f: (<T>(p0:T)=>"r")|(<T>(p0?:1)=>()=>T); const r=f(1)"#,
      r#""r" | (() => 1)"#,
    ),
    (
      r#"declare const f: (<T>(p0:1|"a")=>()=>T)|(<T>(p0:T)=>"r"); const r=f(1)"#,
      r#""r" | (() => 1)"#,
    ),
    (
      r#"declare const f: (<T>(p0:1|undefined)=>()=>T)|(<T>(p0:T|undefined)=>"r"); const r=f(1)"#,
      r#""r" | (() => unknown)"#,
    ),
    (
      r#"declare const f: (<T>(p0:{a:1}|undefined)=>()=>T)|(<T>(p0:T)=>"r"); const r=f({a:1})"#,
      r#""r" | (() => { a: 1; })"#,
    ),
    (
      r#"declare const f: (<T>(p0:string|number)=>()=>T)|(<T>(p0:T)=>"r"); const r=f("a")"#,
      r#""r" | (() => string)"#,
    ),
    (
      "declare const f: (<T extends object>(p0:readonly T[])=>{x:T})|(<T extends object>(p0:T|T[])=>T[]); const r=f([()=>1])",
      "(() => number)[] | { x: () => number; }",
    ),
    (
      r#"declare const f: (<const T>(p0:Partial<T>,p1?:Promise<T>)=>T|1)|((p0:object)=>"r"); const r=f({a:1})"#,
      r#"1 | "r" | { readonly a: 1; }"#,
    ),
    (
      r#"declare const f: (<const T>(p0:Partial<T>)=>()=>T)|{(p0:boolean):null;(p0:object):2}; const r=f({a:"a"})"#,
      r#"2 | (() => { readonly a: "a"; })"#,
    ),
    (
      "declare const f: {<T extends object>(p0:number,...r:[T,T]):T;(p0:number[]):1}|((p0:(v:string)=>unknown)=>null); const r=f(null!)",
      "object | null",
    ),
    (
      r#"declare const f: {<T>(p0:T&{a:1},...r:[T,T]):()=>T;(p0:object):"r"}|(<const T>(p0:[T])=>T); const r=f(null!)"#,
      "() => never",
    ),
    (
      r#"declare const f: ((p0:any)=>1)|{<T extends object>(p0:T):T|1;<T extends unknown[]>(p0:1,...r:[T,T]):T[]}; const r=f(()=>"a")"#,
      "1 | unknown[][]",
    ),
    (
      r#"declare const f: {<T extends object>(p0:T[],...r:[T,T]):{x:T};<T extends object>(this:void,p0:T[]):"g"}|((p0:any)=>2); const r=f({a:1})"#,
      "2 | { x: object; }",
    ),
    (
      "declare const f: {<T>(this:T,p0:T|undefined):[T];<T extends unknown[]>(p0:any,...r:T):()=>T}|(()=>1); const r=f(Promise.resolve(1))",
      "1 | (() => unknown[])",
    ),
    (
      "declare const f: (<const T>(p0:T&{a:1})=>T)|(<const T>(p0:object,...r:T[])=>{x:T}); const r=f({a:1})",
      "{ readonly a: 1; } | { x: { readonly a: 1; }; }",
    ),
    (
      r#"declare const f: (<T>(p0:T)=>()=>T)|{<T>(p0:T&string,...r:[a?:1]):"g";(p0:[1],...r:unknown[]):null}; const r=f(null!)"#,
      r#""g" | (() => never)"#,
    ),
    (
      "declare const f: (<T extends object>(p0:T&string)=>T[])|((p0:(v:string)=>unknown)=>null); const r=f(null!)",
      "object[] | null",
    ),
    (
      r#"declare const f: (<T extends object>(p0:T|null)=>[T])|(<T extends object>(p0:NoInfer<T>)=>1); const r=f(()=>"a")"#,
      r#"1 | [() => "a"]"#,
    ),
    (
      "declare const f: (<T extends object>(p0:T)=>[T])|(<T extends object>(p0:NoInfer<T>)=>T[]); const r=f([()=>1])",
      "[(() => 1)[]] | (() => 1)[][]",
    ),
    (
      r#"declare const f: ((p0:()=>"a",p1?:"a")=>2)|((p0:(v:string)=>unknown,...r:number[])=>1)|{<T>(p0:Promise<T>):T[];<T,U=T>(this:void,p0:T|null,p1?:Partial<T>):[T]}; const r=f(()=>"a")"#,
      "1 | 2 | [unknown]",
    ),
    (
      r#"declare const f: {(this:unknown,p0:any,...r:number[]):"r";<T extends string|number>(this:T,p0:T|(()=>T)):T|1}|{(this:void):1;(p0:{a:number}):null}; const r=f(1 as const)"#,
      r#"1 | "r""#,
    ),
    (
      r#"declare const f: {(this:unknown,p0:unknown,p1:boolean):"r";<T>(p0:Promise<T>,...r:unknown[]):[T]}|((p0:object)=>"r"); const r=f(Promise.resolve(1),[1] as const)"#,
      r#"[number] | "r""#,
    ),
    (
      r#"declare const f: {(p0:undefined):"r";<T>(p0:NoInfer<T>):1}|(<const T>(p0:T&{},...r:unknown[])=>T); const r=f(()=>1,[1] as const)"#,
      "1 | (() => 1)",
    ),
    (
      r#"declare const f: {(p0:undefined):"r";<T>(p0:NoInfer<T>):1}|(<const T>(p0:T&{},...r:unknown[])=>T); function get() { return f(()=>1,[1] as const) } const r=get()"#,
      "1 | (() => 1)",
    ),
    (
      r#"declare const f: {(p0:undefined):"r";<T>(p0:NoInfer<T>):1}|(<const T>(p0:T&{})=>T); const r=f(()=>1)"#,
      "1 | (() => 1)",
    ),
    (
      "declare const f: (<T>(p0:NoInfer<T>)=>1)|(<const T>(p0:T&{})=>T); const r=f(()=>1)",
      "1 | (() => 1)",
    ),
    (
      "declare const f: (<T>(p0:NoInfer<T>)=>1)|(<T>(p0:T&{})=>T); const r=f(()=>1)",
      "1 | (() => 1)",
    ),
    (
      "declare const f: (<T>(p0:NoInfer<T>&T)=>T); const r=f(()=>1)",
      "() => 1",
    ),
    ("declare const f: (<T>(p0:T&{})=>T); const r=f(()=>1)", "() => 1"),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A list of functions has the types of its results if TypeScript reads them to compare the list with an intersection.
#[test]
fn test_alias_keys_of_functions_in_intersections() {
  for (declarations, expected) in [
    (
      "declare const f: (<T extends object>(p0:readonly T[]&{q?:1})=>T[]); const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:readonly T[]&object)=>T[]); const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:readonly T[]&{})=>T[]); const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:readonly T[]&readonly unknown[])=>T[]); const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:readonly T[]&{length:number})=>T[]); const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:readonly T[]&Iterable<T>)=>T[]); const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:Iterable<T>)=>T[]); const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:Iterable<T>&object)=>T[]); const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:readonly [T]&object)=>T[]); const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:readonly T[]&object)=>T[]); const r=f([()=>1,()=>2])",
      "(() => number)[]",
    ),
    (
      r#"declare const f: (<T extends object>(p0:readonly T[]&object)=>T[]); const r=f([()=>"a"])"#,
      "(() => string)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:readonly T[]&object)=>T[]); const r=f([{a:()=>1}])",
      "{ a: () => number; }[]",
    ),
    (
      "declare const f: (<T>(p0:readonly {a:T}[]&object)=>T[]); const r=f([{a:()=>1}])",
      "(() => number)[]",
    ),
    (
      "declare const f: (<T>(p0:{x:readonly T[]}&object)=>T[]); const r=f({x:[()=>1]})",
      "(() => 1)[]",
    ),
    (
      "declare const f: (<T>(p0:{x:readonly T[]})=>T[]); const r=f({x:[()=>1]})",
      "(() => 1)[]",
    ),
    (
      "declare const f: (<T extends ()=>number>(p0:readonly T[]&object)=>T[]); const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:ReadonlyArray<T>|{z:1})=>T[]); const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:Promise<T>&object)=>T[]); const r=f(Promise.resolve(()=>1))",
      "(() => 1)[]",
    ),
    (
      "declare const f: (<const T extends object>(p0:readonly T[]&object)=>T[]); const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:readonly T[]&(T|T[]))=>T[]); const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:readonly T[]&(T[]|undefined))=>T[]); const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      r#"declare function g<R>(p:Iterable<(x:"q")=>R>&object):R; const r=g([x=>x])"#,
      r#""q""#,
    ),
    (
      r#"declare function g<R>(p:Iterable<(x:"q")=>R>):R; const r=g([x=>x])"#,
      r#""q""#,
    ),
    (
      r#"declare function g<R>(p:Iterable<(x:"q")=>R>&{length:number}):R; const r=g([x=>x])"#,
      r#""q""#,
    ),
    (r#"declare const x:Iterable<"q">&object; const r=[...x]"#, r#""q"[]"#),
    (r#"declare const x:Set<"q">&{q:1}; const r=x.has("q")"#, "boolean"),
    (
      "declare const f: (<T extends object>(p0:Iterable<T>&{length:number})=>T[]); const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:Iterable<T>&{q?:1})=>T[]); const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      r#"declare const f: (<T extends object>(p0:Iterable<T>&object)=>T[]); const r=f([()=>"a"])"#,
      r#"(() => "a")[]"#,
    ),
    (
      r#"declare const f: (<T extends object>(p0:Iterable<T>&object)=>T); const r=f([()=>"a"])"#,
      r#"() => "a""#,
    ),
    (
      r#"declare const f: (<T>(p0:Iterable<T>&object)=>T); const r=f([()=>"a"])"#,
      r#"() => "a""#,
    ),
    (
      "declare const f: (<T>(p0:Iterable<T>&object)=>T[]); const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:{[k:number]:T}&object)=>T[]); const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:ArrayLike<T>&object)=>T[]); const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      "declare const f: (<T extends object>(p0:Set<T>&object)=>T[]); const r=f(new Set([()=>1]))",
      "(() => 1)[]",
    ),
    (
      "declare const f: (<T>(p0:Iterable<T>&object)=>T[]); const r=f([1])",
      "number[]",
    ),
    (
      r#"declare const f: (<T extends string>(p0:Iterable<T>&object)=>T[]); const r=f(["a"])"#,
      r#""a"[]"#,
    ),
    (
      "declare const f: (<T extends object>(p0:Iterable<T>&object)=>T[]); const r=f([{a:()=>1}])",
      "{ a: () => 1; }[]",
    ),
    (
      "interface I<T>{[Symbol.iterator]():Iterator<T>} declare const f:<T extends object>(p:I<T>)=>T[]; const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      "interface I<T>{[Symbol.iterator]():Iterator<T>} declare const f:<T>(p:I<T>)=>T[]; const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      "interface I<T>{[Symbol.iterator]():Iterator<T>} declare const f:<T>(p:I<()=>T>)=>T; const r=f([()=>1])",
      "number",
    ),
    (
      r#"interface I<T>{[Symbol.iterator]():Iterator<T>} declare const f:<T extends string>(p:I<()=>T>)=>T; const r=f([()=>"a"])"#,
      r#""a""#,
    ),
    (
      "interface I<T> extends Iterable<T>{} declare const f:<T>(p:I<T>)=>T[]; const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      r#"declare function g<R>(p:Iterable<(x:"q")=>R>&{length:number}):R; const r=g([()=>"a"])"#,
      "string",
    ),
    ("declare const f:<T>(p:[]&{q?:1}|[T])=>T; const r=f([()=>1])", "() => 1"),
    (
      "declare const f: (<T>(p0:Partial<T>)=>T); const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare const f: (<T extends object>(p0:unknown)=>2)|(<T extends object>(p0:Readonly<T>)=>T); const r=f([()=>1])",
      "2 | [() => 1]",
    ),
    (
      "declare const f: (<const T>(p0:{})=>2)|(<const T>(p0:Partial<T>)=>T); const r=f([1])",
      "2 | readonly [1]",
    ),
    (
      "declare const f: (<const T>(p0:T&object)=>2)|(<const T>(p0:Partial<T>)=>T); const r=f([1])",
      "2 | readonly [1]",
    ),
    (
      "interface E{} declare const f: (<T>(p0:Partial<T>&E)=>T); const r=f([1])",
      "number[]",
    ),
    (
      "declare const f: (<T>(p0:Partial<T>&{a?:1})=>T); const r=f([1])",
      "number[]",
    ),
    (
      "declare const f: (<T>(p0:Partial<T>&{})=>T); const r=f({a:1})",
      "{ a: number; }",
    ),
    (
      r#"declare const f: (<const T>(p0:Partial<T>&{})=>T); const r=f([1,"a"])"#,
      r#"readonly [1, "a"]"#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The methods of a list that return `this` return the whole tuple or intersection, and the first type of an intersection has the first overloads.
#[test]
fn test_alias_keys_of_methods_with_whole_lists() {
  for (declarations, expected) in [
    ("declare const x:[1,2]; const r=x.sort()", "[1, 2]"),
    (
      "declare const x:[1,2]; const r=x.sort",
      "(compareFn?: ((a: 2 | 1, b: 2 | 1) => number) | undefined) => [1, 2]",
    ),
    ("declare const x:1[]&{a:1}; const r=x.sort()", "1[] & { a: 1; }"),
    (
      "declare const x:1[]&{a:1}; const r=x.sort",
      "(compareFn?: ((a: 1, b: 1) => number) | undefined) => 1[] & { a: 1; }",
    ),
    (
      r#"declare const r:[1,2]["sort"]"#,
      "(compareFn?: ((a: 2 | 1, b: 2 | 1) => number) | undefined) => [1, 2]",
    ),
    (r#"declare const r:ReturnType<[1,2]["sort"]>"#, "[1, 2]"),
    (r#"declare const r:ReturnType<(1[]&{a:1})["sort"]>"#, "1[] & { a: 1; }"),
    (
      r#"declare const r:Pick<[1,2],"sort">"#,
      "{ sort: (compareFn?: ((a: 2 | 1, b: 2 | 1) => number) | undefined) => [1, 2]; }",
    ),
    (r#"declare const r:ReturnType<Pick<[1,2],"sort">["sort"]>"#, "[1, 2]"),
    (
      r#"declare const r:ReturnType<Pick<1[]&{a:1},"sort">["sort"]>"#,
      "1[] & { a: 1; }",
    ),
    ("declare const r:[1,2] extends {sort():[1,2]}?1:2", "1"),
    ("declare const r:1[]&{a:1} extends {sort():{a:1}}?1:2", "1"),
    ("declare const r:[1,2] extends {fill(v:1):[1,2]}?1:2", "1"),
    (
      r#"interface L{a:1;m():this} declare const r:ReturnType<(L&{b:1})["m"]>"#,
      "L & { b: 1; }",
    ),
    (
      "declare const x:(1[]|[2])&{a:1}; const r=x.sort()",
      "(1[] & { a: 1; }) | ([2] & { a: 1; })",
    ),
    (
      "declare const x:1[]; const r=x.sort",
      "(compareFn?: ((a: 1, b: 1) => number) | undefined) => 1[]",
    ),
    ("declare const x:[1,2]&{a:1}; const r=x.fill(1).a", "1"),
    ("declare const x:[1,2]|[3]; const r=x.sort()", "[1, 2] | [3]"),
    (
      "declare const x:1[]&{sort():2}; const r=x.sort()",
      "1[] & { sort(): 2; }",
    ),
    (
      "declare const x:1[]&{a:1}; const r=x.fill(1).sort().copyWithin(1,2)",
      "1[] & { a: 1; }",
    ),
    ("declare const x:1[]&{at(n:number):2}; const r=x.at(0)", "1 | undefined"),
    (
      "declare const x:1[]&{at(n:number):2}; const r=x.at",
      "((index: number) => 1 | undefined) & ((n: number) => 2)",
    ),
    (
      "declare const x:1[]&{sort():2}; const r=x.sort",
      "((compareFn?: ((a: 1, b: 1) => number) | undefined) => 1[] & { sort(): 2; }) & (() => 2)",
    ),
    ("declare const x:{sort():2}&1[]; const r=x.sort()", "2"),
    ("declare const x:1[]&{pop():2}; const r=x.pop()", "1 | undefined"),
    ("declare const x:{m():1}&{m():2}; const r=x.m()", "1"),
    (
      "declare const x:1[]&{sort:()=>2}; const r=x.sort()",
      "1[] & { sort: () => 2; }",
    ),
    ("declare const x:1[]&{push(...a:1[]):2}; const r=x.push(1)", "number"),
    ("declare const x:{m():1}&{m():2}; const r=x.m", "(() => 1) & (() => 2)"),
    ("declare const x:{m():1}&{m():2}; const g=x.m; const r=g()", "1"),
    ("declare const x:{m:()=>1}&{m():2}; const r=x.m()", "1"),
    (r#"declare const x:{m():1}&{m():2}; const r=x["m"]()"#, "1"),
    ("declare const x:(()=>1)&(()=>2); const r=x()", "1"),
    (
      "interface A{m():1} interface B{m():2} declare const x:A&B; const r=x.m()",
      "1",
    ),
    (
      "interface A{m():1;m(a:1):3} interface A{m():2} interface B{m():4} declare const x:B&A; const r=x.m()",
      "4",
    ),
    (
      "interface A{m():1;m(a:1):3} interface A{m():2} interface B{m():4} declare const x:A&B; const r=x.m()",
      "2",
    ),
    (
      "class A{m():1{return 1}} class B{m():2{return 2}} declare const x:A&B; const r=x.m()",
      "1",
    ),
    (
      "class A{m():1{return 1}} interface B{m():2} declare const x:B&A; const r=x.m()",
      "2",
    ),
    (
      "class A{static m():1{return 1}} class B{static m():2{return 2}} declare const x:typeof A&typeof B; const r=x.m()",
      "1",
    ),
    (
      "interface A{():1} interface B{():2} declare const x:A&B; const r=x()",
      "1",
    ),
    (
      "declare function f():1; declare function g():2; declare const x:typeof f&typeof g; const r=x()",
      "1",
    ),
    (
      "declare namespace N{function f():1} declare function g():2; declare const x:typeof N.f&typeof g; const r=x()",
      "1",
    ),
    (
      "declare namespace N{function f():1} declare function g():2; declare const x:typeof g&typeof N.f; const r=x()",
      "2",
    ),
    ("declare function f():1; declare function f(a:1):2; const r=f(1)", "2"),
    (
      r#"interface A{m(a:number):1} interface B{m(a:"x"):2;m(a:number):3} declare const x:A&B; const r=x.m(1)"#,
      "1",
    ),
    (
      "interface A{new():1} interface B{new():2} declare const x:A&B; const r=new x()",
      "1",
    ),
    (
      "declare const x:number[]&{map(f:any):2}; const r=x.map(v=>v)",
      "number[]",
    ),
    ("declare const x:string&{charAt(k:1):3}; const r=x.charAt(1)", "3"),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// Random unions of generic functions.
#[test]
fn test_alias_keys_of_generated_unions_of_functions() {
  for (declarations, expected) in [
    (
      r#"declare const f: ((this:unknown,p0:any)=>"g")|((p0:boolean)=>null)|{<T,U=T>(p0:(v:string)=>unknown):2;(p0:"a"):1}; const r=f(Promise.resolve(1))"#,
      r#"1 | "g" | null"#,
    ),
    (
      r#"declare const f: (<T extends object>(p0:T,...r:[T?])=>{x:T})|((p0:number[],...r:[a?:1])=>"g"); const r=f([1] as const)"#,
      r#""g" | { x: [1]; }"#,
    ),
    (
      "declare const f: (<T extends unknown[]>(p0:T&NoInfer<T>,...r:[T,T])=>null)|{<T extends unknown[]>(p0:object,p1?:T|undefined):[T];(p0:unknown):1;<T extends unknown[]>(p0:1):null}; const r=f([1] as const,[1] as const)",
      "[[1]] | null",
    ),
    (
      "declare const f: (<T,U=T>(p0:NoInfer<T>)=>()=>T)|(<T,U=T>(this:unknown,p0:T)=>()=>T); const r=f(undefined)",
      "() => unknown",
    ),
    (
      "declare const f: (<T,U=T>(this:T,p0:any)=>{x:T})|{<T,U=T>(p0:readonly T[]):1;(this:void,p0:()=>unknown):null}; const r=f(Promise.resolve(1))",
      "{ x: unknown; } | null",
    ),
    (
      r#"declare const f: (<T>(p0:Partial<T>)=>1)|{<T>(p0:{a?:T},...r:[a?:1]):null;():2;<T>():{x:T}}; const r=f(["a"])"#,
      "1 | 2",
    ),
    (
      r#"declare const f: (<T>(p0:number[],...r:unknown[])=>"r")|(<T>(p0:unknown,...r:unknown[])=>null)|{<T>(p0:[T]):[T];<T>(this:void):"g"}; const r=f([1] as const)"#,
      r#"[1] | "r" | null"#,
    ),
    (
      "declare const f: (<const T extends object>(...r:[T,T])=>T[])|{<const T extends object>(p0:1,...r:[T?]):T;(p0:[1],...r:number[]):null}; const r=f([1])",
      "object[] | null",
    ),
    (
      r#"declare const f: (<const T>(...r:[a?:1])=>()=>T)|{<const T>(p0:number[],p1:T|undefined):T|1;<const T>(p0:T,...r:[T,T]):"r"}; const r=f(1)"#,
      r#""r" | (() => 1)"#,
    ),
    (
      r#"declare const f: (<const T>(p0:T&object)=>{x:T})|{<T>(p0:Readonly<T>,...r:T[]):null;<T>(p0:Promise<T>|T):"g"}; const r=f([()=>1])"#,
      "{ x: [() => number]; } | null",
    ),
    (
      "declare const f: (<const T>(this:unknown,p0:T[],...r:[T?])=>T|1)|{<const T>(this:unknown,p0:{a?:T}):T|1;<const T>(p0:unknown):()=>T;<const T>(p0:{a:T},...r:T[]):()=>T}; const r=f([1])",
      "1 | (() => 1)",
    ),
    (
      r#"declare const f: {(p0:any):2;(p0:1|2):1}|{(p0:()=>unknown):"g";(p0:{},p1?:1):2}; const r=f(null!)"#,
      "2",
    ),
    (
      r#"declare const f: {(p0:number[],...r:[a?:1]):"r";<T>(this:T):T|1}|(<T>(p0:object)=>{x:T}); const r=f([1] as const)"#,
      r#""r" | { x: unknown; }"#,
    ),
    (
      r#"declare const f: {(p0:object):2;<const T extends object>(p0:number[],...r:unknown[]):"r"}|(<const T extends object>(p0:Iterable<T>,p1?:readonly [T],...r:[a?:1])=>()=>T); const r=f([()=>1])"#,
      "2 | (() => () => 1)",
    ),
    (
      r#"declare const f: {(p0:object,...r:[a?:1]):null;<const T extends object>(this:T,p0:()=>"a"):"r"}|(<const T extends object>(this:void,p0:T,...r:[a?:1])=>[T]); const r=f([()=>1])"#,
      "[readonly [() => 1]] | null",
    ),
    (
      "declare const f: {<T extends object>(p0:Readonly<T>):()=>T;<T extends object>(p0:T&{a:1}):[T];<T extends object>(this:unknown,p0:T&string):null}|(<T extends object>(p0:NoInfer<T>,...r:[T?])=>T[]); const r=f([()=>1])",
      "(() => [() => number]) | [() => number][]",
    ),
    (
      r#"declare const f: {<T,U=T>(p0:T):[T];(p0:number):"r";(p0:null,p1:()=>"a"):"r"}|(<T,U=T>(this:T)=>null); const r=f(null!)"#,
      r#""r" | null"#,
    ),
    (
      r#"declare const f: {<T,U=T>(p0:T|undefined):{x:T};<T,U=T>(...r:[a?:1]):"g";<T,U=T>(p0:T|T[],p1?:T,...r:[a?:1]):"g"}|((...r:[a?:1])=>1)|(<T,U=T>()=>"r"); const r=f(1 as const)"#,
      r#"1 | "r" | { x: unknown; }"#,
    ),
    (
      r#"declare const f: {<T>(p0:readonly unknown[],...r:[T,T]):"r";<T>(p0:T&{a:1},...r:T[]):T|1}|(<T>(p0:T)=>[T]); const r=f([()=>1])"#,
      r#""r" | [(() => 1)[]]"#,
    ),
    (
      r#"declare const f: {<T>(this:void,p0:(v:T)=>unknown,...r:[T?]):{x:T};<T>(p0:Readonly<T>,p1?:T&{a:1}):1;():"g"}|((p0:readonly unknown[],...r:[a?:1])=>"r")|(<T>(this:T,p0:T)=>null); const r=f(null!)"#,
      r#""g" | "r" | null"#,
    ),
    (
      r#"declare const f: {<const T>(p0:T&{},...r:number[]):"r";<const T>(this:unknown,...r:[T,T]):T[]}|(<const T>(this:T)=>T)|(<const T>(p0:any,...r:T[])=>{x:T}); const r=f(()=>"a")"#,
      "void | void[] | { x: void; }",
    ),
    (
      "declare const f: (<T>(p0:Iterable<T>)=>T|1)|{<T>(p0:{a?:T},...r:[T?]):{x:T};<T>(...r:number[]):T[]}; const r=f([1],undefined)",
      "number | { x: number; }",
    ),
    (
      r#"declare const f: (<T extends {a:unknown}>(p0:NoInfer<T>,...r:[T,T])=>2)|{<T extends {a:unknown}>(p0:unknown):"g";<T extends {a:unknown}>(p0:T):T|1}; const r=f(null!)"#,
      r#""g" | 2"#,
    ),
    (
      r#"declare const f: {<T extends {a:unknown}>(this:void,p0:T|1,...r:[a?:1]):T|1;<T extends {a:unknown}>(p0:Partial<T>):2}|((p0:{a:unknown})=>"g"); const r=f({a:[1]})"#,
      r#"1 | "g" | { a: number[]; }"#,
    ),
    (
      "declare const f: {<T extends {a:unknown}>(p0:T|(()=>T),p1:{a:T}):null;<T extends {a:unknown}>(this:void,p0:any):2}|(<T extends {a:unknown}>(p0:Promise<T>,...r:[T,T])=>2); const r=f({a:1})",
      "2",
    ),
    (
      r#"declare const f: {<const T>(p0:()=>unknown,...r:[T,T]):"g";<const T>(this:void,p0:T&{a:1},...r:T[]):()=>T;<const T>(p0:T&{}):"g"}|((p0:1)=>1); const r=f(null!)"#,
      r#"1 | "g""#,
    ),
    (
      "declare const f: (<T extends unknown[]>(p0:T,...r:[a?:1])=>T)|{<T extends unknown[]>(p0:T|1):T[];(p0:number[],...r:number[]):1}; const r=f([()=>1])",
      "(() => 1)[] | (() => 1)[][]",
    ),
    (
      r#"declare const f: {():"r";<T extends {a:unknown}>(p0:object,...r:[T?]):"r"}|(<T extends {a:unknown}>(p0:T&{},...r:[T,T])=>T[]); const r=f({a:1})"#,
      r#""r" | { a: number; }[]"#,
    ),
    (
      r#"declare const f: {<T>(this:unknown):"g";<const T extends object>(p0:T|T[],...r:[T,T]):{x:T}}|(()=>"r"); const r=f({a:"a"})"#,
      r#""r" | { x: { readonly a: "a"; }; }"#,
    ),
    (
      r#"declare const f: (<T,U=T>(...r:[T,T])=>T)|{<T,U=T>(p0:{}):{x:T};(p0:null,p1?:object):"r";<T,U=T>():{x:T}}; const r=f({a:[1]})"#,
      "{ a: number[]; } | { x: { a: number[]; }; }",
    ),
    (
      r#"declare const f: (<T extends object>(p0:string,...r:[a?:1])=>()=>T)|{<T extends object>(p0:any):1;<T extends object>(p0:T|undefined,p1:Partial<T>):1;<T extends object>(p0:object):T[]}; const r=f({a:"a"})"#,
      "1 | (() => object)",
    ),
    (
      "declare const f: {<T extends object>(p0:{},...r:[T,T]):[T];<T extends object>():()=>T}|(<T extends object>(p0:T|T[])=>T|1); const r=f({a:[1]})",
      "1 | { a: number[]; } | [{ a: number[]; }]",
    ),
    (
      r#"declare const f: {<const T>(p0:Promise<T>|T,...r:[a?:1]):T|1;<const T>(p0:T|1,...r:T[]):1;<const T>(p0:any):2}|(<const T>(p0:T&object,p1?:readonly T[],...r:[a?:1])=>2); const r=f("a")"#,
      "2",
    ),
    (
      r#"declare const f: (<T,U=T>(p0:{a?:T},...r:[a?:1])=>null)|{<T,U=T>(this:unknown,p0:T):{x:T};<T,U=T>(p0:Promise<T>|T):"g"}; const r=f([()=>1])"#,
      "{ x: (() => 1)[]; } | null",
    ),
    (
      r#"declare const f: (<T extends string|number>(p0:()=>"a",...r:T[])=>"r")|(<T extends string|number>(p0:null)=>()=>T)|{(this:unknown,p0:()=>"a",...r:unknown[]):"r";(p0:any,...r:number[]):null}; const r=f([1] as const)"#,
      r#""r" | (() => string | number) | null"#,
    ),
    (
      r#"declare const f: (<const T extends object>(this:void,p0:()=>"a",...r:[T,T])=>T)|{<const T extends object>(p0:number):()=>T;<const T extends object>(p0:()=>"a"):T}; const r=f(null!,null!)"#,
      "() => never",
    ),
    (
      r#"declare const f: {<T extends string|number>(p0:number[]):"g";(p0:{a:unknown}):"g"}|(<T extends string|number>(p0:object)=>T[]); const r=f([1] as const)"#,
      r#""g" | (string | number)[]"#,
    ),
    (
      r#"declare const f: {<const T>(p0:Partial<T>,...r:[T,T]):null;<const T>():"g"}|(<const T>(p0:T&object)=>1); const r=f([1])"#,
      "1 | null",
    ),
    (
      "declare const f: (<T extends string|number>(p0:T&object)=>{x:T})|((p0:[1])=>2); const r=f(null!)",
      "2 | { x: string | number; }",
    ),
    (
      r#"declare const f: (<T,U=T>(p0:T&{})=>T[])|(<T,U=T>(p0:T&NoInfer<T>)=>1); const r=f(()=>"a")"#,
      r#"1 | (() => "a")[]"#,
    ),
    (
      r#"declare const f: {<T>(p0:T|1,...r:[T,T]):[T];<T>(p0:boolean):1}|(<T>()=>"r"); const r=f([1] as const)"#,
      r#""r" | [readonly [1]]"#,
    ),
    (
      r#"declare const f: (<const T extends object>()=>{x:T})|{<const T extends object>(p0:T&NoInfer<T>,...r:unknown[]):T[];<const T extends object>(p0:readonly T[],p1:{}):{x:T}}; const r=f({a:"a"},[1] as const)"#,
      r#"{ readonly a: "a"; }[] | { x: { readonly a: "a"; }; }"#,
    ),
    (
      "declare const f: (<const T>(...r:[T,T])=>T)|{<const T>():T[];<const T>(p0:Promise<T>|T,p1:string):()=>T}; const r=f([{a:1}])",
      "readonly [{ readonly a: 1; }] | (readonly [{ readonly a: 1; }])[]",
    ),
    (
      r#"declare const f: {<T>(p0:Readonly<T>,...r:[T,T]):{x:T};<T>(p0:T["a"&keyof T]):1}|((p0:[1])=>2); const r=f(null!)"#,
      "2 | { x: unknown; }",
    ),
    (
      "declare const f: ((p0:1|2)=>1)|{<T,U=T>(this:T,p0:(v:string)=>T,...r:[T,T]):1;<T,U=T>(p0:T&object):[T]}; const r=f(null!)",
      "1",
    ),
    (
      r#"declare const f: (<T extends {a:unknown}>(p0:readonly T[])=>()=>T)|{(p0:boolean,p1:1):1;<T extends {a:unknown}>(p0:T&NoInfer<T>,...r:[T,T]):"r";(p0:(v:string)=>unknown):1}|(<T extends {a:unknown}>(p0:T)=>{x:T}); const r=f(null!)"#,
      r#""r" | { x: never; } | (() => never)"#,
    ),
    (
      r#"declare const f: {<const T>(p0:null):"g";<const T>(p0:unknown,...r:[a?:1]):1}|(<T>(p0:T|undefined)=>[T]); const r=f("a" as "a"|1)"#,
      r#"1 | [1 | "a"]"#,
    ),
    (
      r#"declare const f: (<const T>()=>"r")|(<const T>(p0:{},...r:[a?:1])=>()=>T)|{<const T>(p0:{},...r:[T?]):1;(p0:{a:number}):null}; const r=f(()=>"a")"#,
      r#"1 | "r" | (() => unknown)"#,
    ),
    (
      r#"declare const f: {(this:unknown,p0:boolean):2;<T extends object>(this:T,p0:Promise<T>|T):"r";<T extends object>(p0:Partial<T>):1}|((p0:number[])=>1); const r=f([1] as const)"#,
      "1",
    ),
    (
      r#"declare const f: {(p0:boolean):"g";<const T extends object>(this:void,p0:T|null,...r:unknown[]):1}|(<const T extends object>(p0:{a?:T},...r:[T,T])=>"g"); const r=f(()=>"a")"#,
      r#"1 | "g""#,
    ),
    (
      "declare const f: (<const T extends object>(p0:T&NoInfer<T>,p1:(v:number)=>1,...r:[T,T])=>[T])|{<const T extends object>(p0:(v:string)=>T,p1:Promise<T>|T):1;(p0:string):2;<const T extends object>(p0:T):{x:T}}; const r=f([1],null!)",
      "{ x: readonly [1]; } | [readonly [1]]",
    ),
    (
      "declare const f: (<T>(p0:T&NoInfer<T>,...r:[a?:1])=>2)|{<T>(p0:Readonly<T>):T;<T>(p0:T):null}; const r=f([1] as const)",
      "2 | readonly [1]",
    ),
    (
      "declare const f: {<const T>(p0:Iterable<T>,...r:[T,T]):()=>T;<T>(p0:T[]):{x:T}}|(<const T>(p0:readonly unknown[],p1?:()=>T)=>1); const r=f([1] as const)",
      "1 | (() => 1)",
    ),
    (
      r#"declare const f: {(p0:{a:unknown}):"r";<T>(p0:()=>"a"):1;<T>(p0:Promise<T>|T):"r"}|(<T>(p0:{a?:T},...r:T[])=>{x:T}); const r=f(Promise.resolve(1))"#,
      r#""r" | { x: number; }"#,
    ),
    (
      r#"declare const f: (<T>(p0:(v:string)=>T,...r:[a?:1])=>null)|{<T>(this:unknown,p0:undefined):T|1;(p0:unknown):"r"}; const r=f(()=>1)"#,
      r#""r" | null"#,
    ),
    (
      "declare const f: (<T extends {a:unknown}>(p0:{a:unknown},...r:[T,T])=>T|1)|{<T extends {a:unknown}>(p0:readonly unknown[]):()=>T;<T extends {a:unknown}>(p0:T&NoInfer<T>):1;(p0:number[],p1:unknown,...r:[a?:1]):1}; const r=f({a:()=>1})",
      "1 | { a: () => 1; }",
    ),
    (
      "declare const f: {<const T>(p0:()=>T):2;<const T>(this:unknown,p0:T&object,...r:[T,T]):[T]}|(<const T>()=>{x:T}); const r=f(new Set([1]))",
      "[Set<number>] | { x: Set<number>; }",
    ),
    (
      r#"declare const f: (<T>(p0:T&NoInfer<T>)=>T[])|(<T>(p0:T|T[],...r:[T,T])=>"r"); const r=f({a:()=>1})"#,
      r#""r" | { a: () => 1; }[]"#,
    ),
    (
      r#"declare const f: ((p0:{a:unknown})=>null)|{(...r:[a?:1]):"r";<T extends object>(p0:T&NoInfer<T>,p1?:undefined,...r:[T,T]):"g"}; const r=f({a:()=>1})"#,
      r#""g" | null"#,
    ),
    (
      r#"declare const f: {<T extends unknown[]>(this:unknown,p0:number,...r:[T,T]):T;<const T extends object>(p0:null,p1:T&NoInfer<T>):[T]}|((this:void,p0:unknown,...r:[a?:1])=>"g"); const r=f(1)"#,
      r#"unknown[] | "g""#,
    ),
    (
      r#"declare const f: (<T>()=>2)|{<const T>(p0:T&NoInfer<T>,...r:[a?:1]):[T];():"r"}; const r=f([1] as const)"#,
      "2 | [readonly [1]]",
    ),
    (
      r#"declare const f: (<T>(p0:[T],...r:[T,T])=>T)|{(p0:unknown):"g";<T>(p0:undefined):[T];<T>(p0:T):[T]}; const r=f([1])"#,
      r#"number | "g""#,
    ),
    (
      "declare const f: {<T extends object>(p0:Readonly<T>):T;(p0:[1]):2}|(<T extends object>(p0:T&{},...r:[a?:1])=>null); const r=f({a:1})",
      "{ a: number; } | null",
    ),
    (
      r#"declare const f: {<const T extends object>(p0:T&NoInfer<T>,...r:[T,T]):1;<const T extends object>(p0:(v:T)=>unknown,...r:unknown[]):[T]}|(<const T extends object>()=>()=>T); const r=f(()=>"a")"#,
      r#"1 | (() => () => "a")"#,
    ),
    (
      r#"declare const f: (<const T extends object>(p0:T|(()=>T),...r:[T,T])=>T[])|{<const T extends object>(p0:T[]):"g";<const T extends object>():"r";<const T extends object>(p0:boolean):T|1}|(<const T extends object>(p0:T&object,...r:number[])=>T); const r=f({a:[1]})"#,
      r#""r" | { readonly a: readonly [1]; } | { readonly a: readonly [1]; }[]"#,
    ),
    (
      r#"declare const f: ((p0:object)=>null)|{<T extends unknown[]>(p0:T):T[];<T extends unknown[]>(this:void,p0:"a"):"g"}; const r=f([1] as const)"#,
      "[1][] | null",
    ),
    (
      "declare const f: (<const T extends object>(p0:any,...r:[T,T])=>T[])|{(p0:(v:number)=>1):1;(p0:unknown):2}; const r=f({a:[1]})",
      "1 | object[]",
    ),
    (
      "declare const f: (<const T extends object>(...r:unknown[])=>null)|(<const T extends object>(p0:T&NoInfer<T>,...r:[a?:1])=>T[]); const r=f([{a:1}])",
      "(readonly [{ readonly a: 1; }])[] | null",
    ),
    (
      r#"declare const f: {<T,U=T>(p0:T|T[]):T[];<T,U=T>(p0:[1]):[T];():1}|(<T,U=T>(p0:T|1,...r:[T,T])=>{x:T}); const r=f("a",null!)"#,
      "string[] | { x: string; }",
    ),
    (
      r#"declare const f: {<T extends object>(...r:[T,T]):"g";<T extends object>(p0:Promise<T>|T):T|1}|(<T extends object>(...r:T[])=>"g"); const r=f([1])"#,
      r#""g""#,
    ),
    (
      r#"declare const f: {(p0:number[]):2;(p0:number,p1:(v:string)=>unknown):2}|(<T extends object>(p0:{a:unknown},...r:[a?:1])=>"g"); const r=f(null!)"#,
      r#"2 | "g""#,
    ),
    (
      "declare const f: (()=>2)|(<T>(p0:T)=>null)|(<T>(p0:T&NoInfer<T>)=>[T]); const r=f([()=>1])",
      "2 | [(() => 1)[]] | null",
    ),
    (
      r#"declare const f: (<const T extends object>(p0:()=>"a",...r:[T,T])=>2)|{<const T extends object>(this:unknown,p0:(v:T)=>unknown):T;(p0:1|2):"r";<const T extends object>(p0:number,...r:[T,T]):"r"}; const r=f(null!)"#,
      "object | 2",
    ),
    (
      r#"declare const f: {<const T extends object>(this:void,p0:T):T[];<const T extends object>(p0:readonly [T]):[T];<const T extends object>(p0:{a:1}):T|1}|(<const T extends object>(p0:readonly T[],...r:number[])=>"r"); const r=f([()=>1])"#,
      r#""r" | [() => number]"#,
    ),
    (
      r#"declare const f: (<T>(p0:T)=>"r")|{<T>(p0:T,...r:[T,T]):2;<T>(p0:T|null,...r:unknown[]):[T];(p0:number[],...r:number[]):2}; const r=f({a:1})"#,
      r#""r" | 2"#,
    ),
    (
      "declare const f: {<T extends object>(p0:[1]):null;<const T extends object>(p0:T&NoInfer<T>,...r:[T,T]):2;<const T extends object>(p0:T&NoInfer<T>):[T]}|(<const T extends object>()=>T[]); const r=f([{a:1}])",
      "2 | (readonly [{ readonly a: 1; }])[]",
    ),
    (
      "declare const f: (<T extends object>(p0:NoInfer<T>,...r:number[])=>T[])|{<T extends object>(this:void,p0:T&{a:1}):1;<T extends object>(p0:(v:string)=>unknown):()=>T;<T extends object>(p0:Promise<T>|T,...r:[T,T]):{x:T}}; const r=f([{a:1}])",
      "{ a: number; }[][] | { x: { a: number; }[]; }",
    ),
    (
      r#"declare const f: {<T extends {a:unknown}>(p0:string):"g";(p0:{a:number}):2;<T extends {a:unknown}>(p0:(v:number)=>1,p1:T&NoInfer<T>,...r:[T?]):{x:T}}|(<T extends {a:unknown}>(p0:NoInfer<T>,...r:[T,T])=>T); const r=f(null!)"#,
      r#""g" | { a: unknown; }"#,
    ),
    (
      r#"declare const f: {<T extends unknown[]>(p0:T):T|1;(p0:1,...r:[a?:1]):"r";<T extends unknown[]>(p0:T):T[]}|(<T extends unknown[]>(p0:number[])=>"r"); const r=f([1] as const)"#,
      r#"1 | [1] | "r""#,
    ),
    (
      r#"declare const f: (<T>(p0:T,...r:[T,T])=>2)|{<T>(p0:readonly [T]):{x:T};<T>(p0:{a?:T}):"g";<T>(p0:T|1):{x:T}}; const r=f("a")"#,
      "2 | { x: string; }",
    ),
    (
      r#"declare const f: {<T extends unknown[]>(p0:{},...r:[T,T]):{x:T};<T extends unknown[]>(p0:T&object,p1:T&{}):T[]}|((this:unknown)=>"r"); const r=f(()=>"a")"#,
      r#""r" | { x: unknown[]; }"#,
    ),
    (
      r#"declare const f: {<T>(p0:{a?:T}):"g";<T>():{x:T};<T>(p0:{a:number}):"r"}|(<T>(...r:[T,T])=>T); const r=f(null!)"#,
      r#""g""#,
    ),
    (
      r#"declare const f: (<const T extends object>(p0:{},...r:[T,T])=>[T])|{(p0:1|2):null;<const T extends object>(p0:T|undefined):{x:T};<const T extends object>():[T]}; const r=f(["a"])"#,
      r#"{ x: readonly ["a"]; } | [readonly ["a"]]"#,
    ),
    (
      "declare const f: (<const T extends object>(p0:Readonly<T>)=>null)|(<const T extends object>(p0:{a:unknown})=>()=>T); const r=f({a:[1]})",
      "(() => { a: readonly [1]; }) | null",
    ),
    (
      r#"declare const f: (<T>(...r:[T,T])=>2)|{<T>(p0:T|(()=>T)):T[];(p0:[1]):"r"}; const r=f({a:1})"#,
      "2 | { a: number; }[]",
    ),
    (
      r#"declare const f: {<T,U=T>(p0:T&NoInfer<T>):()=>T;(p0:readonly unknown[]):"g"}|(<T,U=T>(p0:T|(()=>T),...r:[a?:1])=>2); const r=f(1 as const)"#,
      "2 | (() => 1)",
    ),
    (
      r#"declare const f: (<T>(p0:Iterable<T>,p1?:Iterable<T>)=>"r")|{(...r:[a?:1]):2;<T>(this:T):T;<T>(p0:{a?:T}):T}; const r=f([{a:1}])"#,
      r#""r" | { a: number; }"#,
    ),
    (
      r#"declare const f: (<T>(p0:T,p1?:T|undefined,...r:[a?:1])=>2)|{(p0:number):"g";():2}; const r=f(()=>1)"#,
      "2",
    ),
    (
      r#"declare const f: (<T>(p0:Readonly<T>,...r:[a?:1])=>"g")|{<T>(p0:1|2,p1:T&NoInfer<T>):{x:T};<T>(this:void,p0:T&{}):1}; const r=f(new Set([1]))"#,
      r#"1 | "g""#,
    ),
    (
      r#"declare const f: {<const T>(p0:Partial<T>):[T];<const T>(p0:T&{}):T}|((p0:object,...r:[a?:1])=>2); const r=f({a:"a"})"#,
      r#"2 | [{ readonly a: "a"; }]"#,
    ),
    (
      r#"declare const f: {<const T>(p0:Promise<T>):"r";<const T>(p0:{a:number}):null}|(<const T>(this:void,p0:unknown,...r:[T,T])=>T|1); const r=f(Promise.resolve(1))"#,
      r#"number | "r""#,
    ),
    (
      r#"declare const f: ((p0:any)=>"g")|{<T extends string|number>(p0:string,...r:[T,T]):"g";<T extends string|number>(p0:T|1,...r:number[]):T|1}; const r=f({a:1})"#,
      r#""g""#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The type arguments of random generic types.
#[test]
fn test_alias_keys_of_generated_variances() {
  for (declarations, expected) in [
    (
      "interface A<T>{x:Exclude<ReturnType<()=>T>,T>} declare const r:A<1> extends A<number>?1:2",
      "1",
    ),
    (
      "interface A<T>{f():Exclude<ReturnType<()=>T>,T>} declare const r:A<{a:1,b:2}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<()=>T>,T>)=>void} declare const r:A<1> extends A<number>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:Extract<ReturnType<()=>T>,T>} declare const r:A<()=>1> extends A<()=>number>?1:2",
      "1",
    ),
    (
      "interface A<T>{f:(v:Extract<ReturnType<()=>T>,T>)=>void} declare const r:A<1> extends A<never>?1:2",
      "1",
    ),
    (
      "interface A<T>{f():Extract<ReturnType<()=>T>,string>} declare const r:A<1> extends A<never>?1:2",
      "2",
    ),
    (
      "interface A<T>{f():Exclude<ReturnType<()=>T>,number>} declare const r:A<{a:1}> extends A<{a:1,b:2}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:Exclude<ReturnType<()=>T>,{a:1}>} declare const r:A<{a:number}> extends A<{a:1}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:Extract<ReturnType<()=>T>,{a:1}>} declare const r:A<1> extends A<never>?1:2",
      "2",
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<()=>T>,unknown[]>)=>void} declare const r:A<{a:1}> extends A<{a:number}>?1:2",
      "2",
    ),
    (
      "interface A<T>{f:(v:Extract<ReturnType<()=>T>,unknown[]>)=>void} declare const r:A<Promise<1>> extends A<Promise<number>>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:Extract<ReturnType<()=>T>,1>} declare const r:A<{a:1}> extends A<{a:1,b:2}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:Exclude<ReturnType<()=>T>,T|string>} declare const r:A<string> extends A<number>?1:2",
      "1",
    ),
    (
      "interface A<T>{f(v:Exclude<ReturnType<()=>T>,T|string>):void} declare const r:A<1> extends A<2>?1:2",
      "1",
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<()=>T>,T|string>)=>void} declare const r:A<string> extends A<number>?1:2",
      "1",
    ),
    (
      "interface A<T>{f(v:Extract<ReturnType<()=>T>,T|string>):void} declare const r:A<never> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{f:(v:Exclude<ReturnType<()=>T>,never>)=>void} declare const r:A<{a:1}> extends A<{a:number}>?1:2",
      "2",
    ),
    (
      "interface A<T>{f(v:Extract<ReturnType<T extends string?()=>1:()=>T>,never>):void} declare const r:A<1> extends A<2>?1:2",
      "2",
    ),
    (
      "interface A<T>{f:(v:Awaited<ReturnType<()=>T>>)=>void} declare const r:A<never> extends A<1>?1:2",
      "2",
    ),
    (
      "interface A<T>{f:(v:Awaited<ReturnType<()=>ReturnType<()=>T>>>)=>void} declare const r:A<Promise<1>> extends A<Promise<number>>?1:2",
      "2",
    ),
    (
      "interface A<T>{f():(ReturnType<()=>T> extends string?ReturnType<()=>T>:never)} declare const r:A<{a:1,b:2}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      "interface A<T>{f:(v:(ReturnType<()=>T> extends string?ReturnType<()=>T>:never))=>void} declare const r:A<1> extends A<number>?1:2",
      "2",
    ),
    (
      "interface A<T>{f():Awaited<ReturnType<()=>T|Promise<T>>>} declare const r:A<1> extends A<never>?1:2",
      "2",
    ),
    (
      r#"interface A<T>{f(v:Omit<T,"a">):void} declare const r:A<{a:1,b:2}> extends A<{a:3,b:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<ReturnType<()=>T>,"a">)=>void} declare const r:A<{a:1,b:2}> extends A<{a:1}>?1:2"#,
      "2",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T&{a:1},"a">)=>void} declare const r:A<()=>1> extends A<()=>number>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<Pick<T&{a:1},"a"&keyof (T&{a:1})>,"a">} declare const r:A<1> extends A<never>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T,"b">} declare const r:A<{a:1}> extends A<{a:1,b:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<ReturnType<()=>T>,"b">)=>void} declare const r:A<1[]> extends A<number[]>?1:2"#,
      "2",
    ),
    (
      r#"interface A<T>{f(v:Omit<T&{a:1},"b">):void} declare const r:A<{a:1,b:2}> extends A<{a:3,b:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{x:Omit<Pick<T&{a:1},"b"&keyof (T&{a:1})>,"a">} declare const r:A<{a:1,b:2}> extends A<{a:3,b:2}>?1:2"#,
      "2",
    ),
    (
      r#"interface A<T>{f:(v:Omit<Pick<T&{a:1},"b"&keyof (T&{a:1})>,"a">)=>void} declare const r:A<1> extends A<number>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f(v:Omit<T,"a"|"b">):void} declare const r:A<{a:1,b:2}> extends A<{a:3,b:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{x:Omit<T&{a:1},"a"|"b">} declare const r:A<{a?:1}> extends A<{a:1}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Pick<T&{a:1},"a"|"b"&keyof (T&{a:1})>} declare const r:A<string> extends A<number>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f(v:Omit<Pick<T&{a:1},"a"|"b"&keyof (T&{a:1})>,"a">):void} declare const r:A<{a:1}> extends A<{a:number}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T,"x">} declare const r:A<1> extends A<2>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<ReturnType<()=>T>,"x">)=>void} declare const r:A<{a:1,b:2}> extends A<{a:1}>?1:2"#,
      "2",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T&{a:1},"x">)=>void} declare const r:A<()=>1> extends A<()=>number>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<Pick<T&{a:1},"x"&keyof (T&{a:1})>,"a">} declare const r:A<number> extends A<1>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<Pick<T&{a:1},"x"&keyof (T&{a:1})>,"a">)=>void} declare const r:A<{a:1,b:2}> extends A<{a:3,b:2}>?1:2"#,
      "1",
    ),
    (
      "interface A<T>{f(v:Omit<T,keyof T>):void} declare const r:A<string> extends A<number>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:Omit<{a:T,b:1},keyof T>} declare const r:A<()=>1> extends A<()=>number>?1:2",
      "1",
    ),
    (
      "interface A<T>{f(v:Omit<{a:T,b:1},keyof T>):void} declare const r:A<{a:1,b:2}> extends A<{a:3,b:2}>?1:2",
      "1",
    ),
    (
      r#"interface A<T>{f(v:Omit<Pick<{a:T,b:1},keyof T&keyof ({a:T,b:1})>,"a">):void} declare const r:A<"a"> extends A<string>?1:2"#,
      "1",
    ),
    (
      "interface A<T>{f(v:Omit<{a:1,b:T},keyof T>):void} declare const r:A<never> extends A<1>?1:2",
      "1",
    ),
    (
      r#"interface A<T>{f(v:Omit<Pick<{a:1,b:T},keyof T&keyof ({a:1,b:T})>,"a">):void} declare const r:A<{a:1}> extends A<{a:number}>?1:2"#,
      "1",
    ),
    (
      "interface A<T>{x:Omit<ReturnType<()=>T>,keyof T>} declare const r:A<{a?:1}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      "interface A<T>{f(v:Omit<ReturnType<()=>T>,keyof T>):void} declare const r:A<{a:1,b:2}> extends A<{a:3,b:2}>?1:2",
      "1",
    ),
    (
      "interface A<T>{f:(v:Omit<ReturnType<()=>T>,keyof T>)=>void} declare const r:A<{a?:1}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:Omit<T&{a:1},keyof T>} declare const r:A<1> extends A<never>?1:2",
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T&{a:1},keyof T>} declare const r:A<"a"> extends A<string>?1:2"#,
      "1",
    ),
    (
      "interface A<T>{f:(v:Omit<T&{a:1},keyof T>)=>void} declare const r:A<{a:1,b:2}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<Pick<T&{a:1},keyof T&keyof (T&{a:1})>,"a">} declare const r:A<number> extends A<1>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<Pick<T&{a:1},keyof T&keyof (T&{a:1})>,"a">)=>void} declare const r:A<{a:number}> extends A<{a:1}>?1:2"#,
      "1",
    ),
    (
      "interface A<T>{f():Omit<ReturnType<()=>T>,never>} declare const r:A<{a:1}> extends A<{a:1,b:2}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:Omit<T,string>} declare const r:A<number> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{f:(v:Omit<T,string>)=>void} declare const r:A<()=>1> extends A<()=>number>?1:2",
      "1",
    ),
    (
      "interface A<T>{f():Pick<ReturnType<()=>T>,string&keyof (ReturnType<()=>T>)>} declare const r:A<{a:number}> extends A<{a:1}>?1:2",
      "2",
    ),
    (
      "interface A<T>{f():Omit<T&{a:1},string>} declare const r:A<1> extends A<2>?1:2",
      "1",
    ),
    (
      "interface A<T>{f():Pick<T&{a:1},string&keyof (T&{a:1})>} declare const r:A<string> extends A<number>?1:2",
      "2",
    ),
    (
      r#"interface A<T>{f(v:Omit<Pick<T&{a:1},string&keyof (T&{a:1})>,"a">):void} declare const r:A<{a:1}> extends A<{a:number}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T,"length">} declare const r:A<1> extends A<2>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<ReturnType<()=>T>,"length">)=>void} declare const r:A<{a:1,b:2}> extends A<{a:1}>?1:2"#,
      "2",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T&{a:1},"length">)=>void} declare const r:A<()=>1> extends A<()=>number>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<Pick<T&{a:1},"length"&keyof (T&{a:1})>,"a">} declare const r:A<number> extends A<1>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<Pick<T&{a:1},"length"&keyof (T&{a:1})>,"a">)=>void} declare const r:A<{a:1,b:2}> extends A<{a:3,b:2}>?1:2"#,
      "1",
    ),
    (
      "interface A<T>{x:Omit<ReturnType<()=>T>,number>} declare const r:A<{a?:1}> extends A<{a:1}>?1:2",
      "2",
    ),
    (
      "interface A<T>{f(v:Omit<T&{a:1},number>):void} declare const r:A<{a:1,b:2}> extends A<{a:3,b:2}>?1:2",
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<Pick<T&{a:1},number&keyof (T&{a:1})>,"a">} declare const r:A<number> extends A<1>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<Pick<T&{a:1},number&keyof (T&{a:1})>,"a">)=>void} declare const r:A<{a:1,b:2}> extends A<{a:3,b:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Readonly<Omit<T,"a">>)=>void} declare const r:A<never> extends A<1>?1:2"#,
      "2",
    ),
    (
      r#"interface A<T>{x:{q:Omit<T,"a">}} declare const r:A<{a:1,b:2}> extends A<{a:3,b:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{x:Omit<Required<T>,"a">} declare const r:A<never> extends A<1>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<Omit<T,"a">,"b">} declare const r:A<{a:number}> extends A<{a:1}>?1:2"#,
      "1",
    ),
    (
      "interface A<T>{f:(v:Partial<ReturnType<()=>T>>)=>void} declare const r:A<1> extends A<number>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:keyof ReturnType<()=>T>} declare const r:A<never> extends A<1>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:Required<Pick<T,keyof T>>} declare const r:A<any> extends A<1>?1:2",
      "2",
    ),
    (
      "interface A<T>{f():keyof Pick<T,keyof T>} declare const r:A<1> extends A<2>?1:2",
      "2",
    ),
    (
      "interface A<T>{f:(v:{q:Pick<T,keyof T>})=>void} declare const r:A<never> extends A<1>?1:2",
      "2",
    ),
    (
      "class A<T>{f(x:T):void;f(x:any){}} interface A<T>{f:{(x:T):void}} declare const r:A<never> extends A<1>?1:2",
      "1",
    ),
    (
      "class A<T>{f():T{return null!}} interface A<T>{f(x:string):void} declare const r:A<1> extends A<2>?1:2",
      "2",
    ),
    (
      "class A<T>{f(x:T):T{return x}} interface A<T>{f(x:T):void} declare const r:A<{a:number}> extends A<{a:1}>?1:2",
      "2",
    ),
    (
      "class A<T>{f(x:any):T{return x}} interface A<T>{f(x:T):void} declare const r:A<{a:number}> extends A<{a:1}>?1:2",
      "2",
    ),
    (
      "class A<T>{f(x:T):void;f(x:any,y?:any){}} interface A<T>{f:(x:T)=>void} declare const r:A<never> extends A<1>?1:2",
      "1",
    ),
    (
      "type V={a:1}; class A{f(x:V):void{}} interface A{f(x:V,y:V):void} declare const a:A; const r=a.f",
      "{ (x: V): void; (x: V, y: V): void; }",
    ),
    (
      "type V=1; class A{f():V{return null!}} interface A{f(x:V):void} declare const a:A; const r=a.f",
      "{ (): 1; (x: 1): void; }",
    ),
    (
      r#"type V="a"; class A{f():V{return null!}} interface A{f(x:V):V} declare const a:A; const r=a.f"#,
      r#"{ (): "a"; (x: "a"): "a"; }"#,
    ),
    (
      "type V={a:1}; class A{f():V{return null!}} interface A{f(x:string):V;f(x:number):V} declare const a:A; const r=a.f",
      "{ (): V; (x: string): V; (x: number): V; }",
    ),
    (
      r#"type V="a"; class A{f(x:V):V{return x}} interface A{f(x:string):void} declare const a:A; const r=a.f"#,
      r#"{ (x: "a"): "a"; (x: string): void; }"#,
    ),
    (
      "class A<T>{f(x:T):T{return x}} interface A<T>{f(x:T,y:T):void} declare const a:A<1>; const r=a.f",
      "{ (x: 1): 1; (x: 1, y: 1): void; }",
    ),
    (
      r#"class A<T>{f(x:any):T{return x}} interface A<T>{f(x:string):void} declare const a:A<"a">; const r=a.f"#,
      r#"{ (x: any): "a"; (x: string): void; }"#,
    ),
    (
      "class A<T>{f(x:any):T{return x}} interface A<T>{f(x:T):void} declare const a:A<{a:1}>; const r=a.f",
      "{ (x: any): { a: 1; }; (x: { a: 1; }): void; }",
    ),
    (
      "class A<T>{f(x?:T):void{}} interface A<T>{f(x:T):void} declare const a:A<1>; const r=a.f",
      "{ (x?: 1 | undefined): void; (x: 1): void; }",
    ),
    (
      r#"class A<T>{f(x?:T):void{}} interface A<T>{f(x:T,y:T):void} declare const a:A<"a">; const r=a.f"#,
      r#"{ (x?: "a" | undefined): void; (x: "a", y: "a"): void; }"#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// Checks a condition such as `A extends B`, for which there must be a definite answer.
fn assert_condition(declarations: &str, condition: &str, expected: bool) {
  let declarations = format!("{declarations};");
  assert_eq!(
    expected,
    is_assignable(&declarations, &format!("{condition} ? 1 : 0"), "1"),
    "{declarations} {condition}"
  );
}

/// Checks a type by its assignability to another one in both directions. Only `any` and `never` could hide a difference.
fn assert_type(declarations: &str, ty: &str, expected: &str) {
  let declarations = format!("{declarations}; type Actual = {ty}; type Expected = {expected};");
  let source = "[Actual, Expected, [Actual] extends [{ missing: 1 }] ? 1 : 0]";
  assert!(
    is_assignable(&declarations, source, "[Expected, Actual, 0]"),
    "{declarations}"
  );
}

/// Whether `A extends B` holds, for which there must be a definite answer.
fn is_assignable(declarations: &str, source: &str, target: &str) -> bool {
  let js = export(
    &format!("{declarations} declare const k: ({source}) extends {target} ? 'x' : 'z'; class F {{static [k]() {{}}}}"),
    "x",
  );
  assert!(!js.starts_with("error"), "{js}");
  assert!(!js.contains("_own"), "{declarations} {source} | {target}\n{js}");
  js.contains("module.exports")
}

/// `A extends B` compares arrays, tuples, objects and `void` as TypeScript does. The first list has types that are
/// assignable to the second one of their pair, and the second list the other ones.
/// The rest of an object has copies of its own properties for each member of a union, without methods, accessors and
/// private properties.
#[test]
fn test_alias_keys_of_object_rests() {
  let types = "interface B{b:2} interface S extends B{a:1} class K{a=1;b=2 as const;m(){} get g(){return 3 as const} set s(v:4){} static t=5; private p=6; #h=1; readonly r=9}";
  for (declarations, source, target, expected) in [
    (
      "class D{constructor({a,...r}=null! as {a:number;b:2}|{a:string;b:3},v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{b:2}",
      false,
    ),
    (
      "class D{constructor({a,...r}=null! as {a:number;b:2}|{a:string;b:3},v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{b:2|3}",
      true,
    ),
    (
      "class D{constructor({a,...r}=null! as {a:number;b:2}|{a:string;b:3},v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{b:number}",
      true,
    ),
    (
      "class D{constructor({a,...r}=null! as {a:number;b:2}|{a:string;b:3},v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{a:any}",
      false,
    ),
    (
      "class D{constructor({a,...r}=null! as {a:number;b:2}|{a:string;c:3},v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{b:2}",
      false,
    ),
    (
      "class D{constructor({a,...r}=null! as {a:number;b:2}|{a:string;c:3},v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{b:2}|{c:3}",
      true,
    ),
    (
      "class D{constructor({a,...r}=null! as {a:number;b:2}|{a:string;c:3},v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{b?:2,c?:3}",
      true,
    ),
    (
      "class D{constructor({a,...r}=null! as S,v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{b:2}",
      true,
    ),
    (
      "class D{constructor({a,...r}=null! as S,v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{b:1}",
      false,
    ),
    (
      "class D{constructor({a,...r}=null! as S,v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{a:1}",
      false,
    ),
    (
      "class D{constructor({a,...r}=null! as K,v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{b:2}",
      true,
    ),
    (
      "class D{constructor({a,...r}=null! as K,v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{b:number}",
      true,
    ),
    (
      "class D{constructor({a,...r}=null! as K,v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{m():void}",
      false,
    ),
    (
      "class D{constructor({a,...r}=null! as K,v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{g:3}",
      false,
    ),
    (
      "class D{constructor({a,...r}=null! as K,v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{r:number}",
      true,
    ),
    (
      "class D{constructor({a,...r}=null! as K,v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{s:any}",
      false,
    ),
    (
      "class D{constructor({a,...r}=null! as K,v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{p:any}",
      false,
    ),
    (
      "class D{constructor({['a']:x,...r}=null! as S,v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{b:2}",
      true,
    ),
    (
      "class D{constructor({['a']:x,...r}=null! as S,v=r){}} type R=ConstructorParameters<typeof D>[1];",
      "NonNullable<R>",
      "{a:1}",
      false,
    ),
    ("const {a,...r}=new K;", "typeof r", "{b:2}", true),
    ("const {a,...r}=new K;", "typeof r", "{m():void}", false),
    ("const r={...new K,c:1};", "typeof r", "{b:2,c:number}", true),
    ("const r={...new K,c:1};", "typeof r", "{m():void}", false),
    ("const r={...(null! as {b?:'x'}),};", "typeof r", "{b?:'x'}", true),
    (
      "const r={b:1,...(null! as {b?:'x'})};",
      "typeof r",
      "{b:number|string}",
      true,
    ),
    ("const r={b:1,...(null! as {b?:'x'})};", "typeof r", "{b:number}", false),
  ] {
    let declarations = format!("{types} {declarations}");
    assert_eq!(
      is_assignable(&declarations, source, target),
      expected,
      "{declarations} {source} | {target}"
    );
  }
}

/// TypeScript does not decide conditions on `this` in the default of a constructor parameter, so they give no name for
/// a member.
#[test]
fn test_alias_keys_of_polymorphic_receivers() {
  let declarations =
    "class D{v=1;constructor(y=this,z=()=>this,w=this.v){}}; type P=ConstructorParameters<typeof D>; type Y=P[0];";
  for (source, target, expected) in [
    ("Y", "D|undefined", false),
    ("Y", "unknown", false),
    ("Y", "string", false),
    ("NonNullable<Y>", "D", false),
    ("[Y]", "[D|undefined]", false),
    ("D", "Y", false),
    ("[string]", "[Y]", false),
    ("P[1]", "(()=>D)|undefined", false),
    ("P[2]", "number|undefined", false),
    ("number|undefined", "P[2]", false),
    ("undefined", "Y", false),
    ("P", "[y?:any,z?:any,w?:number]", false),
    ("typeof D", "new()=>{v:number}", true),
  ] {
    assert_eq!(
      is_assignable(declarations, source, target),
      expected,
      "{source} | {target}"
    );
  }
}

/// An object can have other members than a primitive type next to it.
#[test]
fn test_alias_keys_of_primitives_with_optional_members() {
  for (source, target, expected) in [
    ("{a?: unknown} & 'p'", "{a?: 1} & 'p'", false),
    ("{a?: 1} & 'p'", "{a?: unknown} & 'p'", true),
    ("{a?: 1} & 'p'", "{a?: 2} & 'p'", false),
    ("{a?: 1} & 'p'", "{a?: number; b?: 2} & string", true),
    ("'p'", "{a?: 1} & 'p'", true),
  ] {
    assert_eq!(is_assignable("", source, target), expected, "{source} | {target}");
  }
}

/// Types can contain themselves. A result that is only right if an unfinished comparison succeeds does not outlast its failure.
#[test]
fn test_alias_keys_of_recursive_comparisons() {
  for (declarations, source, target, expected) in [
    (
      "interface P{n:Q;v:1} interface Q{p:P} interface P2{n:Q2;v:2} interface Q2{p:P2} type X=P extends P2?1:0; type Y=Q extends Q2?1:0;",
      "[X,Y]",
      "[0,0]",
      true,
    ),
    (
      "interface P{n:Q;v:1} interface Q{p:P} interface P2{n:Q2;v:2} interface Q2{p:P2} type X=P extends P2?1:0; type Y=Q extends Q2?1:0;",
      "[Y,X]",
      "[0,0]",
      true,
    ),
    (
      "interface P{n:Q;v:1} interface Q{p:P} interface P2{n:Q2;v:number} interface Q2{p:P2} type X=P extends P2?1:0; type Y=Q extends Q2?1:0;",
      "[X,Y]",
      "[1,1]",
      true,
    ),
    (
      "interface P{n:Q;v:1} interface Q{p:P;w:1} interface P2{n:Q2;v:2} interface Q2{p:P2;w:1} type X=P extends P2?1:0; type Y=Q extends Q2?1:0; type Z=[X,Y];",
      "Z",
      "[0,0]",
      true,
    ),
    (
      "interface P{a:R;n:Q;v:1} interface Q{p:P} interface R{q:Q} interface P2{a:R2;n:Q2;v:2} interface Q2{p:P2} interface R2{q:Q2} type X=P extends P2?1:0; type Y=Q extends Q2?1:0; type Z=R extends R2?1:0;",
      "[X,Y,Z]",
      "[0,0,0]",
      true,
    ),
    (
      "type P=(a:1)=>{n:Q;v:1}; type Q=()=>P; type P2=(a:1)=>{n:Q2;v:2}; type Q2=()=>P2; type X=P extends P2?1:0; type Y=Q extends Q2?1:0;",
      "[X,Y]",
      "[0,0]",
      true,
    ),
    (
      "type P=(a:1)=>{n:Q;v:1}; type Q=()=>P; type P2=(a:1)=>{n:Q2;v:2}; type Q2=()=>P2; type X=P extends P2?1:0; type Y=Q extends Q2?1:0;",
      "[Y,X]",
      "[0,0]",
      true,
    ),
    (
      "type P=(a:1)=>{n:Q;v:1}; type Q=()=>P; type P2=(a:1)=>{n:Q2;v:number}; type Q2=()=>P2; type X=P extends P2?1:0; type Y=Q extends Q2?1:0;",
      "[X,Y]",
      "[1,1]",
      true,
    ),
    (
      "type P=(q:Q,v:1)=>1; type Q=()=>P; type P2=(q:Q2,v:2)=>1; type Q2=()=>P2; type X=P extends P2?1:0; type Y=Q extends Q2?1:0;",
      "[X,Y]",
      "[0,0]",
      true,
    ),
    (
      "type P=(q:Q,v:1)=>1; type Q=()=>P; type P2=(q:Q2,v:1)=>1; type Q2=()=>P2; type X=P extends P2?1:0; type Y=Q extends Q2?1:0;",
      "[X,Y]",
      "[1,1]",
      true,
    ),
    (
      "type P=(a:P)=>P; type P2=(a:P2)=>P2; type X=P extends P2?1:0;",
      "X",
      "1",
      true,
    ),
    (
      "type P=(a:P)=>P; type P2=(a:P2)=>(P2|1); type X=P extends P2?1:0; type Y=P2 extends P?1:0;",
      "[X,Y]",
      "[1,0]",
      false,
    ),
    (
      "type P=(a:P)=>P; type P2=(a:P2)=>(P2|1); type X=P extends P2?1:0; type Y=P2 extends P?1:0;",
      "[Y,X]",
      "[0,1]",
      false,
    ),
    (
      "type P=(a:P,b:1)=>P; type P2=(a:P2,b:number)=>P2; type X=P extends P2?1:0; type Y=P2 extends P?1:0;",
      "[X,Y]",
      "[0,1]",
      false,
    ),
    (
      "type P=()=>()=>P; type P2=()=>P2; type X=P extends P2?1:0; type Y=P2 extends P?1:0;",
      "[X,Y]",
      "[1,1]",
      true,
    ),
    (
      "interface P{(a:1):P;q:Q;v:1} interface Q{m():P} interface P2{(a:1):P2;q:Q2;v:2} interface Q2{m():P2} type X=P extends P2?1:0; type Y=Q extends Q2?1:0;",
      "[X,Y]",
      "[0,0]",
      true,
    ),
    (
      r#"interface P{m(a:P):P;v:1} interface P2{m(a:P2):P2;v:2} type M=P["m"]; type M2=P2["m"]; type X=P extends P2?1:0; type Y=M extends M2?1:0;"#,
      "[X,Y]",
      "[0,0]",
      true,
    ),
    (
      r#"interface P{m(a:P):P;v:1} interface P2{m(a:P2):P2;v:number} type M=P["m"]; type M2=P2["m"]; type X=P2 extends P?1:0; type Y=M extends M2?1:0; type Z=M2 extends M?1:0;"#,
      "[X,Y,Z]",
      "[0,1,0]",
      true,
    ),
  ] {
    assert_eq!(
      is_assignable(declarations, source, target),
      expected,
      "{declarations} {source} | {target}"
    );
  }
}

/// Each level uses the one before it twice, so reading every path would never end.
#[test]
fn test_alias_keys_of_shared_types() {
  let levels = |name: &str, first: &str, next: &dyn Fn(String) -> String| {
    let mut code = format!("type {name}0{first};");
    for level in 0..20 {
      code += &format!("type {name}{}{};", level + 1, next(format!("{name}{level}")));
    }
    code
  };
  let functions = |name: &str| levels(name, "='x'", &|last| format!("=(a: {last}) => {last}"));
  let code = format!("{} {}", functions("A"), functions("B"));
  assert!(is_assignable(&code, "A20", "B20"));
  let code = format!(
    "{} {} type R = A16 extends B16<infer V> ? V : never;",
    levels("A", "='x'", &|last| format!("=[{last}, {last}]")),
    levels("B", "<T>=T", &|last| format!("<T>=[{last}<T>, {last}<T>]"))
  );
  assert_type(&code, "R", "'x'");
}

/// TypeScript forgets that the name of a property is a number if several parts of an intersection declare it.
#[test]
fn test_alias_keys_of_merged_numbers() {
  for (ty, expected) in [
    ("{1: 1} & {1: number}", "'1'"),
    ("{1: 1} & {'1': 1}", "'1'"),
    ("{1: 1} & {a: 1}", "1"),
    ("A & {b: 1} & A", "1"),
  ] {
    let code = format!("type A = {{1: 1}}; type M = {ty}; type T = {{[P in keyof M]: P}}");
    assert_type(&code, "T[1]", expected);
  }
}

/// An intersection is `never` if a member with a literal type has no common value with another one, which can also be a member
/// of an array or of the interface of a primitive type.
#[test]
fn test_alias_keys_of_reduced_intersections() {
  for (source, expected) in [
    ("{[Symbol.iterator]: undefined} & 1[]", true),
    ("{[Symbol.iterator]?: undefined} & readonly [1]", true),
    ("{[Symbol.unscopables]: null} & [1, 2]", true),
    ("{[Symbol.iterator]: () => 1} & 1[]", false),
    ("{push: undefined} & 1[]", true),
    ("{push: undefined} & readonly 1[]", false),
    ("{length: 'x'} & string", true),
    ("{length: 5} & 'abc'", false),
    ("{charAt: undefined} & 'abc'", true),
    ("{toFixed: null} & 1", true),
    ("{toFixed: undefined} & string", false),
    ("{valueOf: undefined} & boolean", true),
    ("{valueOf: undefined} & {a: 1}", false),
    ("{description: 1} & symbol", true),
    ("{__brand: 'x'} & string", false),
  ] {
    assert_eq!(is_assignable("", source, "never"), expected, "{source}");
  }
}

#[test]
fn test_alias_keys_with_compared_types() {
  for (expected, pairs) in [
    (
      true,
      &[
        // Arrays and tuples.
        ("string[]", "[...string[]]"),
        ("string[]", "[string?, ...string[]]"),
        ("string[]", "[string?, ...number[]]"),
        ("string[]", "readonly string[]"),
        ("[\"a\"]", "readonly [string]"),
        ("readonly [\"a\"]", "readonly string[]"),
        ("Readonly<[\"a\"]>", "ReadonlyArray<string>"),
        ("[\"a\", ...string[], \"b\"]", "[string, ...string[]]"),
        ("[\"a\", 1, \"b\"]", "[string, ...number[], string]"),
        ("[...string[], 1]", "[...string[], number]"),
        ("[\"a\", \"b\", 1]", "[...string[], number]"),
        ("[\"a\"]", "[string, number?]"),
        ("[[\"a\"]]", "[string[]]"),
        ("[...([\"a\"] | [1, 2])]", "[string] | [number, number]"),
        ("string[] & { a: 1 }", "string[]"),
        ("[\"a\"]", "{ 0: string; length: 1 }"),
        ("string[]", "{ length: number; push: any }"),
        ("string[]", "Record<number, string>"),
        // Index signatures.
        ("{ [k: string]: string }", "{ a?: void }"),
        ("{ [k: string]: string }", "{ a?: number }"),
        ("{ [k: string]: string }", "{ toString: any }"),
        ("{ a: \"b\" }", "Record<string, string>"),
        ("{ a?: \"b\" }", "Record<string, string>"),
        ("{ a: 1; 1: \"b\" }", "{ [k: number]: string }"),
        ("I", "Record<string, any>"),
        // The type `void`.
        ("NonNullable<void>", "{}"),
        ("void & {}", "object"),
        ("void & {}", "void"),
        ("NonNullable<unknown>", "{ a?: 1 }"),
        ("unknown", "{} | null | undefined"),
        // Classes.
        ("{ b: 1 }", "C"),
        ("D", "P"),
        ("P", "{ b: 1 }"),
      ][..],
    ),
    (
      false,
      &[
        ("[...string[], \"a\"]", "[string, ...string[]]"),
        ("[\"a\", ...string[], \"b\"]", "[string, string, ...string[]]"),
        ("string[]", "[string]"),
        ("string[]", "[string?]"),
        ("string[]", "[...number[]]"),
        ("string[]", "[string, ...string[]]"),
        ("readonly string[]", "string[]"),
        ("readonly [\"a\"]", "[\"a\"]"),
        ("Readonly<string[]>", "[...string[]]"),
        ("ReadonlyArray<string>", "string[]"),
        ("readonly string[]", "{ push: any }"),
        ("[1, \"a\", \"b\"]", "[...string[], string]"),
        ("[\"a\", 1]", "[string]"),
        ("[\"a\"?]", "[\"a\"]"),
        ("string[]", "{ 0: string }"),
        ("string[]", "{ a?: 1 }"),
        ("string[]", "Record<string, string>"),
        ("{ [k: string]: string }", "{ a: string }"),
        ("{ [k: string]: string | 1; a: 1 }", "{ a: string }"),
        ("{ a: string }", "{ a?: void }"),
        ("{ a: 1 }", "Record<string, string>"),
        ("I", "Record<string, number>"),
        ("Partial<Record<number, string>>", "Record<number, string>"),
        ("void", "{}"),
        ("void", "NonNullable<unknown>"),
        ("NonNullable<void>", "Record<string, never>"),
        ("void | \"a\"", "(void | string) & {}"),
        ("unknown", "{} | null"),
        ("{ b: 1 }", "P"),
        ("{ b: 1; a: 1 }", "P"),
        ("P", "{ a: 1 }"),
        ("Q", "P"),
        ("{ b: 1 }", "H"),
      ],
    ),
  ] {
    let declarations = "interface I { a: 1 } class C { a?: 1; b: 1 = 1 } class P { private a: 1 = 1; b: 1 = 1 } class D extends P {} class Q { private a: 1 = 1; b: 1 = 1 } class H { #a = 1; b: 1 = 1 }";
    for (source, target) in pairs {
      assert_eq!(
        expected,
        is_assignable(declarations, source, target),
        "{source} | {target}"
      );
    }
  }
}

/// Only the type of a value tells whether nothing can change an array.
#[test]
fn test_alias_keys_with_readonly_arrays() {
  let check = |is_assignable: bool, code: &str, target: &str| {
    let code = format!(
      "{code} declare const k: typeof a extends {target} ? \"x\" : \"z\"; class F {{static [k]() {{}}}} namespace F {{export interface x {{}}}} import V = F.x; export = V;"
    );
    let js = transpile(&code);
    assert!(!js.starts_with("error") && !js.contains("_own"), "{code}\n{js}");
    assert_eq!(is_assignable, js.contains("module.exports"), "{code}\n{js}");
  };
  for (is_mutable, code) in [
    (false, "const a = ['b'] as const;"),
    (false, "const { a } = { a: ['b'] } as const;"),
    (false, "const a = [...(['b'] as const)] as const;"),
    (true, "const [, ...a] = ['b', 'c'] as const;"),
    (true, "declare const b: readonly string[]; const [, ...a] = b;"),
    (true, "declare const b: readonly string[]; const a = b.slice();"),
    (false, "const a = Object.freeze(['b']);"),
    (false, "function f<const T>(b: T) { return b; } const a = f(['b']);"),
    (
      true,
      "function f<const T extends unknown[]>(b: T) { return b; } const a = f(['b']);",
    ),
    (
      false,
      "function f<const T extends readonly unknown[]>(b: T) { return b; } const a = f(['b']);",
    ),
  ] {
    check(true, code, "readonly string[]");
    check(is_mutable, code, "string[]");
  }
}

/// `object.toString` is the method of all objects, and `object["toString"]` what an index signature tells.
#[test]
fn test_alias_keys_with_members_of_all_objects() {
  for (is_value, code) in [
    (true, "declare const o: Record<string, 'x'>; const k = o['toString'];"),
    (true, "declare const o: Record<string, 'x'>; const k = o.a;"),
    (
      false,
      "declare const o: Record<string, () => 'x'>; const k = o.toString();",
    ),
    (
      true,
      "declare const o: Record<string, () => 'x'>; const k = o['toString']();",
    ),
    (true, "declare const v: NonNullable<void> | 'x'; const k = v ?? 'x';"),
    (
      true,
      "declare const v: NonNullable<void | 'x'>; const k = typeof v === 'undefined' ? 'x' : v;",
    ),
  ] {
    let js = transpile(&format!(
      "{code} class F {{static [k]() {{}}}} namespace F {{export interface x {{}}}} import V = F.x; export = V;"
    ));
    let is_kept = js.contains("module.exports") && !js.contains("_own");
    assert_eq!(is_value, is_kept, "{code}\n{js}");
  }
}

/// The members of classes, objects, arrays and unions decide about `A extends B`, too. The first list has types that are
/// assignable to the second one, and the second list the other ones.
#[test]
fn test_alias_keys_with_compared_members() {
  let long = format!(
    "type T = [{}]; type A = [{}1];",
    ["1"; 10].join(", "),
    "...T, ".repeat(10)
  );
  for (expected, rows) in [
    (
      true,
      &[
        // Members that not all code can use.
        (
          "class B { protected x = 1 } class A extends B { override x = 2 }",
          "A",
          "B",
        ),
        (
          "class B { protected x = 1 } class A extends B { override x = 2 }",
          "{ x: number }",
          "A",
        ),
        (
          "class B { protected x = 1 } class A extends B {} class C extends B { override x = 3 }",
          "C",
          "A",
        ),
        (
          "class B { protected x = 1 } class A extends B { override x = 2 } class C extends A {}",
          "C",
          "B",
        ),
        (
          "class B { protected x = 1 } class A extends B {} class C extends A { override x = 2 }",
          "C",
          "B",
        ),
        (
          "class B { protected x = 1 } class A extends B {} class C extends A { override x = 2 }",
          "C",
          "A",
        ),
        (
          "class B { constructor(protected x: number) {} } class A extends B { override x = 2 }",
          "A",
          "B",
        ),
        // Such members can also be optional.
        ("class A { private x?: number }", "{}", "A"),
        ("class A { protected x?: number }", "{}", "A"),
        (r#"class A { private x?: number; b="" }"#, "{ b: string }", "A"),
        (
          r#"class A { private x?: number; b="" } class B extends A {}"#,
          "{ b: string }",
          "B",
        ),
        (r#"class A { private m?(): void; b="" }"#, "{ b: string }", "A"),
        (
          r#"class A { constructor(private x?: number) {} b="" }"#,
          "{ b: string }",
          "A",
        ),
        // Only the text of a number is an index.
        ("", r#"{ "01": number }"#, "Record<number, string>"),
        ("", r#"{ "-0": number }"#, "Record<number, string>"),
        ("", r#"{ "1e3": number }"#, "Record<number, string>"),
        ("", r#"{ "infinity": number }"#, "Record<number, string>"),
        ("", r#"{ "nan": number }"#, "Record<number, string>"),
        ("", r#"{ "+1": number }"#, "Record<number, string>"),
        ("", r#"{ "1e21": number }"#, "Record<number, string>"),
        // The place of an array decides whether it is a tuple.
        ("const a = [1] satisfies [number];", "typeof a", "{ 0: number }"),
        ("const a = [1] satisfies [number];", "typeof a", "[number]"),
        ("const a = [1] satisfies readonly [1];", "typeof a", "[number]"),
        ("const a = [1] satisfies readonly [1];", "typeof a", "[1]"),
        ("const a = [1] satisfies [1];", "typeof a", "[1]"),
        ("const a = [1] satisfies number[] | [number];", "typeof a", "[number]"),
        ("const a = [1] satisfies [number] | string;", "typeof a", "[number]"),
        // Tuples with more than 100 elements.
        ("LONG type B = [...A];", "B", "{ 0: number }"),
        ("LONG type B = [...A, 2];", "B", "{ 0: number }"),
        ("LONG type B = [...A];", r#"B["length"]"#, "101"),
        ("LONG type B = [2, ...A];", r#"B["length"]"#, "102"),
        (
          "LONG declare const a: A; const [, ...b] = a;",
          "typeof b",
          "{ 0: number }",
        ),
        // Optional methods.
        ("", "{}", "{ a?(): void }"),
        ("interface I { a?(): void } interface I { b: 1 }", "{ b: 1 }", "I"),
        ("interface I { a?(): void } interface J extends I {}", "{}", "J"),
        ("", "Required<{ a?(): number }>", "{ a(): number }"),
        ("", "{}", r#"{ "a"?(): void }"#),
        ("", "{}", "{ 1?(): void }"),
        ("", "{}", r#"{ ["a"]?(): void }"#),
        // Members with computed names.
        (r#"declare const n:"a";"#, "{}", "{ [n]?: string }"),
        (r#"const n="a";"#, "{}", "{ [n]?: string }"),
        (r#"const n="a"; interface I { [n]?: string }"#, "{}", "I"),
        (r#"const n="a"; class A { [n]?: string }"#, "{}", "A"),
        (r#"const n="a"; declare class A { [n]?: string }"#, "{}", "A"),
        (r#"const n="a";"#, "{}", "{ [n]?(): string }"),
        (r#"const n="a"; class A { private [n]?: string }"#, "{}", "A"),
        // Signatures.
        ("", "{ (): number }", "() => number"),
        ("", "{ (): number }", "() => void"),
        ("", "{ (): 1 }", "() => number"),
        ("", "{ (): number; a: 1 }", "() => number"),
        ("", "{ (): number }", "{ length: number }"),
        ("", "{ (): number }", "{ name: string }"),
        ("", "{ new(): number }", "new() => number"),
        ("", "new() => number", "{ new(): number }"),
        ("", "() => number", "{ (): number; a?: 1 }"),
        ("", "() => number", "{ (): number; length: number }"),
        // Types that extend arrays.
        ("interface A extends Array<string> {}", "A", "string[]"),
        ("interface A extends Array<string> {}", "A", "readonly string[]"),
        ("interface A extends Array<string> {}", "A", "{ length: number }"),
        ("interface A extends Array<string> {}", "A", "{ [k: number]: string }"),
        ("interface A extends Array<string> {}", "string[]", "A"),
        ("interface A extends Array<string> { a: 1 }", "A", "string[]"),
        ("interface A extends Array<string> { a?: 1 }", "string[]", "A"),
        ("interface A extends ReadonlyArray<string> {}", "A", "readonly string[]"),
        ("class A extends Array<string> {}", "A", "string[]"),
        ("class A extends Array<string> {}", "A", "readonly string[]"),
        // The names of the members of arrays.
        ("", r#""length""#, "keyof string[]"),
        ("", r#""slice""#, "keyof string[]"),
        ("", r#""push""#, "keyof string[]"),
        ("", r#""slice""#, "keyof readonly string[]"),
        ("", r#""0""#, "keyof [string]"),
        ("", r#""0""#, "keyof [string?]"),
        ("", r#""0""#, "keyof readonly [string]"),
        ("", r#""0""#, "keyof [string, ...string[]]"),
        ("", r#""0""#, "Exclude<keyof [string], keyof string[]>"),
        ("", r#""toString""#, "keyof string[]"),
        // The members of all objects.
        ("", "string", "{ hasOwnProperty: unknown }"),
        ("", "number", "{ hasOwnProperty: unknown }"),
        ("", "string", "{ isPrototypeOf: unknown }"),
        ("", "string", "{ propertyIsEnumerable: unknown }"),
        ("", "string", "{ toString: unknown }"),
        ("", "string", "{ constructor: unknown }"),
        ("", "1", "{ hasOwnProperty: unknown }"),
        // Several types can cover the values of an object together.
        ("", "{ a: boolean }", "{ a: true } | { a: false }"),
        ("", "{ a: 1 | 2 }", "{ a: 1 } | { a: 2 }"),
        ("", "{ a: 1 | 2 }", "{ a: 1 } | { a: 2 } | { a: 3 }"),
        (
          "",
          "{ a: 1 | 2; b: string }",
          "{ a: 1; b: string } | { a: 2; b: string }",
        ),
        ("", "{ a: 1 | 2; b: string }", "{ a: 1; b: string } | { a: 2 }"),
        (
          "",
          r#"{ a: 1 | 2; b:"x" | "y" }"#,
          r#"{ a: 1; b:"x" } | { a: 2; b:"y" } | { a: 1; b:"y" } | { a: 2; b:"x" }"#,
        ),
        ("", r#"{ a: 1 | 2; b:"x" | "y" }"#, "{ a: 1 } | { a: 2 }"),
        (
          "",
          r#"{ a: 1 | 2; b:"x" | "y" }"#,
          "{ a: 1; b: string } | { a: 2; b: string }",
        ),
        ("", "{ a: string | 1 }", "{ a: string } | { a: 1 }"),
        ("", "{ a: string | null }", "{ a: string } | { a: null }"),
        // Each `unique symbol` is a type of its own.
        (
          "declare const s: unique symbol, t: unique symbol;",
          "typeof s & typeof t",
          "never",
        ),
        ("declare const s: unique symbol;", "typeof s", "{}"),
        // A number can belong to an enum.
        ("enum E { X = 1 }", "number", "E"),
        ("enum E { X = 1 }", "number", "E.X"),
        ("enum E { X = 1, Y = 2 }", "number", "E"),
        ("enum E { X = 1, Y = 2 }", "number", "E.X"),
        ("enum E { X = 1, Y = 2 }", "number", r#"E.X | "a""#),
        (r#"enum E { X="a", Y = 1 }"#, "number", "E"),
        (r#"enum E { X="a", Y = 1 }"#, "number", "E.Y"),
      ][..],
    ),
    (
      false,
      &[
        // Such members can also be optional.
        ("class A { private x?: number }", "string", "A"),
        ("class A { private x?: number }", "() => void", "A"),
        ("class A { private x?: number }", "string[]", "A"),
        // Tuples whose elements can be missing.
        ("", "[string?]", "{ 0: string | undefined }"),
        ("", "[string, number?]", "{ 0: string; 1: number | undefined }"),
        // Optional methods.
        ("", "{ a?(): number }", "{ a: (() => number) | undefined }"),
        (
          "",
          "{ a(x: string): number }",
          "{ a(x: string): number; a(x: number): string }",
        ),
        // Members with computed names.
        (r#"const n="a";"#, "{ [n]?: string }", "{ a: string | undefined }"),
        (r#"const n="a"; class A { private [n]="s" }"#, "{ a: string }", "A"),
        (r#"const n="a"; class A { private [n]="s" }"#, "A", "{ a: string }"),
        (
          r#"const n="a"; class A { static [n]?: string }"#,
          "typeof A",
          "{ a: string | undefined }",
        ),
        // Signatures.
        ("", "{}", "{ (): number }"),
        ("", "{}", "{ new(): number }"),
        ("", "{ (): number }", "{ (): string }"),
        ("", "{ (): number }", "{ a?: number }"),
        ("", "{ (): number }", "Record<string, unknown>"),
        ("", "{ (): number }", "{ [k: string]: unknown }"),
        ("", "{ new(): number }", "{ (): number }"),
        ("", "{ (): number }", "{ new(): number }"),
        ("", "new() => string", "new() => number"),
        ("", "new() => number", "() => number"),
        // Types that extend arrays.
        ("interface A extends Array<string> {}", "A", "{ 0: string }"),
        ("interface A extends Array<string> {}", "A", "{ [k: string]: string }"),
        ("interface A extends Array<string> { a: 1 }", "string[]", "A"),
        ("class A<T> extends Array<T> {}", "A<string>", "A<number>"),
        // The names of the members of arrays.
        ("", "symbol", "keyof string[]"),
        ("", "symbol", "keyof [string]"),
        ("", "typeof Symbol.toPrimitive", "keyof string[]"),
        ("", "keyof string[]", "number | symbol"),
        ("", "keyof [string]", "keyof string[]"),
        ("", "keyof [string, string]", "keyof [string]"),
        ("", "keyof string[]", "keyof readonly string[]"),
        ("interface A extends Array<string> { a: 1 }", r#""b""#, "keyof A"),
        ("", r#""b""#, "keyof (string[] & { a: 1 })"),
        ("", "symbol", "keyof { [Symbol.iterator]: 1 }"),
        // A name in a pattern accepts an array.
        ("const { a }={ a: [1] };", "typeof a", "[number]"),
        ("const [a] = [[1]];", "typeof a", "[number]"),
        ("const { a }=Object.freeze({ a: [1] });", "typeof a", "[number]"),
        ("const { a: { b } }={ a: { b: [1] } };", "typeof b", "[number]"),
        (r#"const [...b] = [1,"x"];"#, "typeof b", "[number, string]"),
        ("const [...b] = [[1]];", "typeof b", "[[number]]"),
        ("const [...b] = [[1]];", "typeof b", "[number[]]"),
        // The members of all objects.
        ("", "string", "{ length: string }"),
        ("", "string", "{ length: 1 }"),
        ("", r#""x""#, "{ length: number }"),
        ("", r#""x""#, "{ length: 1 }"),
        ("", "number", "{ length: number }"),
        ("", "number", "{ length?: number }"),
        ("", "boolean", "{ length: number }"),
        // Each `unique symbol` is a type of its own.
        (
          "declare const s: unique symbol, t: unique symbol;",
          "typeof s",
          "typeof t",
        ),
        ("declare const s: unique symbol;", "symbol", "typeof s"),
        ("declare const s: unique symbol; const t = s;", "typeof t", "typeof s"),
        ("declare const s: unique symbol; let t = s;", "typeof t", "typeof s"),
        ("const s = Symbol(); const t = Symbol();", "typeof s", "typeof t"),
        ("const s = Symbol();", "symbol", "typeof s"),
        (r#"const s = Symbol.for("a");"#, "symbol", "typeof s"),
        (
          r#"const s = Symbol.for("a"), t = Symbol.for("a");"#,
          "typeof s",
          "typeof t",
        ),
        ("const s = Symbol(); const a = [s] as const;", "symbol", "(typeof a)[0]"),
        (
          "class A { static readonly s: unique symbol; static readonly t: unique symbol }",
          "typeof A.s",
          "typeof A.t",
        ),
        // A number can belong to an enum.
        ("enum E { X = 1 }", "typeof E", "{ Y: number }"),
        // Each part of an intersection counts.
        ("", "{ a: unknown }", r#"{ a:"x" } & { a: any }"#),
        ("", "{ a: string }", r#"{ a:"x" } & { a: any }"#),
      ],
    ),
  ] {
    for (declarations, source, target) in rows {
      let declarations = declarations.replace("LONG", &long);
      assert_eq!(
        expected,
        is_assignable(&declarations, source, target),
        "{declarations} {source} | {target}"
      );
    }
  }
}

/// A pattern asks for a tuple where it takes one apart, and the name of a constant for its own symbol.
#[test]
fn test_alias_keys_with_contexts() {
  check_keys(&[
    ("const { k } = { k: 'x' as const };", true),
    ("const { a: [k] } = { a: ['x' as const, 1] };", true),
    ("const [[k] = ['z' as const]] = [['x' as const]];", false),
    ("const [, k] = [1, 'x' as const];", true),
    (
      "declare const s: unique symbol; declare const v: typeof s; const k = v === s ? 'x' : 'x';",
      true,
    ),
    ("declare const f: { (): 'x' }; const k = f();", true),
    (
      "declare const f: { (a: number): 'z'; (a: string): 'x' }; const k = f('s');",
      true,
    ),
    (
      "declare const f: { (a: number): 'z'; (a: string): 'x' }; const k = f(1);",
      false,
    ),
    ("declare const f: { new (): { a: 'x' } }; const k = new f().a;", true),
    ("declare const f: (() => 'x') & { a: 1 }; const k = f();", true),
    (
      "interface A extends Array<'x'> {} declare const a: A; const [k] = a;",
      true,
    ),
    (
      "interface A extends Array<'x'> {} declare const a: A; const k = [...a][0];",
      true,
    ),
    (
      "class A { m(): 'x'; m(a: number): 'z'; m(a?: any): any {} } const k = new A().m();",
      true,
    ),
    // The type `{}` has all strings.
    (
      "declare const v: NonNullable<unknown>; const k = typeof v === 'string' ? v : 'x';",
      false,
    ),
    (
      "declare const v: { length: number } | 'x'; const k = typeof v === 'string' ? v : 'x';",
      false,
    ),
    (
      "declare const v: { a: 1 } | 'x'; const k = typeof v === 'string' ? v : 'x';",
      true,
    ),
  ]);
  // The elements of several arrays at once are unknown.
  let js = export(
    "const k = Array.from(Object.assign([], ['x'] as readonly 'x'[]))[0]; class F {static [k]() {}}",
    "x",
  );
  assert!(js.contains("if (_own) module.exports = V;"), "{js}");
}

/// Index signatures, symbols, receivers, callbacks and computed enums decide about `A extends B`, too. The first list has
/// types that are assignable to the second one, and the second list the other ones.
#[test]
fn test_alias_keys_with_compared_signatures() {
  for (expected, rows) in [
    (
      true,
      &[
        // Tests and assertions. An assertion has the result `void`.
        ("", "() => never", "(x: unknown) => asserts x is string"),
        ("", "() => void", "(x: unknown) => asserts x is string"),
        ("", "() => undefined", "(x: unknown) => asserts x is string"),
        ("", "() => 1", "(x: unknown) => asserts x is string"),
        ("", "() => boolean", "(x: unknown) => asserts x is string"),
        ("", "() => any", "(x: unknown) => asserts x is string"),
        ("", "() => unknown", "(x: unknown) => asserts x is string"),
        ("", "() => void", "(x: unknown) => asserts x"),
        ("", "() => never", "(x: unknown) => asserts x"),
        ("", "() => 1", "(x: unknown) => asserts x"),
        ("", "{ m(): void }", "{ m(x: unknown): asserts x }"),
        (
          "",
          "(x: unknown) => asserts x is string",
          "(x: unknown) => asserts x is string",
        ),
        (
          "",
          "(x: unknown) => asserts x is string",
          "(x: unknown) => asserts x is number",
        ),
        // Every object has members of any type.
        ("", "object", "Record<string, any>"),
        ("", "object", "{ [k: string]: any }"),
        ("", "() => number", "Record<string, any>"),
        ("", "() => number", "{ [k: string]: any }"),
        ("", "string & { a: 1 }", "{ [k: string]: any }"),
        ("", "object", "Record<PropertyKey, any>"),
        ("", "() => 1", "Record<PropertyKey, any>"),
        ("", "{ a: 1 }", "{ [k: symbol]: any }"),
        ("", "{ a: 1 }", "{ [k: symbol]: 1 }"),
        ("", "{ a: 1 }", "{ [k: string]: any; [n: number]: 1 }"),
        ("", "{ a: 1 }", "Record<PropertyKey, any>"),
        ("", "{ a: 1 }", "Record<PropertyKey, 1>"),
        // The numbers of an enum that only the running program knows.
        (r#"enum E { X = "abc".length, Y = 1 }"#, "E.X & E.Y", "never"),
        (r#"enum E { X = "abc".length, Y = 1 }"#, "E.X & 1", "never"),
        ("declare enum E { X, Y }", "1", "E.X"),
        (r#"enum E { X = "abc".length, Y = 1 }"#, "`${E.X}`", "string"),
        // A name can be a number and a string at once.
        ("", "1", r#"keyof ({ 1: 1 } & { "1": 1 })"#),
        ("", r#""1""#, r#"keyof ({ "1": 1 } & { 1: 1 })"#),
        ("", "1", r#"keyof (({ 1: 1 } & { "1": 1 }) & { a: 1 })"#),
        ("", "1", r#"keyof Partial<{ 1: 1 } & { "1": 1 }>"#),
        ("", "1", r#"keyof ({ 1: 1; a: 1 } & { "1": 1 } | { 1: 2 })"#),
        (r#"type T = { 1: 1 } & { "1": 1 };"#, r#"1 | "1""#, "keyof T"),
        (r#"type T = { "1": 1 } & { 1: 1 };"#, r#"1 | "1""#, "keyof T"),
        ("", "1", r#"keyof ({ [P in 1]: 1 } & { [P in "1"]: 1 })"#),
        ("", "1", r#"keyof (Record<1, 1> & Record<"1", 1>)"#),
        ("", "1", r#"keyof Record<1 | "1", 1>"#),
        ("", r#""1""#, r#"keyof Record<"1" | 1, 1>"#),
        // Private members of several declarations exclude each other.
        ("class A { private x = 1 }", "A & { x: number }", "never"),
        ("class A { private x = 1 } class B { private x = 1 }", "A & B", "never"),
        (
          "class A { protected x = 1 } class B { private x = 1 }",
          "A & B",
          "never",
        ),
        ("class A { private x = 1 }", "A & { x?: number }", "never"),
        ("class A { private x = 1 }", "A & { readonly x: number }", "never"),
        ("class A { private x: any = 1 }", "A & { x: any }", "never"),
        ("class A { private x() {} }", "A & { x(): void }", "never"),
        ("class A { private get x() { return 1 } }", "A & { x: number }", "never"),
        (
          "class A { constructor(private x: number) {} }",
          "A & { x: number }",
          "never",
        ),
        ("class A { private x = 1 } interface I { x: number }", "A & I", "never"),
        ("class A { private x = 1 }", r#"(A & { x: number }) | "a""#, r#""a""#),
        ("class A { private x = 1 }", r#""zz""#, "keyof (A & { x: number })"),
        ("class A { private x = 1 } class B { x = 1 }", "A & B", "never"),
        // Members with symbols.
        ("const s = Symbol();", "{ [s]: 1 } & { [s]: 2 }", "never"),
        ("const s = Symbol();", "{ [s]: number }", "{ [s]?: number }"),
        ("const s = Symbol();", "{ [s]: number }", "{ [s]?: number; x?: 1 }"),
        ("const s = Symbol();", "{}", "{ [s]?: number }"),
        ("const s = Symbol();", "{ [s]: 1 }", "{ [s]: 1 }"),
        ("const s = Symbol();", "{ [s]: 1 }", "{ [s]: number }"),
        (
          "",
          "{ [Symbol.iterator](): number }",
          "{ [Symbol.iterator]?(): number }",
        ),
        ("", "{ [Symbol.iterator](): number }", "{ [Symbol.iterator](): number }"),
        ("", "{ [Symbol.iterator](): 1 }", "{ [Symbol.iterator](): number }"),
        ("const s = Symbol(); class A { [s] = 1 }", "A", "{ [s]: number }"),
        ("const s = Symbol();", "{ [s]: 1 }[typeof s]", "1"),
        ("", "{ x: 1 }", "{ x?: 1; [Symbol.iterator]?: 1 }"),
        // Index signatures of base types.
        (
          "interface A extends Record<string, number> { [n: number]: 1 }",
          "A",
          "{ [n: number]: 1 }",
        ),
        (
          "interface A extends Record<number, 1> { [n: string]: number }",
          "A",
          "{ [n: number]: 1 }",
        ),
        (
          "interface B { [n: number]: 1 } interface A extends B { [n: string]: number }",
          "A",
          "{ [n: number]: 1 }",
        ),
        (
          "interface B { [n: string]: number } interface A extends B { [n: number]: 1 }",
          "A",
          "{ [n: number]: 1 }",
        ),
        (
          "class B { [n: string]: number } class A extends B { [n: number]: 1 }",
          "A",
          "{ [n: number]: 1 }",
        ),
        (
          "class B { [n: number]: 1 } class A extends B { [n: string]: number }",
          "A",
          "{ [n: number]: 1 }",
        ),
        (
          r#"interface A extends Array<string> { [n: number]: "a" }"#,
          "A",
          r#"{ [n: number]: "a" }"#,
        ),
        (
          "interface A extends Record<string, number> { [n: number]: 1 }",
          "number",
          "keyof A",
        ),
        ("interface A extends Record<string, number> {}", "number", "keyof A"),
        (
          "class A { static [n: string]: number }",
          "typeof A",
          "{ [n: string]: number }",
        ),
        (
          "class A { static [n: string]: number; static [n: number]: 1 }",
          "typeof A",
          "{ [n: number]: 1 }",
        ),
        (
          "interface A { [n: string]: number; [n: number]: 1 }",
          "A",
          "{ [n: number]: 1 }",
        ),
        (
          "interface A { [n: number]: 1; [n: string]: number }",
          "A",
          "{ [n: number]: 1 }",
        ),
        // Tests that TypeScript infers.
        (
          r#"const f = (x: unknown) => typeof x === "string";"#,
          "typeof f",
          "(x: unknown) => x is string",
        ),
        (
          r#"const f = (x: unknown) => typeof x === "string";"#,
          "typeof f",
          "(x: unknown) => asserts x",
        ),
        (
          r#"const f = (x: string | number) => typeof x === "string";"#,
          "typeof f",
          "(x: string | number) => x is string",
        ),
        (
          r#"const f = (y: 1, x: string | number) => typeof x === "string";"#,
          "typeof f",
          "(y: 1, x: string | number) => x is string",
        ),
        (
          r#"function f(x: string | number) { return x === "a" }"#,
          "typeof f",
          r#"(x: string | number) => x is "a""#,
        ),
        (
          r#"function f(x: string | number) { return x === "a" || x === 1 }"#,
          "typeof f",
          r#"(x: string | number) => x is "a" | 1"#,
        ),
        (
          r#"class A { m(x: string | number) { return typeof x === "string" } }"#,
          "A",
          "{ m(x: string | number): x is string }",
        ),
        (
          r#"function f(x: string | number): x is string { return typeof x === "string" }"#,
          "typeof f",
          "(x: string | number) => x is string",
        ),
        // Mapped types.
        (
          "interface B { a: 1 } interface A extends B { [k: string]: number }",
          r#"A["a"]"#,
          "1",
        ),
        ("", "{ [P in keyof { [k: string]: 1; a: 1 }]: P }", r#"{ a: "a" }"#),
        (
          r#"enum E { X = "abc".length, Y = 1 }"#,
          "Record<E.X, 1>",
          "Record<2, 1>",
        ),
        (
          r#"enum E { X = "abc".length, Y = 1 }"#,
          "Record<number, 1>",
          "Record<2, 1>",
        ),
        ("", "1", r#"Partial<Omit<{ 1: 1 } & { "1": 1 }, "a">>"#),
        ("", "{ b: 1 }", r#"Partial<Omit<{ 1: 1 } & { "1": 1 }, "a">>"#),
        ("", "{ b: 1 }", r#"Partial<Pick<{ 1: 1 } & { "1": 1 }, 1 | "1">>"#),
        ("enum G { a }", "G.a & boolean & any", "never"),
        ("enum G { a }", "{ r: G.a } & { r: boolean } & { r: any }", "never"),
        (
          "enum G { a }",
          r#"{ r: G.a } & { r: boolean } & { k?: "z" } & Readonly<{ r: any }>"#,
          "never",
        ),
        ("enum G { a }", "{ r: 1 } & { r: boolean } & { r: any }", "never"),
        ("const s = Symbol();", "Pick<{ [s]: 1; a: 2 }, typeof s>", "{ [s]: 1 }"),
        ("const s = Symbol();", "Omit<{ [s]: 1; a: 2 }, typeof s>", "{ a: 2 }"),
        // Members that all objects have.
        ("", "string[] & { toString?: never }", "never"),
        ("", "string[] & { slice?: never }", "never"),
        ("", r#"string[] & { length: "a" }"#, "never"),
        // Index signatures of the parts of an intersection.
        (
          "",
          "{ [k: string]: 1 | 2 } & { [k: string]: 2 | 3 }",
          "{ [k: string]: 2 }",
        ),
        (
          "",
          "{ [k: string]: 1 | 2 } & { [k: string]: 2 | 3 }",
          "{ [k: number]: 2 }",
        ),
        ("", "{ [k: string]: number; [n: number]: 1 }", "{ [n: number]: 1 }"),
        ("", "{ [k: string]: number; [n: number]: 1 }", "{ [k: string]: number }"),
        ("", "{ [k: string]: 1 }", "{ [k: string]: number; [n: number]: 1 }"),
        (
          "",
          "{ [k: string]: number; [n: number]: 1 }",
          "{ [k: string]: number; [n: number]: 1 }",
        ),
        ("", "({ [k: string]: number } & { [n: number]: 1 })[number]", "1"),
        ("", "{ [k: string]: number; [n: number]: 1 }[number]", "1"),
        ("", r#"{ [k: string]: number; [n: number]: 1 }["1"]"#, "1"),
        ("", r#"{ [k: string]: number; [n: number]: 1 }["a"]"#, "number"),
        ("", "{ [k: symbol]: 2 }", "{ [Symbol.iterator]?: 1 }"),
        // Parameters that are functions.
        ("", r#"{ m(f: () => "a"): void }"#, "{ m(f: () => string): void }"),
        (
          "",
          "(f: (x: unknown) => x is string) => void",
          r#"(f: (x: unknown) => x is "a") => void"#,
        ),
        // Big integers and template literal types.
        ("", "1n", "bigint"),
        ("", "bigint", "{ toString(): string }"),
        ("", "bigint & string", "never"),
        ("", "bigint & 1n", "1n"),
        ("", "1n | bigint", "bigint"),
        ("const a = 1n, b = a * 2n;", "typeof b", "bigint"),
        ("const a = 1n, b = -a;", "typeof b", "bigint"),
        (
          r#"declare let a: string | bigint; const b = typeof a === "bigint" ? a : 1n;"#,
          "typeof b",
          "bigint",
        ),
        (
          r#"declare let a: string | bigint; const b = typeof a === "bigint" ? "x" : a;"#,
          "typeof b",
          "string",
        ),
        ("", "`a${string}`", "string"),
        ("", "string", "`${string}`"),
        ("", "`a${string}`", "{ length: number }"),
        ("", "`a${string}` & string", "`a${string}`"),
      ][..],
    ),
    (
      false,
      &[
        // The type of `this`.
        ("", "(this: string) => void", "(this: number) => void"),
        ("", r#"(this: "a") => void"#, "(this: string) => void"),
        ("", "(this: string) => void", "(this: void) => void"),
        ("", "(this: string) => void", "(this: unknown) => void"),
        ("", "(this: never) => void", "(this: string) => void"),
        ("", "(this: { a: 1; b: 2 }) => void", "(this: { a: 1 }) => void"),
        ("", "{ m(this: string): void }", "{ m(this: number): void }"),
        ("", "{ (this: string): void }", "(this: number) => void"),
        ("", "(this: string, a: 1) => void", "(this: number, a: 1) => void"),
        ("", "(this: string) => void", "(this: number, ...args: any[]) => any"),
        (
          "class A { m(this: string) {} } class B { m(this: number) {} }",
          "A",
          "B",
        ),
        ("function f(this: string) {}", "typeof f", "(this: number) => void"),
        ("", "(this: string) => void", "(this: string | number) => void"),
        // The numbers of an enum that only the running program knows.
        (r#"enum E { X = "abc".length, Y = 1 }"#, "E.X", "E.Y"),
        (r#"enum E { X = "abc".length, Y = 1 }"#, "E.Y", "E.X"),
        (r#"enum E { X = "abc".length, Y = 1 }"#, "E", "E.X"),
        (r#"enum E { X = "abc".length, Y = "ab".length }"#, "E.X", "E.Y"),
        (r#"enum E { X = "abc".length, Y = "ab".length }"#, "E", "E.X"),
        (
          r#"enum E { X = "abc".length, Y = 1 } enum F1 { X = "abc".length }"#,
          "E.X",
          "F1.X",
        ),
        (
          r#"enum E { X = "abc".length, Y = 1 } enum F1 { X = "abc".length }"#,
          "E.X",
          "F1",
        ),
        (r#"enum E { X = "abc".length, Y = 1 }"#, "Exclude<E, E.X>", "never"),
        (r#"enum E { X = "abc".length, Y = 1 }"#, "{ a: E.X }", "{ a: E.Y }"),
        ("declare const n: number; enum E { X = n, Y = 1 }", "E.X", "E.Y"),
        ("declare const n: number; enum E { X = n + 1, Y = 1 }", "E.X", "E.Y"),
        ("enum E { X = Math.random(), Y = Math.random() }", "E.X", "E.Y"),
        (r#"enum E { X = "abc".length, Y = X }"#, "E.X", "E.Y"),
        // A name can be a number and a string at once.
        ("", r#""1""#, r#"keyof Pick<{ 1: 1 } & { "1": 1 }, 1>"#),
        // Members with symbols.
        ("const s = Symbol();", "{ [s]: number }", "{ x?: string }"),
        ("", "{ [Symbol.iterator](): number }", "{ x?: string }"),
        ("const s = Symbol();", "{ [s]?: 1 }", "{ a?: 1 }"),
        ("const s = Symbol(); interface A { [s]: 1 }", "A", "{ x?: string }"),
        (
          "const s = Symbol(); interface A { [s]: 1 } interface B extends A {}",
          "B",
          "{ x?: string }",
        ),
        ("const s = Symbol();", "{ [s]: number }", "{ [s]?: string }"),
        (
          "const s = Symbol(), t = Symbol();",
          "{ [s]: number }",
          "{ [t]?: number }",
        ),
        (
          "const s = Symbol(), t = Symbol();",
          "{ [s]: number }",
          "{ [t]: number }",
        ),
        ("const s = Symbol();", "{ a: 1 }", "{ [s]?: number }"),
        ("const s = Symbol();", "{ [s]: 1 }", "{ [s]: 2 }"),
        ("const s = Symbol();", "{ a: 1 }", "{ [s]: 2 }"),
        ("const s = Symbol();", "{ [s]?: 1 }", "{ [s]: 1 }"),
        ("", "{ [Symbol.iterator](): number }", "{ [Symbol.iterator](): string }"),
        // Index signatures of the parts of an intersection.
        ("", "{ [n: number]: 1 } & { [k: string]: number }", "{ [k: string]: 1 }"),
        ("", "{ [k: string]: number } & { [n: number]: 1 }", "{ [k: string]: 1 }"),
        ("", "{ [n: number]: 1 } & { a: 2 }", "{ [k: string]: 1 }"),
        ("", r#"({ [k: string]: number } & { [n: number]: 1 })["a"]"#, "1"),
        (
          "",
          "string[] & { [k: string]: {} }",
          "{ [k: number]: { [k: string]: number } }",
        ),
        ("", "{ [k: string]: number } & { [n: number]: 1 }", "{ [k: number]: 2 }"),
        ("", "{ [k: string]: number; [n: number]: 1 }", "{ [k: string]: 1 }"),
        ("", "{ [k: string]: number }", "{ [k: string]: number; [n: number]: 1 }"),
        (
          "",
          "{ [k: string]: number; [n: number]: 1 }",
          "{ [k: string]: number; [n: number]: 2 }",
        ),
        ("", "({ [k: string]: number } & { [n: number]: 1 })[string]", "1"),
        ("", r#"{ [k: string]: number; [n: number]: 1 }["a"]"#, "1"),
        // Parameters that are functions.
        (
          "",
          "(f: (this: number) => void) => void",
          "(f: (this: string) => void) => void",
        ),
        (
          "",
          "{ m(f: (a: string) => void): void }",
          r#"{ m(f: (a: "a") => void): void }"#,
        ),
        (
          "",
          r#"{ m(f: (g: (a: "a") => void) => void): void }"#,
          "{ m(f: (g: (a: string) => void) => void): void }",
        ),
        // Big integers and template literal types.
        ("const a = 1n, b = a * 2n;", "typeof b", "number"),
        ("", "bigint", "number"),
        ("", "bigint", "1n"),
        ("", "bigint", "object"),
        ("", "bigint", "{ toFixed(): string }"),
        ("let a = 1n;", "typeof a", "1n"),
        ("", "`a${string}`", "number"),
        ("", "string", "`a${string}`"),
        ("", "`a${string}`", "object"),
        // Mapped types.
        ("", r#"Omit<{ [k: string]: number; a: 1 }, "b">"#, "{ a: 1 }"),
        ("", r#"Omit<{ [k: string]: number; a: 1 }, "b">"#, "{ a: number }"),
        ("", "Record<string, 1>", "Record<2, 1>"),
        ("", "Record<string, 1>", r#"Record<"a" | 1, 1>"#),
        ("", r#"{ q: object } & Readonly<{ q: ["x"] } & { q: 1 | 2 }>"#, "never"),
        ("", r#"({ a?: "y" } & { a: "x" } & { a: any })["a"]"#, "never"),
        ("const s = Symbol();", "Pick<{ [s]: 1; a: 2 }, typeof s>", "{ a: 2 }"),
        ("const s = Symbol();", "Omit<{ [s]: 1; a: 2 }, typeof s>", "{ [s]: 1 }"),
        ("const s = Symbol();", "Partial<{ [s]: 1; a: 2 }>", "{ [s]: 1 }"),
        ("const s = Symbol();", "Record<typeof s, 1>", "{ [s]: 2 }"),
        (
          "const s = Symbol(); const o = { [s]: 1, a: 2 };",
          "typeof o",
          "{ [s]: string }",
        ),
        (
          "const s = Symbol(); const o = { [s]: 1, a: 2 };",
          "keyof typeof o",
          r#""a""#,
        ),
        // The type `object`.
        ("", r#""a""#, "object & { length: number }"),
        ("", r#""a""#, "object & {}"),
        ("", r#""a""#, "object & Partial<{ length: number }>"),
        ("", "1", "object & { toFixed(): string }"),
        (
          r#"enum E { X = "abc".length, Y = 1 }"#,
          "E.X",
          "object & { toString: () => string }",
        ),
        // Members of primitive values.
        ("", "symbol & { [k: string]: number }", "{ a?: 1 }"),
        ("", "string & { [k: string]: number }", "{ a?: 1 }"),
        ("", "string & { b: 1 }", "{ a?: 1 }"),
        // Members that all objects have.
        ("", "{ a?: 1 } & { toString?: null }", "{ [k: string]: number }"),
        // Tests and assertions. An assertion has the result `void`.
        ("", "(x: unknown) => asserts x is string", "(x: unknown) => undefined"),
        ("", "(x: unknown) => asserts x is string", "(x: unknown) => boolean"),
        ("", "(x: unknown) => asserts x is string", "(x: unknown) => x is string"),
        ("", "(x: unknown) => x is string", "(x: unknown) => x is number"),
        ("", "(x: unknown) => x is string", r#"(x: unknown) => x is "a""#),
        (
          "",
          "(x: unknown, y: unknown) => x is string",
          "(x: unknown, y: unknown) => y is string",
        ),
        (
          "",
          "(y: unknown, x: unknown) => x is string",
          "(x: unknown, y: unknown) => x is string",
        ),
        ("", "ReturnType<(x: unknown) => asserts x>", "undefined"),
        // Every object has members of any type.
        ("", "bigint", "{ [k: string]: any }"),
        ("class A { a = 1 }", "typeof A", "{ [k: string]: unknown }"),
        ("function f() {}", "typeof f", "{ [k: string]: unknown }"),
        ("", "object", "{ [k: symbol]: any }"),
        ("", "{ 1: 2 }", "{ [k: string]: any; [n: number]: 1 }"),
        // Index signatures of base types.
        ("interface A { [n: number]: 1; [n: string]: number }", r#"A["b"]"#, "1"),
        (
          "",
          "{ [n: string]: number; [n: symbol]: string }",
          "{ [n: symbol]: number }",
        ),
        ("", "{ [n: symbol]: string }", r#"{ [n: symbol]: "a" }"#),
        ("const s = Symbol();", "{ [s]: 1 }", "{ [n: symbol]: string }"),
      ],
    ),
  ] {
    for (declarations, source, target) in rows {
      assert_eq!(
        expected,
        is_assignable(declarations, source, target),
        "{declarations} {source} | {target}"
      );
    }
  }
}

/// Only libraries after ES2022 have some members of arrays and strings, so the generated code looks for the member.
#[test]
fn test_alias_keys_with_recent_library_members() {
  for (source, target, expected) in [
    ("'toSorted'", "keyof string[]", None),
    ("'with'", "keyof [1]", None),
    ("string[]", "{ toSorted: unknown }", None),
    ("'a'", "{ toWellFormed: unknown }", None),
    ("'at'", "keyof string[]", Some(true)),
    ("'slice'", "keyof string[]", Some(true)),
    ("'a'", "keyof string[]", Some(false)),
    ("keyof string[]", "keyof number[]", Some(true)),
    ("keyof string[]", "PropertyKey", Some(true)),
    ("'toSorted'", "keyof string[] | 'toSorted'", Some(true)),
  ] {
    let js = export(
      &format!("declare const k: ({source}) extends {target} ? 'x' : 'z'; class F {{static [k]() {{}}}}"),
      "x",
    );
    let result = (!js.contains("_own")).then(|| js.contains("module.exports"));
    assert_eq!(expected, result, "{source} | {target}\n{js}");
  }
}

/// Only a constant with a direct call of `Symbol()` or `Symbol.for()` has a type of its own.
#[test]
fn test_alias_keys_with_new_symbols() {
  for (declaration, is_own) in [
    ("const s = Symbol();", true),
    ("const s = Symbol.for('a');", true),
    ("const s = ((Symbol()));", true),
    ("const s = (Symbol.for('a'));", true),
    ("const s = Symbol?.();", true),
    ("const s = Symbol.for?.('a');", true),
    ("const s = Symbol?.for('a');", true),
    ("const s: unique symbol = (Symbol());", true),
    ("const s = Symbol.iterator;", false),
    ("const s = globalThis.Symbol();", false),
    ("const S = Symbol; const s = S();", false),
    ("const s = (Symbol)();", false),
    ("const s = Symbol!();", false),
    ("const s = Symbol['for']('a');", false),
    ("const s = (Symbol.for)('a');", false),
    ("const s = (Symbol).for('a');", false),
    ("const s = Symbol() as symbol;", false),
    ("const s = true ? Symbol() : Symbol();", false),
    ("let s = Symbol();", false),
    ("const r = (Symbol()), s = r;", false),
  ] {
    assert_eq!(
      !is_own,
      is_assignable(declaration, "symbol", "typeof s"),
      "{declaration}"
    );
  }
  for (declaration, is_own) in [
    ("static readonly s = Symbol();", true),
    ("static readonly s = (Symbol());", true),
    ("static readonly s = globalThis.Symbol();", false),
    ("static s = Symbol();", false),
  ] {
    let declaration = format!("class A {{ {declaration} }}");
    assert_eq!(
      !is_own,
      is_assignable(&declaration, "symbol", "typeof A.s"),
      "{declaration}"
    );
  }
}

/// The same generic type with arguments that are not known can stand for different types.
#[test]
fn test_alias_keys_with_unknown_type_arguments() {
  for (types, expected) in [
    ("G<X>, G<Y>", None),
    ("G<X>[], G<Y>[]", None),
    ("G<1>, G<1>", Some(true)),
  ] {
    let (source, target) = types.split_once(", ").unwrap();
    let js = export(
      &format!(
        "import {{ X, Y }} from 'm'; type G<T> = {{ a: T }}; declare const k: {source} extends {target} ? 'x' : 'z'; class F {{static [k]() {{}}}}"
      ),
      "x",
    );
    let result = (!js.contains("_own")).then(|| js.contains("module.exports"));
    assert_eq!(expected, result, "{types}\n{js}");
  }
}

/// An index signature for the strings of a template literal type is nearer than the one for all strings.
#[test]
fn test_alias_keys_with_template_index_signatures() {
  let declarations = "interface I { a: 1 } interface J { [k: string]: 1 } type T = { [k: string]: string; [k: `data-${string}`]: \"x\"; [k: `${string}-b`]: \"x\" | \"y\" }; type N = { [k: string]: 1 | 2; [k: `a${number}`]: 1; [k: `${bigint}`]: 2 };";
  for (expected, pairs) in [
    (
      true,
      &[
        ("T[\"data-a\"]", "\"x\""),
        ("T[\"data-b\"]", "\"x\""),
        ("T[\"c-b\"]", "\"x\" | \"y\""),
        ("T[\"data\"]", "string"),
        ("Partial<T>[\"data-a\"]", "\"x\" | undefined"),
        ("Readonly<T>[\"data-a\"]", "\"x\""),
        ("T[`data-${string}`]", "\"x\""),
        ("N[\"a1\"]", "1"),
        ("N[\"a1.5\"]", "1"),
        ("N[\"-12\"]", "2"),
        (
          "{ [k: string]: 1 | 2; [k: `a${string}`]: 1 | 2; [k: `${string}b`]: 1 }[\"ab\"]",
          "1",
        ),
        ("{ [k: string]: number; [k: number]: 1 }", "{ [k: `${number}`]: 1 }"),
        ("{ [k: number]: 1 }", "{ [k: `a${string}`]: 1 }"),
        ("{ [k: `a${string}`]: 1 }", "{ [k: `ab${string}`]: 1 }"),
        ("J", "{ [k: `a${string}`]: 1 }"),
        ("{ a: 1 }", "{ [k: `a${string}`]: 1 }"),
        ("{ b: 2 }", "{ [k: `a${string}`]: 1 }"),
        ("string", "{ [k: `${number}`]: string }"),
        ("({ [k: string]: 1 } & { [k: `a${string}`]: 2 })[\"ab\"]", "2"),
        ("`a${string}` | \"ab\"", "`a${string}`"),
        ("\"a1b\"", "`a${number}b`"),
        ("`a${number}`", "`a${string}`"),
        ("`a1${string}`", "`a${string}`"),
      ][..],
    ),
    (
      false,
      &[
        ("T[\"c-b\"]", "\"x\""),
        ("T[\"data\"]", "\"x\""),
        ("Partial<T>[\"data-a\"]", "\"x\""),
        ("N[\"aNaN\"]", "1"),
        ("N[\"a\"]", "1"),
        ("N[\"012\"]", "2"),
        ("N[12]", "2"),
        ("{ [k: string]: number; [k: number]: 2 }", "{ [k: `${number}`]: 1 }"),
        ("{ [k: `ab${string}`]: 2 }", "{ [k: `a${string}`]: 1 }"),
        ("I", "{ [k: `a${string}`]: 1 }"),
        ("{ a: 2 }", "{ [k: `a${string}`]: 1 }"),
        ("{ a: 1 } & I", "{ [k: `a${string}`]: 1 }"),
        ("() => 1", "{ [k: `a${string}`]: 1 }"),
        ("\"ab\"", "`a${number}b`"),
        ("`a${string}`", "`a${number}`"),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(
        expected,
        is_assignable(declarations, source, target),
        "{source} | {target}"
      );
    }
  }
}

/// A callback that tests or asserts something is compared like any other type.
#[test]
fn test_alias_keys_with_tested_arguments() {
  for (expected, pairs) in [
    (
      true,
      &[
        (
          "{ m(f: (x: unknown) => boolean): void }",
          "{ m(f: (x: unknown) => asserts x): void }",
        ),
        (
          "{ m(f: (x: unknown) => asserts x): void }",
          "{ m(f: (x: unknown) => boolean): void }",
        ),
        (
          "{ m(f: (x: unknown) => asserts x): void }",
          "{ m(f: (x: string) => void): void }",
        ),
        (
          "{ m(f: (x: unknown) => x is string): void }",
          "{ m(f: (x: unknown) => boolean): void }",
        ),
        (
          "{ m(f: (x: string) => void): void }",
          "{ m(f: (x: unknown) => void): void }",
        ),
        (
          "{ m(f: () => void): void }",
          "{ m(f: (x: unknown) => asserts x is string): void }",
        ),
        (
          "{ m: (f: (x: unknown) => asserts x) => void }",
          "{ m: (f: (x: unknown) => boolean) => void }",
        ),
        (
          "{ m: (f: (x: string) => void) => void }",
          "{ m: (f: (x: unknown) => void) => void }",
        ),
      ][..],
    ),
    (
      false,
      &[
        (
          "{ m: (f: (x: unknown) => boolean) => void }",
          "{ m: (f: (x: unknown) => asserts x) => void }",
        ),
        (
          "{ m: (f: (x: unknown) => asserts x) => void }",
          "{ m: (f: (x: string) => void) => void }",
        ),
        (
          "{ m: (f: (x: unknown) => x is string) => void }",
          "{ m: (f: (x: unknown) => boolean) => void }",
        ),
        (
          "{ m: (f: () => void) => void }",
          "{ m: (f: (x: unknown) => asserts x is string) => void }",
        ),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(expected, is_assignable("", source, target), "{source} | {target}");
    }
  }
}

/// A string can have any characters, but no string is the name of a symbol.
#[test]
fn test_alias_keys_with_names_like_symbols() {
  for (expected, pairs) in [
    (
      true,
      &[
        ("\"\\0@iterator\"", "keyof { \"\\0@iterator\": 1 }"),
        ("typeof Symbol.iterator", "keyof { [Symbol.iterator]: 1 }"),
        ("{ \"\\0@iterator\": 1 }[\"\\0@iterator\"]", "1"),
        ("{ \"\\0@iterator\": 2 }", "{ [k: symbol]: 1 }"),
        ("keyof { \"\\0\": 1; \"\\0@\": 1; \"\\0\\0@a\": 1 }", "string"),
        ("`${\"\\0@a\"}b`", "\"\\0@ab\""),
      ][..],
    ),
    (
      false,
      &[
        ("typeof Symbol.iterator", "keyof { \"\\0@iterator\": 1 }"),
        ("\"\\0@iterator\"", "keyof { [Symbol.iterator]: 1 }"),
        ("{ [Symbol.iterator]: 1 }", "{ \"\\0@iterator\": 1 }"),
        ("{ \"\\0@iterator\": 1 }", "{ [Symbol.iterator]: 1 }"),
        ("{ \"\\0@iterator\": 2 }", "{ [k: string]: 1 }"),
        ("\"\\0\\0@a\"", "keyof { \"\\0@a\": 1 }"),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(expected, is_assignable("", source, target), "{source} | {target}");
    }
  }
}

/// Several keys of a mapped type can get the same name. The first one tells whether the property is optional.
#[test]
fn test_alias_keys_with_remapped_keys() {
  let declarations = "type M<T> = { [K in keyof T as \"d\"]: T[K] }; type O<T> = { [K in keyof T as \"d\"]: 1 }; type P<T> = { [K in keyof T as \"d\"]?: 1 }; type R<T> = { [K in keyof T as \"d\"]-?: T[K] }; type S<T> = { [K in keyof T as string]: T[K] }; type Q<T, K extends keyof T> = { [P in K]: T[P] }; interface B { a?: 1 } interface D extends B { b: 2 }";
  for (expected, pairs) in [
    (
      true,
      &[
        ("M<{ a: 1; b: 2 }>", "{ d: 1 | 2 }"),
        ("O<{ a: 1; b?: 2 }>", "{ d: 1 }"),
        ("O<{ a?: 1; b: 2 }>", "{ d?: 1 }"),
        ("R<{ a?: 1; b: 2 }>", "{ d: 1 | 2 }"),
        ("O<D>", "{ d: 1 }"),
        ("O<{ a: 1 } & { b?: 1 }>", "{ d: 1 }"),
        ("S<{ a: 1; b: 2 }>", "{ [k: string]: 1 | 2 }"),
        ("Q<{ a?: 1 }, \"a\">", "{ a?: 1 }"),
        ("{ [K in keyof string as \"d\"]: 1 }", "{ d: 1 }"),
        ("O<string>", "string"),
        ("{ [K in keyof boolean as \"d\"]: 1 }", "{ d: 1 }"),
        ("O<string | { a: 1 }>", "string | { d: 1 }"),
      ][..],
    ),
    (
      false,
      &[
        ("M<{ a: 1; b: 2 }>", "{ d: 2 }"),
        ("M<{ a: 1; b: 2 }>", "{ d: 1 }"),
        ("O<{ b?: 2; a: 1 }>", "{ d: 1 }"),
        ("P<{ a: 1 }>", "{ d: 1 }"),
        ("O<B>", "{ d: 1 }"),
        ("O<{ b?: 1 } & { a: 1 }>", "{ d: 1 }"),
        ("S<{ a: 1; b: 2 }>", "{ [k: string]: 1 }"),
        ("Q<{ a?: 1 }, \"a\">", "{ a: 1 | undefined }"),
        ("{ [K in keyof string]: 1 }", "string"),
        ("O<string>", "{ d: 1 }"),
        ("{ [K in keyof (() => 1)]: 1 }", "() => 1"),
        ("O<() => 1>", "{ d: 1 }"),
        ("{ [K in keyof null]: 1 }", "null"),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(
        expected,
        is_assignable(declarations, source, target),
        "{source} | {target}"
      );
    }
  }
}

/// TypeScript compares the arguments of the same generic alias before the members, but an alias without arguments has none.
#[test]
fn test_alias_keys_with_instances_of_aliases() {
  let declarations = "type A = Record<number, 1>; type B = Record<2, 1>; type G<K extends keyof any> = Record<K, 1>; type H<T> = { f: (x: T) => void }; interface I extends Record<number, 1> {} interface J extends A {} interface L extends Record<number, 1> { a: 1 } type O = { a: 1 }; interface E extends O {}";
  for (expected, pairs) in [
    (
      true,
      &[
        ("Omit<Record<number, 1>, \"a\">", "Omit<Record<2, 1>, \"a\">"),
        ("Omit<Record<2, 1>, \"a\">", "Omit<Record<number, 1>, \"a\">"),
        ("Record<number, 1>", "Record<2, 1>"),
        ("G<number>", "G<2>"),
        ("{ x: Record<number, 1> }", "{ x: Record<2, 1> }"),
        ("Partial<Record<number, 1>>", "Partial<Record<2, 1>>"),
        ("Readonly<Record<number, 1>>", "Readonly<Record<2, 1>>"),
        ("Pick<Record<string, 1>, string>", "Pick<Record<\"a\", 1>, \"a\">"),
        ("I", "Record<2, 1>"),
        ("E", "{ [k: string]: 1 }"),
        ("H<string>", "H<\"a\">"),
      ][..],
    ),
    (
      false,
      &[
        ("Omit<Record<number, 1>, \"a\">", "Omit<Record<2, 2>, \"a\">"),
        ("Omit<Record<number, 1>, \"a\">", "Omit<Record<2, 1>, \"b\">"),
        ("Omit<Record<number, 1>, \"a\">", "Omit<{ 2: 1 }, \"a\">"),
        ("A", "B"),
        ("A", "Record<2, 1>"),
        ("Omit<A, \"a\">", "Omit<B, \"a\">"),
        ("G<number>", "Record<2, 1>"),
        ("Required<Record<number, 1>>", "Required<Record<2, 1>>"),
        ("Record<number, 1> & { a: 1 }", "Record<2, 1>"),
        ("J", "Record<2, 1>"),
        ("L", "Record<2, 1>"),
        ("H<\"a\">", "H<string>"),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(
        expected,
        is_assignable(declarations, source, target),
        "{source} | {target}"
      );
    }
  }
}

/// Both the positive and negative decisions are static, so an own property at runtime cannot change the export.
#[test]
fn test_alias_keys_with_global_and_derived_objects() {
  for (decl, source, target, expected) in [
    (
      "",
      "'Date' | 'Array' | 'Promise' | 'Math' | 'Symbol' | 'undefined' | 'globalThis'",
      "keyof typeof globalThis",
      true,
    ),
    ("", "typeof globalThis", "{ Date: DateConstructor; Math: Math }", true),
    (
      "declare global { interface Date { field: 1 } }",
      "'field'",
      "keyof Date",
      true,
    ),
    (
      "declare global { var NewGlobal: number }",
      "'NewGlobal'",
      "keyof typeof globalThis",
      true,
    ),
    (
      "declare global { var NewGlobal: number }",
      "typeof globalThis.NewGlobal",
      "number",
      true,
    ),
    ("interface Date {field:1}", "'getTime'", "keyof Date", false),
    ("", "'field'", "keyof Date", false),
    ("", "typeof Reflect", "Record<string, unknown>", true),
    ("", "typeof globalThis", "Record<string, unknown>", true),
    ("", "typeof Reflect", "Record<string, number>", false),
    ("", "Date", "Record<string, unknown>", false),
    ("class X<T> { c!:T }", "typeof X", "new () => { a: number }", false),
    ("class X<T> { c!:T }", "typeof X", "{ prototype: { c: any } }", true),
    (
      "class A { constructor(a:number,b:string){} } const B=A.bind(null,1);",
      "typeof B",
      "new (b:string) => A",
      true,
    ),
    ("class D extends Date {}", "typeof D", "() => string", false),
    ("class D extends Date {}", "typeof D", "DateConstructor", false),
    ("class D extends Date {}", "typeof D", "NewableFunction", true),
    ("class D extends Date {}", "typeof D", "CallableFunction", false),
    ("class D extends Date {x=1}", "typeof D", "{prototype:{x:number}}", true),
    ("class D extends Array<number> {x=1}", "typeof D", "{prototype:D}", true),
    ("class D extends Array<number> {x=1}", "typeof D.prototype", "D", true),
    (
      "class A {constructor(x:string){}} class D extends A {}",
      "typeof D",
      "new (x:string) => D",
      true,
    ),
    (
      "class A {constructor(x:string){}} class D extends A {}",
      "typeof D",
      "new () => D",
      false,
    ),
    (
      "class A {constructor(x:string); constructor(x:number); constructor(x:any){}}",
      "typeof A",
      "new (x:number) => A",
      true,
    ),
    (
      "interface D extends PromiseFulfilledResult<string> {value:'x'}",
      "D",
      "PromiseFulfilledResult<'x'>",
      true,
    ),
    (
      "interface D extends IteratorYieldResult<string> {value:'x'}",
      "D",
      "IteratorYieldResult<'x'>",
      true,
    ),
    (
      "interface D extends ArrayLike<string> {readonly [n:number]:'x'}",
      "D",
      "ArrayLike<'x'>",
      true,
    ),
    ("", "() => void", "NewableFunction", false),
    ("", "new () => {}", "CallableFunction", false),
  ] {
    assert_eq!(
      is_assignable(decl, source, target),
      expected,
      "{decl} {source} | {target}"
    );
  }
}

/// Index signatures, rest tuples, mapped strings and primitive intersections keep their distinct types.
#[test]
fn test_alias_keys_with_indexed_and_mapped_types() {
  for (decl, source, target, expected) in [
    ("enum E {a}", "(typeof E)[never]", "number", false),
    ("", "number[][never]", "never", false),
    ("", "[string,number][never]", "string", false),
    ("", "string[never]", "never", false),
    ("", "Record<string,number>[never]", "never", false),
    ("", "{x:1}[never]", "never", true),
    ("", "Iterator<number>['next']", "(...args:unknown[])=>void", false),
    ("", "Iterator<number>['next']", "(...args:any[])=>void", true),
    (
      "",
      "Awaited<{then(...args:[] | [f:(v:number)=>void]):void}>",
      "number",
      false,
    ),
    ("", "Awaited<{then(...args:[f:(v:number)=>void]):void}>", "number", true),
    ("", "Uppercase<`a${number}`>", "Uppercase<`${string}${number}`>", true),
    ("", "Capitalize<`${number}a`>", "Capitalize<`${number}${string}`>", true),
    ("", "`a${number}`", "Uppercase<`${string}${number}`>", false),
    ("", "number & {}", "Record<string,any>", true),
    ("", "string & {}", "{[key:string]:any}", true),
    ("", "bigint & {}", "{[key:string]:any}", true),
    ("", "number & {}", "Record<string,unknown>", false),
    ("", "number & {}", "Record<number,any>", false),
    ("", "number & {}", "Record<symbol,any>", false),
    ("", "(number|string) & {}", "object", false),
    ("", "(number|null) & {}", "object", false),
    ("", "NonNullable<number & {}>", "object", false),
    ("", "NonNullable<number & {x:1}>", "object", true),
    ("", "string & {}", "object", true),
    ("", "bigint & {}", "object", true),
    ("", "number & NonNullable<unknown>", "object", true),
    ("", "string", "object", false),
    ("", "1 & {}", "object", false),
  ] {
    assert_eq!(
      is_assignable(decl, source, target),
      expected,
      "{decl} {source} | {target}"
    );
  }
  for op in ["Uppercase", "Lowercase", "Capitalize", "Uncapitalize"] {
    let ty = format!("{op}<string>");
    assert!(!is_assignable("", &ty, "`${any}`"));
    assert!(!is_assignable("", "`${any}`", &ty));
  }
}

/// The members of global objects and the types with names of the library have the types that TypeScript declares.
#[test]
fn test_alias_keys_with_library_types() {
  for (expected, pairs) in [
    (
      true,
      &[
        ("typeof Array.length", "number"),
        ("typeof Date.name", "string"),
        ("typeof Number.MAX_VALUE", "number"),
        ("typeof Array.prototype", "any[]"),
        ("typeof Date.now", "(...args: any[]) => any"),
        ("typeof Symbol", "typeof Symbol"),
        ("typeof Date", "DateConstructor"),
        ("ReturnType<typeof Symbol.for>", "symbol"),
        ("Partial<() => number>", "{}"),
        ("Readonly<{ (): 1; a: 1 }>", "{ a: 1 }"),
        ("Date", "object"),
        ("() => void", "Function"),
        ("string", "String"),
        ("Promise<1>", "Promise<number>"),
        ("1", "Object"),
        ("Awaited<Promise<Promise<1>>>", "1"),
        ("Awaited<{ then(f: (v: 1) => void): void }>", "1"),
        ("Parameters<(a: 1, b?: 2) => void>", "[1, 2?]"),
        ("Parameters<(a: 1, ...b: 2[]) => void>[\"length\"]", "number"),
        ("ConstructorParameters<new (a: 1) => {}>", "[1]"),
        ("Parameters<() => void>[\"length\"]", "0"),
        ("string extends Date ? 1 : 2", "2"),
      ][..],
    ),
    (
      false,
      &[
        ("typeof Array.length", "object"),
        ("typeof Math", "(...args: any[]) => any"),
        ("ReturnType<typeof Symbol.keyFor>", "string"),
        ("Readonly<() => number>", "(...args: any[]) => any"),
        ("Readonly<{ (): 1; a: 1 }>", "() => 1"),
        ("typeof Symbol.for", "typeof Symbol"),
        ("() => number", "typeof Date"),
        ("typeof Date.now", "typeof Math"),
        ("Date", "string"),
        ("string", "Date"),
        ("Date", "() => void"),
        ("Date", "Function"),
        ("number", "String"),
        ("Date", "any[]"),
        ("null", "Object"),
        ("Awaited<Promise<string> | 1>", "1"),
        ("Awaited<{ then: 1 }>", "1"),
        ("Readonly<Parameters<(a: 1) => void>>", "[1]"),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(expected, is_assignable("", source, target), "{source} | {target}");
    }
  }
}

/// TypeScript changes the first code unit, so a character outside of the basic plane stays.
#[test]
fn test_alias_keys_with_letter_case() {
  for (expected, pairs) in [
    (
      true,
      &[
        ("Capitalize<\"\u{10428}a\">", "\"\u{10428}a\""),
        ("Uncapitalize<\"\u{10400}a\">", "\"\u{10400}a\""),
        ("Uppercase<\"\u{10428}a\">", "\"\u{10400}A\""),
        ("Lowercase<\"\u{10400}A\">", "\"\u{10428}a\""),
        ("Capitalize<\"\u{df}a\">", "\"SSa\""),
        ("Capitalize<\"\u{1c6}a\">", "\"\u{1c4}a\""),
        ("Capitalize<\"\">", "\"\""),
        ("Uncapitalize<\"\u{c9}A\">", "\"\u{e9}A\""),
      ][..],
    ),
    (false, &[][..]),
  ] {
    for (source, target) in pairs {
      assert_eq!(expected, is_assignable("", source, target), "{source} | {target}");
    }
  }
}

/// The types of the ES2022 library have the members and the signatures that TypeScript declares for them.
#[test]
fn test_alias_keys_with_members_of_library_types() {
  let declarations =
    "interface P extends Promise<1> {} class E extends Error { a = 1 } declare function f<T>(a: T): T[];";
  for (expected, pairs) in [
    (
      true,
      &[
        ("Uint8Array", "Uint8Array<ArrayBufferLike>"),
        ("IteratorObject<1>", "IteratorObject<1, unknown>"),
        ("Iterable<1>", "Iterable<number>"),
        ("TypedPropertyDescriptor<1>", "TypedPropertyDescriptor<1>"),
        ("Promise<1>", "PromiseLike<number>"),
        ("WeakSet<{ a: 1 }>", "WeakSet<{}>"),
        ("WeakSet<{}>", "WeakSet<{ a: 1 }>"),
        ("Map<1, 2>", "Map<number, number>"),
        ("Map<1, 2>", "ReadonlyMap<1, 2>"),
        ("Set<1>", "ReadonlySet<number>"),
        ("Set<1>", "Iterable<1>"),
        ("string[]", "Iterable<string>"),
        ("string", "Iterable<string>"),
        ("string[]", "ArrayLike<string>"),
        ("number", "Number"),
        ("1", "{ toFixed(a?: number): string }"),
        ("P", "Promise<1>"),
        ("E", "Error"),
        ("RangeError", "Error"),
        ("Error", "RangeError"),
        ("AggregateError", "Error"),
        ("Error", "{ message: string }"),
        ("typeof Map", "Function"),
        ("() => 1", "Function"),
        ("typeof Promise", "new (...a: any[]) => any"),
        ("ClassDecorator", "(...a: any[]) => any"),
        ("Object", "ErrorOptions"),
        ("{}", "ErrorOptions"),
        (r#"Date["getTime"]"#, "() => number"),
        (r#"RegExp["exec"]"#, "(a: string) => string[] | null"),
        ("RegExpMatchArray", "string[]"),
        (r#"Partial<Error>["name"]"#, "string | undefined"),
        (r#"Pick<Error, "name">"#, "{ name: string }"),
        ("Error", r#"Pick<Error, "name">"#),
        ("ReturnType<typeof Array.from>", "any[]"),
        ("ReturnType<typeof Object.entries>", "[string, any][]"),
        ("ReturnType<typeof String.raw>", "string"),
        ("ReturnType<typeof f>", "unknown[]"),
        ("Parameters<typeof parseInt>", "[string, number?]"),
        ("InstanceType<typeof Date>", "Date"),
        ("{ a: { b: 1 } }", "{ a: { b: 1 } } & { a: { c?: 1 } }"),
      ][..],
    ),
    (
      false,
      &[
        ("Uint8Array", "Uint8Array<ArrayBuffer>"),
        ("DataView", "DataView<ArrayBuffer>"),
        ("IteratorObject<1>", "IteratorObject<1, number>"),
        ("TypedPropertyDescriptor<1>", "TypedPropertyDescriptor<number>"),
        ("Promise<1>", "Promise<2>"),
        ("PromiseLike<1>", "Promise<1>"),
        ("WeakSet<{ a: 1 }>", "WeakSet<{ b: 1 }>"),
        ("ReadonlyMap<1, 2>", "Map<1, 2>"),
        ("Number", "number"),
        ("1", "{ toFixed(): number }"),
        ("P", "Promise<2>"),
        ("Error", "E"),
        ("Error", "AggregateError"),
        ("Error", "{ message: number }"),
        ("typeof Math", "Function"),
        ("number[]", "Function"),
        ("Function", "() => 1"),
        ("typeof BigInt", "new (...a: any[]) => any"),
        ("ClassDecorator", "new (...a: any[]) => any"),
        ("object", "{ [k: string]: string }"),
        ("{ b: 1 }", "ErrorOptions"),
        (r#"Date["getTime"]"#, "() => string"),
        ("string[]", "RegExpMatchArray"),
        (r#"Partial<Error>["name"]"#, "string"),
        ("ReturnType<typeof f>", "string[]"),
        ("Parameters<typeof parseInt>", "[string]"),
        ("InstanceType<typeof Map>", "Map<1, 2>"),
        ("InstanceType<typeof RangeError>", "string"),
        ("{ then: 1 }", "PromiseLike<any>"),
        ("ArrayBuffer", "SharedArrayBuffer"),
        ("Int8Array", "Uint8Array"),
        ("{ a: { b: 1 } }", "{ a: { c?: 1 } }"),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(
        expected,
        is_assignable(declarations, source, target),
        "{source} | {target}"
      );
    }
  }
}

/// The keys of a type of the library, and the ones of the object for a primitive value.
#[test]
fn test_alias_keys_with_keys_of_library_types() {
  for (expected, pairs) in [
    (
      true,
      &[
        ("keyof Error", "string"),
        ("keyof PromiseLike<1>", r#""then""#),
        ("typeof Symbol.toStringTag", "keyof Promise<1>"),
        ("keyof number", "string"),
        (r#""toFixed""#, "keyof number"),
        ("number", "keyof string"),
        (
          "keyof (string | number)",
          r#""toString" | "valueOf" | "toLocaleString""#,
        ),
        ("keyof IteratorReturnResult<1>", r#""done" | "value""#),
        (r#""size""#, "keyof Map<1, 2>"),
        ("keyof typeof parseInt", "never"),
        (r#""prototype""#, "keyof typeof Date"),
        ("keyof null", "never"),
      ][..],
    ),
    (
      false,
      &[
        ("keyof Promise<1>", "string"),
        ("keyof number", r#""toFixed""#),
        ("keyof string", "string"),
        (r#""length""#, "keyof (string | number)"),
        ("keyof Uint8Array", "string"),
        ("keyof Map<1, 2>", "string"),
        (r#""add""#, "keyof ReadonlySet<1>"),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(expected, is_assignable("", source, target), "{source} | {target}");
    }
  }
}

/// TypeScript compares the arguments of a mapped type, also after a union or a primitive type took its place.
#[test]
fn test_alias_keys_with_mapped_any_and_unions() {
  let declarations = "type M<T> = { [K in keyof T]: T[K] }; type B<T> = M<T>; type N<T> = { [K in keyof T]: T[K] }; type R<T> = { [K in keyof T]-?: T[K] }; type U<T> = T | 1;";
  for (expected, pairs) in [
    (
      true,
      &[
        ("M<any>", "M<1 | 2>"),
        ("M<any>", "M<number | string>"),
        ("M<any>", "M<{ a: 1 } | 1>"),
        ("M<any>", "M<{ a: 1 }>"),
        ("M<any>", "B<1 | 2>"),
        ("B<any>", "M<{ a: 1 }>"),
        ("Partial<any>", "Partial<1 | 2>"),
        ("M<{ a: 1; b: 2 }>", "M<{ a: 1 } | { b: 2 }>"),
        ("U<1>", "U<2>"),
      ][..],
    ),
    (
      false,
      &[
        ("M<any>", "1 | 2"),
        ("M<any>", "{ a: 1 }"),
        ("M<any>", "N<1 | 2>"),
        ("B<any>", "N<{ a: 1 }>"),
        ("Partial<any>", "Readonly<1 | 2>"),
        ("M<1 | 2>", "M<any>"),
        ("U<2>", "U<1>"),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(
        expected,
        is_assignable(declarations, source, target),
        "{source} | {target}"
      );
    }
  }
}

/// The keys of a mapped type are the ones that it declares, and a new name `string` also has the numbers.
#[test]
fn test_alias_keys_with_domains_of_mapped_types() {
  let declarations =
    "type M<T> = { [K in keyof T]: T[K] }; type A<T> = { [K in keyof T as K]: T[K] }; interface I { [k: string]: 1 }";
  for (expected, pairs) in [
    (
      true,
      &[
        ("symbol", "keyof M<any>"),
        ("number", "keyof M<any>"),
        ("0", "keyof M<any>"),
        (r#""a""#, "keyof M<any>"),
        ("symbol", "keyof Partial<any>"),
        ("number", "keyof A<any>"),
        ("keyof M<unknown>", "never"),
        ("number", r#"keyof { [K in "a" as string]: 1 }"#),
        ("number", "keyof { [K in string as K]: 1 }"),
        ("number", "keyof A<I>"),
        ("number", "keyof M<I>"),
        ("symbol", r#"keyof { [K in "a" as string | symbol]: 1 }"#),
        ("{ a: 1 }", "M<any>"),
      ][..],
    ),
    (
      false,
      &[
        ("keyof M<any>", "string | number"),
        ("symbol", "keyof A<any>"),
        ("number", "keyof { [K in string]: 1 }"),
        ("number", r#"keyof { [K in "a" as string | symbol]: 1 }"#),
        ("number", r#"keyof { [K in "a" as `b${string}`]: 1 }"#),
        ("number", "keyof Record<string, 1>"),
        ("M<any>", "{ a: 1 }"),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(
        expected,
        is_assignable(declarations, source, target),
        "{source} | {target}"
      );
    }
  }
}

/// The elements after a rest element have no known position, but each of them stays required.
#[test]
fn test_alias_keys_with_mapped_tuples() {
  let declarations = "type M<T> = { [K in keyof T]: T[K] }; type K<T> = { [P in keyof T]: P }; type O<T> = { [P in keyof T]?: T[P] }; type R<T> = { [P in keyof T]-?: T[P] };";
  for (expected, pairs) in [
    (
      true,
      &[
        ("[2]", "M<[...1[], 2]>"),
        ("[1, 1, 2]", "M<[...1[], 2]>"),
        ("M<[...1[], 2]>", "[...1[], 2]"),
        ("M<[1, ...2[], 1]>", "[1, ...2[], 1]"),
        ("[1, ...2[], 1]", "M<[1, ...2[], 1]>"),
        ("K<[1, ...2[], 1]>", r#"["0", ...number[], number]"#),
        ("K<[1, 2]>", r#"["0", "1"]"#),
        ("O<[1, ...2[]]>", "[1?, ...(2 | undefined)[]]"),
        ("R<[1, ...(2 | undefined)[], 1]>", "[1, ...2[], 1]"),
        ("Readonly<[...1[], 2]>", "readonly [...1[], 2]"),
      ][..],
    ),
    (
      false,
      &[
        ("[1]", "M<[...1[], 2]>"),
        ("[1, 2, 2]", "M<[1, ...2[], 1]>"),
        ("K<[1, ...2[], 1]>", r#"["0", ...string[]]"#),
        ("O<[1, ...2[]]>", "[1, ...2[]]"),
        ("Readonly<[...1[], 2]>", "[...1[], 2]"),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(
        expected,
        is_assignable(declarations, source, target),
        "{source} | {target}"
      );
    }
  }
}

/// The generic types for the case of letters also describe strings that are not known.
#[test]
fn test_alias_keys_with_string_cases() {
  for (expected, pairs) in [
    (
      true,
      &[
        (r#""A""#, "Uppercase<string>"),
        (r#""1""#, "Uppercase<string>"),
        (r#""""#, "Uppercase<string>"),
        (r#""É""#, "Uppercase<string>"),
        (r#""Ab""#, "Capitalize<string>"),
        (r#""aB""#, "Uncapitalize<string>"),
        ("Uppercase<string>", "string"),
        ("Uppercase<`a${string}`>", "`A${Uppercase<string>}`"),
        (r#""AB""#, "Uppercase<`a${string}`>"),
        (r#""A""#, "Uppercase<Lowercase<string>>"),
        ("Capitalize<`${string}b`>", "`${Capitalize<string>}b`"),
        (r#""X-a""#, "`${Uppercase<string>}-${Lowercase<string>}`"),
        (r#""1E5""#, "Uppercase<`${number}`>"),
        (r#"Uppercase<string> & "a""#, "never"),
        (r#"Uppercase<string> & "A""#, r#""A""#),
        (r#"({ [s: Uppercase<string>]: 1 } & { [n: number]: 2 })["1"]"#, "never"),
        (r#"({ [s: Uppercase<string>]: 1 } & { [n: number]: 2 })["A"]"#, "1"),
        (r#"{ [s: Uppercase<string>]: 1; [k: string]: 1 | 2 }["A"]"#, "1"),
        ("{ a: 2 }", "{ [s: Uppercase<string>]: 1 }"),
        ("1", "Uppercase<any>"),
      ][..],
    ),
    (
      false,
      &[
        (r#""a""#, "Uppercase<string>"),
        (r#""é""#, "Uppercase<string>"),
        (r#""ß""#, "Uppercase<string>"),
        (r#""ab""#, "Capitalize<string>"),
        (r#""aB""#, "Lowercase<string>"),
        ("string", "Uppercase<string>"),
        ("Uppercase<string>", "Lowercase<string>"),
        (r#""Ab""#, "Uppercase<`a${string}`>"),
        (r#""x-a""#, "`${Uppercase<string>}-${Lowercase<string>}`"),
        (r#""1e5""#, "Uppercase<`${number}`>"),
        (r#"{ [s: Uppercase<string>]: 1; [k: string]: 1 | 2 }["a"]"#, "1"),
        ("{ A: 2 }", "{ [s: Uppercase<string>]: 1 }"),
        ("number", "Uppercase<any>"),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(expected, is_assignable("", source, target), "{source} | {target}");
    }
  }
}

/// A template that only has strings is a string.
#[test]
fn test_alias_keys_with_adjacent_placeholders() {
  for (expected, pairs) in [
    (
      true,
      &[
        ("string", "`${string}${string}`"),
        (r#""""#, "`${string}${string}`"),
        (r#""""#, "`${string}${string}${string}`"),
        ("string", "`${string}${string}${string}`"),
        (r#""a1""#, "`${string}${number}`"),
        (r#""a""#, "`${any}${string}`"),
      ][..],
    ),
    (
      false,
      &[
        ("string", "`${string}-${string}`"),
        (r#""""#, "`${string}${number}`"),
        (r#""1""#, "`${string}${number}`"),
        (r#""""#, "`${any}${string}`"),
        ("string", "`${any}${string}`"),
        ("{ a: 2 }", "{ [k: `${string}${string}`]: 1 }"),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(expected, is_assignable("", source, target), "{source} | {target}");
    }
  }
}

/// A template accepts the texts that JavaScript converts to a finite number, with its own rules for whitespace.
#[test]
fn test_alias_keys_with_numbers_in_templates() {
  for (expected, pairs) in [
    (
      true,
      &[
        (r#""\uFEFF12""#, "`${number}`"),
        (r#""12\u2029""#, "`${number}`"),
        (r#"" 12 ""#, "`${number}`"),
        (r#"" ""#, "`${number}`"),
        (r#""0x1F""#, "`${number}`"),
        (r#""-0e1""#, "`${number}`"),
        (r#"{ "\u0085": 1 }"#, "{ [k: `${number}`]: 2 }"),
        (r#""\u20281""#, "`${bigint}`"),
      ][..],
    ),
    (
      false,
      &[
        (r#""\u0085""#, "`${number}`"),
        (r#""\u008512""#, "`${number}`"),
        (r#""\u200B1""#, "`${number}`"),
        (r#""""#, "`${number}`"),
        (r#""1 2""#, "`${number}`"),
        (r#""-0x1""#, "`${number}`"),
        (r#""Infinity""#, "`${number}`"),
        (r#"{ "\uFEFF12": 1 }"#, "{ [k: `${number}`]: 2 }"),
        (r#"" 1""#, "`${bigint}`"),
      ][..],
    ),
  ] {
    for (source, target) in pairs {
      assert_eq!(expected, is_assignable("", source, target), "{source} | {target}");
    }
  }
}

/// The place of a value and the constraint of a type parameter tell which literal types stay.
#[test]
fn test_alias_keys_of_contextual_arguments() {
  for (declarations, ty, expected) in [
    // A type parameter keeps the literal types that its constraint names, wherever it is in the type of the parameter.
    (
      r#"declare function first<K extends string>(p: K | K[]): K; const r = first(["a", "b"])"#,
      "typeof r",
      r#""a" | "b""#,
    ),
    (
      r#"declare function first<K extends string>(p: { name: K | readonly K[] }): K; const r = first({ name: ["a"] })"#,
      "typeof r",
      r#""a""#,
    ),
    (
      r#"declare function one<T extends string | number>(p: T[]): T; const r = one(["a", 1])"#,
      "typeof r",
      r#""a" | 1"#,
    ),
    (
      r#"declare function one<T extends PropertyKey>(p: { v: T }): T; const r = one({ v: "a" })"#,
      "typeof r",
      r#""a""#,
    ),
    (
      "declare function one<T extends string | boolean>(p: T): { v: T }; const r = one(true)",
      "typeof r",
      "{ v: true }",
    ),
    (
      r#"declare function one<T extends string>(p: T): T; let s = ""; const r = one(`a${s}`)"#,
      "typeof r",
      "`a${string}`",
    ),
    (
      r#"declare function one<T extends string>(p: T[]): T; const r = one([...["a"]])"#,
      "typeof r",
      "string",
    ),
    (
      r#"declare function pick<T, K extends keyof T>(o: T, k: K): T[K]; const r = pick({ a: 1, b: "" }, "b")"#,
      "typeof r",
      "string",
    ),
    (
      r#"declare function pick<T, K extends keyof T>(o: T, ...k: K[]): Pick<T, K>; const r = pick({ a: 1, b: "" }, "b")"#,
      "typeof r",
      "{ b: string }",
    ),
    (
      "declare function record<K extends string, V>(o: Record<K, V>): [K, V]; const r = record({ a: 1, b: 2 })",
      "typeof r",
      r#"["a" | "b", number]"#,
    ),
    (
      r#"declare function f<T>(p: T & {}): { v: T }; const r = f("a")"#,
      "typeof r",
      r#"{ v: "a" }"#,
    ),
    // A spread type parameter asks for a tuple.
    (
      r#"declare function tuple<T extends any[]>(p: [...T]): T; const r = tuple(["a", 1])"#,
      "typeof r",
      "[string, number]",
    ),
    (
      r#"declare function tuple<T extends string[]>(p: [...T]): T; const r = tuple(["a", "b"])"#,
      "typeof r",
      r#"["a", "b"]"#,
    ),
    (
      r#"declare function tuple<T extends readonly unknown[]>(p: readonly [...T]): T; const r = tuple([[1], "a"])"#,
      "typeof r",
      "[number[], string]",
    ),
    // A result that does not belong to the constraint becomes the constraint.
    (
      "declare function one<T extends object>(p: T | T[]): T; declare const s: any; const r = one(null!)",
      "[typeof r]",
      "[never]",
    ),
    (
      r#"declare function one<T extends "a">(p: T | null): T; const r = one(null)"#,
      "typeof r",
      r#""a""#,
    ),
    (
      "declare function one<T extends { v: string }>(p: T | null): T; const r = one(null)",
      "typeof r",
      "{ v: string }",
    ),
    // Several literal results of a function stay, and a single one depends on the place of the function.
    (
      r#"declare const b: boolean; declare function run<T>(f: () => T): T; const r = run(() => b ? "a" : "b")"#,
      "typeof r",
      r#""a" | "b""#,
    ),
    (
      r#"declare const b: boolean; declare function run<T>(f: () => T): T; const r = run(() => { if (b) return "a"; return 1 })"#,
      "typeof r",
      r#""a" | 1"#,
    ),
    (
      r#"declare function run<T>(f: () => T): T; const r = run(() => "a")"#,
      "typeof r",
      "string",
    ),
    (
      r#"declare function run<T extends string>(f: () => T[]): T; const r = run(() => ["a"])"#,
      "typeof r",
      r#""a""#,
    ),
    (
      r#"declare function run<T extends string>(f: () => { v: T }): T; const r = run(() => ({ v: "a" }))"#,
      "typeof r",
      r#""a""#,
    ),
    (
      r#"declare function run<T extends string>(f: () => Promise<T>): T; const r = run(async () => "a")"#,
      "typeof r",
      r#""a""#,
    ),
    (
      r#"declare const b: boolean; function f() { return b ? "a" : "b" } let r = f()"#,
      "typeof r",
      "string",
    ),
    (
      r#"const o = { key: () => "a" } satisfies { key(): "a" | "b" }"#,
      "ReturnType<typeof o.key>",
      r#""a""#,
    ),
    (
      r#"const o = { load: async () => "a" } satisfies { load(): Promise<"a" | "b"> }"#,
      "typeof o.load",
      r#"() => Promise<"a">"#,
    ),
    (
      r#"const f = (() => ["a", 1]) satisfies () => [string, number]"#,
      "ReturnType<typeof f>",
      "[string, number]",
    ),
    (
      r#"const f = (() => () => "a") satisfies () => () => "a" | "b""#,
      "ReturnType<ReturnType<typeof f>>",
      r#""a""#,
    ),
    (
      r#"const f = (function* () { yield "a" }) satisfies () => Generator<"a" | "b">"#,
      "typeof f extends () => Generator<infer Y> ? Y : 0",
      r#""a""#,
    ),
    // A function that decides about a type parameter itself keeps a literal, too.
    (
      r#"declare function memo<T>(f: T): T; const r = memo(() => "a")"#,
      "typeof r",
      r#"() => "a""#,
    ),
    (
      r#"declare function define<T>(o: T): T; const r = define({ name() { return "a" }, f: () => 1 })"#,
      "typeof r",
      r#"{ name(): "a", f: () => 1 }"#,
    ),
    (
      r#"declare function memo<T extends (...a: any) => string>(f: T): T; const r = memo(() => "a")"#,
      "typeof r",
      "() => string",
    ),
    (
      r#"declare function state<T>(v: T | (() => T)): T; const r = state(() => "a")"#,
      "typeof r",
      "string",
    ),
    // The place of the result takes part in the inference.
    (
      r#"const o = { v: new Set(["a"]) } satisfies { v: Set<"a" | "b"> }"#,
      "typeof o.v",
      r#"Set<"a">"#,
    ),
    (
      r#"const o = { v: new Map([["k", "a"]]) } satisfies { v: Map<string, "a" | "b"> }"#,
      "typeof o.v",
      r#"Map<string, "a">"#,
    ),
    (
      r#"const o = { v: Promise.resolve("a") } satisfies { v: Promise<"a" | "b"> }"#,
      "typeof o.v",
      r#"Promise<"a">"#,
    ),
    (
      r#"declare function box<T>(v: T): { v: T }; const o = { b: box("a") } satisfies { b: { v: "a" | "b" } }"#,
      "typeof o.b",
      r#"{ v: "a" }"#,
    ),
    (
      r#"class Box<T> { constructor(public v: T) {} } const o = { b: new Box("a") } satisfies { b: Box<"a" | "b"> }"#,
      "typeof o.b.v",
      r#""a""#,
    ),
    (
      r#"declare const p: "a"[] | null; const r = p || ["a"]"#,
      "typeof r",
      r#""a"[]"#,
    ),
    // Overloads can be generic, too.
    (
      r#"declare function o(a: 1): "x"; declare function o<T extends string>(a: T): T; const r = o("a")"#,
      "typeof r",
      r#""a""#,
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// Each call of a generic function without a written result has a type of its own.
#[test]
fn test_alias_keys_of_inferred_results() {
  for (declarations, ty, expected) in [
    // Without a written result, each call puts its arguments into the type of the body.
    (
      r#"function f<K extends string>(k: K) { return `on${k}` as const } const r = f("Click")"#,
      "typeof r",
      r#""onClick""#,
    ),
    (
      r#"const f = <A extends string, B extends string>(a: A, b: B) => `${a}/${b}` as const; const r = f("a", "b")"#,
      "typeof r",
      r#""a/b""#,
    ),
    (
      r#"function f<K extends string>(k: K) { return `${k}Id` as `${K}Id` } const r = f("user")"#,
      "typeof r",
      r#""userId""#,
    ),
    (
      "function f<T>(v: T) { return { v } } const r = f(1)",
      "typeof r",
      "{ v: number }",
    ),
    (
      r#"function f<K extends string>(key: K) { return { key } } const r = f<"E">("E")"#,
      "typeof r",
      r#"{ key: "E" }"#,
    ),
    (
      r#"function f<T>(v: T) { return [v, { v }] as const } const r = f("a" as "a")"#,
      "typeof r",
      r#"readonly ["a", { readonly v: "a" }]"#,
    ),
    (
      "function f<T>(v: T) { return () => v } const r = f(1 as 1)",
      "typeof r",
      "() => 1",
    ),
    (
      r#"function f<T extends unknown[]>(...v: T) { return v } const r = f(1, "a")"#,
      "typeof r",
      "[number, string]",
    ),
    (
      r#"function f<T extends unknown[]>(v: T) { return [0, ...v] as [0, ...T] } const r = f(["a"] as ["a"])"#,
      "typeof r",
      r#"[0, "a"]"#,
    ),
    (
      r#"async function f<T>(v: T) { return v } const r = f("a")"#,
      "typeof r",
      "Promise<string>",
    ),
    (
      "function f<T>(v: T) { return new Set([v]) } const r = f(1)",
      "typeof r",
      "Set<number>",
    ),
    (
      r#"class Box<T> { constructor(public v: T) {} } function f<T>(v: T) { return new Box(v) } const r = f("a" as "a")"#,
      "typeof r",
      r#"Box<"a">"#,
    ),
    (
      r#"type Pair<A, B> = { l: A, r: B }; function f<T>(v: T) { return { l: v, r: 1 } as Pair<T, 1> } const r = f("a" as "a")"#,
      "typeof r",
      r#"Pair<"a", 1>"#,
    ),
    (
      r#"interface Pair<A, B> { l: A, r: B } function f<T>(v: T) { return { l: v, r: 1 } as Pair<T, 1> } const r = f("a" as "a")"#,
      "typeof r",
      r#"Pair<"a", 1>"#,
    ),
    // `T & {}` has all values of the argument except null and undefined.
    (
      r#"function f<T>(v: T) { return v! } const r = f("a" as "a" | null | undefined)"#,
      "typeof r",
      r#""a""#,
    ),
    (
      r#"function f<T>(v: T) { return v as NonNullable<T> } const r = f("a" as "a" | undefined)"#,
      "typeof r",
      r#""a""#,
    ),
    (
      r#"function f<T>(v: T) { if (v) return v; throw 1 } const r = f("a" as "a" | null)"#,
      "typeof r",
      r#""a""#,
    ),
    (
      r#"function f<T>(v: T) { if (v === undefined) throw 1; return v } const r = f("a" as "a" | null | undefined)"#,
      "typeof r",
      r#""a" | null"#,
    ),
    (
      r#"function f<T>(v: T, d: T) { return v ?? d } const r = f("a" as "a" | null, null)"#,
      "typeof r",
      r#""a" | null"#,
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// `infer` finds types in the members that not all code can use, and only in the text of real numbers.
#[test]
fn test_alias_keys_with_hidden_members() {
  for (declarations, ty, expected) in [
    // `infer` also looks at private and protected members, and at names such as `#a` of the same class.
    (
      r#"class R<T> { constructor(private v: T) {} } class U extends R<"a"> {} type V<X> = X extends R<infer I> ? I : 0"#,
      "V<U>",
      r#""a""#,
    ),
    (
      "class R<T> { protected v?: T; size = 1 } class U extends R<{ id: 1 }> {} declare function f<T>(r: R<T>): T; const r = f(new U())",
      "typeof r",
      "{ id: 1 }",
    ),
    (
      r#"class R<T> { #v!: T } class U extends R<"a"> {} type V<X> = X extends R<infer I> ? I : 0"#,
      "V<U>",
      r#""a""#,
    ),
    // `Infinity` is no number in a template.
    (
      r#"type N<S> = S extends `${infer N extends number}` ? N : "none""#,
      r#"[N<"Infinity">, N<"-Infinity">, N<"NaN">, N<"1e999">, N<"-1.5">]"#,
      r#"["none", "none", "none", "none", -1.5]"#,
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// Conditions leave the same types as in TypeScript.
#[test]
fn test_alias_keys_with_tested_types() {
  for (declarations, ty, expected) in [
    // `typeof` decides about each member of a union.
    (
      r#"function f(v: "a" | { p: 1 }) { return typeof v === "object" ? 0 as const : v }"#,
      "ReturnType<typeof f>",
      r#"0 | "a""#,
    ),
    (
      r#"function f(v: "a" | string[]) { switch (typeof v) { case "object": return 0 as const; default: return v } }"#,
      "ReturnType<typeof f>",
      r#"0 | "a""#,
    ),
    (
      r#"function f(v: object | string | null) { if (typeof v !== "object") return v; throw 1 }"#,
      "ReturnType<typeof f>",
      "string",
    ),
    (
      r#"function f(v: object) { if (typeof v === "function") return v; throw 1 }"#,
      "ReturnType<typeof f>",
      "Function",
    ),
    (
      r#"function f(v: {}) { if (typeof v === "function") return v; throw 1 }"#,
      "ReturnType<typeof f>",
      "Function",
    ),
    (
      r#"function f(v: any) { if (typeof v === "object") return v; throw 1 }"#,
      "0 extends 1 & ReturnType<typeof f> ? 1 : 0",
      "1",
    ),
    (
      r#"function f(v: Date | number) { return typeof v === "number" ? v : v.getTime() }"#,
      "ReturnType<typeof f>",
      "number",
    ),
    (
      r#"function f(v: "a" | Date) { return typeof v === "string" ? v : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""a" | 0"#,
    ),
    // The guards of the library count like the ones of the program.
    (
      "function f(v: string | string[]) { return Array.isArray(v) ? v : [v] }",
      "ReturnType<typeof f>",
      "string[]",
    ),
    (
      "function f(v: string | readonly string[]) { return Array.isArray(v) ? v : 0 as const }",
      "0 extends 1 & Exclude<ReturnType<typeof f>, 0>[0] ? 1 : 0",
      "1",
    ),
    (r#"const r = ["a", ["b"]].filter(Array.isArray)"#, "typeof r", "any[][]"),
    // A guard keeps `any` if it fails, and both types if they are unrelated.
    (
      "declare function is(v: unknown): v is string; function f(v: any) { if (is(v)) throw 1; return v }",
      "0 extends 1 & ReturnType<typeof f> ? 1 : 0",
      "1",
    ),
    (
      r#"interface D { b: 1 } interface C { m: "a" } declare function is(v: object): v is C; function f(v: D) { if (is(v)) return v; throw 1 }"#,
      "ReturnType<typeof f>",
      "D & C",
    ),
    (
      r#"declare function is(v: unknown): v is "a"; function f(v: 1 | "b") { if (is(v)) return v; return 0 as const }"#,
      "ReturnType<typeof f>",
      "0",
    ),
    (
      r#"class N { is(): this is L { return true } } class L extends N { k = "a" as const } function f(n: N) { if (n.is()) return n.k; return 0 as const }"#,
      "ReturnType<typeof f>",
      r#""a" | 0"#,
    ),
    (
      r#"interface B { v?: "a"; has(): this is { v: "a" } } function f(b: B) { return b.has() ? b.v : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""a" | 0"#,
    ),
    // Objects of the library are no primitive values.
    (
      r#"type R = { error: null, data: "a" } | { error: Error, data: null }; function f(r: R) { if (r.error) throw 1; return r.data }"#,
      "ReturnType<typeof f>",
      r#""a""#,
    ),
    (
      r#"function f(v: "a" | Date) { return v === "a" ? v : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""a" | 0"#,
    ),
    (
      "declare const o: { a: 1 }; function f(v: { a: 1 } | { a: 2 } | Date) { if (v === o) return v; throw 1 }",
      "ReturnType<typeof f>",
      "{ a: 1 }",
    ),
    // `==` only converts numbers, strings and booleans.
    (
      r#"function f(v: "a" | string[] | (() => void)) { return v == "a" ? v : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""a" | 0"#,
    ),
    // Only a property with a literal type tells the members of a union apart.
    (
      r#"type R = { size: string, v: "a" } | { size?: number, v: "b" }; function f(r: R) { if (r.size === undefined) return r.v; throw 1 }"#,
      "ReturnType<typeof f>",
      r#""a" | "b""#,
    ),
    (
      r#"type R = { size: "s", v: "a" } | { size?: undefined, v: "b" }; function f(r: R) { if (r.size === undefined) return r.v; throw 1 }"#,
      "ReturnType<typeof f>",
      r#""b""#,
    ),
    // The constructor, the class and the names of an object also tell its type.
    (
      r#"class A { k = "a" as const } class B { k = "b" as const } function f(v: A | B) { return v instanceof A ? v.k : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""a" | 0"#,
    ),
    (
      r#"class A { k = "a" as const } class B extends A { b = 1 } function f(v: A | string) { if (v instanceof B) return v.b; return v }"#,
      "ReturnType<typeof f>",
      "number | A | string",
    ),
    (
      "function f(v: unknown) { return v instanceof Error ? v.message : String(v) }",
      "ReturnType<typeof f>",
      "string",
    ),
    (
      r#"class A { static [Symbol.hasInstance](v: unknown): v is { x: "a" } { return true } } function f(v: { x: "a" } | { y: 1 }) { return v instanceof A ? v.x : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""a" | 0"#,
    ),
    (
      r#"class A { k = "a" as const } class B { k = "b" as const; b = 1 } function f(v: A | B) { return v.constructor === A ? v.k : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""a" | 0"#,
    ),
    (
      r#"function f(v: "a" | Date) { return v.constructor === String ? v : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""a" | 0"#,
    ),
    (
      r#"function f(v: { a: 1 }) { return "b" in v ? v.b : 0 as const }"#,
      "unknown extends ReturnType<typeof f> ? 1 : 0",
      "1",
    ),
    (
      r#"const s = Symbol(); type A = { k: "a" }; type B = { k: "b", [s]: 1 }; function f(v: A | B) { return s in v ? v.k : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""b" | 0"#,
    ),
    (
      r#"class C { #a = 1; k = "a" as const; static f(v: C | "b") { return typeof v === "object" && #a in v ? v.k : 0 as const } }"#,
      "ReturnType<typeof C.f>",
      r#""a" | 0"#,
    ),
    // `unknown` stands for `{}`, null and undefined.
    (
      "function f(v: unknown) { if (v) return v; throw 1 }",
      "ReturnType<typeof f>",
      "{}",
    ),
    (
      r#"function f(v: unknown) { return v ?? "a" }"#,
      "ReturnType<typeof f>",
      "{}",
    ),
    (
      "function f(v: unknown) { if (v !== null) return v; throw 1 }",
      "ReturnType<typeof f>",
      "{} | undefined",
    ),
    // A template is truthy, and `{}` can be falsy.
    (
      "function f(v: `a${string}` | null) { if (!v) return v; throw 1 }",
      "ReturnType<typeof f>",
      "null",
    ),
    (
      "function f(v: {}) { if (!v) return v; throw 1 }",
      "ReturnType<typeof f>",
      "{}",
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
  // Everything can be compared to null, so this tells nothing about a type that is not known. Nothing is left here.
  let js = export(
    r#"declare function is(v: unknown): v is { k: "p" }; function f(a: Map<1, 2> | Set<"x">) { if (is(a) && a == null) return a; throw 1 }
      declare const k: [ReturnType<typeof f>] extends [never] ? "z" : "x"; class F { static [k]() {} }"#,
    "x",
  );
  assert!(js.contains("_own") || !js.contains("module.exports"), "{js}");
}

/// The code in a handler can run after each assignment of the block, and the code after `finally` only after some paths.
#[test]
fn test_alias_keys_in_nested_try_statements() {
  for (body, expected) in [
    // A later assignment can fail after the one in the inner block.
    (
      r#"let x: "E" | "F" = "E"; try { try { x = "F" } catch {} m = 1 } catch { return x } throw 1"#,
      r#""E" | "F""#,
    ),
    (
      r#"let x: "E" | "F" = "E"; try { try { m() } catch { x = "F" } m = 1 } catch { return x } throw 1"#,
      r#""E" | "F""#,
    ),
    (
      r#"let x: "E" | "F" = "E"; try { try { try { x = "F" } catch {} } finally {} m = 1 } catch { return x } throw 1"#,
      r#""E" | "F""#,
    ),
    // Nothing can fail after the inner statement.
    (
      r#"let x: "E" | "F" = "E"; try { try { x = "F" } catch {} } catch { return x } throw 1"#,
      r#""E""#,
    ),
    // The next round of the loop can fail.
    (
      r#"let x: "E" | "F" | "G" = "E"; try { for (const a of [1, 2]) { m = 1; try { x = "F" } catch { x = "G" } } } catch { return x } throw 1"#,
      r#""E" | "F" | "G""#,
    ),
    (
      r#"let x: "E" | "F" | "G" = "E"; try { m = 1 } catch { try { x = "F" } catch { x = "G" } m = 2; throw 1 } finally { if (m) return x } throw 1"#,
      r#""E" | "F" | "G""#,
    ),
    (
      r#"const l = []; try { try { l.push("") } catch {} m = 1 } catch { return l } throw 1"#,
      r#"string[]"#,
    ),
    // The result after `finally` does not depend on the one in the handler.
    (
      r#"let x: "D" | "E" | "F" | "G" = "D"; try { try { x = "E" } finally { while (m()) { if (m) x = "F" } } } catch { return 1 as const } return x"#,
      r#"1 | "E" | "F""#,
    ),
  ] {
    let declarations = format!("declare let m: any; function f() {{ {body} }}");
    assert_type(&declarations, "ReturnType<typeof f>", expected);
  }
  // The handler and the code after the statement both ask for the type after the loop. The answer of TypeScript depends on
  // the order of the two questions, and this one is right for each path.
  let code = r#"declare let m: any; function f() { let x: "D" | "E" | "F" = "D";
    try { try { x = "E" } finally { while (m()) { if (m) x = "F" } } } catch { return [x, 1] as const } return [2, x] as const }"#;
  assert!(is_assignable(code, r#"["D", 1]"#, "ReturnType<typeof f>"));
  assert!(!is_assignable(code, r#"[2, "D"]"#, "ReturnType<typeof f>"));
}

/// Conditions, assignments and calls that assert something also tell about destructured variables, `this`, members with a
/// variable key, and members with a private name.
#[test]
fn test_alias_keys_with_tested_places() {
  for (declarations, ty, expected) in [
    // The variables of a pattern belong together.
    (
      r#"type U = { t: "e", k: "E" } | { t: "f", k: "F" }; function f({ t, k }: U) { return t === "e" ? k : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""E" | 0"#,
    ),
    (
      r#"type U = { t: "e", k: "E" } | { t: "f", k: "F" }; function f(u: U) { const { t, k } = u; switch (t) { case "e": return k; default: return 0 as const } }"#,
      "ReturnType<typeof f>",
      r#""E" | 0"#,
    ),
    (
      r#"type A = ["a", 1] | ["b", string]; function f(...[n, v]: A) { return n === "a" ? v : 0 as const }"#,
      "ReturnType<typeof f>",
      "1 | 0",
    ),
    (
      r#"type U = { t: "e", k: "E" } | { t: "f", k: "F" }; function f({ v: { t, k: q } }: { v: U }) { if (t !== "e") throw 1; return q }"#,
      "ReturnType<typeof f>",
      r#""E""#,
    ),
    (
      r#"type U = { t: "e", k: "E" } | { t: "f", k: "F" }; function f({ t, k }: U) { t = "e" as "e" | "f"; return t === "e" ? k : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""E" | "F" | 0"#,
    ),
    (
      r#"type U = { t: "e", k: "E" } | { t: "f", k?: "F" }; function f({ t, k = "F" }: U) { return t === "e" ? k : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""E" | "F" | 0"#,
    ),
    (
      r#"declare function on<R>(f: (...a: ["a", 1] | ["b", string]) => R): R; const r = on((n, v) => n === "a" ? v : 0 as const)"#,
      "typeof r",
      "1 | 0",
    ),
    (
      r#"declare function ok(v: unknown): asserts v is "e"; type U = { t: "e", k: "E" } | { t: "f", k: "F" }; function f({ t, k }: U) { ok(t); return k }"#,
      "ReturnType<typeof f>",
      r#""E""#,
    ),
    // A discriminant after `?.` also tells the member of the union.
    (
      r#"type U = { t: "e", k: "E" } | { t: "f", k: "F" }; function f(u?: U) { return u?.t === "e" ? u.k : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""E" | 0"#,
    ),
    (
      r#"type U = { t: "e", k: "E" } | { t: "f", k: "F" }; function f(u: U | null) { if (u?.t !== "e") return 0 as const; return u.k }"#,
      "ReturnType<typeof f>",
      r#""E" | 0"#,
    ),
    (
      r#"type U = { t: "e", k: "E" } | { t: "f", k: "F" }; function f(u?: U) { switch (u?.t) { case "e": return u.k; default: return 0 as const } }"#,
      "ReturnType<typeof f>",
      r#""E" | 0"#,
    ),
    // Nothing is left after the last member.
    (
      r#"type U = { t: "e", v: 1 } | { t: "f", v: 2 }; function f(u: U) { if (u.t === "e") return u.v; if (u.t === "f") return u.v; return u }"#,
      "ReturnType<typeof f>",
      "1 | 2",
    ),
    (
      r#"type U = { t: "e", v: 1 } | { t: "f", v: 2 }; declare const l: U[]; const r = l.filter(u => u.t === "e")"#,
      "typeof r",
      r#"{ t: "e", v: 1 }[]"#,
    ),
    // Methods can end a path or assert something, also of `this`.
    (
      r#"interface H { exit(): never } function f(h: H, v: "a" | null) { if (!v) h.exit(); return v }"#,
      "ReturnType<typeof f>",
      r#""a""#,
    ),
    (
      r#"interface H { exit(): never } declare const o: { h: H }; function f(v: "a" | null) { if (!v) o.h.exit(); return v }"#,
      "ReturnType<typeof f>",
      r#""a""#,
    ),
    (
      r#"class A { ok(v: unknown): asserts v { if (!v) throw v } } function f(a: A, v: "a" | null) { a.ok(v); return v }"#,
      "ReturnType<typeof f>",
      r#""a""#,
    ),
    (
      r#"class P { fail(): never { throw 0 } f(v: "a" | null) { if (v === null) this.fail(); return v } }"#,
      r#"ReturnType<P["f"]>"#,
      r#""a""#,
    ),
    (
      r#"class P { fail(): never { throw 0 } } class Q extends P { f(v: "a" | null) { if (v === null) super.fail(); return v } }"#,
      r#"ReturnType<Q["f"]>"#,
      r#""a""#,
    ),
    (
      r#"class P { #fail(): never { throw 0 } f(v: "a" | null) { if (v === null) this.#fail(); return v } }"#,
      r#"ReturnType<P["f"]>"#,
      r#""a""#,
    ),
    (
      r#"class B { v?: "a"; ok(): asserts this is { v: "a" } {} } function f(b: B) { b.ok(); return b.v }"#,
      "ReturnType<typeof f>",
      r#""a""#,
    ),
    (
      r#"class P { fail = (): never => { throw 0 }; f(v: "a" | null) { if (v === null) this.fail(); return v } }"#,
      r#"ReturnType<P["f"]>"#,
      r#""a" | null"#,
    ),
    (
      r#"type Fail = never; declare function fail(): Fail; function f(v: "a" | null) { if (!v) fail(); return v }"#,
      "ReturnType<typeof f>",
      r#""a""#,
    ),
    (
      r#"interface H { exit(): never } function f(h: H, v: "a" | null) { let r: "a" | "b" = "b"; if (!v) { h.exit(); r = "a" } return r }"#,
      "ReturnType<typeof f>",
      r#""b""#,
    ),
    // The value of a variable that does not change is a key like a name.
    (
      r#"function f(m: Record<string, "a" | undefined>, i: string) { return m[i] ? m[i] : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""a" | 0"#,
    ),
    (
      r#"function f(m: Record<string, "a" | undefined>, i: string) { if (!m[i]) m[i] = "a"; return m[i] }"#,
      "ReturnType<typeof f>",
      r#""a""#,
    ),
    (
      r#"function f(l: readonly ("a" | null)[], i: number) { return l[i] !== null ? l[i] : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""a" | 0"#,
    ),
    (
      r#"function f(m: Record<string, "a" | undefined>, i: string) { if (m[i]) { i = ""; return m[i] } throw 1 }"#,
      "ReturnType<typeof f>",
      r#""a" | undefined"#,
    ),
    // `this` and its members are places, too, also with private names.
    (
      r#"class C { k: "a" | "b" = "a"; f() { return this.k === "a" ? this.k : 0 as const } }"#,
      r#"ReturnType<C["f"]>"#,
      r#""a" | 0"#,
    ),
    (
      r#"class C { #k?: "a"; f() { this.#k ??= "a"; return this.#k } }"#,
      r#"ReturnType<C["f"]>"#,
      r#""a""#,
    ),
    (
      r#"class C { k: "a" | null = null; f() { if (this.k === null) this.k = "a"; return this.k } }"#,
      r#"ReturnType<C["f"]>"#,
      r#""a""#,
    ),
    (
      r#"class C { k: "a" | null = null; f() { return [1].map(() => this.k)[0] } }"#,
      r#"ReturnType<C["f"]>"#,
      r#""a" | null"#,
    ),
    (
      r#"class C { static k: "a" | null = null; static f() { return this.k ? this.k : 0 as const } }"#,
      "ReturnType<typeof C.f>",
      r#""a" | 0"#,
    ),
    (
      r#"const o = { k: "a" as "a" | "b", f() { return this.k === "a" ? this.k : 0 as const } }"#,
      "ReturnType<typeof o.f>",
      r#""a" | 0"#,
    ),
    // TypeScript trusts `!` if the code only has null there.
    ("let v: string | null = null; const r = v!", "typeof r", "string"),
    // A constant can stand for a condition about a member that nothing changes.
    (
      r#"type U = { readonly k: "a" | null }; function f(u: U) { const has = u.k !== null; return has ? u.k : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""a" | 0"#,
    ),
    (
      r#"type U = { k: "a" | null }; function f(u: U) { const has = u.k !== null; return has ? u.k : 0 as const }"#,
      "ReturnType<typeof f>",
      r#""a" | null | 0"#,
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// Operators with a result that TypeScript knows.
#[test]
fn test_alias_keys_of_operators() {
  for (declarations, ty, expected) in [
    ("const r = !1", "typeof r", "false"),
    ("const r = !0", "typeof r", "true"),
    (r#"const r = !!"a""#, "typeof r", "true"),
    ("const r = !{}", "typeof r", "boolean"),
    ("const r = !{ a: 1 }", "typeof r", "false"),
    ("declare const n: number; const r = !n", "typeof r", "boolean"),
    (
      "const o = { on: !0, off: !1 } as const",
      "typeof o",
      "{ readonly on: true, readonly off: false }",
    ),
    (
      "const r = typeof 1",
      "typeof r",
      r#""string" | "number" | "bigint" | "boolean" | "symbol" | "undefined" | "object" | "function""#,
    ),
    ("let r = typeof 1", "string extends typeof r ? 1 : 0", "0"),
    ("const r = -1n", "typeof r", "-1n"),
    ("const r = -0n", "typeof r", "0n"),
    ("const r = -(1n + 1n)", "typeof r", "bigint"),
    ("let n = 5n; const r = n -= 1n", "typeof r", "bigint"),
    ("let n = 5; const r = n **= 2", "typeof r", "number"),
    ("let n = 5n; const r = n++", "typeof r", "bigint"),
    (
      "function box<T>(v: T) { return { v } } const r = 2n * box(3n).v",
      "typeof r",
      "bigint",
    ),
    (r#"let s = "a"; const r = s += 1"#, "typeof r", "string"),
    (
      "declare const v: any; const r = v + 1",
      "0 extends 1 & typeof r ? 1 : 0",
      "1",
    ),
    (r#"declare const v: any; const r = 1 + v + "a""#, "typeof r", "string"),
    ("declare const v: any; const r = v - 1", "typeof r", "number"),
    ("declare const v: {}; const r = v && 1", "typeof r", "1"),
    (
      "declare const v: `a${string}` | 0; const r = v || 1",
      "typeof r",
      "`a${string}` | 1",
    ),
    // An assigned boolean can still become wider.
    (
      "function f(v: boolean | string) { v = true; return v }",
      "ReturnType<typeof f>",
      "boolean",
    ),
    (
      "let v: boolean | undefined; v = true; let r = v",
      "ReturnType<() => typeof r>",
      "boolean",
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// Object literals, arrays that grow, and fields get their types from all the code that belongs to them.
#[test]
fn test_alias_keys_of_literals_and_fields() {
  for (declarations, ty, expected) in [
    // The alternatives of an object literal know the properties of each other.
    (
      "declare const b: boolean; const r = b ? { a: 1 } : { b: 2 }",
      "typeof r",
      "{ a: number, b?: undefined } | { b: number, a?: undefined }",
    ),
    (
      "declare const b: boolean; function f() { if (b) return { a: 1 }; return { b: { c: 1 } } }",
      "ReturnType<typeof f>",
      "{ a: number, b?: undefined } | { b: { c: number }, a?: undefined }",
    ),
    (
      "declare const b: boolean; const r = [{ a: 1 }, { b: 2 }]",
      "typeof r",
      "({ a: number, b?: undefined } | { b: number, a?: undefined })[]",
    ),
    (
      "declare const b: boolean; const x = { a: 1 }; const r = b ? x : { b: 2 }",
      "typeof r",
      "{ a: number } | { b: number }",
    ),
    (
      "declare const b: boolean; const r = b ? { x: { a: 1 } } : { x: { b: 2 } }",
      "typeof r",
      "{ x: { a: number, b?: undefined } } | { x: { b: number, a?: undefined } }",
    ),
    // A type that belongs to another one adds nothing to a union of results.
    (
      "declare const b: boolean, x: { a: 1, b: 2 }, y: { a: number }; const r = b ? x : y",
      "typeof r",
      "{ a: number }",
    ),
    // The member of an enum is the type of its key.
    (
      r#"enum E { A = "a", B = "b" } const o = { [E.A]: 1, [E.B]: 2 }"#,
      "keyof typeof o",
      "E",
    ),
    (
      "enum E { A = 1 } interface I { [E.A]: 1 }",
      r#"[keyof I, 1 extends keyof I ? 1 : 0, "1" extends keyof I ? 1 : 0]"#,
      "[E.A, 1, 0]",
    ),
    (
      r#"enum E { A = "a" } class C { [E.A] = 1 } const c = { ...new C(), b: 1 }"#,
      "keyof typeof c",
      r#"E.A | "b""#,
    ),
    // The code after `[]` tells the elements.
    (
      r#"function f() { const l = []; for (const c of "ab") l.push(c); return l }"#,
      "ReturnType<typeof f>",
      "string[]",
    ),
    (
      "function f() { const l = []; l[0] = 1; return l }",
      "ReturnType<typeof f>",
      "number[]",
    ),
    (
      r#"function f() { const l = []; l.push(1, "a"); l.unshift({ a: 1 }); return l[0] }"#,
      "ReturnType<typeof f>",
      "string | number | { a: number }",
    ),
    (
      r#"declare const b: boolean; function f() { let l; l = []; if (b) l.push(1); else l.push("a"); return l }"#,
      "ReturnType<typeof f>",
      "(string | number)[]",
    ),
    (
      "function f() { const l = []; for (const n of [1, 2]) l.push({ n }); return l.map(v => v.n) }",
      "ReturnType<typeof f>",
      "number[]",
    ),
    (
      r#"function f() { const l = []; l.push(1); const n = l.length; const m = l; l.push("a"); return m }"#,
      "ReturnType<typeof f>",
      "number[]",
    ),
    // An optional field can be missing, also with a value.
    (r#"class C { name? = "a" }"#, r#"C["name"]"#, "string | undefined"),
    (
      "class C { static readonly level? = 1 }",
      r#"(typeof C)["level"]"#,
      "1 | undefined",
    ),
    (
      r#"class C { #name? = "a"; f() { return this.#name } }"#,
      r#"ReturnType<C["f"]>"#,
      "string | undefined",
    ),
    // The constructor or a static block tells the type of a field without one.
    (
      r#"class C { k; constructor() { this.k = "a" } }"#,
      r#"C["k"]"#,
      "string",
    ),
    (
      r#"class C { k; constructor() { this.k = "a" as const } }"#,
      r#"C["k"]"#,
      r#""a""#,
    ),
    (
      "declare const b: boolean; class C { k; constructor() { if (b) this.k = 1 } }",
      r#"C["k"]"#,
      "number | undefined",
    ),
    (
      r#"declare const b: boolean; class C { k; constructor() { if (b) { this.k = 1; return } this.k = "a" } }"#,
      r#"C["k"]"#,
      "string | number",
    ),
    (
      "class C { n; constructor() { this.n = 1 } f() { return this.n } }",
      r#"ReturnType<C["f"]>"#,
      "number",
    ),
    (
      "class C { #k; constructor() { this.#k = 1 } f() { return this.#k } }",
      r#"ReturnType<C["f"]>"#,
      "number",
    ),
    (
      "class C { static k; static { this.k = 1 } }",
      r#"(typeof C)["k"]"#,
      "number",
    ),
    (
      "class C { a; b; constructor() { this.a = [1]; this.b = this.a[0] } }",
      r#"C["b"]"#,
      "number",
    ),
    // `super` has the members of the base class.
    (
      r#"class B { get n() { return "a" as const } } class C extends B { f() { return super.n } }"#,
      r#"ReturnType<C["f"]>"#,
      r#""a""#,
    ),
    (
      r#"class B { static f() { return "a" as const } } class C extends B { static g() { return super.f() } }"#,
      "ReturnType<typeof C.g>",
      r#""a""#,
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// Each overload can ask for another type of an argument, but the work does not multiply with each nested call.
#[test]
fn test_alias_keys_of_nested_overloads() {
  let overloads =
    r#"declare function o(a: 1): 1; declare function o(a: number): number; declare function o(a: "a"): "a";"#;
  let call = format!("{}{}{}", "o(".repeat(20), r#""a""#, ")".repeat(20));
  assert_type(&format!("{overloads} const r = {call}"), "typeof r", r#""a""#);
}

/// Calls with their receivers, guards, assertions, iterators and library functions, also with type arguments.
#[test]
fn test_alias_keys_of_calls_and_receivers() {
  for (declarations, ty, expected) in [
    (
      r#"declare function g(x:(v:string)=>"a"):"G"; declare function g(x:(v:string)=>string):"E"; const r=g((v)=>v)"#,
      "typeof r",
      r#""E""#,
    ),
    (
      r#"declare function g(x:(v:string)=>number):"G"; declare function g(x:(v:string)=>string):"E"; const r=g((v)=>"")"#,
      "typeof r",
      r#""E""#,
    ),
    (
      r#"declare function g(x:(v:string)=>number):"G"; declare function g(x:(v:string)=>string):"E"; const r=g((v)=>1)"#,
      "typeof r",
      r#""G""#,
    ),
    (
      r#"declare function g(x:(v:string)=>number,y:1):"G"; declare function g(x:(v:string)=>string,y:2):"E"; const r=g((v)=>v,2)"#,
      "typeof r",
      r#""E""#,
    ),
    (
      r#"declare const a:readonly ["E"]; const r=a.values()"#,
      "typeof r",
      r#"ArrayIterator<"E">"#,
    ),
    (
      r#"declare const a:readonly ["E"]; const r=a.values().next()"#,
      "typeof r",
      r#"IteratorResult<"E",undefined>"#,
    ),
    (
      r#"declare const a:readonly ["E"]; const r=a.values().next().value"#,
      "typeof r",
      r#""E"|undefined"#,
    ),
    (
      r#"declare const a:readonly ["E"]; const r=a.entries().next().value"#,
      "typeof r",
      r#"[number,"E"]|undefined"#,
    ),
    (
      r#"declare const a:readonly ["E"]; const r=a.keys().next().value"#,
      "typeof r",
      "number|undefined",
    ),
    (
      r#"declare const a:("E"|"G")[]; function f(){if(a.every(x=>x==="E"))return a;throw 1}"#,
      "ReturnType<typeof f>",
      r#""E"[]"#,
    ),
    (
      r#"declare const a:("E"|"G")[]; const p=(x:"E"|"G")=>x==="E"; function f(){if(a.every(p))return a;throw 1}"#,
      "ReturnType<typeof f>",
      r#""E"[]"#,
    ),
    (
      r#"declare const a:("E"|"G")[]; function f(){if(a.every((x):x is "E"=>x==="E"))return a;throw 1}"#,
      "ReturnType<typeof f>",
      r#""E"[]"#,
    ),
    (
      r#"declare function g(x:number):"E"; const r=Reflect.apply(g,null,[1])"#,
      "typeof r",
      r#""E""#,
    ),
    (
      r#"declare function g(x:number):"E"; const r=g.apply(null,[1])"#,
      "typeof r",
      r#""E""#,
    ),
    (
      r#"function id<T>(v:Readonly<T>):T{return v as T} const r=id({k:"E"} as const)"#,
      "typeof r",
      r#"{k:"E"}"#,
    ),
    (
      r#"function id<T>(v:Partial<T>):T{return v as T} const r=id({k:"E"} as const)"#,
      "typeof r",
      r#"{readonly k:"E"}"#,
    ),
    (
      "function id<T>(v:Partial<T>):T{return v as T} const r=id({k:1})",
      "typeof r",
      "{k:number}",
    ),
    (
      r#"function id<T>(v:Readonly<T>){return v} const r=id({k:"E"} as const)"#,
      "typeof r",
      r#"Readonly<{k:"E"}>"#,
    ),
    (
      r#"function id<T>(v:Partial<T>){return v} const r=id({k:"E"} as const)"#,
      "typeof r",
      r#"Partial<{readonly k:"E"}>"#,
    ),
    (
      r#"type Box<T>={v:T}; function un<T>(v:{[K in keyof T]:Box<T[K]>}):T{throw 1} const r=un({a:{v:1},b:{v:"x"}})"#,
      "typeof r",
      "{a:number,b:string}",
    ),
    (
      r#"type Box<T>={v:T}; type Boxed<T>={[K in keyof T]:Box<T[K]>}; function un<T>(v:Boxed<T>):T{throw 1} const r=un({a:{v:1},b:{v:"x"}})"#,
      "typeof r",
      "{a:number,b:string}",
    ),
    (
      r#"function id<T>(v:T&string){return v} const r=id("E")"#,
      "typeof r",
      r#""E""#,
    ),
    (
      r#"function id<T>(v:T&string):T{return v} const r=id("E" as const)"#,
      "typeof r",
      r#""E""#,
    ),
    (
      r#"function g<T>(p:T){return Promise.resolve(p)} const r=g("E" as const)"#,
      "typeof r",
      r#"Promise<"E">"#,
    ),
    (
      r#"async function g<T>(p:T){const x=await p;return x} const r=g("E" as const)"#,
      "typeof r",
      r#"Promise<"E">"#,
    ),
    (
      "async function g<T>(p:T){const x=await p;return {x}} const r=g(Promise.resolve(1))",
      "typeof r",
      "Promise<{x:number}>",
    ),
    (
      r#"function f<T extends {a:string}>(v:T){return v.a as T["a"]} const r=f({a:"x"})"#,
      "typeof r",
      "string",
    ),
    (
      r#"class C{k=1;self(){return this}} class B extends C{z="b"} const r=new B().self()"#,
      "typeof r",
      "B",
    ),
    (
      r#"class C{k=1;self():this{return this}} class B extends C{z="b"} const r=new B().self()"#,
      "typeof r",
      "B",
    ),
    (
      "interface I{self():this;a:1} interface J extends I{b:2} declare const j:J; const r=j.self()",
      "typeof r",
      "J",
    ),
    (
      "class C{me=this;k=1} class B extends C{z=1} const r=new B().me",
      "typeof r",
      "B",
    ),
    (
      "class C{k=1;wrap(){return {self:this}}} const r=new C().wrap()",
      "typeof r",
      "{self:C}",
    ),
    (
      r#"declare const a:readonly [number]; declare function g(x:number):"E"; const r=Reflect.apply(g,null,a)"#,
      "typeof r",
      r#""E""#,
    ),
    (
      r#"declare function g(x:number):"E"; const r=Reflect.apply<null,[number],"E">(g,null,[1])"#,
      "typeof r",
      r#""E""#,
    ),
    (
      r#"interface Rf{apply<T,A extends readonly any[],R>(t:(this:T,...a:A)=>R,th:T,l:Readonly<A>):R;apply(t:Function,th:any,l:ArrayLike<any>):any} declare const Rf:Rf; declare function g(x:number):"E"; const r=Rf.apply(g,null,[1])"#,
      "typeof r",
      r#""E""#,
    ),
    (
      r#"declare function ap<T,A extends readonly any[],R>(t:(this:T,...a:A)=>R,th:T,l:Readonly<A>):R; declare function ap(t:Function,th:any,l:ArrayLike<any>):any; function g(x:number):"E"{return "E"} const r=ap(g,null,[1])"#,
      "typeof r",
      r#""E""#,
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// TypeScript tries each overload with the type arguments, the receiver, the lists and the object literals of a call.
#[test]
fn test_alias_keys_of_selected_overloads() {
  for (declarations, ty, expected) in [
    (
      r#"declare const arr:string[]; declare function f<T extends "a"|"b">(p0?:unknown):{r2:T}; declare function f(...p:any[]):"9"; const r=f(...arr,{a:1})"#,
      "typeof r",
      r#"{r2:"a"|"b"}"#,
    ),
    (
      r#"declare const arr:string[]; declare function f(p0?:unknown):{r2:1}; declare function f(...p:any[]):"9"; const r=f(...arr,{a:1})"#,
      "typeof r",
      "{r2:1}",
    ),
    (
      r#"declare const arr:string[]; declare function f(p0?:unknown):{r2:1}; declare function f(...p:any[]):"9"; const r=f(...arr)"#,
      "typeof r",
      "{r2:1}",
    ),
    (
      r#"declare const arr:string[]; interface M{m(this:{a:string},...p0:["x",1]):{r1:1};m(p0?:unknown):{r2:1};m(...p:any[]):"9"} declare const t:{m:M["m"]}; const r=t.m(...arr,{a:1})"#,
      "typeof r",
      "{r2:1}",
    ),
    (
      r#"declare const arr:string[]; interface M{m(...p0:["x",1]):{r1:1};m(p0?:unknown):{r2:1};m(...p:any[]):"9"} declare const t:{m:M["m"]}; const r=t.m(...arr,{a:1})"#,
      "typeof r",
      "{r2:1}",
    ),
    (
      r#"declare const arr:string[]; interface M{m(...p0:["x",1]):{r1:1};m(p0?:unknown):{r2:1};m(...p:any[]):"9"} declare const t:{m:M["m"]}; const r=t.m(...arr)"#,
      "typeof r",
      "{r2:1}",
    ),
    (
      r#"declare const gf:<V>(v:V)=>V; declare function f(p:(x:string)=>string):"2";declare function f(...p:unknown[]):"9"; const r=f(gf)"#,
      "typeof r",
      r#""2""#,
    ),
    (
      r#"declare const gf:<V>(v:V)=>V; declare function f(p:(x:string)=>string):"2";declare function f(...p:any[]):"9"; const r=f(gf)"#,
      "typeof r",
      r#""2""#,
    ),
    (
      r#"declare const gf:<V extends number>(v:V)=>V; declare function f(p:(x:string)=>string):"2";declare function f(...p:any[]):"9"; const r=f(gf)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const an:any; declare const g:<Q>(q:{a:Q})=>Q[]; declare function f<T extends number>(p0?:readonly T[]):T; declare function f(...p:any[]):"9"; const r=f(g(an))"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const an:any; declare const g:<Q>(q:Q)=>Q[]; declare function f(p0:readonly number[]):1; declare function f(...p:any[]):"9"; const r=f(g(an))"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const an:any[]; declare function f(p0:readonly number[]):1; declare function f(...p:any[]):"9"; const r=f(an)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const an:{a:any}; declare function f(p0:{a:1}):1; declare function f(...p:any[]):"9"; const r=f(an)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const an:any; declare const g:<Q>(q:{a:Q})=>Q[]; declare function f<T extends number>(p0:readonly T[]):T; declare function f(...p:any[]):"9"; const r=f(g(an))"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const an:any; declare const g:<Q>(q:{a:Q})=>Q; declare function f<T extends number>(p0:T):T; declare function f(...p:any[]):"9"; const r=f(g(an))"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const arr:string[]; declare function f(p0?:unknown):{r2:1}; declare function f(...p:any[]):"9"; const r=f(...arr,1)"#,
      "typeof r",
      "{r2:1}",
    ),
    (
      r#"declare const arr:string[]; declare function f(p0?:string):{r2:1}; declare function f(...p:any[]):"9"; const r=f(...arr,1)"#,
      "typeof r",
      "{r2:1}",
    ),
    (
      r#"declare const arr:string[]; declare function f(p0?:string):{r2:1}; declare function f(...p:any[]):"9"; const r=f(...arr,...arr)"#,
      "typeof r",
      "{r2:1}",
    ),
    (
      r#"declare const arr:string[]; declare function f(p0?:string):{r2:1}; declare function f(...p:any[]):"9"; const r=f("x",...arr)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const arr:string[]; declare function f(p0?:string,p1?:string):{r2:1}; declare function f(...p:any[]):"9"; const r=f("x",...arr)"#,
      "typeof r",
      "{r2:1}",
    ),
    (
      r#"declare function f(p0:boolean):"1";declare function f<T>(p0:T):[T]; const r=f(()=>1)"#,
      "typeof r",
      "[()=>1]",
    ),
    (
      r#"declare function f<T>(p0:boolean):"1";declare function f<T>(p0:T):[T]; const r=f(()=>1)"#,
      "typeof r",
      "[()=>1]",
    ),
    (
      "declare function f<T>(p0:boolean):T;declare function f<T>(p0:T):[T]; const r=f(()=>1)",
      "typeof r",
      "[()=>1]",
    ),
    (
      r#"declare function f<U>(p0:boolean):"1";declare function f<T>(p0:T):[T]; const r=f(()=>1)"#,
      "typeof r",
      "[()=>1]",
    ),
    (
      r#"declare function f<T>(p0:boolean):"1";declare function f<T>(p0:T):T; const r=f(()=>1)"#,
      "typeof r",
      "()=>1",
    ),
    (
      r#"declare function f(p0:string[]):"1";declare function f<T>(...p0:T[]):{r2:T}; const r=f(()=>1)"#,
      "typeof r",
      "{r2:()=>1}",
    ),
    (
      r#"declare function f(p0:string[]):"1";declare function f<T>(...p0:T[]):{r2:T};declare function f(p0:{a:string}):"3"; const r=f(()=>1)"#,
      "typeof r",
      "{r2:()=>1}",
    ),
    (
      r#"declare function f(p0:boolean):"1";declare function f<T>(...p0:T[]):{r2:T}; const r=f(()=>1)"#,
      "typeof r",
      "{r2:()=>1}",
    ),
    (
      r#"declare const g:<Q>(q:(x:string)=>Q)=>Q[]; declare function f<T>(p0?:Partial<T>):"1";declare function f(...p:unknown[]):"9"; const r=f(g((x)=>{}))"#,
      "typeof r",
      r#""1""#,
    ),
    (
      r#"declare const arr:string[]; declare const fs:(x:string)=>string; interface M{m<T>(...p0:T[]):"1";m(this:any,...p:any[]):"9"} declare const t:{m:M["m"]}; const r=t.m(...arr,fs)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const arr:string[]; declare const fs:(x:string)=>string; declare function f<T>(...p0:T[]):"1"; declare function f(...p:any[]):"9"; const r=f(...arr,fs)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const fs:(x:string)=>string; declare function f<T>(...p0:Array<T>):"1"; declare function f(...p:any[]):"9"; const r=f("x",fs)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const fs:(x:string)=>string; declare function f<T>(...p0:readonly T[]):"1"; declare function f(...p:any[]):"9"; const r=f("x",fs)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p0:keyof T):T; const r=f("x")"#,
      "typeof r",
      "{x:any}",
    ),
    (
      "declare function f<T>(p0:keyof T):T; declare function f(p:number):1; const r=f(1)",
      "typeof r",
      "1",
    ),
    (
      r#"declare function f<T extends {a:1}>(p0:keyof T):T; const r=f("a")"#,
      "typeof r",
      "{a:1}",
    ),
    (
      r#"declare const kk:"a"|"b"; declare function f<T>(p0:keyof T):T; const r=f(kk)"#,
      "typeof r",
      "{a:any,b:any}",
    ),
    (
      "declare const kk:string; declare function f<T>(p0:keyof T):T; const r=f(kk)",
      "typeof r",
      "{[x:string]:{}}",
    ),
    (
      r#"declare const o:{a:1}; declare function f<T>(p0:keyof T,p1:T):[T]; const r=f("a",o)"#,
      "typeof r",
      "[{a:1}]",
    ),
    (
      r#"declare const o:{a:1}; declare function f<T>(p0:T,p1:keyof T):[T]; const r=f(o,"a")"#,
      "typeof r",
      "[{a:1}]",
    ),
    (
      r#"declare function f(p0:()=>unknown,p1:1):"1"; declare function f<T>(p0:T,p1:2):T; const r=f(()=>1,2)"#,
      "typeof r",
      "()=>number",
    ),
    // The place of `yield` is a parameter of the first overload.
    (
      "declare function f(x: number): void; declare function f(x: string): void; function* g() { f(yield 1) }",
      r#"Parameters<ReturnType<typeof g>["next"]> extends [] | [number] ? 1 : 0"#,
      "1",
    ),
    (
      r#"declare function f(x: "a", y: 1): 1; declare function f<T>(x: T, y: 2): T; const r = f({ a: () => 1 }, 2)"#,
      "typeof r",
      "{ a: () => 1 }",
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// A call in an argument keeps the type arguments from the first overload that reads it.
#[test]
fn test_alias_keys_of_nested_calls() {
  for (declarations, ty, expected) in [
    (
      r#"declare function f<T extends number>(p0:Map<string,T>):T; declare function f(...p:any[]):"9"; const r=f(new Map())"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"class C<Q>{a!:Q}; declare function f<T extends number>(p0:C<T>):[T]; declare function f(...p:any[]):"9"; const r=f(new C())"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T extends string>(p0:T,p1:Set<T>):T; const r=f("x",new Set(["x"]))"#,
      "typeof r",
      r#""x""#,
    ),
    (
      "declare const an:any; declare const g:<Q>(q:{a:Q})=>Q; declare function f<T>(p0:T,p1:T):[T]; const r=f(1,g(an))",
      "typeof r",
      "[number]",
    ),
    (
      r#"declare const g:<Q>()=>Q; declare function f(p:number,q:"no"):1; declare function f(p:string,q:"yes"):2; declare function f(...p:any[]):"9"; const r=f(g(),"yes")"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const g:<Q>()=>Q[]; declare function f(p:number):1; declare function f(p:string[]):2; declare function f(...p:any[]):"9"; const r=f(g())"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const g:<Q>()=>Q; declare function f<T extends number>(p:T):[T]; declare function f(...p:any[]):"9"; const r=f(g())"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const g:<Q>(q:Q)=>{a:Q}; declare function f(p:{a:string},q:"no"):1; declare function f(p:{a:"a"},q:"yes"):2; declare function f(...p:any[]):"9"; const r=f(g("a"),"yes")"#,
      "typeof r",
      r#""9""#,
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// The keys of an object and the values of a mapped type tell something about the object.
#[test]
fn test_alias_keys_of_inferred_keys() {
  for (declarations, ty, expected) in [
    (
      r#"declare const kk:"a"|"b"; declare function f<T>(p0:keyof T):[T]; const r=f(kk)"#,
      "typeof r",
      "[{a:any,b:any}]",
    ),
    (
      "declare const kk:string; declare function f<T>(p0:keyof T):[T]; const r=f(kk)",
      "typeof r",
      "[{[x:string]:{}}]",
    ),
    (
      "declare const v:void[]; declare function f<T>(p0?:Partial<T>):[T];const r=f(v)",
      "typeof r",
      "[void[]]",
    ),
    (
      r#"declare const v:void[]; declare function f<T>(p0?:Partial<T>):"1";declare function f(...p:unknown[]):"9"; const r=f(v)"#,
      "typeof r",
      r#""1""#,
    ),
    (
      r#"declare const v:string[]; declare function f<T>(p0:Partial<T>):"1";declare function f(...p:unknown[]):"9"; const r=f(v)"#,
      "typeof r",
      r#""1""#,
    ),
    (
      r#"declare const v:1[]; declare function f<T>(p0?:Partial<T>):"1";declare function f(...p:unknown[]):"9"; const r=f(v)"#,
      "typeof r",
      r#""1""#,
    ),
    (
      r#"declare const v:void[]; declare function f<T>(p0:Partial<T>):"1";declare function f(...p:unknown[]):"9"; const r=f(v)"#,
      "typeof r",
      r#""1""#,
    ),
    (
      "declare const sn:string|number; declare function f<T>(p0:keyof T):T; const r=f(sn)",
      "typeof r",
      "{[x:string]:{}}",
    ),
    (
      r#"declare const sn:string|number; declare function f<T>(p0:keyof T):T; declare function f(...p:any[]):"9"; const r=f(sn)"#,
      "typeof r",
      "{[x:string]:{}}",
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// Unions of functions, and generic functions as arguments and receivers.
#[test]
fn test_alias_keys_of_generic_functions() {
  for (declarations, ty, expected) in [
    (
      r#"declare const f:((...p0:number[])=>{r1:1})|(<T>()=>"2")|((...p:any[])=>"9"); const r=f()"#,
      "typeof r",
      r#""2" | "9" | { r1: 1; }"#,
    ),
    (
      r#"declare const f:((...p0:number[])=>{r1:1})|(<T>()=>"2"); const r=f()"#,
      "typeof r",
      r#""2" | { r1: 1; }"#,
    ),
    (
      r#"declare const f:((p:string)=>1)|(<T>(p:T)=>"2"); const r=f("x")"#,
      "typeof r",
      r#""2" | 1"#,
    ),
    (
      r#"declare const f:((p:any)=>1)|(<T>(p:T)=>[T]); const r=f("x")"#,
      "typeof r",
      "[unknown] | 1",
    ),
    (
      r#"declare const f:(()=>1)|(<T>(p:T)=>[T]); const r=f("x")"#,
      "typeof r",
      "[string] | 1",
    ),
    (
      r#"declare const f:((...p:any[])=>1)|(<T>(p:T)=>[T]); const r=f("x")"#,
      "typeof r",
      "[unknown] | 1",
    ),
    (
      r#"declare const o:{a:string}[]; declare function f<T>(p0:keyof T):"1"; declare function f(...p:any[]):"9"; const r=f(o)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p0:keyof T):"1"; declare function f(...p:any[]):"9"; const r=f(1)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const n:number; declare function f<T>(p0:keyof T):"1"; declare function f(...p:any[]):"9"; const r=f(n)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const n:Date; declare function f<T extends number>(p0:keyof T):"1"; declare function f(...p:any[]):"9"; const r=f(n)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const n:Date; declare function f<T extends {a:1}>(p0:keyof T):"1"; declare function f(...p:any[]):"9"; const r=f(n)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const n:Date; declare function f<T extends unknown[]>(p0:keyof T):"1"; declare function f(...p:any[]):"9"; const r=f(n)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const n:Date; declare function f<T extends object>(p0:keyof T):"1"; declare function f(...p:any[]):"9"; const r=f(n)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const n:Date; declare function f<T extends string>(p0:keyof T):"1"; declare function f(...p:any[]):"9"; const r=f(n)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"class B1{a="x"} declare function f(p0:string):2; declare function f<T>(p0:keyof T):[T];declare function f(...p:any[]):"9"; const r=f(new B1)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      "declare function f<T>(p0:keyof T):[T]; const r=f(null!)",
      "typeof r",
      "[unknown]",
    ),
    (
      r#"declare function f(this:string,p0:null,p1:null):"1";declare function f<T>(this:any):{r2:T}; const r=f.call(1)"#,
      "typeof r",
      "{ r2: unknown; }",
    ),
    (
      "declare function f<T>(this:any):{r2:T}; const r=f.call(1)",
      "typeof r",
      "{ r2: unknown; }",
    ),
    (
      r#"declare function f<T>():{r2:T}; const r=f.apply("x",[])"#,
      "typeof r",
      "{ r2: unknown; }",
    ),
    (
      r#"declare function f<T>():{r2:T}; const r=f.call("x")"#,
      "typeof r",
      "{ r2: unknown; }",
    ),
    (
      r#"declare function f<T>(p:T):{r2:T}; const r=f.call("x",1)"#,
      "typeof r",
      "{ r2: unknown; }",
    ),
    (
      "declare const gf:<V>(v:V)=>V; declare function f<T>(p:(x:string)=>T):[T]; const r=f(gf)",
      "typeof r",
      "[string]",
    ),
    (
      r#"declare const gf:<V>(v:V)=>V[]; declare function f<T>(p:(x:"a")=>T):[T]; const r=f(gf)"#,
      "typeof r",
      r#"["a"[]]"#,
    ),
    (
      r#"declare const gf:<V>(v:V)=>V; const r=["a","b"].map(gf)"#,
      "typeof r",
      "string[]",
    ),
    (
      r#"declare const gf:<V>(v:V)=>[V]; const r=["a","b"].map(gf)"#,
      "typeof r",
      "[string][]",
    ),
    (
      "declare const gf:<V extends number>(v:V)=>[V]; const r=[1,2].map(gf)",
      "typeof r",
      "[number][]",
    ),
    (
      r#"declare const gf:<V>(v:V)=>[V]; const r=Promise.resolve("a").then(gf)"#,
      "typeof r",
      "Promise<[string]>",
    ),
    (
      "declare const gf:<V>(v?:V)=>[V]; declare function f<T>(p:()=>T):[T]; const r=f(gf)",
      "typeof r",
      "[[unknown]]",
    ),
    (
      "declare const gf:<V>(v:V,w:V)=>[V]; declare function f<T>(p:(a:1,b:2)=>T):[T]; const r=f(gf)",
      "typeof r",
      "[[1|2]]",
    ),
    (
      r#"declare const f:((p:unknown)=>1)|(<T>(p:T)=>[T]); const r=f("x")"#,
      "typeof r",
      "[string] | 1",
    ),
    (
      r#"declare const f:((p:string)=>1)|(<T>(p:T)=>T[]); const r=f<"x">("x")"#,
      "typeof r",
      r#""x"[] | 1"#,
    ),
    (
      "declare class E extends Function {}",
      "(() => string) extends E ? 1 : 0",
      "1",
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// Functions whose types depend on their place, and type parameters next to other types.
#[test]
fn test_alias_keys_of_open_functions() {
  for (declarations, ty, expected) in [
    (
      r#"declare function f(p0:undefined):"1";declare function f<T=string>(p0:T):T; const r=f(()=>1)"#,
      "typeof r",
      "(() => 1)",
    ),
    (
      r#"declare function f(p0:undefined):"1";declare function f<T>(p0:T):T; const r=f(()=>1)"#,
      "typeof r",
      "(() => 1)",
    ),
    (
      r#"declare function f(p0:null):"1";declare function f<T>(p0:T):T; const r=f(()=>1)"#,
      "typeof r",
      "(() => 1)",
    ),
    (
      r#"declare function f(p:{f(x:string):void}):1;declare function f(...p:any[]):"9"; const r=f({f(x){return 1}})"#,
      "typeof r",
      "1",
    ),
    (
      r#"declare function f(p:{f(x:string):void}):1;declare function f(...p:any[]):"9"; const r=f({f(x){}})"#,
      "typeof r",
      "1",
    ),
    (
      r#"declare function f(p:{f(x:string):number}):1;declare function f(...p:any[]):"9"; const r=f({f(x){return 1}})"#,
      "typeof r",
      "1",
    ),
    (
      r#"declare function f(p:{f(x:string):number}):1;declare function f(...p:any[]):"9"; const r=f({f:x=>1})"#,
      "typeof r",
      "1",
    ),
    (
      r#"declare function f<T>(p:{f:(x:string)=>T}):[T];declare function f(...p:any[]):"9"; const r=f({f:x=>x})"#,
      "typeof r",
      "[string]",
    ),
    (
      r#"declare function f(p:(x:string)=>unknown):1;declare function f(...p:any[]):"9"; const r=f((x,...r)=>r)"#,
      "typeof r",
      "1",
    ),
    (
      r#"declare function f(p:(x:string,...r:number[])=>unknown):1;declare function f(...p:any[]):"9"; const r=f((x,...r)=>r)"#,
      "typeof r",
      "1",
    ),
    (
      "declare function f<T>(p:(x:string,...r:number[])=>T):[T]; const r=f((x,...r)=>r)",
      "typeof r",
      "[number[]]",
    ),
    (
      "declare function f<T>(p:(x:string)=>T):[T]; const r=f((x,...r)=>r)",
      "typeof r",
      "[[]]",
    ),
    (
      "declare function f<T>(p:(x:string,y:1,z:2)=>T):[T]; const r=f((x,...r)=>r)",
      "typeof r",
      "[[1,2]]",
    ),
    (
      "declare function f<T>(p:(x:string,y:1,z:2)=>T):[T]; const r=f((x,...r)=>r[0])",
      "typeof r",
      "[1]",
    ),
    (
      "declare function f<T extends {a:unknown}>(p:Partial<T>):[T]; const r=f({})",
      "typeof r",
      "[{a:unknown}]",
    ),
    (
      r#"declare function f(p0:null):"1";declare function f<T=string>(p0:T):T; const r=f(()=>1)"#,
      "typeof r",
      "(() => 1)",
    ),
    (
      r#"declare function f(p0:undefined,p1?:1):"1";declare function f<T>(p0:T):T; const r=f(()=>1)"#,
      "typeof r",
      "(() => 1)",
    ),
    (
      r#"declare function f(p0:undefined|null):"1";declare function f<T>(p0:T):T; const r=f(()=>1)"#,
      "typeof r",
      "(() => 1)",
    ),
    (
      r#"declare function f(p0:void):"1";declare function f<T>(p0:T):T; const r=f(()=>1)"#,
      "typeof r",
      "(() => 1)",
    ),
    (
      "declare const gf:<V>(v:V)=>[V]; const r=[1].flatMap(gf)",
      "typeof r",
      "number[]",
    ),
    (
      "declare const gf:<V>(v:V,i:number,a:V[])=>[V]; const r=[1].map(gf)",
      "typeof r",
      "[number][]",
    ),
    (
      r#"declare const gf:<V extends string>(v:V)=>V; declare const u:("a"|"b")[]; const r=u.map(gf)"#,
      "typeof r",
      r#"("a"|"b")[]"#,
    ),
    (
      "declare const m:Map<string,number>; declare const gf:<V>(v:V)=>V; const r=[...m].map(gf)",
      "typeof r",
      "[string,number][]",
    ),
    (
      "declare const gf:<V>(v:V)=>V; const r=Array.from([1],gf)",
      "typeof r",
      "number[]",
    ),
    (
      r#"declare const b:boolean; declare function f<T extends {}>(p:T&{}):T; const r=f(b?["x"]:"z")"#,
      "typeof r",
      r#""z"|string[]"#,
    ),
    (
      r#"declare const b:boolean; declare function f<T extends {}>(p:T&{}):T; const r=f(b?[1]:"z")"#,
      "typeof r",
      r#""z"|number[]"#,
    ),
    (
      r#"declare const b:boolean; declare function f<T extends {}>(p:T&{}):T; const r=f(b?{a:1}:"z")"#,
      "typeof r",
      r#""z"|{a:number}"#,
    ),
    (
      r#"declare const b:boolean; declare function f<T>(p:T&{}):T; const r=f(b?["x"]:"z")"#,
      "typeof r",
      r#""z"|string[]"#,
    ),
    (
      r#"declare const b:number[]|"z"; declare function f<T extends {}>(p:T&{}):T; const r=f(b)"#,
      "typeof b",
      "typeof r",
    ),
    (
      "declare const b:string|number; declare function f<T extends {}>(p:T&{}):T; const r=f(b)",
      "typeof b",
      "typeof r",
    ),
    (
      "declare const b:string|{a:1}; declare function f<T extends {}>(p:T&{}):T; const r=f(b)",
      "typeof b",
      "typeof r",
    ),
    (
      r#"declare const b:boolean; declare function f<T>(p:T&{}):[T]; const r=f(b?"x":1)"#,
      "typeof r",
      "[string|number]",
    ),
    (
      r#"declare const b:boolean; declare function f<T>(p:T&{}):T; const r=f(b?"x":1)"#,
      "typeof r",
      r#""x"|1"#,
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// Several arguments for one type parameter. Object literals become alternatives, and the first function tells what the next one
/// returns.
#[test]
fn test_alias_keys_of_shared_type_parameters() {
  for (declarations, ty, expected) in [
    (
      r#"declare function f<T=string>(p0:T|undefined,p1?:T|undefined):"3";declare function f(...p:any[]):"9"; const r=f([],{a:"x"})"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"3";declare function f(...p:any[]):"9"; const r=f([],{a:"x"})"#,
      "typeof r",
      r#""3""#,
    ),
    (
      "declare function f<T>(p0:T,p1:T):[T]; const r=f([],{})",
      "typeof r",
      "[{}]",
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"3";declare function f(...p:any[]):"9"; const r=f({a:"x"},[])"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"3";declare function f(...p:any[]):"9"; const r=f({a:"x"},{b:1})"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"3";declare function f(...p:any[]):"9"; const r=f({a:"x"},1)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f(p1:{a:string;b?:undefined}|{a?:undefined;b:number}):"3";declare function f(...p:any[]):"9"; const r=f({b:1})"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare function f(p1:{a:string;b?:undefined}|{a?:undefined;b:number}):"3";declare function f(...p:any[]):"9"; const r=f({a:"x"})"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare function f(p1:never[]|{a:string}):"3";declare function f(...p:any[]):"9"; const r=f({a:"x"})"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare function f(p1:never[]|{a:string}):"3";declare function f(...p:any[]):"9"; const r=f([])"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare const b:boolean; const o=b?{a:"x"}:{b:1}; declare function f(p1:typeof o):"3";declare function f(...p:any[]):"9"; const r=f({a:"x"})"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare const b:boolean; const o=b?{a:"x"}:{b:1}; declare function f(p1:typeof o):"3";declare function f(...p:any[]):"9"; const r=f({b:1})"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare const b:boolean; const o=b?{a:"x"}:{b:1}; type R=[{a:string}] extends [typeof o]?1:2"#,
      "1",
      "R",
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):T; const r=f({a:"x"},{b:1}); type R=[{b:number}] extends [typeof r]?1:2"#,
      "1",
      "R",
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"3";declare function f(...p:unknown[]):"9"; const r=f({a:"x"},{b:1})"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"3";declare function f(p0:unknown,p1:unknown):"9"; const r=f({a:"x"},{b:1})"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"3";declare function f(p0:unknown,p1:unknown):"9"; const r=f([1],{b:1})"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"3";declare function f(p0:unknown,p1:unknown):"9"; const r=f([1],["x"])"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare function f<T>(p0:T[]):"3";declare function f(p0:unknown):"9"; const r=f([{a:"x"},{b:1}])"#,
      "typeof r",
      r#""3""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):T; const r=f({a:"x"},{b:1})"#,
      "typeof r",
      "{a:string;b?:undefined}|{a?:undefined;b:number}",
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):T; const r=f([1],["x"])"#,
      "typeof r",
      "number[]|string[]",
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):T; const r=f(["x"],["x",1] as const)"#,
      "typeof r",
      r#"string[] | readonly ["x", 1]"#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):T; const r=f({a:"x"} as const,{a:1})"#,
      "typeof r",
      r#"{readonly a:"x"}|{a:number}"#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:any[]):"9"; const r=f([1],{a:1})"#,
      "typeof r",
      r#""1""#,
    ),
    (
      r#"declare function f<T>(p0:T&{},p1:T):"1"; declare function f(...p:any[]):"9"; const r=f([1],{a:1})"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:any[]):"9"; const r=f([1,"x"],{a(){return "x"}})"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:any[]):"9"; const r=f([1],{a(){return "x"}})"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:any[]):"9"; const r=f({b:1},{a(){return "x"}})"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:any[]):"9"; const r=f({b:1},{a:(x:1)=>"x"})"#,
      "typeof r",
      r#""1""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:any[]):"9"; const r=f({b:1},{a:()=>"x"})"#,
      "typeof r",
      r#""1""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:unknown[]):"9"; const r=f("x",{})"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function g<Q>(q:Q):Q; declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:unknown[]):"9"; const r=f(g("x"),{})"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const s:string; declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:unknown[]):"9"; const r=f(s,{})"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:unknown[]):"9"; const r=f({},1)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p0:T|{a:T},p1:T,p2:T):"1"; declare function f(...p:any[]):"9"; const r=f({},(x:"x")=>{},"x")"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T,p2:T):"1"; declare function f(...p:any[]):"9"; const r=f({},(x:"x")=>{},"x")"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:any[]):"9"; const r=f({},[{b:1}])"#,
      "typeof r",
      r#""1""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T,p2:T):"1"; declare function f(...p:any[]):"9"; const r=f(()=>1,{},[{b:1}])"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:any[]):"9"; const r=f(()=>1,{})"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:any[]):"9"; const r=f({},()=>1)"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p0:T,p1:T):"1"; declare function f(...p:any[]):"9"; const r=f(()=>1,{a:1})"#,
      "typeof r",
      r#""9""#,
    ),
    (
      "declare function f<T>(p0:T,p1:T):T; const r=f(()=>1,()=>2)",
      "typeof r",
      "(() => number)",
    ),
    (
      "declare function f<T>(p0:T,p1:T):T; const r=f(()=>1,()=>1)",
      "typeof r",
      "(() => number)",
    ),
    (
      "declare function f<T>(p0:T,p1:T):T; const r=f({a:()=>1},{a:()=>2})",
      "typeof r",
      "({ a: () => number; })",
    ),
    (
      "declare function f<T>(p0:T,p1:T):T; const r=f({a:()=>1},{a:()=>1,b:1})",
      "typeof r",
      "({ a: () => number; b?: undefined; } | { a: () => number; b: number; })",
    ),
    (
      "declare function f<T>(p0:T,p1:T):T; const r=f({a:()=>1,c:1},{a:()=>1,b:1})",
      "typeof r",
      "({ a: () => number; c: number; b?: undefined; } | { a: () => number; b: number; c?: undefined; })",
    ),
    (
      "declare function f<T>(p0:T,p1:T):T; const r=f([()=>1],[()=>2])",
      "typeof r",
      "((() => number)[])",
    ),
    (
      "declare function f<T>(p0:T[]):T; const r=f([()=>1,()=>2])",
      "typeof r",
      "(() => number)",
    ),
    (
      "declare function f<T>(p0:T[]):T; const r=f([()=>1])",
      "typeof r",
      "(() => 1)",
    ),
    (
      "declare const fn:()=>number; declare function f<T>(p0:T,p1:T):T; const r=f(()=>1,fn)",
      "typeof r",
      "(() => number)",
    ),
    (
      "declare const fn:()=>number; declare function f<T>(p0:T,p1:T):T; const r=f(fn,()=>1)",
      "typeof r",
      "(() => number)",
    ),
    (
      "declare const o:{a:1}; declare function f<T>(p0:T,p1:T|{a:1}):T; const r=f(()=>1,o)",
      "typeof r",
      "(() => 1)",
    ),
    (
      r#"declare function g<Q>(q:Q):Q; const r=()=>g("x")"#,
      "typeof r",
      "(() => string)",
    ),
    (
      r#"declare function g<Q>(q:Q):Q; declare function f<T>(p0:T):T; const r=f(()=>g("x"))"#,
      "typeof r",
      r#"(() => "x")"#,
    ),
    (
      r#"declare function g<Q>(q:Q):Q; declare function f<T>(p0:T):T; const r=f({a:()=>g("x")})"#,
      "typeof r",
      r#"({ a: () => "x"; })"#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p0:T):T; const r=f(()=>c)"#,
      "typeof r",
      r#"(() => "x")"#,
    ),
    (
      r#"const c="x"; declare function f<T>(p0:T):T; const r=f(()=>c)"#,
      "typeof r",
      r#"(() => "x")"#,
    ),
    (
      r#"declare function g<Q>(q:Q):Q; declare function f<T>(p0:()=>T):T; const r=f(()=>g("x"))"#,
      "typeof r",
      "string",
    ),
    (
      r#"declare function g<Q>(q:Q):[Q]; declare function f<T>(p0:T):T; const r=f(()=>g("x"))"#,
      "typeof r",
      "(() => [string])",
    ),
    (
      "declare const o:{a:string}; declare function f<T>(p0:T,p1:T):T; const r=f({b:1},{})",
      "typeof r",
      "{ b: number; } | { b?: undefined; }",
    ),
    (
      "declare const o:{a:string}; declare function f<T>(p0:T,p1:T):T; const r=f({...o,b:1},{})",
      "typeof r",
      "{}",
    ),
    (
      "declare const o:{a:string}; declare function f<T>(p0:T,p1:T):T; const r=f({},{...o,b:1})",
      "typeof r",
      "{}",
    ),
    (
      "declare const o:{a:string}; declare function f<T>(p0:T,p1:T):T; const r=f({...o},{})",
      "typeof r",
      "{}",
    ),
    (
      "declare const o:{a:string}; const r=[{...o,b:1},{}]",
      "typeof r",
      "{}[]",
    ),
    (
      "declare const o:{a:string}; const r=[{b:1},{}]",
      "typeof r",
      "({ b: number; } | { b?: undefined; })[]",
    ),
    (
      r#"declare const o:{a:string}; declare function f(p0:{}):"1"; declare function f(...p:any[]):"9"; const r=f({...o,b:1})"#,
      "typeof r",
      r#""9""#,
    ),
    (
      r#"declare const o:{a:string}; declare function f(p0:{}):"1"; declare function f(...p:any[]):"9"; const r=f({...o})"#,
      "typeof r",
      r#""1""#,
    ),
    (
      r#"declare const o:{a:string}; declare function f<T>(p0:T,p1:T):[T]; declare function f(...p:any[]):"9"; const r=f({...o},{})"#,
      "typeof r",
      "[{}]",
    ),
    (
      r#"declare const o:{a:string}; declare function f<T>(p0:T,p1:T):[T]; declare function f(...p:any[]):"9"; const r=f({...o,b:1},{})"#,
      "typeof r",
      r#""9""#,
    ),
    (
      "declare const o:{a:string}; declare function f<T>(p0:T,p1:T):[T]; const r=f({...o,b:1},{})",
      "typeof r",
      "[{}]",
    ),
    (
      r#"declare const o:{a:string}; declare function f<T>(p0:T,p1:T):[T]; declare function f(p:{}):"8"; const r=f({...o,b:1},{})"#,
      "typeof r",
      "[{}]",
    ),
    (
      r#"declare const b:boolean; declare function f<T>(p0:T,p1:T):T; const r=f(()=>b?"x":"z",()=>"x")"#,
      "typeof r",
      r#"(()=>"x"|"z")"#,
    ),
    (
      "declare const b:boolean; declare function f<T>(p0:T,p1:T):T; const r=f(()=>b?1:2,()=>1)",
      "typeof r",
      "(()=>1|2)",
    ),
    (
      "declare const b:boolean; declare const u:1|2; declare function f<T>(p0:T,p1:T):T; const r=f(()=>u,()=>1)",
      "typeof r",
      "(()=>1|2)",
    ),
    ("declare const b:boolean; const r=()=>b?1:2", "typeof r", "(()=>1|2)"),
    (
      r#"declare function f<T>(p0:T|T[],p1:T):{r:T}; const r=f([],{a:()=>"x"})"#,
      "typeof r",
      r#"{ r: { a: () => "x"; }; }"#,
    ),
    (
      "declare const o:{a:string}; const r=[{},{...o,b:1},{c:1}]",
      "typeof r",
      "({ c?: undefined; } | { b: number; a: string; c?: undefined; } | { c: number; })[]",
    ),
    (
      "declare const o:{a:string}; const r=[{},{...o,b:1}]",
      "typeof r",
      "{}[]",
    ),
    (r#"declare const o:{a:string}; const r=[{},"x"]"#, "typeof r", "{}[]"),
    ("declare const o:{a:string}; const r=[{},()=>1]", "typeof r", "{}[]"),
    ("declare const o:{a:string}; const r=[{},[1]]", "typeof r", "{}[]"),
    (r#"declare const b:boolean; const r=b?{}:"x""#, "typeof r", "{}"),
    (
      "declare const b:boolean; const r=b?{}:{b:1}",
      "typeof r",
      "{b?:undefined}|{b:number}",
    ),
    (
      "declare function f<T>(p0:T,p1:T):[T]; const r=f({b:1},{})",
      "typeof r",
      "[{ b: number; } | { b?: undefined; }]",
    ),
    (
      "declare const u:1|2; declare function f<T>(p0:T,p1:T):T; const r=f(()=>u,()=>1)",
      "typeof r",
      "(() => 1 | 2)",
    ),
    (
      "declare const u:1|2; declare function f<T>(p0:T,p1:T):T; const r=f(()=>1,()=>u)",
      "typeof r",
      "(() => number)",
    ),
    (
      "declare const u:1; declare function f<T>(p0:T,p1:T):T; const r=f(()=>u,()=>1)",
      "typeof r",
      "(() => 1)",
    ),
    (
      "declare const u:number; declare function f<T>(p0:T,p1:T):T; const r=f(()=>u,()=>1)",
      "typeof r",
      "(() => number)",
    ),
    (
      "declare const fu:()=>1|2; declare function f<T>(p0:T,p1:T):T; const r=f(fu,()=>1)",
      "typeof r",
      "(() => 1 | 2)",
    ),
    (
      "declare const fu:()=>1|2; declare function f<T>(p0:T,p1:T):T; const r=f(()=>1,fu)",
      "typeof r",
      "(() => number)",
    ),
    (
      "declare const fu:()=>1; declare function f<T>(p0:T,p1:T):T; const r=f(fu,()=>1)",
      "typeof r",
      "(() => 1)",
    ),
    (
      "declare const u:1|2; declare function f<T>(p0:T,p1:T,p2:T):T; const r=f(()=>u,()=>1,()=>2)",
      "typeof r",
      "(() => 1 | 2)",
    ),
    (
      "declare const u:1|2; declare function f<T>(p0:T[]):T; const r=f([()=>u,()=>1])",
      "typeof r",
      "(() => number)",
    ),
    (
      "declare const u:1|2; declare function f<T>(p0:T,p1:T):T; const r=f({a:()=>u},{a:()=>1})",
      "typeof r",
      "({ a: () => 1 | 2; })",
    ),
    (
      "declare const u:1|2; declare function f<T>(p0:T,p1:T):T; const r=f({a:()=>1},{a:()=>u})",
      "typeof r",
      "({ a: () => number; })",
    ),
    (
      "declare const u:1|2; declare function f<T>(...p0:T[]):T; const r=f(()=>u,()=>1)",
      "typeof r",
      "(() => 1 | 2)",
    ),
    (
      "declare const u:1|2; declare function f<T>(p0:T,p1:T[]):T; const r=f(()=>u,[()=>1])",
      "typeof r",
      "(() => 1 | 2)",
    ),
    (
      "declare function f<T>(p0:T,p1:T):T; const r=f(async()=>1,async()=>2)",
      "typeof r",
      "(() => Promise<number>)",
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// `Awaited<T>` waits for the type argument, also after a guard.
#[test]
fn test_alias_keys_of_awaited_type_parameters() {
  for (declarations, ty, expected) in [
    (
      "type R=Awaited<any|symbol> extends Awaited<(infer V)|symbol>?[V]:0",
      "[symbol]",
      "R",
    ),
    (
      "type R=[Awaited<any>] extends [Awaited<(infer V)|symbol>]?[V]:0",
      "R",
      "[unknown]",
    ),
    (
      "type R=[Awaited<any>] extends [Awaited<(infer V)>]?[V]:0",
      "R",
      "[unknown]",
    ),
    ("type R=[any] extends [Awaited<(infer V)>]?[V]:0", "[symbol]", "R"),
    ("type R=[1] extends [Awaited<(infer V)>]?[V]:0", "[1]", "R"),
    ("type R=[1] extends [Awaited<(infer V)|symbol>]?[V]:0", "[1]", "R"),
    ("type R=[Promise<1>] extends [Awaited<(infer V)>]?[V]:0", "0", "R"),
    ("type R=[{a:1}] extends [Awaited<{a:infer V}>]?[V]:0", "[1]", "R"),
    (
      r#"declare function f<T>(p:Awaited<T>):[T]; const r=f("x")"#,
      "typeof r",
      "[string]",
    ),
    (
      "declare function f<T>(p:Awaited<T>):[T]; const r=f(1 as any)",
      "typeof r",
      "[unknown]",
    ),
    (
      r#"declare function f<T>(p:Awaited<T>):T; const r=f("x")"#,
      "typeof r",
      r#""x""#,
    ),
    (
      "declare const q:Promise<1>; declare function f<T>(p:Awaited<T>|T):[T]; const r=f(q)",
      "typeof r",
      "[Promise<1>]",
    ),
    (
      r#"declare function f<T>(p:Awaited<T>[]):[T]; const r=f(["x"])"#,
      "typeof r",
      "[string]",
    ),
    (
      "function f<T>(p:T){if(!p)throw 1;return Promise.resolve(p)} const r=f(Promise.resolve(1))",
      "typeof r",
      "Promise<number>",
    ),
    (
      r#"function f<T>(p:T){if(!p)throw 1;return Promise.resolve(p)} const r=f("x")"#,
      "typeof r",
      "Promise<string>",
    ),
    (
      r#"function f<T>(p:T){if(!p)throw 1;return Promise.resolve(p)} const r=f("x" as const)"#,
      "typeof r",
      r#"Promise<"x">"#,
    ),
    (
      "function f<T>(p:T){return Promise.resolve(p!)} const r=f(Promise.resolve(1))",
      "typeof r",
      "Promise<number>",
    ),
    (
      "function f<T>(p:T|null){if(!p)throw 1;return Promise.resolve(p)} const r=f(Promise.resolve(1))",
      "typeof r",
      "Promise<number>",
    ),
    (
      "function f<T>(p:T){return Promise.resolve([p])} const r=f(1)",
      "typeof r",
      "Promise<number[]>",
    ),
    (
      r#"async function f<T>(p:T|undefined){if(p===undefined)throw 1;return p} const r=f("x")"#,
      "typeof r",
      "Promise<string>",
    ),
    (
      "function f<T extends Promise<any>>(p:T){if(!p)throw 1;return Promise.resolve(p)} const r=f(Promise.resolve(1))",
      "typeof r",
      "Promise<number>",
    ),
  ] {
    assert_type(declarations, ty, expected);
  }
}

/// Methods of arrays call their callbacks as the declarations of the library say.
#[test]
fn test_alias_keys_of_library_callbacks() {
  for (declarations, expected) in [
    (
      "const l=[{a:1},{a:2}]; const r = Array.from(new Set(l),x=>x)",
      "{ a: number; }[]",
    ),
    ("declare const l:Set<number>; const r = Array.from(l,x=>x)", "number[]"),
    (
      "declare const l:Map<string,number>; const r = Array.from(l,([k,v])=>v)",
      "number[]",
    ),
    ("const r = Array.from({length:3})", "unknown[]"),
    (
      "declare const l:Iterable<number>; const r = Array.from(l,x=>x)",
      "number[]",
    ),
    ("const r=[Date.now].find(() => true)!", "() => number"),
    ("const r=[Date.now].filter(() => true)", "(() => number)[]"),
    (
      "const l=[{a:1},{a:2}]; const r = Array.from(new Set(l),(...a)=>a)",
      "[v: { a: number; }, k: number][]",
    ),
    (
      "declare const l: readonly string[]; const r = l.map(Object.entries).map(Number)",
      "number[]",
    ),
    (
      r#"declare const l: string[]; declare const ov:{(v:string):"s";(v:number):"n";(v:unknown):"u"}; declare function fd(v:any):{q:1}; const r = l.filter(fd).map(ov)"#,
      r#""u"[]"#,
    ),
    (
      "declare const l: Array<1|2>; const r = Array.from(new Set(l),Object.entries)",
      "[string, any][][]",
    ),
    ("declare const l: any[]; const r = l.map(Array.from)", "unknown[][]"),
    (
      r#"declare const l: string[]; declare const co2:{(v:unknown,i:number):"x";p:1}; const r = l.map(co2)"#,
      r#""x"[]"#,
    ),
    (
      "declare const l: string[]; const r = l.map(Array.of).map(async x=>x)",
      "Promise<(string | number | string[])[]>[]",
    ),
    (
      r#"declare const l: readonly ("a"|"b")[]; const r = l.reduceRight(<T,U>(a:T,b:U)=>a,null)"#,
      "null",
    ),
    (
      r#"const l=["a","b"] as const; declare function pr<T>(a:T,b:number):[T,number]; const r = Array.from(l,pr)"#,
      r#"["a" | "b", number][]"#,
    ),
    (
      "declare const l: string[]; declare function fd(v:any):{q:1}; declare function tg(v:unknown):v is string; const r = l.map(fd).map(tg)",
      "boolean[]",
    ),
    (
      r#"declare const l: readonly ("a"|"b")[]; declare function rst(...a:unknown[]):"r"; const r = l.map(rst).map(Boolean)"#,
      "boolean[]",
    ),
    (
      r#"declare const l: ("a"|"b")[]; function id<T>(v:T){return v} const r = l.reduceRight(id,0)"#,
      "number",
    ),
    (
      r#"declare const l: readonly ("a"|"b")[]; declare function rst(...a:unknown[]):"r"; const r = l.reduceRight(rst,{a:1})"#,
      "unknown",
    ),
    (
      "declare const l: (string|number)[]; declare function fd(v:any):{q:1}; const r = l.flatMap(fd)",
      "{ q: 1; }[]",
    ),
    (
      r#"const l=[1,"a"]; const r = Array.from(new Set(l),Symbol)"#,
      "symbol[]",
    ),
    (
      r#"const l=[1,"a"]; declare function rst(...a:unknown[]):"r"; const r = Array.from(new Set(l),rst)"#,
      r#""r"[]"#,
    ),
    ("declare const l: [string]; const r = l.map(Boolean)", "boolean[]"),
    (
      "declare const l: string[]; function id<T>(v:T){return v} const r = l.reduceRight(id,true)",
      "boolean",
    ),
    ("declare const l: string[]; const r = l.map(Symbol)", "symbol[]"),
    ("declare const l: readonly number[]; const r = l.map(Object)", "any[]"),
    (r#"const l=[1,"a"]; const r = l.map(Symbol)"#, "symbol[]"),
    (
      "declare const l: readonly string[]; const r = l.filter(<T>(x:T)=>x).map(parseFloat)",
      "number[]",
    ),
    ("declare const l: number[][]; const r = l.map(String)[0]", "string"),
    (
      "declare const l: {a:1}[]; const r = l.map(Object.entries)",
      "[string, any][][]",
    ),
    (
      r#"declare const l: readonly [1,"a"]; const r = l.map(encodeURIComponent)[0]"#,
      "string",
    ),
    (
      r#"declare const l: ("a"|"b")[]; declare const co:{(v:string):number}; const r = l.map(encodeURIComponent).map(co)"#,
      "number[]",
    ),
    (
      "declare const l: [string]; declare function pr<T>(a:T,b:number):[T,number]; const r = l.filter(x=>x).map(pr)",
      "[string, number][]",
    ),
    (
      "declare const l: boolean[]; const r = l.map(Object.entries)",
      "[string, any][][]",
    ),
    (
      r#"declare const l: readonly (readonly number[])[]; const r = l.reduce((a,b):string=>"x",null)"#,
      "string | null",
    ),
    (
      "declare const l: number[][]; const r = l.map(Array.from)",
      "unknown[][]",
    ),
    (
      r#"declare const l: [1,"a"]; const r = l.map(Object.keys)"#,
      "string[][]",
    ),
    (
      "declare const l: (string|number)[]; const r = l.map(Object.seal)",
      "(string | number)[]",
    ),
    (
      "declare const l: {a:1}[]; declare function tg(v:unknown):v is string; const r = Array.from(new Set(l),tg)",
      "boolean[]",
    ),
    (
      "declare const l: ReadonlyArray<string>; const r = l.map(BigInt)",
      "bigint[]",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A function whose parameters get their types from the call fixes the type parameters in them. Generic functions come after the other arguments.
#[test]
fn test_alias_keys_of_fixed_type_parameters() {
  for (declarations, expected) in [
    (
      "declare function red<T,U>(l:T[],f:(a:U,b:T)=>U,u:U):U; const r=red([1],(a,b:any)=>b,new Set<string>())",
      "Set<string>",
    ),
    (
      "declare function red<T,U>(l:T[],f:(a:U,b:T)=>U,u:U):U; const r=red([1],(a,b)=>({...a,b}),{a:1})",
      "{ a: number; }",
    ),
    (
      "declare function red<T,U>(l:T[],f:(a:U,b:T)=>U,u:U):U; const r=red([1],(a,b)=>({a}),{})",
      "{}",
    ),
    (
      r#"declare function red<T,U>(l:T[],f:(a:U,b:T)=>U,u:U):U; declare function rst(...a:unknown[]):"r"; const r=red([1],rst,1n)"#,
      "unknown",
    ),
    (
      "declare function f<U>(f:(a:U)=>U,u:U):U; declare function g(v:unknown):{q:1}; const r=f(g,1n)",
      "unknown",
    ),
    (
      "declare function f<U>(u:U,f:(a:U)=>U):U; const r=f(1n,(a)=>null as any)",
      "bigint",
    ),
    (
      "declare function f<U>(u:U,f:(a:U)=>U):U; const r=f({},(a)=>({x:1}))",
      "{}",
    ),
    (
      "declare function f<U>(u:U,f:(a:U)=>U):U; const r=f({} as {a?:1},(a)=>({a:1 as const}))",
      "{ a?: 1 | undefined; }",
    ),
    (
      "declare function f<U,V>(u:U,f:(a:U)=>V,g:(b:V)=>V):V; const r=f(1,(a)=>({x:a}),b=>null as any)",
      "{ x: number; }",
    ),
    (
      "declare function f<U>(f:(a:U)=>U,g:(a:U)=>U,u:U):U; const r=f((a)=>a,(b)=>null as any,1)",
      "number",
    ),
    (
      "declare function f<U>(o:{u:U,f:(a:U)=>U}):U; const r=f({u:{},f:a=>({x:1})})",
      "{}",
    ),
    (
      "declare function f<U>(o:{f:(a:U)=>U,u:U}):U; const r=f({f:a=>null as any,u:1})",
      "number",
    ),
    (
      "declare function f<U>(o:{f(a:U):U,u:U}):U; const r=f({f(a){return null as any},u:1})",
      "number",
    ),
    (
      r#"declare function f<T extends U,U>(a:T,g:(v:U)=>void,u:U):U; const r=f("x",(v:string|number)=>{},1)"#,
      "string | number",
    ),
    (
      r#"declare function f<T>(a:T,g:(v:T)=>void,u:T):T; const r=f("x",(v:string|number)=>{},1)"#,
      "string | number",
    ),
    (
      r#"declare function f<T>(g:(v:T)=>void,...a:T[]):T; const r=f((v:string|number)=>{},"x",1)"#,
      "string | number",
    ),
    (
      r#"declare function f<T>(g:(v:T)=>void,...a:T[]):T; const r=f((v:unknown)=>{},"x",1)"#,
      "unknown",
    ),
    (
      "declare function f<T>(g:(v:T)=>void,...a:T[]):T; const r=f((v:unknown)=>{},{a:1},{b:1})",
      "{ a: number; b?: undefined; } | { b: number; a?: undefined; }",
    ),
    (
      "declare function f<U,V>(o:{u:U,f:(a:U)=>V}):V; const r=f({u:1,f:a=>a})",
      "number",
    ),
    (
      "declare function f<U,V>(o:{u:U,f:(a:U)=>V}):V; const r=f({u:1,f(a){return a}})",
      "number",
    ),
    (
      "declare function f<U,V>(o:{f:(a:U)=>V,u:U}):V; const r=f({f:a=>[a],u:1})",
      "number[]",
    ),
    (
      "declare function f<U,V,W>(o:{u:U,f:(a:U)=>V,g:(b:V)=>W}):W; const r=f({u:1,f:a=>[a],g:b=>({b})})",
      "{ b: number[]; }",
    ),
    (
      "declare function f<U,V,W>(o:{u:U,f:(a:U)=>V,g:(b:V)=>W}):W; const r=f({u:1,f(a){return [a]},g(b){return {b}}})",
      "{ b: number[]; }",
    ),
    (
      "declare function f<U,V,W>(o:{u:U,g:(b:V)=>W,f:(a:U)=>V}):W; const r=f({u:1,g:b=>({b}),f:a=>[a]})",
      "{ b: unknown; }",
    ),
    (
      "declare function f<U,V,W>(o:[U,(a:U)=>V,(b:V)=>W]):W; const r=f([1,a=>[a],b=>({b})])",
      "{ b: number[]; }",
    ),
    (
      r#"declare function f<U,V,W>(o:readonly [U,(a:U)=>V,(b:V)=>W]):[U,V,W]; const r=f(["x",a=>[a],b=>({b})])"#,
      "[string, string[], { b: string[]; }]",
    ),
    (
      "declare function f<T>(o:{p:()=>T,c:(x:T)=>T}):T; const r=f({p:()=>1,c:x=>x})",
      "number",
    ),
    (
      "declare function f<T>(o:{p(n:string):T,c(x:T):void}):T; const r=f({p(n){return {n}},c(x){}})",
      "{ n: string; }",
    ),
    (
      r#"declare function f<T,U>(a:T,o:{f:(x:T)=>U}):U; const r=f("s",{f:x=>x})"#,
      "string",
    ),
    (
      r#"declare function f<T,U>(o:{f:(x:T)=>U},a:T):U; const r=f({f:x=>x},"s")"#,
      "string",
    ),
    (
      r#"declare function f<T extends string,U>(o:{f:(x:T)=>U},a:T):U; const r=f({f:x=>x},"s")"#,
      r#""s""#,
    ),
    (
      r#"declare function f<T,U>(a:T,o:{d:{f:(x:T)=>U}}):U; const r=f("s",{d:{f:x=>[x]}})"#,
      "string[]",
    ),
    (
      r#"declare function f<T,U>(a:T,o:((x:T)=>U)[]):U; const r=f("s",[x=>[x]])"#,
      "string[]",
    ),
    (
      "declare function f<T extends {cb:(x:number)=>unknown}>(o:T):T; const r=f({cb:x=>x})",
      "{ cb: (x: number) => number; }",
    ),
    (
      r#"declare function f<T>(x:T,b:boolean,g:(v:T)=>T):T; const r=f("a",true,v=>v)"#,
      "string",
    ),
    (
      r#"declare function f<T>(x:T,g:(v:T)=>void):T; const r=f("a",v=>{})"#,
      "string",
    ),
    (
      r#"declare function f<T>(x:T,g:(v:number)=>T):T; const r=f("a",v=>"b")"#,
      "string",
    ),
    (
      r#"declare function f<T,U>(x:T,g:(...v:T[])=>U):[T,U]; const r=f("a",(...v)=>v)"#,
      "[string, string[]]",
    ),
    (
      r#"declare function f<T extends unknown[],U>(x:T,g:(...v:T)=>U):[T,U]; const r=f([1,"x"],(...a)=>a)"#,
      "[(string | number)[], (string | number)[]]",
    ),
    (
      r#"declare function f<T>(x:T|undefined,g:(v:T)=>void):T; const r=f("a" as string|undefined,v=>{})"#,
      "string",
    ),
    (
      r#"declare function id<T>(x:T):T; declare function f<T>(a:(x:T)=>T,b:T):T; const r=f(id,"a")"#,
      "string",
    ),
    (
      r#"declare function id<T>(x:T):T; declare function f<T>(b:T,a:(x:T)=>T):T; const r=f("a",id)"#,
      "string",
    ),
    (
      r#"declare function id<T>(x:T):T; declare function f<T>(b:T,a:(x:T)=>void):T; const r=f("a",id)"#,
      "string",
    ),
    (
      r#"declare function arr<T>(x:T):T[]; declare function f<T,U>(b:T,a:(x:T)=>U):U; const r=f("a",arr)"#,
      "string[]",
    ),
    (
      r#"declare function arr<T>(x:T):T[]; declare function f<T,U>(a:(x:T)=>U,b:T):U; const r=f(arr,"a")"#,
      "string[]",
    ),
    (
      r#"declare function arr<T>(x:T):T[]; declare function f<T,U>(o:{a:(x:T)=>U,b:T}):U; const r=f({a:arr,b:"a"})"#,
      "string[]",
    ),
    (
      r#"declare function arr<T>(x:T):T[]; declare const o:{a:typeof arr,b:"a"}; declare function f<T,U>(o:{a:(x:T)=>U,b:T}):U; const r=f(o)"#,
      "unknown[]",
    ),
    (
      r#"declare function pr<T,U>(x:T,y:U):[T,U]; declare function f<T,U>(b:T,a:(x:T,i:number)=>U):U; const r=f("a",pr)"#,
      "[string, number]",
    ),
    (
      r#"declare function f<T,U>(b:T,a:(x:T)=>U,c:(y:U)=>void):U; const r=f("a",<V>(x:V)=>[x],y=>{})"#,
      "string[]",
    ),
    (
      r#"class C<T>{constructor(public x:T){}} declare function f<T,U>(b:T,a:new(x:T)=>U):U; const r=f("a",C)"#,
      "C<string>",
    ),
    (
      r#"class C<T>{constructor(public x:T){}} declare function f<T,U>(a:new(x:T)=>U,b:T):U; const r=f(C,"a")"#,
      "C<string>",
    ),
    (
      r#"declare function f<T,U>(b:T,a:(x:T)=>U):U; const r=f("a",Array.of)"#,
      "string[]",
    ),
    (
      r#"declare function f<T,U>(b:T,a:(x:T)=>U):U; const r=f("a",Promise.resolve)"#,
      "Promise<unknown>",
    ),
    (
      r#"declare function f<T,U>(b:T,a:(x:T)=>U):U; const r=f("a",Object.seal)"#,
      "string",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p0:T,p1:readonly T[]):T; const r=f("x",g(["x"]))"#,
      "string",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p0:T,p1:readonly T[]):T; const r=f("x" as const,g(["x"]))"#,
      r#""x""#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p0:T,p1:readonly T[]):T; const r=f("x" as const,g(["y"]))"#,
      r#""x" | "y""#,
    ),
    (
      r#"declare function g<T>(t:T):T; const c="x"; declare function f<T>(p0:T,p1:T):T; const r=f(c,g("y"))"#,
      r#""x" | "y""#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p0:T,p1:{v:T}):T; const r=f("x" as const,g({v:"x"}))"#,
      r#""x""#,
    ),
    (
      r#"declare function g<T>(t:T):T; const c="x"; declare function f<T>(p0:T,p1:{v:T}):[T]; const r=f(c,g({v:"x"}))"#,
      "[string]",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p0:T[],p1:T[]):T; const r=f(["x"] as "x"[],g(["x"]))"#,
      r#""x""#,
    ),
    (
      r#"declare function g<T>(t:T):T; const c="x"; declare function f<T>(p0:T[],p1:T[]):T; const r=f([c],g(["x"]))"#,
      "string",
    ),
    (
      r#"declare function g<T>(t:T):T[]; declare function f<T>(p0:T,p1:T[]):T; const r=f("x" as const,g("x"))"#,
      r#""x""#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The overloads of the last declaration of an interface come first, and before them the ones with literal types.
#[test]
fn test_alias_keys_of_merged_overloads() {
  for (declarations, expected) in [
    (
      r#"interface I1{(a:any):"G"} interface I1{(a:string):"E"} declare const f:I1; const r=f("a")"#,
      r#""E""#,
    ),
    (
      r#"interface I1{(a:any):"G";(a:string):"E"} declare const f:I1; const r=f("a")"#,
      r#""G""#,
    ),
    (
      r#"interface I1{(a:any):"1";(a:string):"2"} interface I1{(a:string):"3";(a:any):"4"} interface I1{(a:number):"5"} declare const f:I1; const r=[f("a"),f(1),f(true)] as const"#,
      r#"readonly ["3", "5", "4"]"#,
    ),
    (
      r#"interface I1{(a:any):"1"} interface I1{(a:"a"):"2"} interface I1{(a:string):"3"} declare const f:I1; const r=[f("a"),f("b"),f(true)] as const"#,
      r#"readonly ["2", "3", "1"]"#,
    ),
    (
      r#"interface I1{m(a:any):"1"} interface I1{m(a:string):"2"} declare const f:I1; const r=[f.m("a"),f.m(1)] as const"#,
      r#"readonly ["2", "1"]"#,
    ),
    (
      r#"interface I1{m(a:any):"1";m(a:number):"7"} interface I1{m(a:string):"2";m(a:unknown):"8"} declare const f:I1; const r=[f.m("a"),f.m(1)] as const"#,
      r#"readonly ["2", "8"]"#,
    ),
    (
      r#"interface A{(a:any):"1"} interface A{(a:string):"2"} interface I1 extends A{(a:boolean):"3"} declare const f:I1; const r=[f("a"),f(1),f(true)] as const"#,
      r#"readonly ["2", "1", "3"]"#,
    ),
    (
      r#"interface A{(a:any):"1"} interface A{(a:"a"):"2"} interface I1 extends A{(a:unknown):"3"} declare const f:I1; const r=[f("a"),f(1),f(true)] as const"#,
      r#"readonly ["2", "3", "3"]"#,
    ),
    (
      r#"interface I1<T>{(a:any):[T]} interface I1<T>{(a:string):T} declare const f:I1<"q">; const r=[f("a"),f(1)] as const"#,
      r#"readonly ["q", ["q"]]"#,
    ),
    (
      r#"interface I1<T>{m(a:any):[T]} interface I1<T>{m(a:string):T} declare const f:I1<"q">; const r=[f.m("a"),f.m(1)] as const"#,
      r#"readonly ["q", ["q"]]"#,
    ),
    (
      r#"declare namespace N{function f(a:any):"1"} declare namespace N{function f(a:string):"2"} const r=[N.f("a"),N.f(1)] as const"#,
      r#"readonly ["2", "1"]"#,
    ),
    (
      r#"interface I1{(a:any):"1"} interface I1{(a:string):"2"} declare const f:I1&{(a:"a"):"3"}; const r=[f("a"),f(1),f("b")] as const"#,
      r#"readonly ["3", "1", "2"]"#,
    ),
    (
      r#"interface I1{(a:any):"1"} interface I1{(a:string):"2"} type R=I1 extends (a:any)=>infer X?X:0; declare const r:R"#,
      r#""2""#,
    ),
    (
      r#"interface I1{(a:any):"1"} interface I1{(a:string):"2"} declare const f:I1; const r=["a"].map(f)"#,
      r#""2"[]"#,
    ),
    (
      r#"class C{m(a:any):"1";m(a:string):"2";m(a:any):any{}} interface C{m(a:number):"3"} const r=[new C().m("a"),new C().m(1)] as const"#,
      r#"readonly ["1", "3"]"#,
    ),
    (
      r#"interface I1{(a:any):"1"} interface I1{(a:string|undefined):"2"} declare const f:I1; const r=f(undefined)"#,
      r#""2""#,
    ),
    (
      r#"interface I1{(a?:any):"1"} interface I1{():"2"} declare const f:I1; const r=f()"#,
      r#""2""#,
    ),
    (
      r#"interface I1{<T>(a:T):[T]} interface I1{(a:string):"2"} declare const f:I1; const r=[f("a"),f(1)] as const"#,
      r#"readonly ["2", [number]]"#,
    ),
    (
      r#"interface I1{(a:string):"2"} interface I1{<T>(a:T):[T]} declare const f:I1; const r=[f("a"),f(1)] as const"#,
      "readonly [[string], [number]]",
    ),
    (
      r#"class C{m(a:any):"1";m(a:string):"2";m(a:any):any{}} interface C{m(a:number):"3"} const r=new C().m(1)"#,
      r#""3""#,
    ),
    (
      r#"interface C{m(a:number):"3"} class C{m(a:any):"1";m(a:string):"2";m(a:any):any{}} const r=new C().m(1)"#,
      r#""1""#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// Computed keys give an object literal index signatures, and a list of parameters can go on after a rest element.
#[test]
fn test_alias_keys_of_computed_members_and_lists() {
  for (declarations, expected) in [
    (
      r#"declare const key:string; const r={a:1,[key]:"x"}"#,
      "{ [x: string]: string | number; a: number; }",
    ),
    (
      r#"declare const key:number; const r={a:1,[key]:"x"}"#,
      "{ [x: number]: string; a: number; }",
    ),
    (
      r#"declare const key:symbol; const r={a:1,[key]:"x"}"#,
      "{ [x: symbol]: string; a: number; }",
    ),
    (
      r#"declare const key:any; const r={a:1,[key]:"x"}"#,
      "{ [x: number]: string; a: number; }",
    ),
    (
      r#"declare const key:number; const r={a:1,1:true,[key]:"x"}"#,
      "{ [x: number]: string | boolean; a: number; 1: boolean; }",
    ),
    (
      r#"declare const key:"x"|"y"; const r={a:1,[key]:"x"}"#,
      "{ [x: string]: string | number; a: number; }",
    ),
    (
      r#"declare const key:1|2; const r={a:1,[key]:"x"}"#,
      "{ [x: number]: string; a: number; }",
    ),
    (
      r#"declare const key:"x"|1; const r={a:1,[key]:"x"}"#,
      "{ [x: string]: string | number; a: number; }",
    ),
    (
      r#"declare const key:string|number; const r={a:1,[key]:"x"}"#,
      "{ [x: string]: string | number; a: number; }",
    ),
    (
      r#"declare const key:string, n:number; const r={a:1,[key]:"x",[n]:true}"#,
      "{ [x: string]: string | number | boolean; [x: number]: boolean; a: number; }",
    ),
    (
      r#"declare const key:`a${string}`; const r={a:1,[key]:"x"}"#,
      "{ [x: string]: string | number; a: number; }",
    ),
    (
      r#"declare const key:string,o:{b:2}; const r={...o,[key]:"x"}"#,
      "{ b: 2; }",
    ),
    (
      r#"declare const key:string,o:{b:2}; const r={[key]:"x",...o}"#,
      "{ b: 2; }",
    ),
    (
      r#"declare const key:string; const r={[key]:"x"} as const"#,
      r#"{ readonly [x: string]: "x"; }"#,
    ),
    (
      r#"declare const key:string; const r={[key]:"x",a:1} as const"#,
      r#"{ readonly [x: string]: 1 | "x"; readonly a: 1; }"#,
    ),
    (
      "declare const key:string; const r={[key](){return 1}}",
      "{ [x: string]: () => number; }",
    ),
    (
      "declare const key:string; const r={get [key](){return 1}}",
      "{ [x: string]: number; }",
    ),
    (
      "declare const key:string,x:1; const r={[key]:x,b:{c:1}}",
      "{ [x: string]: 1 | { c: number; }; b: { c: number; }; }",
    ),
    (
      r#"declare const key:string; const r:{[key:string]:"x"|"y"}={[key]:"x"}"#,
      r#"{ [key: string]: "x" | "y"; }"#,
    ),
    (
      r#"declare const key:string; const r=({[key]:"x"} satisfies {[key:string]:"x"|"y"})"#,
      r#"{ [x: string]: "x"; }"#,
    ),
    (
      r#"declare const s:unique symbol,key:symbol; const r={a:1,[s]:2,[key]:"x"}"#,
      "{ [x: symbol]: string | number; a: number; [s]: number; }",
    ),
    (
      "declare const key:string; const r=[{[key]:1}].map(x=>x)",
      "{ [x: string]: number; }[]",
    ),
    (
      r#"declare const key:string; const r=Object.values({[key]:1,a:"x"})"#,
      "(string | number)[]",
    ),
    (
      "declare const key:string; const r=Object.entries({[key]:1})",
      "[string, number][]",
    ),
    ("declare const key:string; const r=({[key]:1})[key]", "number"),
    (
      "declare const key:keyof any; const r={[key]:1}",
      "{ [x: string]: number; }",
    ),
    (
      "declare const key:never; const r={[key]:1,a:1}",
      "{ [x: number]: number; a: number; }",
    ),
    (
      r#"declare function f(...p:[...number[],string]):"E"; declare function f(...a:any[]):"G"; const r=[f(1,"x"),f("x",1),f("x"),f(1,2,"x"),f(),f(1),f("x","y")] as const"#,
      r#"readonly ["E", "G", "E", "E", "G", "G", "G"]"#,
    ),
    (
      r#"declare function f(...p:[...never[],string]):"E"; declare function f(...a:any[]):"G"; const r=[f("x"),f("x","y"),f(1,"x"),f()] as const"#,
      r#"readonly ["E", "G", "G", "G"]"#,
    ),
    (
      r#"declare function f(...p:[..."a"[],string]):"E"; declare function f(...a:any[]):"G"; const r=[f("a","x"),f("x","a"),f("a","a"),f("b","x"),f("x")] as const"#,
      r#"readonly ["E", "G", "E", "G", "E"]"#,
    ),
    (
      r#"declare function f(...p:[boolean,...number[],string]):"E"; declare function f(...a:any[]):"G"; const r=[f(true,"x"),f(true,1,"x"),f(true),f("x"),f(true,"x","x")] as const"#,
      r#"readonly ["E", "E", "G", "G", "G"]"#,
    ),
    (
      r#"declare function f(b:boolean,...p:[...number[],string]):"E"; declare function f(...a:any[]):"G"; const r=[f(true,"x"),f(true,1,"x"),f(true),f("x"),f(true,"x","x")] as const"#,
      r#"readonly ["E", "E", "G", "G", "G"]"#,
    ),
    (
      r#"declare function f(...p:[...number[],string,boolean]):"E"; declare function f(...a:any[]):"G"; const r=[f("x",true),f(1,"x",true),f(1,"x"),f(true),f(1,true,"x")] as const"#,
      r#"readonly ["E", "E", "G", "G", "G"]"#,
    ),
    (
      r#"declare function f(...p:[...{a:number}[],string]):"E"; declare function f(...a:any[]):"G"; const r=[f({a:1},"x"),f({b:1} as any as {b:1},"x"),f({a:1,b:2},"x")] as const"#,
      r#"readonly ["E", "G", "G"]"#,
    ),
    (
      r#"declare function f(...p:[...("a"|"b")[],"c"]):"E"; declare function f(...a:any[]):"G"; const r=[f("a","c"),f("c","a"),f("a","b","c"),f("c")] as const"#,
      r#"readonly ["E", "G", "E", "E"]"#,
    ),
    (
      r#"declare function f(...p:[...((x:number)=>void)[],string]):"E"; declare function f(...a:any[]):"G"; const r=[f((x:number)=>{},"x"),f("x",(x:number)=>{})] as const"#,
      r#"readonly ["E", "G"]"#,
    ),
    (
      r#"declare const l:number[]; declare function f(...p:[...number[],string]):"E"; declare function f(...a:any[]):"G"; const r=[f(...l,"x"),f(...l),f(...l,1),f(1,...l,"x")] as const"#,
      r#"readonly ["E", "G", "G", "E"]"#,
    ),
    (
      r#"declare const l:[1,"x"]; declare function f(...p:[...number[],string]):"E"; declare function f(...a:any[]):"G"; const r=[f(...l),f(...l,"x"),f(1,...l)] as const"#,
      r#"readonly ["E", "G", "E"]"#,
    ),
    (
      "type F=(...a:[...number[],string])=>void; const r=null! as Parameters<F>",
      "[...number[], string]",
    ),
    (
      "type F=(...a:[...number[],string])=>void; type P<T>=T extends (a:infer X,...b:infer Y)=>void?[X,Y]:0; const r=null! as P<F>",
      "0",
    ),
    (
      "type F=(...a:[boolean,...number[],string])=>void; type P<T>=T extends (a:infer X,...b:infer Y)=>void?[X,Y]:0; const r=null! as P<F>",
      "[boolean, [...number[], string]]",
    ),
    (
      r#"declare function f<T extends unknown[]>(...p:[...T,string]):T; declare function f(...a:any[]):"G"; const r=[f(1,2,"x"),f("x"),f(1)] as const"#,
      r#"readonly [[number, number], [], "G"]"#,
    ),
    (
      r#"declare function f(a:{length:"x"}|{q:1;[key:string]:unknown}):"E"; declare function f(...a:any[]):"G"; const r=f({length:"x"})"#,
      r#""E""#,
    ),
    (
      r#"declare function f(a:{l:"x"}|{q:1;[key:string]:unknown}):"E"; declare function f(...a:any[]):"G"; const r=f({l:"x"})"#,
      r#""E""#,
    ),
    (
      r#"declare function f(a:{l:"x"}|{[Symbol.iterator]:1;[key:string]:unknown}):"E"; declare function f(...a:any[]):"G"; const r=f({l:"x"})"#,
      r#""E""#,
    ),
    (
      r#"declare function f(a:{l:"x"}|{[Symbol.iterator]:1}):"E"; declare function f(...a:any[]):"G"; const r=f({l:"x"})"#,
      r#""E""#,
    ),
    (
      r#"declare function f(a:{l:"x"}|{q:1;[key:string]:unknown}):"E"; declare function f(...a:any[]):"G"; const r=f({l:"x",z:1})"#,
      r#""E""#,
    ),
    (
      r#"declare function f(a:{l:"x"}|{q:1;[key:string]:string|1}):"E"; declare function f(...a:any[]):"G"; const r=f({l:"x"})"#,
      r#""E""#,
    ),
    (
      r#"declare const sy:unique symbol, sy2:symbol, st:string; declare function f(a:{[sy]:{[key:string]:number}}):"E"; declare function f(...a:any[]):"G"; const r=f({[`b`]:(v:number)=>v,[st]:[1],[sy2]:undefined})"#,
      r#""G""#,
    ),
    (
      r#"declare const st:string, u2:"a"|"b"; declare function f(...p:[...string[],"a"]):"E"; declare function f(...a:any[]):"G"; const r=f(st,u2)"#,
      r#""G""#,
    ),
    (
      r#"declare const n:number, tu:[1,"a"]; declare function f(...p:[..."a"[],unknown,string]):"E"; declare function f(...a:any[]):"G"; const r=f({a:1},...tu,n)"#,
      r#""G""#,
    ),
    (
      r#"declare function f(...p:["a"|"b",string,...unknown[],{a:number}]):"E"; declare function f(...a:any[]):"G"; const r=f("a")"#,
      r#""G""#,
    ),
    (
      r#"declare function f(...p:[boolean,never,...unknown[],string]):"E"; declare function f(...a:any[]):"G"; const r=f("a")"#,
      r#""G""#,
    ),
    (
      r#"declare const sy2:symbol, st:string; declare function f(a:Function):"E"; declare function f(...a:any[]):"G"; const r=f({[sy2]:{},"d-e":[],[st]:1})"#,
      r#""G""#,
    ),
    (
      r#"declare const sy:unique symbol, n:number, u:"a"|"b", ob:{b:1}; declare function f(a:{"d-e":{name:{x?:number};a:string|number};1:string|number}):"E"; declare function f(...a:any[]):"G"; const r=f({then:sy,[n]:{[Symbol.iterator]:sy,...ob},[u]:{x:1,y:"z"}})"#,
      r#""G""#,
    ),
    (
      r#"declare function f(...p:[string,...unknown[],(x:number)=>void,never]):"E"; declare function f(...a:any[]):"G"; const r=f(1,{a:1,b:2},{a:1,b:2})"#,
      r#""G""#,
    ),
    (
      r#"declare const st:string, u:"a"|"b"; declare function f(a:{name:{name:object;"d-e"?:{[key:string]:number};a?:1};[Symbol.iterator]:number[]}):"E"; declare function f(...a:any[]):"G"; const r=f({[u]:null,["a"]:st,valueOf:{}})"#,
      r#""G""#,
    ),
    (
      r#"declare function f(...p:[never,{a:number},...string[],unknown]):"E"; declare function f(...a:any[]):"G"; const r=f((x:number)=>x)"#,
      r#""G""#,
    ),
    (
      r#"declare const n:number, ob:{b:1}; declare function f(a:{1?:{toString:object;[Symbol.iterator]:string};[key:`d${string}`]:string}):"E"; declare function f(...a:any[]):"G"; const r=f({hasOwnProperty:n,...ob,toString:(v:number)=>v})"#,
      r#""G""#,
    ),
    (
      r#"declare const n:number; declare function f(...p:[...((x:number)=>void)[],{a:number},string]):"E"; declare function f(...a:any[]):"G"; const r=f(true,n)"#,
      r#""G""#,
    ),
    (
      r#"declare function f(...p:[string,boolean,...unknown[],number,number]):"E"; declare function f(...a:any[]):"G"; const r=f()"#,
      r#""G""#,
    ),
    (
      r#"declare function f(...p:["a",...never[],"a"]):"E"; declare function f(...a:any[]):"G"; const r=f()"#,
      r#""G""#,
    ),
    (
      r#"declare const sy2:symbol, st:string; declare function f(a:{length:number[]}|{"d-e":{[key:string]:number}}):"E"; declare function f(...a:any[]):"G"; const r=f({[`b`]:{},[sy2]:{},[sy2]:{c:st}})"#,
      r#""G""#,
    ),
    (
      r#"declare const st:string, u:"a"|"b"; declare function f(a:{c:()=>unknown}):"E"; declare function f(...a:any[]):"G"; const r=f({[u]:st})"#,
      r#""G""#,
    ),
    (
      r#"declare const u2:"a"|"b"; declare function f(...p:[...((x:number)=>void)[],"a"|"b"]):"E"; declare function f(...a:any[]):"G"; const r=f({a:1,b:2},u2)"#,
      r#""G""#,
    ),
    (
      r#"declare function f(...p:[...number[],"a"|"b"]):"E"; declare function f(...a:any[]):"G"; const r=f({a:1,b:2},"a",{a:1})"#,
      r#""G""#,
    ),
    (
      r#"declare function f(...p:[...((x:number)=>void)[],never]):"E"; declare function f(...a:any[]):"G"; const r=f()"#,
      r#""G""#,
    ),
    (
      r#"declare const sy:unique symbol, u:"a"|"b"; declare function f(a:{[sy]?:{x:number;y?:string};toString:symbol}):"E"; declare function f(...a:any[]):"G"; const r=f({a:{},[u]:[1]})"#,
      r#""G""#,
    ),
    (
      r#"declare const n:number, nl:number[]; declare function f(...p:["a",...string[],number]):"E"; declare function f(...a:any[]):"G"; const r=f({a:1,b:2},n,...nl)"#,
      r#""G""#,
    ),
    (
      r#"declare function f(...p:[...never[],string,"a"]):"E"; declare function f(...a:any[]):"G"; const r=f()"#,
      r#""G""#,
    ),
    (
      r#"declare const tu:[1,"a"]; declare function f(...p:[boolean,string,...never[],"a",unknown]):"E"; declare function f(...a:any[]):"G"; const r=f(...tu,{a:1,b:2})"#,
      r#""G""#,
    ),
    (
      r#"declare const n:number, u:"a"|"b"; declare function f(a:{a:()=>unknown;"d-e":boolean}):"E"; declare function f(...a:any[]):"G"; const r=f({[u]:n,b:[1]})"#,
      r#""G""#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A method that the program reads keeps the type of its object for `this`.
#[test]
fn test_alias_keys_of_receivers_of_methods() {
  for (declarations, expected) in [
    (
      "type F1=(this:string)=>number; const r=null! as ThisParameterType<F1>",
      "string",
    ),
    (
      "type F1=(this:string)=>number; const r=null! as OmitThisParameter<F1>",
      "() => number",
    ),
    (
      "type F1=()=>number; const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[unknown, F1]",
    ),
    (
      "type F1=(this:never)=>number; const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[never, () => number]",
    ),
    (
      "type F1=(this:unknown)=>number; const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[unknown, F1]",
    ),
    (
      "type F1=(this:any)=>number; const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[any, F1]",
    ),
    (
      "type F1=(this:void)=>number; const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[void, () => number]",
    ),
    (
      "type F1=((this:never)=>1)&(()=>1); const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[never, () => 1]",
    ),
    (
      "type F1=(()=>1)&((this:string)=>2); const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[string, () => 2]",
    ),
    (
      "type F1=((this:string)=>1)|((this:number,a:1)=>2); const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[string | number, (() => 1) | ((a: 1) => 2)]",
    ),
    (
      "type F1=((this:string)=>1)|(()=>2); const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[unknown, F1]",
    ),
    (
      "type F1=(this:string,a:number,...b:boolean[])=>number; const r=null! as OmitThisParameter<F1>",
      "(a: number, ...b: boolean[]) => number",
    ),
    (
      "type F1=(this:string,a?:number)=>number; const r=null! as OmitThisParameter<F1>",
      "(a?: number | undefined) => number",
    ),
    (
      "type F1=<T>(this:T,a:T)=>T; const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[unknown, F1]",
    ),
    (
      "type F1=<T extends string>(this:T,a:T)=>T; const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[string, (a: string) => string]",
    ),
    (
      "type F1={(this:string):1;(this:number):2}; const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[number, () => 2]",
    ),
    (
      "type F1={(this:string):1;p:2}; const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[string, () => 1]",
    ),
    (
      "type F1={p:2}; const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[unknown, F1]",
    ),
    (
      "const r=null! as [ThisParameterType<string>,OmitThisParameter<string>]",
      "[unknown, string]",
    ),
    (
      "const r=null! as [ThisParameterType<any>,OmitThisParameter<any>]",
      "[unknown, any]",
    ),
    (
      "const r=null! as [ThisParameterType<never>,OmitThisParameter<never>]",
      "[never, never]",
    ),
    (
      "const r=null! as [ThisParameterType<unknown>,OmitThisParameter<unknown>]",
      "[unknown, unknown]",
    ),
    (
      r#"class C{m(this:C,a:1){}} const r=null! as [ThisParameterType<C["m"]>,OmitThisParameter<C["m"]>]"#,
      "[C, (a: 1) => void]",
    ),
    (
      "type F1=new()=>1; const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[unknown, F1]",
    ),
    (
      r#"type F1=(this:string)=>number; declare const f:F1; const r=f.bind("x")"#,
      "() => number",
    ),
    (
      "type F1=(()=>1)&((this:never)=>1); const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[unknown, F1]",
    ),
    (
      "type F1=((this:string)=>1)&((this:number)=>1); const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[number, () => 1]",
    ),
    (
      "type F1=((this:string)=>1)&((this:string)=>1); const r=null! as [ThisParameterType<F1>,OmitThisParameter<F1>]",
      "[string, () => 1]",
    ),
    (
      "type F1=((this:string,a:1)=>1)&((a?:1)=>1); const r=null! as [ThisParameterType<F1>,Parameters<F1>]",
      "[unknown, [a?: 1 | undefined]]",
    ),
    (
      "type F1=((this:string,...a:1[])=>1)&((...b:1[])=>1); const r=null! as [ThisParameterType<F1>,Parameters<F1>]",
      "[string, 1[]]",
    ),
    (
      "type F1=(<T>(this:string,a:T)=>T)&(<U>(a:U)=>U); const r=null! as [ThisParameterType<F1>,Parameters<F1>]",
      "[string, [a: unknown]]",
    ),
    (
      "type F1=((this:string)=>1)&(()=>1)&((this:number)=>1); const r=null! as [ThisParameterType<F1>]",
      "[number]",
    ),
    (
      "type F1=((this:string)=>any)&(()=>1); const r=null! as [ThisParameterType<F1>]",
      "[unknown]",
    ),
    (
      r#"type F1=((this:string)=>1)&(()=>1); declare const f:F1; const r=[1].map(()=>f.call("x"))"#,
      "1[]",
    ),
    (
      "interface I1{(this:string):1} interface I2{():1} const r=null! as ThisParameterType<I1&I2>",
      "string",
    ),
    (
      "interface I1{(this:string):1} interface I1{():1} const r=null! as ThisParameterType<I1>",
      "unknown",
    ),
    (
      "interface I1{(this:string):1} interface I2 extends I1{():1} const r=null! as ThisParameterType<I2>",
      "string",
    ),
    (
      "interface A1{m():this} interface B1 extends A1{y:string} declare const b:B1; const r=b.m",
      "() => B1",
    ),
    (
      "interface A1{m():this} interface B1 extends A1{y:string} declare const b:B1; const f=b.m; const r=f()",
      "B1",
    ),
    (
      "interface A1{m():this} interface B1 extends A1{y:string} declare const b:B1; const {m}=b; const r=m()",
      "B1",
    ),
    (
      "interface A1{m():this} interface B1 extends A1{y:string} declare const b:B1; const r=b.m.call(b)",
      "B1",
    ),
    (
      "interface A1{m():this} interface B1 extends A1{y:string} declare const b:B1; const r=b.m.apply(b,[])",
      "B1",
    ),
    (
      "interface A1{m():this} interface B1 extends A1{y:string} declare const b:B1; const r=b.m.bind(b)()",
      "B1",
    ),
    (
      "interface A1{m():this[]} interface B1 extends A1{y:string} declare const b:B1; const f=b.m; const r=f()",
      "B1[]",
    ),
    (
      "interface A1{m(x:this):void} interface B1 extends A1{y:string} declare const b:B1; const r=b.m",
      "(x: B1) => void",
    ),
    (
      "interface A1{m(x:this):void} interface B1 extends A1{y:string} declare const b:B1; const r=null! as Parameters<typeof b.m>",
      "[x: B1]",
    ),
    (
      "interface A1{m:()=>this} interface B1 extends A1{y:string} declare const b:B1; const f=b.m; const r=f()",
      "B1",
    ),
    (
      r#"class A1{m(){return this}} class B1 extends A1{y="a"} declare const b:B1; const f=b.m; const r=f()"#,
      "B1",
    ),
    (
      r#"class A1{m(){return this}} class B1 extends A1{y="a"} declare const b:B1; const r=b.m.call(b)"#,
      "B1",
    ),
    (
      r#"class A1{m(){return [this]}} class B1 extends A1{y="a"} declare const b:B1; const {m}=b; const r=m()"#,
      "B1[]",
    ),
    (
      r#"class A1{x=1;m(){return this};n(){const f=this.m; return f()}} class B1 extends A1{y="a"} declare const b:B1; const r=b.n()"#,
      "B1",
    ),
    (
      "interface A1{m<T>(x:T):[this,T]} interface B1 extends A1{y:string} declare const b:B1; const f=b.m; const r=f(1)",
      "[B1, number]",
    ),
    (
      "interface A1{m():this;m(x:1):this[]} interface B1 extends A1{y:string} declare const b:B1; const f=b.m; const r=[f(),f(1)] as const",
      "readonly [B1, B1[]]",
    ),
    (
      "interface A1{m():this} interface B1 extends A1{y:string} declare const b:B1; const r=[b].map(v=>v.m)[0]",
      "() => B1",
    ),
    (
      "interface A1{m():this} interface B1 extends A1{y:string} declare const b:B1; const o={m:b.m}; const r=o.m()",
      "B1",
    ),
    (
      "interface A1{m():this} interface B1 extends A1{y:string} declare const b:B1; const o={...b}; const r=o.m()",
      "B1",
    ),
    (
      "interface A1{m():this} interface B1 extends A1{y:string} declare const b:B1|undefined; const r=b?.m",
      "(() => B1) | undefined",
    ),
    (
      r#"interface A1{m():this} interface B1 extends A1{y:string} declare const b:B1; const r=b["m"]"#,
      "() => B1",
    ),
    (
      r#"interface A1{m():this} interface B1 extends A1{y:string} const r=null! as B1["m"]"#,
      "() => B1",
    ),
    (
      r#"interface A1{m():this} interface B1 extends A1{y:string} const r=null! as ReturnType<B1["m"]>"#,
      "B1",
    ),
    (
      "interface A1{m():this} interface B1 extends A1{y:string} declare const b:B1&{z:1}; const f=b.m; const r=f()",
      "B1 & { z: 1; }",
    ),
    (
      "interface A1{m():this} interface B1 extends A1{y:string} interface C1 extends A1{z:1} declare const b:B1|C1; const f=b.m; const r=f()",
      "B1 | C1",
    ),
    (
      "interface A1{m():this|null} interface B1 extends A1{y:string} declare const b:B1; const f=b.m; const r=f()",
      "B1 | null",
    ),
    (
      "class A1{static m<T>(this:new()=>T){return new this()}} class B1 extends A1{y=1} const r=B1.m()",
      "B1",
    ),
    (
      "class Q{a=1;w(){return this};static mk(){return new Q().w()}} const r=Q.mk().w",
      "() => Q",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// An argument for `keyof T`, for a mapped type or for an optional parameter, and calls in the arguments of another call.
#[test]
fn test_alias_keys_of_optional_and_mapped_arguments() {
  for (declarations, expected) in [
    (
      r#"declare function f<T extends object>(p:T,q:T&{}):T; const r=f({b:"x"},{b:1})"#,
      "{ b: string; } | { b: number; }",
    ),
    (
      r#"declare function f<T extends object>(p:T,q:T&{}):T; const r=f([],["x"])"#,
      "string[]",
    ),
    (
      r#"declare function f<T extends object>(p:T,q:T&{}):[T]; const r=f({b:"x"},{c:1})"#,
      "[{ b: string; c?: undefined; } | { c: number; b?: undefined; }]",
    ),
    (
      r#"declare function f<T extends {}>(p:T,q:T&{}):T; const r=f({b:"x"},{b:1})"#,
      "{ b: string; } | { b: number; }",
    ),
    (
      r#"declare function f<T>(p:T,q:T&{}):T; const r=f({b:"x"},{b:"y"})"#,
      "{ b: string; }",
    ),
    (
      r#"declare function f<T extends string>(p:T,q:T&{}):T; const r=f("a","b")"#,
      r#""b" | "a""#,
    ),
    (
      r#"declare function f<T extends string>(p:T,q:T&string):T; const r=f("a","b")"#,
      r#""b" | "a""#,
    ),
    (
      r#"declare function f<T extends "a"|"b">(p:T,q:T&string):T; const r=f("a","b")"#,
      r#""b" | "a""#,
    ),
    (
      r#"declare function f<T extends string|undefined>(p:T,q:T&{}):T; const r=f("a" as "a"|undefined,"a")"#,
      r#""a" | undefined"#,
    ),
    (
      r#"declare function f<T extends object>(q:T&{},p:T):T; const r=f({b:"x"},{b:1})"#,
      "{ b: string; } | { b: number; }",
    ),
    (
      r#"declare function f<T extends object>(p:T,q:T&{a?:1}):T; const r=f({b:"x"},{b:"y"})"#,
      "{ b: string; }",
    ),
    (
      r#"declare function f<T extends object|string>(p:T,q:T&{}):T; const r=f({b:"x"},{b:1})"#,
      "{ b: string; } | { b: number; }",
    ),
    (
      r#"declare function f<T extends object>(p:T,q:T&object):T; const r=f({b:"x"},{b:1})"#,
      "{ b: string; } | { b: number; }",
    ),
    (
      r#"declare function f<T extends unknown>(p:T,q:T&{}):T; const r=f({b:"x"},{b:"y"})"#,
      "{ b: string; }",
    ),
    (
      r#"type A<T extends string>=T&string; const r=null! as A<"x">"#,
      r#""x""#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:Partial<T>,q:T):T; const r=f([],g(["x"]))"#,
      "[string]",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:Partial<T>,q:T|Promise<T>):T; const r=f([],g(["x"]))"#,
      "[string]",
    ),
    (
      r#"declare function f<T>(p:Partial<T>,q:T|Promise<T>):T; const r=f([],Promise.resolve(["x"]))"#,
      "[string]",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:Partial<T>,q:T|undefined):T; const r=f([],g(["x"]))"#,
      "[string]",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:T,q:T|Promise<T>):T; const r=f([],g(["x"]))"#,
      "string[]",
    ),
    (
      "declare function g<T>(t:T):T; declare function f<T>(p:T,q:T|Promise<T>):T; const r=f([1] as [1],g([1]))",
      "[1]",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:Partial<T>,q:{v:T}):T; const r=f([],g({v:["x"]}))"#,
      "[string]",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:Partial<T>,q:T):T; const r=f([],g(g(["x"])))"#,
      "[string]",
    ),
    (
      r#"declare function g<T>(t:T):T[]; declare function f<T>(p:Partial<T>,q:T):T; const r=f([],g(["x"]))"#,
      "string[][]",
    ),
    (
      r#"declare function g<T>(t:T):{v:T}; declare function f<T>(p:Partial<T>,q:{v:T}):T; const r=f([],g(["x"]))"#,
      "[string]",
    ),
    ("declare function f<T>(k?:keyof T):T; const r=f(undefined)", "{}"),
    (
      "declare function f<T>(key:keyof T|undefined):T; const r=f(undefined)",
      "{}",
    ),
    ("declare function f<T>(key:keyof T|null):T; const r=f(null)", "{}"),
    (r#"declare function f<T>(k?:keyof T):T; const r=f("a")"#, "{ a: any; }"),
    ("declare function f<T>(k?:T):T; const r=f(undefined)", "undefined"),
    ("declare function f<T>(k?:T):[T]; const r=f(undefined)", "[undefined]"),
    (
      "declare function f<T>(k?:T):T; const r=f(undefined as undefined|1)",
      "1",
    ),
    (
      "declare function f<T>(k?:Partial<T>):T; const r=f(undefined)",
      "unknown",
    ),
    ("declare function f<T={d:1}>(k?:keyof T):T; const r=f(undefined)", "{}"),
    (
      r#"declare function f<T>(k?:keyof T,...m:(keyof T)[]):T; const r=f(undefined,"a")"#,
      "{ a: any; }",
    ),
    (
      r#"declare function f<T>(x:Partial<T>):T; const r=f("x").length"#,
      "number",
    ),
    (
      "declare function f<T>(x:Readonly<T>):T; const r=f(true)",
      "{ valueOf: () => boolean; }",
    ),
    (
      "declare function f<T>(x:Partial<T>):T; const r=f(new Date()).getTime()",
      "number",
    ),
    (
      r#"declare function f<T>(x:Partial<T>):T; const r=f(new Map([[1,"a"]])).get(1)"#,
      "string | undefined",
    ),
    ("declare function f<T>(x:Partial<T>):T; const r=f(null!)", "unknown"),
    ("declare function f<T>(x:Partial<T>):T; const r=f([1])", "[number]"),
    (
      "declare function f<T>(x:Partial<T>):T; class C{a=1;m(){return 1}} const r=f(new C())",
      "{ a: number; m: () => number; }",
    ),
    (
      "declare function f<T>(x:Readonly<T>):T; const r=f({a:1} as {readonly a:1,b?:2})",
      "{ a: 1; b?: 2 | undefined; }",
    ),
    (
      "declare function f<T>(x:{m:Partial<T>}):T; const r=f({m:{a:1}})",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:Partial<T>&{z:1}):T; const r=f({a:1,z:1})",
      "{ a: number; z: 1; }",
    ),
    (
      r#"declare function f<K extends string,V>(x:{[k in K]:V}):[K,V]; const r=f({a:1,b:"x"})"#,
      r#"["b" | "a", string | number]"#,
    ),
    ("declare function f<T>(k:T|undefined):[T]; const r=f(null)", "[null]"),
    (
      "declare function f<T>(k?:T|null):[T]; const r=f(undefined)",
      "[undefined]",
    ),
    (
      "declare function f<T>(k?:T|null):[T]; const r=f(undefined as undefined|null)",
      "[null | undefined]",
    ),
    (
      "declare function f<T>(k?:T[]|null):[T]; const r=f(undefined)",
      "[unknown]",
    ),
    (
      "declare function f<T>(k:{v?:T}):[T]; const r=f({v:undefined})",
      "[undefined]",
    ),
    (
      "declare function f<T>(k:{v?:keyof T}):T; const r=f({v:undefined})",
      "{}",
    ),
    (
      "declare function f<T>(k?:Partial<T>):[T]; const r=f(undefined as undefined|{a:1})",
      "[{ a: 1; }]",
    ),
    (
      "declare function f<T,K extends keyof T>(a:T,k?:K):K; const r=f({x:1},undefined)",
      r#""x""#,
    ),
    (
      r#"declare function f<T,K extends keyof T>(a:T,k?:K):T[K]; const r=f({x:1,y:"a"},"x")"#,
      "number",
    ),
    (
      r#"declare function f<T>(k:{v?:keyof T}):T; const r=f({v:"a"})"#,
      "{ a: any; }",
    ),
    (
      r#"declare function f<T>(k:{v:keyof T}):T; const r=f({v:"a"})"#,
      "{ a: any; }",
    ),
    (
      "declare function f<T>(k:{v:keyof T|undefined}):T; const r=f({v:undefined})",
      "{}",
    ),
    (
      r#"declare function f<T>(k:{v:keyof T|undefined}):T; const r=f({v:"a"})"#,
      "{ a: any; }",
    ),
    (
      "declare const o:{v:undefined}; declare function f<T>(k:{v?:keyof T}):T; const r=f(o)",
      "{}",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A call of one of several functions gives each argument to all of them.
#[test]
fn test_alias_keys_of_combined_functions() {
  for (declarations, expected) in [
    (r#"declare function f<T>(a:T&"x"):T; const r=f("x")"#, "unknown"),
    (r#"declare function f<T>(a:T&string):T; const r=f("x")"#, r#""x""#),
    (
      r#"declare function f<T>(a:T&string):T; const r=f("x" as string)"#,
      "unknown",
    ),
    ("declare function f<T>(a:T&{a:1}):T; const r=f({a:1})", "unknown"),
    (
      "declare function f<T>(a:T&{a:1}):T; const r=f(null! as {a:1})",
      "unknown",
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|((a:string)=>"x"); const r=f("x")"#,
      r#""x""#,
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|((a:string)=>"y"); const r=f("x")"#,
      r#""x" | "y""#,
    ),
    (
      r#"declare const f:(<T>(a:T)=>[T])|((a:string)=>"y"); const r=f("x")"#,
      r#""y" | ["x"]"#,
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|((a:"x")=>"x"); const r=f("x")"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|((a:unknown)=>"x"); const r=f("x")"#,
      r#""x""#,
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|((a:number|string)=>"x"); const r=f("x")"#,
      r#""x""#,
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|((a:number|string)=>"x"); const r=f("x" as string)"#,
      "string",
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|((a:string)=>"x")|((a:"x"|"y")=>1); const r=f("x")"#,
      r#""x" | 1"#,
    ),
    (
      r#"declare const f:((a:string)=>"q")|(<T>(a:T)=>T); const r=f("x")"#,
      r#""x" | "q""#,
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|((a:{a:1})=>"x"); const r=f({a:1})"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|((a:{a:number})=>"x"); const r=f({a:1})"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|((a:{a:number;b?:2})=>"x"); const r=f({a:1,b:2})"#,
      r#""x" | { a: number; b: 2; }"#,
    ),
    (
      r#"declare const f:(<T>(a:T[])=>T)|((a:number[])=>"x"); const r=f([1])"#,
      r#"number | "x""#,
    ),
    (
      r#"declare const f:(<T>(a:T[])=>T)|((a:(1|2)[])=>"x"); const r=f([1])"#,
      r#""x" | 1"#,
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|((a:number,b:string)=>"x"); const r=f(1,"q")"#,
      r#""x" | 1"#,
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|((...a:number[])=>"x"); const r=f(1)"#,
      r#""x" | 1"#,
    ),
    (
      r#"declare const f:(<T>(...a:T[])=>T)|((a:number)=>"x"); const r=f(1)"#,
      r#""x" | 1"#,
    ),
    (
      r#"declare const f:(<T extends string>(a:T)=>T)|((a:string)=>1); const r=f("x")"#,
      r#""x" | 1"#,
    ),
    (
      r#"declare const f:(<T extends string>(a:T)=>T)|((a:"x"|"y")=>1); const r=f("x")"#,
      r#""x" | 1"#,
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|(<U>(a:U)=>U[]); const r=f("x")"#,
      r#""x" | "x"[]"#,
    ),
    (
      r#"declare const f:(<T>(a:T)=>T)|(<U>(a:U)=>U); const r=f("x")"#,
      r#""x""#,
    ),
    (
      r#"declare const f:{(a:string):"s";(a:number):"n"}|((a:string)=>"q"); const r=f("x")"#,
      r#""q" | "s""#,
    ),
    (
      r#"declare const f:{(a:string):"s";(a:number):"n"}|((a:string|number)=>"q"); const r=f(1)"#,
      r#""q" | "n""#,
    ),
    (
      r#"declare const f:((a:{a:1})=>"q")|((a:{b:2})=>"t"); const r=f({a:1,b:2})"#,
      r#""q" | "t""#,
    ),
    (
      r#"declare const o:{m<T>(a:T):T}|{m(a:string):1}; const r=o.m("x")"#,
      r#""x" | 1"#,
    ),
    (
      r#"declare const f:(<T>(a:T)=>[T])|((a:number)=>"y"); const r=f(1)"#,
      r#""y" | [1]"#,
    ),
    (
      r#"declare const b:boolean; declare const f:(<T>(a:T)=>[T])|((a:string)=>"y"); const r=f(b?"x":"z")"#,
      r#""y" | [string]"#,
    ),
    (
      r#"declare const f:(<T>(a:T)=>[T])|((a:{x?:number})=>"y"); const r=f({x:1})"#,
      r#""y" | [{ x: number; }]"#,
    ),
    (
      r#"declare const f:(<T>(a:T)=>[T])|((a:string|number)=>"y"); const r=f("x")"#,
      r#""y" | [string]"#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The first overload that reads a function decides what its place says about the result.
#[test]
fn test_alias_keys_of_asked_functions() {
  for (declarations, expected) in [
    (
      r#"declare function f<T extends string>(p:T,q:T):"1"; declare function f<T,U>(p:T,q:U):[T,U]; const r=f(()=>"x",()=>"x")"#,
      "[() => string, () => string]",
    ),
    (
      r#"declare function f<T extends string>(p:T,q:T):"1"; declare function f<T,U>(p:T,q:U):[T,U]; const r=f(function(){return "x"},function(){return "x"})"#,
      r#"[() => "x", () => "x"]"#,
    ),
    (
      r#"declare function f<T extends string>(p:T):"1"; declare function f<T,U>(p:T):[T]; const r=f(()=>"x")"#,
      r#"[() => "x"]"#,
    ),
    (
      r#"declare function f<T>(p:T):[T]; const r=f(function(){return "x"})"#,
      r#"[() => "x"]"#,
    ),
    (
      r#"declare function f(p:"no",q:"no"):"1"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...p:any[]):"9"; const r=f(()=>1,()=>true)"#,
      r#""9""#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f(p:"no",q:()=>"x"):"1"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...p:any[]):"9"; const r=f(()=>g(()=>"x"),()=>{return "x"})"#,
      r#""9""#,
    ),
    (
      r#"declare const b:boolean; declare function f<T>(p:T,q:T[]):"1"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...p:any[]):"9"; const r=f(()=>{if(b)return "x";return "z"},()=>null)"#,
      r#"(() => "x" | "z") | null"#,
    ),
    (
      r#"declare const c:"x"; declare function f(p:()=>"a"|"q",q:"no"):"1"; declare function f<T>(p:T,q:T):T; declare function f(...p:any[]):"9"; const r=f(function(){return "x"},()=>c)"#,
      r#"() => "x""#,
    ),
    (
      r#"declare function f(p:()=>unknown,q:()=>unknown,z:1):"1"; declare function f<T>(p:()=>T,q:()=>T):[T]; declare function f(...p:any[]):"9"; const r=f(async()=>"x",()=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare const b:boolean; declare function f(p:"no",q:"no"):"1"; declare function f<T>(p:T,q:T|(()=>T)):T; const r=f(()=>{if(b)return "x";return "z"},()=>null)"#,
      r#"(() => "x" | "z") | null"#,
    ),
    (
      r#"declare function f(p:"no",q:"no"):"1"; declare function f<T>(p:()=>T,q:()=>T):T; declare function f(...p:any[]):"9"; const r=f((a?:number)=>"x",()=>1)"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T extends string>(p:T,q:T):"1"; declare function f<T extends ()=>unknown>(p:T,q:T):T; declare function f(...p:any[]):"9"; const r=f(()=>()=>"x",()=>()=>"x")"#,
      "() => () => string",
    ),
    (
      r#"declare function f<T>(p:T,q:T[]):"1"; declare function f(p:()=>"x"|"z"|"y",q:()=>unknown):"E"; declare function f(...p:any[]):"9"; const r=f((a?:number)=>"x",()=>()=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare const b:boolean; declare function g<T>(t:T):T; declare function f<T extends ()=>unknown>(p:T,q:T):T; const r=f(function(){return "x"},()=>g(b?"x":"z"))"#,
      r#"() => "x" | "z""#,
    ),
    (
      r#"declare const b:boolean; declare function f<T extends string>(p:T,q:T):"1"; declare function f<T>(p:()=>T,q:()=>T):T; declare function f(...p:any[]):"9"; const r=f(()=>{if(b)return "x";return "z"},(a?:number)=>"x")"#,
      "string",
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:()=>T,q:()=>T):[T]; declare function f(...p:any[]):"9"; const r=f(()=>c as "x",()=>"x")"#,
      "[string]",
    ),
    (
      r#"declare function f<T>(p:()=>T,q:()=>T):T; declare function f(...p:any[]):"9"; const r=f(function(){return "x"},()=>true)"#,
      r#""9""#,
    ),
    (
      r#"declare const b:boolean; declare function g<T>(t:T):T; declare function f<T>(p:T,q:T[]):"1"; declare function f<T extends ()=>unknown>(p:T,q:T):T; const r=f(()=>g(b?"x":"z"),()=>g("x"))"#,
      "() => string",
    ),
    (
      r#"declare const b:boolean; declare function f<T>(p:T,q:"no"):"1"; declare function f<T>(p:()=>T,q:()=>T):T; const r=f(function(){return "x"},()=>b?"x":"z")"#,
      "string",
    ),
    (
      r#"declare const c:"x"; declare function f(p:string):"1"; declare function f<T>(p:()=>T,q:()=>T):[T]; declare function f(...p:any[]):"9"; const r=f(()=>c as "x",()=>true)"#,
      r#""9""#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:T,q:(v:T)=>"no"):"1"; declare function f<T>(p:T|T[],q:T):T; declare function f(...p:any[]):"9"; const r=f(function(){return "x"},()=>c as "x")"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const b:boolean; declare function f(p:"no",q:()=>"x"):"1"; declare function f<T>(p:T,q:T):[T]; declare function f(...p:any[]):"9"; const r=f(function(){return "x"},()=>{if(b)return "x";return "z"})"#,
      r#"[() => "x" | "z"]"#,
    ),
    (
      r#"declare const b:boolean; declare function f(p:"no",q:"no"):"1"; declare function f<T>(p:()=>T,q:()=>T):[T]; declare function f(...p:any[]):"9"; const r=f(()=>b?"x":"z",function(){return "x"})"#,
      "[string]",
    ),
    (
      r#"declare function f(p:"no",q:()=>"x"):"1"; declare function f<T>(p:()=>T,q:()=>T):[T]; declare function f(...p:any[]):"9"; const r=f(async()=>"x",async()=>"x")"#,
      "[Promise<string>]",
    ),
    (
      r#"declare function f<T extends string>(p:T,q:T):"1"; declare function f<T,U>(p:T,q:U):[T,U]; declare function f(...p:any[]):"9"; const r=f(()=>true,()=>true)"#,
      "[() => boolean, () => boolean]",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f(p:"no",q:"no"):"1"; declare function f<T>(p:()=>T,q:()=>T):[T]; declare function f(...p:any[]):"9"; const r=f(()=>[g("x")],()=>null)"#,
      "[string[] | null]",
    ),
    (
      r#"declare const c:"x"; declare function g<T>(t:T):T; declare function f<T>(p:T,q:"no"):"1"; declare function f<T>(p:()=>T,q:()=>T):[T]; const r=f(()=>g("x"),()=>c as "x")"#,
      "[string]",
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...p:any[]):"9"; const r=f(()=>c,()=>{return "x"})"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const h:()=>"x"; declare function f(p:string):"1"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...p:any[]):"9"; const r=f(h,()=>{return "x"})"#,
      r#"() => "x""#,
    ),
    (
      r#"declare function f<T>(p:()=>T,q:"no"):"1"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...p:any[]):"9"; const r=f(()=>true,()=>true)"#,
      "() => boolean",
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:()=>T,q:"no"):"1"; declare function f<T>(p:T|T[],q:T):T; declare function f(...p:any[]):"9"; const r=f(()=>c,()=>{return "x"})"#,
      "() => string",
    ),
    (
      r#"declare function f(p:()=>"a"|"q",q:"no"):"1"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...p:any[]):"9"; const r=f(():"x"=>"x",()=>1)"#,
      r#""9""#,
    ),
    (
      r#"declare function f(p:unknown,q:()=>1):"1"; declare function f(p:()=>"x"|"z"|"y",q:()=>unknown):"E"; declare function f(...p:any[]):"9"; const r=f(()=>{return "x"},async()=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare function f(p:"no",q:"no"):"1"; declare function f<T>(p:()=>T,q:()=>T):[T]; declare function f(...p:any[]):"9"; const r=f(()=>true,(a?:number)=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare const b:boolean; declare function f(p:()=>"a"|"q",q:"no"):"1"; declare function f<T>(p:{a:T},q:{a:T}):T; declare function f(...p:any[]):"9"; const r=f({a:function(){return "x"}},{a:()=>b?"x":"z"})"#,
      r#"() => "x" | "z""#,
    ),
    (
      r#"declare const b:boolean; declare function f<T>(p:T,q:T[]):"1"; declare function f<T>(p:T,q:T|(()=>T)):T; const r=f(()=>{if(b)return "x";return "z"},()=>null)"#,
      r#"(() => "x" | "z") | null"#,
    ),
    (
      r#"declare function f<T>(p:()=>T,q:()=>T):[T]; declare function f(...p:any[]):"9"; const r=f(()=>"x",()=>null)"#,
      "[string | null]",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:()=>T,q:"no"):"1"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...p:any[]):"9"; const r=f(()=>g("x"),()=>{return "x"})"#,
      "() => string",
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:()=>T,q:()=>T):[T]; declare function f(...p:any[]):"9"; const r=f(()=>c,()=>null)"#,
      r#"["x" | null]"#,
    ),
    (
      r#"declare const h:()=>"x"; declare function g<T>(t:T):T; declare function f<T extends string>(p:T,q:T):"1"; declare function f<T>(p:T,q:T):T; declare function f(...p:any[]):"9"; const r=f(h,()=>g("x"))"#,
      "() => string",
    ),
    (
      r#"declare function f(p:()=>"a"|"q",q:"no"):"1"; declare function f<T>(p:T,q:T|(()=>T)):T; const r=f(()=>{return "x"},()=>"x")"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const b:boolean; declare function f(p:()=>1,q:"no"):"1"; declare function f<T>(p:()=>T,q:()=>T):T; declare function f(...p:any[]):"9"; const r=f(function(){return "x"},()=>b?"x":"z")"#,
      "string",
    ),
    (
      r#"declare const b:boolean; declare function f<T>(p:()=>T,q:"no"):"1"; declare function f<T>(p:T|T[],q:T):T; declare function f(...p:any[]):"9"; const r=f(()=>b?"x":"z",()=>"x")"#,
      "() => string",
    ),
    (
      r#"declare const h:()=>"x"; declare function g<T>(t:T):T; declare function f(p:string):"1"; declare function f<T>(p:()=>T,q:()=>T):T; const r=f(h,()=>g("x"))"#,
      r#""x""#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The body of a generic function calls other ones with its own type parameters.
#[test]
fn test_alias_keys_of_generic_bodies() {
  for (declarations, expected) in [
    ("function f<T>(x:T[]){return x.map(y=>y)} const r=f([1])", "number[]"),
    ("function f<T>(x:T[]){return x.filter(y=>y)} const r=f([1])", "number[]"),
    (r#"const f=<T,>(x:T[])=>x.map(y=>y); const r=f(["a"])"#, "string[]"),
    (
      "function f<T>(x:T[],i:T){return x.reduce((a,b)=>b,i)} const r=f([1],2)",
      "number",
    ),
    (
      "function f<T>(x:Set<T>){return Array.from(x)} const r=f(new Set([1]))",
      "number[]",
    ),
    ("function f<T>(x:T){return [x].map(y=>y)} const r=f(1)", "number[]"),
    (
      "declare function m<T,U>(x:T[],g:(t:T)=>U):U[]; function f<T>(x:T[]){return m(x,y=>y)} const r=f([1])",
      "number[]",
    ),
    (
      "declare function m<A,U>(x:A[],g:(t:A)=>U):U[]; function f<T>(x:T[]){return m(x,y=>y)} const r=f([1])",
      "number[]",
    ),
    (
      "declare function m<A,U>(x:A[],g:(t:A)=>U):U[]; function f<T>(x:T[]){return m(x,(y:T)=>y)} const r=f([1])",
      "number[]",
    ),
    (
      "declare function m<A,U>(x:A[],g:(t:A)=>U):U[]; function f<T>(x:T[]){return m(x,function(y){return y})} const r=f([1])",
      "number[]",
    ),
    (
      "function f<T>(x:T[]){return x.map(y=>[y,1] as const)} const r=f([1])",
      "(readonly [number, 1])[]",
    ),
    ("function f<T>(x:T[]){return x.forEach(y=>y)} const r=f([1])", "void"),
    (
      "function f<T>(x:Promise<T>){return x.then(y=>y)} const r=f(Promise.resolve(1))",
      "Promise<number>",
    ),
    (
      "function f<T>(x:Promise<T>){return x.then(y=>[y])} const r=f(Promise.resolve(1))",
      "Promise<number[]>",
    ),
    (
      "declare function g<T>(t:T):T; declare function f<T>(p:Partial<T>):T; const r=f(g([1]))",
      "number[]",
    ),
    ("declare function f<T>(p:Partial<T>|null):T; const r=f([1])", "[number]"),
    (
      "declare function g<T>(t:T):T; declare function f<T>(p:Partial<T>|null):T; const r=f(g({a:1}))",
      "{ a: number; }",
    ),
    (
      "declare function g<T>(t:T):T; declare function f<T>(p:T|null):T; const r=f(g([1]))",
      "number[]",
    ),
    (
      "function f<T>(x:T[]){return x.flatMap(y=>y!)} const r=f([1])",
      "number[]",
    ),
    (
      "function f<T>(x:T[]){return x.flatMap(y=>y)} const r=f([1])",
      "number[]",
    ),
    ("function f<T>(x:T[]){return x.map(y=>y??1)} const r=f([1])", "number[]"),
    (
      r#"function f<T extends string[]>(x:T[]){return x.flatMap(y=>y)} const r=f([["a"]])"#,
      "string[]",
    ),
    (
      r#"function f<T extends string>(x:T[]){return x.flatMap(y=>y)} const r=f(["a"])"#,
      r#""a"[]"#,
    ),
    (
      r#"declare function u<A>(x:{a:A}):A; function f<T extends {a:string}>(x:T){return u(x)} const r=f({a:"x"})"#,
      "string",
    ),
    (
      r#"declare function u<A>(x:{a:A}|null):A; function f<T extends {a:string}>(x:T|null){return u(x)} const r=f({a:"x"})"#,
      "string",
    ),
    (
      "declare function u<A>(x:A[]):A; function f<T extends number[]>(x:T){return u(x)} const r=f([1])",
      "number",
    ),
    (
      "declare function u<A>(x:()=>A):A; function f<T extends ()=>number>(x:T){return u(x)} const r=f(()=>1)",
      "number",
    ),
    (
      r#"declare function u<A>(x:Iterable<A>):A; function f<T extends Set<string>>(x:T){return u(x)} const r=f(new Set(["a"]))"#,
      "string",
    ),
    (
      "declare function u<A>(x:A|A[]):A; function f<T>(x:T){return u(x)} const r=f(1)",
      "1",
    ),
    (
      "declare function u<A>(x:A|A[]):A; function f<T extends number>(x:T){return u(x)} const r=f(1)",
      "1",
    ),
    (
      "declare function u<A>(x:A|A[]):A; function f<T extends number[]>(x:T){return u(x)} const r=f([1])",
      "number",
    ),
    (
      "declare function u<A>(x:A|(()=>A)):A; function f<T>(x:T){return u(x)} const r=f(1)",
      "1",
    ),
    (
      "declare function u<A>(x:Promise<A>|A):A; function f<T>(x:T){return u(x)} const r=f(1)",
      "1",
    ),
    (
      r#"declare function m1<T,U>(x:T[],g:(t:T)=>U):U[]; class C{static m<T extends object>(x:T){return m1([x],async y=>y)}} const r=C.m({a:"x"})"#,
      "Promise<{ a: string; }>[]",
    ),
    (
      r#"declare function m3<A>(g:(t:A)=>A,x:A):A; function f<T>(x:T){const z=m3(y=>y,x);return z} const r=f("a")"#,
      r#""a""#,
    ),
    (
      r#"declare function m3<A>(g:(t:A)=>A,x:A):A; function f<T extends {a:string}>(x:T){const z=m3(y=>y,x);return z} const r=f({a:"x"})"#,
      "{ a: string; }",
    ),
    (
      "function f<T>(x:T){return {r:Promise.resolve(1).then(()=>x)}} const r=f(1).r",
      "Promise<number>",
    ),
    (
      r#"declare function m1<T,U>(x:T[],g:(t:T)=>U):U[]; function f<T extends string|number>(x:T[]){const z=m1(x,y=>y??1);return z} const r=f(["a"])"#,
      r#""a"[]"#,
    ),
    (
      r#"declare function m1<T,U>(x:T[],g:(t:T)=>U):U[]; const f=<T,>(x:T)=>m1([x],y=>[y,1] as const); const r=f("a")"#,
      "(readonly [string, 1])[]",
    ),
    (
      r#"declare function m2<A,B>(x:A,g:(t:A,i:number)=>B):B; function f<T>(x:T){return m2(x,y=>()=>y)} const r=f({a:"x"})"#,
      "() => { a: string; }",
    ),
    (
      r#"declare const b:boolean,ns:number[],st:Set<number>,mp:Map<string,number>; function f<T>(x:T[]){return x.flatMap(y=>b?y:null)} const r=f([1,"a"])"#,
      "(string | number | null)[]",
    ),
    (
      r#"declare function m2<A,B>(x:A,g:(t:A,i:number)=>B):B; function f<T>(x:T){const z=m2(x,y=>()=>y);return z} const r=f({a:"x"})"#,
      "() => { a: string; }",
    ),
    (
      r#"declare function m3<A>(g:(t:A)=>A,x:A):A; class C{static m<T extends string>(x:T){return m3(y=>y,x)}} const r=C.m("a")"#,
      r#""a""#,
    ),
    (
      r#"declare function m3<A>(g:(t:A)=>A,x:A):A; function f<T>(x:T){return m3(y=>y,x)} const r=f({a:"x"})"#,
      "{ a: string; }",
    ),
    (
      r#"declare function m1<T,U>(x:T[],g:(t:T)=>U):U[]; declare function id<Q>(q:Q):Q; function f<T>(x:T[]){return {r:m1(x,y=>id(y))}} const r=f(["a"]).r"#,
      "string[]",
    ),
    (
      r#"declare function m1<T,U>(x:T[],g:(t:T)=>U):U[]; function f<T>(x:T[]){return m1(x,y=>()=>y)} const r=f([1,"a"])"#,
      "(() => string | number)[]",
    ),
    (
      "declare function m3<A>(g:(t:A)=>A,x:A):A; function f<T>(x:T){return m3(y=>y,x)} const r=f(1)",
      "1",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// An overload that takes a function as its own type argument says nothing about its result, whatever the next arguments are.
#[test]
fn test_alias_keys_of_rejected_overloads() {
  for (declarations, expected) in [
    (
      r#"declare function f<T extends ()=>unknown>(p:T,q:T):T; const r=f(()=>"x",()=>"x")"#,
      "() => string",
    ),
    (
      "declare function f<T extends ()=>unknown>(p:T):T; const r=f(()=>1)",
      "() => number",
    ),
    (
      r#"declare function f<T extends ()=>unknown>(p:T,q:T):T; declare function f(...p:any[]):"9"; const r=f(()=>true,():"x"=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p:T,q:T):T; declare function f(...p:any[]):"9"; const r=f(()=>1,()=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T extends (n:number)=>unknown>(p:T,q:T):T; declare function f(...p:any[]):"9"; const r=f((n)=>n,(n)=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"1"; declare function f<T extends ()=>unknown>(p:T,q:T):T; declare const h:()=>"x"; const r=f(()=>"x",h)"#,
      "() => string",
    ),
    (
      r#"declare function f(p:"no",q:"no"):"1"; declare function f<T extends ()=>unknown>(p:T,q:T):T; const r=f(()=>"x",():"x"=>"x")"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"1"; declare function f<T extends ()=>unknown>(p:T,q?:T|1):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T):"1"; declare function f<T extends ()=>unknown>(p:T,q?:T|1):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"1"; declare function f<T extends ()=>string>(p:T,q?:T|1):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"1"; declare function f<T extends ()=>string>(p:T,q:1):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f(p:"no"):"1"; declare function f<T extends ()=>unknown>(p:T,q:number):T; const r=f(()=>"x",null! as any)"#,
      "() => string",
    ),
    (
      r#"declare function f<T extends ()=>unknown>(p:T,q:{a?:1}):T; declare function f(p:"no",q:1):"1"; const r=f(()=>"x",{})"#,
      "() => string",
    ),
    (
      r#"declare function f<T extends ()=>unknown>(q:"no",p:T):"1"; declare function f<T extends ()=>unknown>(q:1,p:T):T; const r=f(1,()=>"x")"#,
      "() => string",
    ),
    (
      r#"declare function f<T extends ()=>unknown>(p:T,q:"no"):"1"; declare function f<T extends ()=>unknown>(p:T,q:1):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"1"; declare function f<T extends {a():unknown}>(p:T,q:1):T; const r=f({a:()=>"x"},1)"#,
      "{ a: () => string; }",
    ),
    (
      r#"declare function f(p:1,q:"no"):"1"; declare function f<T extends (()=>unknown)[]>(p:T,q:1):T; const r=f([()=>"x"],1)"#,
      "(() => string)[]",
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"1"; declare function f(p:()=>"x",q:1):"2"; declare function f(p:any,q:1):"3"; const r=f(()=>"x",1)"#,
      r#""3""#,
    ),
    (
      r#"declare function f<T>(p:T,q:NoInfer<T>):"1"; declare function f<T extends ()=>unknown>(p:T,q:1):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"1"; declare function f(p:()=>unknown,q:1):"2"; const r=f(()=>"x",1)"#,
      r#""2""#,
    ),
    (
      r#"declare function f<T extends ()=>unknown>(p:T,q:1):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f(p:"no",q:"no"):"1"; declare function f<T extends ()=>unknown>(p:T,q:unknown):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"1"; declare function f<T extends ()=>unknown>(p:T,q:unknown):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"1"; declare function f<T extends ()=>unknown>(p:T,q:1):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"1"; declare function f<T>(p:T,q:unknown):T; const r=f(()=>"x",1)"#,
      r#"() => "x""#,
    ),
    ("declare function f<T>(p:T,q:T|(()=>T)):T; const r=f(1,()=>1)", "number"),
    (r#"declare function f<T>(p:T|(()=>T)):T; const r=f(()=>"x")"#, "string"),
    (
      "declare function f<T>(p:()=>T,q:T):T; const r=f(()=>()=>1,()=>1)",
      "() => number",
    ),
    (
      r#"declare function f<T>(p:()=>T,q:T):[T]; const r=f(()=>"x","z")"#,
      "[string]",
    ),
    (
      r#"declare function f(p:()=>1,q:1):"1"; declare function f<T,U>(p:T,q:U):[T,U]; const r=f(()=>"x",()=>"x")"#,
      r#"[() => string, () => "x"]"#,
    ),
    (
      r#"declare const c:"x",b:boolean; declare function f<T extends ()=>unknown>(p:T,q:T):T; const r=f(()=>b?"x":"z",()=>"x")"#,
      r#"() => "x" | "z""#,
    ),
    (
      r#"declare const c:"x",b:boolean; declare function f<T extends ()=>unknown>(p:T,q:T):T; declare function f(...p:any[]):"9"; const r=f(()=>"x",()=>b?"x":"z")"#,
      "() => string",
    ),
    (
      r#"declare const c:"x",b:boolean; declare function f<T extends ()=>string>(p:T,q:T):T; declare function f(...p:any[]):"9"; const r=f(()=>b?"x":"z",()=>"x")"#,
      r#"() => "x" | "z""#,
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"1"; declare function f<T>(p:()=>T,q:1):[T]; const r=f(()=>"x",1)"#,
      "[string]",
    ),
    (
      r#"declare function f<T>(p:T,q:T[]):"1"; declare function f<T extends ()=>unknown>(p:T,q:unknown):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:T[]):"1"; declare function f<T extends ()=>unknown>(p:T,q?:T|1):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T|1,q:"no"):"1"; declare function f<T extends ()=>unknown>(p:T,q:unknown):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T|1,q:"no"):"1"; declare function f<T extends ()=>unknown>(p:T,q?:T|1):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T|1,q:"no"):"1"; declare function f<T extends ()=>string>(p:T,q:1):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T|1,q:"no"):"1"; declare function f<T>(p:()=>T,q:1):[T]; const r=f(()=>"x",1)"#,
      "[string]",
    ),
    (
      r#"declare function f<T>(p:T|T[],q:"no"):"1"; declare function f<T extends ()=>unknown>(p:T,q:unknown):T; const r=f(()=>"x",1)"#,
      "() => string",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The type `X` comes from another file, so nothing tells what it is. The answer is `None` unless it is the same for all types
/// that `X` can be.
#[test]
fn test_alias_keys_of_imported_types() {
  for (declarations, source, target, expected) in [
    (
      "declare const xs:X[]; const r=xs.filter(y=>y)",
      "typeof r",
      "any[]",
      Some(true),
    ),
    (
      "declare const xs:X[]; const r=xs.filter(y=>1)",
      "typeof r",
      "boolean",
      Some(false),
    ),
    (
      r#"declare const xs:X[]; const r=xs.map(y=>"a")"#,
      "typeof r",
      "string[]",
      Some(true),
    ),
    (
      "declare const xs:X[]; const r=Array.from(xs)",
      "typeof r",
      "any[]",
      Some(true),
    ),
    (
      "declare const xs:X[]; const r=Array.from(xs,y=>1)",
      "typeof r",
      "number[]",
      Some(true),
    ),
    (
      r#"declare const xs:X[]; const r=Array.from(xs,y=>"a")"#,
      "typeof r",
      "number[]",
      Some(false),
    ),
    (
      r#"declare const xs:Set<X>; const r=Array.from(xs,()=>"a")"#,
      "typeof r",
      "string[]",
      Some(true),
    ),
    (
      "declare const xs:readonly X[]; const r=xs.filter(y=>y)",
      "typeof r",
      "any[]",
      Some(true),
    ),
    (
      "declare const xs:X[]; const r=xs.filter(y=>y)",
      "typeof r",
      "string[]",
      None,
    ),
    (
      "declare const xs:X[]; const r=xs.map(String)",
      "typeof r",
      "string[]",
      Some(true),
    ),
    (
      r#"declare const key:string,n:X; const r={a:1,[key]:"x",[n]:true}"#,
      "typeof r",
      "{a:unknown}",
      None,
    ),
    (
      r#"declare const key:string,n:X; const r={a:1,[n]:true,[key]:"x"}"#,
      "typeof r",
      "{a:unknown}",
      None,
    ),
    (
      "declare const n:X; const r={[n]:true,a:1}",
      "typeof r",
      "{a:unknown}",
      Some(true),
    ),
    (
      r#"declare const key:string,n:X; const r={[key]:"x",[n]:1}"#,
      "typeof r",
      "object",
      Some(true),
    ),
    (
      r#"type U={t:X,v:"1"}|{t:"z",v:"2"}; function f(a:U){if(a.t==="x")return a.v;throw 1}"#,
      "ReturnType<typeof f>",
      r#""1""#,
      None,
    ),
    (
      r#"type U={t:X,v:"1"}|{t:"z",v:"2"}; function f(a:U){if(a.t==="z")return a.v;throw 1}"#,
      "ReturnType<typeof f>",
      r#""2""#,
      None,
    ),
    (
      r#"type U={t:X,v:"1"}|{t:"z",v:"2"}; function f(a:U){switch(a.t){case "x":return a.v;case "z":return a.v}}"#,
      "ReturnType<typeof f>",
      r#""1"|"2""#,
      None,
    ),
    (
      r#"type U={t:X,v:"1"}|{t:"z",v:"2"}; function f(a:U){if(a.t)return a.v;throw 1}"#,
      "ReturnType<typeof f>",
      r#""1""#,
      None,
    ),
    (
      r#"type U={t:X,v:"1"}|{t:"z",v:"2"}; function f(a:U){if(typeof a.t==="string")return a.v;throw 1}"#,
      "ReturnType<typeof f>",
      r#""1""#,
      None,
    ),
    (
      r#"type U={t:X,v:"1"}|{t:"z",v:"2"}; function f({t,v}:U){if(t==="x")return v;throw 1}"#,
      "ReturnType<typeof f>",
      r#""1""#,
      None,
    ),
    (
      r#"type U={t:X,v:"1"}|{t:"z",v:"2"}; const r=([] as U[]).filter(a=>a.t==="x")"#,
      "typeof r",
      r#"{v:"1"}[]"#,
      None,
    ),
    (
      r#"type U={t:"y",s:X,v:"1"}|{t:"z",s:X,v:"2"}; function f(a:U){if(a.t==="z")return a.v;throw 1}"#,
      "ReturnType<typeof f>",
      r#""2""#,
      Some(true),
    ),
    (
      r#"function f(a:X|"z"[]){return Array.isArray(a)?a[0]:"z" as const}"#,
      "ReturnType<typeof f>",
      r#""z""#,
      None,
    ),
    (
      r#"declare function s(x:unknown):x is string; function f(x:X|1){return s(x)?x:"q" as const}"#,
      "ReturnType<typeof f>",
      r#""x"|"q""#,
      None,
    ),
    (
      "function f(x:X){if(x instanceof Date)return x;throw 1}",
      "ReturnType<typeof f>",
      "{own:1}",
      None,
    ),
    (
      r#"const c="x"; function f(a:X|1){if(a==c)return a;throw 1}"#,
      "ReturnType<typeof f>",
      r#""x""#,
      None,
    ),
    (
      r#"declare function f<T>(x:{[k:X]:T}):T; const r=f({a:"x" as const})"#,
      "typeof r",
      "string",
      None,
    ),
    (
      "type R={a:1,b:2} extends {[k:X]:infer V}?V:never",
      "[R]",
      "[number]",
      None,
    ),
    (r#"declare const m:{[k:X]:1}; const r=m["a"]"#, "typeof r", "1", None),
    (
      r#"declare function f<T extends string>(p:Record<X,T>):T; declare const b:boolean; const r=f({a:b?"x":"z"})"#,
      "typeof r",
      r#""x"|"z""#,
      None,
    ),
    (
      r#"const h={a:new Set(["x"])} satisfies {a:Set<X>}"#,
      r#"(typeof h)["a"]"#,
      r#"Set<"x">"#,
      None,
    ),
    (
      r#"const h={a:new Set(["x"])} satisfies {a:Set<X>}"#,
      r#"(typeof h)["a"]"#,
      "Set<string>",
      None,
    ),
    (
      r#"const h={a:new Map([["k","x"]])} satisfies {a:Map<string,X>}"#,
      r#"(typeof h)["a"]"#,
      r#"Map<string,"x">"#,
      None,
    ),
    (
      r#"const h={a:Promise.resolve("x")} satisfies {a:Promise<X>}"#,
      r#"(typeof h)["a"]"#,
      r#"Promise<"x">"#,
      None,
    ),
    (
      r#"declare function id<T>(t:T):T; const h={a:id({k:"x"})} satisfies {a:X}"#,
      r#"(typeof h)["a"]["k"]"#,
      r#""x""#,
      None,
    ),
    (
      r#"const f=(()=>["x"]) satisfies ()=>X"#,
      "ReturnType<typeof f>",
      r#"["x"]"#,
      None,
    ),
    (
      r#"const h={a:["x"]} satisfies {a:X}"#,
      r#"(typeof h)["a"]"#,
      r#"["x"]"#,
      None,
    ),
    (
      "declare const n:number[]; const h={a:n} satisfies {a:X}",
      r#"(typeof h)["a"]"#,
      "number[]",
      Some(true),
    ),
    (
      "interface I1{(this:string):X} interface I2{():1} type R=ThisParameterType<I1&I2>",
      "R",
      "string",
      None,
    ),
    (
      "interface I1{(this:string):X} interface I2{(this:string):1} type R=ThisParameterType<I1&I2>",
      "R",
      "string",
      Some(true),
    ),
    (
      "interface I1{():X} interface I2{():1} declare const f:I2&I1; const r=f()",
      "typeof r",
      "1",
      Some(true),
    ),
  ] {
    let js = export(
      &format!(
        "import {{X}} from 'x'; {declarations}; declare const k: ({source}) extends {target} ? 'x' : 'z'; class F {{static [k]() {{}}}}"
      ),
      "x",
    );
    assert!(!js.starts_with("error"), "{js}");
    let answer = (!js.contains("_own")).then(|| js.contains("module.exports"));
    assert_eq!(answer, expected, "{declarations} {source} | {target}\n{js}");
  }
}

/// The members of a generic class without a written type have the type arguments of the object.
#[test]
fn test_alias_keys_of_generic_classes() {
  for (declarations, expected) in [
    (
      r#"class C<T>{constructor(public x:T){} get(){return this.x}} const r=new C("a" as const).get()"#,
      r#""a""#,
    ),
    (
      "class C<T>{constructor(public x:T){} get(){return this.x}} const r=new C(1).get()",
      "number",
    ),
    (
      "class C<T>{constructor(public x:T){} get(){return [this.x]}} const r=new C(1).get()",
      "number[]",
    ),
    (
      "class C<T>{constructor(public x:T){} get(){return {a:this.x}}} const r=new C(1).get()",
      "{ a: number; }",
    ),
    (
      "class C<T>{constructor(public x:T){} get(){const y=this.x; return y}} const r=new C(1).get()",
      "number",
    ),
    (
      "class C<T>{constructor(public x:T){} get(){return this}} const r=new C(1).get()",
      "C<number>",
    ),
    (
      "class C<T>{constructor(public x:T){} get(){return this}} const r=new C(1).get().x",
      "number",
    ),
    (
      "class C<T>{constructor(public x:T){} get(){return this.id()} id(){return this.x}} const r=new C(1).get()",
      "number",
    ),
    (
      "class C<T>{constructor(public x:T){} get(y:T){return y}} const r=new C(1).get(2)",
      "number",
    ),
    (
      "class C<T>{constructor(public x:T){} get y(){return this.x}} const r=new C(1).y",
      "number",
    ),
    (
      "class C<T>{constructor(public x:T){} get y(){return this.x} z(){return this.y}} const r=new C(1).z()",
      "number",
    ),
    (
      "class C<T>{constructor(public x:T){} y=()=>this.x} const r=new C(1).y()",
      "number",
    ),
    (
      "class C<T>{x!:T[]; m(){return this.x}} const r=new C<number>().m()",
      "number[]",
    ),
    (
      "class C<T>{x!:T[]; m(){return this.x.map(v=>v)}} const r=new C<number>().m()",
      "number[]",
    ),
    (
      "class C<T>{x!:T[]; m(){return this.x[0]}} const r=new C<number>().m()",
      "number",
    ),
    (
      "class C<T>{x!:T[]; m(){return this.x.length}} const r=new C<number>().m()",
      "number",
    ),
    (
      r#"class C<T>{x!:T[]; m<U>(f:(t:T)=>U){return this.x.map(f)}} const r=new C<number>().m(x=>"a")"#,
      "string[]",
    ),
    (
      r#"class C<T>{x!:T; m<U>(f:(t:T)=>U){return f(this.x)}} const r=new C<number>().m(x=>"a")"#,
      "string",
    ),
    (
      r#"class C<T>{x!:T; m<U>(f:(t:T)=>U){return new C<U>()}} const r=new C<number>().m(x=>"a").x"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} m<U>(f:(t:T)=>U){return new C(f(this.x))}} const r=new C(1).m(x=>"a").x"#,
      "string",
    ),
    (
      "class C<T>{constructor(public x:T){} m(){return new C(this.x)}} const r=new C(1).m().x",
      "number",
    ),
    (
      "class C<T>{constructor(public x:T){} async m(){return this.x}} const r=new C(1).m()",
      "Promise<number>",
    ),
    (
      "class C<T>{constructor(public x:T){} *m(){yield this.x}} const r=new C(1).m()",
      "Generator<number, void, unknown>",
    ),
    (
      "class C<T>{constructor(public x:T){} *m(){yield this.x}} const r=[...new C(1).m()]",
      "number[]",
    ),
    (
      r#"class B<T>{constructor(public x:T){} get(){return this.x}} class C extends B<string>{} const r=new C("a").get()"#,
      "string",
    ),
    (
      "class B<T>{constructor(public x:T){} get(){return this.x}} class C<U> extends B<U[]>{} const r=new C([1]).get()",
      "number[]",
    ),
    (
      "class B<T>{constructor(public x:T){}} class C<U> extends B<U[]>{get(){return this.x}} const r=new C([1]).get()",
      "number[]",
    ),
    (
      "class B<T>{constructor(public x:T){}} class C extends B<1>{get(){return this.x}} const r=new C(1).get()",
      "1",
    ),
    (
      "class B<T>{constructor(public x:T){} get(){return this}} class C extends B<1>{z=1} const r=new C(1).get().z",
      "number",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){return this.x}} declare const c:C<"a">; const r=c.get()"#,
      r#""a""#,
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){return this.x}} declare const c:C<"a">|C<1>; const r=c.get()"#,
      r#""a" | 1"#,
    ),
    (
      r#"class C<T extends string>{constructor(public x:T){} get(){return this.x}} const r=new C("a").get()"#,
      r#""a""#,
    ),
    (
      r#"class C<T extends string>{constructor(public x:T){} get(){return this.x.length}} const r=new C("a").get()"#,
      "number",
    ),
    (
      "class C<T extends {k:number}>{constructor(public x:T){} get(){return this.x.k}} const r=new C({k:1}).get()",
      "number",
    ),
    (
      "class C<T extends {k:number}>{constructor(public x:T){} get(){return this.x.k}} const r=new C({k:1 as const}).get()",
      "number",
    ),
    (
      r#"class C<T extends {k:number}>{constructor(public x:T){} get(){return this.x["k"]}} const r=new C({k:1 as const}).get()"#,
      "number",
    ),
    (
      r#"class C<T,K extends keyof T>{constructor(public x:T,public k:K){} get(){return this.x[this.k]}} const r=new C({k:1},"k").get()"#,
      "number",
    ),
    (
      "class C<T=string>{x!:T; get(){return this.x}} const r=new C().get()",
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){return this.x??1}} const r=new C("a").get()"#,
      "string | 1",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){if(typeof this.x==="string")return this.x; return 1}} const r=new C("a").get()"#,
      "string | 1",
    ),
    (
      r#"class C<T>{constructor(public x:T|null){} get(){return this.x!}} const r=new C<string>("a").get()"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T|null){} get(){if(!this.x)throw 1; return this.x}} const r=new C<string>("a").get()"#,
      "string",
    ),
    (
      r#"class C<T>{#x:T; constructor(x:T){this.#x=x} get(){return this.#x}} const r=new C("a").get()"#,
      "string",
    ),
    (
      r#"class C<T>{x; constructor(x:T){this.x=x} get(){return this.x}} const r=new C("a").get()"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get=()=>this.x} const r=new C("a").get()"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get=function(this:C<T>){return this.x}} const r=new C("a").get()"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} static of<U>(u:U){return new C(u)} get(){return this.x}} const r=C.of("a").get()"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} static of<U>(u:U){return new this(u)} get(){return this.x}} const r=C.of("a").get()"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){return this.x} both(){return [this.get(),this.get()] as const}} const r=new C("a").both()"#,
      "readonly [string, string]",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){return this.x} rec():T{return this.rec()} q(){return this.rec()}} const r=new C("a").q()"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){return this.x} f(){return (y:T)=>y}} const r=new C("a").f()"#,
      "(y: string) => string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){return this.x} f(){return ()=>this.x}} const r=new C("a").f()()"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){return this["x"]}} const r=new C("a").get()"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){const {x}=this; return x}} const r=new C("a").get()"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){const self=this; return self.x}} const r=new C("a").get()"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){return Object.assign({},{a:this.x})}} const r=new C("a").get()"#,
      "{ a: string; }",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){return Promise.resolve(this.x)}} const r=new C("a").get()"#,
      "Promise<string>",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(){return new Map([["a",this.x]])}} const r=new C("a").get()"#,
      "Map<string, string>",
    ),
    (
      r#"class C<A,B>{constructor(public a:A,public b:B){} swap(){return new C(this.b,this.a)}} const r=new C("a",1).swap().a"#,
      "number",
    ),
    (
      r#"class C<A,B>{constructor(public a:A,public b:B){} swap(){return new C(this.b,this.a)}} const r=new C("a",1).swap().swap().a"#,
      "string",
    ),
    (
      r#"class C<A,B>{constructor(public a:A,public b:B){} pair(){return [this.a,this.b] as [A,B]}} const r=new C("a",1).pair()"#,
      "[string, number]",
    ),
    (
      "class S<T>{private xs:T[]=[]; push(x:T){this.xs.push(x); return this} pop(){return this.xs.pop()}} const r=new S<number>().push(1).pop()",
      "number | undefined",
    ),
    (
      "class S<T>{private xs:T[]=[]; push(x:T){this.xs.push(x); return this} all(){return this.xs}} const r=new S<number>().push(1).all()",
      "number[]",
    ),
    (
      "class S<T>{private xs:T[]=[]; peek(){return this.xs[this.xs.length-1]}} const r=new S<number>().peek()",
      "number",
    ),
    (
      "class L<T>{constructor(public v:T,public n:L<T>|null){} next(){return this.n}} const r=new L(1,null).next()",
      "L<number> | null",
    ),
    (
      "class L<T>{constructor(public v:T,public n:L<T>|null){} next(){return this.n?.v}} const r=new L(1,null).next()",
      "number | undefined",
    ),
    (
      r#"function m<T,U>(x:T[],f:(t:T)=>U){return x.map(f)} const r=m([1],x=>"a")"#,
      "string[]",
    ),
    (
      r#"function m<T,U>(x:T,f:(t:T)=>U){return f(x)} const r=m(1,x=>"a")"#,
      "string",
    ),
    (
      r#"function m<U>(f:(t:number)=>U){return f(1)} const r=m(x=>"a")"#,
      "string",
    ),
    (
      r#"const o={m<U>(f:(t:number)=>U){return f(1)}}; const r=o.m(x=>"a")"#,
      "string",
    ),
    (
      r#"class C{m<U>(f:(t:number)=>U){return f(1)}} const r=new C().m(x=>"a")"#,
      "string",
    ),
    (r#"class C{m<U>(u:U){return u}} const r=new C().m("a")"#, r#""a""#),
    (r#"class C<T>{m<U>(u:U){return u}} const r=new C<1>().m("a")"#, r#""a""#),
    (
      r#"class C<T>{x!:T; m<U>(u:U){return [u,this.x]}} const r=new C<1>().m("a")"#,
      "(string | 1)[]",
    ),
    (
      r#"class C{x!:1; m<U>(u:U){return [u,this.x]}} const r=new C().m("a")"#,
      "(string | 1)[]",
    ),
    (r#"class C{x!:1; m<U>(u:U){return u}} const r=new C().m("a")"#, r#""a""#),
    (
      r#"function m<T extends string>(x:T){return x.length} const r=m("a")"#,
      "number",
    ),
    (
      "function m<T extends {k:number}>(x:T){return x.k} const r=m({k:1})",
      "number",
    ),
    (
      r#"function m<T extends {k:number}>(x:T){return x["k"]} const r=m({k:1})"#,
      "number",
    ),
    (
      r#"function m<T extends {k:number}>(x:T){return x["k"]} const r=m({k:1 as const})"#,
      "number",
    ),
    (
      "function m<T extends {k:number}>(x:T){return {a:x.k,b:x}} const r=m({k:1 as const})",
      "{ a: number; b: { k: 1; }; }",
    ),
    (
      r#"function m<T,K extends keyof T>(x:T,k:K){return x[k]} const r=m({k:1},"k")"#,
      "number",
    ),
    (
      r#"function m<T>(x:T){if(typeof x==="string")return x; return 1} const r=m("a")"#,
      r#""a" | 1"#,
    ),
    (
      r#"function m<T>(x:T){if(typeof x==="string")return x; return 1} const r=m(2)"#,
      "1",
    ),
    (
      r#"function m<A,B>(a:A,b:B){return m2(b,a)} function m2<A,B>(a:A,b:B){return {a,b}} const r=m("a",1)"#,
      "{ a: number; b: string; }",
    ),
    (
      r#"function m<A,B>(a:A,b:B):{a:A,b:B}{const q=m(b,a);return null!} function n<A,B>(a:A,b:B){return m(b,a)} const r=n("a",1)"#,
      "{ a: number; b: string; }",
    ),
    (
      "class B<T>{constructor(public x:T){}} class C<U> extends B<U>{get(){return this.x}} const r=new C(1).get()",
      "number",
    ),
    (
      "class B<T>{constructor(public x:T){}} class C<U> extends B<U[]>{get(){return this.x}} declare const c:C<number>; const r=c.get()",
      "number[]",
    ),
    (
      "class B<T>{constructor(public x:T){}} class C<U> extends B<U[]>{} const r=new C([1]).x",
      "number[]",
    ),
    (
      "class B<T>{constructor(public x:T){}} class C<U> extends B<U[]>{} const r=new C([1])",
      "C<number>",
    ),
    (
      "class B<T>{constructor(public x:T){}} class C<U> extends B<U>{} const r=new C([1]).x",
      "number[]",
    ),
    (
      "class B<T>{constructor(public x:T){}} class C<U> extends B<U>{constructor(u:U){super(u)}} const r=new C([1]).x",
      "number[]",
    ),
    (
      r#"class C<T>{m<U>(u:U){return u}} const r=new C<1>().m<"a">("a")"#,
      r#""a""#,
    ),
    (r#"class C<T>{m<U>(u:U){return 1}} const r=new C<1>().m("a")"#, "number"),
    (
      r#"class C<T>{m<U>(u:U):U{return u}} const r=new C<1>().m("a")"#,
      r#""a""#,
    ),
    (
      r#"class C<T>{m<U>(u:U){return [u]}} declare const c:C<1>; const r=c.m("a")"#,
      "string[]",
    ),
    (
      "class C<T>{m(u:T){return [u]}} declare const c:C<1>; const r=c.m",
      "(u: 1) => 1[]",
    ),
    (
      "class C<T>{m<U>(u:U){return [u]}} declare const c:C<1>; const r=c.m",
      "<U>(u: U) => U[]",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get<K extends keyof T>(k:K){return this.x[k]}} const r=new C({k:1,j:"a"}).get("k")"#,
      "number",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get<K extends keyof T>(k:K){return this.x[k]}} const r=new C({k:1,j:"a"}).get("j")"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public x:T){} get(k:keyof T){return this.x[k]}} const r=new C({k:1,j:"a"}).get("j")"#,
      "string | number",
    ),
    (
      r#"class C<T extends object>{constructor(public x:T){} pick<K extends keyof T>(k:K){return {v:this.x[k]}}} const r=new C({k:1,j:"a"}).pick("j")"#,
      "{ v: string; }",
    ),
    (
      r#"function f<T,K extends keyof T>(x:T[],k:K){return x.map(v=>v[k])} const r=f([{a:1}],"a")"#,
      "number[]",
    ),
    (
      r#"function f<K extends "a"|"b">(k:K){return {a:1,b:"z"}[k]} const r=f("a")"#,
      "number",
    ),
    (
      r#"class C<A,B>{constructor(public a:A,public b:B){} swap(){return new C(this.b,this.a)}} const r=new C("a",1).swap()"#,
      "C<number, string>",
    ),
    (
      r#"class C<A,B>{constructor(public a:A,public b:B){} swap(){return new C(this.b,1)}} const r=new C("a",1).swap().a"#,
      "number",
    ),
    (
      r#"class C<A,B>{constructor(public a:A,public b:B){} swap(){return new C(this.a,this.b)}} const r=new C("a",1).swap().a"#,
      "string",
    ),
    (
      r#"class C<A,B>{constructor(public a:A,public b:B){} swap(){return new C(this.a,this.b)}} const r=new C("a",1).swap().b"#,
      "number",
    ),
    (
      r#"class C<A>{constructor(public a:A){} swap(){return new C([this.a])}} const r=new C("a").swap().a"#,
      "string[]",
    ),
    (
      r#"class C<A>{constructor(public a:A){} swap(){return new C([this.a])}} const r=new C("a").swap()"#,
      "C<string[]>",
    ),
    (
      r#"class C<A>{constructor(public a:A){} swap(){return new C({z:this})}} const r=new C("a").swap().a.z.a"#,
      "string",
    ),
    (
      r#"function m<A,B>(a:A,b:B,n=0):{a:A,b:B}{return null!} function n<A,B>(a:A,b:B){return m(b,a)} const r=n("a",1)"#,
      "{ a: number; b: string; }",
    ),
    (
      r#"function n<A,B>(a:A,b:B,k=0):{a:A,b:B}{const q=n(b,a); return null!} const r=n("a",1)"#,
      "{ a: string; b: number; }",
    ),
    (
      r#"function n<A>(a:A,k:number):A[]{const q=n([a],1); return null!} const r=n("a",1)"#,
      "string[]",
    ),
    (
      r#"function n<A>(a:A){return ()=>{const q=o([a]); return q}} function o<A>(a:A){return {a}} const r=n("a")()"#,
      "{ a: string[]; }",
    ),
    (
      r#"class C<A>{constructor(public a:A){} swap(){return new C([this.a])}} const q=new C("a").swap(); const r=q.a"#,
      "string[]",
    ),
    (
      "class C<A>{constructor(public a:A){} swap(){return new C([this.a])}} declare const q:C<string[]>; const r=q.a",
      "string[]",
    ),
    (
      r#"class C<A>{constructor(public a:A){} swap(){return new C([this.a])}} const q=new C("a"); const p=q.swap(); const r=p.a[0]"#,
      "string",
    ),
    (
      "class C<A>{a!:A; swap(){return new C<A[]>()}} const q=new C<string>(); const p=q.swap(); const r=p.a",
      "string[]",
    ),
    (
      "class C<A>{a!:A; swap():C<A[]>{return null!}} const q=new C<string>(); const p=q.swap(); const r=p.a",
      "string[]",
    ),
    (
      "class C<A>{a!:A; swap(){return null! as C<A[]>}} const q=new C<string>(); const p=q.swap(); const r=p.a",
      "string[]",
    ),
    (
      "class C<A>{a!:A; swap(){return null! as D<A[]>}} class D<B>{b!:B} const q=new C<string>(); const p=q.swap(); const r=p.b",
      "string[]",
    ),
    (
      r#"class C<A>{constructor(public a:A){} swap(){return new C([this.a])}} const q=new C("a").swap(); const r=q["a"]"#,
      "string[]",
    ),
    (
      r#"class C<A>{constructor(public a:A){} swap(){return new C([this.a])}} const q=new C("a").swap(); const r=q.a.length"#,
      "number",
    ),
    (
      "class C<A>{constructor(public a:A){} swap(){return new C([this.a])}} const r=(null! as C<string>).swap().a",
      "string[]",
    ),
    (
      "class C<A>{constructor(public a:A){} swap(){return new C({z:this.a})}} const r=(null! as C<string>).swap().a",
      "{ z: string; }",
    ),
    (
      "class C<A>{constructor(public a:A){} swap(){return new C({z:1})}} const r=(null! as C<string>).swap().a",
      "{ z: number; }",
    ),
    (
      "class C<A>{constructor(public a:A){} swap(){return new C(null! as {z:A})}} const r=(null! as C<string>).swap().a",
      "{ z: string; }",
    ),
    (
      "class C<A>{a:A; constructor(a:A){this.a=a} swap(){return new C([this.a])}} const r=(null! as C<string>).swap().a",
      "string[]",
    ),
    (
      "class C<A>{constructor(public a:A){} swap(){return new C([this.a])}} const r=(null! as C<string[]>).a",
      "string[]",
    ),
    (
      "class C<A>{constructor(public a:A){} swap(){return new C([this.a])}} const r:[string[],C<string[]>]=[(null! as C<string[]>).a,(null! as C<string>).swap()]",
      "[string[], C<string[]>]",
    ),
    (
      "class C<A>{constructor(public a:A){} swap(){return new C([this.a])}} function f(){return (null! as C<string>).swap()} const r=f().a",
      "string[]",
    ),
    (
      r#"function m<T>(x:T){return typeof x==="string"?x.length:x} const r=m("a")"#,
      r#"number | "a""#,
    ),
    (
      r#"function m<T>(x:T){return typeof x==="string"?x.length:x} const r=m(true)"#,
      "number | true",
    ),
    (
      r#"function m<T>(x:T){return typeof x==="string"||typeof x==="number"?x:null} const r=m(true)"#,
      "null",
    ),
    (
      r#"function m<T>(x:T){return typeof x==="string"||typeof x==="number"?x:null} const r=m(1 as string|number|boolean)"#,
      "string | number | null",
    ),
    (
      r#"function m<T>(x:T){return typeof x==="function"?1:x} const r=m("a")"#,
      r#""a" | 1"#,
    ),
    (
      r#"function m<T>(x:T|string){return typeof x==="string"?1:x} const r=m<number>(1)"#,
      "number",
    ),
    (
      r#"function m<T>(x:T|string){return typeof x!=="string"?1:x} const r=m<number>(1)"#,
      "string | 1",
    ),
    (
      r#"function m<T>(x:T){if(typeof x==="string")return [x]; return []} const r=m("a")"#,
      "string[]",
    ),
    (
      r#"function m<T>(x:T){if(typeof x==="string")return {x}; return null} const r=m("a")"#,
      "{ x: string; } | null",
    ),
    (
      r#"function m<T>(x:T){if(x instanceof Date)return x; return null} const r=m("a")"#,
      r#"("a" & Date) | null"#,
    ),
    (
      "function m<T>(x:T){if(x instanceof Date)return x; return null} const r=m(new Date())",
      "Date | null",
    ),
    (
      r#"function m<T>(x:T){if(x instanceof Date)return x.getTime(); return null} const r=m("a")"#,
      "number | null",
    ),
    (
      "function m<T>(x:T){if(Array.isArray(x))return x; return null} const r=m([1])",
      "(number[] & any[]) | null",
    ),
    (
      r#"function m<T>(x:T){if(x===1)return x; return null} const r=m("a")"#,
      r#""a" | null"#,
    ),
    (
      r#"function m<T extends string|number>(x:T){if(typeof x==="string")return x; return null} const r=m("a")"#,
      r#""a" | null"#,
    ),
    (
      r#"function m<T extends string|number>(x:T){if(typeof x==="string")return x; return x} const r=m("a")"#,
      r#""a""#,
    ),
    (
      r#"function m<T extends string|number>(x:T){if(typeof x==="string")return x.length; return x} const r=m("a")"#,
      r#"number | "a""#,
    ),
    (
      r#"function m<T extends string|number>(x:T){if(typeof x==="string")return x.length; return x} const r=m(2)"#,
      "number",
    ),
    (
      r#"class C{x=1; m<K extends keyof this>(k:K){return this[k]}} const r=new C().m("x")"#,
      "number",
    ),
    (
      r#"class C{x=1; m<K extends keyof this>(k:K){return k}} const r=new C().m("x")"#,
      r#""x""#,
    ),
    (
      r#"class C{x=1; m<K extends keyof this>(k:K):K{return k}} const r=new C().m("x")"#,
      r#""x""#,
    ),
    (
      r#"class C{x=1; m<K extends keyof this>(k:K):this[K]{return this[k]}} const r=new C().m("x")"#,
      "number",
    ),
    (
      r#"class C{x=1; m<K extends keyof C>(k:K){return this[k]}} const r=new C().m("x")"#,
      "number",
    ),
    (
      r#"class C{x=1; m(k:keyof this){return k}} const r=new C().m("x")"#,
      "keyof C",
    ),
    (
      r#"class C{x=1; m(k:keyof this){return this[k]}} class D extends C{y="a"; z(){return this.m("y")}} declare const d:D; const r=d.x"#,
      "number",
    ),
    (
      r#"class C<T>{constructor(public x:T){} m<K extends keyof this>(k:K){return this[k]}} const r=new C(1).m("x")"#,
      "number",
    ),
    (
      r#"class C{x=1; y="a"; m<K extends keyof this>(k:K){return this[k]}} class D extends C{z=null} const r=new D().m("z")"#,
      "null",
    ),
    (
      r#"class C{x=1; y="a"; m<K extends "x"|"y">(k:K){return this[k]}} const r=new C().m("y")"#,
      "string",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The arguments of a rest tuple count from both ends, and callbacks come after the other elements.
#[test]
fn test_alias_keys_of_rest_tuples() {
  for (declarations, expected) in [
    (
      "declare function f<T extends unknown[]>(p:(...v:T)=>void):T; const r=f((v,w)=>{})",
      "[v: unknown, w: unknown]",
    ),
    (
      "declare function f<T extends unknown[]>(p:(...v:T)=>void):T; const r=f((...w)=>{})",
      "unknown[]",
    ),
    (
      "declare function f<T extends unknown[]>(p:(...v:T)=>void):T; const r=f((v,...w)=>{})",
      "[v: unknown, ...w: unknown[]]",
    ),
    (
      "declare function f<T extends unknown[]>(p:(...v:T)=>void):T; const r=f((v:number,w)=>{})",
      "[v: number, w: unknown]",
    ),
    (
      "declare function f<T extends number[]>(p:(...v:T)=>void):T; const r=f((v,w)=>{})",
      "[v: number, w: number]",
    ),
    (
      "declare function f<T extends any[],R>(p:(...v:T)=>R):(...v:T)=>R; const r=f((v)=>1)",
      "(v: any) => number",
    ),
    (
      "declare function f<T extends any[]>(p:{cb:(...v:T)=>void}):T; const r=f({cb:(v)=>{}})",
      "[v: any]",
    ),
    (
      "declare function f<T extends any[]>(p:{cb:(...v:T)=>void}):T; const r=f({cb(v){}})",
      "[v: any]",
    ),
    (
      "declare const b:boolean; declare function f<T extends unknown[]>(...p:[number,...T]):{r:T}; const r=f(b?1:2,()=>1)",
      "{ r: [() => 1]; }",
    ),
    (
      r#"declare const ss:string[]; declare function f(...p:[{k:"a"|"b"},...string[],(x:"a")=>string]):"1"; declare function f(...a:unknown[]):"9"; const r=f({k:"a"},...ss,"a",function(x){return x})"#,
      r#""1""#,
    ),
    (
      r#"declare function f<T extends unknown[]>(...p:[number,...T,(v:T["length"])=>unknown]):T; declare function f(...a:unknown[]):"9"; const r=f(1,()=>"a",()=>"a")"#,
      r#"[() => "a"]"#,
    ),
    (
      r#"declare function f<T extends (string|number)[]>(...p:[...T,"a"|"b",(v:T["length"])=>unknown]):T; declare function f(...a:unknown[]):"9"; const r=f("a",()=>1)"#,
      "[]",
    ),
    (
      r#"declare const ss:string[]; declare function f(...p:[...string[],{a:1}]):"1"; declare function f(...a:unknown[]):"9"; const r=f(...ss,"a",{a:1})"#,
      r#""1""#,
    ),
    (
      r#"declare function f<T extends unknown[]>(...p:[...T,{cb:(v:T)=>number},unknown]):{r:T}; declare function f(...a:any[]):"9"; const r=f({cb:()=>1},1)"#,
      "{ r: []; }",
    ),
    (
      r#"declare const b:boolean; declare const tr:[1,...string[]]; declare function f(p:"no"):"0"; declare function f<T extends (string|number)[]>(...p:[number,...T,(v:T[0])=>unknown]):T[0]; declare function f(...a:unknown[]):"9"; const r=f(b?1:2,...tr,v=>[v])"#,
      "1",
    ),
    (
      r#"declare function f<T extends readonly unknown[]>(...p:[(v:T)=>number,...number[],{k:"a"|"b"},(v:T)=>number]):T["length"]; declare function f(...a:any[]):"9"; const r=f(v=>1,{k:"a"},v=>v[0])"#,
      r#""9""#,
    ),
    (
      r#"declare const ss:string[]; declare function id<A>(a:A):A; declare function f(...p:["a",true,...string[],"a"]):"1"; declare function f(...a:any[]):"9"; const r=f("a" as const,true,...ss,id("a"))"#,
      r#""1""#,
    ),
    (
      r#"declare const t2:[1,"a"]; declare function f<T extends any[]>(...p:[T[0],T[0],...T]):{r:T}; declare function f(...a:unknown[]):"9"; const r=f(...t2,["a"])"#,
      r#""9""#,
    ),
    (
      r#"declare const xs:number[]; declare function id<A>(a:A):A; declare function f(...p:[{k:"a"|"b"},number,...unknown[],"a"]):"1"; declare function f(...a:any[]):"9"; const r=f({k:"a"},1,...xs,1,id("a"))"#,
      r#""1""#,
    ),
    (
      r#"declare const tr:[1,...string[]]; declare function f(p:"no"):"0"; declare function f<T extends unknown[]>(...p:["a",...T,"a"|"b"]):T; declare function f(...a:any[]):"9"; const r=f("a" as const,...tr,"a")"#,
      "[1, ...string[]]",
    ),
    (
      r#"declare function id<A>(a:A):A; declare function f<T extends any[]>(...p:[string,string,...T,(v:T)=>T[0]]):T; const r=f(id("a"),"a",id("a"),[1],v=>v[0])"#,
      "[string, number[]]",
    ),
    (
      r#"declare function f(p:"no"):"0"; declare function f<T extends unknown[]>(...p:[(v:T)=>number,...T,{k:"a"|"b"}]):T["length"]; declare function f(...a:unknown[]):"9"; const r=f(v=>1,{k:"a"})"#,
      "0",
    ),
    (
      r#"declare const t2:[1,"a"]; declare function f<T extends unknown[]>(...p:[(v:T)=>number,...T,true]):T["length"]; const r=f(v=>v[0],...t2,true)"#,
      "2",
    ),
    (
      r#"declare const xs:number[]; declare function f<T extends unknown[]>(...p:[...number[],(x:number)=>unknown]):{r:T}; declare function f(...a:unknown[]):"9"; const r=f(...xs,1,(x)=>[x])"#,
      "{ r: unknown[]; }",
    ),
    (
      r#"declare const b:boolean; declare const xs:number[]; declare function f(p:"no"):"0"; declare function f<T extends readonly unknown[]>(...p:[number,number,...number[],(...v:T)=>void]):T; declare function f(...a:unknown[]):"9"; const r=f(b?1:2,b?1:2,...xs,1,(v,w)=>{})"#,
      "[v: unknown, w: unknown]",
    ),
    (
      r#"declare const t2:[1,"a"]; declare function f<T extends unknown[]>(...p:[...T,(v:T["length"])=>unknown,(v:T["length"])=>unknown]):T[0]; const r=f(()=>1,...t2,()=>1,()=>1)"#,
      "() => 1",
    ),
    (
      r#"declare const xs:number[]; declare function f<T extends unknown[]>(...p:[...number[],(x:number)=>unknown]):T["length"]; declare function f(...a:any[]):"9"; const r=f(...xs,(x)=>[x])"#,
      "number",
    ),
    (
      r#"declare function f(p:"no"):"0"; declare function f(...p:[string,(x:"a")=>string,...unknown[],(x:number)=>unknown,number]):"1"; declare function f(...a:any[]):"9"; const r=f("a",function(x){return x},1,2,x=>x,1)"#,
      r#""1""#,
    ),
    (
      r#"declare const xs:number[]; declare function f(p:"no"):"0"; declare function f(...p:[...number[],{k:"a"|"b"}]):"1"; const r=f(...xs,{k:"a"})"#,
      r#""1""#,
    ),
    (
      r#"declare function f(...p:[...("a"|1)[],(x:number)=>unknown]):"1"; declare function f(...a:any[]):"9"; const r=f("a",(x)=>[x])"#,
      r#""1""#,
    ),
    (
      r#"declare const ss:string[]; declare function f(...p:[(x:"a")=>string,...string[],(x:"a")=>string]):"1"; declare function f(...a:unknown[]):"9"; const r=f(function(x){return x},...ss,x=>x)"#,
      r#""1""#,
    ),
    (
      r#"declare const xs:number[]; declare function f(...p:[...unknown[],()=>"a"]):"1"; declare function f(...a:unknown[]):"9"; const r=f(...xs,()=>"a")"#,
      r#""1""#,
    ),
    (
      r#"declare function f<T extends (string|number)[]>(...p:[(v:T)=>number,...T,{k:"a"|"b"}]):(...a:T)=>void; declare function f(...a:unknown[]):"9"; const r=f(()=>1,{k:"a"})"#,
      "() => void",
    ),
    (
      r#"declare const b:boolean; declare function f<T extends readonly unknown[]>(...p:[number,...T,{cb:(v:T)=>number}]):T["length"]; declare function f(...a:unknown[]):"9"; const r=f(b?1:2,[1],{cb:v=>v[0]})"#,
      r#""9""#,
    ),
    (
      r#"declare function id<A>(a:A):A; declare function f<T extends readonly unknown[]>(...p:["a",...T]):{r:T}; declare function f(...a:any[]):"9"; const r=f(id("a"),()=>1)"#,
      "{ r: [() => 1]; }",
    ),
    (
      r#"declare function id<A>(a:A):A; declare function f(p:"no"):"0"; declare function f<T extends readonly unknown[]>(...p:[(v:T)=>number,"a",...T,(v:T)=>number]):T; declare function f(...a:any[]):"9"; const r=f(()=>1,id("a"),{a:1},()=>1)"#,
      "[{ a: number; }]",
    ),
    (
      r#"declare function f<T extends any[]>(...p:[...number[],T[0]]):(...a:T)=>void; const r=f(1,"a")"#,
      "(...a: any[]) => void",
    ),
    (
      r#"declare function f<T extends readonly unknown[]>(...p:[number,...number[],(...v:T)=>void]):T; declare function f(...a:any[]):"9"; const r=f(1,(v,w)=>{})"#,
      "[v: unknown, w: unknown]",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A call of one of several functions uses a signature that all of them have, or else the parameters of all of them.
#[test]
fn test_alias_keys_of_called_unions() {
  for (declarations, expected) in [
    (
      "declare function f<R>(cb:((x:string)=>R)&((x:number)=>R)):R; const r=f(x=>x)",
      "string | number",
    ),
    (
      "declare function f<R>(cb:{(x:string):R;(x:number):R}):R; const r=f(x=>x)",
      "string | number",
    ),
    (
      "declare function f<R>(cb:{(x:string):1;(x:number):2},r:R):R; const r=f(x=>1 as any,1)",
      "1",
    ),
    (
      "declare function f<R>(cb:{(x:string,y:1):R;(x:number):R}):R; const r=f((x)=>x)",
      "string | number",
    ),
    (
      "declare function f<R>(cb:((x:string,y:1)=>R)&((x:number,y:2)=>R)):R; const r=f((x,y)=>y)",
      "1 | 2",
    ),
    (
      "declare const f:(<R>(c:(x:string)=>R)=>R)|(<R>(c:(x:number)=>R)=>R); const r=f(x=>x)",
      "string | number",
    ),
    (
      "declare const f:(<R>(c:(x:string)=>R)=>R)|(<R>(c:(x:number)=>R)=>R[]); const r=f(x=>x)",
      "string | number | (string | number)[]",
    ),
    (
      "declare const f:(<R>(c:(x:string)=>R)=>R)|((c:(x:number)=>1)=>2); const r=f(x=>1)",
      "1 | 2",
    ),
    (
      r#"declare const f:((x:"a")=>1)|((x:string)=>2); const r=f("a")"#,
      "1 | 2",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.map(v=>v)",
      "(string | number)[]",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.map((v,i,a)=>a)",
      "(string[] | number[])[]",
    ),
    ("declare const xs:string[]|number[]; const r=xs.map(String)", "string[]"),
    (
      "declare const xs:string[]|number[]; const r=xs.filter(v=>v)",
      "(string | number)[]",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.filter((v,i,a)=>a.length)",
      "(string | number)[]",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.slice(1)",
      "string[] | number[]",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.concat()",
      "(string | number)[]",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.pop()",
      "string | number | undefined",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.reverse()",
      "string[] | number[]",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.flatMap(v=>[v])",
      "(string | number)[]",
    ),
    ("declare const xs:string[]|number[]; const r=xs.length", "number"),
    (
      "declare const xs:string[]|readonly number[]; const r=xs.map((v,i)=>v)",
      "(string | number)[]",
    ),
    (
      "declare const xs:string[]|readonly number[]; const r=xs.filter((v,i)=>v)",
      "(string | number)[]",
    ),
    (
      "declare const xs:string[]|readonly number[]; const r=xs.find((v,i,a)=>true)",
      "string | number | undefined",
    ),
    (
      "declare const xs:[1,2]|string[]; const r=xs.map(v=>v)",
      "(string | 1 | 2)[]",
    ),
    (
      "declare const xs:[1,2]|string[]; const r=xs.filter(v=>v)",
      "(string | 1 | 2)[]",
    ),
    (
      r#"declare const xs:[1,2]|["a"]; const r=xs.find(v=>true)"#,
      r#"1 | 2 | "a" | undefined"#,
    ),
    (
      "declare const xs:string[]|number[]|undefined; const r=xs?.map(v=>v)",
      "(string | number)[] | undefined",
    ),
    (
      "declare const xs:string[]|number[]|undefined; const r=xs?.find(v=>v)",
      "string | number | undefined",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.every((v):v is string=>true)",
      "boolean",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.filter((v):v is never=>true)",
      "never[]",
    ),
    (
      "declare const xs:string[]|Set<number>; const r=xs.forEach(v=>v)",
      "void",
    ),
    (
      "declare const xs:Map<string,1>|Map<number,2>; const r=xs.get(null!)",
      "1 | 2 | undefined",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.map(v=>[v]).map(v=>v[0])",
      "(string | number)[]",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.filter(v=>v).map(v=>v)",
      "(string | number)[]",
    ),
    (
      "declare const xs:string[]|number[]; const r=[...xs].map(v=>v)",
      "(string | number)[]",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.map(<T>(v:T)=>v)",
      "unknown[]",
    ),
    (
      "declare const xs:string[]|number[]; const r=xs.map(<T>(v:T)=>[v])",
      "unknown[][]",
    ),
    (
      r#"declare const p:Promise<1>|Promise<"a">; const r=p.then(v=>v)"#,
      r#"Promise<1 | "a">"#,
    ),
    (
      r#"declare const p:Promise<1>|Promise<"a">; const r=p.then()"#,
      "Promise<1>",
    ),
    (
      r#"declare const p:Promise<1>|Promise<"a">; const r=p.catch(()=>null)"#,
      r#"Promise<"a" | null> | Promise<1 | null>"#,
    ),
    (
      r#"declare const f:(<T>(x:T)=>T)|((x:()=>"a")=>never); const r=f(()=>"a")"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(x:T)=>T)|((x:()=>string)=>never); const r=f(()=>"a")"#,
      "unknown",
    ),
    (
      "declare const f:(<T>(x:T)=>T)|((x:{a:1})=>never); const r=f({a:1})",
      "unknown",
    ),
    (
      r#"declare const f:(<T>(x:T)=>T)|((x:"a")=>never); const r=f("a")"#,
      "unknown",
    ),
    (
      "declare const f:(<T>(x:T)=>T)|((x:(v:number)=>1)=>never); const r=f(v=>1)",
      "unknown",
    ),
    (
      "declare const f:(<T>(x:T)=>T)|((x:(v:number)=>unknown)=>never); const r=f(v=>v)",
      "(v: number) => number",
    ),
    (
      r#"declare const f:(<T>(x?:T)=>T)|((x:()=>"a")=>never); const r=f(()=>"a")"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(...xs:T[])=>T)|((x:()=>"a")=>never); const r=f(()=>"a")"#,
      "unknown",
    ),
    (
      "declare const f:(<T>(x:T[])=>T)|((x:number[])=>never); const r=f([1])",
      "number",
    ),
    (
      r#"declare const f:(<T>(x:()=>T)=>T)|((x:()=>"a")=>never); const r=f(()=>"a")"#,
      r#""a""#,
    ),
    (
      r#"declare const f:(<T>(x:()=>T)=>T)|((x:()=>"a"|1)=>never); const r=f(()=>"a")"#,
      r#""a""#,
    ),
    (r#"declare const v:[1,"a"]; const r=v.sort()"#, r#"[1, "a"]"#),
    (r#"declare const v:[1,"a"]; const r=v.fill(null!)"#, r#"[1, "a"]"#),
    (r#"declare const v:[1,"a"]; const r=v.copyWithin(0,1)"#, r#"[1, "a"]"#),
    (
      r#"declare const v:["a"]|number[]; const r=v.sort()"#,
      r#"number[] | ["a"]"#,
    ),
    (r#"declare const v:["a"]; const m=v.sort; const r=m()"#, r#"["a"]"#),
    (r#"declare const v:["a"]|["b"]; const r=v.sort()"#, r#"["a"] | ["b"]"#),
    ("declare const v:Set<1>; const r=v.add(1)", "Set<1>"),
    (
      "declare const v:string[]|number[]; const r=v.flatMap(v=>[v])",
      "(string | number)[]",
    ),
    ("declare const v:string[]; const r=v.flatMap(v=>v)", "string[]"),
    (
      "declare const f:(<T,U=undefined>(p:(this:U,v:string)=>T|readonly T[],q?:U)=>T[])|(<T,U=undefined>(p:(this:U,v:number)=>T|readonly T[],q?:U)=>T[]); const r=f(v=>[v])",
      "(string | number)[]",
    ),
    (
      "declare const f:(<T,U=undefined>(p:(this:U,v:string)=>T,q?:U)=>T[])|(<T,U=undefined>(p:(this:U,v:number)=>T,q?:U)=>T[]); const r=f(v=>[v])",
      "(string | number)[][]",
    ),
    (
      "declare const f:(<T>(p:(v:string)=>T|readonly T[])=>T[])|(<T>(p:(v:number)=>T|readonly T[])=>T[]); const r=f(v=>[v])",
      "(string | number)[]",
    ),
    (
      "declare const f:(<T>(p:(v:string)=>T|readonly T[])=>T[])|(<T>(p:(v:number)=>T|readonly T[])=>T[]); const r=f(v=>v)",
      "(string | number)[]",
    ),
    (
      r#"declare const f:(<T>(p0:T|undefined)=>"g")|{():"r";(p0:number[]):1}; const r=f(null!)"#,
      r#""r" | "g""#,
    ),
    (
      r#"declare const f:{():"r";(p0:number[]):1}|{():2}; const r=f(null!)"#,
      "1 | 2",
    ),
    (
      r#"declare const f:{():"r";(p0:number[]):1}|((x?:string)=>2); const r=f("a" as never)"#,
      r#"2 | "r""#,
    ),
    (
      "declare const v:(1|2)[]|readonly string[]; const r=v.reduceRight((a,v)=>a+1,0)",
      "number",
    ),
    (
      r#"declare const v:readonly string[]|[1,"a"]; const r=v.reduce((a,v)=>a,0)"#,
      "number",
    ),
    (
      r#"declare const f:{(p0:(v:string)=>unknown):"r";(p0:()=>string):null;(p0:string|number):2}|{():null;(p0:()=>string):1}|{(p0:(v:string)=>unknown):"r";(p0:()=>string):null;<T>():T[]}; const r=f(null!)"#,
      r#""r" | null"#,
    ),
    (
      r#"declare const f:{():1;<T,U>():T;(p0:number[],p1:undefined):2}|{(p0:(v:number)=>unknown):2;<T>(p0:{a:T},...r:number[]):T}; const r=f(()=>"a")"#,
      "1 | 2",
    ),
    (
      r#"declare const v:["a"]|number[][]; const r=v.map((v,i)=>i)"#,
      "number[]",
    ),
    (
      r#"declare const v:readonly [1,2]|[1,"a"]|never[]; const r=v.flatMap(v=>[v])"#,
      r#"(1 | 2 | "a")[]"#,
    ),
    (
      r#"declare const f:{(p0:string):"r";<T,U>(p0:T|T[]):T;(p0:string):"r"}|{(p0:string):"r";<T,U>(p0:T|T[]):T;(p0:string):null}|{(p0:string):"r";<T,U>(p0:T|T[]):T;(p0:string):"r"}; const r=f((v:number)=>v)"#,
      "(v: number) => number",
    ),
    (
      r#"declare const v:number[][]|(string|undefined)[]; const r=v.find(v=>typeof v==="string")"#,
      "string | undefined",
    ),
    (
      "declare function id<A>(a:A):A; declare const v:boolean[]|(1|2)[]; const r=v.map(id)",
      "unknown[]",
    ),
    (
      r#"declare const f:{<T>(p0:{a:T}):T;(p0:string|number):1}|{(p0:string|number):1;<T>(p0:{a:T}):T}; const r=f("a" as const)"#,
      "1",
    ),
    (
      "declare const v:unknown[]|(string|undefined)[]; const r=v.flatMap(v=>[v])",
      "unknown[]",
    ),
    (
      "declare const v:boolean[]|(1|2)[]; const r=v.flatMap(v=>[v])",
      "(boolean | 1 | 2)[]",
    ),
    (
      r#"declare const f:{<T>(p0:T|undefined):T[];<T>(p0:(v:string)=>T):T[]}|{<T>(p0:T|undefined):T[];<T>(p0:(v:string)=>T):T[];(p0:any,p1:(v:string,w:1)=>1):1;<T,U>(p0:T):"g"}; const r=f(true)"#,
      "boolean[]",
    ),
    (
      r#"declare const v:[1,"a"]|readonly [1,2]; const r=v.map((v,i)=>i)"#,
      "number[]",
    ),
    (
      "declare const v:(string|undefined)[]|number[][]; const r=v.concat([])",
      "(string | number[] | undefined)[]",
    ),
    (
      r#"declare const v:readonly [1,2]|["a"]; const r=v.filter(v=>typeof v==="string")"#,
      r#""a"[]"#,
    ),
    (
      "declare const f:{():2;<T extends string|number>(p0:T|undefined):T}|(<T extends string|number>(p0:T|undefined)=>T); const r=f(undefined)",
      "string | number",
    ),
    (
      "declare const v:number[]|readonly string[]|undefined; const r=v?.filter((v,i)=>i>0)",
      "(string | number)[] | undefined",
    ),
    (
      r#"declare const v:never[]|{k:"a"}[]; const r=v.reduce((a,v)=>a,0)"#,
      "number",
    ),
    (
      r#"declare const v:number[]|[1,...string[]]; const r=v.find(v=>typeof v==="string")"#,
      "string | undefined",
    ),
    (
      r#"declare const v:unknown[]|[1,"a"]; const r=v.flatMap(v=>[v])"#,
      "unknown[]",
    ),
    (
      r#"declare const v:[1,"a"]|string[]; const r=v.reduce((a,v)=>a,0)"#,
      "number",
    ),
    (
      r#"declare const v:readonly string[]|["a"]; const r=v.filter(v=>v).map((v,i)=>i)"#,
      "number[]",
    ),
    (
      "declare const v:string[][]|(string|undefined)[]; const r=v.flatMap(v=>v)",
      "(string | undefined)[]",
    ),
    (
      r#"declare const v:string[][]|{k:"a"}[]|readonly string[]; const r=v.map(String)"#,
      "string[]",
    ),
    (
      "declare const v:number[][]|boolean[]; const r=v.flatMap(v=>[v])",
      "(boolean | number[])[]",
    ),
    (
      r#"declare const v:[1,"a"]|never[]; const r=v.find(v=>v===1)"#,
      r#"1 | "a" | undefined"#,
    ),
    (
      "declare const v:[1,...string[]]|number[]; const r=v.filter((v,i)=>i>0)",
      "(string | number)[]",
    ),
    (
      "declare const v:unknown[]|[1,...string[]]; const r=v.map(String)",
      "string[]",
    ),
    (
      "declare const v:number[][]|readonly [1,2]|undefined; const r=v?.concat()",
      "(1 | 2 | number[])[] | undefined",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A method keeps the type of the object that it comes from, also if it is optional or an assertion changes its type.
#[test]
fn test_alias_keys_of_extracted_methods() {
  for (declarations, expected) in [
    (
      r#"interface A{m?():this} interface B extends A{x:1} declare const b:B; const r=(b.m as A["m"])!()"#,
      "A",
    ),
    (
      "interface A{m?():this} interface B extends A{x:1} declare const b:B; const r=b.m!()",
      "B",
    ),
    (
      "interface A{m?():this} interface B extends A{x:1} declare const b:B; const r=b.m!.call(b)",
      "B",
    ),
    (
      "interface A{m?():this} interface B extends A{x:1} declare const b:B; const r=b.m!.bind(b)()",
      "B",
    ),
    (
      "interface A{m?():this} interface B extends A{x:1} declare const b:B; const r=[b.m!][0]()",
      "B",
    ),
    (
      "interface A{m?:()=>this} interface B extends A{x:1} declare const b:B; const r=b.m!.call(b)",
      "B",
    ),
    (
      r#"interface A{m?:()=>this} interface B extends A{x:1} declare const b:B; const r=(b.m as A["m"])!()"#,
      "A",
    ),
    (
      "interface A{m?():this} interface B extends A{x:1} declare const b:B; const m=b.m; const r=m!()",
      "B",
    ),
    (
      "interface A{m?():this} interface B extends A{x:1} declare const b:B; const {m}=b; const r=m!()",
      "B",
    ),
    (
      "interface A{m?():this} interface B extends A{x:1} declare const b:B; const r=b.m?.call(b)",
      "B | undefined",
    ),
    (
      "interface A{m?():this} interface B extends A{x:1} declare const b:B; const r=(b.m!)",
      "() => B",
    ),
    (
      "interface A{m?():this} interface B extends A{x:1} declare const b:B; const r=b.m",
      "(() => B) | undefined",
    ),
    (
      "interface A{m?():this[]} interface B extends A{x:1} declare const b:B; const r=b.m!()",
      "B[]",
    ),
    (
      "interface A{m?(x:this):1} interface B extends A{x:1} declare const b:B; const r=b.m",
      "((x: B) => 1) | undefined",
    ),
    (
      "interface A{m?():this;m?(x:1):this[]} interface B extends A{x:1} declare const b:B; const m=b.m!; const r=m(1)",
      "B[]",
    ),
    (
      "interface A{m:(()=>this)|null} interface B extends A{x:1} declare const b:B; const r=b.m!.call(b)",
      "B",
    ),
    (
      "interface A{m:(()=>this)|(()=>1)} interface B extends A{x:1} declare const b:B; const m=b.m; const r=m()",
      "1 | B",
    ),
    (
      r#"interface A{m:(()=>this)|string} interface B extends A{x:1} declare const b:B; const m=b.m; const r=typeof m==="function"?m():0"#,
      "0 | B",
    ),
    (
      "class A{m?():this} class B extends A{x=1} const m=new B().m!; const r=m()",
      "B",
    ),
    (
      "class A{m?=()=>this} class B extends A{x=1} const m=new B().m!; const r=m()",
      "B",
    ),
    (
      "interface A<T>{m?():this;v:T} interface B extends A<1>{x:1} declare const b:B; const m=b.m!; const r=m().v",
      "1",
    ),
    (
      "interface A{p?:this} interface B extends A{x:1} declare const b:B; const r=b.p!",
      "B",
    ),
    (
      "interface A{m?():this} interface B extends A{x:1} declare const b:B; const r=(b.m as (()=>A)|undefined)!()",
      "A",
    ),
    (
      "interface A{m?():this} interface B extends A{x:1} declare const b:B; const o={m:b.m}; const r=o.m!()",
      "B",
    ),
    (
      "interface A{m?():this} interface B extends A{x:1} declare const b:B; const r=b.m!.bind(b)",
      "() => B",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A parameter such as `Partial<T>[]` or `Pick<T, K>` tells the type that it comes from.
#[test]
fn test_alias_keys_of_reversed_types() {
  for (declarations, expected) in [
    (
      r#"declare function f<T>(x:(keyof T)[]):T; const r=f(["a"])"#,
      "{ a: any; }",
    ),
    (
      r#"declare function f<T>(x:(keyof T)[]):T; const r=f(["a","b"])"#,
      "{ a: any; b: any; }",
    ),
    ("declare function f<T>(x:(keyof T)[]):T; const r=f([])", "unknown"),
    (
      r#"declare function f<T>(x:Array<keyof T>):T; const r=f(["a"])"#,
      "{ a: any; }",
    ),
    (
      r#"declare function f<T>(x:readonly (keyof T)[]):T; const r=f(["a","b"])"#,
      "{ a: any; b: any; }",
    ),
    (
      r#"declare function f<T>(x:[keyof T]):T; const r=f(["a"])"#,
      "{ a: any; }",
    ),
    (
      r#"declare function f<T>(x:[keyof T,number]):T; const r=f(["a",1])"#,
      "{ a: any; }",
    ),
    (
      r#"declare function f<T>(x:[keyof T,keyof T]):T; const r=f(["a","b"])"#,
      "{ a: any; } & { b: any; }",
    ),
    (
      r#"declare function f<T>(x:Set<keyof T>):T; const r=f(new Set(["a"] as const))"#,
      "{ a: any; }",
    ),
    (
      r#"declare function f<T>(x:Set<keyof T>):T; const r=f(new Set(["a"]))"#,
      "{ [x: string]: {}; }",
    ),
    (
      r#"declare function f<T>(x:Promise<keyof T>):T; const r=f(Promise.resolve("a" as const))"#,
      "{ a: any; }",
    ),
    (
      r#"declare function f<T>(x:Map<keyof T,1>):T; const r=f(new Map([["a",1]] as const))"#,
      "{ a: any; }",
    ),
    (
      r#"declare function f<T>(x:{k:keyof T}):T; const r=f({k:"a"})"#,
      "{ a: any; }",
    ),
    (
      r#"declare function f<T>(x:{k:keyof T}[]):T; const r=f([{k:"a"},{k:"b"}])"#,
      "{ a: any; } & { b: any; }",
    ),
    (
      r#"declare function f<T>(x:()=>keyof T):T; const r=f(()=>"a")"#,
      "{ a: any; }",
    ),
    (
      r#"declare function f<T>(x:(keyof T)[]|null):T; const r=f(["a"])"#,
      "{ a: any; }",
    ),
    (
      r#"declare function f<T>(x?:(keyof T)[]):T; const r=f(["a"])"#,
      "{ a: any; }",
    ),
    (
      r#"declare function f<T>(...x:(keyof T)[]):T; const r=f("a","b")"#,
      "{ a: any; } & { b: any; }",
    ),
    (
      r#"declare function f<T>(x:(keyof T)[][]):T; const r=f([["a"],["b"]])"#,
      "{ a: any; } & { b: any; }",
    ),
    (
      r#"declare function f<T>(x:(keyof T)[],y:T):T; const r=f(["a"],{a:1})"#,
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:Partial<T>[]):T; const r=f([{a:1}])",
      "{ a: number; }",
    ),
    ("declare function f<T>(x:Partial<T>[]):T; const r=f([])", "unknown"),
    (
      "declare function f<T>(x:Readonly<T>[]):T; const r=f([{a:1}])",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:Required<T>[]):T; const r=f([{a:1}])",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:readonly Partial<T>[]):T; const r=f([{a:1}])",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:[Partial<T>]):T; const r=f([{a:1}])",
      "{ a: number; }",
    ),
    (
      r#"declare function f<T>(x:[Partial<T>,string]):T; const r=f([{a:1},"a"])"#,
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:Promise<Partial<T>>):T; const r=f(Promise.resolve({a:1}))",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:Set<Partial<T>>):T; const r=f(new Set([{a:1}]))",
      "{ a: number; }",
    ),
    (
      r#"declare function f<T>(x:Map<string,Partial<T>>):T; const r=f(new Map([["a",{a:1}]]))"#,
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:{v:Partial<T>[]}):T; const r=f({v:[{a:1}]})",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:Partial<T>[]|undefined):T; const r=f([{a:1}])",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:Partial<Readonly<T>>):T; const r=f({a:1})",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:Partial<Readonly<T>>[]):T; const r=f([{a:1}])",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:{[K in keyof T]:T[K]}[]):T; const r=f([{a:1}])",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:Pick<T,keyof T>):T; const r=f({a:1})",
      "{ a: number; }",
    ),
    (
      r#"declare function f<T>(x:Pick<T,keyof T>):T; const r=f({a:1,b:"x"})"#,
      "{ a: number; b: string; }",
    ),
    ("declare function f<T>(x:Pick<T,keyof T>):T; const r=f([1])", "number[]"),
    (
      "declare function f<T>(x:Pick<T,keyof T>[]):T; const r=f([{a:1}])",
      "{ a: number; }",
    ),
    (
      "declare function f<T,K extends keyof T>(x:Pick<T,K>):[T,K]; const r=f({a:1})",
      r#"[{ a: number; }, "a"]"#,
    ),
    (
      r#"declare function f<T,K extends keyof T>(x:Pick<T,K>,k:K):T; const r=f({a:1},"a")"#,
      "{ a: number; }",
    ),
    (
      "declare function f<T,K extends keyof T>(x:T,y:Pick<T,K>):K; const r=f({a:1,b:2},{a:1})",
      r#""a""#,
    ),
    (
      "declare function f<T extends {a:number},K extends keyof T>(x:T,y:Pick<T,K>):K; const r=f({a:1,b:2},{b:1})",
      r#""b""#,
    ),
    (
      "declare function f<T>(x:Record<keyof T,number>):T; const r=f({a:1})",
      "{ a: unknown; }",
    ),
    (
      "declare function f<K extends string>(x:Record<K,number>[]):K; const r=f([{a:1}])",
      r#""a""#,
    ),
    (
      "declare function f<K extends string,V>(x:Record<K,V>[]):[K,V]; const r=f([{a:1}])",
      r#"["a", number]"#,
    ),
    (
      "type P<A,B>={[K in keyof A]?:B}; declare function f<T>(x:P<T,number>[]):T; const r=f([{a:1}])",
      "{ a: unknown; }",
    ),
    (
      "type P<A>={[K in keyof A]?:A[K]}; declare function f<T>(x:P<T>[]):T; const r=f([{a:1}])",
      "{ a: number; }",
    ),
    (
      "interface Bx<V>{v:V} declare function f<T>(x:Bx<Partial<T>>):T; const r=f({v:{a:1}})",
      "{ a: number; }",
    ),
    (
      "interface Bx<V>{v:V} declare const q:Bx<{a:1}>; declare function f<T>(x:Bx<Partial<T>>):T; const r=f(q)",
      "{ a: 1; }",
    ),
    (
      r#"interface Bx<V>{v:V} declare const q:Bx<"a">; declare function f<T>(x:Bx<keyof T>):T; const r=f(q)"#,
      "{ a: any; }",
    ),
    (
      "class Bx<V>{constructor(public v:V){}} declare function f<T>(x:Bx<Partial<T>>):T; const r=f(new Bx({a:1}))",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:Partial<T>[],y:T):T; const r=f([{a:1}],{a:2,b:3})",
      "{ a: number; b: number; }",
    ),
    (
      "declare function f<T>(x:Partial<T>[]|string):T; const r=f([{a:1}])",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:Iterable<Partial<T>>):T; const r=f([{a:1}])",
      "{ a: number; }",
    ),
    (
      r#"declare function f<T>(x:Iterable<keyof T>):T; const r=f(["a"])"#,
      "{ a: any; } & { a: any; } & { a: any; }",
    ),
    (
      "declare function f<T>(x:ArrayLike<Partial<T>>):T; const r=f([{a:1}])",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(x:Partial<T>[]):T; declare const v:{a?:1}[]; const r=f(v)",
      "{ a: 1; }",
    ),
    (
      r#"declare function f<T>(x:Partial<T>[]):T; const r=f([{a:"x"}])"#,
      "{ a: string; }",
    ),
    (
      r#"declare function f<T>(x:Partial<T>[]):T; const r=f([{a:"x" as const}])"#,
      r#"{ a: "x"; }"#,
    ),
    (
      r#"declare function f<T extends {a:string}>(x:Partial<T>[]):T; const r=f([{a:"x"}])"#,
      r#"{ a: "x"; }"#,
    ),
    (
      r#"declare function f<T extends {a:"x"|"y"}>(x:Partial<T>[]):T; const r=f([{a:"x"}])"#,
      r#"{ a: "x"; }"#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The result of a callback is decided when TypeScript looks at it for the first time.
#[test]
fn test_alias_keys_of_callback_results() {
  for (declarations, expected) in [
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:()=>T,q:T):T; const r=f(()=>g(()=>"x"),()=>"x")"#,
      r#"() => "x""#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:()=>T,q:T):T; const r=f(()=>g(()=>"x"),function(){return "x"})"#,
      r#"() => "x""#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:()=>T,q:T):T; const r=f(()=>g(()=>"x"),()=>"x" as const)"#,
      r#"() => "x""#,
    ),
    (
      r#"declare function f<T>(p:()=>T,q:T):T; const r=f(()=>()=>"x",()=>"x")"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:()=>T):T; const r=f(()=>()=>"x")"#,
      r#"() => "x""#,
    ),
    (r#"declare function g<T>(t:T):T; const r=g(g(()=>"x"))"#, r#"() => "x""#),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(q:T,p:T):T; const r=f(()=>"x",g(()=>"x"))"#,
      "() => string",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(q:T,p:T):T; const r=f(g(()=>"x"),()=>"x")"#,
      r#"() => "x""#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(q:()=>T,p:()=>T):T; const r=f(()=>g(()=>"x"),()=>()=>"x")"#,
      r#"() => "x""#,
    ),
    (
      r#"declare function f<T>(q:T,p:T):T; const r=f(()=>"x",()=>"y")"#,
      "() => string",
    ),
    (
      r#"declare const b:boolean; declare function g<T>(t:T):T; declare function f<T>(p:()=>T,q:()=>T):T; declare function f(...a:unknown[]):"9"; const r=f(()=>b?"x":1,()=>g("x"))"#,
      r#""9""#,
    ),
    (
      r#"declare const b:boolean; declare function f<T>(p:()=>T,q:()=>T):T; declare function f(...a:unknown[]):"9"; const r=f(()=>b?"x":1,()=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:()=>T,q:()=>T):T; const r=f(()=>g("x"),()=>"x")"#,
      "string",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:()=>T,q:()=>T):T; declare function f(...a:unknown[]):"9"; const r=f(()=>"x",()=>g("x"))"#,
      "string",
    ),
    (
      r#"declare const b:boolean; declare function g<T>(t:T):T; declare function f<T>(p:()=>T,q:T):T; declare function f(...a:unknown[]):"9"; const r=f(()=>b?"x":1,g("x"))"#,
      r#""x" | 1"#,
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"G"; declare function f<T>(p:()=>T,q:()=>T):T; const r=f(()=>null,()=>()=>"x")"#,
      r#"(() => "x") | null"#,
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"G"; declare function f<T>(p:()=>T,q:()=>T):T; const r=f(()=>()=>"x",()=>null)"#,
      r#"(() => "x") | null"#,
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"G"; declare function f<T>(p:()=>T):T; const r=f(()=>()=>"x")"#,
      r#"() => "x""#,
    ),
    (
      r#"declare function f<T>(p:T,q:"no"):"G"; declare function f<T>(p:()=>T,q:1):T; const r=f(()=>()=>"x",1)"#,
      r#"() => "x""#,
    ),
    (
      r#"declare function f<T>(p:()=>T,q:"no"):"G"; declare function f<T>(p:()=>T,q:()=>T):T; const r=f(()=>null,()=>()=>"x")"#,
      r#"(() => "x") | null"#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(x:T,y:T|(()=>T)):T; declare function f(...a:unknown[]):"9"; const r=f(()=>c,function(){return "x"})"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(x:T,y:T|(()=>T)):T; declare function f(...a:unknown[]):"9"; const r=f(()=>c,()=>"x")"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const b:boolean; declare function f<T>(x:T,y:T|(()=>T)):T; declare function f(...a:unknown[]):"9"; const r=f(()=>b?"x":"z",function(){return "x"})"#,
      r#"() => "x" | "z""#,
    ),
    (
      r#"declare function f<T>(x:T,y:T|(()=>T)):T; declare function f(...a:unknown[]):"9"; const r=f(()=>"x",function(){return "x"})"#,
      "() => string",
    ),
    (
      r#"declare const c:"x"; declare function f<T extends string>(x:T,y:T):"G"; declare function f<T extends ()=>unknown>(x:T,y:T):T; declare function f(...a:unknown[]):"9"; const r=f(()=>c,function(){return "x"})"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const c:"x"; declare function f<T extends ()=>unknown>(x:T,y:T):T; declare function f(...a:unknown[]):"9"; const r=f(()=>c,function(){return "x"})"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const c:"x"; declare function f<T extends string>(x:T,y:T):"G"; declare function f<T extends ()=>unknown>(x:T,y:T):T; const r=f(()=>c,function(){return "x"})"#,
      r#"() => "x""#,
    ),
    (
      r#"declare function f<T extends string>(x:T):"G"; declare function f<T extends ()=>unknown>(x:T):T; const r=f(function(){return "x"})"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(x:T|T[],y:T):T; declare function f(...a:unknown[]):"9"; const r=f([],{a:()=>"x"})"#,
      r#"{ a: () => "x"; }"#,
    ),
    (
      r#"declare function f<T>(x:T|T[],y:T):{r:T}; declare function f(...a:unknown[]):"9"; const r=f([],{a:()=>"x"})"#,
      r#"{ r: { a: () => "x"; }; }"#,
    ),
    (
      r#"declare function f<T>(x:T|T[],y:T):T; declare function f(...a:unknown[]):"9"; const r=f([{a:()=>"x"}],{a:()=>"x"})"#,
      "{ a: () => string; }",
    ),
    (
      r#"declare function f<T>(x:T[],y:T):T; declare function f(...a:unknown[]):"9"; const r=f([],{a:()=>"x"})"#,
      r#"{ a: () => "x"; }"#,
    ),
    (
      "declare function f<T>(x:Partial<T>,q:T&{}):T; const r=f({a:()=>1},{a:()=>1})",
      "{ a: () => number; }",
    ),
    (
      "declare function f<T>(x:Partial<T>,q:T):T; const r=f({a:()=>1},{a:()=>1})",
      "{ a: () => number; }",
    ),
    (
      "declare function f<T>(x:Readonly<T>,q:T):T; const r=f({a:()=>1},{a:()=>1})",
      "{ a: () => number; }",
    ),
    (
      "declare function f<T>(x:Partial<T>,q:Partial<T>):T; const r=f({a:()=>1},{a:()=>1})",
      "{ a: () => number; }",
    ),
    (
      "declare function f<T>(x:T,q:T&{}):T; const r=f({a:()=>1},{a:()=>1})",
      "{ a: () => number; }",
    ),
    (
      "declare function f<T>(x:T,q:Partial<T>):T; const r=f({a:()=>1},{a:()=>1})",
      "{ a: () => number; }",
    ),
    (
      "declare function f<T>(x:T&{},q:T):T; const r=f({a:()=>1},{a:()=>1})",
      "{ a: () => number; }",
    ),
    (
      "declare function f<T>(x:Partial<T>[]):T; const r=f([{a:()=>1},{a:()=>1}])",
      "{ a: () => number; }",
    ),
    (
      "declare function f<T>(x:T[]):T; const r=f([{a:()=>1},{a:()=>1}])",
      "{ a: () => number; }",
    ),
    (
      "declare function f<T>(x:Partial<T>,q:T):T; const r=f({a:()=>1},{a:()=>2})",
      "{ a: () => number; }",
    ),
    (
      "declare function f<T>(x:Partial<T>,q:T):T; const r=f({a:()=>1},{a:()=>1,b:1})",
      "{ a: () => number; b: number; }",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T extends [string]>(a:T):T; const r=f(g(["x"]))"#,
      "[string]",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(a:T,b:T):T; declare const v:"a"|"b"; const r=f(v,g("a"))"#,
      r#""a" | "b""#,
    ),
    (
      r#"declare function g<T>(t:T[]):T; declare function f<T>(a:T,b:T):T; declare const v:"a"|"b"; const r=f(v,g(["a"]))"#,
      r#""a" | "b""#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:T,q:()=>T):T; declare function f(...a:unknown[]):"9"; const r=f(null! as "x"|1,()=>g("x"))"#,
      r#""x" | 1"#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:()=>T,q:()=>T):T; declare function f(...a:unknown[]):"9"; declare const c:"x"|1; const r=f(()=>c,()=>g("x"))"#,
      r#""x" | 1"#,
    ),
    (
      r#"declare const b:boolean; declare function g<T>(t:T):T; declare function f<T>(p:()=>T,q:()=>T):T; declare function f(...a:unknown[]):"9"; const r=f(()=>b?"x":"y",()=>g("x"))"#,
      "string",
    ),
    (
      r#"declare function f<T>(p:()=>T,q:()=>T):T; declare function f(...a:unknown[]):"9"; declare const c:[1]; const r=f(()=>c,()=>[1])"#,
      "number[]",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:T,q:()=>T):T; declare function f(...a:unknown[]):"9"; declare const c:{k:"x"}; const r=f(c,()=>g({k:"x"}))"#,
      r#"{ k: "x"; }"#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:T,q:T[]):T; declare function f(...a:unknown[]):"9"; declare const c:"x"|1; const r=f(c,[g("x")])"#,
      r#""x" | 1"#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:T,q:()=>T):T; declare function f(...a:unknown[]):"9"; declare const c:"x"|1; const r=f(c,()=>g(g("x")))"#,
      r#""x" | 1"#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:T,q:()=>T):[T]; declare const c:"x"|1; const r=f(c,()=>g(1))"#,
      r#"["x" | 1]"#,
    ),
    (
      r#"declare function f<T>(p:{a:T},q:{a:T}):T; declare function f(...p:any[]):"9"; const r=f({a:function(){return "x"}},{a:()=>1})"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p:{a:T},q:{a:T}):T; const r=f({a:function(){return "x"}},{a:()=>"x"})"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:T):T; const r=f(()=>({k:()=>"x"}),()=>({k:()=>"x"}))"#,
      "() => { k: () => string; }",
    ),
    (
      r#"declare function f<T>(p:()=>T,q:()=>T):T; const r=f(()=>()=>()=>"x",()=>()=>()=>"x")"#,
      "() => () => string",
    ),
    (r#"const r=[()=>()=>"x",()=>()=>"x"]"#, "(() => () => string)[]"),
    (
      r#"declare function f<T>(p:T,q:"no"):"1"; declare function f<T>(p:T,q:T):T; declare function f(...p:any[]):"9"; const r=f(()=>()=>"x",()=>()=>"x")"#,
      "() => () => string",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:T,q:T):T; const r=f(()=>()=>"x",()=>g(()=>"x"))"#,
      "() => () => string",
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f<T>(p:T,q:T):T; const r=f(()=>g(()=>"x"),()=>g(()=>"x"))"#,
      r#"() => () => "x""#,
    ),
    (
      r#"declare function f<T>(p:T,q:(v:T)=>"no"):"1"; declare function f<T,U>(p:T,q:U):[T,U]; declare function f(...p:any[]):"9"; const r=f(():"x"=>"x",()=>()=>"x")"#,
      r#"[() => "x", () => () => "x"]"#,
    ),
    (
      r#"declare function f(p:unknown,q:()=>1):"1"; declare function f<T,U>(p:T,q:U):[T,U]; const r=f(()=>"x",()=>()=>"x")"#,
      r#"[() => "x", () => () => "x"]"#,
    ),
    (
      r#"declare const b:boolean; declare function f<T>(p:T,q:T[]):"1"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...p:any[]):"9"; const r=f(()=>b?"x":1,function(){return "x"})"#,
      r#"() => "x" | 1"#,
    ),
    (
      r#"declare const c:"x"; declare function g<T>(t:T):T; declare function f<T>(p:()=>T,q:T):T; declare function f(...p:any[]):"9"; const r=f(()=>g(()=>"x"),()=>c as "x")"#,
      r#"() => "x""#,
    ),
    (
      r#"declare function f(p:()=>"a"|"q",q:"no"):"1"; declare function f<T,U>(p:T,q:U):[T,U]; declare function f(...p:any[]):"9"; const r=f(()=>()=>"x",()=>true)"#,
      r#"[() => () => "x", () => true]"#,
    ),
    (
      r#"declare const b:boolean; declare function g<T>(t:T):T; declare function f<T extends string>(p:T,q:T):"1"; declare function f<T extends ()=>unknown>(p:T,q:T):T; const r=f(function(){return "x"},()=>g(b?"x":"z"))"#,
      r#"() => "x" | "z""#,
    ),
    (
      r#"declare const b:boolean; declare function g<T>(t:T):T; declare function f<T>(p:()=>T,q:()=>T):T; const r=f(()=>b?"x":"z",()=>g("x"))"#,
      "string",
    ),
    (
      r#"declare const c:"x"; declare function f(p:()=>1,q:"no"):"1"; declare function f<T,U>(p:T,q:U):[T,U]; declare function f(...p:any[]):"9"; const r=f(()=>()=>"x",()=>c as "x")"#,
      r#"[() => () => "x", () => "x"]"#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f(p:string):"1"; declare function f<T>(p:()=>T,q:T):T; declare function f(...p:any[]):"9"; const r=f(()=>g(()=>"x"),function(){return "x"})"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const b:boolean; declare function f<T>(p:()=>T,q:"no"):"1"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...p:any[]):"9"; const r=f(()=>b?"x":1,function(){return "x"})"#,
      r#"() => "x" | 1"#,
    ),
    (
      r#"declare function f<T>(p:T,q:T[]):"1"; declare function f<T>(p:()=>T,q:()=>T):[T]; const r=f(()=>null,()=>()=>"x")"#,
      r#"[(() => "x") | null]"#,
    ),
    (
      r#"declare function g<T>(t:T):T; declare function f(p:unknown,q:()=>1):"1"; declare function f<T>(p:()=>T,q:()=>T):T; declare function f(...p:any[]):"9"; const r=f(()=>g(()=>"x"),()=>g(()=>"x"))"#,
      r#"() => "x""#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A rest parameter of a callback has the parameters that are left, and each position of several lists has a type of its own.
#[test]
fn test_alias_keys_of_remaining_parameters() {
  for (declarations, expected) in [
    (
      "declare function f<T extends readonly unknown[]>(p:(...v:T)=>void):T; const r=f((...v)=>{})",
      "readonly unknown[]",
    ),
    (
      "declare function f<T extends number[]>(p:(...v:T)=>void):T; const r=f((...v)=>{})",
      "number[]",
    ),
    (
      "declare function f<T extends number[]>(p:(...v:T)=>void):T; const r=f((a,...v)=>{})",
      "[a: number, ...v: number[]]",
    ),
    (
      "declare function f<T extends readonly number[]>(p:(...v:T)=>void):T; const r=f((a,...v)=>{})",
      "[a: number, ...v: number[]]",
    ),
    (
      "declare function f<T extends [number,string]>(p:(...v:T)=>void):T; const r=f((a,...v)=>{})",
      "[a: number, string]",
    ),
    (
      "declare function f<T extends number[]>(q:[...T],p:(...v:T)=>void):T; const r=f([1],(...v)=>{})",
      "[1]",
    ),
    (
      "declare function f<T extends number[]>(p:(...v:T)=>void):T; const r=f((a:1,...v)=>{})",
      "[a: 1, ...v: number[]]",
    ),
    (
      "declare function f<T extends unknown[]>(p:(...v:T)=>T[0]):T; const r=f((...v)=>v[0])",
      "unknown[]",
    ),
    (
      "declare function f<T extends unknown[],R>(p:(...v:T)=>R):R; const r=f((...v)=>v)",
      "unknown[]",
    ),
    (
      "declare function f<T extends readonly unknown[],R>(p:(...v:T)=>R):R; const r=f((...v)=>v)",
      "readonly unknown[]",
    ),
    (
      "declare function f<T extends readonly number[],R>(p:(...v:T)=>R):R; const r=f((...v)=>v)",
      "readonly number[]",
    ),
    (
      "declare function f<T extends number[],R>(p:(...v:T)=>R):R; const r=f((a,...v)=>a)",
      "number",
    ),
    (
      "declare function f<T extends unknown[],R>(p:(...v:[number,...T])=>R):T; const r=f((a,...v)=>v)",
      "unknown[]",
    ),
    (
      "declare function f<T extends unknown[],R>(p:(a:number,...v:T)=>R):T; const r=f((a,...v)=>v)",
      "unknown[]",
    ),
    (
      "declare function f<T extends unknown[],R>(p:(a:number,...v:T)=>R):T; const r=f((a,b,...v)=>v)",
      "[b: unknown, ...v: unknown[]]",
    ),
    (
      "declare function f<T extends unknown[]>(p:(...v:T)=>void):T; const r=f(function(...v){})",
      "unknown[]",
    ),
    (
      "declare function f<T extends unknown[]>(p:(...v:Partial<T>)=>void):T; const r=f((...v)=>{})",
      "unknown[]",
    ),
    (
      "declare function f<R>(p:(...v:readonly number[])=>R):R; const r=f((...v)=>v)",
      "readonly number[]",
    ),
    (
      "declare function f<R>(p:(...v:readonly [1,...2[]])=>R):R; const r=f((a,...v)=>v)",
      "2[]",
    ),
    (
      "declare function f<R>(p:(a:1,...v:readonly number[])=>R):R; const r=f((a,...v)=>v)",
      "readonly number[]",
    ),
    (
      "declare function f<R>(p:(a:1,...v:readonly number[])=>R):R; const r=f((a,b,...v)=>v)",
      "number[]",
    ),
    (
      "declare function f<R>(p:(...v:[1]|[2,3])=>R):R; const r=f((...v)=>v)",
      "[1] | [2, 3]",
    ),
    (
      "declare function f<R>(p:(...v:[1]|[2,3])=>R):R; const r=f((a,...v)=>a)",
      "2 | 1",
    ),
    (
      "declare function f<R>(p:(a:0,...v:[1]|[2,3])=>R):R; const r=f((a,...v)=>v)",
      "[1] | [2, 3]",
    ),
    (
      "declare function f<R>(p:(a:0,...v:[1]|[2,3])=>R):R; const r=f((...v)=>v)",
      "[a: 0, 1] | [a: 0, 2, 3]",
    ),
    (
      "declare function f<R>(p:(...v:number[]|string[])=>R):R; const r=f((...v)=>v)",
      "number[] | string[]",
    ),
    (
      "declare function f<R>(p:(...v:readonly number[]|[string])=>R):R; const r=f((...v)=>v)",
      "readonly number[] | [string]",
    ),
    (
      "declare function f<R>(p:(this:Date,...v:readonly number[])=>R):R; const r=f(function(...v){return v})",
      "readonly number[]",
    ),
    (
      "declare function f<T extends unknown[]|[]>(p:(...v:T)=>void):T; const r=f((...v)=>{})",
      "unknown[] | []",
    ),
    (
      "declare function f<T extends [1]|[2,3],R>(p:(...v:T)=>R):R; const r=f((...v)=>v)",
      "[1] | [2, 3]",
    ),
    (
      "declare function f<R>(p:(...v:[1,1]|[2,3])=>R):R; const r=f((a,b)=>a)",
      "2 | 1",
    ),
    (
      "declare function f<R>(p:(...v:[1,1]|[2,3])=>R):R; const r=f((a,b)=>b)",
      "1 | 3",
    ),
    (
      "declare function f<R>(p:(...v:[1,1]|[2,3])=>R):R; const r=f((a,...b)=>b)",
      "(2 | 1 | 3)[]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(p:(...v:T)=>void):T; declare const g:(...v:readonly number[])=>void; const r=f(g)",
      "readonly number[]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(p:(...v:T)=>void):T; declare const g:(a:1,...v:readonly number[])=>void; const r=f(g)",
      "[a: 1, ...v: number[]]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(p:(a:1,...v:T)=>void):T; declare const g:(a:1,...v:readonly number[])=>void; const r=f(g)",
      "readonly number[]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(p:(...v:T)=>void):T; declare const g:(...v:[1]|[2,3])=>void; const r=f(g)",
      "[1] | [2, 3]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(p:(...v:T)=>void):T; declare const g:(...v:string[]|[2,3])=>void; const r=f(g)",
      "string[] | [2, 3]",
    ),
    (
      "declare const g:(a:1,...v:readonly number[])=>void; type r0=typeof g extends (a:any,...v:infer R)=>void?R:0; declare const r:r0",
      "0",
    ),
    (
      "declare const g:(...v:readonly [1,2])=>void; type r0=Parameters<typeof g>; declare const r:r0",
      "[1, 2]",
    ),
    (
      "declare function f<R>(p:(...v:[1,1]|[2,3])=>R):R; const r=f((...v)=>v[0])",
      "2 | 1",
    ),
    (
      r#"declare function f<R>(p:(...v:["x",1]|["y",3])=>R):R; const r=f((a,b)=>a)"#,
      r#""x" | "y""#,
    ),
    (
      r#"declare function f<R>(p:(...v:["x",1]|["y",3])=>R):R; const r=f((a,b)=>({a}))"#,
      r#"{ a: "x" | "y"; }"#,
    ),
    (
      r#"declare function f<R>(p:(...v:["x",1]|["y",3])=>R):R; const r=f((a,b)=>[a,b])"#,
      r#"(1 | 3 | "x" | "y")[]"#,
    ),
    (
      "declare function f<R>(p:(...v:[true,1]|[false,3])=>R):R; const r=f((a,b)=>a)",
      "boolean",
    ),
    (
      r#"declare function f<R>(p:(a:1|2,...v:["x",1]|["y",3])=>R):R; const r=f((a,b,c)=>b)"#,
      r#""x" | "y""#,
    ),
    (
      r#"declare function f<R>(p:(...v:["x",1]|["y",3])=>R):R; const r=f((a,b)=>{let c=a;return c})"#,
      r#""x" | "y""#,
    ),
    (
      r#"declare const t:["x",1]|["y",3]; const [a]=t; let r=a"#,
      r#""x" | "y""#,
    ),
    (
      r#"declare function i<R>(p:R):R; declare const t:["x",1]|["y",3]; const r=i(t[0])"#,
      r#""x" | "y""#,
    ),
    (
      r#"declare function i<R>(p:()=>R):R; declare const t:["x",1]|["y",3]; const r=i(()=>t[0])"#,
      r#""x" | "y""#,
    ),
    (
      "declare function f<R>(p:(a:0,...v:[1]|[2,3])=>R):R; const r=f((a,b,...v)=>v)",
      "(2 | 1 | 3)[]",
    ),
    (
      "declare function f<R>(p:(a:0,b:1,...v:[1]|[2,3])=>R):R; const r=f((a,...v)=>v)",
      "[b: 1, 1] | [b: 1, 2, 3]",
    ),
    (
      "declare const g:(...v:number[]|[2,3])=>void; type r0=Parameters<typeof g>; declare const r:r0",
      "number[] | [2, 3]",
    ),
    (
      "declare const g:()=>void; type r0=Parameters<typeof g>; declare const r:r0",
      "[]",
    ),
    (
      "declare function f<T extends unknown[]>(p:(...v:T)=>void):T; declare const g:(a:0,...v:[1]|[2,3])=>void; const r=f(g)",
      "[a: 0, 1] | [a: 0, 2, 3]",
    ),
    (
      "declare function f<R>(p:(...v:[1]|[2,3])=>R):R; const r=f((...[a,b])=>b)",
      "3 | undefined",
    ),
    (
      "declare function f<R>(p:(...v:[1]|[2,...3[]])=>R):R; const r=f((...[a,b])=>b)",
      "3 | undefined",
    ),
    ("type A=([1]|[2,3])[1]; declare const r:A", "3 | undefined"),
    ("type A=([1]|3[])[1]; declare const r:A", "1 | 3"),
    (r#"type A=([1,"x"]|3[])[2]; declare const r:A"#, r#"1 | 3 | "x""#),
    (r#"declare const t:[1,"x"]|3[]; const r=t[2]"#, r#"1 | 3 | "x""#),
    (r#"declare const t:[1,"x"]|3[]; const r=t[1]"#, r#"3 | "x""#),
    ("declare const t:[1]|[2,3]; const r=t[1]", "3 | undefined"),
    (
      "declare function f<T extends any[]>(p:(...v:T)=>void):T; declare const g:(...v:[1,2]|[3,4,5])=>void; const r=f(g)",
      "[1, 2] | [3, 4, 5]",
    ),
    (
      r#"declare function f<T extends any[]>(p:(...v:T)=>void):T; declare const g:(a:0,...v:["a",1]|["b",2])=>void; const r=f(g)"#,
      r#"[a: 0, "a", 1] | [a: 0, "b", 2]"#,
    ),
    (
      "declare function f<T extends readonly unknown[]>(p:(a:any,...v:T)=>void):T; declare const g:(a?:0,...v:[1,2]|[3,4,5])=>void; const r=f(g)",
      "[1, 2] | [3, 4, 5]",
    ),
    (
      "declare function f<R>(p:(a:0,...v:number[]|[string])=>R):R; const r=f((...v)=>v.length)",
      "number",
    ),
    (
      "declare function f<T extends unknown[]|[],R>(p:(a:T[0],...v:T)=>R):R; const r=f((...[a,b])=>b)",
      "unknown",
    ),
    (
      r#"declare function f<R>(p:(a?:0,...v:[true]|[false,"s"])=>R):R; const r=f((...v)=>v)"#,
      r#"[a: 0 | undefined, true] | [a: 0 | undefined, false, "s"]"#,
    ),
    (
      "declare function f<T extends unknown[]|[],R>(p:(a:0,...v:T)=>R):T; const r=f((a,b)=>[a,b])",
      "[b: unknown]",
    ),
    (
      "declare function f<T extends any[]>(p:(...v:T)=>void):T; declare const g:(a?:0,...v:[]|[1])=>void; const r=f(g)",
      "[a: 0 | undefined, 1] | [a?: 0 | undefined]",
    ),
    (
      "declare function f<T extends unknown[]|[],R>(p:(a:T[0],...v:T)=>R):R; const r=f((a,b,...v)=>v)",
      "unknown[]",
    ),
    (
      "declare function f<T extends unknown[]|[],R>(p:(a:0,...v:T)=>R):R; const r=f((a,...v)=>v)",
      "unknown[] | []",
    ),
    (
      "declare const g:(...v:readonly number[]|[string,1])=>void; type r0=typeof g extends (a:any,...v:infer R)=>void?R:0; declare const r:r0",
      "(string | number)[]",
    ),
    (
      "declare function f<T extends number[],R>(p:(...v:T)=>R):T; const r=f((a,b)=>b)",
      "[a: number, b: number]",
    ),
    (
      "declare function f<R>(p:(a?:0,...v:[1,...2[]])=>R):R; const r=f((a,b=9)=>b)",
      "number",
    ),
    (
      r#"declare function f<R>(p:(a?:0,...v:["a",1]|["b",2])=>R):R; const r=f((...v)=>v)"#,
      r#"[a: 0 | undefined, "a", 1] | [a: 0 | undefined, "b", 2]"#,
    ),
    (
      "declare function f<T extends unknown[]>(p:(...v:T)=>void):T; declare const g:(a:0,...v:readonly number[]|[string,1])=>void; const r=f(g)",
      "[a: 0, ...v: number[]] | [a: 0, string, 1]",
    ),
    (
      "declare function f<T extends unknown[]>(p:(...v:T)=>void):T; declare const g:(a?:0,...v:number[]|[string])=>void; const r=f(g)",
      "[a?: 0 | undefined, ...v: number[]] | [a: 0 | undefined, string]",
    ),
    (
      "declare function f<R>(p:(a:0,...v:number[]|[string])=>R):R; const r=f((...[a,b])=>b)",
      "string | number",
    ),
    (
      "declare function f<T extends unknown[]|[],R>(p:(a:0,...v:T)=>R):T; const r=f((a,b,...v)=>v)",
      "[b: unknown, ...v: unknown[]]",
    ),
    (
      "declare function f<T extends unknown[]|[],R>(p:(...v:[0,...T])=>R):R; const r=f((a,...v)=>v)",
      "unknown[]",
    ),
    (
      "declare function f<T extends [1]|[2,3],R>(p:(...v:[0,...T])=>R):R; const r=f((...v)=>({v}))",
      "{ v: [0, 1] | [0, 2, 3]; }",
    ),
    (
      "declare function f<T extends any[],R>(p:(a:0,...v:T)=>R):T; const r=f((a,b)=>b)",
      "[b: any]",
    ),
    (
      "declare function f<T extends readonly number[],R>(p:(a:T[0],...v:T)=>R):T; const r=f((...v)=>({v}))",
      "number[]",
    ),
    (
      "declare function f<T extends unknown[]|[],R>(p:(...v:T)=>R):R; const r=f((...v)=>v.length)",
      "number",
    ),
    (
      "declare function f<T extends readonly unknown[]>(p:(a:any,...v:T)=>void):T; declare const g:(a?:0,...v:number[]|[string])=>void; const r=f(g)",
      "number[] | [string]",
    ),
    (
      "declare function f<T extends unknown[],R>(p:(a:0,...v:T)=>R):T; const r=f((a,b,c)=>c)",
      "[b: unknown, c: unknown]",
    ),
    (
      r#"declare function f<R>(p:(a:0,...v:[true]|[false,"s"])=>R):R; const r=f((...v)=>v)"#,
      r#"[a: 0, true] | [a: 0, false, "s"]"#,
    ),
    (
      "declare function f<R>(p:(a:0,...v:[]|[1])=>R):R; const r=f((...v)=>v[0])",
      "0",
    ),
    (
      "declare function f<R>(p:(a?:0,...v:[1,2]|[3,4,5])=>R):R; const r=f((a,b,...v)=>v)",
      "(2 | 1 | 3 | 4 | 5)[]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(p:(...v:[...T,any])=>void):T; declare const g:(...v:number[]|[string])=>void; const r=f(g)",
      "[]",
    ),
    (
      r#"declare function f<R>(p:(a?:0,...v:["a",1]|["b",2])=>R):R; const r=f((...v)=>v.length)"#,
      "3",
    ),
    (
      "declare function f<T extends number[],R>(p:(a:0,...v:T)=>R):T; const r=f((a)=>a)",
      "[]",
    ),
    (
      "declare function f<T extends any[]>(p:(a:any,...v:T)=>void):T; declare const g:(a?:0,...v:[1]|[2,3])=>void; const r=f(g)",
      "[1] | [2, 3]",
    ),
    (
      "declare function f<T extends readonly number[],R>(p:(a:T[0],...v:T)=>R):T; const r=f((...[a,b])=>b)",
      "number[]",
    ),
    (
      r#"declare function f<R>(p:(a?:0,...v:[true]|[false,"s"])=>R):R; const r=f((a,...v)=>v)"#,
      r#"[true] | [false, "s"]"#,
    ),
    (
      "declare function f<R>(p:(...v:[1,2]|[3,4,5])=>R):R; const r=f((...v)=>v)",
      "[1, 2] | [3, 4, 5]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(p:(...v:T)=>void):T; declare const g:(...v:number[]|[string])=>void; const r=f(g)",
      "number[] | [string]",
    ),
    (
      "declare function f<R>(p:(...v:[1,2]|[3,4,5])=>R):R; const r=f((...v)=>v[0])",
      "1 | 3",
    ),
    (
      "declare function f<T extends unknown[]>(p:(a:any,...v:T)=>void):T; declare const g:(a?:0,...v:number[]|[string])=>void; const r=f(g)",
      "number[] | [string]",
    ),
    (
      r#"declare const g:(a:0,...v:["a",1]|["b",2])=>void; type r0=typeof g extends (a:any,...v:infer R)=>void?R:0; declare const r:r0"#,
      r#"["a", 1] | ["b", 2]"#,
    ),
    (
      "declare function f<R>(p:(a:0,...v:[1]|[2,3])=>R):R; const r=f((...[a,b])=>b)",
      "2 | 1",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The members of these types have the same type again with a larger type argument, so that comparing them never ends. After a
/// few levels, TypeScript takes them as related.
#[test]
fn test_alias_keys_of_growing_types() {
  let declarations = [
    "class N<T>{constructor(public x:T){} get(){return this.x} a(){return new N({v:this.x})} b(){return new N([this.x])} c(){return new N(()=>this.x)} d(){return new N(new Map([[1,this.x]]))} }",
    "class M<T>{constructor(public x:T){} get(){return this.x} a(){return new M({v:this.x})} b(){return new M([this.x])} c(){return new M(()=>this.x)} d(){return new M(new Map([[1,this.x]]))} }",
    "interface I<T>{x:T;get():T;a():I<{v:T}>;b():I<T[]>;c():I<()=>T>;d():I<Map<number,T>>}",
    "interface J<T>{x:T;a():J<{v:T}>;b():J<string>}",
    "interface K<T>{x:T;a():K<{v:string}>}",
    "const o=new N(1);",
    "type Q=typeof o;",
  ];
  let declarations = declarations.join(" ");
  for (source, target, expected) in [
    ("Q", "N<number>", true),
    ("Q", "N<string>", false),
    ("Q", "I<number>", true),
    ("Q", "I<string>", false),
    ("Q", "M<number>", true),
    ("Q", "M<string>", false),
    ("M<number>", "Q", true),
    ("I<number>", "Q", true),
    (r#"ReturnType<Q["a"]>"#, "M<{v:number}>", true),
    (r#"ReturnType<Q["a"]>"#, "M<{v:string}>", false),
    (r#"ReturnType<Q["a"]>"#, "I<{v:number}>", true),
    (r#"ReturnType<Q["a"]>"#, "I<{v:1}>", false),
    ("Q", "J<number>", false),
    ("Q", "J<string>", false),
    ("Q", "K<number>", false),
    ("I<1>", "I<number>", true),
    ("I<number>", "I<1>", false),
    ("M<1>", "I<number>", true),
    ("M<number>", "I<1>", false),
    ("Q", "N<unknown>", true),
    ("N<unknown>", "Q", false),
    ("Q", "I<unknown>", true),
    ("Q", "Partial<M<number>>", true),
    ("Q", "Partial<M<string>>", false),
    ("{[K in keyof Q]:Q[K]}", "Q", true),
    ("{[K in keyof Q]:Q[K]}", "I<number>", true),
    ("{[K in keyof Q]:Q[K]}", "I<string>", false),
  ] {
    assert_eq!(
      is_assignable(&declarations, source, target),
      expected,
      "{source} | {target}"
    );
  }
  let declarations = [
    "type A<T>={v:T;a:A<T[]>;b:A<{v:T}>;c:A<()=>T>};",
    "type B<T>={v:T;a:B<T[]>;b:B<{v:T}>;c:B<()=>T>};",
    "interface G<T>{v:T;a:G<T[]>;b:G<{v:T}>;c:G<()=>T>}",
    "interface H<T>{v:T;a:H<T[]>;b:H<{v:T}>;c:H<string>}",
    "type W<T>={v:T;n:W<T[]>|null};",
    "type V<T>={v:T;n:V<T[]>|null};",
    "interface F1<T>{(x:T):F1<T[]>;p:T}",
    "interface F2<T>{(x:T):F2<T[]>;p:T}",
  ];
  let declarations = declarations.join(" ");
  for (source, target, expected) in [
    ("A<1>", "B<number>", true),
    ("A<1>", "B<string>", false),
    ("A<number>", "B<1>", false),
    ("A<1>", "G<number>", true),
    ("G<1>", "H<number>", false),
    ("H<1>", "G<number>", false),
    ("G<1>", "A<1>", true),
    ("W<1>", "V<number>", true),
    ("W<1>", "V<string>", false),
    ("F1<1>", "F2<1>", true),
    ("F1<1>", "F2<number>", false),
    ("F1<number>", "F2<1>", false),
    ("F1<number>", "F2<string>", false),
  ] {
    assert_eq!(
      is_assignable(&declarations, source, target),
      expected,
      "{source} | {target}"
    );
  }
}

/// Each function in a long list of arguments only takes a few steps.
#[test]
fn test_alias_keys_of_many_callbacks() {
  for (argument, expected) in [
    ("() => 1", "() => number"),
    ("(a: number) => a", "(a: number) => number"),
    ("{ a: () => 1 }", "{ a: () => number; }"),
  ] {
    let arguments = vec![argument; 400].join(", ");
    let declarations = format!("declare function f<T>(...args: T[]): T; const r = f({arguments})");
    assert_type(&declarations, "typeof r", expected);
  }
}

/// A function that returns another one with `this` in it belongs to the object of the method.
#[test]
fn test_alias_keys_of_returned_receivers() {
  for (declarations, expected) in [
    (
      "class A{m(){return ()=>this}} class B extends A{y=1} declare const b:B; const r=b.m",
      "() => () => B",
    ),
    (
      "class A{m(){return ()=>this}} class B extends A{y=1} declare const b:B; const r=b.m()",
      "() => B",
    ),
    (
      "class A{m(){return ()=>this}} declare const b:A; const r=b.m",
      "() => () => A",
    ),
    (
      "class A{m(){return {a:()=>this}}} class B extends A{y=1} declare const b:B; const r=b.m",
      "() => { a: () => B; }",
    ),
    (
      "class A{m(){return {a:()=>this}}} class B extends A{y=1} declare const b:B; const r=b.m().a()",
      "B",
    ),
    (
      "class A{f=()=>this} class B extends A{y=1} declare const b:B; const r=b.f",
      "() => B",
    ),
    (
      "class A{f=()=>()=>this} class B extends A{y=1} declare const b:B; const r=b.f",
      "() => () => B",
    ),
    (
      "class A{f={g:()=>()=>this}} class B extends A{y=1} declare const b:B; const r=b.f.g",
      "() => () => B",
    ),
    (
      "class A{m(){return ()=>()=>()=>this}} class B extends A{y=1} declare const b:B; const r=b.m",
      "() => () => () => () => B",
    ),
    (
      "class A{m(){return ()=>[this]}} class B extends A{y=1} declare const b:B; const o={k:b.m}; const r=o.k",
      "() => () => B[]",
    ),
    (
      r#"class A{m(){return ()=>this}} class B extends A{y=1} const r=null! as B["m"]"#,
      "() => () => B",
    ),
    (
      "class A{p=1;m(){return ()=>this}} class B extends A{y=1} declare const z:B&{z:1}; const r=z.m()",
      "() => B & { z: 1; }",
    ),
    (
      "class A<T>{constructor(public x:T){} m(){return ()=>this}} class B extends A<string>{y=1} declare const b:B; const r=b.m",
      "() => () => B",
    ),
    (
      "class A<T>{constructor(public x:T){} m(){return ()=>this.x}} class B extends A<string>{y=1} declare const b:B; const r=b.m",
      "() => () => string",
    ),
    (
      "class A{m=function(this:A){return ()=>this}} declare const b:A; const r=b.m",
      "(this: A) => () => A",
    ),
    (
      "class A{static m(){return ()=>this}} const r=A.m",
      "() => () => typeof A",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// `NoInfer<T>` tells nothing about `T`, and `flat()` opens as many levels as its argument says.
#[test]
fn test_alias_keys_of_blocked_inference() {
  for (declarations, expected) in [
    (
      r#"declare function read<T>(value: T): NoInfer<T>; const r=read("a")"#,
      "string",
    ),
    (
      r#"declare function read<T>(value: T): NoInfer<T>|1; const r=read("a")"#,
      "string | 1",
    ),
    (r#"declare function read<T>(value: T): T; const r=read("a")"#, r#""a""#),
    (
      r#"declare function read<T>(value: T, b:NoInfer<T>): T; const r=read("a","a")"#,
      r#""a""#,
    ),
    (
      r#"declare function read<T extends string>(value: T, b:NoInfer<T>): T; const r=read("a","a")"#,
      r#""a""#,
    ),
    (
      "declare function read<T extends unknown>(value: T, b?:{a:NoInfer<T>}): T; const r=read({x:1},{a:{x:2}})",
      "{ x: number; }",
    ),
    (
      "declare function read<T extends unknown>(value: NoInfer<T>): T; const r=read({x:1})",
      "unknown",
    ),
    (
      r#"declare function read<T extends string>(value: NoInfer<T>): T; const r=read("a")"#,
      "string",
    ),
    (
      r#"declare function read<T extends string>(value: NoInfer<T>[],b:T): T; const r=read(["b"],"b")"#,
      r#""b""#,
    ),
    (
      r#"declare function read<T>(value: NoInfer<T>[],b:T): T; const r=read([()=>"x"],()=>"b")"#,
      "() => string",
    ),
    (
      r#"declare function read<T,U>(value: T,b:(x:NoInfer<T>)=>U): U; const r=read("a",x=>x)"#,
      "string",
    ),
    (
      r#"declare function read<T,U>(value: T,b:(x:NoInfer<T>)=>U): U; const r=read("a" as const,x=>x)"#,
      r#""a""#,
    ),
    (
      "declare function read<T,U>(value: T,b:(x:NoInfer<T>)=>U): U; const r=read({a:1},x=>x.a)",
      "number",
    ),
    (
      "declare function read<T,U>(value: T,b:(x:NoInfer<T>)=>U): U; const r=read({a:1},x=>x)",
      "{ a: number; }",
    ),
    (r#"function f<T>(x:NoInfer<T>){return x} const r=f<"a">("a")"#, r#""a""#),
    (
      r#"function f<T>(x:T){const y:NoInfer<T>=x;return y} const r=f("a")"#,
      r#""a""#,
    ),
    (
      r#"function f<T>(x:T){const y:NoInfer<T>=x;return [y]} const r=f("a")"#,
      "string[]",
    ),
    (
      r#"function f<T extends string>(x:T){const y:NoInfer<T>=x;return {y}} const r=f("a")"#,
      r#"{ y: "a"; }"#,
    ),
    (
      r#"function f<T extends {a:string}>(x:T){const y:NoInfer<T>=x;return y.a} const r=f({a:"a"})"#,
      "string",
    ),
    (
      r#"function f<T extends {a:string}>(x:NoInfer<T>){return x.a} const r=f({a:"a"})"#,
      "string",
    ),
    (
      r#"function f<T extends {a:string}>(x:NoInfer<T>){return x["a"]} const r=f<{a:"b"}>({a:"b"})"#,
      "string",
    ),
    (
      r#"function g<T>(x:T){return x} function f<T extends string>(x:NoInfer<T>){return g(x)} const r=f<"a">("a")"#,
      r#""a""#,
    ),
    (
      r#"declare function f<T>(a:T[],b:NoInfer<T>):T; const r=f(["a","b"],"a")"#,
      "string",
    ),
    (
      r#"declare function f<T>(a:T[],b:NoInfer<T>[]):T; const r=f([1,"b"],[1])"#,
      "string | number",
    ),
    (
      r#"declare function f<T>(a:()=>T,b:NoInfer<T>):T; const r=f(()=>"a","a")"#,
      "string",
    ),
    (
      r#"declare function f<T>(a:{a:T},b:NoInfer<{a:T}>):T; const r=f({a:"a"},{a:"b"})"#,
      "string",
    ),
    (
      r#"declare function f<T extends string>(a:NoInfer<T>|T):T; const r=f("a")"#,
      r#""a""#,
    ),
    (r#"declare function f<T>(a:NoInfer<T>|T):T; const r=f("a")"#, r#""a""#),
    (
      "declare function f<T>(a:NoInfer<T>|(()=>T)):T; const r=f(()=>1)",
      "number",
    ),
    (
      r#"declare function f<T>(p:T,q:NoInfer<T>|(()=>T)):T; const r=f(()=>"x",()=>()=>"y")"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(a:NoInfer<T>):"1"; declare function f(a:any):"2"; const r=f(1)"#,
      r#""1""#,
    ),
    (
      r#"declare function f<T>(b:T,a:NoInfer<T>):"1"; declare function f(...a:any):"2"; const r=f(1,"a")"#,
      r#""2""#,
    ),
    (
      r#"declare function f<T>(b:T,a:NoInfer<T>):"1"; declare function f(...a:any):"2"; const r=f(1,2)"#,
      r#""1""#,
    ),
    (
      r#"interface I<T>{a:NoInfer<T>} declare const x:I<"a">; const r=x.a"#,
      r#""a""#,
    ),
    (
      r#"class C<T>{constructor(public a:NoInfer<T>,b:T){} get(){return this.a}} const r=new C("a","a").get()"#,
      "string",
    ),
    (
      r#"class C<T>{constructor(public a:NoInfer<T>,b:T){} get(){return this.a}} const r=new C("a" as const,"a" as const).get()"#,
      r#""a""#,
    ),
    (r#"const r=([["a"]] as const).flat(0)[0]"#, r#"readonly ["a"]"#),
    (r#"const r=(["a"] as const).flat(0)[0]"#, r#""a""#),
    (r#"const r=([[["a"]]] as const).flat(2)[0]"#, r#""a""#),
    (r#"const r=([[["a"]],1] as const).flat(2)"#, r#"("a" | 1)[]"#),
    (r#"const r=([[["a"]],1] as const).flat(1)"#, r#"(1 | readonly ["a"])[]"#),
    (r#"const r=([[["a"]],1] as const).flat(3)"#, r#"("a" | 1)[]"#),
    (
      r#"declare const d:number; const r=([[["a"]],1] as const).flat(d)"#,
      r#"FlatArray<1 | readonly [readonly ["a"]], 0 | 1 | 2 | -1 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20>[]"#,
    ),
    (
      r#"declare const d:0|1; const r=([[["a"]],1] as const).flat(d)"#,
      r#"FlatArray<1 | readonly [readonly ["a"]], 0 | -1>[]"#,
    ),
    (
      r#"declare const d:0|1|undefined; const r=([[["a"]],1] as const).flat(d)"#,
      r#"FlatArray<1 | readonly [readonly ["a"]], 0 | -1>[]"#,
    ),
    (
      r#"const r=([[["a"]],1] as const).flat(undefined)"#,
      r#"FlatArray<1 | readonly [readonly ["a"]], 0 | 1 | 2 | -1 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20>[]"#,
    ),
    (
      r#"const r=([[["a"]],1] as const).flat(-1)"#,
      r#"(readonly [readonly [readonly ["a"]], 1])[]"#,
    ),
    (
      r#"const r=([[["a"]],1] as const).flat(Infinity)"#,
      r#"FlatArray<1 | readonly [readonly ["a"]], 0 | 1 | 2 | -1 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20>[]"#,
    ),
    (
      r#"const r=[1,[2,["a"]]].flat(Infinity)"#,
      "FlatArray<number | (number | string[])[], 0 | 1 | 2 | -1 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20>[]",
    ),
    (r#"const r=[1,[2,["a"]]].flat(20)"#, "(string | number)[]"),
    (r#"const r=[1,[2,["a"]]].flat(21)"#, "(string | number)[]"),
    (
      "interface L extends Array<1>{} declare const n:L; const r=[n].flat()",
      "1[]",
    ),
    (
      "interface L extends Array<1>{} declare const n:L[]; const r=n.flat(2)",
      "1[]",
    ),
    ("interface L {a:1} declare const n:L[]; const r=n.flat(2)", "L[]"),
    (r#"const r=["a","b"].flat()"#, "string[]"),
    ("const r=[()=>1].flat()", "(() => number)[]"),
    ("declare const a:any[][]; const r=a.flat()", "any[]"),
    ("declare const a:unknown[]; const r=a.flat()", "unknown[]"),
    ("const r=[].flat()", "never[]"),
    ("declare const a:(string[]&{a:1})[]; const r=a.flat()", "string[]"),
    ("declare const a:Set<1>[]; const r=a.flat()", "Set<1>[]"),
    ("declare const a:[1,...string[]][]; const r=a.flat()", "(string | 1)[]"),
    (
      r#"function first<T>(x:T){return [x].flat()[0]} const r=first("a")"#,
      r#""a""#,
    ),
    (
      r#"function first<T>(x:T){return [x].flat()[0]} const r=first("a" as const)"#,
      r#""a""#,
    ),
    (
      r#"function first<T>(x:T){return [x].flat()} const r=first("a" as const)"#,
      r#""a"[]"#,
    ),
    (
      r#"function first<T>(x:T){return [x].flat()} const r=first(["a"] as const)"#,
      r#""a"[]"#,
    ),
    (
      r#"function first<T>(x:T){return [x].flat(2)} const r=first([["a"]] as const)"#,
      r#""a"[]"#,
    ),
    (
      r#"function first<T>(x:T){return [x].flat(0)} const r=first([["a"]] as const)"#,
      r#"(readonly [readonly ["a"]])[]"#,
    ),
    (
      r#"function first<T>(x:T){return [[x],1].flat(2)} const r=first(["a"] as const)"#,
      r#"(number | "a")[]"#,
    ),
    (
      r#"function first<T>(x:T[]){return x.flat()} const r=first(["a"] as const)"#,
      r#""a"[]"#,
    ),
    (
      r#"function first<T>(x:T[]){return x.flat()} const r=first([["a" as const]])"#,
      r#""a"[]"#,
    ),
    (
      r#"function first<T>(x:T[]){return x.flat()[0]} const r=first([["a" as const]])"#,
      r#""a""#,
    ),
    (
      r#"function first<T extends string>(x:T){return [x].flat()[0]} const r=first("a")"#,
      r#""a""#,
    ),
    (
      r#"function first<T extends string[]>(x:T){return x.flat()[0]} const r=first(["a"])"#,
      "string",
    ),
    (
      r#"function first<T extends string[]>(x:T){return [x].flat()[0]} const r=first(["a"])"#,
      "string",
    ),
    (
      r#"class Box<T>{constructor(public x:T){} get(){return [this.x].flat()[0]}} const r=new Box("a" as const).get()"#,
      r#""a""#,
    ),
    (
      r#"class Box<T>{constructor(public x:T){} get(){return [this.x].flat()[0]}} const r=new Box("a").get()"#,
      "string",
    ),
    (
      r#"class Box<T>{constructor(public x:T[]){} get(){return this.x.flat()}} const r=new Box(["a",["b"]]).get()"#,
      "string[]",
    ),
    (
      r#"class Box<T>{constructor(public x:T[]){} get(d=1){return this.x.flat(d)}} const r=new Box(["a",["b"]]).get()"#,
      "FlatArray<string | string[], 0 | 1 | 2 | -1 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20>[]",
    ),
    (
      r#"function make<T>(x: T) { return (a = x) => a } const r=make("E" as const)()"#,
      r#""E""#,
    ),
    (
      r#"function make<T>(x: T) { return (a = x) => x } const r=make("E" as const)()"#,
      r#""E""#,
    ),
    (
      r#"function make<T>(x: T) { return (a = x, b=a) => b } const r=make("E" as const)()"#,
      r#""E""#,
    ),
    (
      r#"function make<T>(x: T) { return (a = x, ...b:T[]) => b } const r=make("E" as const)()"#,
      r#""E"[]"#,
    ),
    (
      r#"function make<T>(x: T) { return (a = {x}, [b]=[x]) => [a,b] as const } const r=make("E" as const)()"#,
      r#"readonly [{ x: "E"; }, "E"]"#,
    ),
    (
      r#"function make<T>(x: T) { return ({a}={a:x}) => a } const r=make("E" as const)()"#,
      r#""E""#,
    ),
    (
      r#"function make<T>(x: T) { return function(a = x){ return a } } const r=make("E" as const)()"#,
      r#""E""#,
    ),
    (
      r#"function make<T>(x: T) { return (a = x) => a } const r=make("E" as const)"#,
      r#"(a?: "E") => "E""#,
    ),
    (
      r#"function make<T>(x: T) { return (a = x) => a } const r=make("E")"#,
      "(a?: string) => string",
    ),
    (
      "function make<T>(x: T) { return (a = x) => a } const r=make({a:1})",
      "(a?: { a: number; }) => { a: number; }",
    ),
    (
      "function make<T>(x: T) { return (a = [x]) => a } const r=make(1)()",
      "number[]",
    ),
    (
      r#"function make<T>(x: T) { return (a = 1, b = x) => [a,b] } const r=make("E" as const)()"#,
      r#"(number | "E")[]"#,
    ),
    (
      r#"function make<T>(x: T) { return {m(a = x){return a}} } const r=make("E" as const).m()"#,
      r#""E""#,
    ),
    (
      r#"function make<T>(x: T) { return (a = x) => (b = a) => b } const r=make("E" as const)()()"#,
      r#""E""#,
    ),
    (
      r#"function make<T>(x: T) { return (f = (y:T) => y) => f(x) } const r=make("E" as const)()"#,
      r#""E""#,
    ),
    (
      r#"class Box<T> { constructor(public x: T) {} get() { return (a = this.x) => a } } const r=new Box("E" as const).get()()"#,
      r#""E""#,
    ),
    (
      r#"class Box<T> { constructor(public x: T) {} get(b = this.x) { return (a = b) => a } } const r=new Box("E" as const).get()()"#,
      r#""E""#,
    ),
    (
      r#"class Box<T> { constructor(public x: T) {} get = (b = this.x) => b } const r=new Box("E" as const).get()"#,
      r#""E""#,
    ),
    (
      r#"declare const f:<T>(p:T,q:T)=>T; const r=f(()=>"x",()=>"b")"#,
      "() => string",
    ),
    (
      r#"declare const f:<T>(p:NoInfer<T>,q:T)=>T; const r=f(()=>"x",()=>"b")"#,
      "() => string",
    ),
    (
      r#"declare const f:<T>(p:T,q:NoInfer<T>)=>T; const r=f(()=>"x",()=>"b")"#,
      "() => string",
    ),
    (
      r#"declare const f:<T>(p:T,q:NoInfer<T>[])=>T; const r=f(()=>"x",[()=>"b"])"#,
      "() => string",
    ),
    (
      r#"declare const f:<T>(p:T,q:{a:NoInfer<T>})=>T; const r=f(()=>"x",{a:()=>"b"})"#,
      "() => string",
    ),
    (
      r#"declare const f:<T>(p:{a:NoInfer<T>},q:T)=>T; const r=f({a:()=>"b"},()=>"x")"#,
      "() => string",
    ),
    (
      r#"declare const f:<T>(p:T,q:unknown[])=>T; const r=f(()=>"x",[()=>"b"])"#,
      r#"() => "x""#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The arguments of a generic type decide about a comparison if TypeScript can tell the variance of each parameter.
#[test]
fn test_alias_keys_of_variances() {
  for (declarations, expected) in [
    (
      "class A<T>{f<U>(x:U){return null! as T}} ; declare const r:A<1> extends A<number>?1:2",
      "1",
    ),
    (
      "class A<T>{f<U>(x:U){return [null! as T]}} ; declare const r:A<1> extends A<number>?1:2",
      "1",
    ),
    (
      "class A<T>{f<U>(x:U){return [x,null! as T]}} ; declare const r:A<1> extends A<number>?1:2",
      "1",
    ),
    (
      "class A<T>{f<U>(x:U){return [x] as const}} ; declare const r:A<1> extends A<number>?1:2",
      "1",
    ),
    (
      "class A<T>{f<U extends T>(x:U){return 1}} ; declare const r:A<1> extends A<number>?1:2",
      "1",
    ),
    (
      "class A<T>{f<U extends T>(x:U):U{return x}} ; declare const r:A<1> extends A<number>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T extends string?1:2} declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:[T] extends [string]?1:2} declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:string extends T?1:2} declare const r:A<1> extends A<number>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:string extends T?1:2} declare const r:A<{a:1}> extends A<{a:1;b:2}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:string extends T?1:2} declare const r:A<1|2> extends A<1>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:string extends T?1:2} declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:T extends string?T:2} declare const r:A<{a:1}> extends A<{a:1;b:2}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:T extends string?T:2} declare const r:A<1|2> extends A<1>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:T extends string?T:2} declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:keyof T} declare const r:A<1> extends A<number>?1:2",
      "2",
    ),
    (
      r#"interface A<T>{x:keyof T} declare const r:A<"a"> extends A<string>?1:2"#,
      "2",
    ),
    (
      "interface A<T>{x:keyof T} declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
    (
      r#"interface A<T>{x:{[K in keyof T]:1}[keyof T]} declare const r:A<"a"> extends A<string>?1:2"#,
      "1",
    ),
    (
      "interface A<T>{x:Extract<T,string>} declare const r:A<{a:1}> extends A<{a:1;b:2}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:Extract<T,string>} declare const r:A<1|2> extends A<1>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:Extract<T,string>} declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
    (
      "interface R<T>{r:T extends string?1:2} interface A<T>{x:R<T>} declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:Uppercase<T&string>} declare const r:A<{a:1}> extends A<{a:1;b:2}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:Uppercase<T&string>} declare const r:A<1|2> extends A<1>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:Uppercase<T&string>} declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:A<T>|null;y:T extends string?1:2} declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
    (
      "type A<T>={x:T extends string?1:2}; declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
    (
      "type A<T>={x:[T] extends [string]?1:2}; declare const r:A<1> extends A<any>?1:2",
      "1",
    ),
    (
      "type A<T>={x:[T] extends [string]?1:2}; declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
    (
      "type A<T>={x:string extends T?1:2}; declare const r:A<1> extends A<number>?1:2",
      "2",
    ),
    (
      r#"type A<T>={x:string extends T?1:2}; declare const r:A<"a"> extends A<string>?1:2"#,
      "2",
    ),
    (
      "type A<T>={x:string extends T?1:2}; declare const r:A<{a:1}> extends A<{a:1;b:2}>?1:2",
      "2",
    ),
    (
      "type A<T>={x:string extends T?1:2}; declare const r:A<1> extends A<any>?1:2",
      "1",
    ),
    (
      "type A<T>={x:string extends T?1:2}; declare const r:A<1|2> extends A<1>?1:2",
      "2",
    ),
    (
      "type A<T>={x:string extends T?1:2}; declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
    (
      "type A<T>={x:T extends string?T:2}; declare const r:A<{a:1}> extends A<{a:1;b:2}>?1:2",
      "2",
    ),
    (
      "type A<T>={x:T extends string?T:2}; declare const r:A<1|2> extends A<1>?1:2",
      "2",
    ),
    (
      "type A<T>={x:T extends string?T:2}; declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
    ("type A<T>={x:keyof T}; declare const r:A<1> extends A<number>?1:2", "2"),
    (
      r#"type A<T>={x:keyof T}; declare const r:A<"a"> extends A<string>?1:2"#,
      "2",
    ),
    (
      "type A<T>={x:keyof T}; declare const r:A<{a:1}> extends A<{a:string}>?1:2",
      "2",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A comparison ends when both sides repeat a declaration for the third time. The order of the properties decides which one comes first.
#[test]
fn test_alias_keys_of_repeated_types() {
  for (declarations, expected) in [
    (
      "interface A<T>{f(x:T):void} interface B<T>{f(x:T):void} declare const r:A<A<1>> extends B<B<2>>?1:2",
      "2",
    ),
    (
      "interface A<T>{f(x:T):void} interface B<T>{f(x:T):void} declare const r:A<A<A<1>>> extends B<B<B<2>>>?1:2",
      "1",
    ),
    (
      "interface A<T>{f(x:T):void} interface B<T>{f(x:T):void} declare const r:A<A<A<A<1>>>> extends B<B<B<B<2>>>>?1:2",
      "1",
    ),
    (
      "interface A<T>{f(x:T):void} interface B<T>{x:T} declare const r:A<A<A<A<1>>>> extends B<B<B<B<2>>>>?1:2",
      "2",
    ),
    (
      "interface A<T>{f(x:T):void} interface B<T>{f(x:T):void} declare const r:A<A<A<1>>> extends B<B<B<number>>>?1:2",
      "1",
    ),
    (
      "interface A<T>{f(x:T):void} interface B<T>{x:T} declare const r:A<A<A<A<1>>>> extends B<B<B<B<number>>>>?1:2",
      "2",
    ),
    (
      "interface A<T>{f(x:T):void} interface B<T>{f(x:T):void} declare const r:A<A<A<{a:1}>>> extends B<B<B<{b:1}>>>?1:2",
      "1",
    ),
    (
      "interface G<T>{v:T;c:G<()=>T>} interface H<T>{v:T;c:H<string>} ; declare const r:(G<1>) extends H<number>?1:2",
      "2",
    ),
    (
      "interface G<T>{v:T;a:G<T[]>} interface H<T>{v:T;a:H<string>} ; declare const r:(G<1>) extends H<number>?1:2",
      "2",
    ),
    (
      "interface G<T>{v:T;a:G<{v:T}>} interface H<T>{v:T;a:H<string>} ; declare const r:(G<1>) extends H<number>?1:2",
      "2",
    ),
    (
      "type G<T>={v:T;a:G<T[]>}; type H<T>={v:T;a:H<string>}; declare const r:(G<1>) extends H<number>?1:2",
      "2",
    ),
    (
      "interface G<T>{v:T;a:G<T[]>} interface H<T>{v:T;a:H<string>} ; declare const r:(G<string>) extends H<string>?1:2",
      "2",
    ),
    (
      "interface G<T>{v:T;a:G<T[]>} interface H<T>{v:T;a:H<T>} ; declare const r:(G<string>) extends H<string>?1:2",
      "2",
    ),
    (
      "interface G<T>{v:T;a:G<{v:T}>;b:G<T[]>} interface H<T>{v:T;a:H<{v:T}>;b:H<string>} ; declare const r:(G<1>) extends H<number>?1:2",
      "2",
    ),
    (
      "interface G<T>{v:T;a:G<T[]>[]} type H<T>={a:H<T>[];v:T}; declare const r:(G<number>) extends H<number>?1:2",
      "2",
    ),
    (
      "interface G<T>{v:T;a:G<T[]>} type H<T>={a:H<T>;v:T}; declare const r:(G<number>) extends H<number>?1:2",
      "2",
    ),
    (
      "interface G<T>{a:G<T[]>} type H<T>={a:H<T>}; declare const r:(G<number>) extends H<number>?1:2",
      "1",
    ),
    (
      "interface G<T>{a:G<T[]>;v:1} interface H<T>{a:H<T>;v:T} ; declare const r:(G<number>) extends H<number>?1:2",
      "1",
    ),
    (
      "interface G<T>{a:G<T[]>[];v:1} interface H<T>{a:H<T>[];v:T} ; declare const r:(G<number>) extends H<number>?1:2",
      "1",
    ),
    (
      "interface G<T>{a:G<T[]>;v:T} interface H<T>{a:H<T>;v:T} ; declare const r:(G<number>) extends H<number>?1:2",
      "2",
    ),
    (
      "type R=((...r:true[])=>1) extends ((...r:(infer V1)[])=>1)?[V1]:0; declare const r:R",
      "[true]",
    ),
    (
      "type R=((r:1[])=>1)[] extends ((r:(infer V1)[])=>1)[]?[V1]:0; declare const r:R",
      "[1]",
    ),
    (
      "type R=Set<(r:Set<1>)=>1> extends Set<(r:Set<1>)=>1>?1:0; declare const r:R",
      "1",
    ),
    (
      "type R=((r:(1|2)[])=>1)[] extends ((r:(1)[])=>1)[]?1:0; declare const r:R",
      "1",
    ),
    (
      "class A<T>{get(){return null! as T}} class B<T>{get(){return null! as T}} declare const r:A<A<A<1>>> extends B<B<B<2>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get(){return null! as T}} class B<T>{get(){return null! as T}} declare const r:A<A<A<A<1>>>> extends B<B<B<B<2>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get(){return null! as T}} class B<T>{get(){return null! as T}} declare const r:A<A<A<A<A<1>>>>> extends B<B<B<B<B<2>>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get(){return null! as T}} class B<T>{get(){return null! as T}} declare const r:A<A<A<A<A<A<1>>>>>> extends B<B<B<B<B<B<2>>>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get(){return null! as T}} class B<T>{get(){return null! as T}} declare const r:A<A<A<number>>> extends B<B<B<1>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get(){return null! as T}} class B<T>{get(){return null! as T}} declare const r:A<A<A<A<number>>>> extends B<B<B<B<1>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get(){return null! as T}} class B<T>{get(){return null! as T}} declare const r:A<A<A<A<A<number>>>>> extends B<B<B<B<B<1>>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get(){return null! as T}} class B<T>{get(){return null! as T}} declare const r:A<A<A<A<A<A<number>>>>>> extends B<B<B<B<B<B<1>>>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get(){return null! as T}} class B<T>{get(){return null! as T}} declare const r:A<A<A<{a:1}>>> extends B<B<B<{b:1}>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get(){return null! as T}} class B<T>{get(){return null! as T}} declare const r:A<A<A<A<{a:1}>>>> extends B<B<B<B<{b:1}>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get(){return null! as T}} class B<T>{get(){return null! as T}} declare const r:A<A<A<A<A<{a:1}>>>>> extends B<B<B<B<B<{b:1}>>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get(){return null! as T}} class B<T>{get(){return null! as T}} declare const r:A<A<A<A<A<A<{a:1}>>>>>> extends B<B<B<B<B<B<{b:1}>>>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get():T{return null!}} class B<T>{get():T{return null!}} declare const r:A<A<A<1>>> extends B<B<B<2>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get():T{return null!}} class B<T>{get():T{return null!}} declare const r:A<A<A<A<1>>>> extends B<B<B<B<2>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get():T{return null!}} class B<T>{get():T{return null!}} declare const r:A<A<A<A<A<1>>>>> extends B<B<B<B<B<2>>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get():T{return null!}} class B<T>{get():T{return null!}} declare const r:A<A<A<A<A<A<1>>>>>> extends B<B<B<B<B<B<2>>>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get():T{return null!}} class B<T>{get():T{return null!}} declare const r:A<A<A<number>>> extends B<B<B<1>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get():T{return null!}} class B<T>{get():T{return null!}} declare const r:A<A<A<A<number>>>> extends B<B<B<B<1>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get():T{return null!}} class B<T>{get():T{return null!}} declare const r:A<A<A<A<A<number>>>>> extends B<B<B<B<B<1>>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get():T{return null!}} class B<T>{get():T{return null!}} declare const r:A<A<A<A<A<A<number>>>>>> extends B<B<B<B<B<B<1>>>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get():T{return null!}} class B<T>{get():T{return null!}} declare const r:A<A<A<{a:1}>>> extends B<B<B<{b:1}>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get():T{return null!}} class B<T>{get():T{return null!}} declare const r:A<A<A<A<{a:1}>>>> extends B<B<B<B<{b:1}>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get():T{return null!}} class B<T>{get():T{return null!}} declare const r:A<A<A<A<A<{a:1}>>>>> extends B<B<B<B<B<{b:1}>>>>>?1:2",
      "1",
    ),
    (
      "class A<T>{get():T{return null!}} class B<T>{get():T{return null!}} declare const r:A<A<A<A<A<A<{a:1}>>>>>> extends B<B<B<B<B<B<{b:1}>>>>>>?1:2",
      "1",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// Such types also end in the calls of generic functions.
#[test]
fn test_alias_keys_of_endless_types() {
  for (declarations, expected) in [
    (
      "interface G{b:G;v:number[]} type H<T>={a:H<Set<T>>;b:H<{v:T}>;v:T[]}; declare const r:(G) extends H<number>?1:2",
      "2",
    ),
    (
      "interface G{a:()=>G;b:G;v:string} interface H{a:()=>H;b:H;v:string} declare const r:(G) extends H?1:2",
      "1",
    ),
    (
      "type G<T>={a:()=>G<T[]>;v:{w:T}}; type H={a:()=>H;v:number[]}; declare const r:(G<1>) extends H?1:2",
      "2",
    ),
    (
      "type G<T>={a:{n:G<T|string>};b:G<string>;v:{w:T}}; type H={a:{n:H};b:H;v:string}; declare const r:(G<1|2>) extends H?1:2",
      "2",
    ),
    (
      "type G={a:G|null;v:number}; interface H<T>{a:H<()=>T>|null;v:T[]} declare const r:(G) extends H<1>?1:2",
      "2",
    ),
    (
      "type G<T>={a:{n:G<T>};v:{w:T}}; interface H<T>{v:{w:T}} declare function f<T>(x:H<T>):T; declare const g:G<string>; const r=f(g)",
      "string",
    ),
    (
      "interface G<T>{a:()=>G<()=>T>;v:T} type H<T>={v:T}; declare const r:(G<unknown>) extends H<unknown>?1:2",
      "1",
    ),
    (
      "interface G{a:G[];b:{n:G};v:string} type H={b:()=>H;v:1}; declare const r:(G) extends H?1:2",
      "2",
    ),
    (
      "interface G<T>{v:T;a:()=>G<T>;b:G<string>} type H<T>={a:()=>H<T[]>;b:H<T[]>}; declare const r:(G<number>) extends H<string>?1:2",
      "1",
    ),
    (
      "type G<T>={v:{w:T};a:G<[T]>[]}; interface H{v:number;a:H[]} declare const r:(G<1>) extends H?1:2",
      "2",
    ),
    (
      "interface G<T>{v:()=>T;a:{n:G<string>}} interface H{v:number;a:{n:H}} declare const r:(G<1|2>) extends H?1:2",
      "2",
    ),
    (
      "type G={v:number[];a:G}; type H<T>={v:T;a:H<string>}; declare const r:(G) extends H<string>?1:2",
      "2",
    ),
    (
      "interface G<T>{v:{w:T};a:{n:G<[T]>};b:G<{v:T}>[]} type H={v:string;a:{n:H}}; declare const r:(G<number>) extends H?1:2",
      "2",
    ),
    (
      "interface G<T>{a:G<T>[];b:G<Set<T>>} type H={a:H[];b:H;v:string}; declare const r:(G<1>) extends H?1:2",
      "2",
    ),
    (
      "interface G<T>{a:G<()=>T>;v:T[]} interface H<T>{a:H<T>} declare const r:(G<string>) extends H<unknown>?1:2",
      "1",
    ),
    (
      "interface G<T>{v:T;a:{n:G<()=>T>}} interface H<T>{v:unknown;a:{n:H<Set<T>>}} declare function f<T>(x:H<T>):T; declare const g:G<unknown>; const r=f(g)",
      "unknown",
    ),
    (
      "interface G<T>{v:()=>T;a:()=>G<[T]>;b:G<Set<T>>[]} type H={v:1;a:()=>H}; declare const r:(G<unknown>) extends H?1:2",
      "2",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A call of one of several functions needs an argument that all of them accept.
#[test]
fn test_alias_keys_of_calls_of_unions() {
  for (declarations, expected) in [
    (
      "declare const f:{(p0:{a:1}):null;():null}|(<T>(p0:T)=>T); const r=f(()=>1)",
      "(() => 1) | null",
    ),
    (
      "declare const f:{(p0:{a:1}):null;<T>(p0:T):T}; const r=f(()=>1)",
      "() => 1",
    ),
    (
      "declare const f:{<T>(p0:{a:1}&T):null;<T>(p0:T):T}; const r=f(()=>1)",
      "() => 1",
    ),
    (
      "declare const f:{<T>(p0:{a:1}&T):T}; const r=f(Object.assign(()=>1,{a:1} as const))",
      "(() => 1) & { readonly a: 1; }",
    ),
    (
      "declare const f:{<T>(p0:((x:1)=>1)&((x:2)=>T)):T}; const r=f(()=>1)",
      "1",
    ),
    ("declare const f:{<T>(p0:{(x:1):T;(x:2):1}):T}; const r=f(()=>1)", "1"),
    (
      "declare const f:{(p0:{(x:1):1;(x:2):1}):1;(p0:any):2}; const r=f(()=>1)",
      "1",
    ),
    (
      "declare const f:{(p0:{(x:1):1;(x:2):2}):1;(p0:any):2}; const r=f(()=>1)",
      "2",
    ),
    (
      "declare const f:{(p0:((x:1)=>1)&((x:2,y:3)=>unknown)):1;(p0:any):2}; const r=f(()=>1)",
      "1",
    ),
    (
      "declare const f:((p0:(x:1)=>1)=>1)|(<T>(p0:(x:2)=>T)=>T); const r=f(()=>1)",
      "1",
    ),
    (
      "declare const f:((p0:(x:1)=>void)=>1)|(<T>(p0:(x:2)=>T)=>T); const r=f(()=>1)",
      "number",
    ),
    (
      r#"declare const f:((p0:(x:"a")=>unknown)=>"r")|(<T>(p0:T)=>T); const r=f(()=>"a")"#,
      r#""r" | (() => string)"#,
    ),
    (
      r#"declare const f:((p0:{a?:1})=>"r")|(<T>(p0:T)=>T); const r=f(()=>"a")"#,
      r#""r" | (() => "a")"#,
    ),
    (
      r#"declare const f:((p0:object)=>"r")|(<T>(p0:T)=>T); const r=f(()=>"a")"#,
      r#""r" | (() => "a")"#,
    ),
    (
      r#"declare const f:((p0:object)=>"r")|(<T>(p0:T[])=>T); const r=f([()=>"a"])"#,
      r#""r" | (() => "a")"#,
    ),
    (
      r#"declare const f:((p0:{a:"a"})=>"r")|(<T>(p0:{a:T})=>T); const r=f({a:"a"})"#,
      r#""a" | "r""#,
    ),
    (
      r#"declare const f:((p0:(x:"a")=>"a")=>"r")|(<T>(p0:(x:"a")=>T)=>T); const r=f(x=>x)"#,
      r#""a" | "r""#,
    ),
    (
      r#"declare const f:((p0:(x:"a")=>unknown)=>"r")|(<T>(p0:(x:T)=>T,p1:T)=>T); const r=f(x=>x,"c")"#,
      "string",
    ),
    (
      "declare const f:(<T extends number>(x:T[])=>T)|((x:number[])=>never); const r=f([1])",
      "1",
    ),
    ("declare const f:(<T>(x:T[])=>T)|((x:1[])=>never); const r=f([1])", "1"),
    (
      "declare const f:(<T extends number>(x:{a:T})=>T)|((x:{a:number})=>never); const r=f({a:1})",
      "1",
    ),
    (
      "declare const f:(<T>(x:[T])=>T)|((x:[number])=>never); const r=f([1])",
      "number",
    ),
    (
      "declare const f:(<T>(x:T[])=>T)|((x:(()=>unknown)[])=>never); const r=f([()=>1])",
      "() => number",
    ),
    (
      "declare const f:(<T>(x:{a:T})=>T)|((x:{a:()=>unknown})=>never); const r=f({a:()=>1})",
      "() => number",
    ),
    (
      "declare const f:(<T>(x:{a:T})=>T)|((x:{a:string|number})=>never); const r=f({a:1})",
      "number",
    ),
    ("declare function f<T>(x:T[]&number[]):T; const r=f([1])", "number"),
    (
      "declare function f<T>(x:{a:T}&{a:number}):T; const r=f({a:1})",
      "number",
    ),
    (
      r#"declare const f:(<T>(p0:()=>T)=>"g")|{(p0:()=>"a"):null;(p0:any):"r";(p0:(v:string)=>unknown):2}|((p0:{a:1})=>2); const r=f(undefined)"#,
      r#"2 | "r" | "g""#,
    ),
    (
      "declare const v:readonly [1,2]|(string|undefined)[]; const r=v.flat()",
      "(string | 1 | 2 | undefined)[]",
    ),
    (
      "declare const f:(<T>(p0:(v:string)=>T)=>T)|(<T>(p0:(v:string)=>T)=>T)|{(p0:(v:string)=>unknown,p1?:(v:string,w:1)=>1):2;(p0:any):1}; const r=f((v:number)=>v)",
      "unknown",
    ),
    (
      r#"declare const f:{<T>(p0:(v:string)=>T):T;(p0:string):"r"}|(<T>(p0:()=>T)=>"g"); const r=f(()=>"a")"#,
      "string",
    ),
    (
      "declare const v:readonly [1,2]|string[]|undefined; const r=v?.flat()",
      "(string | 2 | 1)[] | undefined",
    ),
    (
      r#"declare const v:{k:"a"}[]|[1,...string[]]; const r=v.flat()"#,
      r#"(string | 1 | { k: "a"; })[]"#,
    ),
    (
      "declare const f:(<T,U>(p0:(v:string)=>T)=>T)|{():null;():2}; const r=f(function(v){return v})",
      "string | null",
    ),
    (
      r#"declare const v:{k:"a"}[]|number[]; const r=v.flat()"#,
      r#"(number | { k: "a"; })[]"#,
    ),
    ("declare const v:unknown[]|{k:1}[]; const r=v.flat()", "unknown[]"),
    (
      "declare const v:string[]|(1|2)[]; const r=v.flat()",
      "(string | 2 | 1)[]",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The parameter of one of these functions can wait for the type argument.
#[test]
fn test_alias_keys_of_waiting_parameters_of_unions() {
  for (declarations, expected) in [
    (
      r#"declare const f:(<T extends {a:unknown}>(p0:Partial<T>)=>T)|(()=>1); const r=f({a:"x",b:1})"#,
      "1 | { a: string; b: number; }",
    ),
    (
      r#"declare const f:(<T>(p0:Partial<T>)=>T)|((x:any)=>1); const r=f({a:"x",b:1})"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:{a:T})=>T)|(()=>1); const r=f({a:"x"})"#,
      "string | 1",
    ),
    (
      r#"declare const f:(<T extends unknown[]>(p0:keyof T)=>[T])|((p0:1)=>"2"); declare const an:any; const r=f(an)"#,
      r#"[unknown[]] | "2""#,
    ),
    (
      r#"declare const f:(<T extends {a:1}>(p0:Pick<T,"a">)=>[T])|((p0:{a:1})=>"2"); const r=f({a:1})"#,
      r#""2" | [{ a: 1; }]"#,
    ),
    (
      r#"declare const f:(<T extends {a:1}>(p0:Readonly<T>)=>[T])|(()=>"2"); const r=f({a:1})"#,
      r#""2" | [{ a: 1; }]"#,
    ),
    (
      r#"declare const f:(<T extends {a:1}>(p0:T["a"])=>[T])|(()=>"2"); const r=f(1)"#,
      r#""2" | [{ a: 1; }]"#,
    ),
    ("declare function f<T>(p0:T&number):[T]; const r=f(1)", "[1]"),
    (
      r#"declare const f:(<T extends string>(p0:Awaited<T>)=>T)|((p0:string)=>2); const r=f("a")"#,
      r#""a" | 2"#,
    ),
    (
      "declare function f<T>(p0:Awaited<T>):T; const r=f({a:()=>1})",
      "{ a: () => 1; }",
    ),
    ("declare function f<T>(p0:Awaited<T>):T; const r=f(()=>1)", "() => 1"),
    (
      "declare function f<T>(p0:NoInfer<T>):T; const r=f({a:()=>1})",
      "unknown",
    ),
    (
      r#"declare const f:(<T extends string>(p0:{a:T})=>T)|((x:{a:string}|{b:number})=>"2"); const r=f({a:"x",b:1})"#,
      r#""x" | "2""#,
    ),
    (
      r#"declare const f:(<T extends string>(p0:{a:T})=>T)|((x:{a:string})=>"2"); const r=f({a:"x"})"#,
      r#""x" | "2""#,
    ),
    (
      r#"declare const f:(<T extends string>(p0:{a:T})=>T)|((x:{b:number})=>"2"); const r=f({a:"x",b:1})"#,
      r#""x" | "2""#,
    ),
    (
      r#"declare const f:(<T extends string>(p0:Record<"a",T>)=>T)|((x:{a:string})=>"2"); const r=f({a:"x"})"#,
      r#""x" | "2""#,
    ),
    (
      r#"declare const f:(<T extends string>(p0:Record<"a",T>)=>T)|((x:{b:number})=>"2"); const r=f({a:"x",b:1})"#,
      r#""x" | "2""#,
    ),
    (
      r#"declare const f:(<T extends string>(p0:T[])=>T)|((x:string[]|1)=>"2"); const r=f(["x"])"#,
      r#""x" | "2""#,
    ),
    (
      r#"declare const f:(<T extends string>(p0:T[])=>T)|((x:string[])=>"2"); const r=f(["x"])"#,
      r#""x" | "2""#,
    ),
    (
      r#"declare const f:(<T>(p0:Partial<T>)=>T)|(()=>"2"); const r=f({a:()=>1})"#,
      r#""2" | { a: () => 1; }"#,
    ),
    (
      r#"declare const f:(<T>(p0:Partial<T>)=>T)|((x:{a:number})=>"2"); const r=f({a:1})"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:Readonly<T>)=>T)|((x:{a:1})=>"2"); const r=f({a:1})"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:Readonly<T>)=>T)|((...r:{a:1}[])=>"2"); const r=f({a:1})"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:{[K in keyof T]:T[K]})=>T)|(()=>"2"); const r=f({a:()=>1})"#,
      r#""2" | { a: () => 1; }"#,
    ),
    (
      r#"declare const f:(<T>(p0:{[K in keyof T]:T[K]})=>T)|((x:{a:number})=>"2"); const r=f({a:1})"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:{[K in keyof T]:()=>T[K]})=>T)|((x:{a:1})=>"2"); const r=f({a:1})"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:{[K in keyof T]:()=>T[K]})=>T)|((...r:{a:1}[])=>"2"); const r=f({a:1})"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:Required<T>)=>T)|(()=>"2"); const r=f({a:()=>1})"#,
      r#""2" | { a: () => 1; }"#,
    ),
    (
      r#"declare const f:(<T>(p0:Required<T>)=>T)|((x:{a:number})=>"2"); const r=f({a:1})"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:NoInfer<T>)=>T)|(()=>"2"); const r=f({a:1})"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:NoInfer<T>)=>T)|(()=>"2"); const r=f(1)"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:NoInfer<T>)=>T)|(()=>"2"); const r=f({a:()=>1})"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:NoInfer<T>)=>T)|((x:unknown)=>"2"); const r=f("a")"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:NoInfer<T>)=>T)|((x:unknown)=>"2"); const r=f([1])"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:NoInfer<T>)=>T)|((x:{a:number})=>"2"); const r=f({a:1})"#,
      "unknown",
    ),
    (
      r#"declare const an:any; declare const f:(<T>(p0:NoInfer<T>)=>T)|((x:"a")=>"2"); const r=f(an)"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:NoInfer<T>)=>T)|((x:{a:string}|{b:number})=>"2"); const r=f({a:"x",b:1})"#,
      "unknown",
    ),
    (
      r#"declare const an:any; declare const f:(<T>(p0:NoInfer<T>)=>T)|((x:{a:string}|{b:number})=>"2"); const r=f(an)"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(p0:NoInfer<T>)=>T)|{(x:1):"3";(x:{a:1;b?:1}):"2"}; const r=f({a:1})"#,
      "unknown",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The first overload with a list of arguments tells the places of its functions.
#[test]
fn test_alias_keys_of_rest_lists() {
  for (declarations, expected) in [
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,()=>1)",
      "[...number[], () => 1]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,()=>1,(x:number)=>2)",
      "[...number[], () => number, (x: number) => 2]",
    ),
    (
      r#"declare function f<T extends unknown[]>(...p:T):T; const r=f("a",()=>1,(x:number)=>2)"#,
      "[string, () => 1, (x: number) => 2]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(()=>1,...a)",
      "[() => 1, ...number[]]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(()=>1,...a,()=>2)",
      "[() => 1, ...number[], () => 2]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,()=>1,()=>2)",
      "[...number[], () => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T,(v:number)=>unknown]):T; const r=f(...a,()=>1,()=>2)",
      "[...number[], () => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T,number]):T; const r=f(...a,()=>1,2)",
      "[...number[], () => 1]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(x:()=>unknown,...p:T):T; const r=f(()=>1,...a,()=>1)",
      "[...number[], () => 1]",
    ),
    (
      r#"declare const a:[1,...string[]]; declare function f<T extends unknown[]>(...p:[...T,(v:T)=>unknown]):T; const r=f(...a,()=>"x",v=>1)"#,
      "[1, ...string[], () => string]",
    ),
    (
      r#"declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T,(v:T)=>unknown]):T; const r=f(...a,{m:()=>"x"},v=>1)"#,
      r#"[...number[], { m: () => "x"; }]"#,
    ),
    (
      r#"declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T,{m(v:T):unknown}]):T; const r=f(...a,{m:()=>"x"},{m(v){}})"#,
      "[...number[], { m: () => string; }]",
    ),
    (
      r#"declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T,(v:T)=>unknown]):T; const r=f(...a,()=>()=>"x",v=>1)"#,
      "[...number[], () => () => string]",
    ),
    (
      r#"declare const a:(()=>1)[]; declare function f<T extends (()=>unknown)[]>(...p:[...T,(v:T)=>unknown]):T; const r=f(...a,()=>"x",v=>1)"#,
      "[...(() => 1)[], () => string]",
    ),
    (
      "declare function f<T extends (string|number)[]>(p:T,q:(v:T)=>T[0]):T; const r=f([1],v=>1)",
      "number[]",
    ),
    (
      r#"declare function f(p:"no"):0; declare function f(p:()=>"a",...q:unknown[]):1; declare function f(...p:unknown[]):2; const r=f(()=>"a")"#,
      "2",
    ),
    (
      r#"declare function f(...p:[...unknown[],()=>"a"]):1; declare function f(...p:unknown[]):2; const r=f(()=>"a")"#,
      "1",
    ),
    (
      r#"declare function f(p:"no"):0; declare function f(...p:[...unknown[],{x:()=>"a"}]):1; declare function f(...p:unknown[]):2; const r=f({x:()=>"a"})"#,
      "2",
    ),
    (
      r#"declare function f(p:"no"):0; declare function f(...p:[...unknown[],[()=>"a"]]):1; declare function f(...p:unknown[]):2; const r=f([()=>"a"])"#,
      "2",
    ),
    (
      r#"declare function f<T extends (string|number)[]>(...p:["a",...T,(v:T)=>T[0]]):{r:T}; declare function f(...a:any[]):"9"; const r=f("a" as const,1,v=>1)"#,
      "{ r: [1]; }",
    ),
    (
      r#"declare function f<T extends (string|number)[]>(...p:[...T,(v:T)=>T[0]]):{r:T}; declare function f(...a:any[]):"9"; const r=f(1,v=>v[0])"#,
      "{ r: [1]; }",
    ),
    (
      r#"declare function f<T extends (string|number)[]>(p:[...T],q:(v:T)=>T[0]):{r:T}; declare function f(...a:any[]):"9"; const r=f([1],v=>1)"#,
      "{ r: [1]; }",
    ),
    (
      r#"declare function f<T extends (string|number)[]>(p:[...T],q:()=>T[0]):{r:T}; declare function f(...a:any[]):"9"; const r=f([1],()=>1)"#,
      "{ r: [1]; }",
    ),
    (
      r#"declare function f<T extends unknown[]>(p:[...T],q:()=>T[0]):{r:T}; declare function f(...a:any[]):"9"; const r=f([1 as const],()=>1)"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T extends {a:string}>(p:T,q:()=>T["a"]):{r:T}; declare function f(...a:any[]):"9"; const r=f({a:"x" as const},()=>"x")"#,
      r#"{ r: { a: "x"; }; }"#,
    ),
    (
      r#"declare function f<T>(p:T,q:()=>T[]):{r:T}; declare function f(...a:any[]):"9"; const r=f("x" as const,()=>["x"])"#,
      "{ r: string; }",
    ),
    (
      r#"declare function f<T extends unknown>(p:T,q:()=>{a:T}):{r:T}; declare function f(...a:any[]):"9"; const r=f("x" as const,()=>({a:"x"}))"#,
      "{ r: string; }",
    ),
    (
      r#"declare function f<T extends any[]>(p:T,q:()=>T["length"]):{r:T}; declare function f(...a:any[]):"9"; const r=f(["x"] as ["x"],()=>1)"#,
      r#"{ r: ["x"]; }"#,
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(x:number)=>2)",
      "[...number[], (x: number) => 2]",
    ),
    (
      "declare function f<T extends unknown[]>(...p:T):T; const r=f(()=>1,(x:number)=>2)",
      "[() => 1, (x: number) => 2]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,()=>1,(x:number)=>x)",
      "[...number[], () => number, (x: number) => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(y:string)=>1,(x:number)=>2)",
      "[...number[], (y: string) => number, (x: number) => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(y:number)=>1,(x:number,y:1)=>2)",
      "[...number[], (y: number) => number, (x: number, y: 1) => 2]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(x?:number)=>2,()=>1)",
      "[...number[], (x?: number | undefined) => number, () => number]",
    ),
    (
      r#"declare const xs:number[]; declare const t2:[1,"a"]; declare function f<T extends unknown[]>(...p:[(v:T)=>number,(v:T)=>number,...T,(v:T[0])=>unknown]):T; declare function f(...a:unknown[]):"9"; const r=f(v=>v.length,()=>1,...xs,...t2,v=>[v])"#,
      r#"[...number[], 1, "a"]"#,
    ),
    (
      r#"declare const xs:number[]; declare function f<T extends unknown[]>(...p:[number,...number[],(v:T["length"])=>unknown]):(...a:T)=>void; declare function f(...a:any[]):"9"; const r=f(1,...xs,1,()=>1)"#,
      "(...a: unknown[]) => void",
    ),
    (
      r#"declare const b:boolean; declare const t2:[1,"a"]; declare function f<T extends unknown[]>(...p:[number,...T,{a:1},(v:T)=>T[0]]):(...a:T)=>void; declare function f(...a:any[]):"9"; const r=f(b?1:2,...t2,{a:1},v=>1)"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T extends unknown[]>(...p:[(v:T)=>number,string,...number[],()=>T,{cb:(v:T)=>number}]):T; declare function f(...a:unknown[]):"9"; const r=f(v=>v[0],"a",1,()=>[1],{cb:()=>1})"#,
      "number[]",
    ),
    (
      r#"declare const b:boolean; declare function id<A>(a:A):A; declare function f(p:"no"):"0"; declare function f<T extends unknown[]>(...p:[T[0],number,...T,()=>T]):T["length"]; declare function f(...a:any[]):"9"; const r=f("a",b?1:2,id("a"),()=>[1])"#,
      r#""9""#,
    ),
    (
      r#"declare function id<A>(a:A):A; declare function f(p:"no"):"0"; declare function f<T extends readonly unknown[]>(...p:[...T,"a",()=>T]):{r:T}; declare function f(...a:unknown[]):"9"; const r=f(id("a"),()=>[1])"#,
      "{ r: number[]; }",
    ),
    (
      r#"declare function f<T extends unknown[]>(...p:[...number[],()=>T]):T["length"]; declare function f(...a:unknown[]):"9"; const r=f(()=>[1])"#,
      "number",
    ),
    (
      r#"declare const xs:number[]; declare function f<T extends unknown[]>(...p:["a","a",...number[],()=>T,"a"]):T; declare function f(...a:any[]):"9"; const r=f("a" as const,"a",...xs,()=>[1],"a" as const)"#,
      "number[]",
    ),
    (
      r#"declare const xs:number[]; declare function f(p:"no"):"0"; declare function f<T extends readonly unknown[]>(...p:[T[0],...T,()=>T]):T; const r=f(1,...xs,()=>[1])"#,
      "number[]",
    ),
    (
      r#"declare function f(p:"no"):"0"; declare function f<T extends unknown[]>(...p:[...T,()=>T]):(...a:T)=>void; declare function f(...a:any[]):"9"; const r=f(()=>[1])"#,
      "(...a: number[]) => void",
    ),
    (
      r#"declare const xs:number[]; declare function f<T extends readonly unknown[]>(...p:["a",...number[],{cb:(v:T)=>number}]):{r:T}; declare function f(...a:unknown[]):"9"; const r=f("a" as const,...xs,{cb:()=>1})"#,
      "{ r: readonly unknown[]; }",
    ),
    (
      r#"declare const xs:number[]; declare function f<T extends unknown[]>(...p:[string,...number[],{a:1},()=>T]):(...a:T)=>void; declare function f(...a:unknown[]):"9"; const r=f("a",...xs,1,{a:1},()=>[1])"#,
      "(...a: number[]) => void",
    ),
    (
      r#"declare const tr:[1,...string[]]; declare function f<T extends unknown[]>(...p:[...T,()=>"a"]):T["length"]; declare function f(...a:any[]):"9"; const r=f(...tr,()=>"a")"#,
      "number",
    ),
    (
      r#"declare function f<T extends (string|number)[]>(...p:[T[0],T[0],...number[],()=>T]):T["length"]; declare function f(...a:unknown[]):"9"; const r=f("a","a",1,2,()=>[1])"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T extends unknown[]>(...p:[...number[],(v:T["length"])=>unknown]):T[0]; declare function f(...a:unknown[]):"9"; const r=f(1,2,()=>1)"#,
      "unknown",
    ),
    (
      r#"declare const b:boolean; declare function f<T extends (string|number)[]>(...p:[(v:T)=>number,number,...number[],()=>"a"]):{r:T}; declare function f(...a:any[]):"9"; const r=f(()=>1,b?1:2,()=>"a")"#,
      "{ r: (string | number)[]; }",
    ),
    (
      r#"declare const t2:[1,"a"]; declare const tr:[1,...string[]]; declare function f<T extends unknown[]>(...p:[number,...T,()=>"a","a"|"b"]):{r:T}; declare function f(...a:any[]):"9"; const r=f(1,...t2,...tr,()=>"a","a")"#,
      r#"{ r: [1, "a", 1, ...string[]]; }"#,
    ),
    (
      r#"declare function f<T extends readonly unknown[]>(...p:[(v:T)=>number,...number[],(v:T["length"])=>unknown]):T; declare function f(...a:unknown[]):"9"; const r=f(v=>1,1,()=>1)"#,
      "readonly unknown[]",
    ),
    (
      r#"declare function f<T extends unknown[]>(...p:[T[0],"a",...number[],{cb:(v:T)=>number}]):(...a:T)=>void; declare function f(...a:any[]):"9"; const r=f("a","a" as const,{cb:()=>1})"#,
      "(...a: unknown[]) => void",
    ),
    (
      r#"declare const tr:[1,...string[]]; declare function f<T extends (string|number)[]>(...p:[string,...T,()=>T]):T[0]; declare function f(...a:unknown[]):"9"; const r=f("a",...tr,...tr,()=>[1])"#,
      r#""9""#,
    ),
    (
      r#"declare function id<A>(a:A):A; declare function f<T extends unknown[]>(...p:[string,...T,()=>T]):T["length"]; declare function f(...a:unknown[]):"9"; const r=f(id("a"),()=>1,true,()=>[1])"#,
      r#""9""#,
    ),
    (
      r#"declare const b:boolean; declare const xs:number[]; declare function f<T extends any[]>(...p:[number,...number[],(v:T["length"])=>unknown]):{r:T}; declare function f(...a:any[]):"9"; const r=f(b?1:2,...xs,1,()=>1)"#,
      "{ r: any[]; }",
    ),
    (
      r#"declare function f<T extends readonly unknown[]>(...p:[T[0],"a",...number[],(v:T["length"])=>unknown]):(...a:T)=>void; declare function f(...a:unknown[]):"9"; const r=f(1,"a",()=>1)"#,
      "(...a: readonly unknown[]) => void",
    ),
    (
      r#"declare const xs:number[]; declare function f<T extends readonly unknown[]>(...p:[...T,(v:T["length"])=>unknown]):(...a:T)=>void; declare function f(...a:unknown[]):"9"; const r=f([1],...xs,()=>1)"#,
      "(a_0: number[], ...a: number[]) => void",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The first use of a callback decides about the literal that it returns.
#[test]
fn test_alias_keys_of_first_uses() {
  for (declarations, expected) in [
    (
      r#"declare const c:"x"; declare function g<T>(v:T):T; declare function f<T>(p:T,q:NoInfer<T>):T; declare function f(...p:any[]):"9"; const r=f(()=>c,()=>g("x"))"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:T,q:NoInfer<T>):T; declare function f(...p:any[]):"9"; const r=f(()=>c,()=>"x")"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:T,q:NoInfer<T>[]):T; declare function f(...p:any[]):"9"; const r=f(()=>c,[()=>"x"])"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:T,q:{a:NoInfer<T>}):T; declare function f(...p:any[]):"9"; const r=f(()=>c,{a:()=>"x"})"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:T,q:NoInfer<T>|null):T; declare function f(...p:any[]):"9"; const r=f(()=>c,()=>"x")"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:T,q:NoInfer<T>):T; declare function f(...p:any[]):"9"; const r=f({a:c},{a:"x"})"#,
      r#"{ a: "x"; }"#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:T,q:NoInfer<T>):T; declare function f(...p:any[]):"9"; const r=f(c,"x")"#,
      r#""x""#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:T,q:NoInfer<T>):T; const r=f({a:c},{a:"x"})"#,
      r#"{ a: "x"; }"#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:T,q:NoInfer<{k:T}>):T; declare function f(...p:any[]):"9"; const r=f(c,{k:"x"})"#,
      r#""x""#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:T,q:(v:NoInfer<T>)=>NoInfer<T>):T; declare function f(...p:any[]):"9"; const r=f(c,v=>v)"#,
      r#""x""#,
    ),
    (
      r#"declare const c:"x"; declare function f<T>(p:T,q:(v:NoInfer<T>)=>NoInfer<T>):T; declare function f(...p:any[]):"9"; const r=f(c,v=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare const c:"x"; declare function g<T>(v:T):T; declare function f<T>(p:T,q:()=>NoInfer<T>):T; declare function f(...p:any[]):"9"; const r=f(c,()=>g("x"))"#,
      r#""x""#,
    ),
    (
      r#"declare const c:"x"; declare function g<T>(v:T):T; declare function f<T extends string>(p:T,q:()=>NoInfer<T>):T; declare function f(...p:any[]):"9"; const r=f(c,()=>g("x"))"#,
      r#""x""#,
    ),
    (
      r#"declare function f<T extends string>(p:T,q:()=>NoInfer<T>):T; declare function f(...p:any[]):"9"; const r=f("x",()=>"x")"#,
      r#""x""#,
    ),
    (
      r#"declare function f<T extends string>(p:T,q:()=>NoInfer<T>):T; declare function f(...p:any[]):"9"; const r=f("x",()=>"y")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T extends string>(p:T[],q:NoInfer<T>):T; declare function f(...p:any[]):"9"; const r=f(["x","y"],"y")"#,
      r#""x" | "y""#,
    ),
    (
      r#"declare function f<T extends string>(p:T[],q:NoInfer<T>):T; declare function f(...p:any[]):"9"; const r=f(["x","y"],"z")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T extends string>(...p:[...NoInfer<T>[],T]):T; declare function f(...p:any[]):"9"; const r=f("x","y")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T extends string>(...p:[...NoInfer<T>[],T]):T; declare function f(...p:any[]):"9"; const r=f("y","y")"#,
      r#""y""#,
    ),
    (
      r#"declare function f<T extends string>(p:T,...q:NoInfer<T>[]):T; declare function f(...p:any[]):"9"; const r=f("y","y","y")"#,
      r#""y""#,
    ),
    (
      r#"declare function f<T extends string>(p:T,...q:NoInfer<T>[]):T; declare function f(...p:any[]):"9"; const r=f("y","y","x")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p:{a:T,b:NoInfer<T>}):T; declare function f(...p:any[]):"9"; const r=f({a:1,b:"x"})"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p:{a:T,b:NoInfer<T>}):T; declare function f(...p:any[]):"9"; const r=f({a:1,b:2})"#,
      "number",
    ),
    (
      r#"declare function f<T>(p:{a:T,b:(v:NoInfer<T>)=>void}):T; declare function f(...p:any[]):"9"; const r=f({a:1,b:(v)=>v})"#,
      "number",
    ),
    (
      r#"declare function f<T>(p:{a:T,b:(v:NoInfer<T>)=>void}):T; declare function f(...p:any[]):"9"; const r=f({a:1,b:(v:string)=>v})"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p:{a:NoInfer<T>,b:(v:T)=>void}):T; declare function f(...p:any[]):"9"; const r=f({a:1,b:(v:number)=>v})"#,
      "number",
    ),
    (
      r#"declare function f<T>(p:Record<string,NoInfer<T>>,q:T):T; declare function f(...p:any[]):"9"; const r=f({a:1},2)"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T,K extends keyof T>(p:T,k:NoInfer<K>,q:K):K; declare function f(...p:any[]):"9"; const r=f({a:1,b:2},"a","b")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T,K extends keyof T>(p:T,k:NoInfer<K>,q:K):K; declare function f(...p:any[]):"9"; const r=f({a:1,b:2},"b","b")"#,
      r#""b""#,
    ),
    (
      r#"declare function f<T>(p:T|(()=>T),q:T):T; const r=f(()=>null,()=>"x")"#,
      "(() => string) | null",
    ),
    (
      r#"declare function f<T>(p:T|(()=>T),q:T):T; declare function f(...a:any[]):"9"; const r=f(()=>null,()=>"x")"#,
      "(() => string) | null",
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):T; const r=f(()=>"x",()=>"x")"#,
      "() => string",
    ),
    (
      r#"declare function g<T>(v:T):T; declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):T; const r=f(()=>g("x"),()=>"x")"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):T; const r=f(()=>{return "x"},()=>"x")"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...a:any[]):"9"; const r=f(()=>"x",()=>"x")"#,
      "() => string",
    ),
    (
      r#"declare function g<T>(v:T):T; declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...a:any[]):"9"; const r=f(()=>g("x"),()=>"x")"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...a:any[]):"9"; const r=f(()=>{return "x"},()=>"x")"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...a:any[]):"9"; const r=f(()=>true,()=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...a:any[]):"9"; const r=f(()=>null,()=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...a:any[]):"9"; const r=f(()=>1,()=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):T; declare function f(...a:any[]):"9"; const r=f(()=>["x"],()=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:()=>T,q:T|(()=>T)):T; const r=f(()=>()=>"x",()=>"x")"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:()=>T,q:T|(()=>T)):T; declare function f(...a:any[]):"9"; const r=f(()=>()=>"x",()=>"x")"#,
      "() => string",
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):[T]; const r=f(()=>"x",()=>"x")"#,
      "[() => string]",
    ),
    (
      r#"declare function g<T>(v:T):T; declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):[T]; const r=f(()=>g("x"),()=>"x")"#,
      "[() => string]",
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):[T]; const r=f(()=>{return "x"},()=>"x")"#,
      "[() => string]",
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):[T]; declare function f(...a:any[]):"9"; const r=f(()=>"x",()=>"x")"#,
      "[() => string]",
    ),
    (
      r#"declare function g<T>(v:T):T; declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):[T]; declare function f(...a:any[]):"9"; const r=f(()=>g("x"),()=>"x")"#,
      "[() => string]",
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):[T]; declare function f(...a:any[]):"9"; const r=f(()=>{return "x"},()=>"x")"#,
      "[() => string]",
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):[T]; declare function f(...a:any[]):"9"; const r=f(()=>true,()=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):[T]; declare function f(...a:any[]):"9"; const r=f(()=>null,()=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):[T]; declare function f(...a:any[]):"9"; const r=f(()=>1,()=>"x")"#,
      r#""9""#,
    ),
    (
      r#"declare function f<T>(p:T,q:()=>"no"):"0"; declare function f<T>(p:T,q:T|(()=>T)):[T]; declare function f(...a:any[]):"9"; const r=f(()=>["x"],()=>"x")"#,
      r#""9""#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The functions of the library keep the results of the functions that they get as values.
#[test]
fn test_alias_keys_of_library_values() {
  for (declarations, expected) in [
    (r#"const r=Promise.all([1,"a"])"#, "Promise<[number, string]>"),
    (
      r#"const r=Promise.all([Promise.resolve(1),"a"])"#,
      "Promise<[number, string]>",
    ),
    ("const r=Promise.all([1])", "Promise<[number]>"),
    (
      r#"const r=Promise.race([Promise.resolve(1),"a"])"#,
      "Promise<string | number>",
    ),
    (r#"const r=Array.from("ab")"#, "string[]"),
    (
      r#"interface A{f(x:unknown):1} interface A{f(x:string):2} declare const a:A; const r=a.f("a")"#,
      "2",
    ),
    (
      r#"interface A{(x:unknown):1} interface A{(x:string):2} declare const a:A; const r=a("a")"#,
      "2",
    ),
    (
      "declare function vals<T,U>(a:Iterable<T>|ArrayLike<T>,b:(x:T,k:number)=>U,c?:any):U[]; const r=vals({length:2},(_,i)=>i)",
      "number[]",
    ),
    ("const r=Array.from({length:2},(_,i)=>i)", "number[]"),
    ("const r=Array.from({length:2},(x)=>x)", "unknown[]"),
    ("const r=Array.from([1,2].entries(),([k,v])=>v)", "number[]"),
    ("const r=Promise.resolve(()=>1)", "Promise<() => 1>"),
    ("const r=Promise.all([()=>1])", "Promise<[() => 1]>"),
    ("const r=Promise.all([()=>1,1])", "Promise<[() => 1, number]>"),
    ("const r=Promise.race([()=>1])", "Promise<() => 1>"),
    ("const r=Promise.any([()=>1])", "Promise<() => 1>"),
    (
      "const r=Promise.allSettled([()=>1])",
      "Promise<[PromiseSettledResult<() => 1>]>",
    ),
    ("const r=Object.freeze(()=>1)", "() => 1"),
    ("const r=Object.freeze({a:()=>1})", "{ readonly a: () => 1; }"),
    ("const r=Object.freeze([()=>1])", "readonly (() => 1)[]"),
    ("const r=Object.seal({a:()=>1})", "{ a: () => 1; }"),
    ("const r=Object.preventExtensions({a:()=>1})", "{ a: () => 1; }"),
    ("const r=Object.assign(()=>1,{b:1})", "(() => 1) & { b: number; }"),
    (
      "const r=Object.assign({a:()=>1},{b:1})",
      "{ a: () => 1; } & { b: number; }",
    ),
    (
      "const r=Object.assign({b:1},{a:()=>1})",
      "{ b: number; } & { a: () => 1; }",
    ),
    ("const r=Object.values({a:()=>1})", "(() => 1)[]"),
    ("const r=Object.values({a:()=>1,b:1})", "(number | (() => 1))[]"),
    ("const r=Object.entries({a:()=>1})", "[string, () => 1][]"),
    (
      r#"const r=Object.fromEntries([["a",()=>1]])"#,
      "{ [k: string]: () => 1; }",
    ),
    ("const r=Array.of(()=>1)", "(() => 1)[]"),
    ("const r=Array.of({a:()=>1})", "{ a: () => 1; }[]"),
    ("const r=Array.from([()=>1])", "(() => 1)[]"),
    ("const r=Array.from([1],()=>()=>1)", "(() => 1)[]"),
    ("const r=Array.from({length:1},()=>()=>1)", "(() => 1)[]"),
    ("const r=[1].map(()=>()=>1)", "(() => 1)[]"),
    ("const r=[1].map(()=>({a:()=>1}))", "{ a: () => 1; }[]"),
    ("const r=[1].map(()=>[()=>1])", "(() => 1)[][]"),
    ("const r=[1].map(()=>{return ()=>1})", "(() => 1)[]"),
    ("const r=[1].flatMap(()=>()=>1)", "(() => 1)[]"),
    ("const r=[1].flatMap(()=>[()=>1])", "(() => 1)[]"),
    ("const r=[1].map(function(){return ()=>1})", "(() => 1)[]"),
    ("const r=Object.values([()=>1])", "(() => 1)[]"),
    (r#"const r=Object.defineProperty(()=>1,"a",{})"#, "() => 1"),
    ("const r=Object.defineProperties({a:()=>1},{})", "{ a: () => 1; }"),
    ("const r=Array.from(new Set([()=>1]))", "(() => 1)[]"),
    ("const r=Array.from(new Map([[1,()=>1]]).values())", "(() => 1)[]"),
    ("const r=Object.entries({a:{b:()=>1}})", "[string, { b: () => 1; }][]"),
    ("const r=Promise.resolve({a:()=>1})", "Promise<{ a: () => 1; }>"),
    ("const r=Promise.resolve([()=>1])", "Promise<(() => 1)[]>"),
    ("const r=[1].map(()=>1).map(()=>()=>1)", "(() => 1)[]"),
    (
      "const r=Object.freeze({a:{b:()=>1}})",
      "{ readonly a: { b: () => 1; }; }",
    ),
    ("const r=Object.freeze([{b:()=>1}])", "readonly { b: () => 1; }[]"),
    (r#"const r=Promise.resolve(()=>"a")"#, r#"Promise<() => "a">"#),
    (r#"const r=Promise.all([()=>"a"])"#, r#"Promise<[() => "a"]>"#),
    (r#"const r=Promise.all([()=>"a",1])"#, r#"Promise<[() => "a", number]>"#),
    (r#"const r=Promise.race([()=>"a"])"#, r#"Promise<() => "a">"#),
    (r#"const r=Promise.any([()=>"a"])"#, r#"Promise<() => "a">"#),
    (
      r#"const r=Promise.allSettled([()=>"a"])"#,
      r#"Promise<[PromiseSettledResult<() => "a">]>"#,
    ),
    (r#"const r=Object.freeze(()=>"a")"#, r#"() => "a""#),
    (r#"const r=Object.freeze({a:()=>"a"})"#, r#"{ readonly a: () => "a"; }"#),
    (r#"const r=Object.freeze([()=>"a"])"#, r#"readonly (() => "a")[]"#),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The overloads of the library that a later declaration adds come first, e.g. the one of `Promise.all()` for tuples.
#[test]
fn test_alias_keys_of_library_calls() {
  for (declarations, expected) in [
    (
      r#"const r=Promise.all([true,[1,"a"] as const])"#,
      r#"Promise<[boolean, readonly [1, "a"]]>"#,
    ),
    ("const r=Promise.all([Promise.resolve(1)])", "Promise<[number]>"),
    (
      r#"const r=Promise.all([{a:1} as const,{a:"x",b:2}])"#,
      "Promise<[{ readonly a: 1; }, { a: string; b: number; }]>",
    ),
    (
      r#"const r=Promise.all([new Map([["a",1]])])"#,
      "Promise<[Map<string, number>]>",
    ),
    (r#"const r=[new Map([["a",1]])].flat()"#, "Map<string, number>[]"),
    (r#"const r=[new Set(["a"])].flat()"#, "Set<string>[]"),
    (
      r#"const r=Promise.all([new Date(),[1,"a"] as const]).then(([a,b])=>a)"#,
      "Promise<Date>",
    ),
    (
      r#"const r=Promise.all([{a:1},new Set(["a"])]).then(v=>v[1])"#,
      "Promise<Set<string>>",
    ),
    ("const r=Promise.all([true,null])", "Promise<[boolean, null]>"),
    (
      "const r=Promise.all([true,{a:1} as const]).then(([a,b])=>a)",
      "Promise<boolean>",
    ),
    ("const r=Promise.all([[1,2]])", "Promise<[number[]]>"),
    (
      "const r=(async()=>{const [a,b]=await Promise.all([new Date(),[{a:1},{a:2}]]);return b})()",
      "Promise<{ a: number; }[]>",
    ),
    ("const r=Promise.all([1])", "Promise<[number]>"),
    (
      "const r=(async()=>{const [a,b]=await Promise.all([{a:1} as const,[{a:1},{a:2}]]);return b})()",
      "Promise<{ a: number; }[]>",
    ),
    (
      r#"const r=Promise.all([true,new Set(["a"])]).then(([a,b])=>a)"#,
      "Promise<boolean>",
    ),
    (
      "const r=(async()=>{const [a,b]=await Promise.all([new Date(),null]);return b})()",
      "Promise<null>",
    ),
    (
      r#"const r=(async()=>{const [a,b]=await Promise.all([[{a:1},{a:2}],["a","b"]]);return b})()"#,
      "Promise<string[]>",
    ),
    ("const r=Promise.all([null,true])", "Promise<[null, boolean]>"),
    (r#"const r=Promise.all(["a",true]).then(([a,b])=>a)"#, "Promise<string>"),
    (
      r#"const r=Promise.all([new Set(["a"]),new Date()]).then(([a,b])=>a)"#,
      "Promise<Set<string>>",
    ),
    (
      r#"const r=Promise.all([{a:1} as const,"a"]).then(([a,b])=>a)"#,
      "Promise<{ readonly a: 1; }>",
    ),
    (
      r#"const r=Promise.all([[1,"a"] as const,[{a:1},{a:2}]]).then(([a,b])=>a)"#,
      r#"Promise<readonly [1, "a"]>"#,
    ),
    (
      "const r=Promise.all([[{a:1},{a:2}],{a:1} as const]).then(([a,b])=>a)",
      "Promise<{ a: number; }[]>",
    ),
    (
      "const r=(async()=>{const [a,b]=await Promise.all([1,[{a:1},{a:2}]]);return b})()",
      "Promise<{ a: number; }[]>",
    ),
    (
      "const r=Promise.all([[{a:1},{a:2}],true]).then(v=>v[1])",
      "Promise<boolean>",
    ),
    (
      "const r=Promise.all([new Date(),[1,2]]).then(([a,b])=>a)",
      "Promise<Date>",
    ),
    (
      r#"const r=Promise.all([new Map([["a",1]]),["a","b"]]).then(([a,b])=>a)"#,
      "Promise<Map<string, number>>",
    ),
    (
      r#"const r=(async()=>{const [a,b]=await Promise.all([new Map([["a",1]]),[1,"a"] as const]);return b})()"#,
      r#"Promise<readonly [1, "a"]>"#,
    ),
    (
      r#"const r=Promise.all([true,new Map([["a",1]])])"#,
      "Promise<[boolean, Map<string, number>]>",
    ),
    (
      r#"const r=(async()=>{const [a,b]=await Promise.all([new Map([["a",1]]),new Date()]);return b})()"#,
      "Promise<Date>",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// After a spread list, callbacks count from the end and share the places of the elements after the list.
#[test]
fn test_alias_keys_of_callbacks_after_lists() {
  for (declarations, expected) in [
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(x:number)=>2)",
      "[...number[], (x: number) => 2]",
    ),
    (
      "declare function f<T extends unknown[]>(...p:T):T; const r=f(()=>1,(x:number)=>2)",
      "[() => 1, (x: number) => 2]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,()=>1,(x:number)=>x)",
      "[...number[], () => number, (x: number) => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(y:string)=>1,(x:number)=>2)",
      "[...number[], (y: string) => number, (x: number) => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(y:number)=>1,(x:number,y:1)=>2)",
      "[...number[], (y: number) => number, (x: number, y: 1) => 2]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(x:number,y:1)=>2,(y:number)=>1)",
      "[...number[], (x: number, y: 1) => 2, (y: number) => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(x?:number)=>2,()=>1)",
      "[...number[], (x?: number | undefined) => number, () => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(x:number)=>2,()=>1)",
      "[...number[], (x: number) => 2, () => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(x:number)=>2,()=>1,()=>3)",
      "[...number[], (x: number) => 2, () => number, () => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(x:number)=>2,(y:string,z:1)=>1)",
      "[...number[], (x: number) => number, (y: string, z: 1) => 1]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[1,...T]):T; const r=f(1,...a,(x:number)=>2,()=>1)",
      "[...number[], (x: number) => 2, () => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,(x:number)=>2,()=>1)",
      "[...number[], (x: number) => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T,(x:number)=>unknown]):T; const r=f(...a,(x:number)=>2,()=>1)",
      "[...number[], (x: number) => number]",
    ),
    (
      r#"declare const a:number[]; declare function f(...p:"no"[]):1; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(x:number)=>2,()=>1)"#,
      "[...number[], (x: number) => 2, () => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; declare function f(...p:any[]):1; const r=f(...a,(x:number)=>2,()=>1)",
      "[...number[], (x: number) => 2, () => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f({a:(x:number)=>2},...a,()=>1)",
      "[{ a: (x: number) => 2; }, ...number[], () => 1]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f((x:number)=>2,...a,()=>1)",
      "[(x: number) => 2, ...number[], () => 1]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(()=>2,...a,()=>1)",
      "[() => 2, ...number[], () => 1]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(()=>2,...a,1)",
      "[() => 2, ...number[], number]",
    ),
    (
      "declare const a:[1,2]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(x:number)=>2,()=>1)",
      "[1, 2, (x: number) => 2, () => 1]",
    ),
    (
      r#"declare const a:number[]; declare function f<T extends unknown[]>(p:1,...q:T):T; const r=f(1,...a,(x:number)=>"a",()=>"b")"#,
      r#"[...number[], (x: number) => "a", () => string]"#,
    ),
    (
      "declare const a:(()=>unknown)[]; declare function f<T>(...p:T[]):T; const r=f(...a,()=>2)",
      "() => unknown",
    ),
    (
      r#"declare const a:(()=>1)[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,(x:number)=>"x")"#,
      r#"[...(() => 1)[], (x: number) => "x"]"#,
    ),
    (
      r#"declare const a:((x:number)=>1)[]; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,()=>"x")"#,
      "[...((x: number) => 1)[], () => string]",
    ),
    (
      r#"declare const a:Set<number>; declare function f<T extends unknown[]>(...p:T):T; const r=f(...a,()=>"x")"#,
      r#"[...number[], () => "x"]"#,
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[1,...T]):T; const r=f(1,...a,(x:string)=>2,(x:number)=>1)",
      "[...number[], (x: string) => number, (x: number) => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[1,...T]):[T]; const r=f(1,...a,(x:number)=>2,()=>1)",
      "[[...number[], (x: number) => 2, () => number]]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(p:1,...q:T):T; const r=f(1,...a,(x:number)=>2,()=>1)",
      "[...number[], (x: number) => 2, () => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[unknown,...T]):T; const r=f(1,...a,(x:number)=>2,()=>1)",
      "[...number[], (x: number) => 2, () => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T]):T; const r=f(...a,(x:number)=>2,()=>1)",
      "[...number[], (x: number) => 2, () => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T]):T; const r=f(...a,(x:string)=>2,(x:number)=>1)",
      "[...number[], (x: string) => number, (x: number) => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T,1]):T; const r=f(...a,(x:string)=>2,(x:number)=>1,1)",
      "[...number[], (x: string) => number, (x: number) => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T,1]):T; const r=f(...a,(x:number)=>2,()=>1,1)",
      "[...number[], (x: number) => 2, () => number]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T]):T; const r=f(...a,()=>1)",
      "[...number[], () => 1]",
    ),
    (
      "declare const a:number[]; declare function f<T extends unknown[]>(...p:[...T,1]):T; const r=f(...a,{m:()=>1},1)",
      "[...number[], { m: () => 1; }]",
    ),
    (
      r#"declare function f<T extends unknown[]>(...p:[...T,(v:T)=>unknown]):T; const r=f({m:()=>"x"},v=>1)"#,
      r#"[{ m: () => "x"; }]"#,
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,()=>1,()=>1)",
      "[...number[], () => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,()=>1,(x?:number)=>3)",
      "[...number[], () => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,()=>1,(...x:number[])=>4)",
      "[...number[], () => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,(x:number)=>2,()=>1)",
      "[...number[], (x: number) => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,(x:number)=>2,(x?:number)=>3)",
      "[...number[], (x: number) => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,(x:number)=>2,(...x:number[])=>4)",
      "[...number[], (x: number) => number]",
    ),
    (
      r#"declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,(x:number,y:number)=>"a",()=>1)"#,
      "[...number[], (x: number, y: number) => string]",
    ),
    (
      r#"declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,(x:number,y:number)=>"a",(x?:number)=>3)"#,
      "[...number[], (x: number, y: number) => string]",
    ),
    (
      r#"declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,(x:number,y:number)=>"a",(...x:number[])=>4)"#,
      "[...number[], (x: number, y: number) => string]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,(x?:number)=>3,()=>1)",
      "[...number[], (x?: number | undefined) => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,(x?:number)=>3,(x?:number)=>3)",
      "[...number[], (x?: number | undefined) => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,(x?:number)=>3,(...x:number[])=>4)",
      "[...number[], (x?: number | undefined) => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,(...x:number[])=>4,()=>1)",
      "[...number[], (...x: number[]) => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,(...x:number[])=>4,(x?:number)=>3)",
      "[...number[], (...x: number[]) => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,()=>unknown]):T; const r=f(...a,(...x:number[])=>4,(...x:number[])=>4)",
      "[...number[], (...x: number[]) => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,(v:number)=>unknown]):T; const r=f(...a,()=>1,()=>1)",
      "[...number[], () => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,(v:number)=>unknown]):T; const r=f(...a,()=>1,(x:number)=>2)",
      "[...number[], () => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,(v:number)=>unknown]):T; const r=f(...a,()=>1,(x?:number)=>3)",
      "[...number[], () => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,(v:number)=>unknown]):T; const r=f(...a,()=>1,(...x:number[])=>4)",
      "[...number[], () => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,(v:number)=>unknown]):T; const r=f(...a,()=>1,function(x:number){return 5})",
      "[...number[], () => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,(v:number)=>unknown]):T; const r=f(...a,(x:number)=>2,()=>1)",
      "[...number[], (x: number) => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,(v:number)=>unknown]):T; const r=f(...a,(x:number)=>2,(x:number)=>2)",
      "[...number[], (x: number) => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,(v:number)=>unknown]):T; const r=f(...a,(x:number)=>2,(x?:number)=>3)",
      "[...number[], (x: number) => number]",
    ),
    (
      "declare const a:(number)[]; declare function f<T extends unknown[]>(...p:[...T,(v:number)=>unknown]):T; const r=f(...a,(x:number)=>2,(...x:number[])=>4)",
      "[...number[], (x: number) => number]",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A type that depends on the type parameters of a function around the call is read again with the type arguments.
#[test]
fn test_alias_keys_of_generic_results() {
  for (declarations, expected) in [
    (
      r#"function all<T extends readonly unknown[]>(a: T) { return Promise.all(a) } const r=all([1,"a"])"#,
      "Promise<(string | number)[]>",
    ),
    (
      r#"function all<T extends readonly unknown[]>(a: T) { return Promise.all(a) } const r=all([1,"a"] as const)"#,
      r#"Promise<[1, "a"]>"#,
    ),
    (
      r#"function all<T extends readonly unknown[]>(a: T) { return Promise.all(a) } const r=all([Promise.resolve(1),"a"])"#,
      "Promise<(string | number)[]>",
    ),
    (
      r#"function all<T extends readonly unknown[]|[]>(a: T) { return Promise.all(a) } const r=all([1,"a"])"#,
      "Promise<[number, string]>",
    ),
    (
      r#"function all<T extends unknown[]>(a: T) { return Promise.all(a) } const r=all([1,"a"])"#,
      "Promise<(string | number)[]>",
    ),
    (
      r#"function all<T extends unknown[]>(...a: T) { return Promise.all(a) } const r=all(1,"a")"#,
      "Promise<[number, string]>",
    ),
    (
      r#"function all<T extends unknown[]>(...a: T) { return Promise.all(a) } const r=all(Promise.resolve(1),"a")"#,
      "Promise<[number, string]>",
    ),
    (
      r#"function all<T>(a: T[]) { return Promise.all(a) } const r=all([1,"a"])"#,
      "Promise<(string | number)[]>",
    ),
    (
      "function all<T>(a: T, b: T) { return Promise.all([a,b]) } const r=all(1,2)",
      "Promise<[number, number]>",
    ),
    (
      r#"function all<T extends readonly unknown[]>(a: T) { return Promise.allSettled(a) } const r=all([1,"a"])"#,
      "Promise<PromiseSettledResult<string | number>[]>",
    ),
    (
      r#"function all<T extends readonly unknown[]>(a: T) { return Promise.allSettled(a) } const r=all([1,"a"] as const)"#,
      r#"Promise<[PromiseSettledResult<1>, PromiseSettledResult<"a">]>"#,
    ),
    (
      r#"function all<T extends readonly unknown[]>(a: T) { return Promise.race(a) } const r=all([1,"a"])"#,
      "Promise<string | number>",
    ),
    (
      r#"function all<T extends readonly unknown[]>(a: T) { return Promise.race(a) } const r=all([1,"a"] as const)"#,
      r#"Promise<1 | "a">"#,
    ),
    (
      r#"function all<T extends readonly unknown[]>(a: T) { return Promise.any(a) } const r=all([1,"a"] as const)"#,
      r#"Promise<1 | "a">"#,
    ),
    (
      r#"function all<T extends readonly unknown[]>(a: T) { return Promise.any(a) } const r=all([Promise.resolve(1),"a"])"#,
      "Promise<string | number>",
    ),
    (
      r#"async function all<T extends readonly unknown[]>(a: T) { return await Promise.all(a) } const r=all([1,"a"])"#,
      "Promise<(string | number)[]>",
    ),
    (
      r#"async function all<T extends readonly unknown[]>(a: T) { return Promise.all(a) } const r=all([1,"a"] as const)"#,
      r#"Promise<[1, "a"]>"#,
    ),
    (
      r#"async function all<T extends readonly unknown[]>(a: T) { const v = await Promise.all(a); return v } const r=all([Promise.resolve(1),"a"] as const)"#,
      r#"Promise<[number, "a"]>"#,
    ),
    (
      r#"async function all<T extends readonly unknown[]>(a: T) { const v = await Promise.all(a); return v[0] } const r=all([Promise.resolve(1),"a"] as const)"#,
      "Promise<unknown>",
    ),
    (
      "function all<T extends readonly Promise<unknown>[]>(a: T) { return Promise.all(a) } const r=all([Promise.resolve(1)])",
      "Promise<number[]>",
    ),
    (
      "function all<T extends number[]>(a: T) { return Promise.all(a) } const r=all([1,2])",
      "Promise<number[]>",
    ),
    (
      r#"function all<T extends [number,string]>(a: T) { return Promise.all(a) } const r=all([1,"a"])"#,
      "Promise<[number, string]>",
    ),
    (
      r#"class C<T extends readonly unknown[]> { constructor(public a: T) {} all() { return Promise.all(this.a) } } const r=new C([1,"a"] as const).all()"#,
      r#"Promise<[1, "a"]>"#,
    ),
    (
      r#"class C<T extends readonly unknown[]> { constructor(public a: T) {} all() { return Promise.all(this.a) } } const r=new C([1,"a"]).all()"#,
      "Promise<(string | number)[]>",
    ),
    (
      r#"declare function all<T extends readonly unknown[]>(a: T): Promise<{ -readonly [P in keyof T]: Awaited<T[P]> }>; const r=all([1,"a"] as const)"#,
      r#"Promise<[1, "a"]>"#,
    ),
    (
      r#"declare function m<T extends readonly unknown[]>(a: T): { -readonly [P in keyof T]: Awaited<T[P]> }; function all<U extends readonly unknown[]>(a: U) { return m(a) } const r=all([1,"a"] as const)"#,
      r#"[1, "a"]"#,
    ),
    (
      r#"declare function m<T extends readonly unknown[]>(a: T): { -readonly [P in keyof T]: [T[P]] }; function all<U extends readonly unknown[]>(a: U) { return m(a) } const r=all([1,"a"] as const)"#,
      r#"[[1], ["a"]]"#,
    ),
    (
      "declare function m<T>(a: T): { [P in keyof T]: [T[P]] }; function all<U>(a: U) { return m(a) } const r=all({a:1})",
      "{ a: [number]; }",
    ),
    (
      "declare function m<T>(a: T): { [P in keyof T]: [T[P]] }; function all<U extends {a:number}>(a: U) { return m(a) } const r=all({a:1})",
      "{ a: [number]; }",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function all<U extends {a:number}>(a: U) { return m(a) } const r=all({a:1})",
      "{ a?: number | undefined; }",
    ),
    (
      "declare function m<T>(a: T): Readonly<T>; function all<U>(a: U) { return m(a) } const r=all([1])",
      "readonly number[]",
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? 1 : 2; function all<U>(a: U) { return m(a) } const r=all("a")"#,
      "1",
    ),
    (
      r#"declare function m<T>(a: T): T extends (infer V)[] ? V : 2; function all<U>(a: U) { return m(a) } const r=all(["a"])"#,
      "string",
    ),
    (
      "async function f<T extends {a:unknown}>(a: T) { return await a.a } const r=f({a:1})",
      "Promise<unknown>",
    ),
    (
      r#"async function f<T extends {a:unknown}, K extends keyof T>(a: T, k: K) { return await a[k] } const r=f({a:Promise.resolve(1)}, "a")"#,
      "Promise<Promise<number>>",
    ),
    (
      r#"function f<T extends {a:unknown}, K extends keyof T>(a: T, k: K) { return a[k] } const r=f({a:Promise.resolve(1)}, "a")"#,
      "Promise<number>",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; async function f<T>(a: T) { return await m(a) } const r=f({a:1})",
      "Promise<Partial<{ a: number; }>>",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; async function f<T>(a: T) { return m(a) } const r=f({a:1})",
      "Promise<Partial<{ a: number; }>>",
    ),
    (
      "declare function m<T>(a: T): Promise<Partial<T>>; async function f<T>(a: T) { return m(a) } const r=f({a:1})",
      "Promise<Partial<{ a: number; }>>",
    ),
    (
      "declare function m<T>(a: T): Map<string,Partial<T>>; function f<T>(a: T) { return m(a) } const r=f({a:1})",
      "Map<string, Partial<{ a: number; }>>",
    ),
    (
      r#"declare function m<T>(a: T): Set<T extends string ? 1 : 2>; function f<T>(a: T) { return m(a) } const r=f("a")"#,
      "Set<1>",
    ),
    (
      r#"declare function m<T>(a: T): (T extends string ? 1 : 2)[]; function f<T>(a: T) { return m(a) } const r=f("a")"#,
      "1[]",
    ),
    (
      r#"declare function m<T>(a: T): [T extends string ? 1 : 2, T]; function f<T>(a: T) { return m(a) } const r=f("a")"#,
      "[1, string]",
    ),
    (
      r#"declare function m<T>(a: T): {v: T extends string ? 1 : 2}; function f<T>(a: T) { return m(a) } const r=f("a")"#,
      "{ v: 1; }",
    ),
    (
      "declare function m<T>(a: T): {v: Partial<T>}; function f<T>(a: T) { return m(a) } const r=f({a:1})",
      "{ v: Partial<{ a: number; }>; }",
    ),
    (
      "declare function m<T>(a: T): () => Partial<T>; function f<T>(a: T) { return m(a) } const r=f({a:1})",
      "() => Partial<{ a: number; }>",
    ),
    (
      "declare function m<T>(a: T): (v: Partial<T>) => void; function f<T>(a: T) { return m(a) } const r=f({a:1})",
      "(v: Partial<{ a: number; }>) => void",
    ),
    (
      "declare function m<T>(a: T): Partial<T>|undefined; function f<T>(a: T) { return m(a) } const r=f({a:1})",
      "Partial<{ a: number; }> | undefined",
    ),
    (
      "declare function m<T>(a: T): Partial<T>|T; function f<T>(a: T) { return m(a) } const r=f({a:1})",
      "{ a: number; } | Partial<{ a: number; }>",
    ),
    (
      "declare function m<T>(a: T): Partial<T>&{b:1}; function f<T>(a: T) { return m(a) } const r=f({a:1})",
      "Partial<{ a: number; }> & { b: 1; }",
    ),
    (
      r#"declare function m<T>(a: T): `${T&string}x`; function f<T>(a: T) { return m(a) } const r=f("a")"#,
      "`${string}x`",
    ),
    (
      "declare function m<T>(a: T): Exclude<T,undefined>; function f<T>(a: T) { return m(a) } const r=f(1 as number|undefined)",
      "number",
    ),
    (
      "declare function m<T extends ()=>any>(a: T): ReturnType<T>; function f<T extends ()=>any>(a: T) { return m(a) } const r=f(()=>1)",
      "number",
    ),
    (
      "declare function m<T extends ()=>any>(a: T): ReturnType<T>; function f<T>(a: T) { return m(()=>a) } const r=f(1)",
      "1",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T) { const v = m(a); return v } const r=f({a:1})",
      "{ a?: number | undefined; }",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T) { return {v:m(a)} } const r=f({a:1})",
      "{ v: Partial<{ a: number; }>; }",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T extends {a:number}>(a: T) { return m(a).a } const r=f({a:1})",
      "number | undefined",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T extends {a:number}>(a: T) { return m(a).a } const r=f({a:1 as 1})",
      "1 | undefined",
    ),
    (
      r#"declare function m<T>(a: T): Partial<T>; function f<T extends {a:number}>(a: T) { return m(a)["a"] ?? 1 } const r=f({a:1})"#,
      "number",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T extends {a:number}>(a: T) { return m(m(a)) } const r=f({a:1})",
      "{ a?: number | undefined; }",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; declare function n<T>(a: T): Required<T>; function f<T extends {a:number}>(a: T) { return n(m(a)) } const r=f({a:1})",
      "{ a: number; }",
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? 1 : 2; function f<T>(a: T) { return m(a) === 1 ? m(a) : "no" } const r=f("a")"#,
      r#"1 | "no""#,
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? {v:1} : {v:2}; function f<T>(a: T) { return m(a).v } const r=f("a")"#,
      "1 | 2",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T) { return m(a) as T } const r=f({a:1})",
      "{ a: number; }",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T) { return () => m(a) } const r=f({a:1})",
      "() => Partial<{ a: number; }>",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T) { return [m(a)] } const r=f({a:1})",
      "Partial<{ a: number; }>[]",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T) { return [m(a), a] } const r=f({a:1})",
      "Partial<{ a: number; }>[]",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T, b: boolean) { return b ? m(a) : a } const r=f({a:1}, true)",
      "{ a?: number | undefined; }",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T, b: boolean) { if (b) return m(a); return 1 } const r=f({a:1}, true)",
      "1 | Partial<{ a: number; }>",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T) { return m(a) || 1 } const r=f({a:1})",
      "{ a?: number | undefined; }",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T) { return m(a)! } const r=f({a:1})",
      "{ a?: number | undefined; }",
    ),
    (
      "declare function m<T>(a: T): keyof T; function f<T>(a: T) { return m(a) } const r=f({a:1})",
      r#""a""#,
    ),
    (
      "declare function m<T>(a: T): T[keyof T]; function f<T>(a: T) { return m(a) } const r=f({a:1})",
      "number",
    ),
    (
      "declare function m<T>(a: T): T[keyof T][]; function f<T>(a: T) { return m(a) } const r=f({a:1})",
      "number[]",
    ),
    (
      "declare function m<T>(a: T): Record<keyof T & string, 1>; function f<T>(a: T) { return m(a) } const r=f({a:1})",
      "{ a: 1; }",
    ),
    (
      "type M<T>={-readonly [P in keyof T]: T[P]}; function f<T extends readonly unknown[]>(a: M<T>) { return a[0] } const r=f([1] as [1])",
      "unknown",
    ),
    (
      "type M<T>={-readonly [P in keyof T]: T[P]}; function f<T extends readonly unknown[]>(a: M<T>) { return a.length } const r=f([1] as [1])",
      "number",
    ),
    (
      "type M<T>={-readonly [P in keyof T]: T[P]}; function f<T extends readonly unknown[]>(a: M<T>) { return a.slice() } const r=f([1] as [1])",
      "unknown[]",
    ),
    (
      "type M<T>={-readonly [P in keyof T]: T[P]}; function f<T extends readonly number[]>(a: M<T>) { return a.map(v=>v) } const r=f([1] as [1])",
      "number[]",
    ),
    (
      "type M<T>={-readonly [P in keyof T]: T[P]}; function f<T extends readonly number[]>(a: M<T>) { const [v] = a; return v } const r=f([1] as [1])",
      "number",
    ),
    (
      "type M<T>={-readonly [P in keyof T]: T[P]}; function f<T extends {a:unknown}>(a: M<T>) { return a.a } const r=f({a:1})",
      "number",
    ),
    (
      r#"type M<T>={-readonly [P in keyof T]: T[P]}; function f<T extends {a:unknown}>(a: M<T>) { return a["a"] } const r=f({a:1 as 1})"#,
      "1",
    ),
    (
      "type M<T>={-readonly [P in keyof T]: T[P]}; function f<T extends {a:unknown}>(a: M<T>) { const {a: v} = a; return v } const r=f({a:1 as 1})",
      "1",
    ),
    (
      "type M<T>={-readonly [P in keyof T]: [T[P]]}; function f<T extends {a:unknown}>(a: M<T>) { return a.a } const r=f({a:[1]})",
      "[number]",
    ),
    (
      "type M<T>={-readonly [P in keyof T]: [T[P]]}; function f<T extends {a:unknown}>(a: M<T>) { return a.a[0] } const r=f({a:[1]})",
      "number",
    ),
    (
      "type M<T>={-readonly [P in keyof T]: [T[P]]}; declare function m<T>(a: T): M<T>; function f<T extends {a:unknown}>(a: T) { return m(a).a[0] } const r=f({a:1})",
      "number",
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? {v:1} : {v:1}; function f<T>(a: T) { return m(a).v } const r=f("a")"#,
      "1",
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? [1] : [2]; function f<T>(a: T) { return m(a)[0] } const r=f("a")"#,
      "1 | 2",
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? 1 : 2; function f<T>(a: T) { return -m(a) } const r=f("a")"#,
      "number",
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? 1 : 2; function f<T>(a: T) { return !m(a) } const r=f("a")"#,
      "boolean",
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? "a" : undefined; function f<T>(a: T) { return m(a) ?? 1 } const r=f("a")"#,
      r#"1 | "a""#,
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? "a" : undefined; function f<T>(a: T) { return m(a)! } const r=f("a")"#,
      r#""a""#,
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? "a" : undefined; function f<T>(a: T) { return m(a) || 1 } const r=f("a")"#,
      r#"1 | "a""#,
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? "a" : undefined; function f<T>(a: T) { return m(a) && 1 } const r=f("a")"#,
      "number",
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? "a" : undefined; function f<T>(a: T) { const v = m(a); if (v) return v; return 0 } const r=f("a")"#,
      r#""a" | 0"#,
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? "a" : 1; function f<T>(a: T) { const v = m(a); if (typeof v !== "string") return v; return 0 } const r=f("a")"#,
      r#""a" | 0"#,
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? 1 : 2; declare function n<T>(a: T): [T]; function f<T>(a: T) { return n(m(a)) } const r=f("a")"#,
      "[1]",
    ),
    (
      r#"declare function m<T>(a: T): Partial<T>; function f<T extends {a:number}>(a: T): "x"|"y" { return m(a).a === 1 ? "x" : "y" } const r=f({a:1})"#,
      r#""x" | "y""#,
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T) { let v; v = m(a); return v } const r=f({a:1})",
      "{ a?: number | undefined; }",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T) { let v = m(a); v = {}; return v } const r=f({a:1})",
      "{ a?: number | undefined; }",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T[]) { return a.map(v => m(v)) } const r=f([{a:1}])",
      "Partial<{ a: number; }>[]",
    ),
    (
      "declare function m<T>(a: T): Partial<T>; function f<T>(a: T[]) { return a.map(m) } const r=f([{a:1}])",
      "Partial<{ a: number; }>[]",
    ),
    (
      r#"declare function m<T>(a: T): T extends string ? 1 : 2; function f<T>(a: T[]) { return a.map(v => m(v)) } const r=f(["a"])"#,
      "1[]",
    ),
    (
      "declare function m<T>(a: T): Promise<Partial<T>>; function f<T>(a: T) { return m(a).then(v => [v]) } const r=f({a:1})",
      "Promise<Partial<{ a: number; }>[]>",
    ),
    (
      "class C<T> { constructor(public a: T) {} m(): Partial<T> { throw 1 } n() { return this.m() } } const r=new C({a:1}).n()",
      "{ a?: number | undefined; }",
    ),
    (
      "class C<T> { constructor(public a: T) {} m(): Promise<Partial<T>> { throw 1 } async n() { return await this.m() } } const r=new C({a:1}).n()",
      "Promise<Partial<{ a: number; }>>",
    ),
    (
      r#"declare function m<T>(a: T): <V>(v: V) => [T,V]; function f<U>(a: U) { return m(a) } const r=f(1)("a")"#,
      "[number, string]",
    ),
    (
      r#"declare function m<T>(a: T): <V>(v: V) => [Partial<T>,V]; function f<U>(a: U) { return m(a) } const r=f({a:1})("a")"#,
      "[Partial<{ a: number; }>, string]",
    ),
    (
      r#"declare function m<T>(a: T): (v: T) => v is T & string; function f<U>(a: U) { return m(a) } const r=f("a")("a")"#,
      "boolean",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// No value tells anything about the type parameter in `NoInfer<T>`, also as the object of a mapped type.
#[test]
fn test_alias_keys_of_blocked_places() {
  for (declarations, expected) in [
    (
      r#"declare function f<T = "x">(v: Readonly<NoInfer<T>>): T; const r=f("x")"#,
      r#""x""#,
    ),
    (
      r#"declare function f<T>(v: Readonly<NoInfer<T>>): T; const r=f("x")"#,
      "unknown",
    ),
    (
      r#"declare function f<T extends string>(v: Readonly<NoInfer<T>>): T; const r=f("x")"#,
      "string",
    ),
    (
      r#"declare function f<T extends string>(x: T, v: Readonly<NoInfer<T>>): T; const r=f("x","x")"#,
      r#""x""#,
    ),
    (
      r#"declare function f<T extends string>(x: T, v: Readonly<NoInfer<T>>): "E"; declare function f(...args: any[]): "G"; const r=f("x","y")"#,
      r#""G""#,
    ),
    (
      r#"declare function f<T>(x: T, v: Readonly<NoInfer<T>>): "E"; declare function f(...args: any[]): "G"; const r=f({a:1},{a:"y"})"#,
      r#""G""#,
    ),
    (
      r#"declare function f<T>(x: T, v: Readonly<NoInfer<T>>): "E"; declare function f(...args: any[]): "G"; const r=f({a:1},{a:2})"#,
      r#""E""#,
    ),
    (
      r#"declare function f<T>(x: T, v: Partial<NoInfer<T>>): "E"; declare function f(...args: any[]): "G"; const r=f({a:1},{})"#,
      r#""E""#,
    ),
    (
      r#"declare function f<T>(x: T, v: Partial<NoInfer<T>>): "E"; declare function f(...args: any[]): "G"; const r=f({a:1},{a:""})"#,
      r#""G""#,
    ),
    (
      "declare function f<T>(x: T, v: Partial<NoInfer<T>>): T; const r=f({a:1},{a:2})",
      "{ a: number; }",
    ),
    (
      r#"declare function f<T>(x: T, v: Partial<NoInfer<T>>): T; const r=f({a:1,b:""},{a:2})"#,
      "{ a: number; b: string; }",
    ),
    (
      r#"declare function f<T>(x: T, v: NoInfer<Partial<T>>): T; const r=f({a:1,b:""},{a:2})"#,
      "{ a: number; b: string; }",
    ),
    (
      "declare function f<T>(v: NoInfer<Partial<T>>): T; const r=f({a:2})",
      "unknown",
    ),
    (
      "declare function f<T>(v: Partial<NoInfer<T>>): T; const r=f({a:2})",
      "unknown",
    ),
    (
      "declare function f<T>(v: Partial<T>): T; const r=f({a:2})",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(v: Required<NoInfer<T>>): T; const r=f({a:2})",
      "unknown",
    ),
    (
      "declare function f<T={b:1}>(v: Required<NoInfer<T>>): T; const r=f({b:1})",
      "{ b: 1; }",
    ),
    (
      "declare function f<T>(v: Pick<NoInfer<T>,keyof T>): T; const r=f({a:2})",
      "{ a: number; }",
    ),
    (
      "declare function f<T,K extends keyof T>(x: T, v: Pick<NoInfer<T>,K>): [T,K]; const r=f({a:2,b:1},{a:1})",
      r#"[{ a: number; b: number; }, "a"]"#,
    ),
    (
      "declare function f<T>(v: {[P in keyof NoInfer<T>]:T[P]}): T; const r=f({a:2})",
      "unknown",
    ),
    (
      "declare function f<T>(v: {[P in keyof T]:T[P]}): T; const r=f({a:2})",
      "{ a: number; }",
    ),
    (
      "type R<T>={[P in keyof T]:T[P]}; declare function f<T>(v: R<NoInfer<T>>): T; const r=f({a:2})",
      "unknown",
    ),
    (
      "type R<T>={[P in keyof T]:T[P][]}; declare function f<T>(v: R<NoInfer<T>>): T; const r=f({a:[2]})",
      "unknown",
    ),
    (
      "type R<T>={[P in keyof T]:T[P][]}; declare function f<T>(x: T, v: R<NoInfer<T>>): T; const r=f({a:1},{a:[2]})",
      "{ a: number; }",
    ),
    (
      "declare function f<T>(v: Readonly<Partial<NoInfer<T>>>): T; const r=f({a:2})",
      "unknown",
    ),
    (
      "declare function f<T>(v: Readonly<NoInfer<T[]>>): T; const r=f([2])",
      "number",
    ),
    (
      "declare function f<T>(v: Readonly<NoInfer<T>>|undefined): T; const r=f({a:2})",
      "unknown",
    ),
    (
      "declare function f<T>(v?: Readonly<NoInfer<T>>): T; const r=f({a:2})",
      "unknown",
    ),
    (
      "declare function f<T>(v: Record<string,NoInfer<T>>): T; const r=f({a:2})",
      "unknown",
    ),
    (
      "declare function f<T extends string>(v: Record<T,1>): T; const r=f({a:1})",
      r#""a""#,
    ),
    (
      "declare function f<T extends unknown[]>(v: readonly [...NoInfer<T>]): T; const r=f([1])",
      "unknown[]",
    ),
    (
      r#"declare function f<T>(v: Omit<NoInfer<T>,"a">): T; const r=f({b:1})"#,
      "unknown",
    ),
    (
      r#"declare function f<T>(x: T, v: Omit<NoInfer<T>,"a">): T; const r=f({a:1,b:1},{b:1})"#,
      "{ a: number; b: number; }",
    ),
    (
      r#"declare function f<T>(x: T, v: Omit<T,"a">): T; const r=f({a:1,b:1},{b:1})"#,
      "{ a: number; b: number; }",
    ),
    (
      "declare function f<T,U>(x: T, v: (v: Readonly<NoInfer<T>>)=>U): U; const r=f({a:1,b:1},v=>v)",
      "{ readonly a: number; readonly b: number; }",
    ),
    (
      r#"declare function f<T,K extends keyof T>(x: T, k: K, v: Omit<T,K>): [T,K]; const r=f({a:1,b:1},"a",{b:1})"#,
      r#"[{ a: number; b: number; }, "a"]"#,
    ),
    (
      r#"declare function f<T,K extends keyof T>(k: K, v: Omit<T,K>): [T,K]; const r=f("a" as never,{b:1})"#,
      "[unknown, never]",
    ),
    (
      r#"declare function f<T>(v: Omit<{a:T,b:T},"a">): T; const r=f({b:1})"#,
      "number",
    ),
    (
      r#"declare function f<T extends {b:"x"|"y"}>(x: T, v: Omit<T,"a">): T; const r=f({a:1,b:"x"},{b:"x"})"#,
      r#"{ a: number; b: "x"; }"#,
    ),
    (
      r#"declare function f<T>(x: T, v: Omit<T,"a">): "E"; declare function f(...a: any[]): "G"; const r=f({a:1,b:1},{b:""})"#,
      r#""G""#,
    ),
    (
      r#"declare function f<T>(x: T, v: Omit<T,"a">): "E"; declare function f(...a: any[]): "G"; const r=f({a:1,b:1},{b:2})"#,
      r#""E""#,
    ),
    (
      "declare function f<T>(v: Readonly<NoInfer<{a:T}>>): T; const r=f({a:2})",
      "number",
    ),
    (
      "declare function f<T>(v: Partial<NoInfer<{a:T}>>): T; const r=f({a:2})",
      "number",
    ),
    (
      r#"declare function f<T>(v: Pick<NoInfer<{a:T}>,"a">): T; const r=f({a:2})"#,
      "number",
    ),
    (
      "declare function f<T>(v: Readonly<NoInfer<[T,T]>>): T; const r=f([2,2])",
      "number",
    ),
    (
      r#"declare function f<T>(p: T): T; const r=f(() => "x")"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const h: () => "x"; declare function f<T>(p: T, q:NoInfer<T>): T; const r=f(() => "x",h)"#,
      "() => string",
    ),
    (
      r#"declare const h: () => string; declare function f<T>(p: T, q:NoInfer<T>): T; const r=f(() => "x",h)"#,
      "() => string",
    ),
    (
      r#"declare const h: ()=>"x"; declare function f<T>(p: T, q:NoInfer<T>[]): T; const r=f(() => "x",[h])"#,
      "() => string",
    ),
    (
      r#"declare const h: ()=>"x"; declare function f<T>(p: T, q:()=>NoInfer<T>): T; const r=f(() => "x",()=>h)"#,
      "() => string",
    ),
    (
      r#"declare const h: ()=>"x"; declare function f<T>(p: T, q:NoInfer<T>|string): T; const r=f(() => "x",h)"#,
      "() => string",
    ),
    (
      r#"declare const h: ()=>"x"; declare function f<T>(p: T, q:Readonly<NoInfer<T>>): T; const r=f(() => "x",h)"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const h: ()=>"x"; declare function f<T>(q: NoInfer<T>, p: T): T; const r=f(h,() => "x")"#,
      "() => string",
    ),
    (
      r#"declare const h: ()=>"x"; declare function f<T,U extends T>(p: T, q: U): T; const r=f(() => "x",h)"#,
      "() => string",
    ),
    (
      r#"declare const h: ()=>"x"; declare function f<T,U extends T>(p: T, q: U): U; const r=f(() => "x",h)"#,
      r#"() => "x""#,
    ),
    (
      r#"declare const h: ()=>"x"; declare function f<T>(p: T, q: {a:NoInfer<T>}): T; const r=f(() => "x",{a:h})"#,
      "() => string",
    ),
    (
      r#"declare const h: ()=>"x"; declare function f<T>(p: T, ...q: NoInfer<T>[]): T; const r=f(() => "x",h)"#,
      "() => string",
    ),
    (
      r#"declare const h: ()=>"x"; declare function f<T>(p: T, ...q: NoInfer<T>[]): T; const r=f(() => "x",...[h])"#,
      "() => string",
    ),
    (
      r#"declare const h: ()=>"x"; declare function f<T>(p: T, q?: NoInfer<T>): T; const r=f(() => "x",h)"#,
      "() => string",
    ),
    (
      r#"declare const h: {(a:string):"x"}; declare function f<T>(p: T, q: NoInfer<T>): T; const r=f((a: string) => "x",h)"#,
      "(a: string) => string",
    ),
    (
      r#"declare function f<T>(p: T, q: NoInfer<T>): T; const r=f(() => "x",() => "y")"#,
      "() => string",
    ),
    (
      r#"declare const h: {a:()=>"x"}; declare function f<T>(p: T, q: NoInfer<T>): T; const r=f({a:() => "x"},h)"#,
      "{ a: () => string; }",
    ),
    (
      r#"declare const h: {a:()=>"x"}; declare function f<T>(p: T[], q: NoInfer<T>): T; const r=f([{a:() => "x"}],h)"#,
      "{ a: () => string; }",
    ),
    (
      r#"declare const h: ()=>"x"; declare function f<T>(p: T[], q: NoInfer<T>): T; const r=f([() => "x"],h)"#,
      "() => string",
    ),
    (
      r#"declare const h: ()=>"x"; declare function f<T>(p: ()=>T, q: NoInfer<T>): T; const r=f(() => () => "x",h)"#,
      "() => string",
    ),
    (
      "declare const h: ()=>1; declare function f<T>(p: T, q: NoInfer<T>): T; const r=f(() => 1,h)",
      "() => number",
    ),
    (
      r#"declare const h: ()=>"x"; class C<T>{ constructor(p: T, q: NoInfer<T>){} v!:T } const c=new C(() => "x",h); const r=c.v"#,
      "() => string",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A type parameter such as `const T` keeps the parts of a literal, also next to other types and in mapped types.
#[test]
fn test_alias_keys_of_const_type_parameters() {
  for (declarations, expected) in [
    (
      r#"declare function f<const T>(p0:T&{}):[T]; const r=f([1,"a"])"#,
      r#"[readonly [1, "a"]]"#,
    ),
    (
      "declare function f<const T>(p0:T&{}):T|1; const r=f({a:1})",
      "1 | { readonly a: 1; }",
    ),
    (
      "declare function f<const T>(p0:T&{}):T; const r=f({a:1})",
      "{ readonly a: 1; }",
    ),
    (
      r#"declare function f<const T>(p0:T|null):{x:T}; const r=f({a:"a"})"#,
      r#"{ x: { readonly a: "a"; }; }"#,
    ),
    (
      r#"declare function f<const T>(p0:T|(()=>T)):[T]; const r=f(["a"])"#,
      r#"[readonly ["a"]]"#,
    ),
    (
      r#"declare function id<A>(a:A):A; declare function f<const T>(p0:T):[T]; const r=f(id("a"))"#,
      r#"["a"]"#,
    ),
    (
      "declare function f<const T>(p0:T&{}):[T]; const r=f({a:[1]})",
      "[{ readonly a: readonly [1]; }]",
    ),
    (
      r#"declare function f<const T>(p0:T&{}):[T]; const r=f("a")"#,
      r#"["a"]"#,
    ),
    (
      "declare function f<const T>(p0:T&{a:unknown}):[T]; const r=f({a:1})",
      "[{ readonly a: 1; }]",
    ),
    (
      "declare function f<const T>(p0:T&object):[T]; const r=f({a:1})",
      "[{ readonly a: 1; }]",
    ),
    (
      "declare function f<const T>(p0:T&object):[T]; const r=f([1])",
      "[readonly [1]]",
    ),
    (
      "declare function f<const T>(p0:Partial<T>):[T]; const r=f({a:1})",
      "[{ readonly a: 1; }]",
    ),
    (
      "declare function f<const T>(p0:Partial<T>):[T]; const r=f({a:[1]})",
      "[{ readonly a: readonly [1]; }]",
    ),
    (
      "declare function f<const T>(p0:Readonly<T>):[T]; const r=f({a:[1]})",
      "[{ a: readonly [1]; }]",
    ),
    (
      "declare function f<const T>(p0:{a:T&{}}):[T]; const r=f({a:[1]})",
      "[readonly [1]]",
    ),
    (
      "declare function f<const T>(p0:(T&{})[]):[T]; const r=f([[1]])",
      "[readonly [1]]",
    ),
    (
      "declare function f<const T extends unknown[]>(p0:T&{}):[T]; const r=f([1])",
      "[[1]]",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(p0:T&{}):[T]; const r=f([1])",
      "[readonly [1]]",
    ),
    (
      "declare function f<const T extends object>(p0:T):[T]; const r=f([1])",
      "[readonly [1]]",
    ),
    (
      "declare function f<const T>(p0:NonNullable<T>):[T]; const r=f([1])",
      "[readonly [1]]",
    ),
    (
      "declare function f<const T>(p0:T&{a:unknown}):[T]; const r=f({a:[1]})",
      "[{ readonly a: readonly [1]; }]",
    ),
    (
      "declare function f<const T>(p0:T&{a:number}):[T]; const r=f({a:1})",
      "[{ readonly a: 1; }]",
    ),
    (
      "declare function f<const T extends unknown[]>(p0:[...T]):[T]; const r=f([1,[2]])",
      "[[1, readonly [2]]]",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(p0:[...T]):[T]; const r=f([1,[2]])",
      "[[1, readonly [2]]]",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(p0:readonly [...T]):[T]; const r=f([1,[2]])",
      "[[1, readonly [2]]]",
    ),
    (
      "declare function f<const T extends unknown[]>(p0:readonly [...T]):[T]; const r=f([1,[2]])",
      "[[1, readonly [2]]]",
    ),
    (
      "declare function f<const T extends unknown[]>(p0:[1,...T]):[T]; const r=f([1,[2]])",
      "[[readonly [2]]]",
    ),
    (
      "declare function f<const T extends unknown[]>(p0:Partial<T>):[T]; const r=f([1,[2]])",
      "[[1, readonly [2]]]",
    ),
    (
      "declare function f<const T extends unknown[]>(p0:Readonly<T>):[T]; const r=f([1,[2]])",
      "[unknown[]]",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(p0:Readonly<T>):[T]; const r=f([1,[2]])",
      "[readonly [1, readonly [2]]]",
    ),
    (
      "declare function f<const T extends {a:unknown}>(p0:Readonly<T>):[T]; const r=f({a:[1]})",
      "[{ a: readonly [1]; }]",
    ),
    (
      "declare function f<const T extends {a:unknown}>(p0:Readonly<T>):[T]; const r=f({a:1})",
      "[{ a: 1; }]",
    ),
    (
      r#"declare function f<const T extends {a:unknown}>(p0:T["a"], q:T):[T]; const r=f([1],{a:[1]})"#,
      "[{ readonly a: readonly [1]; }]",
    ),
    (
      "declare function f<const T>(p0:T&{}):()=>T; const r=f([1])",
      "() => readonly [1]",
    ),
    (
      "declare function f<const T>(...p0:T[]):[T]; const r=f([1],[2])",
      "[readonly [1] | readonly [2]]",
    ),
    (
      "declare function f<const T>(...p0:(T&{})[]):[T]; const r=f([1],[2])",
      "[readonly [1] | readonly [2]]",
    ),
    (
      "declare function f<const T extends unknown[]>(...p0:T):[T]; const r=f([1],{a:1})",
      "[[readonly [1], { readonly a: 1; }]]",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(...p0:T):[T]; const r=f([1],{a:1})",
      "[readonly [readonly [1], { readonly a: 1; }]]",
    ),
    (
      "declare function f<const T extends unknown[]>(...p0:[...T]):[T]; const r=f([1],{a:1})",
      "[[readonly [1], { readonly a: 1; }]]",
    ),
    (
      "declare function f<const T extends unknown[]>(...p0:[...T,1]):[T]; const r=f([1],{a:1},1)",
      "[[readonly [1], { readonly a: 1; }]]",
    ),
    (
      "declare function f<const T>(p0:{[P in keyof T]:T[P]}):[T]; const r=f({a:[1]})",
      "[{ readonly a: readonly [1]; }]",
    ),
    (
      "declare function f<const T>(p0:{[P in keyof T]:T[P]}):[T]; const r=f([1,[2]])",
      "[readonly [1, readonly [2]]]",
    ),
    (
      "declare function f<const T>(p0:{[P in keyof T]:()=>T[P]}):[T]; const r=f({a:()=>[1]})",
      "[{ readonly a: readonly [1]; }]",
    ),
    (
      "declare function f<const T>(p0:{[P in keyof T]:{v:T[P]}}):[T]; const r=f({a:{v:[1]}})",
      "[{ readonly a: readonly [1]; }]",
    ),
    (
      "declare function f<const T>(p0:()=>T&{}):[T]; const r=f(()=>[1])",
      "[readonly [1]]",
    ),
    (
      r#"declare function f<const T>(p0:()=>T&{}):[T]; const r=f(()=>({a:"a"}))"#,
      r#"[{ readonly a: "a"; }]"#,
    ),
    (
      r#"declare function f<const T>(p0:()=>Partial<T>):[T]; const r=f(()=>({a:"a"}))"#,
      r#"[{ readonly a: "a"; }]"#,
    ),
    (
      r#"declare function f<const T>(p0:()=>T[]):[T]; const r=f(()=>["a"])"#,
      r#"["a"]"#,
    ),
    (
      r#"declare function f<const T>(p0:()=>Promise<T>):[T]; const r=f(async()=>"a")"#,
      "[string]",
    ),
    (
      r#"declare function f<const T>(p0:Promise<T>):[T]; const r=f(Promise.resolve(["a"]))"#,
      "[string[]]",
    ),
    (
      "declare function f<const T extends number[][]>(p0:T):[T]; const r=f([[1],[2]])",
      "[[[1], [2]]]",
    ),
    (
      "declare function f<const T extends (readonly number[])[]>(...p0:T):[T]; const r=f([1],[2])",
      "[[readonly [1], readonly [2]]]",
    ),
    (
      r#"declare function f<const T extends unknown[]>(...p0:T):[T]; const r=f("a",()=>1)"#,
      r#"[["a", () => 1]]"#,
    ),
    (
      r#"declare function f<const T extends unknown[]>(a:1,...p0:T):[T]; const r=f(1,"a",["b"])"#,
      r#"[["a", readonly ["b"]]]"#,
    ),
    (
      r#"declare function f<const T extends unknown[]>(...p0:readonly [...T]):[T]; const r=f("a",["b"])"#,
      r#"[["a", readonly ["b"]]]"#,
    ),
    (
      r#"declare function f<const T extends unknown[]>(p0:[...T,1]):[T]; const r=f(["a",["b"],1])"#,
      r#"[["a", readonly ["b"]]]"#,
    ),
    (
      "declare function f<const T extends {a:number[]}>(p0:T):[T]; const r=f({a:[1]})",
      "[{ readonly a: [1]; }]",
    ),
    (
      "declare function f<const T extends {a:number[]}>(p0:Partial<T>):[T]; const r=f({a:[1]})",
      "[{ readonly a: [1]; }]",
    ),
    (
      "declare function f<const T extends {a:{b:number[]}}>(p0:T):[T]; const r=f({a:{b:[1]}})",
      "[{ readonly a: { readonly b: [1]; }; }]",
    ),
    (
      "declare function f<T extends {a:number[]}>(p0:T):[T]; const r=f({a:[1]} as const)",
      "[{ readonly a: [1]; }]",
    ),
    (
      "declare function f<T>(p0:T[]):[T]; const r=f([[1]] as const)",
      "[readonly [1]]",
    ),
    ("const r=[[1]] as const satisfies number[][]", "[[1]]"),
    ("const r=[[1]] satisfies [[1]]", "[[1]]"),
    (
      "const r={a:[1]} as const satisfies {a:unknown}",
      "{ readonly a: readonly [1]; }",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The constraint of a type parameter can name another one. Only a primitive constraint keeps literal types.
#[test]
fn test_alias_keys_of_dependent_constraints() {
  for (declarations, expected) in [
    (
      "declare function f<T,U extends T>(p: T, q: U): U; const r=f(1 as number,2)",
      "2",
    ),
    ("declare function f<T,U extends T>(p: T, q: U): U; const r=f(1,2)", "2"),
    (
      "declare function f<T,U extends T>(p: T, q: U): [T,U]; const r=f(1,2)",
      "[number, number]",
    ),
    (
      "declare function f<T,U extends T>(p: T, q: U): [T,U]; const r=f(1 as number|string,2)",
      "[string | number, number]",
    ),
    (
      "declare function f<T,U extends T>(p: T, q: U): [T,U]; const r=f({a:1},{a:2,b:3})",
      "[{ a: number; }, { a: number; b: number; }]",
    ),
    (
      "declare function f<T,U extends T[]>(p: T, q: U): [T,U]; const r=f(1,[2])",
      "[number, number[]]",
    ),
    (
      r#"declare function f<T,U extends keyof T>(p: T, q: U): [T,U]; const r=f({a:2},"a")"#,
      r#"[{ a: number; }, "a"]"#,
    ),
    (
      "declare function f<T,U extends T[keyof T]>(p: T, q: U): [T,U]; const r=f({a:2},2)",
      "[{ a: number; }, number]",
    ),
    (
      r#"declare function f<T extends string,U extends T>(p: T, q: U): [T,U]; const r=f("a","a")"#,
      r#"["a", "a"]"#,
    ),
    (
      r#"declare function f<T extends string,U extends T>(q: U): [T,U]; const r=f("a")"#,
      r#"[string, "a"]"#,
    ),
    (
      "declare function f<T,U extends T>(p: T, q: (v:U)=>void): [T,U]; const r=f(1 as number,(v:number)=>{})",
      "[number, number]",
    ),
    (
      r#"declare function f<T,U extends T>(p: T, q: U): [T,U]; const r=f(()=>"x",()=>"y")"#,
      "[() => string, () => string]",
    ),
    (
      "declare function f<T,U extends Partial<T>>(p: T, q: U): [T,U]; const r=f({a:1},{})",
      "[{ a: number; }, {}]",
    ),
    (
      "declare function f<T,U extends T|string>(p: T, q: U): [T,U]; const r=f(1,2)",
      "[number, 2]",
    ),
    (
      r#"declare function f<T,U extends T|string>(p: T, q: U): [T,U]; const r=f(1,"a")"#,
      r#"[number, "a"]"#,
    ),
    (
      r#"declare function f<T,U extends string&T>(p: T, q: U): [T,U]; const r=f("a","a")"#,
      r#"[string, "a"]"#,
    ),
    (
      "declare function f<T,U extends T>(p: T, q: U[]): [T,U]; const r=f(1 as number,[2])",
      "[number, number]",
    ),
    (
      "declare function f<T,U extends T>(p: T, q: ()=>U): [T,U]; const r=f(1 as number,()=>2)",
      "[number, number]",
    ),
    (
      "declare function f<U extends T,T>(p: T, q: U): [T,U]; const r=f(1 as number,2)",
      "[number, number]",
    ),
    (
      r#"declare function f<T,U extends T>(p: T, q: U): [T,U]; const r=f("a" as "a"|"b","a")"#,
      r#"["a" | "b", "a" | "b"]"#,
    ),
    (
      r#"declare function f<T,U extends (v:T)=>unknown>(p: T, q: U): [T,U]; const r=f(1,()=>"a")"#,
      "[number, () => string]",
    ),
    (
      "declare function f<T extends {}|null|undefined>(p: T): T[]; const r=f(1)",
      "1[]",
    ),
    (
      r#"declare function f<T extends {}|boolean>(p: T): T[]; const r=f("a")"#,
      r#""a"[]"#,
    ),
    (
      r#"declare function f<T extends {}|symbol>(p: T): T[]; const r=f("a")"#,
      r#""a"[]"#,
    ),
    (
      r#"declare function f<T extends {}|void, U extends T>(p: T, q: U): [T,U]; const r=f("a","a")"#,
      r#"["a", "a"]"#,
    ),
    (
      "declare function f<T, U extends {}&T>(p: T, q: U): [T,U]; const r=f(1,1)",
      "[number, number]",
    ),
    (
      "declare function f<T, U extends string|T>(p: T, q: U): [T,U]; const r=f(1,1)",
      "[number, 1]",
    ),
    (
      "declare function f<T, U extends [T]|[]>(p: T, q: U): [T,U]; const r=f(1,[1])",
      "[number, [number]]",
    ),
    (
      r#"declare function f<T extends {}|undefined>(p: T): T[]; const r=f("a")"#,
      r#""a"[]"#,
    ),
    (
      "declare function f<T, U extends NoInfer<T>>(p: T, q: U): [T,U]; const r=f(1,1)",
      "[number, number]",
    ),
    (
      "declare function f<T, U extends Promise<T>>(p: T, q: U): [T,U]; const r=f(1,Promise.resolve(2))",
      "[number, Promise<number>]",
    ),
    (
      r#"declare function f<T extends string, U extends `${T}b`>(p: T, q: U): [T,U]; const r=f("a","ab")"#,
      r#"["a", "ab"]"#,
    ),
    (
      r#"declare function f<T, K extends keyof T, V extends T[K]>(p: T, k: K, v: V): [K,V]; const r=f({a:1},"a",2)"#,
      r#"["a", number]"#,
    ),
    (
      r#"declare function f<T, K extends keyof T, V extends T[K]>(p: T, k: K, v: V): V; const r=f({a:1},"a",2)"#,
      "2",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The members of a union without a signature do not count for a callback, and the other ones need the same parameters.
#[test]
fn test_alias_keys_of_callbacks_for_unions() {
  for (declarations, expected) in [
    (
      "declare function f<T>(p:((v:number)=>T)|string[]):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|T[]):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|{a:1}):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|((v:number)=>T)[]):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)&{a?:1}|string[]):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare const g:((v:number)=>unknown)|string[]; let h: typeof g; const q = (h = (v) => v); const r = q(1)",
      "number",
    ),
    (
      r#"declare const f:(<T>(p0:T)=>T)|((p0:(v:number)=>unknown)=>"r"); const r=f(v=>v)"#,
      r#"((v: number) => number) | "r""#,
    ),
    (
      r#"declare const f:(<T>(p0:T)=>T)|((p0:(v:number)=>unknown)=>"r"); const r=f(()=>1)"#,
      r#""r" | (() => number)"#,
    ),
    (
      r#"declare const f:(<T>(p0:T)=>[T])|((p0:(v:number)=>void)=>"r"); const r=f(v=>{})"#,
      r#""r" | [unknown]"#,
    ),
    (
      r#"declare const f:(<T>(p0:T|T[])=>[T])|((p0:(v:number)=>unknown)=>"r"); const r=f(v=>v)"#,
      r#""r" | [(v: number) => number]"#,
    ),
    (
      r#"declare const f:(<T,U>(p0:T|T[])=>T)|((p0:(v:number)=>unknown)=>"r"); const r=f(v=>v)"#,
      r#""r" | ((v: number) => number)"#,
    ),
    (
      "declare function f<T>(p0:(T&((v:number)=>unknown))|T[]):T; const r=f(v=>v)",
      "(v: number) => number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|string):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:string|((v:number)=>T)|undefined):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|((v:number)=>T[])):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|((v:number,w:string)=>T)):T; const r=f((v,w)=>w)",
      "string",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|(()=>T)):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|(()=>string)):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|Function):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|object):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|{}):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|{new(v:string):T}):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|{m(v:string):T}):T; const r=f(v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|{m(v:string):T}):T; const r=f({m:v=>v})",
      "string",
    ),
    (
      "declare function f<T,U>(a:T,p:((v:T)=>U)|U[]):U; const r=f(1,v=>v)",
      "number",
    ),
    (
      "declare function f<T,U>(a:T,p:((v:T)=>U)|U[]):U; const r=f(1,v=>[v])",
      "number[]",
    ),
    (
      "declare function f<T,U>(a:T,p:((v:T)=>U)|string):[T,U]; const r=f(1,v=>[v])",
      "[number, number[]]",
    ),
    (
      "declare function f<T>(a:T,p:T|((v:T)=>T)):T; const r=f({a:1},v=>v)",
      "{ a: number; }",
    ),
    (
      "declare function useState<S>(s:S|(()=>S)):[S,(v:S|((p:S)=>S))=>S]; const q=useState(1); const r=q[1](p=>p)",
      "number",
    ),
    (
      "declare function f<T>(p:{a:((v:number)=>T)|string}):T; const r=f({a:v=>v})",
      "number",
    ),
    (
      "declare function f<T>(p:({a:(v:number)=>T})|{b:string}):T; const r=f({a:v=>v})",
      "number",
    ),
    (
      "declare function f<T>(p:({a:(v:number)=>T})|{a:string}):T; const r=f({a:v=>v})",
      "number",
    ),
    (
      "declare function f<T>(p:(((v:number)=>T)|string)[]):T; const r=f([v=>v])",
      "number",
    ),
    (
      r#"declare function f<T>(...p:(((v:number)=>T)|string)[]):T; const r=f("a",v=>v)"#,
      "number",
    ),
    (
      "declare function f<T>(p:((v:number,...w:string[])=>T)|((v:number,...w:string[])=>T[])):T; const r=f((v,...w)=>w)",
      "string[]",
    ),
    (
      "declare function f<T>(p:((v:number)=>T)|string):T; const r=f(async v=>v)",
      "Promise<number>",
    ),
    (
      "declare function f<T>(p:((v:number)=>Promise<T>)|string):T; const r=f(async v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>T|Promise<T>)|string):T; const r=f(async v=>v)",
      "number",
    ),
    (
      "declare function f<T>(p:((v:number)=>Iterable<T>)|string):T; const r=f(function*(v){yield v})",
      "number",
    ),
    (
      r#"declare const f:((p0:(x:"a")=>unknown)=>"r")|(<T>(p0:(x:T)=>T,p1:T)=>T); const r=f(x=>x,"a")"#,
      "string",
    ),
    (
      r#"declare const f:((p0:(x:"a")=>unknown)=>"r")|(<T>(p0:(x:T)=>T)=>[T]); const r=f(x=>x)"#,
      r#""r" | [unknown]"#,
    ),
    (
      r#"declare const f:((p0:(x:string)=>unknown)=>"r")|(<T>(p0:(x:T)=>void,p1:T)=>[T]); const r=f(x=>x,1)"#,
      r#""r" | [number]"#,
    ),
    (
      r#"declare function f<T>(p0:((x:"a")=>unknown)&((x:T)=>T),p1:T):[T]; const r=f(x=>x,"c")"#,
      "[string]",
    ),
    (
      r#"declare function f<T,U>(p1:T,p0:{(x:"a"):unknown;(x:T):U}):[T,U]; const r=f(1,x=>x)"#,
      r#"[number, number | "a"]"#,
    ),
    (
      "declare function f<T>(p1:T,p0:{(x:T):unknown;(x:T):unknown}):T; const r=f(1,x=>x)",
      "number",
    ),
    (
      "declare function f<T,U>(p1:T,p0:{(x:string):U;(x:T,y:1):U}):[T,U]; const r=f(1,x=>x)",
      "[number, string | number]",
    ),
    (
      r#"declare function f<T>(p0:{(x:T):void;(x:number):void},p1:T):T; const r=f(x=>x,"a")"#,
      "string",
    ),
    (
      r#"declare function f<T>(p0:{(x:T):void;(x:number):void},p1:T):T; const r=f((x:string|number)=>{},"a")"#,
      r#""a""#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A literal for `T & string` keeps its type, but not for a union of such types.
#[test]
fn test_alias_keys_of_literals_for_intersections() {
  for (declarations, expected) in [
    (r#"declare function f<T,U>(a:T&string):[T]; const r=f("x")"#, r#"["x"]"#),
    (
      "declare const s:string; declare function f<T,U>(a?:T&string):[T]; const r=f(s)",
      "[unknown]",
    ),
    (r#"declare function f<T,U>(a:T&{}):[T]; const r=f("x")"#, r#"["x"]"#),
    (
      "declare const s:string; declare function f<T,U>(a?:T&{}):[T]; const r=f(s)",
      "[string]",
    ),
    (
      r#"declare function f<T,U>(a:T&(string|number)):[T]; const r=f("x")"#,
      "[string]",
    ),
    (
      r#"declare function f<T,U>(a?:T&(string|number)):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a:T&(string|number)):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      r#"declare function f<T,U>(a?:T&("x"|1)):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      "declare const s:string; declare function f<T,U>(a:T&unknown):[T]; const r=f(s)",
      "[string]",
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a?:T&unknown):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      "declare const s:string; declare function f<T,U>(a:T&{length:number}):[T]; const r=f(s)",
      "[string]",
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a?:T&{length:number}):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      "declare const s:string; declare function f<T,U>(a:(T|undefined)&string):[T]; const r=f(s)",
      "[unknown]",
    ),
    (
      "declare const s:string; declare function f<T,U>(a?:(T|undefined)&string):[T]; const r=f(s)",
      "[unknown]",
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a:(T|undefined)&string):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      r#"declare function f<T,U>(a:(T|undefined)&(string|number)):[T]; const r=f("x")"#,
      "[string]",
    ),
    (
      "declare const s:string; declare function f<T,U>(a:(T|undefined)&(string|number)):[T]; const r=f(s)",
      "[string]",
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a?:(T|undefined)&(string|number)):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      r#"declare function f<T,U>(a:(T&string)|undefined):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      r#"declare function f<T,U>(a?:(T&string)|undefined):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a:(T&string)|undefined):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      r#"declare function f<T,U>(a:(T&string)|(T&number)):[T]; const r=f("x")"#,
      "[string]",
    ),
    (
      r#"declare function f<T,U>(a?:(T&string)|(T&number)):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      "declare const s:string; declare function f<T,U>(a:(T&string)|(T&number)):[T]; const r=f(s)",
      "[string]",
    ),
    (
      "declare const s:string; declare function f<T,U>(a?:(T&string)|(T&number)):[T]; const r=f(s)",
      "[string]",
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a:(T&string)|(T&number)):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a?:(T&string)|(T&number)):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      r#"declare function f<T,U>(a:(T&string)|1):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      r#"declare function f<T,U>(a?:(T&string)|1):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      "declare const s:string; declare function f<T,U>(a:(T&string)|1):[T]; const r=f(s)",
      "[unknown]",
    ),
    (
      "declare const s:string; declare function f<T,U>(a?:(T&string)|1):[T]; const r=f(s)",
      "[unknown]",
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a:(T&string)|1):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a?:(T&string)|1):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      r#"declare function f<T,U>(a:(T&string)|"y"):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      r#"declare function f<T,U>(a?:(T&string)|"y"):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      r#"declare const s:string; declare function f<T,U>(a:(T&string)|"y"):[T]; const r=f(s)"#,
      "[unknown]",
    ),
    (
      r#"declare const s:string; declare function f<T,U>(a?:(T&string)|"y"):[T]; const r=f(s)"#,
      "[unknown]",
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a:(T&string)|"y"):[T]; const r=f(x)"#,
      r#"["x"]"#,
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a?:(T&string)|"y"):[T]; const r=f(x)"#,
      r#"["x"]"#,
    ),
    (
      r#"declare function f<T,U>(a:(T&string)|T[]):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      r#"declare function f<T,U>(a?:(T&string)|T[]):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      "declare const s:string; declare function f<T,U>(a:(T&string)|T[]):[T]; const r=f(s)",
      "[unknown]",
    ),
    (
      "declare const s:string; declare function f<T,U>(a?:(T&string)|T[]):[T]; const r=f(s)",
      "[unknown]",
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a:(T&string)|T[]):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a?:(T&string)|T[]):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      r#"declare function f<T,U>(a?:T&String):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a:T&String):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      r#"declare function f<T,U>(a?:T&Object):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a:T&Object):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (
      r#"declare function f<T,U>(a?:(T|null)&{}):[T]; const r=f("x")"#,
      r#"["x"]"#,
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a:(T|null)&{}):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
    (r#"declare function f<T,U>(a?:T&U):[T]; const r=f("x")"#, "[unknown]"),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a:T&U):[T]; const r=f(x)"#,
      "[unknown]",
    ),
    (
      r#"declare function f<T,U>(a?:T&U&string):[T]; const r=f("x")"#,
      "[unknown]",
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a:T&U&string):[T]; const r=f(x)"#,
      "[unknown]",
    ),
    (
      r#"declare function f<T,U>(a:T&keyof any):[T]; const r=f("x")"#,
      "[string]",
    ),
    (
      "declare const s:string; declare function f<T,U>(a:T&keyof any):[T]; const r=f(s)",
      "[string]",
    ),
    (
      r#"declare const x:"x"|"y"; declare function f<T,U>(a?:T&keyof any):[T]; const r=f(x)"#,
      r#"["x" | "y"]"#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A call of a union has one signature, with the type parameters of the only generic member.
#[test]
fn test_alias_keys_of_generic_unions() {
  for (declarations, expected) in [
    (
      r#"declare const f:<T>(p0:T&((v:"a")=>void))=>T; const r=f(()=>1)"#,
      "() => number",
    ),
    (
      "declare const f:<T>(p0:T&((v:string)=>unknown))=>T; const r=f(v=>[v])",
      "(v: string) => string[]",
    ),
    ("declare const f:<T>(p0:T&1)=>T[]; const r=f(1)", "unknown[]"),
    ("declare const f:<T>(p0:(T&1)|(T[]&1))=>T[]; const r=f(1)", "unknown[]"),
    (
      r#"declare const f:<T>(p0:T&(()=>"a"))=>T[]; const r=f(()=>"a")"#,
      "unknown[]",
    ),
    ("declare const f:<T>(p0:T&{a:1})=>T; const r=f({a:1})", "unknown"),
    (
      r#"declare const f:<T>(p0:(T&"a")|(T[]&"a"))=>T; const r=f("a")"#,
      "unknown",
    ),
    ("declare const f:<T>(p0:T|(T&undefined))=>T; const r=f(1)", "1"),
    ("declare const f:<T>(p0:T|(T&undefined))=>T; const r=f(true)", "true"),
    (
      "declare const f:<T>(p0:T|(T&undefined))=>T; const r=f(()=>1)",
      "() => 1",
    ),
    (
      r#"declare const f:<T>(p0:((v:T)=>void)&T)=>T; const r=f(()=>"a")"#,
      "() => string",
    ),
    (r#"declare const f:<T>(p0:T&any)=>T; const r=f(()=>"a")"#, "unknown"),
    (
      "declare const f:<T>(p0:(T&((v:string)=>unknown))|(T[]&((v:string)=>unknown)))=>T; const r=f(v=>[v])",
      "(v: string) => string[]",
    ),
    ("declare const f:<T>(p0:T&number[])=>T; const r=f([1])", "unknown"),
    (r#"declare const f:<T>(p0:T&((v:"a")=>void))=>1; const r=f(()=>1)"#, "1"),
    (
      r#"declare const f:<T>(p0:T&{(v:"a"):void})=>T; declare const g:()=>number; const r=f(g)"#,
      "() => number",
    ),
    ("declare const f:<T>(p0:(T&1)|(T[]&1))=>T; const r=f(1)", "unknown"),
    (r#"declare const f:<T>(p0:T&(()=>"a"))=>1; const r=f(()=>"a")"#, "1"),
    (
      "declare const f:<T>(p0:T|(T&undefined))=>T; declare const g:1; const r=f(g)",
      "1",
    ),
    (
      r#"declare const x:(()=>number)&((v:"a")=>void); const r=x("a")"#,
      "void",
    ),
    (
      "declare const f:<T>(p0:(T&((v:string)=>unknown))|(T[]&((v:string)=>unknown)))=>T; const r=f((v:string)=>[v])",
      "(v: string) => string[]",
    ),
    (
      "declare const f:<T>(p0:(T&((v:string)=>unknown))|(T[]&1))=>T; const r=f(v=>[v])",
      "(v: string) => string[]",
    ),
    (
      "declare const f:{<T>(p0:((v:string)=>T)&unknown):T;<T>(p0:((v:string)=>T)&1):T}; const r=f(v=>v)",
      "string",
    ),
    (
      r#"declare const f:<T>(p0:((v:number)=>T)&((v:"a")=>void))=>T; const r=f(v=>[v])"#,
      r#"(number | "a")[]"#,
    ),
    (
      r#"declare const f:{(p:(v:string)=>unknown):"r";<T>(p0:((v:string)=>unknown)&(T|T[])):T}; const r=f(()=>"a")"#,
      r#""r""#,
    ),
    (
      "declare const f:(<T>(p0:T|T[])=>T|1)|(<T>(p0:T|(()=>T))=>()=>T); const r=f({a:1})",
      "1 | { a: number; } | (() => { a: number; })",
    ),
    (
      r#"declare const f:((this:void,p0:any)=>"r")|{<const T>(p0:(v:T)=>void):T[];<T>(p0:(v:string)=>T):{x:T}}; const r=f("a")"#,
      r#"unknown[] | "r""#,
    ),
    (
      r#"declare const f:{<T>():()=>T;(this:void,p0:(v:string)=>unknown):"r"}|(<T>(p0:Partial<T>,p1?:undefined)=>T[]); const r=f(()=>null)"#,
      "unknown[] | (() => unknown)",
    ),
    (
      r#"declare const f:(<T extends unknown[]>(p0:unknown,...r:[...T])=>T)|(()=>"r"); const r=f([1] as const,()=>1)"#,
      r#"unknown[] | "r""#,
    ),
    (
      "declare const f:(<T>(p0:T|undefined,...r:number[])=>T[])|((this:void)=>2); const r=f([1])",
      "2 | number[][]",
    ),
    (
      r#"declare const f:(<T extends unknown[]>(p0:{a:T})=>"g")|{(p0:number[]):null;(this:{a:1},p0:1):1}; const r=f(null!)"#,
      r#""g" | null"#,
    ),
    (
      r#"declare const f:(<const T>(...r:unknown[])=>T|1)|((this:void,p0:any)=>1); const r=f({a:"a"})"#,
      "unknown",
    ),
    (
      "declare const f:(<T>(this:void,p0:T|T[])=>T|1)|{():null;(this:unknown,p0:number[]):null}; const r=f(1 as const)",
      "1 | null",
    ),
    (
      r#"declare const f:(()=>2)|(()=>"r")|(<T>(p0:1,...r:[T,T])=>[T]); const r=f(null!)"#,
      r#"2 | "r" | [unknown]"#,
    ),
    (
      r#"declare function id<A>(a:A):A; declare const f:{<T extends object>(p0:T[]|{a:T}):T|1;<T extends unknown[]>(...r:[...T]):1}|((this:void,p0:string,...r:unknown[])=>null); const r=f(id("a"),true)"#,
      "1 | null",
    ),
    (
      "declare const f:(<T>(p0:any)=>T)|{<const T>(p0:{a:T},p1?:T):1;(this:unknown,p0:(v:string)=>unknown):2}; const r=f(()=>null)",
      "unknown",
    ),
    (
      "declare const f:((p0:1)=>null)|{<T extends object>(p0:T&{},...r:unknown[]):T[];<T extends unknown[]>(p0:T&string):T|1}; const r=f(null!,true)",
      "object[] | null",
    ),
    (
      r#"declare const f:((...r:unknown[])=>"r")|(<T>(p0:Partial<T>)=>{x:T}); const r=f((v:string)=>v)"#,
      r#""r" | { x: unknown; }"#,
    ),
    (
      "declare const f:((this:unknown,p0:unknown)=>1)|{<const T>(p0:Promise<T>):[T];<T,U=T>(this:{a:1},p0:{a:T}):{x:T}}; const r=f(Promise.resolve(1))",
      "1 | [number]",
    ),
    (
      r#"declare const f:{(this:void,p0:()=>"a"):null;(p0:any):null}|(<T>(p0:T&string)=>T[]); const r=f(true)"#,
      "unknown[] | null",
    ),
    (
      r#"declare const f:(<const T>(p0:any)=>()=>T)|{(this:void,p0:string):2;<T>(p0:NoInfer<T>):"g"}; const r=f(1)"#,
      "2 | (() => unknown)",
    ),
    (
      r#"declare const f:(<T extends string|number>(p0:{a:number},...r:[T,T])=>()=>T)|((p0:any)=>null); const r=f([()=>1],"a")"#,
      r#"(() => "a") | null"#,
    ),
    (
      "declare const f:((this:unknown,p0:any)=>2)|(<T>(p0:T|(()=>T))=>T|1); const r=f((v:string)=>v)",
      "unknown",
    ),
    (
      r#"declare const f:{():"r";(this:{a:1},p0:[1],p1:unknown):2}|(<T>(p0:Partial<T>)=>()=>T); const r=f(null!)"#,
      r#""r" | (() => unknown)"#,
    ),
    (
      r#"declare const f:(<T extends unknown[]>(p0:T|undefined,...r:T)=>()=>T)|(()=>"r"); const r=f([()=>1])"#,
      r#""r" | (() => (() => 1)[])"#,
    ),
    (
      "declare const f:(<T>(p0:T[])=>T)|((this:void,p0:(v:string)=>unknown,p1?:unknown,...r:[a?:1])=>null); const r=f(null!,Promise.resolve(1))",
      "unknown",
    ),
    (
      r#"declare const f:{<T>(p0:T):"g";(p0:(v:string,w:1)=>1):1}|(<T>(p0:T|undefined)=>T); const r=f(["a"])"#,
      r#""g" | string[]"#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The variance of a type parameter follows from the comparison of a type with itself for two other arguments.
#[test]
fn test_alias_keys_of_measured_variances() {
  for (declarations, expected) in [
    ("type A<T>=T&any; declare const r:A<1> extends A<never>?1:2", "1"),
    (
      "interface A<T>{x:{a:T}|{a:unknown}} declare const r:A<1|2> extends A<1>?1:2",
      "1",
    ),
    (
      "declare class A<T>{x:{a:T}|{a:unknown}} declare const r:A<unknown> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:{a:T}|{a:unknown}} declare const r:A<number> extends A<string>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:{a:T}&{a:any}} declare const r:A<unknown> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:{a:T}&{a:any}} declare const r:A<()=>number> extends A<()=>1>?1:2",
      "1",
    ),
    (
      "declare class A<T>{x:{a:T}&{a:any}} declare const r:A<()=>number> extends A<()=>1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:(T&{a:1})|{a:1}} declare const r:A<1> extends A<never>?1:2",
      "1",
    ),
    (
      "declare class A<T>{x:(T&{a:1})|{a:1}} declare const r:A<unknown> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{m():(T&{a:1})|{a:1}} declare const r:A<1> extends A<never>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[]|unknown[]} declare const r:A<number> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[]|unknown[]} declare const r:A<{a:number}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      "interface A<T>{readonly x?:T[]|unknown[]} declare const r:A<{a:1}> extends A<{a:1;b:2}>?1:2",
      "1",
    ),
    (
      r#"declare class A<T>{x:[T]|[unknown]} declare const r:A<string> extends A<"a">?1:2"#,
      "1",
    ),
    (
      "interface A<T>{x:Awaited<T>} declare const r:A<{a:1;b:2}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      "interface A<T>{readonly x?:Awaited<T>} declare const r:A<{a:1;b:2}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      r#"interface A<T>{x:Awaited<Promise<T>>} declare const r:A<"a"> extends A<string>?1:2"#,
      "1",
    ),
    (
      "interface A<T>{x:Promise<Awaited<T>>} declare const r:A<never> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{readonly x?:Promise<Awaited<T>>} declare const r:A<{a:1;b:2}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      "interface A<T>{m():Required<T>} declare const r:A<1> extends A<any>?1:2",
      "2",
    ),
    (
      r#"interface A<T>{x:Pick<{a:T,b:1},"b">} declare const r:A<string> extends A<number>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={x:Pick<{a:T,b:1},"b">}; declare const r:A<number> extends A<string>?1:2"#,
      "1",
    ),
    (
      "interface A<T>{x:keyof (T|{a:1})} declare const r:A<string[]> extends A<unknown[]>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:keyof (T|{a:1})} declare const r:A<{a:1}> extends A<{a:number}>?1:2",
      "2",
    ),
    (
      r#"interface A<T>{readonly x?:keyof (T|{a:1})} declare const r:A<"a"> extends A<string>?1:2"#,
      "2",
    ),
    (
      "declare class A<T>{x:keyof (T|{a:1})} declare const r:A<unknown[]> extends A<string[]>?1:2",
      "1",
    ),
    (
      "interface A<T>{m():keyof (T|{a:1})} declare const r:A<string[]> extends A<unknown[]>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:keyof (T|{a:1})} declare const r:A<unknown[]> extends A<string[]>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:keyof (T&{a:1})} declare const r:A<1> extends A<2>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:keyof (T&{a:1})} declare const r:A<number> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:{-readonly[K in keyof T]-?:T[K]}} declare const r:A<1> extends A<any>?1:2",
      "2",
    ),
    (
      "interface A<T>{readonly x?:{-readonly[K in keyof T]-?:T[K]}} declare const r:A<any> extends A<1>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:FlatArray<T,0>} declare const r:A<{a:1}> extends A<{a:number}>?1:2",
      "1",
    ),
    (
      "interface A<T>{readonly x?:FlatArray<T,0>} declare const r:A<string[]> extends A<unknown[]>?1:2",
      "1",
    ),
    (
      "interface A<T>{readonly x?:{get a():string;set a(v:string|T)}} declare const r:A<1> extends A<2>?1:2",
      "1",
    ),
    (
      "declare class A<T>{x:{get a():string;set a(v:string|T)}} declare const r:A<2> extends A<1>?1:2",
      "1",
    ),
    (
      "type A<T>={x:{get a():string;set a(v:string|T)}}; declare const r:A<unknown[]> extends A<string[]>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T extends T?T:T} declare const r:A<{a:1;b:2}> extends A<{a:1}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:T extends T?never:T} declare const r:A<1|2> extends A<1>?1:2",
      "1",
    ),
    (
      r#"interface A<T>{x:T extends T?never:T} declare const r:A<string> extends A<"a">?1:2"#,
      "1",
    ),
    (
      "interface A<T>{x:T extends T?1:1} declare const r:A<{a:number}> extends A<{a:1}>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:T extends T?1:1} declare const r:A<1> extends A<number>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:T extends never?T:unknown} declare const r:A<unknown[]> extends A<string[]>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T extends never?{x:T}:never} declare const r:A<()=>number> extends A<()=>1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T extends unknown?never:T} declare const r:A<{a:1}> extends A<{a:1;b:2}>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T extends (infer U)[]?1:1} declare const r:A<1> extends A<2>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:T extends (infer U)[]?1:1} declare const r:A<2> extends A<1>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:[T] extends T?any:T} declare const r:A<1> extends A<number>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends any?never:T} declare const r:A<{a:number}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends any?any:T} declare const r:A<{a:number}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends never?T:never} declare const r:A<{a:1}> extends A<{a:1;b:2}>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends never?T:1} declare const r:A<unknown[]> extends A<string[]>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends never?T:unknown} declare const r:A<{a:1}> extends A<{a:1;b:2}>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends never?{x:T}:never} declare const r:A<number> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends never?{x:T}:never} declare const r:A<unknown[]> extends A<string[]>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends unknown?never:T} declare const r:A<string> extends A<number>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends unknown?never:T} declare const r:A<1> extends A<never>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends string?T:never} declare const r:A<number> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends string?T:unknown} declare const r:A<{a:number}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends string?{x:T}:never} declare const r:A<1> extends A<never>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends {a:1}?T:never} declare const r:A<()=>number> extends A<()=>1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends {a:1}?T:1} declare const r:A<string> extends A<number>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends {a:1}?T:unknown} declare const r:A<{a:number}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends {a:1}?T:unknown} declare const r:A<number> extends A<string>?1:2",
      "1",
    ),
    (
      r#"interface A<T>{x:[T] extends {a:infer U}?T:1} declare const r:A<string> extends A<"a">?1:2"#,
      "1",
    ),
    (
      "interface A<T>{x:[T] extends {a:infer U}?1:2} declare const r:A<2> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends {a:infer U}?T:unknown} declare const r:A<1|2> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends {a:infer U}?T:unknown} declare const r:A<unknown[]> extends A<string[]>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends (infer U)[]?never:T} declare const r:A<unknown> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends (infer U)[]?never:T} declare const r:A<number> extends A<string>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends (infer U)[]?any:T} declare const r:A<2> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:[T] extends (infer U)[]?U:never} declare const r:A<number> extends A<1>?1:2",
      "2",
    ),
    (
      "interface A<T>{x:T[] extends T?any:T} declare const r:A<{a:1;b:2}> extends A<{a:1}>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends T?any:T} declare const r:A<{a:1}> extends A<{a:number}>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends any?never:T} declare const r:A<1> extends A<never>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends any?any:T} declare const r:A<{a:1}> extends A<{a:1;b:2}>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends never?{x:T}:never} declare const r:A<unknown> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends unknown?never:T} declare const r:A<string> extends A<number>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends unknown?never:T} declare const r:A<number> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends string?T:never} declare const r:A<number> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends string?T:never} declare const r:A<()=>number> extends A<()=>1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends string?T:1} declare const r:A<number> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends string?T:unknown} declare const r:A<1|2> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends string?T:unknown} declare const r:A<()=>number> extends A<()=>1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends {a:1}?T:never} declare const r:A<2> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends {a:1}?T:1} declare const r:A<unknown> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends {a:1}?T:1} declare const r:A<number> extends A<string>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends {a:1}?1:2} declare const r:A<string> extends A<number>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends {a:1}?T:unknown} declare const r:A<1|2> extends A<1>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T[] extends {a:1}?T:unknown} declare const r:A<2> extends A<1>?1:2",
      "1",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// TypeScript stops at the third repetition of a declaration, whose arguments come first in the order of the program.
#[test]
fn test_alias_keys_of_repeated_generic_types() {
  for (declarations, expected) in [
    (
      "interface A<T>{x:T[]} interface B<T>{x:T[]} declare const r:A<A<A<number>>> extends B<B<B<1>>>?1:2",
      "2",
    ),
    (
      "type A<T>={x:Promise<T>}; type B<T>={x:Promise<T>}; declare const r:A<A<A<A<{a:number}>>>> extends B<B<B<B<{a:1}>>>>?1:2",
      "1",
    ),
    (
      "declare class A<T>{x:Promise<T>} declare class B<T>{x:Promise<T>} declare const r:A<A<A<A<string>>>> extends B<B<B<B<number>>>>?1:2",
      "1",
    ),
    (
      "type A<T>={x:Set<T>}; type B<T>={x:Set<T>}; declare const r:A<A<A<A<{a:number}>>>> extends B<B<B<B<{a:1}>>>>?1:2",
      "1",
    ),
    (
      "declare class A<T>{x:Set<T>} declare class B<T>{x:Set<T>} declare const r:A<A<A<A<string>>>> extends B<B<B<B<number>>>>?1:2",
      "1",
    ),
    (
      "type A<T>={x:Map<number,T>}; type B<T>={x:Map<number,T>}; declare const r:A<A<A<A<{a:number}>>>> extends B<B<B<B<{a:1}>>>>?1:2",
      "1",
    ),
    (
      "declare class A<T>{x:Map<number,T>} declare class B<T>{x:Map<number,T>} declare const r:A<A<A<A<string>>>> extends B<B<B<B<number>>>>?1:2",
      "1",
    ),
    (
      "type A<T>={x:Map<T,1>}; type B<T>={x:Map<T,1>}; declare const r:A<A<A<A<{a:number}>>>> extends B<B<B<B<{a:1}>>>>?1:2",
      "1",
    ),
    (
      "declare class A<T>{x:Map<T,1>} declare class B<T>{x:Map<T,1>} declare const r:A<A<A<A<string>>>> extends B<B<B<B<number>>>>?1:2",
      "1",
    ),
    (
      "type A<T>={x:Iterable<T>}; type B<T>={x:Iterable<T>}; declare const r:A<A<A<A<{a:number}>>>> extends B<B<B<B<{a:1}>>>>?1:2",
      "1",
    ),
    (
      "declare class A<T>{x:Iterable<T>} declare class B<T>{x:Iterable<T>} declare const r:A<A<A<A<string>>>> extends B<B<B<B<number>>>>?1:2",
      "1",
    ),
    (
      "type A<T>={x:ReadonlySet<T>}; type B<T>={x:ReadonlySet<T>}; declare const r:A<A<A<A<{a:number}>>>> extends B<B<B<B<{a:1}>>>>?1:2",
      "1",
    ),
    (
      "declare class A<T>{x:ReadonlySet<T>} declare class B<T>{x:ReadonlySet<T>} declare const r:A<A<A<A<string>>>> extends B<B<B<B<number>>>>?1:2",
      "1",
    ),
    (
      "type A<T>={x:Generator<T>}; type B<T>={x:Generator<T>}; declare const r:A<A<A<A<{a:number}>>>> extends B<B<B<B<{a:1}>>>>?1:2",
      "1",
    ),
    (
      "declare class A<T>{x:Generator<T>} declare class B<T>{x:Generator<T>} declare const r:A<A<A<A<string>>>> extends B<B<B<B<number>>>>?1:2",
      "1",
    ),
    (
      "type A<T>={x:PromiseLike<T>}; type B<T>={x:PromiseLike<T>}; declare const r:A<A<A<A<{a:number}>>>> extends B<B<B<B<{a:1}>>>>?1:2",
      "1",
    ),
    (
      "declare class A<T>{x:PromiseLike<T>} declare class B<T>{x:PromiseLike<T>} declare const r:A<A<A<A<string>>>> extends B<B<B<B<number>>>>?1:2",
      "1",
    ),
    (
      "interface A<T>{x:T&{z:1}} interface B<T>{x:T&{z:1}} declare const r:A<A<A<number>>> extends B<B<B<1>>>?1:2",
      "1",
    ),
    (
      "type A<T>={x:T&{z:1}}; type B<T>={x:T&{z:1}}; declare const r:A<A<A<1>>> extends B<B<B<2>>>?1:2",
      "1",
    ),
    (
      "type A<T>={x:T&{z:1}}; type B<T>={x:T&{z:1}}; declare const r:A<A<A<A<{a:number}>>>> extends B<B<B<B<{a:1}>>>>?1:2",
      "1",
    ),
    (
      "declare class A<T>{x:T&{z:1}} declare class B<T>{x:T&{z:1}} declare const r:A<A<A<A<string>>>> extends B<B<B<B<number>>>>?1:2",
      "1",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The combined signature of a union has the elements of a rest tuple as its parameters.
#[test]
fn test_alias_keys_of_rest_tuples_of_unions() {
  for (declarations, expected) in [
    (
      r#"declare const f:(<T=string>(...p0:[string,number?])=>"1")|(()=>"2"); const r=f("x",1)"#,
      r#""1" | "2""#,
    ),
    (
      r#"declare const f:(<T=string>(...p0:[string,number])=>"1")|((...p:any[])=>"9"); const r=f("x",1)"#,
      r#""1" | "9""#,
    ),
    (
      r#"declare const f:(<T=string>(...p0:[string,number?])=>"1")|((a:string,b?:number)=>"9"); const r=f("x",1)"#,
      r#""1" | "9""#,
    ),
    (
      r#"declare const f:(<T>(...p0:[T,number?])=>T)|((...a:string[])=>"9"); const r=f("x")"#,
      r#""x" | "9""#,
    ),
    (
      r#"declare const f:(<T>(...p0:[T,number?])=>T)|((a:string)=>"9"); const r=f("x")"#,
      r#""x" | "9""#,
    ),
    (
      r#"declare const f:(<T>(...p0:[a?:T])=>T)|((a:string)=>"9"); const r=f("x")"#,
      r#""x" | "9""#,
    ),
    (
      r#"declare const f:(<T>(...p0:[T,...number[]])=>T)|((a:string)=>"9"); const r=f("x",1)"#,
      r#""x" | "9""#,
    ),
    (
      r#"declare const f:(<T>(...p0:[T,...number[]])=>T)|((a:string,b?:number)=>"9"); const r=f("x",1)"#,
      r#""x" | "9""#,
    ),
    (
      r#"declare const f:(<T>(...p0:[...number[],T])=>T)|((a:number,b?:number)=>"9"); const r=f(1,1)"#,
      r#"1 | "9""#,
    ),
    (
      r#"declare const f:(<T>(...p0:readonly [T,number?])=>T)|((a:string)=>"9"); const r=f("x")"#,
      r#""x" | "9""#,
    ),
    (
      r#"declare const f:(<T>(...p0:[T,number]|[T])=>T)|((a:string)=>"9"); const r=f("x")"#,
      r#""x" | "9""#,
    ),
    (
      r#"type P=[string,number?]; declare const f:(<T=1>(...p0:P)=>T)|((a:string)=>"9"); const r=f("x")"#,
      r#"1 | "9""#,
    ),
    (
      r#"declare const f:(<T>(...p0:[T,number?])=>T)|((a:string,b:number)=>"9"); const r=f("x",1)"#,
      r#""x" | "9""#,
    ),
    (
      r#"declare const f:(<T>(...p0:[T?,number?])=>T)|((a:string,b?:number)=>"9"); const r=f("x",1)"#,
      r#""x" | "9""#,
    ),
    (
      r#"declare const f:(<T>(...p0:[T?,number?])=>T)|((a?:string,b?:number)=>"9"); const r=f()"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(...p0:[1,T?])=>T)|((a:1,b?:number)=>"9"); const r=f(1)"#,
      "unknown",
    ),
    (
      r#"declare const f:(<T>(...p0:[1,T?])=>T)|((a:1,b?:number)=>"9"); const r=f(1,2)"#,
      r#"2 | "9""#,
    ),
    (
      r#"declare const f:(<T>(...p0:[1,T?])=>[T])|((a:1,b?:number)=>"9"); const r=f(1,2)"#,
      r#""9" | [2]"#,
    ),
    (
      r#"declare const f:(<T>(...p0:[1,T?,...string[]])=>[T])|((a:1,b?:number)=>"9"); const r=f(1,2)"#,
      r#""9" | [2]"#,
    ),
    (
      r#"declare const f:(<T>(...p0:[1,T?,...string[]])=>[T])|((...a:(string|number)[])=>"9"); const r=f(1,2,"a")"#,
      r#""9" | [number]"#,
    ),
    (
      r#"declare const f:(<T>(a?:T)=>[T])|((a?:number)=>"9"); const r=f(2)"#,
      r#""9" | [2]"#,
    ),
    (
      r#"declare const f:(<T>(a?:T)=>[T])|((a?:number|string)=>"9"); const r=f(2)"#,
      r#""9" | [2]"#,
    ),
    (
      r#"declare const f:(<T>(a?:T)=>[T])|((a?:number|string)=>"9"); const r=f(null! as number|undefined)"#,
      r#""9" | [number]"#,
    ),
    (
      r#"declare const f:(<T>(a?:T)=>[T])|((a:number|string)=>"9"); const r=f(2)"#,
      r#""9" | [number]"#,
    ),
    (
      r#"declare const f:(<T>(a?:T)=>[T])|((a?:unknown)=>"9"); const r=f(null! as number|undefined)"#,
      r#""9" | [number]"#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// TypeScript measures how a declaration uses its type parameter, before it knows the members for the type arguments. So an
/// intersection such as `T & { a: 1 }` keeps the member of `T`, and a condition stays open if `any` could change it.
#[test]
fn test_alias_keys_of_dependent_members() {
  for (declarations, condition, expected) in [
    (r#"interface A<T>{x:Pick<T & {a:1}, "a">}"#, "A<1> extends A<2>", false),
    (
      r#"interface A<T>{f():Pick<T & {a:1}, "a">}"#,
      "A<1> extends A<string>",
      false,
    ),
    (
      r#"interface A<T>{x:Pick<T & {a:1}, "a">}"#,
      "A<{a:number}> extends A<{a:1}>",
      false,
    ),
    (
      r#"interface A<T>{f():Pick<T & {a:1}, "a">}"#,
      "A<{a:1}> extends A<{a:1,b:2}>",
      false,
    ),
    (
      r#"interface A<T>{f:(v:Pick<T & {a:1}, "a">)=>void}"#,
      "A<string[]> extends A<number[]>",
      false,
    ),
    (
      r#"interface A<T>{f():Pick<T & {a:string},"a">}"#,
      "A<number> extends A<1>",
      false,
    ),
    (
      r#"interface A<T>{f:(v:Pick<T & {a:string},"a">)=>void}"#,
      "A<string> extends A<number>",
      false,
    ),
    (
      r#"interface A<T>{f:(v:Pick<T & {a:string},"a">)=>void}"#,
      "A<{a:1,b:2}> extends A<{a:1}>",
      false,
    ),
    (
      r#"interface A<T>{f():Pick<T & {a:string},"a">}"#,
      "A<string[]> extends A<number[]>",
      false,
    ),
    (
      r#"interface A<T>{f:(v:Pick<T & {a:1}, "a" & keyof (T & {a:1})>)=>void}"#,
      "A<never> extends A<1>",
      true,
    ),
    (
      r#"interface A<T>{x:Pick<T & {a:1}, "a" & keyof (T & {a:1})>}"#,
      "A<1> extends A<never>",
      true,
    ),
    (
      r#"interface A<T>{f():Pick<T & {a:1}, "a" & keyof (T & {a:1})>}"#,
      "A<1> extends A<never>",
      true,
    ),
    (
      "interface A<T>{x:Extract<[{ [K in keyof T]: string }[keyof T]], [T]>[0]}",
      "A<1> extends A<2>",
      false,
    ),
    (
      "interface A<T>{f:(v:Extract<[{ [K in keyof T]: string }[keyof T]], [T]>[0])=>void}",
      "A<1> extends A<number>",
      false,
    ),
    (
      "interface A<T>{f():Extract<[{ [K in keyof T]: string }[keyof T]], [T]>[0]}",
      "A<1> extends A<string>",
      false,
    ),
    (
      "interface A<T>{f():Extract<[{ [K in keyof T]: string }[keyof T]], [T]>[0]}",
      "A<string> extends A<number>",
      false,
    ),
    (
      "interface A<T>{x:Extract<[{ [K in keyof T]: string }[keyof T]], [T]>[0]}",
      "A<{a:number}> extends A<{a:1}>",
      false,
    ),
    (
      "interface A<T>{f(v:Extract<[{ [K in keyof T]: string }[keyof T]], [T]>[0]):void}",
      "A<{a:1}> extends A<{b:1}>",
      false,
    ),
    (
      "interface A<T>{f():Extract<[{ [K in keyof T]: string }[keyof T]], [T]>[0]}",
      "A<{a:1}> extends A<{a:1,b:2}>",
      false,
    ),
    (
      "interface A<T>{f:(v:Extract<[{ [K in keyof T]: string }[keyof T]], [T]>[0])=>void}",
      "A<1[]> extends A<number[]>",
      false,
    ),
    (
      "interface A<T>{f:(v:Extract<[{ [K in keyof T]: string }[keyof T]], [T]>[0])=>void}",
      "A<string[]> extends A<number[]>",
      false,
    ),
    (
      "interface A<T>{x:Extract<[{[K in keyof T]: T[K]}[keyof T]], [T]>[0]}",
      "A<1> extends A<2>",
      false,
    ),
    (
      "interface A<T>{f:(v:Extract<[{[K in keyof T]: T[K]}[keyof T]], [T]>[0])=>void}",
      "A<1> extends A<number>",
      false,
    ),
    (
      "interface A<T>{f(v:Extract<[{[K in keyof T]: T[K]}[keyof T]], [T]>[0]):void}",
      "A<1> extends A<string>",
      false,
    ),
    (
      "interface A<T>{f():Extract<[{[K in keyof T]: T[K]}[keyof T]], [T]>[0]}",
      "A<{a:1}> extends A<{a:number}>",
      false,
    ),
    (
      "interface A<T>{x:Extract<[{[K in keyof T]: T[K]}[keyof T]], [T]>[0]}",
      "A<{a:1}> extends A<{b:1}>",
      false,
    ),
    (
      "interface A<T>{f:(v:Extract<[{[K in keyof T]: T[K]}[keyof T]], [T]>[0])=>void}",
      "A<{a:1,b:2}> extends A<{a:1}>",
      false,
    ),
    (
      "interface A<T>{f(v:Extract<[{[K in keyof T]: T[K]}[keyof T]], [T]>[0]):void}",
      "A<never> extends A<1>",
      false,
    ),
    (
      "interface A<T>{f():Extract<[{[K in keyof T]: T[K]}[keyof T]], [T]>[0]}",
      "A<1[]> extends A<number[]>",
      false,
    ),
    (
      "interface A<T>{x:Extract<[{[K in keyof T]: T[K]}[keyof T]], [T]>[0]}",
      r#"A<"x"> extends A<string>"#,
      false,
    ),
    (r#"interface A<T>{x:(T & {a:1})["a"]}"#, "A<1> extends A<2>", false),
    (r#"interface A<T>{x:Pick<T & {a:1},"a">}"#, "A<1> extends A<2>", false),
    (
      r#"interface A<T>{x:{[K in "a"]:(T&{a:1})[K]}}"#,
      "A<1> extends A<2>",
      false,
    ),
    (r#"interface A<T>{x:{a:(T&{a:1})["a"]}}"#, "A<1> extends A<2>", false),
    (
      r#"type P<T,K extends keyof T>={[X in K]:T[X]}; interface A<T>{x:P<T & {a:1},"a">}"#,
      "A<1> extends A<2>",
      false,
    ),
    (
      r#"interface A<T>{x:Readonly<T & {a:1}>["a"]}"#,
      "A<1> extends A<2>",
      false,
    ),
    (
      r#"interface A<T>{x:(T & {a:1})["a" & keyof (T & {a:1})]}"#,
      "A<1> extends A<never>",
      false,
    ),
    (
      r#"interface A<T>{x:Pick<T, "a" & keyof T>}"#,
      "A<{a:1}> extends A<{a:2}>",
      false,
    ),
    (
      r#"interface A<T>{x:(T & {a:1})["a"]}"#,
      "A<{a:1}> extends A<{a:2}>",
      false,
    ),
    (
      r#"interface A<T>{x:(T & {a:1})["a"]}"#,
      "A<{a:string}> extends A<{a:2}>",
      false,
    ),
    (
      r#"interface A<T>{x:(T & {a:1})["a"]}"#,
      "A<string> extends A<number>",
      false,
    ),
    (
      r#"interface A<T extends {a:number}>{x:T["a"]}"#,
      "A<{a:1}> extends A<{a:2}>",
      false,
    ),
    (
      r#"interface A<T extends {a:number}>{x:T["a"]}"#,
      "A<{a:1,b:1}> extends A<{a:1}>",
      true,
    ),
    (
      r#"interface A<T extends {a:number}>{x:T["a"]}"#,
      "A<{a:1}> extends A<{a:1,b:1}>",
      false,
    ),
    (
      r#"interface A<T extends {a:number}>{x:(T&{b:1})["a"]}"#,
      "A<{a:1}> extends A<{a:1,b:1}>",
      false,
    ),
    (
      r#"interface A<T extends {a:number}>{x:(T&{b:1})["b"]}"#,
      "A<{a:1}> extends A<{a:1,b:1}>",
      false,
    ),
    (
      r#"interface A<T extends {a:number}>{x:(T&{b:1})["b"]}"#,
      "A<{a:1}> extends A<{a:2}>",
      false,
    ),
    (r#"type A<T>={x:(T & {a:1})["a"]}"#, "A<1> extends A<2>", false),
    (r#"type X=Pick<Readonly<1&{a:1}>,"a">"#, "X extends {a:1}", true),
    (r#"type X=Pick<Readonly<1&{a:1}>,"a">"#, "{a:1} extends X", true),
    ("type X=Readonly<1&{a:1}>", "X extends {a:1;toFixed():string}", true),
    ("type X=Readonly<1&{a:1}>", "X extends number", false),
    (r#"type X=Readonly<"x"&{a:1}>"#, "X extends {length:number}", true),
    (r#"type X=Readonly<"x"&{a:1}>"#, "X extends {length:string}", false),
    (r#"type X=Readonly<"x"&{a:1}>"#, r#""a" extends keyof X"#, true),
    (r#"type X=Partial<"x"&{a:1}>"#, "{} extends X", true),
    (r#"type X=Partial<"x"&{a:1}>"#, "{a:2} extends X", false),
    (r#"type X=Required<"x"&{a?:1}>"#, "X extends {a:1}", true),
    ("type X=Readonly<string&{a:1}>[0]", "X extends string", true),
    ("type X=Readonly<string&{a:1}>", r#"Pick<X,"a"> extends {a:1}"#, true),
    ("type X=keyof (1&{a:1})", r#""a" extends X"#, true),
    ("type X=keyof (1&{a:1})", r#""toFixed" extends X"#, true),
    ("type X=keyof (1&{a:1})", r#""b" extends X"#, false),
    (r#"type X=Omit<1&{a:1},"a">"#, r#""a" extends keyof X"#, false),
    (r#"type X=Omit<1&{a:1;b:2},"a">"#, "X extends {b:2}", true),
    (
      r#"type X=Omit<1&{a:1;b:2},"a">"#,
      "X extends {b:2;toFixed():string}",
      true,
    ),
    ("type X={[K in keyof (1&{a:1})]:string}", "X extends {a:string}", true),
    (
      "type X={[K in keyof (1&{a:1})]:string}",
      "X extends {a:string;toFixed:string}",
      true,
    ),
    ("type X={[K in keyof (1&{a:1})]:string}", "{a:string} extends X", false),
    (
      "type A<T>={x:Extract<[{[K in keyof T]:T[K]|undefined}[keyof T]], [T]>[0]}",
      "A<{a:2}> extends A<unknown>",
      false,
    ),
    (
      "interface A<T>{f():Extract<[{[K in keyof (T & {a:1})]:T}[keyof T]], [number]>[0]}",
      "A<string> extends A<never>",
      false,
    ),
    (
      r#"interface A<T>{f():({a:1} & T)["a"]}"#,
      "A<number[]> extends A<{a:2}>",
      false,
    ),
    (
      r#"interface A<T>{x:Pick<T & {a:1}, "a">}"#,
      "A<[1]> extends A<never>",
      false,
    ),
    (
      r#"type A<T>={x:{p:[(Readonly<T & {a:1}>)["a"]]}}"#,
      "A<{a:number}> extends A<{a:1}>",
      false,
    ),
    (
      r#"interface A<T>{f():Pick<T & {a:1}, "a">}"#,
      "A<unknown> extends A<[1]>",
      false,
    ),
    (
      "type A<T>={f(v:Extract<[{[K in keyof T]:K}[keyof T]], [string]>[0]):void}",
      "A<{a:1}> extends A<1>",
      false,
    ),
    (
      r#"type A<T>={x:(T & {a:1})["a"]}"#,
      "A<string> extends A<number>",
      false,
    ),
    (
      r#"interface A<T>{f():(T & {a:1})["a"]}"#,
      "A<unknown> extends A<2>",
      false,
    ),
    (r#"type A<T>={x:(T & {a:1})["a"]}"#, "A<{a:number}> extends A<2>", false),
    (
      "interface A<T>{f():Exclude<[{[K in keyof T]:1}[keyof T]], [T]>}",
      "A<{a:1,b:2}> extends A<{a:string}>",
      false,
    ),
    (
      r#"type A<T>={f:(v:[[Pick<{a:1} & T, "a" & keyof (T & {a:1})>]])=>void}"#,
      "A<{a:string}> extends A<number>",
      true,
    ),
    (
      "interface A<T>{f:(v:Extract<[{[K in keyof (T & {a:1})]:string}[keyof T]], [T[keyof T]]>[0])=>void}",
      "A<{a:2}> extends A<1>",
      false,
    ),
    (
      "type A<T>={f(v:Exclude<[{[K in keyof T]?:1}[keyof T]], [T]>):void}",
      "A<[1]> extends A<{a:string}>",
      false,
    ),
    (
      "interface A<T>{f:(v:Extract<[{[K in keyof T]:T[K]}[keyof T]], [number]>)=>void}",
      "A<{a:1}> extends A<number>",
      false,
    ),
    (
      "type A<T>={f:(v:Exclude<[{[K in keyof T]:1}[keyof T]], [T]>)=>void}",
      "A<unknown> extends A<{b:1}>",
      false,
    ),
    (
      "interface A<T>{x:Extract<[{[K in keyof (T & {a:1})]:K}[keyof T]], [number]>}",
      "A<1> extends A<unknown>",
      false,
    ),
    (
      r#"interface A<T>{x:{p:(Readonly<T & {a:1}>)["a"]}}"#,
      "A<number[]> extends A<1|2>",
      false,
    ),
    (
      r#"interface A<T>{f:(v:(Readonly<T & {a:1}>)["a"])=>void}"#,
      "A<1|2> extends A<number>",
      false,
    ),
    (
      r#"interface A<T>{x:(T & {a:1})["a"]}"#,
      "A<number> extends A<{a:1}>",
      false,
    ),
    (
      "interface A<T>{f():{p:Extract<[{[K in keyof T]:[T[K]]}[keyof T]], [string]>}}",
      r#"A<number> extends A<"x">"#,
      false,
    ),
    (
      "interface A<T>{f(v:Exclude<[{[K in keyof T]:1}[keyof T]], [T]>):void}",
      "A<{a:string}> extends A<unknown>",
      false,
    ),
    (
      r#"interface A<T>{f:(v:{p:Pick<{a:1} & T, "a">})=>void}"#,
      r#"A<"x"> extends A<{a:2}>"#,
      false,
    ),
    (
      r#"interface A<T>{x:({a:1} & T)["a"]}"#,
      "A<string> extends A<{a:number}>",
      false,
    ),
    (
      "interface A<T>{f(v:{p:[Extract<[{[K in keyof T]:T[K]}[keyof T]], [number]>[0]]}):void}",
      "A<1> extends A<number>",
      false,
    ),
    (
      r#"interface A<T>{f():{p:[Pick<Readonly<T & {a:1}>, "a">]}}"#,
      "A<[1]> extends A<never>",
      false,
    ),
    (
      "type A<T>={f():Extract<[{[K in keyof T]:[T[K]]}[keyof T]], [T[keyof T]]>[0]}",
      r#"A<1|2> extends A<"x">"#,
      false,
    ),
    (
      r#"interface A<T>{x:(Readonly<T & {a:1}>)["a"]}"#,
      r#"A<1|2> extends A<"x">"#,
      false,
    ),
    (
      r#"interface A<T>{x:Pick<T & {b:2;a:1}, "a">}"#,
      "A<string> extends A<1>",
      false,
    ),
    (
      r#"type A<T>={f():(Readonly<T & {a:1}>)["a"]}"#,
      "A<1[]> extends A<string>",
      false,
    ),
    (
      "interface A<T>{f(v:Extract<[{[K in keyof T]:[T[K]]}[keyof T]], [string]>[0]):void}",
      "A<{a:string}> extends A<number[]>",
      false,
    ),
    (
      "interface A<T>{f(v:[Exclude<[{[K in keyof (T & {a:1})]:1}[keyof T]], [T]>]):void}",
      "A<{a:number}> extends A<string>",
      false,
    ),
    (
      r#"interface A<T>{f(v:Pick<T & {a:string}, "a">):void}"#,
      "A<{a:2}> extends A<{a:1}>",
      false,
    ),
    (
      r#"interface A<T>{f():(T & {a:1;b:T})["a"]}"#,
      "A<number[]> extends A<{b:1}>",
      false,
    ),
    (
      r#"interface A<T>{f:(v:(T & {a:1;b:T})["a"])=>void}"#,
      r#"A<number[]> extends A<"x">"#,
      false,
    ),
    (
      r#"interface A<T>{f():Pick<T & {a:1}, "a">}"#,
      "A<number> extends A<1>",
      false,
    ),
    (
      r#"interface A<T>{f():(T & {a:1})["a"]}"#,
      "A<number> extends A<{a:number}>",
      false,
    ),
    (
      "type A<T>={f():Extract<[{[K in keyof T]:T[K]|undefined}[keyof T]], [string]>}",
      "A<unknown> extends A<never>",
      false,
    ),
    (
      "interface A<T>{x:Extract<[{[K in keyof T]:T[K]|undefined}[keyof T]], [number]>[0]}",
      "A<2> extends A<{a:2}>",
      false,
    ),
    (
      "type A<T>={f(v:{p:Extract<[{[K in keyof T]:1}[keyof T]], [T[keyof T]]>[0]}):void}",
      "A<{a:number}> extends A<2>",
      false,
    ),
    (
      r#"interface A<T>{f:(v:(T & {a:1})["a"])=>void}"#,
      "A<1|2> extends A<number[]>",
      false,
    ),
    (
      r#"type A<T>={f():[{p:(Readonly<T & {a:1}>)["a"]}]}"#,
      "A<number> extends A<1>",
      false,
    ),
    (
      r#"interface A<T>{f:(v:(T & {a:1})["a"])=>void}"#,
      "A<string> extends A<unknown>",
      false,
    ),
    (
      r#"interface A<T>{f():(Readonly<T & {a:1}>)["a"]}"#,
      "A<string> extends A<1>",
      false,
    ),
  ] {
    assert_condition(declarations, condition, expected);
  }
}

/// TypeScript reads `Partial<T>` and other mapped types backwards. Only the outer one changes which members are optional.
#[test]
fn test_alias_keys_of_reversed_mappings() {
  for (declarations, expected) in [
    (
      "declare function f<const T>(x:Partial<Pick<T,keyof T>>):T; const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare function f<const T>(x:Readonly<Partial<T>>):T; const r=f({a:undefined})",
      "{ a: undefined; }",
    ),
    (
      "declare function f<const T>(x:Pick<T,keyof T>):T; const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      r#"declare const f: (<const T>(x:unknown)=>T) | (<T>(x:Pick<T,keyof T>)=>T); const r=f([()=>"a"])"#,
      "readonly [() => string]",
    ),
    (
      "declare const f: (<const T>(x:Pick<T,keyof T>)=>T) | (<T>(x:Pick<T,keyof T>)=>T); const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare function f<T>(x:Readonly<Partial<T>>):T; const r=f([1] as [1?])",
      "[(1 | undefined)?]",
    ),
    (
      r#"declare const f: (<const T>(x:Pick<T,keyof T>)=>T) | (<T>(x:unknown)=>T); const r=f([()=>"a"])"#,
      "readonly [() => string]",
    ),
    (
      "declare const f: (<const T>(x:unknown)=>T) | (<T>(x:Pick<T,keyof T>)=>T); const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare function f<const T>(x:Partial<T>):T; const r=f({a:undefined})",
      "{ readonly a: undefined; }",
    ),
    (
      "declare const f: (<const T>(x:unknown)=>T) | (<T>(x:Pick<T,keyof T>)=>T); const r=f([()=>1,()=>2])",
      "readonly [() => number, () => number]",
    ),
    (
      "declare function f<T>(x:Partial<Readonly<T>>):T; const r=f({a:undefined})",
      "{ a: undefined; }",
    ),
    (
      "declare function f<const T>(x:Partial<Readonly<T>>):T; const r=f({a:undefined})",
      "{ readonly a: undefined; }",
    ),
    (
      "declare const f: (<const T>(x:Pick<T,keyof T>)=>T) | (<T>(x:unknown)=>T); const r=f([()=>1,()=>2])",
      "readonly [() => number, () => number]",
    ),
    (
      "declare function f<T>(x:Partial<T>):T; const r=f({a:undefined})",
      "{ a: undefined; }",
    ),
    (
      "declare function f<const T>(x:Partial<Required<T>>):T; const r=f({a:undefined})",
      "{ readonly a: undefined; }",
    ),
    (
      "declare function f<T>(x:Partial<Pick<T,keyof T>>):T; const r=f({a:undefined})",
      "{ a: undefined; }",
    ),
    (
      "declare function f<const T>(x:Partial<Pick<T,keyof T>>):T; const r=f({a:undefined})",
      "{ readonly a: undefined; }",
    ),
    (
      "declare function f<const T>(x:Required<Pick<T,keyof T>>):T; const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare const f: (<const T>(x:Pick<T,keyof T>)=>T) | (<T>(x:unknown)=>T); const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare const f: (<const T>(x:Pick<T,keyof T>)=>T) | (<T>(x:Pick<T,keyof T>)=>T); const r=f([()=>1,()=>2])",
      "readonly [() => number, () => number]",
    ),
    (
      "declare function f<const T>(x:Readonly<Pick<T,keyof T>>):T; const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare function f<T>(x:Readonly<Partial<T>>):T; const r=f({a:undefined})",
      "{ a: undefined; }",
    ),
    (
      "declare function f<const T>(x:Readonly<Partial<T>>):T; const r=f([1] as [1?])",
      "[(1 | undefined)?]",
    ),
    (
      "declare function f<T>(x:{readonly [K in keyof T]?:T[K]}):T; const r=f({a:undefined})",
      "{ a: undefined; }",
    ),
    (
      "declare function f<T>(x:Partial<Required<T>>):T; const r=f({a:undefined})",
      "{ a: undefined; }",
    ),
    (
      r#"declare const f: (<const T>(x:Pick<T,keyof T>)=>T) | (<T>(x:Pick<T,keyof T>)=>T); const r=f([()=>"a"])"#,
      "readonly [() => string]",
    ),
    (
      "declare function f<T>(x:{[K in keyof T]?:T[K]|null}):T; const r=f([1,undefined])",
      "[number, undefined]",
    ),
    (
      "declare function f<const T>(x:Readonly<Partial<T>>):T; const r=f([1,undefined])",
      "readonly [1, undefined]",
    ),
    (
      "declare function f<T>(x:Partial<T>):T; const r=f([undefined])",
      "[undefined]",
    ),
    (
      "declare function f<T>(x:Partial<Required<T>>):T; const r=f([undefined])",
      "[undefined]",
    ),
    (
      "declare function f<T>(x:{[K in keyof T]?:T[K]}):T; const r=f({a:1,b:undefined})",
      "{ a: number; b: undefined; }",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(x:Readonly<Partial<T>>):T; const r=f([...([] as [1?])])",
      "readonly [(1 | undefined)?]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:Partial<T>):T; const r=f([1,undefined])",
      "[number, undefined]",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(x:Readonly<Partial<T>>):T; const r=f([undefined])",
      "readonly [undefined]",
    ),
    (
      "declare function f<T>(x:Partial<Required<T>>):T; const r=f({} as {a?:undefined})",
      "{ a: undefined; }",
    ),
    (
      r#"declare function f<T>(x:Pick<Partial<T>,keyof T>):T; const r=f([1,"a"])"#,
      "(string | number)[]",
    ),
    (
      "declare function f<const T>(x:Readonly<Partial<T>>):T; const r=f([] as readonly [1?])",
      "readonly [(1 | undefined)?]",
    ),
    (
      "declare function f<const T,K extends keyof T>(x:Partial<Pick<T,K>>):T; const r=f({a:1,b:undefined})",
      "{ a: number; b: undefined; }",
    ),
    (
      "declare function f<const T>(x:Pick<Partial<T>,keyof T>):T; const r=f({a:undefined})",
      "{ readonly a: undefined; }",
    ),
    (
      "declare function f<T>(x:Pick<Partial<T>,keyof T>):T; const r=f(null! as (1|undefined)[])",
      "1[]",
    ),
    (
      "declare function f<T>(x:{[K in keyof T]?:T[K]|null}):T; const r=f({a:1,b:undefined})",
      "{ a: number; b: undefined; }",
    ),
    (
      "declare function f<T>(x:Pick<Partial<T>,keyof T>):T; const r=f({a:()=>1})",
      "{ a: () => 1; }",
    ),
    (
      "declare function f<T extends unknown[]>(x:Readonly<Partial<T>>):T; const r=f([1,undefined])",
      "[number, undefined]",
    ),
    (
      r#"declare function f<const T>(x:Pick<Partial<T>,keyof T>):T; const r=f({a(){return "x"}})"#,
      r#"{ readonly a: () => "x"; }"#,
    ),
    (
      "declare function f<T>(x:Partial<Readonly<T>>):T; const r=f([undefined])",
      "[undefined]",
    ),
    (
      "declare function f<const T>(x:Pick<Partial<T>,keyof T>):T; const r=f([1] as [1|undefined])",
      "[1]",
    ),
    (
      "declare function f<T>(x:Partial<Pick<T,keyof T>>):T; const r=f({} as {a?:undefined})",
      "{ a: undefined; }",
    ),
    (
      "declare function f<const T>(x:Pick<Partial<T>,keyof T>):T; const r=f([1] as [1?])",
      "[(1 | undefined)?]",
    ),
    (
      r#"declare function f<T,K extends keyof T>(x:Partial<Pick<T,K>>):T; const r=f({a(){return "x"}})"#,
      r#"{ a: () => "x"; }"#,
    ),
    (
      "declare function f<const T extends object>(x:Pick<T,keyof T>):T; const r=f({a:1,b:undefined})",
      "{ readonly a: 1; readonly b: undefined; }",
    ),
    (
      "declare function f<T>(x:{[K in keyof T]?:T[K]|null}):T; const r=f([{a:1}])",
      "[{ a: number; }]",
    ),
    (
      "declare function f<T extends unknown[]>(x:Readonly<Pick<Readonly<T>,keyof T>>):T; const r=f([[1]])",
      "[number[]]",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(x:Partial<Pick<Readonly<T>,keyof T>>):T; const r=f([[()=>1],1])",
      "readonly [readonly [() => number], 1]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:Partial<Pick<Readonly<T>,keyof T>>):T; const r=f([[1]])",
      "[number[]]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:Pick<Partial<T>,keyof T>):T; const r=f([[1]])",
      "unknown[]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:Readonly<Pick<Readonly<T>,keyof T>>):T; const r=f([[1]])",
      "[number[]]",
    ),
    (
      "declare function f<const T>(x:Pick<Pick<T,keyof T>,keyof T>):T; const r=f([[()=>1],1])",
      "readonly [readonly [() => number], 1]",
    ),
    (
      "declare function f<T>(x:Readonly<Pick<Readonly<T>,keyof T>>):T; const r=f([()=>1])",
      "[() => number]",
    ),
    (
      r#"declare function f<T extends readonly unknown[]>(x:Partial<Pick<Readonly<T>,keyof T>>):T; const r=f([1,()=>"a"])"#,
      "[number, () => string]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:Pick<Partial<T>,keyof T>):T; const r=f([[1]])",
      "number[][]",
    ),
    (
      r#"declare function f<const T extends unknown[]>(x:Partial<Pick<T,keyof T>>):T; const r=f([1,()=>"a"])"#,
      "unknown[]",
    ),
    (
      "declare function f<T extends unknown[]>(x:Pick<Readonly<T>,keyof T>):T; const r=f([{a:()=>1}])",
      "{ a: () => number; }[]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:Partial<Pick<T,keyof T>>):T; const r=f([[()=>1],1])",
      "unknown[]",
    ),
    (
      "declare function f<T>(x:Pick<Pick<T,keyof T>,keyof T>):T; const r=f([[()=>1],1])",
      "(number | (() => 1)[])[]",
    ),
    (
      "declare function f<T extends object>(x:Pick<Required<T>,keyof T>):T; const r=f([[()=>1],1])",
      "(number | (() => 1)[])[]",
    ),
    (
      r#"declare function f<T>(x:Partial<Pick<Readonly<T>,keyof T>>):T; const r=f([1,()=>"a"])"#,
      "[number, () => string]",
    ),
    (
      r#"declare function f<const T extends object>(x:Pick<Readonly<T>,keyof T>):T; const r=f([1,"a"])"#,
      r#"readonly [1, "a"]"#,
    ),
    (
      "declare function f<const T extends readonly unknown[]>(x:Pick<Readonly<T>,keyof T>):T; const r=f([[1]])",
      "readonly [readonly [1]]",
    ),
    (
      r#"declare function f<const T extends readonly unknown[]>(x:Pick<Partial<T>,keyof T>):T; const r=f([1,"a"])"#,
      r#"readonly [1, "a"]"#,
    ),
    (
      r#"declare function f<const T extends object>(x:Partial<Pick<T,keyof T>>):T; const r=f([1,()=>"a"])"#,
      "readonly [1, () => string]",
    ),
    (
      "declare function f<const T>(x:Readonly<Pick<Readonly<T>,keyof T>>):T; const r=f({a:[()=>1]})",
      "{ a: readonly [() => 1]; }",
    ),
    (
      "declare function f<const T extends unknown[]>(x:Readonly<Pick<Readonly<T>,keyof T>>):T; const r=f([[()=>1],1])",
      "[readonly [() => number], 1]",
    ),
    (
      r#"declare function f<const T extends unknown[]>(x:Pick<Readonly<T>,keyof T>):T; const r=f([1,()=>"a"])"#,
      "[1, () => string]",
    ),
    (
      r#"declare function f<const T extends readonly unknown[]>(x:Pick<Required<T>,keyof T>):T; const r=f([1,"a"])"#,
      r#"readonly [1, "a"]"#,
    ),
    (
      "declare function f<const T extends readonly unknown[]>(x:Required<Readonly<T>>):T; const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare function f<const T>(x:Required<Readonly<T>>):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:Pick<T,keyof T>):T; const r=f({a:1,b:[1]})",
      "{ readonly a: 1; readonly b: readonly [1]; }",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A callback in one of several lists of parameters has all possible places, whatever is at the end of these lists.
#[test]
fn test_alias_keys_of_callbacks_in_unions_of_lists() {
  for (declarations, expected) in [
    (
      "declare function f(...x:[...number[],(x:1)=>1]|[...number[],(x:number)=>1]):1; declare function f(...x:unknown[]):2; const r=f(1,()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[...number[],()=>number,1]|[...number[],(x:1)=>1]):1; declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[...number[],()=>1,1]|[...number[],(x:number)=>1]):1; declare function f(...x:unknown[]):2; const r=f(()=>1,1)",
      "2",
    ),
    (
      "declare function f(...x:[(x:1)=>1]|[...number[],()=>1,1]):1; declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[(x:1)=>1]|[()=>1,...number[]]):1; declare function f(...x:unknown[]):2; const r=f(()=>1,2)",
      "2",
    ),
    (
      r#"declare function f(...x:[...number[],(x:1)=>1]|[...string[],(x:"a")=>string]):1; declare function f(...x:unknown[]):2; const r=f(()=>1)"#,
      "2",
    ),
    (
      "declare function f(...x:[()=>1,...number[]]|[...number[],()=>number]):1; declare function f(...x:unknown[]):2; const r=f(()=>1,2)",
      "2",
    ),
    (
      "declare function f(...x:[...number[],()=>1,1]|[...number[],(x:1)=>1]):1; declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare const xs:number[]; declare function f(...x:[()=>1]|[...number[],(x:1)=>1]):1; declare function f(...x:unknown[]):2; const r=f(...xs,()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[(x:1)=>1,...number[],2]|[...number[],()=>1,1]):1; declare function f(...x:unknown[]):2; const r=f(()=>1,2)",
      "2",
    ),
    (
      "declare function f(...x:[(x:1)=>1]|[()=>number,1]):1; declare function f(...x:unknown[]):2; const r=f(x=>1)",
      "1",
    ),
    (
      "declare function f(...x:[(x:1)=>1]|[...number[],()=>1,1]):1; declare function f(...x:unknown[]):2; const r=f(1,()=>1,1)",
      "2",
    ),
    (
      "declare function f(...x:[...number[],()=>1,1]|[...number[],()=>number]):1; declare function f(...x:unknown[]):2; const r=f(1,()=>1,1)",
      "2",
    ),
    (
      "declare function f(...x:[...number[],()=>number,1]|[...number[],(x:number)=>1]):1; declare function f(...x:unknown[]):2; const r=f(1,()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[...number[],(x:1)=>1]|[...number[],()=>number]):1; declare function f(...x:unknown[]):2; const r=f(1,x=>1)",
      "1",
    ),
    (
      "declare function f(...x:[(x:1)=>1,...number[],2]|[()=>1,...number[]]):1; declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[(x:1)=>1,...number[],2]|[()=>1,...number[]]):1; declare function f(...x:unknown[]):2; const r=f(()=>1,2)",
      "2",
    ),
    (
      "declare function f(...x:[...number[],()=>number,2]|[...number[],(x:1)=>1]):1; declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[...number[],()=>1]|[...number[],()=>number,1]):1; declare function f(...x:unknown[]):2; const r=f(1,()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[...number[],()=>1,2]|[...number[],()=>number]):1; declare function f(...x:unknown[]):2; const r=f(()=>1,2)",
      "2",
    ),
    (
      "declare function f(...x:[...number[],()=>number,2]|[...number[],(x:number)=>1]):1; declare function f(...x:unknown[]):2; const r=f(1,()=>1)",
      "2",
    ),
    (
      "declare const xs:number[]; declare function f(...x:[...number[],(x:1)=>1]|[...number[],()=>1,1]):1; declare function f(...x:unknown[]):2; const r=f(...xs,()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[...number[],(x:number)=>1]|[...number[],()=>number]):1; declare function f(...x:unknown[]):2; const r=f(1,x=>1)",
      "1",
    ),
    (
      "declare function f(...x:[...number[],()=>1,1]|[...number[],(x:number)=>1]):1; declare function f(...x:unknown[]):2; const r=f(1,()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[...number[],()=>number]|[()=>1,...number[]]):1; declare function f(...x:unknown[]):2; const r=f(()=>1,2)",
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[()=>string,2]|[...number[],(x:1)=>1]):1;declare function f(...x:any[]):2; const r=f(x=>1)",
      "1",
    ),
    (
      "declare const xs:number[];declare function f(...x:[...number[],(x:number,y:1)=>1]|[(x:1)=>1,number,...string[]]):1;declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[(x:number)=>1,...number[]]|[()=>1,(x:1)=>1,...number[]]):1;declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[...(()=>1)[],(x:1)=>1]|[(x:number,y:1)=>1]):1;declare function f(...x:any[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[()=>number,(x:number,y:1)=>1,...(()=>1)[]]|[(x:1)=>1]):1;declare function f(...x:any[]):2; const r=f(x=>1)",
      "1",
    ),
    (
      "declare const xs:number[];declare function f(...x:[(x:1)=>1]|[()=>string,()=>1]):1;declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[{a:()=>1},...((x:1)=>1)[]]|[()=>number]):1;declare function f(...x:any[]):2; const r=f({a:()=>1},()=>1)",
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[(x:1)=>number,()=>1]|[...((x:1)=>1)[],(x:number)=>1,()=>string]):1;declare function f(...x:any[]):2; const r=f(()=>1,()=>1)",
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[()=>string,...number[],(x:1)=>1]|[(x:number,y:1)=>1]):1;declare function f(...x:any[]):2; const r=f(x=>1)",
      "1",
    ),
    (
      "declare const xs:number[];declare function f(...x:[()=>string,1]|[(x:number,y:1)=>1,...(()=>1)[]]|[(x:1)=>1,...(()=>1)[],number]):1;declare function f(...x:unknown[]):2; const r=f((x:number)=>1,1)",
      "2",
    ),
    (
      r#"declare const xs:number[];declare function f(...x:[...(()=>1)[],2]|[(x:"a")=>string,(x:number,y:1)=>1]):1;declare function f(...x:unknown[]):2; const r=f(x=>x,x=>1)"#,
      "1",
    ),
    (
      "declare const xs:number[];declare function f(...x:[(x:number,y:1)=>1,...string[]]|[...string[],()=>1,(x:number)=>1]):1;declare function f(...x:unknown[]):2; const r=f((x:number)=>1)",
      "2",
    ),
    (
      r#"declare const xs:number[];declare function f(...x:[1]|[(x:1)=>1,...(()=>1)[],(x:number,y:1)=>1]|[()=>string,"a"]):1;declare function f(...x:unknown[]):2; const r=f(()=>1,(x:number)=>1)"#,
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[...(()=>1)[],(x:1)=>1]|[(x:number)=>1,(x:1)=>number]):1;declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      r#"declare const xs:number[];declare function f(...x:[(x:"a")=>string,(x:number,y:1)=>1]|[...number[],()=>1]):1;declare function f(...x:unknown[]):2; const r=f(()=>1)"#,
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[()=>1,(x:1)=>1]|[(x:number,y:1)=>1,...((x:1)=>1)[]]):1;declare function f(...x:any[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[1]|[...((x:1)=>1)[],(x:1)=>number]):1;declare function f(...x:unknown[]):2; const r=f(x=>1,()=>1)",
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[(x:1)=>1,...((x:1)=>1)[]]|[(x:number,y:1)=>1,...string[]]):1;declare function f(...x:any[]):2; const r=f(()=>1,()=>1)",
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[(x:1)=>1]|[(x:number,y:1)=>1,...number[],(x:number)=>1]):1;declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[(x:1)=>1,(x:number,y:1)=>1,...string[],number]|[(x:number)=>1,...(()=>1)[]]):1;declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[()=>string,...string[]]|[(x:1)=>1,...string[],(x:number,y:1)=>1]):1;declare function f(...x:unknown[]):2; const r=f(x=>x,()=>1)",
      "1",
    ),
    (
      r#"declare const xs:number[];declare function f(...x:[(x:number)=>1]|[...(()=>1)[],(x:"a")=>string]):1;declare function f(...x:any[]):2; const r=f(()=>1)"#,
      "2",
    ),
    (
      "declare const xs:number[];declare function f(...x:[(x:number)=>1,(x:number,y:1)=>1]|[string,(x:number)=>1,()=>1]):1;declare function f(...x:unknown[]):2; const r=f(()=>1,()=>1)",
      "2",
    ),
    (
      r#"declare const xs:number[];declare function f(...x:[(x:number)=>1]|[...number[],number,(x:"a")=>string]|[()=>string,...number[],(x:number,y:1)=>1,{a:()=>1}]):1;declare function f(...x:any[]):2; const r=f((x:number)=>1)"#,
      "2",
    ),
    (
      r#"declare const xs:number[];declare function f(...x:[(x:"a")=>string,...number[]]|[()=>number,...number[]]|[(x:1)=>number,(x:number,y:1)=>1,...string[],"a"]):1;declare function f(...x:unknown[]):2; const r=f(1,(x:number)=>1)"#,
      "2",
    ),
    (
      "declare const xs:number[];declare function f(q:number,...x:[()=>number,(x:1)=>number]|[{a:()=>1},number,string,...((x:1)=>1)[]]):1;declare function f(...x:unknown[]):2; const r=f((x:number)=>1,2)",
      "2",
    ),
    (
      r#"declare const xs:number[];declare function f(...x:[2,...number[],string]|["a"]):1;declare function f(...x:unknown[]):2; const r=f(()=>1,2,{a:()=>1})"#,
      "2",
    ),
    (
      "declare function f(x:(()=>1)|((x:1)=>1)|number):1; declare function f(x:unknown):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[()=>1]|[(x:1)=>1]):1; declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[()=>1]|[...number[],(x:1)=>1]):1; declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare function f(x:(()=>1)|((x:1)=>1)):1; declare function f(x:unknown):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[...string[],()=>1]|[...number[],(x:1)=>1]):1; declare function f(...x:unknown[]):2; const r=f(()=>1)",
      "2",
    ),
    (
      "declare function f(...x:[(x:1)=>1]|[2,3]):1; declare function f(...x:unknown[]):2; const r=f(x=>1)",
      "1",
    ),
    (
      "declare function f(x:((x:1)=>1)|(()=>number),y:1):1; declare function f(...x:unknown[]):2; const r=f(x=>1,1)",
      "1",
    ),
    (
      "declare function f(x:((x:1)=>1)|(()=>number)):1; declare function f(x:unknown):2; const r=f(x=>1)",
      "1",
    ),
    (
      "declare function f(...x:[(x:1)=>1]|[()=>number]):1; declare function f(...x:unknown[]):2; const r=f(x=>1)",
      "1",
    ),
    (
      "declare function f(...x:[(x:1)=>1]|[()=>number]):1; const r=f(x=>1)",
      "1",
    ),
    (
      "declare function f(...x:[(x:1)=>1]|[()=>number]):1; declare function f(...x:unknown[]):2; const r=f(x=>x)",
      "1",
    ),
    (
      "declare function f(...x:[()=>number]|[(x:1)=>1]):1; declare function f(...x:unknown[]):2; const r=f(x=>1)",
      "1",
    ),
    (
      "declare function f(...x:[(x:1)=>1]|[()=>number]):1; declare function f(...x:unknown[]):2; const r=f((x:1)=>1)",
      "1",
    ),
    (
      "declare function f(...x:[(x:1)=>1]|[()=>number]):1; declare function f(x:unknown):2; const r=f(x=>1)",
      "1",
    ),
    (
      "declare function f(...x:[(x:1)=>number]|[()=>number]):1; declare function f(...x:unknown[]):2; const r=f(x=>1)",
      "1",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// For a union of overloads, the elements of a rest parameter do not count as required ones.
#[test]
fn test_alias_keys_of_required_parameters_of_unions() {
  for (declarations, expected) in [
    (
      r#"declare const f:{(p:any,...r:[number,number]):"r";(p:any):2}|(<T>(...r:[T,T])=>"g"); const r=f(true)"#,
      r#""r" | "g""#,
    ),
    (
      r#"declare const f:{(p0:any,...r:[number,number]):"r";(p0:any):2}|(<T>(...r:[T,T])=>"g"); const r=f(true)"#,
      r#""r" | "g""#,
    ),
    (
      r#"declare const f:(<T>(...r:[T,T,T])=>"g")|{(...r:[number,any?]):"a";(p0:undefined,...r:[]):"b";<T>(...r:string[]):"c"}; const r=f()"#,
      r#""a" | "g""#,
    ),
    (
      r#"declare const f:(<T>(p0:T)=>"g")|{(p0:number,...r:[unknown,1]):"a";<T>(p0:T,p1?:number):"b"}; const r=f(1,"s")"#,
      r#""a" | "g""#,
    ),
    (
      r#"declare const f:(<T>(...r:[T,undefined,T])=>"g")|{<T>(p0:T,...r:string[]):"a";(p0:any):"b"}; const r=f(1,undefined)"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:((p0:1)=>"g")|{(p0:boolean,p1:number):"a";(...r:[any,any,undefined]):"b";(...r:[void]):"c"}; const r=f(1)"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:{(p0:1,...r:[undefined,string,void]):"a";(p0:1,p1:unknown,...r:[1]):"b"}|(<T>(...r:any[])=>"g"); const r=f(true)"#,
      r#""a" | "g""#,
    ),
    (
      r#"declare const f:{(p0:1,p1:string,...r:[boolean]):"a";(...r:[boolean,any]):"b"}|(<T>(...r:[T])=>"g"); const r=f()"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:{(p0?:number):"a";<T>(p0:T):"b";(p0:1,p1:void,...r:[boolean,any]):"c"}|(<T>()=>"g"); const r=f(null! as any,null! as any)"#,
      r#""g" | "c""#,
    ),
    (
      r#"declare const f:(<T>()=>"g")|{(p0:string,p1:number,...r:[unknown,undefined]):"a";(p0:any,p1:number,...r:[boolean]):"b";(p0:number,...r:[unknown,string,any]):"c"}; const r=f(1,{})"#,
      r#""g" | "c""#,
    ),
    (
      r#"declare const f:((p0:string,p1?:any)=>"g")|{(...r:[any,void,unknown]):"a";(...r:[boolean,string]):"b"}; const r=f(undefined,true)"#,
      r#""g" | "a""#,
    ),
    (
      r#"declare const f:(<T>(p0:T,...r:[T,any,boolean])=>"g")|{(p0:1,p1:undefined,...r:[1]):"a";(p0:string,...r:[string,undefined]):"b"}; const r=f(null! as any,"s")"#,
      r#""a" | "g""#,
    ),
    (
      r#"declare const f:{(p0:1,p1:number):"a";(p0:any,...r:[1,undefined?]):"b"}|(<T>(p0:1,p1?:void)=>"g"); const r=f("s")"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:((p0:number,p1:void,...r:number[])=>"g")|{<T>(...r:[T,string]):"a";(p0:void,...r:[unknown]):"b";<T>():"c"}; const r=f(null! as any,null! as any)"#,
      r#""g" | "c""#,
    ),
    (
      r#"declare const f:{(p0:undefined,p1:void,...r:[]):"a";(...r:[any]):"b"}|(<T>(p0:T,p1?:T)=>"g"); const r=f(null! as any)"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:(<T>(p0:1)=>"g")|{(...r:[unknown,string]):"a";(p0:1,...r:any[]):"b";(p0:string,p1:string,...r:[void]):"c"}; const r=f(null! as any)"#,
      r#""a" | "g""#,
    ),
    (
      r#"declare const f:((p0:unknown,...r:[1,undefined?])=>"g")|{(p0:boolean,...r:[1,1,any]):"a";(...r:[1,void]):"b";<T>(p0:undefined,...r:[]):"c"}; const r=f(true)"#,
      r#""a" | "g""#,
    ),
    (
      r#"declare const f:(<T>()=>"g")|{(...r:[string,boolean]):"a";(p0:boolean):"b"}; const r=f()"#,
      r#""g" | "a""#,
    ),
    (
      r#"declare const f:(<T>(...r:[T,number])=>"g")|{<T>(p0:unknown,p1:T):"a";(p0:undefined,p1:any,...r:[boolean]):"b";(...r:[boolean,number]):"c"}; const r=f(null! as any)"#,
      r#""g" | "c""#,
    ),
    (
      r#"declare const f:{(...r:[void,unknown,any?]):"a";(p0:any,p1:string):"b";(p0:boolean,p1:unknown,...r:[string]):"c"}|(<T>()=>"g"); const r=f(true,1)"#,
      r#""g" | "c""#,
    ),
    (
      r#"declare const f:{():"a";():"b";(p0:any,p1:unknown,...r:[number,number]):"c"}|(<T>(p0:T,p1:1)=>"g"); const r=f(true,1,null! as any)"#,
      r#""g" | "c""#,
    ),
    (
      r#"declare const f:(<T>(p0:T,p1?:T)=>"g")|{(...r:[undefined,number,any]):"a";(...r:string[]):"b";(...r:[undefined]):"c"}; const r=f(undefined)"#,
      r#""a" | "g""#,
    ),
    (
      r#"declare const f:{(p0:undefined,...r:[]):"a";(p0:number,p1:unknown,...r:[1]):"b";():"c"}|(<T>(p0:T,...r:[void])=>"g"); const r=f(1,undefined)"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:{(p0:void,p1:boolean):"a";(...r:[unknown,unknown,void]):"b"}|(<T>(p0?:string)=>"g"); const r=f()"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:{(p0:unknown,...r:[1]):"a";(p0:number):"b";<T>(p0?:unknown):"c"}|(<T>(p0:T)=>"g"); const r=f(undefined)"#,
      r#""g" | "a""#,
    ),
    (
      r#"declare const f:(<T>(p0:T,p1?:1)=>"g")|{(p0:void,p1:any):"a";(p0:any,...r:[undefined,void,number]):"b"}; const r=f(undefined)"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:{(p0:unknown,...r:[boolean]):"a";<T>(...r:any[]):"b"}|(<T>()=>"g"); const r=f(null! as any)"#,
      r#""a" | "g""#,
    ),
    (
      r#"declare const f:((p0:any,...r:[string,boolean,1])=>"g")|{(...r:string[]):"a";<T>(p0:boolean,p1:T):"b";(p0:boolean,p1:void):"c"}; const r=f(undefined,null! as any)"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:(<T>(p0:T,p1:string,...r:[void,number,number?])=>"g")|((...r:[])=>"a"); const r=f("s","s",undefined)"#,
      r#""a" | "g""#,
    ),
    (
      r#"declare const f:(<T>()=>"g")|{(p0:unknown,p1?:undefined):"a";():"b";<T>(p0:unknown,p1:number):"c"}; const r=f()"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:(<T>()=>"g")|{():"a";(p0:void,p1?:boolean):"b"}; const r=f(null! as any)"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:{(p0:undefined,p1?:unknown):"a";(p0:boolean,p1?:string):"b";():"c"}|(<T>(p0:void,p1?:undefined)=>"g"); const r=f()"#,
      r#""c" | "g""#,
    ),
    (
      r#"declare const f:{(p0:1,p1:undefined,...r:string[]):"a";(p0:void,...r:[unknown,number]):"b"}|(<T>(...r:[])=>"g"); const r=f()"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:(<T>()=>"g")|{(...r:[1,string]):"a";(...r:[boolean,boolean,number]):"b"}; const r=f(true)"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:(<T>(...r:[T,boolean])=>"g")|{(p0:unknown):"a";(...r:[boolean,undefined]):"b"}; const r=f()"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:{(p0:void,p1:void,...r:[undefined]):"a";(p0:void,p1:1,...r:[any,void]):"b"}|(<T>(...r:[T,T])=>"g"); const r=f(null! as any,"s")"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:(<T>(p0:boolean,p1:T,...r:[T,T])=>"g")|{(p0:boolean,p1:unknown,...r:[1,1?]):"a";(p0:undefined,...r:[any,string,any]):"b"}; const r=f(true,1)"#,
      r#""a" | "g""#,
    ),
    (
      r#"declare const f:(<T>(p0:unknown)=>"g")|{(p0:string,p1:undefined):"a";(p0:unknown,...r:[1,boolean?]):"b"}; const r=f("s")"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:{<T>(p0:boolean,p1:T,...r:[T,T]):"a";(p0:unknown,p1:number,...r:[string,undefined]):"b"}|(<T>()=>"g"); const r=f(1,1,null! as any)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:{(p0:string,p1:unknown,...r:[boolean,unknown,any]):"a";(p0:any,...r:[]):"b";(...r:[]):"c"}|(<T>(p0:any,...r:[T])=>"g"); const r=f(undefined,"s")"#,
      r#""g" | "a""#,
    ),
    (
      r#"declare const f:(<T>(...r:any[])=>"g")|{(p0:void,p1:any,...r:[]):"a";(p0:number,...r:[undefined,boolean]):"b"}; const r=f({})"#,
      r#""g" | "b""#,
    ),
    (
      r#"declare const f:{(p0:any,...r:[unknown,string]):"a";(p0:boolean,...r:number[]):"b";(p0:void,p1:string,...r:number[]):"c"}|(<T>(p0:unknown,p1?:T)=>"g"); const r=f(true)"#,
      r#""g" | "a""#,
    ),
    (
      r#"declare const f:(<T>(p0?:T)=>"a")|(<T>()=>"g"); const r=f()"#,
      r#""a" | "g""#,
    ),
    (
      r#"declare const f:((...r:[number,void])=>"g")|{(p0?:any):"a";(p0:undefined,...r:[any,string,undefined?]):"b"}; const r=f(1)"#,
      r#""a" | "g""#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The functions in a list keep their literal results, unless TypeScript needs these before it knows the type parameters.
#[test]
fn test_alias_keys_of_lists_for_intersections() {
  for (declarations, expected) in [
    (
      r#"declare const f: (<const T>(x:T|(()=>T))=>T) | (<T>(x:T|{})=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f: (<const T>(x:T|(()=>T))=>T) | (<T>(x:T&{})=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare const f: (<const T>(x:Readonly<T>)=>T) | (<T>(x:T&{})=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      r#"declare const f: (<const T>(x:Readonly<T>)=>T) | (<T>(x:T)=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f: (<const T>(x:(()=>T)|T)=>T) | (<T>(x:T|undefined)=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      r#"declare const f: (<const T>(x:NoInfer<T>)=>T) | (<T>(x:T&{})=>T); const r=f([()=>"a"])"#,
      "readonly [() => string]",
    ),
    (
      r#"declare const f: (<const T>(x:T&{})=>T) | (<T>(x:(()=>T)|T)=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f: (<const T>(x:(()=>number)[])=>T) | (<T>(x:Partial<T>)=>T); const r=f([()=>1])",
      "[() => number]",
    ),
    (
      "declare const f: (<const T>(x:T&{})=>T) | (<T>(x:(()=>T)|T)=>T); const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare const f: (<const T>(x:object)=>T) | (<T>(x:T|{})=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      r#"declare const f: (<const T>(x:T|(()=>T))=>T) | (<T>(x:T)=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      r#"declare const f: (<const T>(x:(()=>T)|T)=>T) | (<T>(x:T)=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f: (<const T>(x:T&{})=>T) | (<T>(x:T|(()=>T))=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare const f: (<const T>(x:NoInfer<T>)=>T) | (<T>(x:T|number)=>T); const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      r#"declare const f: (<const T>(x:T|{})=>T) | (<T>(x:T|(()=>T))=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f: (<const T>(x:NoInfer<T>)=>T) | (<T>(x:T|undefined)=>T); const r=f([()=>1,()=>2])",
      "readonly [() => number, () => number]",
    ),
    (
      "declare const f: (<const T>(x:T)=>T) | (<T>(x:T|(()=>T))=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare const f: (<const T>(x:T)=>T) | (<T>(x:(()=>T)|T)=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare const f: (<const T>(x:T)=>T) | (<T>(x:T|(()=>T))=>T); const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      r#"declare const f: (<const T>(x:T|(()=>T))=>T) | (<T>(x:T&{})=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f: (<const T>(x:T|number)=>T) | (<T>(x:(()=>T)|T)=>T); const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare const f: (<const T>(x:T&{})=>T) | (<T>(x:T|(()=>T))=>T); const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare const f: (<const T>(x:object)=>T) | (<T>(x:T|{})=>T); const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare const f: (<const T>(x:(()=>T)|T)=>T) | (<T>(x:T|number)=>T); const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare const f: (<const T>(x:T|(()=>T))=>T) | (<T>(x:T|{})=>T); const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare const f: (<const T>(x:(()=>T)|T)=>T) | (<T>(x:T&{})=>T); const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare const f: (<const T>(x:T|undefined)=>T) | (<T>(x:T|(()=>T))=>T); const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare const f: (<const T>(x:T|number)=>T) | (<T>(x:(()=>T)|T)=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      r#"declare const f: (<const T>(x:T)=>T) | (<T>(x:Readonly<T>)=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      r#"declare const f: (<const T>(x:T|{})=>T) | (<T>(x:object)=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      r#"declare const f: (<const T>(x:T&{})=>T) | (<T>(x:NoInfer<T>)=>T); const r=f([()=>"a"])"#,
      "readonly [() => string]",
    ),
    (
      r#"declare const f: (<const T>(x:T&{})=>T) | (<T>(x:Readonly<T>)=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f: (<const T>(x:T|(()=>T))=>T) | (<T>(x:T|{})=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare const f: (<const T>(x:(()=>T)|T)=>T) | (<T>(x:T|{})=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare const f: (<const T>(x:Partial<T>)=>T) | (<T>(x:(()=>number)[])=>T); const r=f([()=>1,()=>2])",
      "[() => number, () => number]",
    ),
    (
      "declare const f: (<const T>(x:T|number)=>T) | (<T>(x:NoInfer<T>)=>T); const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      r#"declare const f: (<const T>(x:T|number)=>T) | (<T>(x:(()=>T)|T)=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f: (<const T>(x:T&{})=>T) | (<T>(x:(()=>T)|T)=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare const f: (<const T>(x:T|undefined)=>T) | (<T>(x:NoInfer<T>)=>T); const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      r#"declare const f: (<const T>(x:T|undefined)=>T) | (<T>(x:NoInfer<T>)=>T); const r=f([()=>"a"])"#,
      "readonly [() => string]",
    ),
    (
      r#"declare const f: (<const T>(x:T)=>T) | (<T>(x:(()=>T)|T)=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f: (<const T>(x:T|(()=>T))=>T) | (<T>(x:T|undefined)=>T); const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare const f: (<const T>(x:T|undefined)=>T) | (<T>(x:T|(()=>T))=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare const f: (<const T>(x:(()=>T)|T)=>T) | (<T>(x:T&{})=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare const f: (<const T>(x:(()=>T)|T)=>T) | (<T>(x:T|{})=>T); const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare const f: (<const T>(x:NoInfer<T>)=>T) | (<T>(x:T|undefined)=>T); const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      r#"declare const f: (<const T>(x:Readonly<T>)=>T) | (<T>(x:T&{})=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f: (<const T>(x:(()=>number)[])=>T) | (<T>(x:Readonly<T>)=>T); const r=f([()=>1,()=>2])",
      "[() => number, () => number]",
    ),
    (
      "declare const f: (<const T>(x:Readonly<T>)=>T) | (<T>(x:T)=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare const f: (<const T>(x:(()=>number)[])=>T) | (<T>(x:Readonly<T>)=>T); const r=f([()=>1])",
      "[() => number]",
    ),
    (
      r#"declare const f: (<const T>(x:T|number)=>T) | (<T>(x:T|(()=>T))=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f: (<const T>(x:T|(()=>T))=>T) | (<T>(x:T|undefined)=>T); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      r#"declare const f: (<const T>(x:NoInfer<T>)=>T) | (<T>(x:T|undefined)=>T); const r=f([()=>"a"])"#,
      "readonly [() => string]",
    ),
    (
      "declare const f: (<const T>(x:T)=>T) | (<T>(x:Readonly<T>)=>T); const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare const f: (<const T>(x:Readonly<T>)=>T) | (<T>(x:T)=>T); const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare const f: (<const T>(x:Readonly<T>)=>T) | (<T>(x:(()=>number)[])=>T); const r=f([()=>1])",
      "[() => number]",
    ),
    (
      r#"declare const f: (<const T>(x:object)=>T) | (<T>(x:T|{})=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f: (<const T>(x:NoInfer<T>)=>T) | (<T>(x:T&{})=>T); const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare const f: (<const T>(x:T&{})=>T) | (<T>(x:NoInfer<T>)=>T); const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare const f: (<const T>(x:(()=>number)[])=>T) | (<T>(x:Pick<T,keyof T>)=>T); const r=f([()=>1,()=>2])",
      "[() => number, () => number]",
    ),
    (
      "declare function f<T>(x:Partial<T> & {}):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<const T>(x:NoInfer<T> & (T|number)):T; const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => number; }]",
    ),
    (
      "declare function f<const T>(x:(T & object) | object):T; const r=f([[()=>1]])",
      "readonly [readonly [() => 1]]",
    ),
    (
      "declare function f<const T>(x:NoInfer<T> & (T|undefined)):T; const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => number; }]",
    ),
    (
      "declare function f<T>(x:(T & Partial<T>) | undefined):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<T>(x:readonly T[] & (T|{})):T; const r=f([()=>1])",
      "() => 1",
    ),
    (
      "declare function f<const T>(x:(T & {a:T}) | object):T; const r=f([[()=>1]])",
      "readonly [readonly [() => 1]]",
    ),
    (
      "declare function f<const T>(x:(T & object) | T):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:T & NoInfer<T>):T; const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => number; }]",
    ),
    (
      "declare function f<const T>(x:(T|{}) & object):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:T & Readonly<T>):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:(T & object) | {}):T; const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare function f<const T>(x:T & NoInfer<T> & {}):T; const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare function f<T>(x:readonly T[] & (T|{})):T; const r=f([{a:()=>1}])",
      "{ a: () => 1; }",
    ),
    (
      "declare function f<const T>(x:T & NoInfer<T>):T; const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare function f<const T>(x:(T & (()=>T)) | {}):T; const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare function f<const T>(x:(T & (()=>T)) | {}):T; const r=f([[()=>1]])",
      "readonly [readonly [() => 1]]",
    ),
    (
      "declare function f<const T>(x:T & NoInfer<T> & {}):T; const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => number; }]",
    ),
    (
      "declare function f<const T>(x:T | (T & (()=>T))):T; const r=f([[()=>1]])",
      "readonly [readonly [() => 1]]",
    ),
    (
      "declare function f<const T>(x:Readonly<T> & {}):T; const r=f([[()=>1]])",
      "readonly [readonly [() => 1]]",
    ),
    (
      "declare function f<const T>(x:(T & object) | object):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:T & Readonly<T>):T; const r=f([[()=>1]])",
      "readonly [readonly [() => 1]]",
    ),
    (
      "declare function f<T>(x:Partial<T> & {}):T; const r=f([{a:()=>1}])",
      "[{ a: () => 1; }]",
    ),
    (
      "declare function f<T>(x:Partial<T> & object):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<const T>(x:T & (T|(()=>T))):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:readonly T[] & (T|{})):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => 1; }",
    ),
    (
      "declare function f<const T>(x:readonly T[] & (T|{})):T; const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:NoInfer<T> & (T|number)):T; const r=f([[()=>1]])",
      "readonly [readonly [() => number]]",
    ),
    (
      "declare function f<T>(x:Partial<T> & NoInfer<T>):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<const T>(x:(T & (()=>T)) | {}):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:(T & NoInfer<T>) | {}):T; const r=f([[()=>1]])",
      "readonly [readonly [() => 1]]",
    ),
    (
      "declare function f<const T>(x:(T & NoInfer<T>) | T):T; const r=f(()=>1)",
      "() => 1",
    ),
    (
      "declare function f<const T>(x:T & {a:unknown}):T; const r=f({a:()=>1})",
      "{ readonly a: () => 1; }",
    ),
    (
      "declare function f<const T>(x:T & (T|{})):T; const r=f({a:()=>1})",
      "{ readonly a: () => 1; }",
    ),
    (
      "declare function f<const T,U>(x:T|(T&(()=>T)),y:U):T; const r=f([()=>1],1)",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(...x:(T&NoInfer<T>)[]):T; const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare function f<const T>(...x:(T|(T&object))[]):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(...x:(T&Readonly<T>)[]):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T,U>(x:T|(T&(()=>T)),y:U):[T,U]; const r=f([()=>1],[()=>1])",
      "[readonly [() => 1], (() => 1)[]]",
    ),
    (
      "declare function f<const T>(x:T|(T&(()=>T)),y?:T):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(...x:T[]):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<T extends object|undefined>(x:Partial<T>&object):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<const T extends object>(x:(T|undefined)&object):T; const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<T extends {}>(x:Partial<T>&object):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<T extends object>(x:T&Partial<T>):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<const T extends {}>(x:T&Readonly<T>):T; const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<const T extends object|undefined>(x:T&Readonly<T>):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T extends {}>(x:T&Readonly<T>):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:Partial<T>&object):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<T extends {}>(x:T&Partial<T>):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(x:T & NoInfer<T>):T; const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare function f<const T extends {}>(x:T & NoInfer<T>):T; const r=f([()=>1,()=>2])",
      "readonly [() => number, () => number]",
    ),
    (
      "declare function f<T extends object>(x:Partial<T>&object):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:(T|undefined)&object):T; const r=f([()=>1,()=>2])",
      "(() => number)[]",
    ),
    (
      "declare function f<T extends object|undefined>(x:T&{}):T; const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      "declare function f<const T>(x:(readonly unknown[]) | (T|undefined) & (T|(()=>T))):T; const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare function f<const T>(x:(Readonly<T>) & (T|undefined)):T; const r=f([1,()=>1])",
      "readonly [1, () => 1]",
    ),
    (
      "declare const f:(<T>(x:Pick<T,keyof T>)=>[T])|(<const T>(x:T&{})=>1); const r=f([[()=>1]])",
      "1 | [(() => 1)[][]]",
    ),
    (
      "declare function f<const T>(x:({}) & (Required<T>)):T; const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare const f:(<const T>(x:Pick<T,keyof T>)=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1,()=>2])",
      "[() => number, () => number]",
    ),
    (
      "declare const f:(<T>(x:T)=>T)|(<T>(x:Partial<T>)=>T)|(<T>(x:T&object)=>T); const r=f([async()=>1])",
      "[() => Promise<number>]",
    ),
    (
      "declare const f:(<T>(x:Required<T>)=>T)|(<const T>(x:T|number)=>[T])|(<T>(x:T&object)=>[T]); const r=f([1,()=>1])",
      "[number, () => 1] | [[number, () => 1]]",
    ),
    (
      "declare const f:(<const T>(x:T|(()=>T))=>T)|(<T>(x:T)=>1); const r=f([1,()=>1])",
      "1 | readonly [1, () => 1]",
    ),
    (
      "declare const f:(<T>(x:Partial<T>)=>1)|(<T>(x:object)=>T); const r=f([[()=>1]])",
      "1 | [(() => 1)[]]",
    ),
    (
      "declare const f:(<const T>(x:T)=>T)|(<const T>(x:Readonly<T>)=>{x:T}); const r=f([1,()=>1])",
      "readonly [1, () => 1] | { x: readonly [1, () => 1]; }",
    ),
    (
      "declare function f<const T>(x:(object) & (T) | (T)):T; const r=f([[()=>1]])",
      "readonly [readonly [() => 1]]",
    ),
    (
      "declare const f:(<const T>(x:Pick<T,keyof T>)=>{x:T})|(<const T>(x:{})=>1); const r=f([1,()=>1])",
      "1 | { x: readonly [1, () => number]; }",
    ),
    (
      "declare const f:(<const T>(x:{})=>T)|(<T>(x:T|(()=>T))=>[T])|(<T>(x:T|(()=>T))=>[T]); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2] | [readonly [() => 1, () => 2]]",
    ),
    (
      "declare const f:(<const T>(x:NoInfer<T>)=>1)|(<T>(x:T)=>T); const r=f([()=>1])",
      "1 | readonly [() => number]",
    ),
    (
      "declare const f:(<const T>(x:Required<T>)=>1)|(<const T>(x:T&{})=>[T]); const r=f([{a:()=>1}])",
      "1 | [readonly [{ readonly a: () => 1; }]]",
    ),
    (
      "declare const f:(<T>(x:Partial<T>)=>1)|(<T>(x:{})=>T); const r=f([async()=>1])",
      "1 | [() => Promise<number>]",
    ),
    (
      "declare const f:(<T>(x:Required<T>)=>T)|(<const T>(x:T)=>[T]); const r=f([[()=>1]])",
      "[(() => 1)[]] | [[(() => 1)[]]]",
    ),
    (
      "declare const f:(<T>(x:Required<T>)=>T)|(<T>(x:readonly unknown[])=>T); const r=f([[()=>1]])",
      "(() => 1)[][]",
    ),
    (
      "declare const f:(<T>(x:Required<T>)=>T)|(<const T>(x:T&{})=>T)|(<const T>(x:T&object)=>T); const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare const f:(<const T>(x:T|undefined)=>{x:T})|(<const T>(x:NoInfer<T>)=>[T]); const r=f([()=>1,()=>2])",
      "{ x: readonly [() => number, () => number]; } | [readonly [() => number, () => number]]",
    ),
    (
      "declare function f<const T>(x:(Readonly<T>|undefined) & (T|undefined)):T; const r=f([[()=>1]])",
      "readonly [readonly [() => 1]]",
    ),
    (
      r#"declare function f<const T>(x:(Partial<T>) & (unknown)):T; const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      r#"declare const f:(<const T>(x:Readonly<T>)=>[T])|(<T>(x:T)=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"] | [readonly [() => "a"]]"#,
    ),
    (
      "declare const f:(<T>(x:Partial<T>)=>T)|(<T>(x:T&object)=>T); const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare const f:(<T>(x:object)=>1)|(<const T>(x:T|(()=>T))=>1); const r=f([1])",
      "1",
    ),
    (
      "declare function f<T>(x:(Readonly<T>|undefined) & (object)):T; const r=f([()=>[1]])",
      "[() => number[]]",
    ),
    (
      "declare const f:(<const T>(x:T|{})=>{x:T})|(<const T>(x:T|(()=>T))=>T); const r=f([1])",
      "readonly [1] | { x: readonly [1]; }",
    ),
    (
      r#"declare function f<const T>(x:(T|number) & (Required<T>)):T; const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare function f<const T>(x:(T|undefined) & (Required<T>)):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      r#"declare const f:(<const T>(x:{a:()=>T}|T)=>T)|(<const T>(x:T|{})=>[T]); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"] | [readonly [() => "a"]]"#,
    ),
    (
      "declare const f:(<T>(x:Pick<T,keyof T>)=>1)|(<const T>(x:T)=>{x:T}); const r=f([()=>1])",
      "1 | { x: (() => 1)[]; }",
    ),
    (
      "declare const f:(<T>(x:Pick<T,keyof T>)=>T)|(<const T>(x:readonly unknown[])=>1); const r=f([{a:()=>1}])",
      "1 | { a: () => 1; }[]",
    ),
    (
      "declare const f:(<const T>(x:T|(()=>T))=>{x:T})|(<T>(x:T|(()=>T))=>T); const r=f([1,()=>1])",
      "readonly [1, () => 1] | { x: readonly [1, () => 1]; }",
    ),
    (
      "declare const f:(<T>(x:object)=>T)|(<const T>(x:Partial<T>)=>T); const r=f([1,()=>1])",
      "[number, () => 1]",
    ),
    (
      "declare const f:(<const T>(x:{})=>1)|(<T>(x:Required<T>)=>T); const r=f([()=>1,()=>2])",
      "1 | readonly [() => 1, () => 2]",
    ),
    (
      "declare const f:(<const T>(x:T|{})=>T)|(<T>(x:T|(()=>T))=>{x:T}); const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2] | { x: readonly [() => 1, () => 2]; }",
    ),
    (
      "declare const f:(<const T>(x:T|(()=>T))=>T)|(<const T>(x:T)=>{x:T}); const r=f([1,()=>1])",
      "readonly [1, () => 1] | { x: readonly [1, () => 1]; }",
    ),
    (
      "declare function f<const T>(x:(T&{}) | (T&object)):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:(T&object) | (T)):T; const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare function f<const T>(x:(T|number) | ([T])):T; const r=f([()=>1])",
      "() => 1",
    ),
    (
      "declare function f<const T>(x:([T]) | (T|(()=>T))):T; const r=f(()=>1)",
      "number",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// For TypeScript, `{}` is the same parameter as `Partial<T>`, but only as the first one.
#[test]
fn test_alias_keys_of_empty_objects_in_unions() {
  for (declarations, expected) in [
    (
      "declare const f: (<const T>(x:{})=>T) | (<T>(x:Partial<T>)=>T); const r=f([()=>1,()=>2])",
      "unknown",
    ),
    (
      "declare const f: (<const T>(x:{})=>T) | (<T>(x:Partial<T>)=>T); const r=f({x:1})",
      "unknown",
    ),
    (
      "declare const f: (<const T>(x:{})=>T) | (<T>(x:Partial<T>)=>T); const r=f([1])",
      "unknown",
    ),
    (
      "declare const f: (<const T>(x:{})=>T) | (<T>(x:Partial<T>)=>T); const r=f([()=>[1]])",
      "unknown",
    ),
    (
      "declare const f: (<const T>(x:{})=>T) | (<T>(x:Partial<T>)=>T); const r=f([()=>({x:1})])",
      "unknown",
    ),
    (
      r#"declare const f: (<const T>(x:{})=>T) | (<T>(x:Partial<T>)=>T); const r=f([()=>"a"])"#,
      "unknown",
    ),
    (
      "declare const f: (<const T>(x:{})=>T) | (<T>(x:Partial<T>)=>T); const r=f({x:()=>1})",
      "unknown",
    ),
    (
      "declare const f: (<const T>(x:{})=>T) | (<T>(x:Partial<T>)=>T); const r=f([()=>1])",
      "unknown",
    ),
    (
      "declare const f:(<T>(x:{})=>T)|(<T>(x:Partial<T>&{})=>T); const r=f({x:1})",
      "unknown",
    ),
    (
      "declare const f:(<T>(x:{})=>T)|(<T>(x:Partial<T>)=>T); const r=f({x:1})",
      "unknown",
    ),
    (
      "declare const f:(<T>(x:{})=>T)|(<T>(x:Partial<Record<string,T>>)=>T); const r=f({x:1})",
      "unknown",
    ),
    (
      "declare const f:(<T>(x:{})=>T)|(<T>(x:{[K in keyof T]?:1})=>T); const r=f({x:1})",
      "unknown",
    ),
    (
      "declare const f:(<T>(x:Readonly<T>)=>T)|(<T>(x:{})=>T); const r=f({x:1})",
      "{ x: number; }",
    ),
    (
      "declare const f:(<T>(x:{})=>T)|(<T>(x:Record<string,T>)=>T); const r=f({x:1})",
      "number",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// Several parts of a type can be the same one, so that a type with few declarations has millions of them. Each part only counts
/// once.
#[test]
fn test_alias_keys_of_shared_parts() {
  let count = 24;
  for part in ["[@,@]", "readonly [@,@?]", "[@,...@[]]", "Map<@,@>", "Generator<@,@,@>"] {
    let types = |name: &str, param: &str, leaf: &str| {
      let mut types = format!("type {name}0{param}={leaf};");
      for index in 0..count {
        let part = part.replace('@', &format!("{name}{index}{param}"));
        types.push_str(&format!("type {name}{}{param}={part};", index + 1));
      }
      types
    };
    let declarations = format!(
      "{}{}declare function g<T>(v:B{count}<T>):T; declare function h():A{count}; const r=g(h())",
      types("A", "", "\"x\""),
      types("B", "<T>", "T")
    );
    let js = export(
      &format!("{declarations}; declare const k: typeof r extends 'x' ? 'x' : 'z'; class F {{static [k]() {{}}}}"),
      "x",
    );
    assert!(!js.starts_with("error"), "{part}\n{js}");
    assert!(part.contains('<') || js.contains("module.exports"), "{part}\n{js}");
  }
}

/// A list for a mapped type is a tuple if the mapped type has `keyof T` itself. The other parts of the place tell whether code can change it.
#[test]
fn test_alias_keys_of_lists_for_mapped_types() {
  for (declarations, expected) in [
    (
      "declare function f<T extends unknown[]>(x:T & Readonly<T>):T; const r=f([()=>[1]])",
      "(() => number[])[]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Pick<Readonly<T>,K>):T; const r=f([()=>true])",
      "(() => boolean)[]",
    ),
    (
      "declare function f<T extends unknown[]>(x:T & Readonly<T>):T; const r=f([()=>1,()=>2])",
      "(() => number)[]",
    ),
    (
      "declare function f<T extends readonly any[]>(x:T & Partial<T>):T; const r=f([()=>[1]])",
      "(() => number[])[]",
    ),
    (
      "declare function f<T extends unknown[]>(x:T & Partial<T>):T; const r=f([()=>[1]])",
      "(() => number[])[]",
    ),
    (
      "declare function f<const T extends [unknown,...unknown[]]>(x:T & Readonly<T>):T; const r=f([()=>[1]])",
      "[() => number[]]",
    ),
    (
      "declare function f<T extends readonly any[]>(x:T & Readonly<T>):T; const r=f([{a:()=>1}])",
      "{ a: () => number; }[]",
    ),
    (
      "declare function f<T extends readonly any[]>(x:T & Readonly<T>):T; const r=f([()=>[1]])",
      "(() => number[])[]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Readonly<Pick<T,K>>):T; const r=f([()=>[1]])",
      "[() => number[]]",
    ),
    (
      "declare function f<T extends readonly any[]>(x:T & Partial<T>):T; const r=f([()=>true])",
      "(() => true)[]",
    ),
    (
      r#"declare function f<const T, K extends keyof T>(x:Partial<Pick<T,K>>):T; const r=f([()=>"a"])"#,
      r#"[() => "a"]"#,
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Partial<Pick<T,K>>):T; const r=f([[()=>1]])",
      "[(() => 1)[]]",
    ),
    (
      "declare function f<T extends readonly any[]>(x:T & Partial<T>):T; const r=f([async()=>1])",
      "(() => Promise<number>)[]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Readonly<Pick<T,K>>):T; const r=f([1,()=>1])",
      "[number, () => 1]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:T & Readonly<T>):T; const r=f([[()=>1]])",
      "[readonly [() => number]]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Readonly<Pick<T,K>>):T; const r=f([{a:()=>1}])",
      "[{ a: () => 1; }]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Required<Pick<T,K>>):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<T extends unknown[]>(x:T & Partial<T>):T; const r=f([()=>true])",
      "(() => true)[]",
    ),
    (
      "declare function f<T extends readonly any[]>(x:T & Readonly<T>):T; const r=f([async()=>1])",
      "(() => Promise<number>)[]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:T & Partial<T>):T; const r=f([[()=>1]])",
      "(() => 1)[][]",
    ),
    (
      r#"declare function f<T extends readonly unknown[]>(x:T & Readonly<T>):T; const r=f([()=>"a"])"#,
      "(() => string)[]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Readonly<Pick<T,K>>):T; const r=f([()=>true])",
      "[() => true]",
    ),
    (
      "declare function f<T extends unknown[]>(x:T & Readonly<T>):T; const r=f([()=>true])",
      "(() => boolean)[]",
    ),
    (
      "declare function f<const T extends [unknown,...unknown[]]>(x:T & Readonly<T>):T; const r=f([{a:()=>1}])",
      "[{ readonly a: () => number; }]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Partial<Pick<T,K>>):T; const r=f([1,()=>1])",
      "[number, () => 1]",
    ),
    (
      "declare function f<T extends readonly any[]>(x:T & Readonly<T>):T; const r=f([[()=>1]])",
      "(() => number)[][]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Required<Pick<T,K>>):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:T & Partial<T>):T; const r=f([()=>1,()=>2])",
      "(() => number)[]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Required<Pick<T,K>>):T; const r=f([()=>true])",
      "[() => true]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Readonly<Pick<T,K>>):T; const r=f([[()=>1]])",
      "[(() => 1)[]]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:T & Readonly<T>):T; const r=f([[()=>1]])",
      "(() => number)[][]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:T & Readonly<T>):T; const r=f([1])",
      "number[]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:T & Partial<T>):T; const r=f([()=>true])",
      "(() => true)[]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:T & Partial<T>):T; const r=f([{a:()=>1}])",
      "{ a: () => 1; }[]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:T & Partial<T>):T; const r=f([1])",
      "number[]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:T & Readonly<T>):T; const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Readonly<Pick<T,K>>):T; const r=f([1])",
      "[number]",
    ),
    (
      "declare function f<T, K extends keyof T>(x:Pick<Readonly<T>,K>):T; const r=f([()=>true])",
      "(() => boolean)[]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Partial<Pick<T,K>>):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<T extends unknown[]>(x:T & Partial<T>):T; const r=f([()=>1,()=>2])",
      "(() => number)[]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:T & Readonly<T>):T; const r=f([{a:()=>1}])",
      "[{ readonly a: () => number; }]",
    ),
    (
      "declare function f<T, K extends keyof T>(x:Pick<Readonly<T>,K>):T; const r=f([[()=>1]])",
      "(() => number)[][]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:T & Readonly<T>):T; const r=f([()=>true])",
      "(() => boolean)[]",
    ),
    (
      r#"declare function f<T, K extends keyof T>(x:Pick<Readonly<T>,K>):T; const r=f([()=>"a"])"#,
      "(() => string)[]",
    ),
    (
      r#"declare function f<T extends readonly any[]>(x:T & Readonly<T>):T; const r=f([()=>"a"])"#,
      "(() => string)[]",
    ),
    (
      "declare function f<const T extends [unknown,...unknown[]]>(x:T & Readonly<T>):T; const r=f([()=>true])",
      "[() => boolean]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Partial<Pick<T,K>>):T; const r=f([()=>[1]])",
      "[() => number[]]",
    ),
    (
      "declare function f<const T extends [unknown,...unknown[]]>(x:T & Readonly<T>):T; const r=f([()=>1])",
      "[() => number]",
    ),
    (
      "declare function f<T extends unknown[]>(x:T & Readonly<T>):T; const r=f([[()=>1]])",
      "(() => number)[][]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:T & Readonly<T>):T; const r=f([1])",
      "[1]",
    ),
    (
      "declare function f<T, K extends keyof T>(x:Pick<Readonly<T>,K>):T; const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:T & Partial<T>):T; const r=f([()=>[1]])",
      "(() => number[])[]",
    ),
    (
      "declare function f<T extends unknown[]>(x:T & Readonly<T>):T; const r=f([1])",
      "number[]",
    ),
    (
      "declare function f<T>(x:Partial<Pick<T,keyof T>>):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:T & Readonly<T>):T; const r=f([()=>1,()=>2])",
      "(() => number)[]",
    ),
    (
      "declare function f<T extends unknown[]>(x:T & Readonly<T>):T; const r=f([{a:()=>1}])",
      "{ a: () => number; }[]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:T & Readonly<T>):T; const r=f([()=>1,()=>2])",
      "[() => number, () => number]",
    ),
    (
      "declare function f<T extends unknown[]>(x:T & Readonly<T>):T; const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Partial<Pick<T,K>>):T; const r=f([async()=>1])",
      "[() => Promise<number>]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Required<Pick<T,K>>):T; const r=f([{a:()=>1}])",
      "[{ a: () => 1; }]",
    ),
    (
      "declare function f<T extends unknown[]>(x:T & Readonly<T>):T; const r=f([async()=>1])",
      "(() => Promise<number>)[]",
    ),
    (
      "declare function f<const T extends [unknown,...unknown[]]>(x:T & Readonly<T>):T; const r=f([1])",
      "[1]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:T & Readonly<T>):T; const r=f([()=>[1]])",
      "[() => number[]]",
    ),
    (
      r#"declare function f<const T, K extends keyof T>(x:Pick<Readonly<T>,K>):T; const r=f([()=>"a"])"#,
      "(() => string)[]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:T & Readonly<T>):T; const r=f([()=>true])",
      "[() => boolean]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Required<Pick<T,K>>):T; const r=f([[()=>1]])",
      "[(() => 1)[]]",
    ),
    (
      r#"declare function f<T extends readonly unknown[]>(x:T & Partial<T>):T; const r=f([()=>"a"])"#,
      r#"(() => "a")[]"#,
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Partial<Pick<T,K>>):T; const r=f([{a:()=>1}])",
      "[{ a: () => 1; }]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:Required<Pick<T,K>>):T; const r=f([1,()=>1])",
      "[number, () => 1]",
    ),
    (
      "declare function f<T extends readonly any[]>(x:T & Readonly<T>):T; const r=f([1,()=>1])",
      "(number | (() => number))[]",
    ),
    (
      "declare function f<T extends [unknown,...unknown[]]>(x:([T,...T[]]) | (Partial<T>)):{x:T}; const r=f([{a:1}])",
      "{ x: [unknown, ...unknown[]]; }",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:(Required<T>) | ([T,T])):{x:T}; const r=f([[()=>1]])",
      "{ x: [(() => 1)[]]; }",
    ),
    (
      "declare function f<T>(x:(Pick<T,keyof T>) | (Pick<T,keyof T>) | (Pick<T,keyof T>)):T; const r=f([async()=>1])",
      "(() => Promise<number>)[]",
    ),
    (
      "declare function f<T extends unknown[]>(x:(Partial<T>) | (T[]) & (Pick<Pick<T,keyof T>,keyof T>)):{x:T}; const r=f([{a:1,b:()=>2}])",
      "{ x: unknown[]; }",
    ),
    (
      "declare function f<T extends any[], K extends keyof T>(x:(Pick<T,K>) | (readonly T[])):T; const r=f([{a:[()=>1]}])",
      "any[]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:(Pick<T,K>) & ({})):T; const r=f([[[()=>1]]])",
      "(readonly [readonly [() => 1]])[]",
    ),
    (
      "declare function f<T>(x:(NoInfer<T>) & (Readonly<Pick<T,keyof T>>)):T; const r=f([{a:1,b:()=>2}])",
      "[{ a: number; b: () => 2; }]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:(T) | (Partial<Partial<T>>) & (Pick<T,K>)):T; const r=f([{a:1,b:()=>2}])",
      "readonly [{ readonly a: 1; readonly b: () => 2; }]",
    ),
    (
      r#"declare function f<const T>(x:(any[]) | (Pick<T,keyof T>)):T; const r=f(["a",1])"#,
      r#"["a", 1]"#,
    ),
    (
      "declare function f<const T extends object>(x:(readonly unknown[]) | (Pick<T,keyof T>)):T; const r=f([()=>1n])",
      "readonly [() => 1n]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:({a:()=>T}) | (Required<Readonly<Pick<T,keyof T>>>)):T; const r=f([[1]])",
      "[number[]]",
    ),
    (
      "declare function f<const T extends readonly any[]>(x:(Partial<T>) | ((()=>T)[]) & (Required<T>)):[T]; const r=f([{a:[()=>1]}])",
      "[[{ readonly a: readonly [() => 1]; }]]",
    ),
    (
      r#"declare function f<const T extends unknown[]>(x:(Pick<T,keyof T>) | (NoInfer<T>[])):T; const r=f(["a",1])"#,
      r#"["a", 1]"#,
    ),
    (
      "declare function f<const T extends (()=>unknown)[]>(x:(NoInfer<T>) | (Pick<T,keyof T>) & (Readonly<T>)):{x:T}; const r=f([()=>1n])",
      "{ x: [() => bigint]; }",
    ),
    (
      "declare function f<T extends {}>(x:([T]) | (unknown[])):{x:T}; const r=f([()=>1,()=>1])",
      "{ x: {}; }",
    ),
    (
      "declare function f<const T>(x:(object) | (Pick<T,keyof T>)):T; const r=f([[()=>1],1])",
      "readonly [readonly [() => 1], 1]",
    ),
    (
      "declare function f<const T extends any[]>(x:(Required<T>) | (T[])):T; const r=f([{a:1},{a:2}])",
      "any[]",
    ),
    (
      "declare function f<const T extends any[]>(x:([T]) | (Pick<T,keyof T>)):{x:T}; const r=f([[()=>1],[()=>2]])",
      "{ x: [[() => 1], readonly [() => 2]]; }",
    ),
    (
      "declare function f<T>(x:(number) & (Partial<T>) | (Required<Pick<T,keyof T>>)):T; const r=f([true])",
      "[boolean]",
    ),
    (
      "declare function f<T extends [unknown,...unknown[]]>(x:(readonly [T]) | (Partial<T>) | (Partial<T>)):T; const r=f([()=>true])",
      "[unknown, ...unknown[]]",
    ),
    (
      "declare function f<T extends [unknown,...unknown[]]>(x:(Readonly<T>) | (T) & ((()=>unknown)[])):[T]; const r=f([[1]])",
      "[[number[]]]",
    ),
    (
      "declare function f<const T>(x:(Pick<T,keyof T>) | (Required<Pick<Pick<T,keyof T>,keyof T>>)):T; const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      r#"declare function f<T extends {}>(x:(null) | (Pick<T,keyof T>)):T; const r=f(["a",1])"#,
      "(string | number)[]",
    ),
    (
      r#"declare function f<T extends [unknown,...unknown[]], K extends keyof T>(x:(Readonly<Partial<Pick<T,K>>>) & (Pick<T,keyof T>)):[T]; const r=f(["a",1])"#,
      "[[string, number]]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:(Pick<Readonly<T>,keyof T>) | (readonly unknown[])):[T]; const r=f([true])",
      "[[true]]",
    ),
    (
      "declare function f<T>(x:(readonly [T]) | (Readonly<T>) | (unknown[])):[T]; const r=f([()=>1,()=>1])",
      "[[() => 1, () => 1]]",
    ),
    (
      "declare function f<const T extends unknown[], K extends keyof T>(x:Pick<T,K>):T; const r=f([[[()=>1]]])",
      "(readonly [readonly [() => 1]])[]",
    ),
    (
      "declare function f<T extends any[]>(x:(undefined) | (Required<T>) & (NoInfer<T>)):T; const r=f([{a:1}])",
      "{ a: number; }[]",
    ),
    (
      "declare function f<const T extends any[]>(x:(Required<Pick<T,keyof T>>) | (any[])):T; const r=f([1,()=>1])",
      "[1, () => 1]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:(()=>T) | (Pick<T,keyof T>) | (undefined)):[T]; const r=f([1,2])",
      "[number[]]",
    ),
    ("declare function f<T extends {}>(x:object):T; const r=f([true])", "{}"),
    (
      "declare function f<T>(x:((T|undefined)[]) | (object) & ((()=>T)[])):[T]; const r=f([[()=>1],1])",
      "[number | (() => 1)[]]",
    ),
    (
      "declare function f<T extends {}>(x:any[]):T; const r=f([[()=>1],[()=>2]])",
      "{}",
    ),
    (
      "declare function f<T extends any[]>(x:(any) & ([T,...T[]])):T; const r=f([1,()=>1])",
      "any[]",
    ),
    (
      "declare function f<const T extends object>(x:(Pick<T,keyof T>) | (string[])):T; const r=f([()=>1,()=>1])",
      "[() => 1, () => 1]",
    ),
    (
      r#"declare function f<T>(x:([T,T]) | (Partial<T>)):{x:T}; const r=f([()=>"a"])"#,
      r#"{ x: [() => "a"]; }"#,
    ),
    (
      "declare function f<const T extends any[]>(x:(Pick<T,keyof T>) | ((()=>number)[])):T; const r=f([[[()=>1]]])",
      "[readonly [readonly [() => 1]]]",
    ),
    (
      r#"declare function f<const T>(x:(readonly [T]) & (Pick<T,keyof T>) | (Required<Required<T>>)):T; const r=f([()=>"a"])"#,
      "() => string",
    ),
    (
      r#"declare function f<const T extends object>(x:(Readonly<Partial<T>>) | (undefined)):{x:T}; const r=f(["a",1])"#,
      r#"{ x: readonly ["a", 1]; }"#,
    ),
    (
      "declare function f<T>(x:(NoInfer<T>) & (Partial<T>) & (any[])):T; const r=f([async()=>1])",
      "(() => Promise<number>)[]",
    ),
    (
      "declare function f<const T extends any[]>(x:(Readonly<T>) | (number)):T; const r=f([[[()=>1]]])",
      "any[]",
    ),
    (
      "declare function f<const T extends unknown[], K extends keyof T>(x:({}) | (Pick<T,K>) | (Iterable<T>)):T; const r=f([[()=>1]])",
      "[() => 1]",
    ),
    (
      "declare function f<T extends any[]>(x:(Pick<T,keyof T>) | (NoInfer<NoInfer<Readonly<T>>>)):T; const r=f([-1])",
      "number[]",
    ),
    (
      "declare function f<const T>(x:(T[]) | ({a:T}) & (Required<Readonly<Pick<T,keyof T>>>)):{x:T}; const r=f([[()=>1]])",
      "{ x: readonly [() => 1]; }",
    ),
    (
      "declare function f<const T>(x:(Readonly<T>) & ([T])):T; const r=f([()=>1n])",
      "() => 1n",
    ),
    (
      "declare function f<const T extends any[]>(x:(Readonly<Readonly<Readonly<T>>>) | (NoInfer<T>)):T; const r=f([[()=>1]])",
      "[readonly [() => 1]]",
    ),
    (
      "declare function f<T>(x:(Readonly<Partial<T>>) | (Partial<T>) | (number)):[T]; const r=f([[1]])",
      "[[number[]]]",
    ),
    (
      "declare function f<T extends unknown[], K extends keyof T>(x:(NoInfer<T>) | (Pick<T,K>)):T; const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      "declare function f<T extends object>(x:([T,...T[]]) | (Readonly<T>)):{x:T}; const r=f([1])",
      "{ x: object; }",
    ),
    (
      "declare function f<const T extends any[]>(x:Pick<T,keyof T>):T; const r=f([()=>({x:1})])",
      "[() => { x: number; }]",
    ),
    (
      "declare function f<T extends [unknown,...unknown[]]>(x:(undefined) | (NoInfer<NoInfer<T>>)):[T]; const r=f([()=>1n])",
      "[[unknown, ...unknown[]]]",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A list can be a type parameter, an element of it, or neither of them.
#[test]
fn test_alias_keys_of_lists_or_elements() {
  for (declarations, expected) in [
    (
      "declare function f<T>(x:(Readonly<T>) & (T|(()=>T))):T; const r=f([[()=>1]])",
      "[(() => number)[]]",
    ),
    (
      "declare function f<T>(x:(readonly any[]) & (T[])):T; const r=f([{a:()=>1}])",
      "{ a: () => 1; }",
    ),
    (
      "declare function f<T>(x:(Readonly<T>|undefined) & (T|{})):T; const r=f([1])",
      "[number]",
    ),
    (
      "declare function f<const T>(x:(readonly [T]) | (T)):T; const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<T>(x:(T|(()=>T)) & (object) & (Readonly<T>)):T; const r=f([1])",
      "[number]",
    ),
    (
      "declare function f<T>(x:(Required<T>) & (T&{})):T; const r=f([[()=>1]])",
      "[(() => 1)[]]",
    ),
    (
      "declare function f<const T>(x:(readonly T[]) & (readonly T[])):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => 1; }",
    ),
    (
      "declare function f<const T>(x:({}) | (T) | ([T])):T; const r=f([1,()=>1])",
      "[1, () => 1]",
    ),
    (
      "declare function f<T>(x:(Readonly<T>) & (T|number)):T; const r=f([()=>1,()=>2])",
      "[() => number, () => number]",
    ),
    (
      "declare function f<T>(x:(Required<T>) & (T&{})):T; const r=f([1,()=>1])",
      "[number, () => 1]",
    ),
    (
      "declare function f<T>(x:(Required<T>) & (T|(()=>T))):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<T>(x:(unknown[]) | ([T])):T; const r=f([[()=>1]])",
      "(() => 1)[]",
    ),
    (
      "declare function f<T>(x:(readonly any[]) | (readonly T[])):T; const r=f([[()=>1]])",
      "(() => 1)[]",
    ),
    (
      "declare function f<const T>(x:([T]) | (T|number)):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<const T>(x:(readonly unknown[]) | ([T])):T; const r=f([()=>1])",
      "() => 1",
    ),
    (
      r#"declare function f<const T>(x:(readonly any[]) | (T[])):T; const r=f([()=>"a"])"#,
      r#"() => "a""#,
    ),
    (
      "declare function f<T>(x:(Partial<T>) & (T|undefined)):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<T>(x:(Required<T>) & (T|{})):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      r#"declare function f<T>(x:(readonly any[]) | (T[])):T; const r=f([()=>"a"])"#,
      r#"() => "a""#,
    ),
    (
      "declare function f<T>(x:(T|number) & (Required<T>)):T; const r=f([{a:()=>1}])",
      "[{ a: () => 1; }]",
    ),
    (
      "declare function f<T>(x:(readonly unknown[]) | ([T])):T; const r=f([()=>1,()=>2])",
      "unknown",
    ),
    (
      "declare function f<T>(x:(unknown[]) | (T[])):T; const r=f([()=>1])",
      "() => 1",
    ),
    (
      "declare function f<T>(x:(T|(()=>T)) & (Required<T>)):T; const r=f([1])",
      "[number]",
    ),
    (
      "declare function f<T>(x:(Partial<T>) & (T|number)):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<T>(x:(Readonly<T>|undefined) & (T|number)):T; const r=f([()=>1])",
      "[() => number]",
    ),
    (
      r#"declare function f<T>(x:(Readonly<T>|undefined) & (T|{})):T; const r=f([()=>"a"])"#,
      r#"[() => "a"]"#,
    ),
    (
      "declare function f<T>(x:(readonly any[]) | (readonly T[])):T; const r=f([{a:()=>1}])",
      "{ a: () => 1; }",
    ),
    (
      "declare function f<T>(x:(Partial<T>) & (T|(()=>T))):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<const T>(x:(readonly any[]) | ([T])):T; const r=f([()=>1])",
      "() => 1",
    ),
    (
      "declare function f<T>(x:(Required<T>) & (T|{})):T; const r=f([{a:()=>1}])",
      "[{ a: () => 1; }]",
    ),
    (
      "declare function f<const T>(x:([T]) | (T|{})):T; const r=f([1,()=>1])",
      "[1, () => 1]",
    ),
    (
      "declare function f<const T>(x:([T]) | (T|{})):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      r#"declare function f<T>(x:(Partial<T>) & (T|(()=>T))):T; const r=f([()=>"a"])"#,
      r#"[() => "a"]"#,
    ),
    (
      "declare function f<const T>(x:(unknown[]) | (readonly T[])):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => 1; }",
    ),
    (
      "declare function f<T>(x:(Required<T>) & (T|number)):T; const r=f([1])",
      "[number]",
    ),
    (
      "declare function f<const T>(x:(readonly [T]) | (T|{})):T; const r=f([1,()=>1])",
      "readonly [1, () => 1]",
    ),
    (
      "declare function f<const T>(x:(unknown[]) | ([T])):T; const r=f([1,()=>1])",
      "unknown",
    ),
    (
      "declare function f<T>(x:(Readonly<T>) & (Readonly<T>)):T; const r=f([{a:()=>1}])",
      "[{ a: () => 1; }]",
    ),
    (
      r#"declare function f<T>(x:(readonly T[]) & (readonly T[])):T; const r=f([()=>"a"])"#,
      r#"() => "a""#,
    ),
    (
      "declare function f<T>(x:(Readonly<T>) & (T|{})):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<T>(x:(Readonly<T>|undefined) & (T|number)):T; const r=f([1,()=>1])",
      "[number, () => number]",
    ),
    (
      "declare function f<T>(x:(readonly [T]) | (T)):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<T>(x:(Readonly<T>|undefined) & (T&{})):T; const r=f([()=>1,()=>2])",
      "[() => number, () => number]",
    ),
    (
      r#"declare function f<const T>(x:(readonly unknown[]) | (readonly T[])):T; const r=f([()=>"a"])"#,
      r#"() => "a""#,
    ),
    (
      "declare function f<T>(x:(Required<T>) & (T|(()=>T))):T; const r=f([[()=>1]])",
      "[(() => 1)[]]",
    ),
    (
      "declare function f<T>(x:(Partial<T>) & (T|number)):T; const r=f([{a:()=>1}])",
      "[{ a: () => 1; }]",
    ),
    (
      "declare function f<T>(x:(readonly unknown[]) | ([T])):T; const r=f([{a:()=>1}])",
      "{ a: () => 1; }",
    ),
    (
      "declare function f<T>(x:(Readonly<T>) & (Readonly<T>)):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<T>(x:(Readonly<T>) & (T|undefined)):T; const r=f([{a:()=>1}])",
      "[{ a: () => number; }]",
    ),
    (
      "declare function f<T>(x:(Required<T>) & (T|undefined)):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<const T>(x:(Iterable<T>) | (readonly unknown[])):T; const r=f([1,()=>1])",
      "1 | (() => 1)",
    ),
    (
      r#"declare function f<T>(x:(Required<T>) & (T&{})):T; const r=f([()=>"a"])"#,
      r#"[() => "a"]"#,
    ),
    (
      "declare function f<T>(x:(readonly T[]) & (readonly T[])):T; const r=f([[()=>1]])",
      "(() => 1)[]",
    ),
    (
      "declare function f<T>(x:(readonly [T]) | (T|number)):T; const r=f([1,()=>1])",
      "[number, () => 1]",
    ),
    (
      "declare function f<T>(x:(Required<T>) & (T|{})):T; const r=f([1,()=>1])",
      "[number, () => 1]",
    ),
    (
      "declare function f<T>(x:(Readonly<T>) & (T|number)):T; const r=f([1])",
      "[number]",
    ),
    (
      "declare function f<const T>(x:(readonly any[]) | (readonly T[])):T; const r=f([1,()=>1])",
      "1 | (() => 1)",
    ),
    (
      "declare function f<T>(x:(Readonly<T>|undefined) & (T|{})):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<const T>(x:([T]) | (T|number)):T; const r=f([1,()=>1])",
      "[1, () => 1]",
    ),
    (
      "declare function f<const T>(x:(unknown[]) | (T[])):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => 1; }",
    ),
    (
      "declare function f<T>(x:(readonly any[]) | ([T])):T; const r=f([()=>1])",
      "() => 1",
    ),
    (
      "declare function f<const T>(x:(readonly unknown[]) | (readonly T[])):T; const r=f([()=>1])",
      "() => 1",
    ),
    (
      "declare function f<T>(x:(Readonly<T>) & (T|undefined)):T; const r=f([()=>1,()=>2])",
      "[() => number, () => number]",
    ),
    (
      "declare function f<T>(x:(Readonly<T>) & (T|undefined)):T; const r=f([[()=>1]])",
      "[(() => number)[]]",
    ),
    (
      "declare function f<T>(x:(Required<T>) & (T|{})):T; const r=f([1])",
      "[number]",
    ),
    (
      "declare function f<const T>(x:(readonly unknown[]) | (T[])):T; const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<T>(x:([T]) | (T|(()=>T))):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<T>(x:(Required<T>) & (T|{})):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<T>(x:(readonly [T]) | (T&{})):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      r#"declare function f<T>(x:(unknown[]) | ([T])):T; const r=f([()=>"a"])"#,
      r#"() => "a""#,
    ),
    (
      r#"declare function f<T>(x:(readonly any[]) | ([T])):T; const r=f([()=>"a"])"#,
      r#"() => "a""#,
    ),
    (
      "declare function f<T>(x:(readonly unknown[]) | (readonly T[])):T; const r=f([()=>1])",
      "() => 1",
    ),
    (
      r#"declare function f<T>(x:(Readonly<T>) & (T|undefined)):T; const r=f([()=>"a"])"#,
      "[() => string]",
    ),
    (
      "declare function f<T>(x:(T|(()=>T)) & (Partial<T>)):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<T>(x:([T]) | (T)):T; const r=f([1,()=>1])",
      "[number, () => 1]",
    ),
    (
      "declare function f<T>(x:(Partial<T>) & (T|undefined)):T; const r=f([[()=>1]])",
      "[(() => 1)[]]",
    ),
    (
      r#"declare function f<const T>(x:(readonly any[]) | ([T])):T; const r=f([()=>"a"])"#,
      r#"() => "a""#,
    ),
    (
      r#"declare function f<T>(x:(Required<T>) & (T|undefined)):T; const r=f([()=>"a"])"#,
      r#"[() => "a"]"#,
    ),
    (
      "declare function f<const T>(x:(unknown[]) | (readonly T[])):T; const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      r#"declare function f<T>(x:(Readonly<T>|undefined) & (T&{})):T; const r=f([()=>"a"])"#,
      "[() => string]",
    ),
    (
      "declare function f<T extends readonly any[]>(x:([T]) | (Required<T>)):T; const r=f([async()=>1])",
      "readonly any[]",
    ),
    (
      "declare function f<T extends unknown[]>(x:(Required<Readonly<T>>) | (Partial<T>) | (Partial<T>)):{x:T}; const r=f([true])",
      "{ x: [boolean]; }",
    ),
    (
      r#"declare function f<const T extends [unknown,...unknown[]]>(x:(Pick<Required<T>,keyof T>) & (Pick<Required<NoInfer<T>>,keyof T>) | (Pick<Pick<Required<T>,keyof T>,keyof T>)):[T]; const r=f(["a",1])"#,
      r#"[["a", 1]]"#,
    ),
    (
      "declare function f<const T extends object>(x:(Partial<T>) | ({})):[T]; const r=f([[()=>1],[()=>2]])",
      "[readonly [readonly [() => 1], readonly [() => 2]]]",
    ),
    (
      "declare function f<const T>(x:(Required<T>) | ((()=>T)[]) | ((()=>T)[])):T; const r=f([()=>1n])",
      "bigint",
    ),
    (
      "declare function f<const T extends {}>(x:(Partial<T>) | (Iterable<T>)):T; const r=f([[[()=>1]]])",
      "readonly [readonly [() => 1]]",
    ),
    (
      "declare function f<T extends [unknown,...unknown[]]>(x:(Required<NoInfer<T>>) | ((()=>number)[])):T; const r=f([{a:[()=>1]}])",
      "[unknown, ...unknown[]]",
    ),
    (
      "declare function f<T extends object>(x:((()=>T)[]) & (NoInfer<Readonly<T>>) | (any[])):[T]; const r=f([()=>true])",
      "[object]",
    ),
    (
      "declare function f<T extends [unknown,...unknown[]]>(x:(Required<T>) & (Pick<T,keyof T>)):{x:T}; const r=f([()=>true])",
      "{ x: [() => true]; }",
    ),
    (
      "declare function f<const T>(x:((()=>T)[]) | (Readonly<T>)):{x:T}; const r=f([[()=>1],[()=>2]])",
      "{ x: [readonly [() => 1], readonly [() => 2]]; }",
    ),
    (
      "declare function f<T extends [unknown,...unknown[]]>(x:(Pick<Readonly<T>,keyof T>) & (readonly any[]) & (Partial<T>)):T; const r=f([{a:()=>1}])",
      "[{ a: () => number; }]",
    ),
    (
      "declare function f<const T extends any[]>(x:([T]) | (NoInfer<T>)):[T]; const r=f([[()=>1],1])",
      "[any[]]",
    ),
    (
      "declare function f<const T extends readonly any[]>(x:(Readonly<Pick<T,keyof T>>) | (Readonly<T>)):T; const r=f([()=>1n])",
      "readonly [() => 1n]",
    ),
    (
      "declare function f<T>(x:(Pick<T,keyof T>) | (readonly unknown[]) & (unknown[])):[T]; const r=f([{a:1},{a:2}])",
      "[{ a: number; }[]]",
    ),
    (
      "declare function f<T>(x:(null) | (Readonly<T>)):T; const r=f([{a:1}])",
      "[{ a: number; }]",
    ),
    (
      "declare function f<const T extends any[]>(x:(Pick<T,keyof T>) | (Pick<T,keyof T>)):[T]; const r=f([async()=>1])",
      "[[() => Promise<number>]]",
    ),
    (
      "declare function f<const T, K extends keyof T>(x:(T) & (Pick<T,K>)):T; const r=f([1,()=>1])",
      "readonly [1, () => number]",
    ),
    (
      "declare function f<const T>(x:(Partial<T>) & (Pick<T,keyof T>) | (Readonly<T>)):T; const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<const T>(x:(()=>T) | (Required<Readonly<T>>)):[T]; const r=f([()=>[1]])",
      "[readonly [() => number[]]]",
    ),
    (
      r#"declare function f<const T extends readonly unknown[]>(x:(()=>T) | (Pick<Readonly<Readonly<T>>,keyof T>)):[T]; const r=f(["a",1])"#,
      r#"[readonly ["a", 1]]"#,
    ),
    (
      "declare function f<T extends any[]>(x:(NoInfer<T>) | (Readonly<T>)):{x:T}; const r=f([1])",
      "{ x: [number]; }",
    ),
    (
      "declare function f<T extends object>(x:(Required<Pick<T,keyof T>>) | (NoInfer<T>[])):{x:T}; const r=f([async()=>1])",
      "{ x: [() => Promise<number>]; }",
    ),
    (
      "declare function f<T extends [unknown,...unknown[]]>(x:((T|undefined)[]) & (any[])):T; const r=f([[1]])",
      "[number]",
    ),
    (
      "declare function f<T extends object>(x:(T) | (Pick<T,keyof T>)):T; const r=f([()=>1])",
      "(() => 1)[]",
    ),
    (
      "declare function f<T extends [unknown,...unknown[]]>(x:((()=>number)[]) & ((()=>T)[]) | (Pick<T,keyof T>)):{x:T}; const r=f([()=>1n])",
      "{ x: [unknown, ...unknown[]]; }",
    ),
    (
      "declare function f<const T extends (()=>unknown)[]>(x:(Pick<T,keyof T>) | (Required<T>)):T; const r=f([()=>[1]])",
      "[() => number[]]",
    ),
    (
      "declare function f<const T>(x:((()=>T)[]) | (Readonly<Readonly<T>>)):{x:T}; const r=f([[[()=>1]]])",
      "{ x: [readonly [readonly [() => 1]]]; }",
    ),
    (
      "declare function f<T extends (()=>unknown)[]>(x:(Partial<T>) & (NoInfer<T>)):[T]; const r=f([()=>1,()=>1])",
      "[(() => number)[]]",
    ),
    (
      "declare function f<T extends unknown[]>(x:(readonly T[]) | (Required<T>)):T; const r=f([async()=>1])",
      "unknown[]",
    ),
    (
      "declare function f<T, K extends keyof T>(x:(Pick<T,K>) | ((()=>number)[])):T; const r=f([{a:1,b:()=>2}])",
      "{ a: number; b: () => 2; }[]",
    ),
    ("declare function f<T>(x:Required<T>):T; const r=f([true])", "[boolean]"),
    (
      "declare function f<T extends readonly unknown[]>(x:(Pick<T,keyof T>) & (Partial<T>)):{x:T}; const r=f([()=>({x:1})])",
      "{ x: (() => { x: number; })[]; }",
    ),
    (
      "declare function f<const T extends [unknown,...unknown[]]>(x:(any) | (readonly unknown[])):[T]; const r=f([-1])",
      "[[unknown, ...unknown[]]]",
    ),
    (
      "declare function f<const T extends {}>(x:Pick<T,keyof T>):T; const r=f([()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare function f<const T>(x:(Readonly<T>) & ([T,...T[]])):T; const r=f([()=>true])",
      "() => true",
    ),
    (
      "declare function f<const T extends object>(x:(undefined) | (readonly [T]) | (Partial<T>)):{x:T}; const r=f([[()=>1],1])",
      "{ x: readonly [readonly [() => 1], 1]; }",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(x:(Required<T>) | (Pick<T,keyof T>)):[T]; const r=f([1])",
      "[readonly [1]]",
    ),
    (
      "declare function f<const T>(x:(number) | (Readonly<Readonly<T>>)):T; const r=f([{a:1},{a:2}])",
      "readonly [{ readonly a: 1; }, { readonly a: 2; }]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:(Required<T>) & (T)):[T]; const r=f([[()=>1]])",
      "[(() => 1)[][]]",
    ),
    (
      "declare function f<T, K extends keyof T>(x:(Pick<Partial<Required<T>>,K>) & (readonly T[]) | ([T,T])):{x:T}; const r=f([()=>true])",
      "{ x: () => boolean; }",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(x:(readonly any[]) & (Pick<T,keyof T>) | (()=>T)):{x:T}; const r=f([{a:1}])",
      "{ x: readonly [{ readonly a: 1; }]; }",
    ),
    (
      "declare function f<T>(x:(Pick<T,keyof T>) | (T) & (readonly any[])):[T]; const r=f([1,()=>1])",
      "[(number | (() => 1))[]]",
    ),
    (
      "declare function f<T extends [unknown,...unknown[]]>(x:(NoInfer<T>) | (Partial<T>)):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      r#"declare function f<T>(x:(readonly [T]) | (Required<T>)):{x:T}; const r=f(["a",1])"#,
      "{ x: [string, number]; }",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(x:(Pick<T,keyof T>) | (()=>T)):{x:T}; const r=f([[()=>1]])",
      "{ x: readonly [readonly [() => number]]; }",
    ),
    (
      r#"declare function f<const T extends readonly any[], K extends keyof T>(x:Pick<NoInfer<T>,K>):T; const r=f(["a",1])"#,
      r#"(1 | "a")[]"#,
    ),
    (
      "declare function f<T>(x:(Readonly<T>) | (Partial<Pick<T,keyof T>>) & ((()=>T)[])):T; const r=f([[()=>1],[()=>2]])",
      "[(() => 1)[], (() => 2)[]]",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(x:(readonly any[]) & (Pick<T,keyof T>)):[T]; const r=f([[()=>1],1])",
      "[readonly [readonly [() => number], 1]]",
    ),
    (
      "declare function f<const T extends object>(x:(Required<T>) | ({})):[T]; const r=f([()=>({x:1})])",
      "[readonly [() => { x: number; }]]",
    ),
    (
      "declare function f<T extends [unknown,...unknown[]]>(x:readonly unknown[]):T; const r=f([true])",
      "[unknown, ...unknown[]]",
    ),
    (
      "declare function f<const T extends readonly any[]>(x:NoInfer<T>):T; const r=f([[()=>1],[()=>2]])",
      "readonly any[]",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A call through a union of functions has the places of all of them.
#[test]
fn test_alias_keys_of_lists_for_several_functions() {
  for (declarations, expected) in [
    (
      "declare function f<const T>(x:(readonly any[]) & (T|{})):T; const r=f([1,()=>1])",
      "readonly [1, () => 1]",
    ),
    (
      "declare const f:(<const T>(x:T|{})=>T)|(<T>(x:[T])=>T)|(<const T>(x:readonly unknown[])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:(readonly any[]) & (T|{})):T; const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<T>(x:(readonly T[]) & (T|{})):T; const r=f([1,()=>1])",
      "number | (() => 1)",
    ),
    (
      r#"declare function f<const T>(x:(readonly any[]) & (T|{})):T; const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f:(<T>(x:T|{})=>T)|(<T>(x:readonly T[])=>{x:T}); const r=f([1,()=>1])",
      "number | (() => 1) | { x: number | (() => 1); }",
    ),
    (
      "declare const f:(<const T>(x:unknown[])=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:T|T[])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<const T>(x:readonly unknown[])=>T)|(<T>(x:Partial<T>)=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1])",
      "[() => number]",
    ),
    (
      "declare const f:(<const T>(x:[T])=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:readonly unknown[])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<const T>(x:unknown[])=>T)|(<T>(x:Partial<T>)=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1,()=>2])",
      "[() => number, () => number]",
    ),
    (
      "declare const f:(<const T>(x:T|T[])=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:[T])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<const T>(x:readonly unknown[])=>T)|(<T>(x:Partial<T>)=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1,()=>2])",
      "[() => number, () => number]",
    ),
    (
      "declare function f<const T>(x:(readonly T[]) & (T|{})):T; const r=f([1,()=>1])",
      "1 | (() => 1)",
    ),
    (
      "declare const f:(<const T>(x:readonly unknown[])=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1])",
      "() => number",
    ),
    (
      "declare function f<const T>(x:(readonly unknown[]) & (T|{})):T; const r=f([1,()=>1])",
      "readonly [1, () => 1]",
    ),
    (
      "declare function f<const T>(x:(T[]) & (T|T[])):T; const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<const T>(x:unknown[])=>T)|(<T>(x:Partial<T>)=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1])",
      "[() => number]",
    ),
    (
      "declare const f:(<const T>(x:readonly unknown[])=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:T|T[])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<T>(x:T|{})=>T)|(<T>(x:T)=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1])",
      "unknown",
    ),
    (
      "declare const f:(<const T>(x:T|{})=>T)|(<T>(x:[T])=>T)|(<const T>(x:T|T[])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<T>(x:readonly unknown[])=>T)|(<T>(x:Partial<T>)=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1])",
      "unknown",
    ),
    (
      "declare const f:(<const T>(x:unknown[])=>T)|(<T>(x:T)=>T)|(<const T>(x:readonly unknown[])=>T); const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare const f:(<const T>(x:(()=>number)[])=>[T])|(<T>(x:Readonly<T>|undefined)=>1)|(<T>(x:object)=>T); const r=f([()=>1])",
      "1 | [() => number] | [[() => number]]",
    ),
    (
      "declare const f:(<const T>(x:readonly unknown[])=>T)|(<T>(x:[T])=>T)|(<const T>(x:T|T[])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:([T]) & (T|T[])):T; const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<const T>(x:T|T[])=>[T])|(<T>(x:[T])=>T); const r=f([[()=>1]])",
      "readonly [() => 1] | [readonly [() => 1]]",
    ),
    (
      "declare function f<const T>(x:(readonly any[]) & (T|{})):T; const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare const f:(<const T>(x:unknown[])=>T)|(<T>(x:Partial<T>)=>T)|(<const T>(x:readonly unknown[])=>T); const r=f([[()=>1]])",
      "[readonly [() => 1]]",
    ),
    (
      "declare function f<const T>(x:(readonly unknown[]) & (T|{})):T; const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare const f:(<const T>(x:unknown[])=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:[T])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<const T>(x:T|{})=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:[T])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<T>(x:T|{})=>T)|(<T>(x:T)=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1,()=>2])",
      "unknown",
    ),
    (
      "declare const f:(<const T>(x:T|T[])=>T)|(<T>(x:[T])=>T)|(<const T>(x:T|T[])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<const T>(x:unknown[])=>T)|(<T>(x:[T])=>T)|(<const T>(x:T|T[])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<T>(x:readonly unknown[])=>T)|(<T>(x:Partial<T>)=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1,()=>2])",
      "unknown",
    ),
    (
      "declare const f:(<T>(x:T|T[])=>[T])|(<T>(x:(()=>number)[])=>T)|(<T>(x:object)=>{x:T}); const r=f([()=>1,()=>2])",
      "unknown",
    ),
    (
      "declare const f:(<const T>(x:unknown[])=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1])",
      "() => number",
    ),
    (
      "declare const f:(<T>(x:unknown[])=>T)|(<T>(x:Partial<T>)=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1,()=>2])",
      "unknown",
    ),
    (
      "declare const f:(<const T>(x:unknown[])=>T)|(<T>(x:T)=>T)|(<const T>(x:readonly unknown[])=>T); const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare const f:(<const T>(x:unknown[])=>T)|(<T>(x:T)=>T)|(<const T>(x:readonly unknown[])=>T); const r=f([[()=>1]])",
      "[readonly [() => 1]]",
    ),
    (
      "declare const f:(<const T>(x:T|T[])=>T)|(<T>(x:[T])=>T)|(<const T>(x:[T])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<const T>(x:T&{})=>T)|(<T>(x:T&object)=>T); const r=f([()=>1,()=>2])",
      "readonly [() => number, () => number]",
    ),
    (
      "declare const f:(<const T>(x:T|T[])=>T)|(<T>(x:[T])=>T)|(<const T>(x:readonly unknown[])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<const T>(x:[T])=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:T|T[])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:(readonly any[]) & (T|{})):T; const r=f([[()=>1]])",
      "readonly [readonly [() => 1]]",
    ),
    (
      "declare function f<const T>(x:(readonly any[]) & (T|{})):T; const r=f([()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:(NoInfer<T>) | (T&object)):T; const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare const f:(<const T>(x:T|{})=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:readonly unknown[])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<const T>(x:[T])=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:[T])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<T>(x:readonly unknown[])=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1])",
      "() => number",
    ),
    (
      "declare const f:(<T>(x:unknown[])=>T)|(<T>(x:Partial<T>)=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1])",
      "unknown",
    ),
    (
      "declare const f:(<const T>(x:readonly unknown[])=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:[T])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<T>(x:readonly T[])=>T)|(<T>(x:T|{})=>1); const r=f([1,()=>1])",
      "number | (() => 1)",
    ),
    (
      "declare const f:(<const T>(x:T|T[])=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:readonly unknown[])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<T>(x:unknown[])=>T)|(<T>(x:T|T[])=>T)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1])",
      "() => number",
    ),
    (
      "declare const f:(<const T>(x:readonly unknown[])=>T)|(<T>(x:T|T[])=>1)|(<const T>(x:(()=>number)[])=>T); const r=f([()=>1])",
      "1 | (() => number)",
    ),
    (
      "declare const f:(<const T>(x:T|T[])=>T)|(<T>(x:[T])=>1); const r=f([[()=>1]])",
      "1 | readonly [() => 1]",
    ),
    (
      "declare const f:(<const T>(x:[T])=>T)|(<T>(x:[T])=>T)|(<const T>(x:T|T[])=>T); const r=f([[()=>1]])",
      "readonly [() => 1]",
    ),
    (
      "declare const f:(<const T>(x:unknown[])=>T)|(<T>(x:Partial<T>)=>T)|(<const T>(x:readonly unknown[])=>T); const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare const f:(<const T>(x:unknown[])=>T)|(<T>(x:Partial<T>)=>T)|(<const T>(x:readonly unknown[])=>T); const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare const f:(<T>(x:Readonly<T>)=>{x:T})|(<T>(x:{a:()=>T}|T)=>1); const r=f([[()=>1]])",
      "1 | { x: [(() => number)[]]; }",
    ),
    (
      "declare function f<T>(x:(T[]) | (T|T[]) | (Required<T>)):T; const r=f([()=>1])",
      "() => 1",
    ),
    (
      r#"declare function f<T>(x:([T]) | (Required<T>)):T; const r=f([()=>"a"])"#,
      r#"() => "a""#,
    ),
    (
      r#"declare function f<const T>(x:({}) | (Readonly<T>)):T; const r=f([()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare const f:(<T>(x:Required<T>)=>1)|(<const T>(x:T|number)=>[T]); const r=f([()=>1,()=>2])",
      "1 | [[() => 1, () => 2]]",
    ),
    (
      "declare function f<T>(x:({a:()=>T}|T) | (Pick<T,keyof T>)):T; const r=f([1,()=>1])",
      "(number | (() => 1))[]",
    ),
    (
      "declare function f<const T>(x:(Partial<T>) & ({a:()=>T}|T) | ([T])):T; const r=f([1,()=>1])",
      "[1, () => 1]",
    ),
    (
      "declare const f:(<T>(x:Iterable<T>)=>1)|(<T>(x:Readonly<T>)=>[T]); const r=f([()=>[1]])",
      "1 | [() => number[]]",
    ),
    (
      "declare const f:(<T>(x:Readonly<T>|undefined)=>T)|(<T>(x:readonly T[])=>1); const r=f([1,()=>1])",
      "number | (() => number)",
    ),
    (
      "declare const f:(<T>(x:T|undefined)=>{x:T})|(<T>(x:Pick<T,keyof T>)=>1); const r=f([()=>1])",
      "1 | { x: (() => 1)[]; }",
    ),
    (
      "declare function f<const T>(x:(NoInfer<T>) | (readonly T[]) | (Partial<T>)):T; const r=f([()=>1])",
      "() => 1",
    ),
    (
      "declare const f:(<T>(x:Readonly<T>|undefined)=>1)|(<const T>(x:Partial<T>)=>[T]); const r=f([{a:()=>1}])",
      "1 | [{ a: () => number; }[]]",
    ),
    (
      "declare const f:(<const T>(x:Readonly<T>)=>{x:T})|(<T>(x:Readonly<T>|undefined)=>T); const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => 1; }] | { x: readonly [{ readonly a: () => 1; }]; }",
    ),
    (
      "declare function f<T>(x:(Partial<T>) | (NoInfer<T>)):T; const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      "declare const f:(<T>(x:Readonly<T>)=>1)|(<const T>(x:T|(()=>T))=>{x:T}); const r=f([()=>1])",
      "1 | { x: [() => number]; }",
    ),
    (
      "declare function f<T>(x:(T|null) & (Readonly<T>) & (NoInfer<T>)):T; const r=f([{a:()=>1}])",
      "[{ a: () => number; }]",
    ),
    (
      r#"declare const f:(<T>(x:Pick<T,keyof T>)=>{x:T})|(<const T>(x:T|{})=>[T]); const r=f([()=>"a"])"#,
      r#"{ x: (() => "a")[]; } | [(() => "a")[]]"#,
    ),
    (
      "declare const f:(<const T>(x:Pick<T,keyof T>)=>{x:T})|(<T>(x:Readonly<T>|undefined)=>T); const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => number; }] | { x: readonly [{ readonly a: () => number; }]; }",
    ),
    (
      r#"declare const f:(<const T>(x:Required<T>)=>[T])|(<const T>(x:object)=>[T])|(<T>(x:[T])=>[T]); const r=f([()=>"a"])"#,
      r#"[() => "a"]"#,
    ),
    (
      "declare const f:(<const T>(x:T|{})=>{x:T})|(<T>(x:Readonly<T>)=>1); const r=f([async()=>1])",
      "1 | { x: readonly [() => Promise<number>]; }",
    ),
    (
      "declare const f:(<T>(x:Readonly<T>|undefined)=>[T])|(<const T>(x:T|T[])=>{x:T}); const r=f([()=>1])",
      "[() => 1] | { x: () => 1; }",
    ),
    (
      "declare const f:(<T>(x:T|{})=>1)|(<T>(x:Pick<T,keyof T>)=>[T]); const r=f([async()=>1])",
      "1 | [(() => Promise<number>)[]]",
    ),
    (
      "declare const f:(<T>(x:Required<T>)=>[T])|(<T>(x:T|{})=>1); const r=f([()=>[1]])",
      "1 | [[() => number[]]]",
    ),
    (
      "declare function f<T>(x:(T|undefined) & ({a:()=>T}|T) | (Required<T>)):T; const r=f([1])",
      "[number]",
    ),
    (
      "declare const f:(<const T>(x:T|undefined)=>T)|(<T>(x:Readonly<T>|undefined)=>[T]); const r=f([()=>[1]])",
      "readonly [() => number[]] | [readonly [() => number[]]]",
    ),
    (
      "declare const f:(<T>(x:T|null)=>1)|(<const T>(x:Readonly<T>)=>T); const r=f([1,()=>1])",
      "1 | [number, () => number]",
    ),
    (
      "declare function f<const T>(x:(Pick<T,keyof T>) | (T|T[])):T; const r=f([async()=>1])",
      "() => Promise<number>",
    ),
    (
      "declare const f:(<T>(x:Partial<T>)=>T)|(<const T>(x:Readonly<T>|undefined)=>1); const r=f([1,()=>1])",
      "1 | (number | (() => number))[]",
    ),
    (
      "declare function f<T>(x:(readonly unknown[]) | (T[])):T; const r=f([()=>1])",
      "() => 1",
    ),
    (
      "declare const f:(<const T>(x:T|T[])=>[T])|(<const T>(x:Readonly<T>)=>T); const r=f([()=>[1]])",
      "(() => number[]) | [() => number[]]",
    ),
    (
      "declare const f:(<const T>(x:T|null)=>T)|(<const T>(x:object)=>T); const r=f([1])",
      "readonly [1]",
    ),
    (
      "declare function f<const T>(x:(T[]) | ({a:T})):T; const r=f([1,()=>1])",
      "1 | (() => 1)",
    ),
    (
      "declare const f:(<T>(x:Readonly<T>|undefined)=>[T])|(<T>(x:{})=>1); const r=f([{a:()=>1}])",
      "1 | [[{ a: () => 1; }]]",
    ),
    (
      "declare const f:(<T>(x:Readonly<T>)=>T)|(<const T>(x:Required<T>)=>T); const r=f([()=>1,()=>2])",
      "(() => number)[]",
    ),
    (
      "declare const f:(<const T>(p0:T&object)=>1)|(<const T>(p0:unknown[])=>[T])|(<T>(p0:unknown)=>[T]); const r=f([()=>1])",
      "1 | [[() => 1]]",
    ),
    (
      "declare const f:(<T>(...r:(Readonly<T>)[])=>[T])|(<const T>(p0:Readonly<T>)=>[T]); const r=f([()=>1,()=>2])",
      "[[() => 1, () => 2]]",
    ),
    (
      "declare const f:(<T>(p0:Partial<T>)=>T)|(<const T>(...r:(T|T[])[])=>T); const r=f([()=>1])",
      "() => 1",
    ),
    (
      "declare const f:(<const T>(p0:T)=>1)|(<const T>(...r:readonly (T&{})[])=>T); const r=f([()=>1,()=>2])",
      "1 | readonly [() => 1, () => 2]",
    ),
    (
      "declare const f:(<const T>(...r:(Readonly<T>)[])=>{x:T})|(<const T>(p0:T|T[])=>{x:T}); const r=f([1,()=>1])",
      "{ x: 1 | (() => 1); } | { x: 1 | (() => 1); }",
    ),
    (
      "declare const f:(<const T>(p0:NoInfer<T>)=>T)|(<T>(...r:readonly (Readonly<T>)[])=>{x:T})|(<T>(p0:unknown[])=>T); const r=f([1,()=>1])",
      "[1, () => number] | { x: [1, () => number]; }",
    ),
    (
      "declare const f:(<const T>(p0:T|(()=>T))=>[T])|(<const T>(p0:Partial<T>)=>1); const r=f([()=>1])",
      "1 | [readonly [() => number]]",
    ),
    (
      "declare const f:(<T>(...r:(Readonly<T>)[])=>{x:T})|(<T>(p0:T|T[])=>T); const r=f([1,()=>1])",
      "number | (() => 1) | { x: number | (() => 1); }",
    ),
    (
      "declare const f:(<const T>(p0:unknown[],...r:readonly (T)[])=>1)|(<T>(p0:T&{},...r:readonly (T|T[])[])=>T)|(<const T>(...r:(unknown[])[])=>T); const r=f([()=>1,()=>2])",
      "1 | [() => 1, () => 2]",
    ),
    (
      "declare const f:(<const T>(p0:Partial<T>,...r:readonly (NoInfer<T>)[])=>T)|(<T>(p0:T|(()=>T),...r:(readonly T[])[])=>T)|(<T>(p0:T&{})=>T); const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => number; }]",
    ),
    (
      "declare const f:(<T>(...r:(Partial<T>)[])=>T)|(<T>(...r:readonly (T&object)[])=>1); const r=f([()=>1])",
      "1 | [() => 1]",
    ),
    (
      "declare const f:(<T>(p0:{},...r:(T|(()=>T))[])=>T)|(<T>(...r:readonly (Readonly<T>)[])=>[T]); const r=f([[()=>1]])",
      "[(() => 1)[]] | [[(() => 1)[]]]",
    ),
    (
      "declare const f:(<const T>(p0:object,...r:(unknown[])[])=>[T])|(<T>(...r:(Partial<T>)[])=>T)|(<const T>(...r:(unknown[])[])=>[T]); const r=f([1,()=>1])",
      "[1, () => 1] | [[1, () => 1]]",
    ),
    (
      "declare const f:(<const T>(p0:T&object,...r:(Partial<T>)[])=>T)|(<const T>(p0:unknown[],...r:readonly (Readonly<T>)[])=>T); const r=f([1,()=>1])",
      "[1, () => 1]",
    ),
    (
      "declare const f:(<T>(p0:T)=>1)|(<const T>(...r:readonly (Readonly<T>)[])=>{x:T}); const r=f([[()=>1]])",
      "1 | { x: [(() => number)[]]; }",
    ),
    (
      r#"declare const f:(<T>(p0:T|(()=>T),...r:(Partial<T>)[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([()=>"a"])"#,
      "[() => string]",
    ),
    (
      "declare const f:(<T>(...r:(Readonly<T>)[])=>T); const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      r#"declare const f:(<T>(...r:(T|(()=>T))[])=>[T])|(<const T>(p0:Partial<T>)=>T); const r=f([()=>"a"])"#,
      r#"[() => "a"] | [[() => "a"]]"#,
    ),
    (
      "declare const f:(<const T>(...r:readonly (Partial<T>)[])=>{x:T})|(<const T>(p0:T|(()=>T))=>T); const r=f([{a:()=>1}])",
      "readonly [{ readonly a: () => number; }] | { x: readonly [{ readonly a: () => number; }]; }",
    ),
    (
      r#"declare const f:(<const T>(...r:(T&object)[])=>{x:T})|(<T>(p0:unknown[],...r:(T&object)[])=>T); const r=f([()=>"a"])"#,
      r#"[() => "a"] | { x: [() => "a"]; }"#,
    ),
    (
      "declare const f:(<T>(p0:T&object,p1:void,...r:readonly (T|(()=>T))[])=>T); const r=f([[()=>1]])",
      "(() => 1)[][]",
    ),
    (
      "declare const f:(<T>(p0:T)=>[T]); const r=f([()=>1,()=>2])",
      "[(() => number)[]]",
    ),
    (
      "declare const f:(<T>(p0:unknown[],...r:(NoInfer<T>)[])=>{x:T})|(<T>(p0:Partial<T>)=>T); const r=f([()=>1])",
      "(() => 1)[] | { x: (() => 1)[]; }",
    ),
    (
      "declare const f:(<const T>(...r:(T&object)[])=>T)|(<const T>(p0:T|(()=>T))=>[T])|(<T>(p0:unknown[])=>[T]); const r=f([()=>1,()=>2])",
      "[() => 1, () => 2] | [[() => 1, () => 2]]",
    ),
    (
      "declare const f:(<T>(p0:Readonly<T>)=>[T])|(<const T>(...r:readonly (T&object)[])=>T); const r=f([[()=>1]])",
      "[(() => number)[]] | [[(() => number)[]]]",
    ),
    (
      "declare const f:(<T>(p0:Readonly<T>,p1:void,...r:(T)[])=>1)|(<const T>(p0:T|(()=>T))=>{x:T}); const r=f([1])",
      "1 | { x: [number]; }",
    ),
    (
      "declare const f:(<T>(p0:unknown[],...r:(unknown[])[])=>T)|(<T>(...r:readonly (Readonly<T>)[])=>{x:T}); const r=f([1])",
      "number[] | { x: number[]; }",
    ),
    (
      "declare const f:(<const T>(...r:(Partial<T>)[])=>[T]); const r=f([{a:()=>1}])",
      "[readonly [{ readonly a: () => 1; }]]",
    ),
    (
      "declare const f:(<const T>(p0:T&object,...r:(T)[])=>{x:T})|(<const T>(p0:unknown[],...r:(T)[])=>{x:T}); const r=f([[()=>1]])",
      "{ x: [readonly [() => 1]]; } | { x: [readonly [() => 1]]; }",
    ),
    (
      "declare const f:(<const T>(...r:(Readonly<T>)[])=>1)|(<const T>(p0:unknown[],...r:readonly (T|(()=>T))[])=>T)|(<T>(...r:readonly (Readonly<T>)[])=>{x:T}); const r=f([1])",
      "1 | [1] | { x: [1]; }",
    ),
    (
      r#"declare const f:(<const T>(p0:T|(()=>T),p1:void,...r:(NoInfer<T>)[])=>[T])|(<const T>(p0:Readonly<T>)=>T); const r=f([()=>"a"])"#,
      r#"readonly [() => "a"] | [readonly [() => "a"]]"#,
    ),
    (
      "declare const f:(<const T>(p0:Partial<T>)=>1)|(<T>(...r:readonly (Readonly<T>)[])=>T); const r=f([1])",
      "1 | readonly [1]",
    ),
    (
      "declare const f:(<const T>(p0:Partial<T>,p1:void)=>T)|(<const T>(p0:T|(()=>T),p1:void,...r:readonly (T&{})[])=>{x:T}); const r=f([()=>1])",
      "readonly [() => number] | { x: readonly [() => number]; }",
    ),
    (
      r#"declare const f:(<T>(p0:object,...r:(object)[])=>{x:T})|(<const T>(...r:(T|(()=>T))[])=>[T]); const r=f([()=>"a"],[()=>1])"#,
      "{ x: (() => string)[] | (() => number)[]; } | [(() => string)[] | (() => number)[]]",
    ),
    (
      "declare const f:(<const T>(p0:T&{},...r:(T)[])=>T)|(<const T>(...r:({})[])=>1); const r=f([()=>1,()=>2])",
      "1 | readonly [() => 1, () => 2]",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A combined signature can also need an argument for its rest parameter.
#[test]
fn test_alias_keys_of_missing_arguments_of_unions() {
  for (declarations, expected) in [
    (
      r#"declare const f:(<T>(p0:T,p1:void)=>"g")|{<T>(p0:T,...r:string[]):"a";(...r:[any]):"b"}; const r=f(null! as any)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:(<T>(p0:T,p1:void)=>"g")|{<T>(p0:number,...r:string[]):"a";(...r:[number]):"b"}; const r=f(1)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:{<T>(p0:T,...r:string[]):"a";(...r:[any]):"b"}|(<T>(p0:T,p1:void)=>"g"); const r=f(null! as never)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:(<T>(p0:T,p1:void)=>"g")|{<T>(p0:T,...r:string[]):"a";(...r:[any]):"b"}; const r=f(null! as never)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:(<T>(p0:T,p1:void)=>"g")|{<T>(p0:T,...r:string[]):"a";(...r:[number]):"b"}; const r=f(null! as any)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:(<T>(p0:T,p1:void)=>"g")|{<T>(p0:T,...r:string[]):"a";(p:unknown):"b"}; const r=f("x")"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:{<T>(p0:T,...r:string[]):"a";(...r:[number]):"b"}|(<T>(p0:T,p1:void)=>"g"); const r=f(null! as never)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:{<T>(p0:T,...r:string[]):"a";(p:unknown):"b"}|(<T>(p0:T,p1:void)=>"g"); const r=f(null! as any)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:(<T>(p0:T,p1:void)=>"g")|{<T>(p0:number,...r:string[]):"a";(...r:[any]):"b"}; const r=f(null! as any)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:{<T>(p0:number,...r:string[]):"a";(...r:[unknown]):"b"}|(<T>(p0:T,p1:void)=>"g"); const r=f(1)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:(<T>(p0:T,p1:void)=>"g")|{<T>(p0:number,...r:string[]):"a";(...r:[number]):"b"}; const r=f(null! as never)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:{<T>(p0:number,...r:string[]):"a";(p:unknown):"b"}|(<T>(p0:T,p1:void)=>"g"); const r=f(null! as never)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:(<T>(p0:T,p1:void)=>"g")|{<T>(p0:number,...r:string[]):"a";(p:unknown):"b"}; const r=f(null! as any)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:{<T>(p0:number,...r:string[]):"a";(...r:[any]):"b"}|(<T>(p0:T,p1:void)=>"g"); const r=f(null! as never)"#,
      r#""b" | "g""#,
    ),
    (
      r#"declare const f:{<T>(p0?:number,...r:any[]):"a";(p0:unknown,p1:unknown):"b"}|((p0:unknown,p1:void|string)=>"c"); const r=f(1)"#,
      r#""c" | "b""#,
    ),
    (
      r#"declare const f:{(...r:[void,...string[]]):"a";(p0:undefined,p1:unknown,...r:string[]):"b"}|(<T>(p0:undefined,p1:void)=>"c"); const r=f(undefined)"#,
      r#""b" | "c""#,
    ),
    (
      r#"declare const f:(<T>(p0:unknown,p1:number,...r:[void])=>"a"); const r=f("x",null! as any)"#,
      r#""a""#,
    ),
    (
      r#"declare const f:{<T>(...r:any[]):"a";(...r:(void|number)[]):"b"}|(<T>(p0:unknown)=>"c"); const r=f()"#,
      r#""b" | "c""#,
    ),
    (
      r#"declare const f:{():"a";(p0:unknown,p1?:string):"b"}|{(p0:any):"c";(p0:void|string,p1?:undefined):"d"}; const r=f(undefined)"#,
      r#""c" | "b""#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// TypeScript knows the keys of `Omit<T & { a: 1 }, "a">` before it knows `T`. So a type argument that excludes the other type leaves
/// an object without properties.
#[test]
fn test_alias_keys_of_omissions_of_excluded_types() {
  for (declarations, expected) in [
    (
      r#"interface A<T>{x:Omit<T & {a:1}, "a">}; declare const r:A<2> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{x:Omit<T & {a:1}, "a">}; declare const r:A<1> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={x:Omit<T & {a:1}, "a">}; declare const r:A<[1]> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{x:Omit<T & {a:1}, "a">}; declare const r:A<1|2> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{x:Omit<T & {a:1}, "a">}; declare const r:A<"x"> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{x:Omit<T & {a:1}, "a">}; declare const r:A<2> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={x:Omit<T & {a:1}, "a">}; declare const r:A<1[]> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{x:Omit<T & {a:1}, "a">}; declare const r:A<{a:1,b:2}> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={x:Omit<T & {a:1}, "a">}; declare const r:A<string> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<number> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:{p:Omit<T & {a:1}, "a">})=>void}; declare const r:A<{a:2}> extends A<{b:1}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:{p:[Omit<T & {a:1}, "a">]})=>void}; declare const r:A<{a:2}> extends A<1>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:{p:[Omit<T & {a:1}, "a">]})=>void}; declare const r:A<{a:string}> extends A<1[]>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<[1]> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:2}> extends A<1>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<number[]> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<{a:1,b:2}> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<{a:1,b:2}> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:2}> extends A<1|2>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():{p:Omit<T & {a:1}, "a">}}; declare const r:A<1[]> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={f():Omit<T & {a:1}, "a">}; declare const r:A<"x"> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:string}> extends A<{a:1,b:2}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:2}> extends A<1|2>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<{b:1}> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={f:(v:{p:Omit<T & {a:1}, "a">})=>void}; declare const r:A<{a:2}> extends A<{b:1}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={f():Omit<T & {a:1}, "a">}; declare const r:A<1[]> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:2}> extends A<{a:1,b:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<string> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<1[]> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:2}> extends A<string>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:2}> extends A<string>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:string}> extends A<string>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:string}> extends A<string>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<1|2> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:string}> extends A<1|2>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={f():Omit<T & {a:1}, "a">}; declare const r:A<[1]> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={f:(v:[Omit<T & {a:1}, "a">])=>void}; declare const r:A<{a:2}> extends A<"x">?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:2}> extends A<{b:1}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={x:[Omit<T & {a:1}, "a">]}; declare const r:A<number[]> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<"x"> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<1> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={f():Omit<T & {a:1}, "a">}; declare const r:A<[1]> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{x:Omit<T & {a:1}, "a">}; declare const r:A<[1]> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:string}> extends A<1[]>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:string}> extends A<number>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:string}> extends A<{b:1}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{x:{p:Omit<T & {a:1}, "a">}}; declare const r:A<2> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:[{p:Omit<T & {a:1}, "a">}])=>void}; declare const r:A<{a:string}> extends A<"x">?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:string}> extends A<1>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<2> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={x:Omit<T & {a:1}, "a">}; declare const r:A<2> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<number> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<2> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={x:{p:Omit<T & {a:1}, "a">}}; declare const r:A<{b:1}> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={x:Omit<T & {a:1}, "a">}; declare const r:A<{b:1}> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={f():Omit<T & {a:1}, "a">}; declare const r:A<{b:1}> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{x:Omit<T & {a:1}, "a">}; declare const r:A<1[]> extends A<{a:2}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<number[]> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f():Omit<T & {a:1}, "a">}; declare const r:A<[1]> extends A<{a:string}>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:{p:Omit<T & {a:1}, "a">})=>void}; declare const r:A<{a:2}> extends A<string>?1:2"#,
      "1",
    ),
    (
      r#"type A<T>={f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:string}> extends A<2>?1:2"#,
      "1",
    ),
    (
      r#"interface A<T>{f:(v:Omit<T & {a:1}, "a">)=>void}; declare const r:A<{a:2}> extends A<1[]>?1:2"#,
      "1",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}
/// `NoInfer` stops the inference for a type parameter, but a mapped type for it has the members of its type.
#[test]
fn test_alias_keys_of_lists_without_inference() {
  for (declarations, expected) in [
    (
      "declare function f<T>(x:Partial<T> & Readonly<NoInfer<Partial<T>>>):T; const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare function f<T>(x:Partial<T> & Readonly<NoInfer<T>>):T; const r=f([()=>true])",
      "(() => boolean)[]",
    ),
    (
      "declare function f<T>(x:Pick<T,keyof T> & Readonly<NoInfer<Partial<T>>>):T; const r=f([[()=>1]])",
      "(() => number)[][]",
    ),
    (
      "declare function f<T>(x:T & object & Readonly<NoInfer<T>>):T; const r=f([()=>true])",
      "[() => boolean]",
    ),
    (
      "declare function f<T>(x:Pick<T,keyof T> & Readonly<NoInfer<T>>):T; const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare function f<T>(x:Partial<T> & Readonly<NoInfer<Partial<T>>>):T; const r=f([{a:()=>1}])",
      "{ a: () => number; }[]",
    ),
    (
      "declare function f<T>(x:Pick<T,keyof T> & Readonly<NoInfer<Partial<T>>>):T; const r=f([()=>1])",
      "(() => number)[]",
    ),
    (
      "declare function f<T>(x:Partial<T> & Readonly<NoInfer<Partial<T>>>):T; const r=f([1,()=>1])",
      "(number | (() => number))[]",
    ),
    (
      "declare function f<T>(x:T & Readonly<NoInfer<T>>):T; const r=f([{a:()=>1}])",
      "[{ a: () => number; }]",
    ),
    (
      "declare function f<T>(x:T & Readonly<NoInfer<Partial<T>>>):T; const r=f([()=>1,()=>2])",
      "[() => number, () => number]",
    ),
    (
      "declare function f<T>(x:Pick<T,keyof T> & Readonly<NoInfer<Partial<T>>>):T; const r=f([{a:()=>1}])",
      "{ a: () => number; }[]",
    ),
    (
      "declare function f<T>(x:T & object & Readonly<NoInfer<T>>):T; const r=f([1,()=>1])",
      "[number, () => number]",
    ),
    (
      "declare function f<T>(x:T & object & Readonly<NoInfer<Partial<T>>>):T; const r=f([1,()=>1])",
      "[number, () => number]",
    ),
    (
      "declare function f<T>(x:T & Readonly<NoInfer<T>>):T; const r=f([()=>true])",
      "[() => boolean]",
    ),
    (
      "declare function f<T>(x:T & object & Readonly<NoInfer<Partial<T>>>):T; const r=f([()=>1,()=>2])",
      "[() => number, () => number]",
    ),
    (
      "declare function f<T>(x:T & Readonly<NoInfer<Partial<T>>>):T; const r=f([()=>1])",
      "[() => number]",
    ),
    (
      "declare function f<T>(x:T & Readonly<NoInfer<T>>):T; const r=f([()=>1])",
      "[() => number]",
    ),
    (
      "declare function f<T>(x:T & {} & Readonly<NoInfer<Partial<T>>>):T; const r=f([[()=>1]])",
      "[(() => number)[]]",
    ),
    (
      "declare function f<T>(x:Pick<T,keyof T> & Readonly<NoInfer<T>>):T; const r=f([{a:()=>1}])",
      "{ a: () => number; }[]",
    ),
    (
      "declare function f<T>(x:T & {} & Readonly<NoInfer<Partial<T>>>):T; const r=f([()=>1])",
      "[() => number]",
    ),
    (
      "declare function f<T>(x:T & object & Readonly<NoInfer<Partial<T>>>):T; const r=f([[()=>1]])",
      "[(() => number)[]]",
    ),
    (
      "declare function f<T>(x:Required<T> & Readonly<NoInfer<T>>):T; const r=f([[()=>1]])",
      "(() => number)[][]",
    ),
    (
      "declare function f<const T>(x:T & object | Readonly<NoInfer<[T]>>):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => number; }",
    ),
    (
      "declare function f<T>(x:readonly T[] | Readonly<NoInfer<[T]>>):T; const r=f([()=>1])",
      "() => number",
    ),
    (
      "declare function f<T>(x:T | Readonly<NoInfer<T[]>>):T; const r=f([1,()=>1])",
      "number | (() => number)",
    ),
    (
      "declare function f<T>(x:[T,T] | Readonly<NoInfer<[T]>>):T; const r=f([()=>1])",
      "() => number",
    ),
    (
      "declare function f<T>(x:[T,T] | Readonly<NoInfer<T[]>>):T; const r=f([[()=>1]])",
      "(() => number)[]",
    ),
    (
      "declare function f<const T>(x:T & object | Readonly<NoInfer<[T]>>):T; const r=f([1,()=>1])",
      "readonly [1, () => number]",
    ),
    (
      "declare function f<const T>(x:T & {} | Readonly<NoInfer<T[]>>):T; const r=f([[()=>1]])",
      "readonly [() => number]",
    ),
    (
      "declare function f<T>(x:T & object | Readonly<NoInfer<T[]>>):T; const r=f([{a:()=>1}])",
      "{ a: () => number; }",
    ),
    (
      "declare function f<const T>(x:(()=>T)[] | Readonly<NoInfer<[T]>>):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => number; }",
    ),
    (
      "declare function f<const T>(x:T | Readonly<NoInfer<[T]>>):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => number; }",
    ),
    (
      "declare function f<const T>(x:T[] | Readonly<NoInfer<[T]>>):T; const r=f([[()=>1]])",
      "readonly [() => number]",
    ),
    (
      "declare function f<const T>(x:T | Readonly<NoInfer<[T]>>):T; const r=f([[()=>1]])",
      "readonly [() => number]",
    ),
    (
      "declare function f<T>(x:T|(()=>T) | Readonly<NoInfer<T[]>>):T; const r=f([()=>1])",
      "() => number",
    ),
    (
      "declare function f<T>(x:NoInfer<T> | Readonly<NoInfer<[T]>>):T; const r=f([[()=>1]])",
      "(() => number)[]",
    ),
    (
      "declare function f<const T>(x:T & object | Readonly<NoInfer<T[]>>):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => number; }",
    ),
    (
      "declare function f<const T>(x:readonly T[] | Readonly<NoInfer<T[]>>):T; const r=f([[()=>1]])",
      "readonly [() => number]",
    ),
    (
      "declare function f<const T>(x:T[] | Readonly<NoInfer<[T]>>):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => number; }",
    ),
    (
      "declare function f<T>(x:T & {} | Readonly<NoInfer<[T]>>):T; const r=f([[()=>1]])",
      "(() => number)[]",
    ),
    (
      "declare function f<T>(x:T[] | Readonly<NoInfer<[T]>>):T; const r=f([{a:()=>1}])",
      "{ a: () => number; }",
    ),
    (
      "declare function f<const T>(x:T & object | Readonly<NoInfer<[T]>>):T; const r=f([()=>1,()=>2])",
      "readonly [() => number, () => number]",
    ),
    (
      "declare function f<const T>(x:NoInfer<T> | Readonly<NoInfer<T[]>>):T; const r=f([()=>1])",
      "() => number",
    ),
    (
      "declare function f<const T>(x:[T,T] | Readonly<NoInfer<[T]>>):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => number; }",
    ),
    (
      "declare function f<const T>(x:(()=>T)[] | Readonly<NoInfer<[T]>>):T; const r=f([[()=>1]])",
      "readonly [() => number]",
    ),
    (
      "declare function f<const T>(x:NoInfer<T> | Readonly<NoInfer<[T]>>):T; const r=f([()=>1,()=>2])",
      "unknown",
    ),
    (
      "declare function f<const T>(x:readonly T[] | Readonly<NoInfer<T[]>>):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => number; }",
    ),
    (
      "declare function f<const T>(x:T|T[] | Readonly<NoInfer<[T]>>):T; const r=f([[()=>1]])",
      "readonly [() => number]",
    ),
    (
      "declare function f<T>(x:T | Readonly<NoInfer<[T]>>):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<const T>(x:NoInfer<T> | Readonly<NoInfer<[T]>>):T; const r=f([1,()=>1])",
      "unknown",
    ),
    (
      "declare function f<T>(x:T|(()=>T) | Readonly<NoInfer<[T]>>):T; const r=f([{a:()=>1}])",
      "{ a: () => number; }",
    ),
    (
      "declare function f<T>(x:T & {} | Readonly<NoInfer<[T]>>):T; const r=f([()=>1])",
      "() => number",
    ),
    (
      "declare function f<T>(x:NoInfer<T> | Readonly<NoInfer<[T]>>):T; const r=f([()=>true])",
      "() => boolean",
    ),
    (
      "declare function f<T>(x:T|(()=>T) | Readonly<NoInfer<[T]>>):T; const r=f([[()=>1]])",
      "(() => number)[]",
    ),
    (
      "declare function f<T>(x:[T,T] | Readonly<NoInfer<[T]>>):T; const r=f([[()=>1]])",
      "(() => number)[]",
    ),
    (
      "declare function f<const T>(x:[T,T] | Readonly<NoInfer<T[]>>):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => number; }",
    ),
    (
      "declare function f<const T>(x:NoInfer<T> | Readonly<NoInfer<T[]>>):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => number; }",
    ),
    (
      "declare function f<const T>(x:readonly T[] | Readonly<NoInfer<[T]>>):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => number; }",
    ),
    (
      "declare function f<const T>(x:T | Readonly<NoInfer<T[]>>):T; const r=f([1,()=>1])",
      "1 | (() => number)",
    ),
    (
      "declare function f<const T>(x:[T,T] | Readonly<NoInfer<[T]>>):T; const r=f([[()=>1]])",
      "readonly [() => number]",
    ),
    (
      "declare function f<const T>(x:T|(()=>T) | Readonly<NoInfer<[T]>>):T; const r=f([()=>true])",
      "() => boolean",
    ),
    (
      "declare function f<const T>(x:T | Readonly<NoInfer<[T]>>):T; const r=f([()=>1])",
      "() => number",
    ),
    (
      "declare function f<T>(x:T|(()=>T) | Readonly<NoInfer<[T]>>):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<const T>(x:T|(()=>T) | Readonly<NoInfer<[T]>>):T; const r=f([1,()=>1])",
      "readonly [1, () => 1]",
    ),
    (
      "declare function f<T>(x:[T,T] | Readonly<NoInfer<[T]>>):T; const r=f([()=>true])",
      "() => boolean",
    ),
    (
      "declare function f<T>(x:T | Readonly<NoInfer<[T]>>):T; const r=f([()=>true])",
      "() => boolean",
    ),
    (
      "declare function f<const T>(x:T|(()=>T) | Readonly<NoInfer<T[]>>):T; const r=f([[()=>1]])",
      "readonly [() => number]",
    ),
    (
      "declare function f<const T>(x:[T] | Readonly<NoInfer<T[]>>):T; const r=f([1,()=>1])",
      "1 | (() => number)",
    ),
    (
      "declare function f<const T>(x:[T,T] | Readonly<NoInfer<[T]>>):T; const r=f([()=>1])",
      "() => number",
    ),
    (
      "declare function f<T>(x:readonly T[] | Readonly<NoInfer<T[]>>):T; const r=f([[()=>1]])",
      "(() => number)[]",
    ),
    (
      "declare function f<const T>(x:T|T[] | Readonly<NoInfer<[T]>>):T; const r=f([{a:()=>1}])",
      "{ readonly a: () => number; }",
    ),
    (
      "declare function f<T>(x:T & {} | Readonly<NoInfer<T[]>>):T; const r=f([()=>true])",
      "() => boolean",
    ),
    (
      "declare function f<const T>(x:T|(()=>T) & Readonly<NoInfer<[T]>>):T; const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<T>(x:T|(()=>T) & Readonly<NoInfer<[T]>>):T; const r=f([1,()=>1])",
      "[number, () => 1]",
    ),
    (
      "declare function f<const T>(x:T|(()=>T) & Readonly<NoInfer<[T]>>):T; const r=f([1,()=>1])",
      "readonly [1, () => 1]",
    ),
    (
      "declare function f<T>(x:T|(()=>T) & Readonly<NoInfer<[T]>>):T; const r=f([()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<T extends object>(x:()=>((NoInfer<T>) & (Readonly<T>))):T; const r=f(()=>[()=>1])",
      "[() => number]",
    ),
    (
      "declare function f<T>(x:()=>((Required<T>) | (()=>T) | (NoInfer<Pick<T,keyof T>>))):T; const r=f(()=>[[1,()=>()=>1],()=>1,()=>-1])",
      "[(number | (() => () => 1))[], () => 1, () => -1]",
    ),
    (
      "declare function f<const T>(x:({a:()=>unknown[]}) | ((T[]) | (NoInfer<Required<T>>) & (readonly T[]))):[T]; const r=f({a:()=>[[()=>1n,()=>()=>1n],()=>()=>1]})",
      "[unknown]",
    ),
    (
      "declare function f<T>(x:()=>()=>((Readonly<Readonly<Pick<T,keyof T>>>) | (NoInfer<T>))):T; const r=f(()=>()=>[()=>`a`])",
      r#"[() => "a"]"#,
    ),
    (
      "declare function f<const T>(x:{a:((unknown[]) & (Partial<NoInfer<T>>))}):T; const r=f({a:[true,{a:1n}]})",
      "unknown",
    ),
    (
      r#"declare function f<T extends unknown[]|readonly unknown[]>(x:{a:((NoInfer<T>) | (Required<T>))}):T; const r=f({a:[()=>true,()=>"a"]})"#,
      r#"[() => true, () => "a"]"#,
    ),
    (
      "declare function f<const T extends readonly any[]>(x:{a:()=>((NoInfer<T>) | (NoInfer<Partial<T>>) | (Pick<T,keyof T>))}):T; const r=f({a:()=>[()=>({x:true})]})",
      "readonly [() => { x: boolean; }]",
    ),
    (
      "declare function f<const T>(x:{a:(((Readonly<NoInfer<T>>) & (Partial<Readonly<T>>)))[]}):T; const r=f({a:[[-1]]})",
      "readonly [-1]",
    ),
    (
      "declare function f<T extends object>(x:{a:((Pick<T,keyof T>) | (unknown[]) | (NoInfer<T>)),b:number}):T; const r=f({a:[[[{a:()=>1}]],()=>-1],b:1})",
      "((() => -1) | { a: () => 1; }[][])[]",
    ),
    (
      "declare function f<const T>(x:{a:{b:Readonly<NoInfer<[T]>>}}):T; const r=f({a:{b:[(k:number)=>true]}})",
      "(k: number) => boolean",
    ),
    (
      "declare function f<const T>(x:({a:()=>((Partial<Partial<T>>) | (T) | ((()=>number)[]))}) & ((object) | (object) & (Pick<NoInfer<Required<T>>,keyof T>))):[T]; const r=f({a:()=>[()=>`a`,(k:number)=>`a`]})",
      r#"[[() => string, (k: number) => "a"]]"#,
    ),
    (
      "declare function f<const T>(x:(()=>((T[]) | (NoInfer<Required<readonly T[]>>) & (Readonly<T>)))[]):T; const r=f([()=>[[{a:()=>1},(k:number)=>1]]])",
      "readonly [{ readonly a: () => 1; }, (k: number) => 1]",
    ),
    (
      r#"declare function f<T>(x:()=>()=>((NoInfer<T>) & (any[]) | ((()=>number)[]))):T; const r=f(()=>()=>[()=>`a`,(k:number)=>"a"])"#,
      "unknown",
    ),
    (
      "declare function f<const T extends {}>(x:()=>((NoInfer<T>) & (any[]))):[T]; const r=f(()=>[{a(){return 1n}}])",
      "[{}]",
    ),
    (
      "declare function f<T,U>(p0:({a:T}) & (Readonly<NoInfer<[T]>>) | (unknown),p1:((()=>T)[]) | (Partial<Required<Partial<T>>>)):[T]; const r=f([()=>1n,{a:-1},{a:true}],{a:1})",
      "[{ a: number; }]",
    ),
    (
      "declare function f<const T extends object>(p0:((()=>T)[]) & (NoInfer<T>) | (Required<T>),p1:({}) | (unknown)):T; const r=f([(k:number)=>`a`,{a:()=>true}],[[[1]]])",
      "object",
    ),
    (
      "declare function f<T>(p0:(NoInfer<Partial<T>>) | (Readonly<T[]>) | (Required<T>),p1:((()=>number)[]) & (object) | ({})):[T]; const r=f([true],[(k:number)=>1])",
      "[boolean]",
    ),
    (
      "declare function f<const T extends any[]|readonly any[]>(p0:(Partial<Pick<T,keyof T>>) | (NoInfer<T>),p1:object):T; const r=f([{a:()=>true}],[()=>()=>-1])",
      "[{ readonly a: () => true; }]",
    ),
    (
      r#"declare function f<T extends [unknown,...unknown[]]>(p0:(NoInfer<T>) & (Required<[T]>) | (Readonly<Readonly<Pick<T,keyof T>>>),p1:(Required<T>) | (Required<T>) & (Iterable<T>)):T; const r=f([{a:1}],[[{a:"a"}]])"#,
      "[unknown, ...unknown[]]",
    ),
    (
      r#"declare function f<T>(p0:(NoInfer<[T]>) & (Partial<T>) | (Required<T>),p1:([T,T]) | (()=>T) | (T[])):T; const r=f([()=>1n],[()=>()=>"a",-1])"#,
      r#"number | (() => () => "a")"#,
    ),
    (
      "declare function f<T extends readonly unknown[]>(...r:(NoInfer<T>)[]):[T]; const r=f([[()=>`a`,()=>()=>1]],[{a:-1}])",
      "[readonly unknown[]]",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A list in an object, or one that a function returns, has the same rules as one that is an argument itself.
#[test]
fn test_alias_keys_of_lists_in_objects_and_results() {
  for (declarations, expected) in [
    // The signatures of two places are a single one, whose result has no type that another one contains.
    (
      "declare function f<T extends unknown[]|readonly unknown[]>(x:((()=>Required<T>)[]) | ((()=>T)[])):T; const r=f([()=>[[()=>1],()=>1n,()=>`a`]])",
      "((() => 1)[] | (() => bigint) | (() => string))[]",
    ),
    (
      "declare function f<T>(x:{a:Required<T>}):T; const r=f({a:[1,2]})",
      "[number, number]",
    ),
    (
      r#"declare function f<T>(x:{a:Partial<T>}):T; const r=f({a:["a"]})"#,
      "[string]",
    ),
    (
      "declare function f<const T>(x:{a:Readonly<T>}):T; const r=f({a:[()=>1,()=>2]})",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<const T>(x:{a:Pick<T,keyof T>}):T; const r=f({a:[{a:1}]})",
      "readonly [{ readonly a: 1; }]",
    ),
    (
      r#"declare function f<const T>(x:{a:Pick<T,keyof T>}):T; const r=f({a:[()=>"a"]})"#,
      "readonly [() => string]",
    ),
    (
      "declare function f<T>(x:{a:Partial<T>}):T; const r=f({a:[1,2]})",
      "[number, number]",
    ),
    (
      r#"declare function f<const T>(x:{a:Partial<T>}):T; const r=f({a:["a"]})"#,
      r#"readonly ["a"]"#,
    ),
    (
      "declare function f<const T>(x:{a:Required<T>}):T; const r=f({a:[()=>true]})",
      "readonly [() => true]",
    ),
    (
      "declare function f<T>(x:{a:Readonly<T>}):T; const r=f({a:[()=>1]})",
      "[() => 1]",
    ),
    (
      "declare function f<const T>(x:{a:Required<T>}):T; const r=f({a:[[()=>1]]})",
      "readonly [readonly [() => 1]]",
    ),
    (
      "declare function f<const T>(x:{a:Required<T>}):T; const r=f({a:[()=>1,()=>2]})",
      "readonly [() => 1, () => 2]",
    ),
    (
      r#"declare function f<T>(x:{a:Readonly<T>}):T; const r=f({a:["a"]})"#,
      "[string]",
    ),
    (
      "declare function f<T>(x:{a:Required<T>}):T; const r=f({a:[()=>1,()=>2]})",
      "[() => 1, () => 2]",
    ),
    (
      "declare function f<const T>(x:{a:Readonly<T>}):T; const r=f({a:[()=>[1]]})",
      "readonly [() => number[]]",
    ),
    (
      "declare function f<T>(x:{a:Readonly<T>}):T; const r=f({a:[1,2]})",
      "[number, number]",
    ),
    (
      "declare function f<const T>(x:{a:Required<T>}):T; const r=f({a:[{a:1}]})",
      "readonly [{ readonly a: 1; }]",
    ),
    (
      r#"declare function f<const T>(x:{a:Required<T>}):T; const r=f({a:["a"]})"#,
      r#"readonly ["a"]"#,
    ),
    (
      "declare function f<const T>(x:{a:Partial<T>}):T; const r=f({a:[()=>({a:1})]})",
      "readonly [() => { a: number; }]",
    ),
    (
      "declare function f<T>(x:{a:Partial<T>}):T; const r=f({a:[true]})",
      "[boolean]",
    ),
    (
      "declare function f<const T>(x:{a:Readonly<T>}):T; const r=f({a:[[()=>1]]})",
      "readonly [readonly [() => 1]]",
    ),
    (
      "declare function f<T>(x:{a:Required<T>}):T; const r=f({a:[[()=>1]]})",
      "[(() => 1)[]]",
    ),
    (
      "declare function f<const T>(x:{a:Partial<T>}):T; const r=f({a:[()=>1,()=>2]})",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<const T>(x:{a:Required<T>}):T; const r=f({a:[{a:()=>1}]})",
      "readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare function f<const T>(x:{a:Readonly<T>}):T; const r=f({a:[{a:1}]})",
      "readonly [{ readonly a: 1; }]",
    ),
    (
      "declare function f<const T>(x:{a:Required<T>}):T; const r=f({a:[1,()=>1]})",
      "readonly [1, () => 1]",
    ),
    (
      "declare function f<const T>(x:{a:Partial<T>}):T; const r=f({a:[()=>[1]]})",
      "readonly [() => number[]]",
    ),
    (
      "declare function f<const T>(x:{a:Readonly<T>}):T; const r=f({a:[1,2]})",
      "readonly [1, 2]",
    ),
    (
      "declare function f<const T>(x:{a:Required<T>}):T; const r=f({a:[()=>({a:1})]})",
      "readonly [() => { a: number; }]",
    ),
    (
      "declare function f<const T>(x:{a:Required<T>}):T; const r=f({a:[()=>1]})",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:{a:Pick<T,keyof T>}):T; const r=f({a:[()=>({a:1})]})",
      "readonly [() => { a: number; }]",
    ),
    (
      "declare function f<const T>(x:{a:Required<T>}):T; const r=f({a:[1]})",
      "readonly [1]",
    ),
    (
      "declare function f<T>(x:{a:Readonly<T>}):T; const r=f({a:[{a:1}]})",
      "[{ a: number; }]",
    ),
    (
      r#"declare function f<const T>(x:{a:Required<T>}):T; const r=f({a:[()=>"a"]})"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare function f<const T>(x:{a:Partial<T>}):T; const r=f({a:[()=>true]})",
      "readonly [() => true]",
    ),
    (
      "declare function f<T>(x:()=>Readonly<T>):T; const r=f(()=>[1])",
      "[number]",
    ),
    (
      "declare function f<T>(x:()=>Required<T>):T; const r=f(()=>[()=>({a:1})])",
      "[() => { a: number; }]",
    ),
    (
      r#"declare function f<const T>(x:()=>Partial<T>):T; const r=f(()=>[()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare function f<T>(x:()=>Required<T>):T; const r=f(()=>[1,()=>1])",
      "[number, () => 1]",
    ),
    (
      r#"declare function f<T>(x:()=>Readonly<T>):T; const r=f(()=>["a"])"#,
      "[string]",
    ),
    (
      "declare function f<T>(x:()=>Partial<T>):T; const r=f(()=>[()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<T>(x:()=>Partial<T>):T; const r=f(()=>[true])",
      "[boolean]",
    ),
    (
      "declare function f<const T>(x:()=>Required<T>):T; const r=f(()=>[{a:()=>1}])",
      "readonly [{ readonly a: () => 1; }]",
    ),
    (
      r#"declare function f<T>(x:()=>Pick<T,keyof T>):T; const r=f(()=>[()=>"a"])"#,
      r#"(() => "a")[]"#,
    ),
    (
      "declare function f<T>(x:()=>Readonly<T>):T; const r=f(()=>[()=>({a:1})])",
      "[() => { a: number; }]",
    ),
    (
      "declare function f<T>(x:()=>Partial<T>):T; const r=f(()=>[1,2])",
      "[number, number]",
    ),
    (
      "declare function f<const T>(x:()=>Readonly<T>):T; const r=f(()=>[1,()=>1])",
      "readonly [1, () => 1]",
    ),
    (
      "declare function f<const T>(x:()=>Pick<T,keyof T>):T; const r=f(()=>[()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<T>(x:()=>Readonly<T>):T; const r=f(()=>[()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<T>(x:()=>Required<T>):T; const r=f(()=>[1])",
      "[number]",
    ),
    (
      "declare function f<const T>(x:()=>Required<T>):T; const r=f(()=>[()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<T>(x:()=>Partial<T>):T; const r=f(()=>[()=>true])",
      "[() => true]",
    ),
    (
      "declare function f<T>(x:()=>Partial<T>):T; const r=f(()=>[()=>[1]])",
      "[() => number[]]",
    ),
    (
      "declare function f<T>(x:()=>Required<T>):T; const r=f(()=>[()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<const T>(x:()=>Readonly<T>):T; const r=f(()=>[[()=>1]])",
      "readonly [readonly [() => 1]]",
    ),
    (
      "declare function f<const T>(x:()=>Pick<T,keyof T>):T; const r=f(()=>[{a:()=>1}])",
      "readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare function f<T>(x:()=>Required<T>):T; const r=f(()=>[{a:1}])",
      "[{ a: number; }]",
    ),
    (
      "declare function f<const T>(x:()=>Partial<T>):T; const r=f(()=>[()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<T>(x:()=>Readonly<T>):T; const r=f(()=>[[()=>1]])",
      "[(() => 1)[]]",
    ),
    (
      "declare function f<T>(x:()=>Readonly<T>):T; const r=f(()=>[()=>1,()=>2])",
      "[() => 1, () => 2]",
    ),
    (
      r#"declare function f<const T>(x:()=>Pick<T,keyof T>):T; const r=f(()=>[()=>"a"])"#,
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare function f<T>(x:()=>Readonly<T>):T; const r=f(()=>[1,2])",
      "[number, number]",
    ),
    (
      r#"declare function f<T>(x:()=>Required<T>):T; const r=f(()=>[()=>"a"])"#,
      r#"[() => "a"]"#,
    ),
    (
      "declare function f<const T>(x:()=>T & object):T; const r=f(()=>[()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<const T>(x:()=>T|(()=>T)):T; const r=f(()=>[()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<const T>(x:()=>T & {}):T; const r=f(()=>[()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<const T>(x:()=>T):T; const r=f(()=>[()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<const T>(x:{a:T & object}):T; const r=f({a:[1,()=>1]})",
      "readonly [1, () => number]",
    ),
    (
      "declare function f<const T extends readonly unknown[]>(x:T & object):T; const r=f([{a(){return 1}}])",
      "readonly [{ readonly a: () => number; }]",
    ),
    (
      "declare function f<const T>(x:{a:T & object}):T; const r=f({a:[()=>1]})",
      "readonly [() => number]",
    ),
    (
      "declare function f<const T>(x:{a:T & object}):T; const r=f({a:[{a:()=>1}]})",
      "readonly [{ readonly a: () => number; }]",
    ),
    (
      "declare function f<const T>(x:{a:T & object}):T; const r=f({a:[[()=>1]]})",
      "readonly [readonly [() => number]]",
    ),
    (
      "declare function f<const T>(x:{a:T & object}):T; const r=f({a:[()=>true]})",
      "readonly [() => boolean]",
    ),
    (
      r#"declare function f<const T>(x:{a:T & object}):T; const r=f({a:[()=>"a"]})"#,
      "readonly [() => string]",
    ),
    (
      "declare function f<const T>(x:T & object):T; const r=f([{a(){return 1}}])",
      "readonly [{ readonly a: () => number; }]",
    ),
    (
      "declare function f<const T>(x:{a:T & object}):T; const r=f({a:[()=>1,()=>2]})",
      "readonly [() => number, () => number]",
    ),
    (
      r#"declare function f<T extends any[]|readonly any[]>(x:()=>()=>Readonly<T>):T; const r=f(()=>()=>[()=>"a",{a:()=>[1]},1])"#,
      r#"[() => "a", { a: () => number[]; }, number]"#,
    ),
    (
      "declare function f<const T extends {}>(x:(()=>()=>(({}) | ([T,T]))) & (object)):T; const r=f(()=>()=>[()=>()=>[1n]])",
      "{}",
    ),
    (
      "declare function f<T extends object>(x:{a:{b:Readonly<T>}}):T; const r=f({a:{b:[()=>`a`]}})",
      r#"[() => "a"]"#,
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:{a:Readonly<T>}):T; const r=f({a:[()=>1n]})",
      "[() => 1n]",
    ),
    (
      "declare function f<T>(x:{a:((Readonly<T>) | (unknown[]))}):T; const r=f({a:[`a`,()=>1n]})",
      "[string, () => 1n]",
    ),
    (
      "declare function f<const T extends any[]|readonly any[]>(x:(()=>((Readonly<Readonly<T>>) & (Required<T>) & (unknown[])))[]):[T]; const r=f([()=>[(k:number)=>1,[()=>1n,()=>()=>true,{a:{a:`a`}}],()=>1]])",
      r#"[[(k: number) => number, readonly [() => bigint, () => () => boolean, { readonly a: { readonly a: "a"; }; }], () => number]]"#,
    ),
    (
      r#"declare function f<const T extends unknown[]>(x:((object) | (Readonly<T>) & ((()=>number)[]))):[T]; const r=f([()=>()=>-1,()=>1,"a"])"#,
      r#"[[() => () => -1, () => number, "a"]]"#,
    ),
    (
      "declare function f<const T extends object>(x:{a:Readonly<T>}):T; const r=f({a:[()=>`a`]})",
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare function f<const T>(x:(()=>()=>(()=>number)[]) | (T)):T; const r=f(()=>()=>[()=>-1,()=>`a`])",
      "() => () => ((() => number) | (() => string))[]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:{a:{b:((NoInfer<Partial<Partial<T>>>) | (Required<T>) | (T[]))}}):T; const r=f({a:{b:[()=>true,1,()=>1]}})",
      "unknown[]",
    ),
    (
      "declare function f<T>(x:()=>Readonly<Partial<T>>):T; const r=f(()=>[{a:`a`}])",
      "[{ a: string; }]",
    ),
    (
      "declare function f<T extends {}>(x:{a:((Partial<T>) | (Iterable<T>))}):T; const r=f({a:[()=>()=>1n]})",
      "() => () => 1n",
    ),
    (
      "declare function f<const T>(x:(()=>()=>Required<T>) | (Required<Required<T>>)):T; const r=f(()=>()=>[()=>-1,()=>-1,()=>-1])",
      "readonly [() => -1, () => -1, () => -1]",
    ),
    (
      r#"declare function f<T extends any[]|readonly any[]>(x:()=>Readonly<T>):[T]; const r=f(()=>[()=>"a"])"#,
      r#"[[() => "a"]]"#,
    ),
    (
      r#"declare function f<T extends readonly any[]>(x:()=>Partial<Partial<T>>):T; const r=f(()=>[()=>"a"])"#,
      r#"[() => "a"]"#,
    ),
    (
      "declare function f<T extends unknown[]|readonly unknown[]>(x:{a:(((Readonly<T>) | ({a:T}) & (Iterable<T>)))[]}):T; const r=f({a:[[{a:()=>[true]}]]})",
      "readonly unknown[] | unknown[]",
    ),
    (
      "declare function f<const T>(x:()=>((()=>T) | (NoInfer<T>) | (Readonly<[T]>))):T; const r=f(()=>[(k:number)=>`a`,-1,[1]])",
      "unknown",
    ),
    (
      "declare function f<const T extends any[]|readonly any[]>(x:(()=>((any[]) | (Required<T>)))[]):T; const r=f([()=>[{a:()=>1}]])",
      "[{ readonly a: () => 1; }]",
    ),
    (
      "declare function f<T extends object>(x:{a:((Pick<T,keyof T>) | (unknown[]) | (NoInfer<T>)),b:number}):T; const r=f({a:[[[{a:()=>1}]],()=>-1],b:1})",
      "((() => -1) | { a: () => 1; }[][])[]",
    ),
    (
      "declare function f<T>(x:()=>()=>((Readonly<Readonly<Pick<T,keyof T>>>) | (NoInfer<T>))):T; const r=f(()=>()=>[()=>`a`])",
      r#"[() => "a"]"#,
    ),
    (
      r#"declare function f<const T>(x:{a:Required<T>}):T; const r=f({a:[[()=>"a",()=>1],{a:()=>-1},()=>1]})"#,
      r#"readonly [readonly [() => "a", () => 1], { readonly a: () => -1; }, () => 1]"#,
    ),
    (
      "declare function f<const T extends readonly any[]>(x:{a:()=>Required<T>}):T; const r=f({a:()=>[()=>1,()=>true,()=>-1]})",
      "readonly [() => 1, () => true, () => -1]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:{a:{b:Readonly<T>}}):[T]; const r=f({a:{b:[()=>-1,()=>()=>-1]}})",
      "[unknown[]]",
    ),
    (
      "declare function f<T>(x:{a:Required<T>}):T; const r=f({a:[[()=>`a`,[-1,()=>({x:1}),()=>1]]]})",
      r#"[((() => "a") | (number | (() => { x: number; }) | (() => number))[])[]]"#,
    ),
    (
      "declare function f<const T extends unknown[]|readonly unknown[]>(x:((Iterable<T>) | (Readonly<T>))):T; const r=f([`a`])",
      "readonly unknown[] | unknown[]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:{a:((Readonly<T>) | (T[]))}):T; const r=f({a:[{a:()=>-1},()=>1]})",
      "readonly unknown[]",
    ),
    (
      "declare function f<const T extends {}>(x:()=>()=>Readonly<T>):T; const r=f(()=>()=>[()=>1])",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T>(x:{a:()=>((Required<T>) | ([T]) | (Partial<T>))}):T; const r=f({a:()=>()=>`a`})",
      "unknown",
    ),
    (
      "declare function f<T extends readonly unknown[]>(x:({a:{b:Required<T>}}) | (({}) | (Iterable<T>))):T; const r=f({a:{b:[()=>1,1,[()=>1n]]}})",
      "[() => 1, number, (() => 1n)[]]",
    ),
    (
      "declare function f<const T>(x:{a:((unknown[]) & (Partial<NoInfer<T>>))}):T; const r=f({a:[true,{a:1n}]})",
      "unknown",
    ),
    (
      "declare function f<T>(x:(((()=>T)[]) | (unknown))):T; const r=f([()=>()=>true,()=>1])",
      "unknown",
    ),
    (
      "declare function f<const T extends {}>(x:{a:()=>NoInfer<T>}):T; const r=f({a:()=>1n})",
      "{}",
    ),
    (
      "declare function f<const T>(x:{a:(((T) | (unknown) | (NoInfer<T>)))[]}):T; const r=f({a:[[[()=>-1]]]})",
      "unknown",
    ),
    (
      "declare function f<const T extends any[]|readonly any[]>(x:{a:(((T) & (object)))[]}):T; const r=f({a:[[()=>({x:1}),1,()=>`a`]]})",
      r#"[() => { x: number; }, 1, () => "a"]"#,
    ),
    (
      "declare function f<const T>(x:()=>((Partial<Pick<Readonly<T>,keyof T>>) & (NoInfer<T>) | (Pick<T,keyof T>))):T; const r=f(()=>[()=>1,{a:true}])",
      "readonly [() => 1, { readonly a: true; }]",
    ),
    (
      "declare function f<const T extends [unknown,...unknown[]]>(x:{a:()=>((T) & (Pick<T,keyof T>))}):[T]; const r=f({a:()=>[{a:()=>true},{a:1},()=>()=>[1]]})",
      "[[{ readonly a: () => true; }, { readonly a: 1; }, () => () => number[]]]",
    ),
    (
      "declare function f<T extends {}>(x:{a:Pick<T,keyof T>}):T; const r=f({a:[()=>1n]})",
      "(() => 1n)[]",
    ),
    (
      "declare function f<T extends unknown[]|readonly unknown[]>(x:((Required<T>) & (any[]))):T; const r=f([(k:number)=>`a`])",
      r#"((k: number) => "a")[]"#,
    ),
    (
      "declare function f<T>(x:{a:((any[]) & (Partial<Partial<T>>) & (object))}):T; const r=f({a:[()=>true]})",
      "(() => true)[]",
    ),
    (
      "declare function f<const T>(x:{a:{b:((T) & (Partial<T>))}}):T; const r=f({a:{b:[(k:number)=>`a`]}})",
      "readonly [(k: number) => string]",
    ),
    (
      r#"declare function f<const T extends [unknown,...unknown[]]>(x:{a:(((T) & (NoInfer<T>)))[]}):T; const r=f({a:[[{a(){return "a"}}]]})"#,
      r#"[{ readonly a: () => "a"; }]"#,
    ),
    (
      r#"declare function f<const T extends object>(x:()=>((readonly unknown[]) & (Required<T>))):T; const r=f(()=>[-1,()=>`a`,()=>()=>"a"])"#,
      r#"readonly [-1, () => "a", () => () => "a"]"#,
    ),
    (
      "declare function f<const T extends {}>(x:{a:()=>Pick<NoInfer<T>,keyof T>}):T; const r=f({a:()=>[()=>1]})",
      "readonly [() => 1]",
    ),
    (
      "declare function f<const T extends [unknown,...unknown[]]>(x:()=>((any[]) & (Partial<T>))):T; const r=f(()=>[(k:number)=>1,()=>1n])",
      "[(k: number) => 1, () => 1n]",
    ),
    (
      "declare function f<T>(x:()=>()=>((Readonly<T>) | (Iterable<T>))):T; const r=f(()=>()=>[()=>-1,1])",
      "number | (() => -1)",
    ),
    (
      "declare function f<T>(x:({a:{b:[T,T]}}) | ((Required<T>) & (object))):T; const r=f({a:{b:[(k:number)=>1,()=>-1,[()=>()=>1]]}})",
      "{ a: { b: [(k: number) => 1, () => -1, (() => () => 1)[]]; }; }",
    ),
    (
      "declare function f<T extends unknown[]|readonly unknown[]>(x:()=>()=>Readonly<T>):[T]; const r=f(()=>()=>[{a:1n}])",
      "[[{ a: bigint; }]]",
    ),
    (
      "declare function f<T extends object>(x:{a:((any[]) | (Readonly<T>)),b:number}):T; const r=f({a:[()=>({x:true}),()=>()=>-1],b:1})",
      "[() => { x: boolean; }, () => () => -1]",
    ),
    (
      r#"declare function f<const T extends object>(x:({a:()=>{}}) & (Readonly<T>)):T; const r=f({a:()=>[()=>"a"]})"#,
      r#"{ a: () => (() => "a")[]; }"#,
    ),
    (
      "declare function f<T extends readonly any[]>(x:{a:((Readonly<T>) | ((()=>number)[])),b:number}):T; const r=f({a:[1],b:1})",
      "[number]",
    ),
    (
      "declare function f<const T extends {}>(x:{a:(Required<Partial<Readonly<T>>>)[]}):T; const r=f({a:[[[()=>1n,()=>1]]]})",
      "readonly [readonly [() => 1n, () => 1]]",
    ),
    (
      "declare function f<T extends object>(x:((()=>((Pick<T,keyof T>) & ({})))[]) | ((NoInfer<T>) & (Readonly<Required<T>>) | (any[]))):T; const r=f([()=>[{a:()=>true},{a:{a:1}}]])",
      "[() => ({ a: () => true; } | { a: { a: number; }; })[]]",
    ),
    (
      "declare function f<T extends unknown[]>(x:{a:()=>((Required<[T]>) | (Pick<T,keyof T>))}):[T]; const r=f({a:()=>[1n]})",
      "[unknown[]]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:()=>Partial<T>):T; const r=f(()=>[()=>()=>1])",
      "[() => () => 1]",
    ),
    (
      r#"declare function f<const T>(x:{a:()=>((Partial<T>) | ([T]))}):T; const r=f({a:()=>[()=>`a`,()=>"a"]})"#,
      r#"[() => "a", () => "a"]"#,
    ),
    (
      "declare function f<const T>(x:{a:Partial<T>}):T; const r=f({a:[{a(){return -1}},()=>1,-1]})",
      "readonly [{ readonly a: () => -1; }, () => 1, -1]",
    ),
    (
      "declare function f<const T>(x:{a:(((Partial<readonly T[]>) & (Partial<Required<Readonly<T>>>) | (T[])))[]}):T; const r=f({a:[[()=>[1n]]]})",
      "() => bigint[]",
    ),
    (
      "declare function f<T extends [unknown,...unknown[]]>(x:()=>Partial<T>):T; const r=f(()=>[()=>1])",
      "[() => 1]",
    ),
    (
      "declare function f<const T extends unknown[]|readonly unknown[]>(x:(()=>((Partial<T>) | (NoInfer<NoInfer<T>>)))[]):[T]; const r=f([()=>[()=>`a`,(k:number)=>`a`]])",
      r#"[[() => "a", (k: number) => "a"]]"#,
    ),
    (
      "declare function f<T extends unknown[]|readonly unknown[]>(x:({a:{b:((Partial<Partial<T>>) | (Partial<T>) | (Pick<T,keyof T>))}}) | ((NoInfer<T>) & (Iterable<T>))):T; const r=f({a:{b:[(k:number)=>1]}})",
      "[(k: number) => 1]",
    ),
    (
      "declare function f<const T>(x:()=>Partial<T>):T; const r=f(()=>[()=>1n,()=>-1])",
      "readonly [() => 1n, () => -1]",
    ),
    (
      r#"declare function f<const T extends unknown[]|readonly unknown[]>(x:(unknown[]) | ((Readonly<T>) | (NoInfer<T>))):[T]; const r=f([()=>()=>["a"],()=>true])"#,
      "[[() => () => string[], () => true]]",
    ),
    (
      "declare function f<T extends {}>(x:{a:{b:((T[]) & (Required<readonly T[]>))}}):T; const r=f({a:{b:[()=>()=>1n,{a(){return 1}}]}})",
      "(() => () => bigint) | { a(): number; }",
    ),
    (
      "declare function f<const T>(x:(()=>((Readonly<T>) | (()=>T) | (Readonly<T[]>)))[]):[T]; const r=f([()=>[()=>1,{a:()=>[1]}]])",
      "[(() => 1) | { readonly a: () => number[]; }]",
    ),
    (
      r#"declare function f<T>(x:T[]):T; const r=f([[()=>1,()=>[1]],(k:number)=>"a",[()=>1,()=>[true],[()=>()=>1n]]])"#,
      r#"((() => number) | (() => number[]))[] | ((k: number) => "a") | ((() => number) | (() => boolean[]) | (() => () => 1n)[])[]"#,
    ),
    (
      "declare function f<T>(x:()=>((unknown[]) | (()=>T))):T; const r=f(()=>[()=>[1],()=>1,{a(){return `a`}}])",
      "unknown",
    ),
    (
      r#"declare function f<T>(x:()=>((T[]) | (Partial<readonly T[]>))):[T]; const r=f(()=>["a",()=>1])"#,
      "[string | (() => 1)]",
    ),
    (
      r#"declare function f<const T extends readonly any[]>(x:{a:{b:Readonly<NoInfer<T>>}}):[T]; const r=f({a:{b:["a"]}})"#,
      "[readonly any[]]",
    ),
    (
      r#"declare function f<T>(x:()=>((NoInfer<[T]>) | (Iterable<T>))):T; const r=f(()=>[(k:number)=>"a",()=>true,()=>()=>-1])"#,
      r#"((k: number) => "a") | (() => boolean) | (() => () => number)"#,
    ),
    (
      "declare function f<const T>(x:()=>()=>Partial<T>):[T]; const r=f(()=>()=>[[(k:number)=>1n,1n,()=>`a`],{a:()=>1},()=>-1])",
      r#"[readonly [readonly [(k: number) => 1n, 1n, () => "a"], { readonly a: () => 1; }, () => -1]]"#,
    ),
    (
      r#"declare function f<const T extends any[]|readonly any[]>(x:()=>()=>((Pick<T,keyof T>) | (T) | (Readonly<Partial<T>>))):T; const r=f(()=>()=>[["a",{a:"a"},-1],()=>-1])"#,
      r#"[readonly ["a", { readonly a: "a"; }, -1], () => -1]"#,
    ),
    (
      "declare function f<T>(x:()=>((Partial<T[]>) | (Readonly<T>))):T; const r=f(()=>()=>1)",
      "unknown",
    ),
    (
      "declare function f<const T extends any[]|readonly any[]>(x:{a:(({}) | ((()=>T)[]) | (Readonly<T>))}):T; const r=f({a:[true]})",
      "[true]",
    ),
    (
      "declare function f<const T>(x:{a:((Readonly<T>) | (Required<T>))}):[T]; const r=f({a:[1n,{a:()=>1}]})",
      "[readonly [1n, { readonly a: () => 1; }]]",
    ),
    (
      "declare function f<T>(x:{a:((readonly T[]) | (readonly unknown[])),b:number}):T; const r=f({a:[-1,[[{a:()=>-1}],1n]],b:1})",
      "number | (bigint | { a: () => -1; }[])[]",
    ),
    (
      "declare function f<T>(x:(()=>((Pick<T,keyof T>) & (unknown)))[]):T; const r=f([()=>[[()=>1n]]])",
      "(() => 1n)[][]",
    ),
    (
      r#"declare function f<const T extends [unknown,...unknown[]]>(x:(((()=>T)[]) | (Required<[T]>) | (Required<T>))):T; const r=f([{a(){return "a"}},[()=>1,1,[()=>({x:true})]]])"#,
      r#"[{ readonly a: () => "a"; }, readonly [() => 1, 1, readonly [() => { x: boolean; }]]]"#,
    ),
    (
      "declare function f<const T extends readonly unknown[]>(x:{a:Partial<T>}):[T]; const r=f({a:[[()=>`a`,()=>-1],()=>`a`]})",
      r#"[readonly [readonly [() => "a", () => -1], () => "a"]]"#,
    ),
    (
      "declare function f<const T>(x:{a:((Pick<T,keyof T>) | (Iterable<T>))}):T; const r=f({a:[[{a:()=>-1}]]})",
      "readonly [{ readonly a: () => -1; }]",
    ),
    (
      "declare function f<const T extends readonly any[]>(x:{a:Required<T>}):T; const r=f({a:[`a`]})",
      r#"readonly ["a"]"#,
    ),
    (
      "declare function f<const T>(x:{a:{b:((NoInfer<T>) | (Pick<Partial<T>,keyof T>) & (unknown))}}):T; const r=f({a:{b:[1,()=>()=>[-1]]}})",
      "readonly [1, () => () => number[]]",
    ),
    (
      "declare function f<T>(x:{a:((Required<T>) & (T))}):T; const r=f({a:[(k:number)=>-1]})",
      "[(k: number) => -1]",
    ),
    (
      "declare function f<const T>(x:()=>()=>((()=>T) | (Required<Partial<T>>))):T; const r=f(()=>()=>[[[{a(){return -1}}],(k:number)=>`a`],(k:number)=>true])",
      r#"readonly [readonly [readonly [{ readonly a: () => -1; }], (k: number) => "a"], (k: number) => true]"#,
    ),
    (
      "declare function f<const T extends any[]|readonly any[]>(x:()=>((Required<T>) & (T))):T; const r=f(()=>[{a(){return -1}}])",
      "[{ readonly a: () => -1; }]",
    ),
    (
      "declare function f<const T>(x:{a:Pick<T,keyof T>}):[T]; const r=f({a:[[()=>true],()=>true]})",
      "[readonly [readonly [() => boolean], () => boolean]]",
    ),
    (
      "declare function f<T extends object>(x:((([T,T]) | (object))) | (object)):T; const r=f([()=>()=>1,()=>true,true])",
      "object",
    ),
    (
      "declare function f<const T>(x:(()=>Pick<T,keyof T>)[]):T; const r=f([()=>[()=>1n]])",
      "readonly [() => 1n]",
    ),
    (
      r#"declare function f<T>(x:{a:{b:Readonly<Required<T>>}}):T; const r=f({a:{b:[[()=>({x:true})],()=>"a"]}})"#,
      r#"[(() => { x: boolean; })[], () => "a"]"#,
    ),
    (
      r#"declare function f<const T>(x:{a:()=>NoInfer<T>}):T; const r=f({a:()=>[()=>1,()=>()=>"a",1n]})"#,
      "unknown",
    ),
    (
      "declare function f<T>(x:{a:T[]}):T; const r=f({a:[{a:()=>1n}]})",
      "{ a: () => 1n; }",
    ),
    (
      "declare function f<const T extends [unknown,...unknown[]]>(x:()=>T):[T]; const r=f(()=>[()=>1])",
      "[[() => 1]]",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// A constraint for lists that code can change and for other ones leaves the list as it is.
#[test]
fn test_alias_keys_of_lists_with_several_constraints() {
  for (declarations, expected) in [
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Partial<T>):T; const r=f([()=>1n])",
      "readonly [() => 1n]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Required<T>):T; const r=f([()=>({a:1})])",
      "readonly [() => { a: number; }]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Pick<T,keyof T>):T; const r=f([()=>1,()=>2])",
      "readonly [() => number, () => number]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Partial<T>):T; const r=f([{a:()=>1},{a:()=>2}])",
      "readonly [{ readonly a: () => 1; }, { readonly a: () => 2; }]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Partial<T>):T; const r=f([1,()=>1])",
      "readonly [1, () => 1]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Partial<T>):T; const r=f([()=>-1])",
      "readonly [() => -1]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Partial<T>):T; const r=f([()=>true,()=>false])",
      "readonly [() => true, () => false]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Required<T>):T; const r=f([()=>1n])",
      "readonly [() => 1n]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Required<T>):T; const r=f([{a:1},{a:2}])",
      "readonly [{ readonly a: 1; }, { readonly a: 2; }]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Pick<T,keyof T>):T; const r=f([()=>1n])",
      "readonly [() => bigint]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Pick<T,keyof T>):T; const r=f([()=>-1])",
      "readonly [() => number]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Required<T>):T; const r=f([1,()=>1])",
      "readonly [1, () => 1]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Pick<T,keyof T>):T; const r=f([()=>({a:1})])",
      "readonly [() => { a: number; }]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Required<T>):T; const r=f([()=>true,()=>false])",
      "readonly [() => true, () => false]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Pick<T,keyof T>):T; const r=f([()=>true,()=>false])",
      "readonly [() => boolean, () => boolean]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Partial<T>):T; const r=f([()=>1,()=>1])",
      "readonly [() => 1, () => 1]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Partial<T>):T; const r=f([{a:1},{b:2}])",
      "readonly [{ readonly a: 1; }, { readonly b: 2; }]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Required<T>):T; const r=f([[1],[2,3]])",
      "readonly [readonly [1], readonly [2, 3]]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Partial<T>):T; const r=f([()=>1,()=>2])",
      "readonly [() => 1, () => 2]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Partial<T>):T; const r=f([()=>({a:1})])",
      "readonly [() => { a: number; }]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Required<T>):T; const r=f([()=>1,()=>1])",
      "readonly [() => 1, () => 1]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Required<T>):T; const r=f([{a:1},{b:2}])",
      "readonly [{ readonly a: 1; }, { readonly b: 2; }]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Pick<T,keyof T>):T; const r=f([{a:1},{a:2}])",
      "readonly [{ readonly a: 1; }, { readonly a: 2; }]",
    ),
    (
      "declare function f<const T extends any[] | readonly any[]>(x:Partial<T>):T; const r=f([[1],[2,3]])",
      "readonly [readonly [1], readonly [2, 3]]",
    ),
    (
      "declare function f<T extends any[]|readonly any[]>(x:{a:{b:Partial<Required<T>>}}):T; const r=f({a:{b:[{a:[()=>-1,`a`,{a:()=>-1}]}]}})",
      "[{ a: (string | (() => -1) | { a: () => -1; })[]; }]",
    ),
    (
      "declare function f<T extends any[]|readonly any[]>(x:{a:{b:Pick<T,keyof T>}}):T; const r=f({a:{b:[{a:()=>1}]}})",
      "{ a: () => 1; }[]",
    ),
    (
      "declare function f<T extends unknown[]|readonly unknown[]>(x:(()=>Partial<Required<T>>)[]):[T]; const r=f([()=>[()=>1]])",
      "[[() => 1]]",
    ),
    (
      "declare function f<const T extends unknown[]|readonly unknown[]>(x:(Pick<T,keyof T>) & ((Partial<Pick<T,keyof T>>) & (readonly unknown[]) | (NoInfer<T>))):T; const r=f([{a:1},()=>-1,()=>1])",
      "[{ readonly a: 1; }, () => -1, () => 1]",
    ),
    (
      "declare function f<const T extends any[]|readonly any[]>(x:{a:{b:Required<Partial<T>>}}):T; const r=f({a:{b:[()=>`a`]}})",
      r#"readonly [() => "a"]"#,
    ),
    (
      "declare function f<T extends unknown[]|readonly unknown[]>(x:{a:Required<Required<Partial<T>>>,b:number}):T; const r=f({a:[[1,()=>`a`,()=>`a`],-1,()=>()=>1],b:1})",
      "[(number | (() => string))[], number, () => () => 1]",
    ),
    (
      "declare function f<T extends unknown[]|readonly unknown[]>(x:()=>()=>Readonly<T>):[T]; const r=f(()=>()=>[{a:1n}])",
      "[[{ a: bigint; }]]",
    ),
    (
      "declare function f<T extends any[]|readonly any[]>(x:{a:{b:((Pick<Readonly<Required<T>>,keyof T>) | (readonly unknown[]))}}):T; const r=f({a:{b:[()=>[1]]}})",
      "(() => number[])[]",
    ),
    (
      "declare function f<const T extends any[]|readonly any[]>(x:(()=>((Pick<T,keyof T>) & (Partial<T>)))[]):T; const r=f([()=>[()=>1n,{a:1}]])",
      "[() => 1n, { readonly a: 1; }]",
    ),
    (
      r#"declare function f<const T extends unknown[]|readonly unknown[]>(x:(unknown[]) | ((Readonly<T>) | (NoInfer<T>))):[T]; const r=f([()=>()=>["a"],()=>true])"#,
      "[[() => () => string[], () => true]]",
    ),
    (
      r#"declare function f<const T extends any[]|readonly any[]>(x:{a:((Pick<Partial<T>,keyof T>) & (Pick<Pick<Readonly<T>,keyof T>,keyof T>)),b:number}):T; const r=f({a:[[()=>"a"]],b:1})"#,
      "readonly [readonly [() => string]]",
    ),
    (
      r#"declare function f<const T extends unknown[]|readonly unknown[]>(x:{a:(Partial<T>)[]}):T; const r=f({a:[[()=>1,()=>1n,()=>"a"]]})"#,
      r#"readonly [() => 1, () => 1n, () => "a"]"#,
    ),
    (
      "declare function f<const T extends unknown[]|readonly unknown[]>(x:{a:{b:any[]}}):T; const r=f({a:{b:[()=>true,()=>({x:1n}),true]}})",
      "unknown[] | readonly unknown[]",
    ),
    (
      "declare function f<const T extends unknown[]|readonly unknown[]>(x:((unknown[]) | (T[]))):T; const r=f([()=>-1])",
      "unknown[] | readonly unknown[]",
    ),
    (
      r#"declare function f<const T extends unknown[]|readonly unknown[]>(...r:(T)[]):T; const r=f([()=>"a",[-1],()=>-1],["a",()=>()=>1n,[()=>1n]],[(k:number)=>1])"#,
      r#"[() => string, readonly [-1], () => -1] | ["a", () => () => 1n, readonly [() => 1n]] | [(k: number) => 1]"#,
    ),
    (
      "declare function f<const T extends unknown[]|readonly unknown[]>(p0:(object) | (NoInfer<T>),p1:((()=>T)[]) | (Readonly<T>)):T; const r=f([()=>true],[()=>()=>true])",
      "unknown[] | readonly unknown[]",
    ),
    (
      "declare function f<T extends any[]|readonly any[]>(p0:(Pick<T,keyof T>) & (Partial<T>) | (Readonly<T>),p1:({}) | (Partial<T>)):T; const r=f([{a:()=>1}],[[()=>1,-1,()=>1n]])",
      "[{ a: () => 1; }]",
    ),
    (
      r#"declare function f<T extends unknown[]|readonly unknown[]>(...r:((Required<T>) | (unknown))[]):T; const r=f([()=>()=>[-1]],[{a:(k:number)=>"a"},()=>1n])"#,
      "unknown[] | readonly unknown[]",
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The arguments before a list can already tell what a callback in it should return.
#[test]
fn test_alias_keys_of_several_lists() {
  for (declarations, expected) in [
    // The rest parameter of a combined signature also has the type of the last parameter of the other function.
    (
      "declare const f:(<T>(...r:(T&object)[])=>T)|(<const T>(p0:Readonly<T>)=>1); const r=f([1],[()=>1])",
      "1 | [number] | [() => number]",
    ),
    (
      "declare const f:(<T>(...r:(object)[])=>T)|(<T>(p0:T&{})=>1); const r=f([[()=>1]],[()=>1])",
      "1 | (() => 1)[][] | (() => 1)[]",
    ),
    (
      "declare const f:(<T>(...r:T[])=>T)|(<T>(p0:unknown,p1:Readonly<T>)=>1); const r=f([()=>1],[()=>2],[()=>3])",
      "1 | (() => number)[]",
    ),
    (
      "declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(T)[])=>T); const r=f([()=>1],[1])",
      "readonly [1] | readonly [() => 1]",
    ),
    (
      "declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(T)[])=>T); const r=f([{a:()=>1}],[1])",
      "readonly [1] | readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(T)[])=>T); const r=f([1],[()=>2])",
      "readonly [1] | readonly [() => 2]",
    ),
    (
      "declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(T)[])=>T); const r=f([()=>1,()=>2],[1])",
      "readonly [1] | readonly [() => 1, () => 2]",
    ),
    (
      "declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(T)[])=>T); const r=f([1,()=>1],[1])",
      "readonly [1] | readonly [1, () => 1]",
    ),
    (
      "declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(T)[])=>T); const r=f([[()=>1]],[1])",
      "readonly [1] | readonly [readonly [() => 1]]",
    ),
    (
      "declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(T)[])=>T); const r=f([()=>true],[1])",
      "readonly [1] | readonly [() => true]",
    ),
    (
      "declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(T)[])=>T); const r=f([[()=>1]],[()=>2])",
      "readonly [readonly [() => 1]] | readonly [() => 2]",
    ),
    (
      "declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(T)[])=>T); const r=f([{a:()=>1}],[()=>2])",
      "readonly [{ readonly a: () => 1; }] | readonly [() => 2]",
    ),
    (
      "declare const f:(<const T>(...r:(T & {})[])=>T)|(<T>(...r:(NoInfer<T>)[])=>T); const r=f([()=>1,()=>2],[1])",
      "readonly [1] | readonly [() => number, () => number]",
    ),
    (
      "declare const f:(<const T>(...r:(Required<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([[()=>1]],[1])",
      "readonly [1] | readonly [readonly [() => 1]]",
    ),
    (
      "declare const f:(<const T>(...r:(Readonly<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([[()=>1]],[1])",
      "readonly [1] | readonly [readonly [() => 1]]",
    ),
    (
      "declare const f:(<const T>(...r:(Required<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([{a:()=>1}],[1])",
      "readonly [1] | readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare const f:(<const T>(...r:(T & {})[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([1,()=>1],[1])",
      "readonly [1] | readonly [1, () => 1]",
    ),
    (
      "declare const f:(<const T>(...r:(T & {})[])=>T)|(<T>(...r:(NoInfer<T>)[])=>T); const r=f([1,()=>1],[1])",
      "readonly [1] | readonly [1, () => number]",
    ),
    (
      "declare const f:(<const T>(...r:(T & {})[])=>T)|(<T>(...r:(NoInfer<T>)[])=>T); const r=f([()=>1,()=>2],[()=>2])",
      "readonly [() => number, () => number] | readonly [() => number]",
    ),
    (
      "declare const f:(<const T>(...r:(T)[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([1,()=>1],[1])",
      "readonly [1] | readonly [1, () => 1]",
    ),
    (
      "declare const f:(<const T>(...r:(T & {})[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([[()=>1]],[1])",
      "readonly [1] | readonly [readonly [() => 1]]",
    ),
    (
      "declare const f:(<const T>(...r:(T & {})[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([{a:()=>1}],[1])",
      "readonly [1] | readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare const f:(<const T>(...r:(T)[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([()=>1,()=>2],[()=>2])",
      "readonly [() => number, () => 2] | readonly [() => number]",
    ),
    (
      "declare const f:(<const T>(...r:(Readonly<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([{a:()=>1}],[1])",
      "readonly [1] | readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare const f:(<const T>(...r:(Required<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([1,()=>1],[1])",
      "readonly [1] | readonly [1, () => 1]",
    ),
    (
      "declare const f:(<const T>(...r:(T & {})[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([()=>1,()=>2],[()=>2])",
      "readonly [() => number, () => 2] | readonly [() => number]",
    ),
    (
      "declare const f:(<const T>(...r:(T)[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([{a:()=>1}],[1])",
      "readonly [1] | readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare const f:(<const T>(...r:(T & {})[])=>T)|(<T>(...r:(NoInfer<T>)[])=>T); const r=f([1,()=>1],[()=>2])",
      "readonly [1, () => number] | readonly [() => number]",
    ),
    (
      "declare const f:(<const T>(...r:(Readonly<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([()=>1,()=>2],[()=>2])",
      "readonly [() => number, () => 2] | readonly [() => number]",
    ),
    (
      "declare const f:(<const T>(...r:(Readonly<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([1,()=>1],[1])",
      "readonly [1] | readonly [1, () => 1]",
    ),
    (
      "declare const f:(<const T>(...r:(Required<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([()=>1,()=>2],[()=>2])",
      "readonly [() => number, () => 2] | readonly [() => number]",
    ),
    (
      "declare const f:(<const T>(...r:(T)[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([[()=>1]],[1])",
      "readonly [1] | readonly [readonly [() => 1]]",
    ),
    (
      r#"declare function f<const T extends object>(...r:((T[]) | (Partial<T>) | (T))[]):T; const r=f([`a`,[()=>-1]],[{a:()=>1n},()=>"a"],[()=>-1])"#,
      "object",
    ),
    (
      "declare function f<const T>(...r:((object) | (NoInfer<T>) & (Readonly<T>))[]):[T]; const r=f(()=>1,[`a`])",
      r#"[readonly ["a"]]"#,
    ),
    (
      "declare function f<const T>(...r:((Pick<T,keyof T>) | (object))[]):T; const r=f(()=>()=>1,[(k:number)=>-1])",
      "readonly [(k: number) => -1]",
    ),
    (
      "declare function f<T extends {}>(p0:(unknown[]) & (Partial<T>),p1:{}):T; const r=f([()=>1,[{a:()=>1},{a:{a:()=>`a`}}]],()=>1)",
      r#"((() => 1) | ({ a: () => 1; } | { a: { a: () => "a"; }; })[])[]"#,
    ),
    (
      r#"declare function f<T,U>(p0:(T[]) | (NoInfer<T>) | (Partial<Readonly<T>>),p1:(Required<Readonly<T[]>>) & (unknown[])):[T]; const r=f([{a:()=>"a"}],[()=>1n,()=>`a`])"#,
      "[(() => bigint) | (() => string)]",
    ),
    (
      "declare function f<const T extends object>(p0:((()=>T)[]) & (NoInfer<T>) | (Required<T>),p1:({}) | (unknown)):T; const r=f([(k:number)=>`a`,{a:()=>true}],[[[1]]])",
      "object",
    ),
    (
      r#"declare function f<const T>(p0:({a:T}) | (Partial<Required<T>>),p1:(NoInfer<Partial<Partial<T>>>) | (Required<T>) | (T[])):T; const r=f([()=>()=>-1,`a`],[()=>"a"])"#,
      "() => string",
    ),
    (
      "declare function f<const T extends any[]|readonly any[]>(...r:((NoInfer<NoInfer<T>>) & ((()=>number)[]) | (Readonly<T>))[]):T; const r=f([()=>1],[()=>1])",
      "[() => number]",
    ),
    (
      r#"declare function f<T extends [unknown,...unknown[]]>(p0:(NoInfer<T>) & (Required<[T]>) | (Readonly<Readonly<Pick<T,keyof T>>>),p1:(Required<T>) | (Required<T>) & (Iterable<T>)):T; const r=f([{a:1}],[[{a:"a"}]])"#,
      "[unknown, ...unknown[]]",
    ),
    (
      r#"declare function f<T,U>(...r:((T) | (Readonly<T>))[]):T; const r=f([()=>"a"],[()=>1])"#,
      "[() => string] | [() => number]",
    ),
    (
      r#"declare function f<const T>(...r:((Required<T>) | (unknown[]))[]):T; const r=f([()=>"a",()=>1],[()=>1],[{a:()=>-1},()=>1])"#,
      "[() => string, () => number]",
    ),
    (
      r#"declare function f<T>(p0:Readonly<T>,p1:T[],p2:(any[]) | (Required<T>)):[T]; const r=f(`a`,[()=>"a",(k:number)=>1],[()=>()=>1,()=>"a",-1])"#,
      "[(() => string) | ((k: number) => number)]",
    ),
    (
      "declare function f<T,U>(p0:(Readonly<T>) & (T[]),p1:(readonly T[]) | (Required<T>) | (NoInfer<Required<Required<T>>>)):[T]; const r=f([()=>`a`,()=>`a`],1)",
      "[() => string]",
    ),
    (
      r#"declare function f<const T extends unknown[]>(p0:Pick<T,keyof T>,p1:(Readonly<T>) | (T[]),p2:(Partial<Pick<T,keyof T>>) & (()=>T) | (readonly unknown[])):T; const r=f([{a:()=>`a`},{a:()=>true},{a:1n}],["a"],[()=>1n])"#,
      "unknown[]",
    ),
    (
      "declare function f<T extends readonly unknown[]>(...r:(NoInfer<T>)[]):[T]; const r=f([[()=>`a`,()=>()=>1]],[{a:-1}])",
      "[readonly unknown[]]",
    ),
    (
      "declare function f<const T extends {}>(...r:(([T]) | (unknown))[]):T; const r=f([1,()=>1,()=>({x:1})],[(k:number)=>1,[()=>({x:`a`})]])",
      "{}",
    ),
    (
      r#"declare function f<T,U>(p0:(readonly unknown[]) | ([T]) & (readonly unknown[]),p1:Required<T>):[T]; const r=f([()=>1,{a(){return "a"}}],[()=>true,()=>[1],()=>1])"#,
      "[[() => true, () => number[], () => 1]]",
    ),
    (
      "declare function f<const T>(p0:(Iterable<T>) & (Pick<Partial<T>,keyof T>),p1:Required<T>):[T]; const r=f([()=>1n],[[(k:number)=>1],()=>[-1],{a(){return -1}}])",
      "[() => 1n]",
    ),
    (
      r#"declare function f<const T>(p0:(Pick<T,keyof T>) & (NoInfer<Partial<T>>),p1:object):T; const r=f([[1n,()=>()=>-1,()=>"a"],()=>()=>true,()=>1n],()=>-1)"#,
      "readonly [readonly [1n, () => () => number, () => string], () => () => boolean, () => bigint]",
    ),
    (
      r#"declare function f<const T extends unknown[]|readonly unknown[]>(p0:object,p1:(any[]) & (Partial<Partial<T>>)):T; const r=f([()=>()=>["a"],"a"],[[()=>()=>1],[()=>-1]])"#,
      "[readonly [() => () => 1], readonly [() => -1]]",
    ),
    (
      r#"declare function f<const T extends unknown[]|readonly unknown[]>(...r:((readonly unknown[]) & (Required<Readonly<T>>) | (T[]))[]):T; const r=f([{a:()=>1n},[{a:`a`},"a"]],[[`a`],[(k:number)=>`a`]])"#,
      "readonly unknown[] | unknown[]",
    ),
    (
      "declare function f<const T extends unknown[]>(p0:(Required<readonly T[]>) | (Required<T>),p1:(Readonly<T>) | (T)):T; const r=f([{a:()=>1},true],[()=>()=>1n,1])",
      "unknown[]",
    ),
    (
      r#"declare function f<T extends any[]|readonly any[]>(...r:((readonly T[]) | (Pick<Required<Readonly<T>>,keyof T>))[]):[T]; const r=f([{a:true},()=>1n],[1,[1,()=>"a"]])"#,
      "[any[] | readonly any[]]",
    ),
    (
      r#"declare function f<const T extends unknown[]|readonly unknown[]>(p0:(unknown) & ([T]) | (unknown[]),p1:(NoInfer<Required<T[]>>) | (Readonly<T>),p2:unknown[]):T; const r=f(["a"],[()=>()=>1],[[`a`,()=>`a`]])"#,
      "unknown[] | readonly unknown[]",
    ),
    (
      r#"declare function f<const T extends object>(...r:(([T]) | (unknown[]))[]):T; const r=f([{a:{a:()=>`a`}},()=>["a"],()=>1],[{a:{a:()=>1}},()=>()=>"a"])"#,
      "object",
    ),
    (
      r#"declare function f<const T extends readonly unknown[]>(...r:((readonly unknown[]) & (T))[]):T; const r=f([()=>({x:"a"}),()=>()=>1n],[()=>1,()=>()=>"a"])"#,
      "readonly [() => { x: string; }, () => () => bigint] | readonly [() => number, () => () => string]",
    ),
    (
      "declare function f<const T extends any[]|readonly any[]>(p0:(T[]) | (NoInfer<T>) & (Readonly<T>),p1:(T) | (Readonly<T>)):T; const r=f([()=>[true]],[{a(){return 1}}])",
      "any[] | readonly any[]",
    ),
    (
      "declare function f<const T extends readonly any[]>(p0:(readonly unknown[]) | (Readonly<NoInfer<T>>),p1:(Partial<T>) & (object)):T; const r=f([()=>-1],[()=>[1]])",
      "readonly [() => number[]]",
    ),
    (
      r#"declare function f<const T extends readonly unknown[]>(p0:(T) | (any[]) | (Readonly<T>),p1:T):[T]; const r=f([()=>1,()=>1n],[()=>1,"a"])"#,
      r#"[[() => number, () => 1n] | readonly [() => number, "a"]]"#,
    ),
    (
      r#"declare function f<T extends unknown[]|readonly unknown[]>(...r:((T) | (Readonly<Readonly<T>>))[]):T; const r=f([()=>"a",[()=>-1,()=>()=>[-1],()=>`a`]],[1n,()=>({x:-1})])"#,
      r#"[() => "a", ((() => number) | (() => () => number[]) | (() => string))[]] | [bigint, () => { x: number; }]"#,
    ),
    (
      r#"declare function f<const T>(p0:(Iterable<T>) & (T[]),p1:unknown[]):T; const r=f([true],[{a:()=>({x:"a"})},true])"#,
      "true",
    ),
    (
      r#"declare function f<T,U>(...r:((unknown) & (object))[]):T; const r=f([()=>1n],[["a"]])"#,
      "unknown",
    ),
    (
      r#"declare const f:(<const T>(...r:(NoInfer<T>)[])=>T)|(<T>(...r:(T & {})[])=>T); const r=f([`a`,()=>1n],[`a`,1n,[()=>["a"],["a",()=>`a`],"a"]])"#,
      r#"readonly ["a", () => bigint] | readonly ["a", 1n, readonly [() => string[], readonly ["a", () => string], "a"]]"#,
    ),
    (
      "declare const f:(<T>(...r:(T)[])=>T)|(<T>(...r:(Required<T>)[])=>T); const r=f([()=>`a`])",
      r#"[() => "a"]"#,
    ),
    (
      r#"declare const f:(<const T>(...r:(Partial<T>)[])=>T)|(<const T>(...r:(T|(()=>T))[])=>T); const r=f([()=>`a`],[()=>"a",1])"#,
      "readonly [() => string] | readonly [() => string, 1]",
    ),
    (
      "declare const f:(<const T>(...r:(T & {})[])=>T)|(<T>(...r:(Partial<T>)[])=>T); const r=f([()=>-1,()=>()=>true])",
      "readonly [() => number, () => () => boolean]",
    ),
    (
      "declare const f:(<const T>(...r:(Readonly<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([()=>true],[()=>-1,()=>1n])",
      "readonly [() => boolean] | readonly [() => number, () => 1n]",
    ),
    (
      "declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(T)[])=>T); const r=f([true],[()=>-1])",
      "readonly [true] | readonly [() => -1]",
    ),
    (
      "declare const f:(<const T>(...r:(Required<T>)[])=>T)|(<const T>(...r:(Required<T>)[])=>T); const r=f([()=>`a`,()=>[-1]])",
      r#"readonly [() => "a", () => number[]]"#,
    ),
    (
      "declare const f:(<T>(...r:(Required<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([()=>`a`],[()=>1n,()=>1])",
      "[() => string] | [() => bigint, () => 1]",
    ),
    (
      "declare const f:(<const T>(...r:(NoInfer<T>)[])=>T)|(<T>(...r:(T & {})[])=>T); const r=f([{a:()=>1n},1n,()=>`a`],[()=>()=>`a`])",
      "readonly [{ readonly a: () => bigint; }, 1n, () => string] | readonly [() => () => string]",
    ),
    (
      "declare const f:(<const T>(...r:(T)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([()=>1n],[{a:1},(k:number)=>`a`,()=>1])",
      r#"readonly [() => 1n] | readonly [{ readonly a: 1; }, (k: number) => "a", () => 1]"#,
    ),
    (
      r#"declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(Required<T>)[])=>T); const r=f([()=>()=>"a",1,()=>()=>-1])"#,
      r#"readonly [() => () => "a", 1, () => () => -1]"#,
    ),
    (
      r#"declare const f:(<T>(...r:(T)[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([[()=>()=>-1],()=>"a"],[()=>-1,[(k:number)=>1,[()=>-1],()=>true]])"#,
      "[(() => () => number)[], () => string] | [() => number, (((k: number) => number) | (() => number)[] | (() => boolean))[]]",
    ),
    (
      "declare const f:(<T>(...r:(T)[])=>T)|(<T>(...r:(Required<T>)[])=>T); const r=f([()=>`a`,{a:()=>`a`}],[()=>`a`,{a:()=>true},()=>true])",
      "[() => string, { a: () => string; }] | [() => string, { a: () => boolean; }, () => true]",
    ),
    (
      "declare const f:(<const T>(...r:(NoInfer<T>)[])=>T)|(<T>(...r:(T & {})[])=>T); const r=f([{a:()=>`a`},{a:1},1n])",
      "readonly [{ readonly a: () => string; }, { readonly a: 1; }, 1n]",
    ),
    (
      "declare const f:(<T>(...r:(Partial<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([`a`,[()=>-1]])",
      "[string, (() => -1)[]]",
    ),
    (
      "declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(Partial<T>)[])=>T); const r=f([`a`],[{a:()=>true},()=>1],[[()=>-1,()=>1]])",
      r#"readonly ["a"] | readonly [{ readonly a: () => boolean; }, () => number] | readonly [readonly [() => number, () => number]]"#,
    ),
    (
      r#"declare const f:(<T>(...r:(Required<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([()=>1n,[()=>[1n],(k:number)=>`a`,{a:()=>1n}],"a"],[()=>1n])"#,
      "[() => bigint, ((() => bigint[]) | ((k: number) => string) | { a: () => 1n; })[], string] | [() => bigint]",
    ),
    (
      "declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(Required<T>)[])=>T); const r=f([()=>1],[()=>1],[{a:()=>1}])",
      "readonly [() => number] | readonly [{ readonly a: () => 1; }]",
    ),
    (
      "declare const f:(<T>(...r:(Partial<T>)[])=>T)|(<const T>(...r:(T)[])=>T); const r=f([()=>true,{a:()=>true}],[()=>1])",
      "[() => boolean, { a: () => true; }] | [() => number]",
    ),
    (
      "declare const f:(<const T>(...r:(Required<T>)[])=>T)|(<const T>(...r:(T)[])=>T); const r=f([()=>`a`,()=>()=>-1])",
      r#"readonly [() => "a", () => () => -1]"#,
    ),
    (
      "declare const f:(<T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(Partial<T>)[])=>T); const r=f([[()=>()=>-1,()=>()=>-1],()=>true])",
      "[(() => () => number)[], () => true]",
    ),
    (
      r#"declare const f:(<const T>(...r:(Readonly<T>)[])=>T)|(<const T>(...r:(T & {})[])=>T); const r=f([()=>true,()=>"a"],[()=>1])"#,
      r#"readonly [() => boolean, () => "a"] | readonly [() => number]"#,
    ),
    (
      "declare const f:(<T>(...r:(Partial<T>)[])=>T)|(<const T>(...r:(T)[])=>T); const r=f([[{a:()=>1n}]])",
      "[{ a: () => 1n; }[]]",
    ),
    (
      r#"declare const f:(<const T>(...r:(T)[])=>T)|(<const T>(...r:(NoInfer<T>)[])=>T); const r=f([()=>1],[[(k:number)=>"a"]])"#,
      r#"readonly [() => 1] | readonly [readonly [(k: number) => "a"]]"#,
    ),
    (
      "declare const f:(<T>(...r:(T)[])=>T)|(<const T>(...r:(Required<T>)[])=>T); const r=f([()=>1])",
      "[() => 1]",
    ),
    (
      r#"declare const f:(<T>(...r:(T)[])=>T)|(<const T>(...r:(Required<T>)[])=>T); const r=f([1,"a"],[()=>({x:-1}),()=>[1]])"#,
      "[number, string] | [() => { x: number; }, () => number[]]",
    ),
    (
      "declare const f:(<T>(...r:(Readonly<T>)[])=>T)|(<const T>(...r:(Readonly<T>)[])=>T); const r=f([`a`,()=>-1])",
      "[string, () => -1]",
    ),
    (
      r#"declare const f:(<T>(...r:(Required<T>)[])=>T)|(<T>(...r:(NoInfer<T>)[])=>T); const r=f([{a:[{a:"a"}]},()=>"a",()=>()=>"a"])"#,
      r#"[{ a: { a: string; }[]; }, () => "a", () => () => "a"]"#,
    ),
    (
      "declare const f:(<T>(...r:(Required<T>)[])=>T)|(<const T>(...r:(Partial<Required<T>>)[])=>T); const r=f([{a(){return `a`}},()=>1n,()=>1])",
      r#"((() => bigint) | (() => number) | { a(): "a"; })[]"#,
    ),
    (
      "declare const f:(<T>(...r:(Readonly<T>)[])=>T)|(<T>(...r:(T & {})[])=>T); const r=f([()=>1n,()=>()=>1,{a:()=>-1}],[()=>-1])",
      "[() => bigint, () => () => number, { a: () => number; }] | [() => number]",
    ),
    (
      "declare const f:(<const T>(...r:(Required<T>)[])=>T)|(<const T>(...r:(T)[])=>T); const r=f([()=>`a`])",
      r#"readonly [() => "a"]"#,
    ),
    (
      r#"declare const f:(<const T>(...r:(T & {})[])=>T)|(<T>(...r:(NoInfer<T>)[])=>T); const r=f([()=>({x:`a`})],[()=>()=>"a"])"#,
      "readonly [() => { x: string; }] | readonly [() => () => string]",
    ),
    (
      r#"declare const f:(<const T>(...r:(Required<T>)[])=>T)|(<T>(...r:(T|(()=>T))[])=>T); const r=f([[true,{a:()=>"a"}],{a:(k:number)=>true}])"#,
      r#"readonly [readonly [true, { readonly a: () => "a"; }], { readonly a: (k: number) => true; }]"#,
    ),
    (
      r#"declare const f:(<T>(...r:(Readonly<T>)[])=>T)|(<const T>(...r:(T)[])=>T); const r=f([()=>-1,{a:"a"}],[()=>[-1],()=>-1,()=>({x:true})],[()=>()=>"a"])"#,
      "[() => number, { a: string; }] | [() => number[], () => number, () => { x: boolean; }] | [() => () => string]",
    ),
    (
      "declare const f:(<T>(...r:(T|(()=>T))[])=>T)|(<const T>(...r:(Readonly<T>)[])=>T); const r=f([`a`,1n],[()=>true,[()=>-1,()=>1n,{a:true}]])",
      "[string, bigint] | [() => boolean, ((() => number) | (() => bigint) | { a: boolean; })[]]",
    ),
    (
      r#"declare const f:(<const T>(...r:(T)[])=>T)|(<const T>(...r:(Readonly<T>)[])=>T); const r=f(["a"],[()=>()=>`a`,1])"#,
      r#"readonly ["a"] | readonly [() => () => "a", 1]"#,
    ),
    (
      "declare const f:(<T>(...r:(T)[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([()=>`a`],[()=>()=>1n,[{a:1n}]])",
      "[() => string] | [() => () => bigint, { a: bigint; }[]]",
    ),
    (
      "declare const f:(<T>(...r:(Readonly<T>)[])=>T)|(<const T>(...r:(T)[])=>T); const r=f([()=>[1n],()=>()=>[-1]],[true,{a:()=>1n}])",
      "[() => bigint[], () => () => number[]] | [boolean, { a: () => bigint; }]",
    ),
    (
      "declare const f:(<const T>(...r:(Partial<T>)[])=>T)|(<const T>(...r:(T|(()=>T))[])=>T); const r=f([()=>1],[()=>1n,{a:()=>true}])",
      "readonly [() => number] | readonly [() => bigint, { readonly a: () => boolean; }]",
    ),
    (
      "declare const f:(<T>(...r:(T & {})[])=>T)|(<T>(...r:(Required<T>)[])=>T); const r=f([()=>1,`a`])",
      "[() => 1, string]",
    ),
    (
      "declare const f:(<T>(...r:(T)[])=>T)|(<const T>(...r:(Required<T>)[])=>T); const r=f([()=>1n,()=>[-1]])",
      "[() => 1n, () => number[]]",
    ),
    (
      r#"declare const f:(<T>(...r:(Partial<T>)[])=>T)|(<const T>(...r:(Partial<T>)[])=>T); const r=f([()=>(k:number)=>1,()=>1,{a:()=>"a"}])"#,
      r#"[() => (k: number) => 1, () => 1, { a: () => "a"; }]"#,
    ),
    (
      "declare const f:(<const T>(...r:(Partial<T>)[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([()=>-1,()=>()=>[-1]])",
      "readonly [() => number, () => () => number[]]",
    ),
    (
      "declare const f:(<const T>(...r:(Partial<T>)[])=>T)|(<const T>(...r:(T|(()=>T))[])=>T); const r=f([true,(k:number)=>1n,()=>1n],[()=>[`a`],()=>`a`])",
      "readonly [true, (k: number) => bigint, () => bigint] | readonly [() => string[], () => string]",
    ),
    (
      "declare const f:(<T>(...r:(NoInfer<T>)[])=>T)|(<const T>(...r:(Partial<T>)[])=>T); const r=f([()=>`a`,{a:`a`},()=>1])",
      r#"[() => "a", { a: string; }, () => 1]"#,
    ),
    (
      "declare const f:(<T>(...r:(Required<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([()=>()=>true])",
      "[() => () => true]",
    ),
    (
      "declare const f:(<T>(...r:(T|(()=>T))[])=>T)|(<const T>(...r:(Readonly<T>)[])=>T); const r=f([()=>-1],[()=>()=>1])",
      "[() => number] | [() => () => number]",
    ),
    (
      "declare const f:(<const T>(...r:(T & {})[])=>T)|(<T>(...r:(T)[])=>T); const r=f([()=>1],[()=>1])",
      "readonly [() => number]",
    ),
    (
      "declare const f:(<T>(...r:(T|(()=>T))[])=>T)|(<T>(...r:(object)[])=>T); const r=f([true])",
      "boolean[]",
    ),
    (
      r#"declare const f:(<const T>(...r:(T & {})[])=>T)|(<const T>(...r:(T)[])=>T); const r=f([(k:number)=>1n],["a"])"#,
      r#"readonly ["a"] | readonly [(k: number) => 1n]"#,
    ),
    (
      "declare const f:(<T>(...r:(Partial<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([()=>()=>`a`,()=>[-1]])",
      r#"[() => () => "a", () => number[]]"#,
    ),
    (
      "declare const f:(<const T>(...r:(Partial<T>)[])=>T)|(<T>(...r:(T|(()=>T))[])=>T); const r=f([()=>1],[()=>1,()=>()=>1])",
      "readonly [() => number] | readonly [() => number, () => () => number]",
    ),
    (
      "declare const f:(<const T>(...r:(T)[])=>T)|(<const T>(...r:(Partial<T>)[])=>T); const r=f([()=>`a`,{a:()=>()=>1},[()=>1n,1n]],[()=>true])",
      "readonly [() => string, { readonly a: () => () => number; }, readonly [() => bigint, 1n]] | readonly [() => boolean]",
    ),
    (
      "declare const f:(<const T>(...r:(T & {})[])=>T)|(<const T>(...r:(T|(()=>T))[])=>T); const r=f([(k:number)=>`a`],[[1,()=>1n]])",
      r#"readonly [(k: number) => "a"] | readonly [readonly [1, () => 1n]]"#,
    ),
    (
      "declare const f:(<const T>(...r:({})[])=>T)|(<T>(...r:(Partial<T>)[])=>T); const r=f([()=>true],[{a(){return 1}}])",
      "unknown",
    ),
    (
      "declare const f:(<const T>(...r:(NoInfer<T>)[])=>T)|(<T>(...r:(T & {})[])=>T); const r=f([[()=>-1,()=>-1]],[(k:number)=>1n,()=>1])",
      "readonly [readonly [() => number, () => number]] | readonly [(k: number) => bigint, () => number]",
    ),
    (
      "declare const f:(<const T>(...r:(Readonly<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([(k:number)=>1],[()=>()=>1])",
      "readonly [(k: number) => number] | readonly [() => () => number]",
    ),
    (
      "declare const f:(<const T>(...r:(T & {})[])=>T)|(<const T>(...r:(T)[])=>T); const r=f([[()=>(k:number)=>-1,1,()=>`a`],()=>1n,()=>1],[()=>1])",
      r#"readonly [readonly [() => (k: number) => -1, 1, () => "a"], () => bigint, () => number] | readonly [() => 1]"#,
    ),
    (
      "declare const f:(<const T>(...r:(T|(()=>T))[])=>T)|(<const T>(...r:(T & {})[])=>T); const r=f([[[()=>1,{a:1}],()=>`a`]])",
      r#"readonly [readonly [readonly [() => 1, { readonly a: 1; }], () => "a"]]"#,
    ),
    (
      "declare const f:(<const T>(...r:(Required<T>)[])=>T)|(<const T>(...r:(T|(()=>T))[])=>T); const r=f([()=>1n,1n],[()=>`a`])",
      "readonly [() => bigint, 1n] | readonly [() => string]",
    ),
    (
      "declare const f:(<const T>(...r:(Pick<T,keyof T>)[])=>T)|(<T>(...r:(T & {})[])=>T); const r=f([-1])",
      "readonly [-1]",
    ),
    (
      "declare const f:(<T>(...r:(T & {})[])=>T)|(<const T>(...r:(NoInfer<T>)[])=>T); const r=f([1n],[()=>()=>`a`],[()=>[-1]])",
      r#"bigint[] | (() => () => "a")[] | (() => number[])[]"#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}

/// The kind of a function matters: a template is a string, a method can wait for its object, and a function can need an argument.
#[test]
fn test_alias_keys_of_functions_in_lists() {
  for (declarations, expected) in [
    (
      "declare function f<const T>(x:(()=>T)[]):T; const r=f([()=>`a`])",
      "string",
    ),
    (
      "declare function f<const T extends object>(x:T[]|(()=>T)[]):T; const r=f([()=>`a`])",
      "() => string",
    ),
    (
      "declare function f<const T>(x:T[]|(()=>T)[]):T; const r=f([()=>`a`])",
      "() => string",
    ),
    (
      "declare function f<const T extends object>(x:T[]|(()=>T)[]):T; const r=f([(k:number)=>1])",
      "(k: number) => number",
    ),
    (
      "declare function f<T extends object>(x:T[]|(()=>T)[]):T; const r=f([(k:number)=>1])",
      "(k: number) => number",
    ),
    (
      "declare function f<T extends unknown[]>(x:((Pick<Pick<Pick<T,keyof T>,keyof T>,keyof T>) & (object))):T; const r=f([{a(){return `a`}},()=>true,{a:()=>-1}])",
      "((() => true) | { a(): string; } | { a: () => number; })[]",
    ),
    (
      "declare function f<const T extends {}>(x:{a:(((Iterable<T>) | (Readonly<T>)))[]}):T; const r=f({a:[[`a`,{a(){return -1}}]]})",
      r#""a" | { readonly a: () => -1; }"#,
    ),
    (
      "declare function f<const T>(x:{a:((readonly unknown[]) & (T) & (Required<T>))}):T; const r=f({a:[()=>true,{a(){return 1}}]})",
      "readonly [() => boolean, { readonly a: () => number; }]",
    ),
    (
      "declare function f<T>(x:({a:{b:any[]}}) | ((Required<T>) | (object))):T; const r=f({a:{b:[[()=>`a`,[true]],[1],{a(){return 1}}]}})",
      r#"{ a: { b: (number[] | (boolean[] | (() => "a"))[] | { a(): 1; })[]; }; }"#,
    ),
    (
      "declare function f<const T>(x:{a:Readonly<T>,b:number}):T; const r=f({a:[{a(){return true}}],b:1})",
      "readonly [{ readonly a: () => true; }]",
    ),
    (
      r#"declare function f<const T extends unknown[]>(x:{a:Required<T>}):T; const r=f({a:[-1,true,{a(){return "a"}}]})"#,
      r#"[-1, true, { readonly a: () => "a"; }]"#,
    ),
    (
      r#"declare function f<const T>(x:{a:((any[]) & (Readonly<T>)),b:number}):[T]; const r=f({a:[{a(){return 1}},()=>"a"],b:1})"#,
      "[[{ readonly a: () => number; }, () => string]]",
    ),
    (
      "declare function f<const T extends any[]|readonly any[]>(x:()=>((T) & (NoInfer<Partial<T>>))):T; const r=f(()=>[{a(){return -1}},()=>1])",
      "[{ readonly a: () => -1; }, () => 1]",
    ),
    (
      "declare function f<T extends {}>(x:{a:((unknown) & (T)),b:number}):T; const r=f({a:{a(){return -1}},b:1})",
      "{ a(): -1; }",
    ),
    (
      "declare function f<const T extends {}>(x:()=>((NoInfer<T>) & (any[]))):[T]; const r=f(()=>[{a(){return 1n}}])",
      "[{}]",
    ),
    (
      r#"declare function f<T>(...r:(({}) | (readonly T[]))[]):T; const r=f([()=>1n,(k:number)=>"a",{a(){return -1}}],()=>[`a`],[1,-1,()=>()=>-1])"#,
      "number | (() => () => -1)",
    ),
    (
      "declare function f<T extends [unknown,...unknown[]]>(...r:((Readonly<readonly T[]>) | (Pick<T,keyof T>))[]):T; const r=f([()=>1n,()=>1n,(k:number)=>true],[()=>1n,[{a:`a`},()=>1,{a(){return 1}}]])",
      "[unknown, ...unknown[]]",
    ),
    (
      "declare function f<const T>(p0:(Pick<Required<T>,keyof T>) | (T) & (Partial<T>),p1:(unknown) | (Iterable<T>)):T; const r=f([{a(){return `a`}},()=>1n],-1)",
      "readonly [{ readonly a: () => string; }, () => bigint]",
    ),
    (
      r#"declare function f<T extends [unknown,...unknown[]]>(...r:(([T,T]) & (()=>T) | (Required<T>))[]):[T]; const r=f([()=>"a",{a:()=>1}],[{a(){return 1}}],[()=>-1,[()=>1],{a:`a`}])"#,
      "[[unknown, ...unknown[]]]",
    ),
    (
      r#"declare function f<const T extends [unknown,...unknown[]]>(...r:((NoInfer<T>) | (NoInfer<readonly T[]>))[]):T; const r=f([{a:{a(){return true}}}],[()=>1],[[()=>["a"],{a:()=>-1}],(k:number)=>1])"#,
      "[unknown, ...unknown[]]",
    ),
    (
      "declare const f:(<const T>(...r:(NoInfer<T>)[])=>T)|(<const T>(...r:(T & {})[])=>T); const r=f([()=>[-1]],[{a:(k:number)=>1n},true])",
      "readonly [() => number[]] | readonly [{ readonly a: (k: number) => bigint; }, true]",
    ),
    (
      "declare const f:(<const T>(...r:(Required<T>)[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([()=>(k:number)=>-1,[(k:number)=>`a`,()=>1n,1]])",
      r#"readonly [() => (k: number) => -1, readonly [(k: number) => "a", () => 1n, 1]]"#,
    ),
    (
      "declare const f:(<T>(...r:(T)[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([()=>`a`,()=>`a`],[()=>true],[()=>(k:number)=>true])",
      "[() => string, () => string] | [() => boolean] | [() => (k: number) => boolean]",
    ),
    (
      r#"declare const f:(<T>(...r:(Required<T>)[])=>T)|(<T>(...r:(T)[])=>T); const r=f([(k:number)=>1n,()=>true,{a:()=>"a"}],[()=>1])"#,
      r#"[(k: number) => bigint, () => true, { a: () => "a"; }] | [() => number]"#,
    ),
    (
      r#"declare const f:(<T>(...r:(T)[])=>T)|(<T>(...r:(Readonly<T>)[])=>T); const r=f([[()=>()=>-1],()=>"a"],[()=>-1,[(k:number)=>1,[()=>-1],()=>true]])"#,
      "[(() => () => number)[], () => string] | [() => number, (((k: number) => number) | (() => number)[] | (() => boolean))[]]",
    ),
    (
      "declare const f:(<T>(...r:(Required<T>)[])=>T)|(<const T>(...r:(T)[])=>T); const r=f([()=>true],[()=>-1,[()=>(k:number)=>-1]])",
      "[() => boolean] | [() => number, (() => (k: number) => -1)[]]",
    ),
    (
      r#"declare const f:(<T>(...r:(T|(()=>T))[])=>T)|(<const T>(...r:(T|(()=>T))[])=>T); const r=f([()=>1,()=>({x:1}),(k:number)=>"a"],[()=>1,1,{a:(k:number)=>"a"}])"#,
      r#"((() => number) | (() => { x: number; }) | ((k: number) => string))[] | (number | (() => number) | { a: (k: number) => "a"; })[]"#,
    ),
    (
      "declare function f<T extends any[]|readonly any[]>(x:(()=>()=>((T) | (any[]) | (()=>T))) | ((Partial<T[]>) & (Iterable<T>) & (Readonly<Partial<T>>))):[T]; const r=f(()=>()=>[(k:number)=>1])",
      "[((k: number) => 1)[]]",
    ),
    (
      r#"declare function f<T extends readonly any[]>(x:((Required<T>) | (any[]))):T; const r=f([[1,"a",(k:number)=>"a"]])"#,
      r#"[(string | number | ((k: number) => "a"))[]]"#,
    ),
    (
      "declare function f<const T extends [unknown,...unknown[]]>(x:(()=>()=>((T) | (T) | ((()=>T)[]))) | (Required<T>)):T; const r=f(()=>()=>[1n,()=>(k:number)=>1n])",
      "[unknown, ...unknown[]]",
    ),
    (
      "declare function f<const T>(x:{a:Required<Required<Readonly<T>>>,b:number}):T; const r=f({a:[(k:number)=>1],b:1})",
      "readonly [(k: number) => 1]",
    ),
    (
      r#"declare function f<T extends {}>(x:()=>((Readonly<T>) | (Partial<T>) | ((()=>number)[]))):T; const r=f(()=>[(k:number)=>"a",true])"#,
      r#"[(k: number) => "a", boolean]"#,
    ),
    (
      "declare function f<T extends object>(x:{a:Readonly<T>,b:number}):T; const r=f({a:[(k:number)=>true,(k:number)=>1n],b:1})",
      "[(k: number) => true, (k: number) => 1n]",
    ),
    (
      "declare function f<T>(x:{a:()=>((Readonly<T>) | (Required<NoInfer<T>>))}):T; const r=f({a:()=>[(k:number)=>1]})",
      "[(k: number) => 1]",
    ),
    (
      "declare function f<T>(x:({a:{b:Readonly<Pick<T,keyof T>>}}) & (object)):T; const r=f({a:{b:[()=>`a`,(k:number)=>1n]}})",
      r#"[() => "a", (k: number) => 1n]"#,
    ),
    (
      "declare function f<T extends any[]|readonly any[]>(x:{a:{b:((any[]) | ((()=>T)[]))}}):[T]; const r=f({a:{b:[-1,(k:number)=>-1]}})",
      "[any[] | readonly any[]]",
    ),
    (
      "declare function f<T>(x:((({}) | (Readonly<Partial<NoInfer<T>>>) | (()=>T))) & (NoInfer<T>)):[T]; const r=f([()=>[-1],()=>true,[()=>`a`,()=>true]])",
      "[unknown]",
    ),
    (
      "declare function f<const T extends unknown[]>(x:{a:Readonly<Pick<NoInfer<T>,keyof T>>,b:number}):T; const r=f({a:[[()=>`a`]],b:1})",
      r#"[readonly [() => "a"]]"#,
    ),
    (
      "declare function f<const T>(x:{a:(Required<T>)[]}):T; const r=f({a:[[[{a:`a`}],()=>`a`]]})",
      r#"readonly [readonly [{ readonly a: "a"; }], () => "a"]"#,
    ),
    (
      "declare function f<const T extends readonly unknown[]>(x:{a:((Readonly<T>) & (unknown[])),b:number}):[T]; const r=f({a:[[()=>1,{a(){return `a`}},()=>({x:1})],()=>[1]],b:1})",
      "[[readonly [() => number, { readonly a: () => string; }, () => { x: number; }], () => number[]]]",
    ),
    (
      r#"declare function f<T extends any[]|readonly any[]>(x:(()=>Partial<T>) | ((T) & (object) | (Partial<T>))):T; const r=f(()=>[()=>"a",{a:()=>-1},()=>`a`])"#,
      "any[] | readonly any[]",
    ),
    (
      r#"declare function f<const T extends object>(x:{a:(((Partial<T>) & (T) | ({})))[]}):[T]; const r=f({a:[[{a:()=>1n},()=>"a",`a`]]})"#,
      r#"[readonly [{ readonly a: () => 1n; }, () => "a", "a"]]"#,
    ),
    (
      "declare function f<const T>(x:{a:Readonly<Pick<NoInfer<T>,keyof T>>}):T; const r=f({a:[{a:()=>`a`},()=>1]})",
      "readonly [{ readonly a: () => string; }, () => number]",
    ),
    (
      "declare function f<const T extends readonly any[]>(x:()=>(({a:T}) | (Readonly<T>))):T; const r=f(()=>[{a(){return 1n}},()=>({x:`a`})])",
      "readonly [{ readonly a: () => 1n; }, () => { x: string; }]",
    ),
    (
      "declare function f<T extends object>(x:Partial<T>):T; const r=f([()=>1,{a(){return `a`}}])",
      r#"[() => 1, { a(): "a"; }]"#,
    ),
  ] {
    assert_type(declarations, "typeof r", expected);
  }
}
