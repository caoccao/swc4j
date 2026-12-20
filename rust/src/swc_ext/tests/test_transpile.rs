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
    |program, _| program,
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
fn test_precompile_component_names() {
  // As in the JSX transform, only a name that starts with a lowercase ASCII
  // letter is an HTML element, and `this` is the `this` expression.
  let code = r#"const a = <_Component/>;
const b = <$Component/>;
const c = <Übersicht/>;
const d = <this/>;
const e = <this.Foo/>;
const f = <my-element/>;"#;
  let expected = r#"import { jsx as _jsx, jsxTemplate as _jsxTemplate } from "custom/jsx-runtime";
const $$_tpl_1 = [
  "<my-element></my-element>"
];
const a = _jsx(_Component, null);
const b = _jsx($Component, null);
const c = _jsx(Übersicht, null);
const d = _jsx(this, null);
const e = _jsx(this.Foo, null);
const f = _jsxTemplate($$_tpl_1);
"#;
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")))
  );
}

#[test]
fn test_precompile_keeps_element_props_spread_children_and_void_children() {
  let code = r#"const a = <C icon=<Icon/> footer=<>OK</> />;
const b = <p>{...xs}</p>;
const c = <C>a{...xs}</C>;
const d = <img>{run()}</img>;
const e = <div icon=<b/>/>;"#;
  // An element or a fragment as a value without braces is converted as a
  // prop, a spread child is spread into the children, and a void element
  // with children is a `_jsx()` call, as in the automatic runtime.
  let expected = r#"import { jsx as _jsx, jsxTemplate as _jsxTemplate, jsxAttr as _jsxAttr, jsxEscape as _jsxEscape } from "custom/jsx-runtime";
const $$_tpl_1 = [
  "OK"
];
const $$_tpl_2 = [
  "<p>",
  "</p>"
];
const $$_tpl_3 = [
  "<div ",
  "></div>"
];
const $$_tpl_4 = [
  "<b></b>"
];
const a = _jsx(C, {
  icon: _jsx(Icon, null),
  footer: _jsxTemplate($$_tpl_1)
});
const b = _jsxTemplate($$_tpl_2, _jsxEscape([
  ...xs
]));
const c = _jsx(C, {
  children: [
    "a",
    ...xs
  ]
});
const d = _jsx("img", {
  children: run()
});
const e = _jsxTemplate($$_tpl_3, _jsxAttr("icon", _jsxTemplate($$_tpl_4)));
"#;
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")))
  );
}

#[test]
fn test_precompile_escapes_literal_children_once() {
  // A component receives the text as it is, and a template escapes it once.
  let code = r#"const a = <C>a{"&"}b</C>;
const b = <C>Hi {"&"} <b/></C>;
const c = <p>{"<\"'>"} &amp;</p>;
const d = <C>x &amp; {"<"}</C>;"#;
  let expected = r#"import { jsx as _jsx, jsxTemplate as _jsxTemplate } from "custom/jsx-runtime";
const $$_tpl_1 = [
  "Hi &amp; <b></b>"
];
const $$_tpl_2 = [
  "<p>&lt;&quot;&#39;&gt; &amp;</p>"
];
const a = _jsx(C, {
  children: "a&b"
});
const b = _jsx(C, {
  children: _jsxTemplate($$_tpl_1)
});
const c = _jsxTemplate($$_tpl_2);
const d = _jsx(C, {
  children: "x & <"
});
"#;
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")))
  );
}

#[test]
fn test_precompile_key_ref_and_boolean_attributes() {
  // Quoted and braced values give the same result, and a boolean attribute
  // with a literal is present if the literal is truthy, as with a variable.
  let code = r#"const a = <div key="abc" ref="r"/>;
const b = <div key={"abc"} ref={"r"}/>;
const c = <input disabled={0} checked="" readonly={-0} required={null}/>;
const d = <input disabled="disabled" checked={1} required/>;
const e = <input disabled={zero}/>;"#;
  let expected = r#"import { jsxTemplate as _jsxTemplate, jsxAttr as _jsxAttr } from "custom/jsx-runtime";
const $$_tpl_1 = [
  "<div ",
  " ",
  "></div>"
];
const $$_tpl_2 = [
  "<div ",
  " ",
  "></div>"
];
const $$_tpl_3 = [
  "<input>"
];
const $$_tpl_4 = [
  "<input disabled checked required>"
];
const $$_tpl_5 = [
  "<input ",
  ">"
];
const a = _jsxTemplate($$_tpl_1, _jsxAttr("key", "abc"), _jsxAttr("ref", "r"));
const b = _jsxTemplate($$_tpl_2, _jsxAttr("key", "abc"), _jsxAttr("ref", "r"));
const c = _jsxTemplate($$_tpl_3);
const d = _jsxTemplate($$_tpl_4);
const e = _jsxTemplate($$_tpl_5, zero ? "disabled" : "");
"#;
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")))
  );
}

