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

use swc_ext::*;

fn transpile_with(
  name: &str,
  media_type: MediaType,
  code: &str,
  options: TranspileOptions,
  emit: EmitOptions,
) -> String {
  let parsed = parse(
    ParseParams {
      specifier: ModuleSpecifier::parse(&format!("file:///{name}")).unwrap(),
      text: code.to_owned(),
      media_type,
      capture_tokens: false,
      scope_analysis: false,
    },
    ParseMode::Program,
    |program| program,
  )
  .unwrap();
  match parsed.transpile(&options, &emit) {
    Ok(emitted) => emitted.text,
    Err(err) => format!("error: {err}"),
  }
}

fn transpile(name: &str, media_type: MediaType, code: &str, options: TranspileOptions) -> String {
  let emit = EmitOptions {
    inline_sources: true,
    remove_comments: true,
    source_map: SourceMapOption::None,
  };
  transpile_with(name, media_type, code, options, emit)
}

fn precompile(skip_elements: &[&str], dynamic_props: &[&str], import_source: Option<&str>) -> TranspileOptions {
  let to_vec = |names: &[&str]| (!names.is_empty()).then(|| names.iter().map(|name| name.to_string()).collect());
  TranspileOptions {
    jsx: Some(JsxRuntime::Precompile(JsxPrecompileOptions {
      automatic: JsxAutomaticOptions {
        development: false,
        import_source: import_source.map(str::to_owned),
      },
      skip_elements: to_vec(skip_elements),
      dynamic_props: to_vec(dynamic_props),
    })),
    ..Default::default()
  }
}

#[test]
fn test_precompile_text_and_expression() {
  let code = "const a = <div>Hello {name}!</div>;";
  let expected = r#"import { jsxTemplate as _jsxTemplate, jsxEscape as _jsxEscape } from "preact/jsx-runtime";
const $$_tpl_1 = [
  "<div>Hello ",
  "!</div>"
];
const a = _jsxTemplate($$_tpl_1, _jsxEscape(name));
"#;
  assert_eq!(
    expected,
    transpile("a.jsx", MediaType::Jsx, code, precompile(&[], &[], Some("preact")))
  );
}

#[test]
fn test_precompile_attributes() {
  let code = r#"const a = <label className="a" htmlFor="b" strokeWidth={2} viewBox="0 0 1 1" tabIndex={-1} checked hidden title={title} key="k" data-q='"<&>'>x</label>;"#;
  let expected = r#"import { jsxTemplate as _jsxTemplate, jsxAttr as _jsxAttr } from "react/jsx-runtime";
const $$_tpl_1 = [
  '<label class="a" for="b" stroke-width="2" viewBox="0 0 1 1" tabindex="-1" checked ',
  " ",
  " ",
  ' data-q="&quot;&lt;&amp;&gt;">x</label>'
];
const a = _jsxTemplate($$_tpl_1, _jsxAttr("hidden", true), _jsxAttr("title", title), _jsxAttr("key", "k"));
"#;
  assert_eq!(
    expected,
    transpile("a.jsx", MediaType::Jsx, code, precompile(&[], &[], None))
  );
}

#[test]
fn test_precompile_void_and_empty_elements() {
  let code = r#"const a = <p><br></br><img src="a.png" /><div /></p>;"#;
  let expected = r#"import { jsxTemplate as _jsxTemplate } from "react/jsx-runtime";
const $$_tpl_1 = [
  '<p><br><img src="a.png"><div></div></p>'
];
const a = _jsxTemplate($$_tpl_1);
"#;
  assert_eq!(
    expected,
    transpile("a.jsx", MediaType::Jsx, code, precompile(&[], &[], None))
  );
}

#[test]
fn test_precompile_components_and_spreads() {
  let code = r#"const a = <Foo bar="1" baz={2} key={id}>text<span>child</span></Foo>;
const b = <Foo {...props} />;
const c = <div {...props} id="x" />;"#;
  let expected = r#"import { jsx as _jsx, jsxTemplate as _jsxTemplate } from "react/jsx-runtime";
const $$_tpl_1 = [
  "text<span>child</span>"
];
const a = _jsx(Foo, {
  bar: "1",
  baz: 2,
  children: _jsxTemplate($$_tpl_1)
}, id);
const b = _jsx(Foo, {
  ...props
});
const c = _jsx("div", {
  ...props,
  id: "x"
});
"#;
  assert_eq!(
    expected,
    transpile("a.jsx", MediaType::Jsx, code, precompile(&[], &[], None))
  );
}

#[test]
fn test_precompile_fragments() {
  let code = "const a = <></>;\nconst b = <>text</>;\nconst c = <><b>bold</b>{name}</>;";
  let expected = r#"import { jsxTemplate as _jsxTemplate, jsxEscape as _jsxEscape } from "react/jsx-runtime";
const $$_tpl_1 = [
  "text"
];
const $$_tpl_2 = [
  "<b>bold</b>",
  ""
];
const a = null;
const b = _jsxTemplate($$_tpl_1);
const c = _jsxTemplate($$_tpl_2, _jsxEscape(name));
"#;
  assert_eq!(
    expected,
    transpile("a.jsx", MediaType::Jsx, code, precompile(&[], &[], None))
  );
}