#[test]
fn test_precompile_empty_fragments() {
  // Empty and comment-only fragments render nothing, also when nested, and
  // never fall back to the classic runtime.
  let code = r#"const a = <><></></>;
const b = <><>{/* c */}</></>;
const c = <><><></></></>;
const d = <>{/* c */}</>;"#;
  let expected = "const a = null;\nconst b = null;\nconst c = null;\nconst d = null;\n";
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")))
  );
}

#[test]
fn test_precompile_keys() {
  // As in the automatic runtime, the key is the last argument, so it is
  // evaluated after the props. Every key is evaluated, and the last one is
  // the key.
  let code = r#"const a = <C key={log("key")} foo={log("prop")}>{log("child")}</C>;
const b = <C key={log("first")} key={log("last")}/>;"#;
  let expected = r#"import { jsx as _jsx } from "custom/jsx-runtime";
const a = _jsx(C, {
  foo: log("prop"),
  children: log("child")
}, log("key"));
const b = _jsx(C, null, (log("first"), log("last")));
"#;
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")))
  );
}

#[test]
fn test_precompile_template_position() {
  let options = || precompile(&[], &[], Some("custom"));
  // The templates are declared before a default export that uses them.
  let expected = r#"import { jsxTemplate as _jsxTemplate } from "custom/jsx-runtime";
const $$_tpl_1 = [
  "<p></p>"
];
export default _jsxTemplate($$_tpl_1);
console.log(1);
"#;
  assert_eq!(
    expected,
    transpile(
      "a.tsx",
      MediaType::Tsx,
      "export default <p/>;\nconsole.log(1);",
      options()
    )
  );
  // The directives stay first, and the imports stay before the templates.
  let code = "\"use client\";\n\"use strict\";\nimport x from \"x\";\nexport { x };\nexport default <p>{x}</p>;";
  let expected = r#""use client";
"use strict";
import { jsxTemplate as _jsxTemplate, jsxEscape as _jsxEscape } from "custom/jsx-runtime";
import x from "x";
export { x };
const $$_tpl_1 = [
  "<p>",
  "</p>"
];
export default _jsxTemplate($$_tpl_1, _jsxEscape(x));
"#;
  assert_eq!(expected, transpile("a.tsx", MediaType::Tsx, code, options()));
}

#[test]
fn test_precompile_commonjs_script() {
  // A script requires the runtime functions that it uses after its directives.
  let code = "\"use strict\";\nconst a = <h1>Hello</h1>;\nconst b = <C a={1}/>;\nconst c = <a href={url}/>;";
  let expected = r#""use strict";
const { jsx: _jsx, jsxTemplate: _jsxTemplate, jsxAttr: _jsxAttr } = require("custom/jsx-runtime");
const $$_tpl_1 = [
  "<h1>Hello</h1>"
];
const $$_tpl_2 = [
  "<a ",
  "></a>"
];
const a = _jsxTemplate($$_tpl_1);
const b = _jsx(C, {
  a: 1
});
const c = _jsxTemplate($$_tpl_2, _jsxAttr("href", url));
"#;
  let options = TranspileOptions {
    module_kind: Some(ModuleKind::Cjs),
    ..precompile(&[], &[], Some("custom"))
  };
  assert_eq!(expected, transpile("a.jsx", MediaType::Jsx, code, options));
}

#[test]
fn test_jsx_directives_with_each_runtime() {
  // The directive is after the first statement, where it counts since swc_core 88.
  let code = "import \"side\";\n/** @jsx h */\nimport { h } from \"lib\";\nexport const el = <b/>;";
  let classic = TranspileOptions {
    jsx: Some(JsxRuntime::Classic(JsxClassicOptions::default())),
    ..Default::default()
  };
  assert_eq!(
    "import \"side\";\nimport { h } from \"lib\";\nexport const el = h(\"b\", null);\n",
    transpile("a.tsx", MediaType::Tsx, code, classic)
  );
  let automatic = TranspileOptions {
    jsx: Some(JsxRuntime::Automatic(JsxAutomaticOptions {
      development: false,
      import_source: Some("custom".to_owned()),
    })),
    ..Default::default()
  };
  assert!(
    transpile("a.tsx", MediaType::Tsx, code, automatic)
      .starts_with("error: pragma cannot be set when runtime is automatic")
  );
  // The precompile runtime keeps the import of the factory, although the
  // template does not use it, as 2.4.0 did for a directive before the first
  // statement.
  let expected = r#"import { jsxTemplate as _jsxTemplate } from "custom/jsx-runtime";
import "side";
import { h } from "lib";
const $$_tpl_1 = [
  "<b></b>"
];
export const el = _jsxTemplate($$_tpl_1);
"#;
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")))
  );
  // The import source of the options wins over `@jsxImportSource`.
  let code = "/** @jsxImportSource other */\nexport const el = <b/>;\nexport const c = <C/>;";
  let output = transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")));
  assert!(
    output.starts_with("import { jsx as _jsx, jsxTemplate as _jsxTemplate } from \"custom/jsx-runtime\";\n"),
    "{output}"
  );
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
fn test_var_decl_imports_load_before_statements() {
  // Imports and re-exports are loaded in their order, before the statements
  // and after the directives, as a module loads them before it runs.
  let code = r#""use strict";
console.log(v);
import { v } from "m";
export * from "a";
console.log(2);
import "side";
export { w } from "w";"#;
  let expected = r#""use strict";
const { v } = await import("m");
await import("a");
await import("side");
await import("w");
console.log(v);
console.log(2);
"#;
  let options = TranspileOptions {
    var_decl_imports: true,
    ..Default::default()
  };
  assert_eq!(expected, transpile("a.ts", MediaType::TypeScript, code, options));
}

#[test]
fn test_var_decl_imports_with_phases_and_namespaces() {
  let code = r#"import defer * as deferred from "a";
import source wasm from "./a.wasm";
import json from "./b.json" with { type: "json" };
import d, * as ns from "n";"#;
  // A deferred namespace and a module source keep their phase, and a module
  // with a default import and a namespace is imported once.
  let expected = r#"const deferred = await import.defer("a");
const wasm = await import.source("./a.wasm");
const { "default": json } = await import("./b.json", {
  with: {
    type: "json"
  }
});
const ns = await import("n"), { "default": d } = ns;
"#;
  let options = TranspileOptions {
    var_decl_imports: true,
    ..Default::default()
  };
  assert_eq!(expected, transpile("a.ts", MediaType::TypeScript, code, options));
}

#[test]
fn test_var_decl_imports_with_anonymous_default_class() {
  // The class is evaluated for its effects, such as static blocks.
  let code = "export default class extends build() {\n  static value = register();\n  static { init(); }\n}";
  let expected = r#"(class extends build() {
  static value = register();
  static{
    init();
  }
});
"#;
  let options = TranspileOptions {
    var_decl_imports: true,
    ..Default::default()
  };
  assert_eq!(expected, transpile("a.ts", MediaType::TypeScript, code, options));
}