#[test]
fn test_precompile_skip_elements_and_dynamic_props() {
  // 2.4.0 panicked on a dynamic property with an expression as its value.
  let code = r#"const a = <main class={cls} hidden><a href="/">home</a></main>;"#;
  let expected = r#"import { jsx as _jsx, jsxTemplate as _jsxTemplate, jsxAttr as _jsxAttr } from "react/jsx-runtime";
const $$_tpl_1 = [
  "<main ",
  " ",
  ">",
  "</main>"
];
const a = _jsxTemplate($$_tpl_1, _jsxAttr("class", cls), _jsxAttr("hidden", true), _jsx("a", {
  href: "/",
  children: "home"
}));
"#;
  let options = precompile(&["a"], &["class", "hidden"], None);
  assert_eq!(expected, transpile("a.jsx", MediaType::Jsx, code, options));
}

#[test]
fn test_var_decl_imports() {
  let code = r#"import "./side.ts";
import d, { a, b as c } from "./m.ts";
import * as ns from "./ns.ts";
import type { T } from "./t.ts";
import json from "./d.json" with { type: "json" };
export * from "./all.ts";
export { a };
export const x: T = { d, a, c, ns, json };
export default function f() {}"#;
  let expected = r#"await import("./side.ts");
const { "default": d, a, "b": c } = await import("./m.ts");
const ns = await import("./ns.ts");
const { "default": json } = await import("./d.json", {
  with: {
    type: "json"
  }
});
await import("./all.ts");
const x = {
  d,
  a,
  c,
  ns,
  json
};
function f() {}
"#;
  let options = TranspileOptions {
    var_decl_imports: true,
    ..Default::default()
  };
  assert_eq!(expected, transpile("a.ts", MediaType::TypeScript, code, options));
}

#[test]
fn test_commonjs() {
  let code = r#"import fs = require("fs");
export import path = require("path");
import type t = require("t");
import deep = A.B.C;
export = { fs, path, deep };"#;
  // 2.4.0 dropped the last name of `A.B.C`.
  let expected = r#"const fs = require("fs");
const path = require("path");
exports.path = path;
const deep = A.B.C;
module.exports = {
  fs,
  path,
  deep
};
"#;
  assert_eq!(
    expected,
    transpile("a.cts", MediaType::Cts, code, TranspileOptions::default())
  );
}

#[test]
fn test_commonjs_with_es_export() {
  let code = "import fs = require(\"fs\");\nexport const a = fs;";
  let expected = r#"error: SyntaxError: 'import', and 'export' cannot be used outside of module code
  |
2 | export const a = fs;
  | ~~~~~~~~~~~~~~~~~~~~
    at file:///a.cts:2:1"#;
  assert_eq!(
    expected,
    transpile("a.cts", MediaType::Cts, code, TranspileOptions::default())
  );
}

#[test]
fn test_jsx_ignored_outside_jsx_files() {
  let options = TranspileOptions {
    jsx: Some(JsxRuntime::default()),
    ..Default::default()
  };
  assert_eq!(
    "const a = 1;\n",
    transpile("a.ts", MediaType::TypeScript, "const a: number = 1;", options)
  );
}

#[test]
fn test_recovered_errors_that_prevent_transpiling() {
  let code = "export const a = b ?? c || d;";
  let expected = r#"error: SyntaxError: Nullish coalescing operator(??) requires parens when mixing with logical operators
  |
1 | export const a = b ?? c || d;
  |                  ~~~~~~~~~~~
    at file:///a.ts:1:18"#;
  assert_eq!(
    expected,
    transpile("a.ts", MediaType::TypeScript, code, TranspileOptions::default())
  );
}

/// swc panics while transpiling an assignment to a parenthesized call. This
/// pins the behavior until swc is upgraded.
#[test]
#[should_panic(expected = "assignment-target wrappers must contain an assignable expression")]
fn test_swc_panic_on_assignment_to_parenthesized_call() {
  transpile(
    "a.js",
    MediaType::JavaScript,
    "(f()) += 1;",
    TranspileOptions::default(),
  );
}

#[test]
fn test_transform_errors() {
  let code = "namespace Outer {\n  import fs = require(\"fs\");\n  export const read = fs.readFileSync;\n}";
  let expected = "error: Import declarations in a namespace cannot reference a module. at file:///a.ts:2:3";
  assert_eq!(
    expected,
    transpile("a.ts", MediaType::TypeScript, code, TranspileOptions::default())
  );
}

#[test]
fn test_source_maps() {
  let code = "const a: number = 1;";
  let emit = |source_map, inline_sources| EmitOptions {
    inline_sources,
    remove_comments: true,
    source_map,
  };
  let options = TranspileOptions::default;
  let separate = transpile_with(
    "a.ts",
    MediaType::TypeScript,
    code,
    options(),
    emit(SourceMapOption::Separate, true),
  );
  assert_eq!("const a = 1;\n", separate);
  let inline = transpile_with(
    "a.ts",
    MediaType::TypeScript,
    code,
    options(),
    emit(SourceMapOption::Inline, true),
  );
  assert!(inline.starts_with("const a = 1;\n//# sourceMappingURL=data:application/json;base64,"));
  let parsed = parse(
    ParseParams {
      specifier: ModuleSpecifier::parse("file:///a.ts").unwrap(),
      text: code.to_owned(),
      media_type: MediaType::TypeScript,
      capture_tokens: false,
      scope_analysis: false,
    },
    ParseMode::Program,
    |program| program,
  )
  .unwrap();
  let with_sources = parsed
    .transpile(&options(), &emit(SourceMapOption::Separate, true))
    .unwrap()
    .source_map
    .unwrap();
  assert!(with_sources.contains(r#""sources":["file:///a.ts"]"#));
  assert!(with_sources.contains(r#""sourcesContent":["const a: number = 1;"]"#));
  let without_sources = parsed
    .transpile(&options(), &emit(SourceMapOption::Separate, false))
    .unwrap()
    .source_map
    .unwrap();
  assert!(!without_sources.contains("sourcesContent"));
}