#[test]
fn test_var_decl_imports_with_type_only_specifiers() {
  let code = r#"import { type T } from "m";
import { type U as V, a } from "n";
import d, { type W } from "w";
export { type X } from "x";
export type { Y } from "./y.d.ts";
export type * from "z";
const T = 42;
console.log(T, a, d);"#;
  let options = |imports_not_used_as_values, verbatim_module_syntax| TranspileOptions {
    imports_not_used_as_values,
    var_decl_imports: true,
    verbatim_module_syntax,
    ..Default::default()
  };
  // A name that is only a type may be declared again as a value.
  let expected = r#"const { a } = await import("n");
const { "default": d } = await import("w");
const T = 42;
console.log(T, a, d);
"#;
  assert_eq!(
    expected,
    transpile(
      "a.ts",
      MediaType::TypeScript,
      code,
      options(ImportsNotUsedAsValues::Remove, false)
    )
  );
  // An import with only types is kept for its side effects, as the
  // TypeScript transform keeps it.
  let expected = r#"await import("m");
const { a } = await import("n");
const { "default": d } = await import("w");
const T = 42;
console.log(T, a, d);
"#;
  assert_eq!(
    expected,
    transpile(
      "a.ts",
      MediaType::TypeScript,
      code,
      options(ImportsNotUsedAsValues::Preserve, false)
    )
  );
  // A re-export with only types is kept as well with verbatimModuleSyntax.
  let expected = r#"await import("m");
const { a } = await import("n");
const { "default": d } = await import("w");
await import("x");
const T = 42;
console.log(T, a, d);
"#;
  assert_eq!(
    expected,
    transpile(
      "a.ts",
      MediaType::TypeScript,
      code,
      options(ImportsNotUsedAsValues::Remove, true)
    )
  );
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
fn test_commonjs_with_type_only_declarations() {
  let expected = "const x = require(\"m\");\nmodule.exports = x;\n";
  // Declarations of types decide nothing and are removed, before or after
  // `import x = require()`.
  let code = "import type { T } from \"types\";\nimport x = require(\"m\");\nexport = x;";
  assert_eq!(
    expected,
    transpile("a.cts", MediaType::Cts, code, TranspileOptions::default())
  );
  let code = r#"import x = require("m");
import type { T } from "types";
import { type U, type V as W } from "u";
export type { T };
export { type U };
export type * from "t";
export type { V } from "v";
export interface I {}
export type A = string;
export declare const d: number;
export as namespace N;
export = x;"#;
  assert_eq!(
    expected,
    transpile("a.cts", MediaType::Cts, code, TranspileOptions::default())
  );
}

#[test]
fn test_commonjs_with_reserved_names() {
  // A top-level declaration would capture the names that the script refers to.
  let error = |name: &str, line: &str, column: usize| {
    format!(
      "error: SyntaxError: Duplicate identifier '{name}'. Compiler reserves name '{name}' in top level scope of a module.\n  |\n2 | {line}\n  | {}{}\n    at file:///a.cts:2:{column}",
      " ".repeat(column - 1),
      "~".repeat(name.len())
    )
  };
  let transpile_cts = |code: &str| transpile("a.cts", MediaType::Cts, code, TranspileOptions::default());
  assert_eq!(
    error("module", "const module = { exports: null };", 7),
    transpile_cts("import fs = require(\"fs\");\nconst module = { exports: null };\nexport = fs;")
  );
  assert_eq!(
    error("require", "const require = () => null;", 7),
    transpile_cts("import fs = require(\"fs\");\nconst require = () => null;")
  );
  assert_eq!(
    error("exports", "var exports = {};", 5),
    transpile_cts("export import a = Foo.Bar;\nvar exports = {};")
  );
  // Ambient declarations, declarations in nested scopes, and names that the
  // script does not refer to are fine.
  let code = r#"declare var require: any;
declare const module: any;
const exports = 1;
import fs = require("fs");
function f() { const module = fs; return module; }
export = f;"#;
  let expected = r#"const exports = 1;
const fs = require("fs");
function f() {
  const module1 = fs;
  return module1;
}
module.exports = f;
"#;
  assert_eq!(expected, transpile_cts(code));
}

#[test]
fn test_commonjs_with_es_declaration_in_either_order() {
  let expected = |line: usize, code: &str| {
    format!(
      "error: SyntaxError: 'import', and 'export' cannot be used outside of module code\n  |\n{line} | {code}\n  | {}\n    at file:///a.cts:{line}:1",
      "~".repeat(code.len())
    )
  };
  let code = "import { y } from \"y\";\nimport x = require(\"m\");\nexport = { x, y };";
  assert_eq!(
    expected(1, "import { y } from \"y\";"),
    transpile("a.cts", MediaType::Cts, code, TranspileOptions::default())
  );
  let code = "import x = require(\"m\");\nimport { y } from \"y\";\nexport = { x, y };";
  assert_eq!(
    expected(2, "import { y } from \"y\";"),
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
    |program, _| program,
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
