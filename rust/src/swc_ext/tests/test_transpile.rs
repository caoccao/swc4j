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

use swc_ext::*;

fn transpile_with(
  name: &str,
  media_type: MediaType,
  code: &str,
  options: TranspileOptions,
  emit: EmitOptions,
) -> String {
  let parsed = parse(
    ParseParams::new(
      ModuleSpecifier::parse(&format!("file:///{name}")).unwrap(),
      code.to_owned(),
      media_type,
    ),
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
  let expected = r#"import { jsxTemplate as _jsxTemplate } from "preact/jsx-runtime";
const $$_tpl_1 = [
  "<div>Hello ",
  "!</div>"
];
const a = _jsxTemplate($$_tpl_1, [
  name
]);
"#;
  assert_eq!(
    expected,
    transpile("a.jsx", MediaType::Jsx, code, precompile(&[], &[], Some("preact")))
  );
}

#[test]
fn test_precompile_attributes() {
  let code = r#"const a = <label className="a" htmlFor="b" strokeWidth={2} viewBox="0 0 1 1" tabIndex={-1} checked hidden title={title} data-q='"<&>'>x</label>;"#;
  let expected = r#"import { jsxTemplate as _jsxTemplate, jsxAttr as _jsxAttr } from "react/jsx-runtime";
const $$_tpl_1 = [
  '<label class="a" for="b" strokeWidth="2" viewBox="0 0 1 1" tabindex="-1" checked',
  "",
  ' data-q="&quot;&lt;&amp;&gt;">x</label>'
];
const a = _jsxTemplate($$_tpl_1, ((attr)=>attr && " " + attr)(_jsxAttr("hidden", true)), ((attr)=>attr && " " + attr)(_jsxAttr("title", title)));
"#;
  assert_eq!(
    expected,
    transpile(
      "a.jsx",
      MediaType::Jsx,
      code,
      precompile(&[], &["hidden", "title"], None)
    )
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
  // The children of a component are a list, as in the automatic runtime.
  let expected = r#"import { jsx as _jsx } from "react/jsx-runtime";
const a = _jsx(Foo, {
  bar: "1",
  baz: 2,
  children: [
    "text",
    _jsx("span", {
      children: "child"
    })
  ]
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
  let expected = r#"import { jsxTemplate as _jsxTemplate } from "react/jsx-runtime";
const $$_tpl_1 = [
  "text"
];
const $$_tpl_2 = [
  "<b>bold</b>",
  ""
];
const a = null;
const b = _jsxTemplate($$_tpl_1);
const c = _jsxTemplate($$_tpl_2, [
  name
]);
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
  "<main",
  "",
  ">",
  "</main>"
];
const a = _jsxTemplate($$_tpl_1, ((attr)=>attr && " " + attr)(_jsxAttr("class", cls)), ((attr)=>attr && " " + attr)(_jsxAttr("hidden", true)), _jsx("a", {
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
const a = _jsx(_Component, {});
const b = _jsx($Component, {});
const c = _jsx(Übersicht, {});
const d = _jsx(this, {});
const e = _jsx(this.Foo, {});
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
  let expected = r#"import { jsx as _jsx, Fragment as _Fragment, jsxTemplate as _jsxTemplate } from "custom/jsx-runtime";
const $$_tpl_1 = [
  "<p>",
  "</p>"
];
const a = _jsx(C, {
  icon: _jsx(Icon, {}),
  footer: _jsx(_Fragment, {
    children: "OK"
  })
});
const b = _jsxTemplate($$_tpl_1, [
  ...xs
]);
const c = _jsx(C, {
  children: [
    "a",
    ...xs
  ]
});
const d = _jsx("img", {
  children: run()
});
const e = _jsx("div", {
  icon: _jsx("b", {})
});
"#;
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")))
  );
}

#[test]
fn test_precompile_escapes_literal_children_once() {
  // A component receives each child as it is, as in the automatic runtime,
  // and a template escapes the text once.
  let code = r#"const a = <C>a{"&"}b</C>;
const b = <C>Hi {"&"} <b/></C>;
const c = <p>{"<\"'>"} &amp;</p>;
const d = <C>x &amp; {"<"}</C>;"#;
  let expected = r#"import { jsx as _jsx, jsxTemplate as _jsxTemplate } from "custom/jsx-runtime";
const $$_tpl_1 = [
  "<p>&lt;&quot;&#39;&gt; &amp;</p>"
];
const a = _jsx(C, {
  children: [
    "a",
    "&",
    "b"
  ]
});
const b = _jsx(C, {
  children: [
    "Hi ",
    "&",
    " ",
    _jsx("b", {})
  ]
});
const c = _jsxTemplate($$_tpl_1);
const d = _jsx(C, {
  children: [
    "x & ",
    "<"
  ]
});
"#;
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")))
  );
}

#[test]
fn test_precompile_key_ref_and_boolean_attributes() {
  // Keep the original values and let the runtime decide attribute presence.
  let code = r#"const a = <div key="abc" ref="r"/>;
const b = <div key={"abc"} ref={"r"}/>;
const c = <input disabled={0} checked="" readonly={-0} required={null}/>;
const d = <input disabled="disabled" checked={1} required/>;
const e = <input disabled={zero}/>;"#;
  let expected = r#"import { jsx as _jsx } from "custom/jsx-runtime";
const a = _jsx("div", {
  ref: "r"
}, "abc");
const b = _jsx("div", {
  ref: "r"
}, "abc");
const c = _jsx("input", {
  disabled: 0,
  checked: "",
  readonly: -0,
  required: null
});
const d = _jsx("input", {
  disabled: "disabled",
  checked: 1,
  required: true
});
const e = _jsx("input", {
  disabled: zero
});
"#;
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")))
  );
}

/// Parses generated JavaScript as a module, which must succeed.
fn assert_javascript(code: &str) {
  let parsed = parse(
    ParseParams::new(
      ModuleSpecifier::parse("file:///output.mjs").unwrap(),
      code.to_owned(),
      MediaType::Mjs,
    ),
    ParseMode::Module,
    |program, _| program,
  );
  assert!(parsed.is_ok(), "{code}");
}

#[test]
fn test_precompile_quoted_values() {
  // A quoted value is JSX, where a backslash is not an escape and an entity
  // is decoded, so its JSX spelling is not reused as JavaScript.
  let code = "const a = <div key=\"a&amp;b\" ref=\"\\\" data-x=\"c\\d\"/>;\nconst b = <div key=\"first\nsecond\"/>;";
  let expected = r#"import { jsx as _jsx } from "custom/jsx-runtime";
const a = _jsx("div", {
  ref: "\\",
  "data-x": "c\\d"
}, "a&b");
const b = _jsx("div", {}, "first\nsecond");
"#;
  let output = transpile(
    "a.tsx",
    MediaType::Tsx,
    code,
    precompile(&[], &["data-x"], Some("custom")),
  );
  assert_eq!(expected, output);
  assert_javascript(&output);
}

#[test]
fn test_precompile_runtime_props() {
  // The props of a runtime call are those of the automatic runtime: an empty
  // object without attributes, the JSX names, `__proto__` as an own prop, and
  // `children` as the content.
  let code = r#"const a = <C/>;
const b = <div className="foo" {...p} onClick={f}/>;
const c = <C xlink:href="hello" __proto__={{ id: 1 }}/>;
const d = <div children="Hi"/>;
const e = <div children={a}>b</div>;"#;
  let expected = r#"import { jsx as _jsx } from "custom/jsx-runtime";
const a = _jsx(C, {});
const b = _jsx("div", {
  className: "foo",
  ...p,
  onClick: f
});
const c = _jsx(C, {
  "xlink:href": "hello",
  ["__proto__"]: {
    id: 1
  }
});
const d = _jsx("div", {
  children: "Hi"
});
const e = _jsx("div", {
  children: a,
  children: "b"
});
"#;
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")))
  );
}

#[test]
fn test_precompile_key_after_spread() {
  // A key after a spread overrides the key in the spread, so the element is
  // created with `createElement`, as in the automatic runtime.
  let code = "const a = <C {...p} key=\"new\">x</C>;\nconst b = <C key=\"new\" {...p}/>;";
  let expected = r#"import { jsx as _jsx } from "custom/jsx-runtime";
import { createElement as _createElement } from "custom";
const a = _createElement(C, {
  ...p,
  key: "new",
  children: "x"
});
const b = _jsx(C, {
  ...p
}, "new");
"#;
  let options = precompile(&[], &[], Some("custom"));
  assert_eq!(expected, transpile("a.tsx", MediaType::Tsx, code, options.clone()));
  let code = "const a = <C {...p} key=\"new\"/>;";
  let expected = "const { createElement: _createElement } = require(\"custom\");\nconst a = _createElement(C, {\n  ...p,\n  key: \"new\"\n});\n";
  let mut commonjs = options.clone();
  commonjs.module_kind = Some(ModuleKind::Cjs);
  assert_eq!(expected, transpile("a.jsx", MediaType::Jsx, code, commonjs));
  // A key needs a value.
  let error = transpile("a.tsx", MediaType::Tsx, "const c = <C key=\"new\" key/>;", options);
  assert_eq!(
    "error: The value of property 'key' should not be empty at file:///a.tsx:1:24",
    error
  );
}

#[test]
fn test_precompile_children_of_components() {
  // A fragment occupies one slot, including when its child is an array.
  let code = r#"const a = <C>{1}{2}</C>;
const b = <C>{1}{/* c */}</C>;
const c = <C>{false}{x}</C>;
const d = <C><>{[a, b]}</>{c}</C>;"#;
  let expected = r#"import { jsx as _jsx, Fragment as _Fragment } from "custom/jsx-runtime";
const a = _jsx(C, {
  children: [
    1,
    2
  ]
});
const b = _jsx(C, {
  children: 1
});
const c = _jsx(C, {
  children: [
    false,
    x
  ]
});
const d = _jsx(C, {
  children: [
    _jsx(_Fragment, {
      children: [
        a,
        b
      ]
    }),
    c
  ]
});
"#;
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")))
  );
}

#[test]
fn test_precompile_white_space_and_numbers() {
  // As in the automatic runtime, white space is trimmed only at line breaks,
  // and only spaces and tabs, so a nonbreaking space stays. Numbers are
  // written as JavaScript writes them.
  let code = "const a = <C title=\"  lead\" name=\"&nbsp;foo\"> hi </C>;\nconst b = <p>hello&nbsp;</p>;\nconst c = <p>\n  a\n  b \n</p>;\nconst d = <div data-a={-0} data-b={1e30} data-c={-1e-7}>{1e-8}{0.5}</div>;";
  let expected = "import { jsx as _jsx, jsxTemplate as _jsxTemplate } from \"custom/jsx-runtime\";\nconst $$_tpl_1 = [\n  \"<p>hello\u{a0}</p>\"\n];\nconst $$_tpl_2 = [\n  \"<p>a b</p>\"\n];\nconst $$_tpl_3 = [\n  '<div data-a=\"0\" data-b=\"1e+30\" data-c=\"-1e-7\">1e-80.5</div>'\n];\nconst a = _jsx(C, {\n  title: \"  lead\",\n  name: \"\u{a0}foo\",\n  children: \" hi \"\n});\nconst b = _jsxTemplate($$_tpl_1);\nconst c = _jsxTemplate($$_tpl_2);\nconst d = _jsxTemplate($$_tpl_3);\n";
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
const b = _jsx(C, {}, (log("first"), log("last")));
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
import { jsxTemplate as _jsxTemplate } from "custom/jsx-runtime";
import x from "x";
export { x };
const $$_tpl_1 = [
  "<p>",
  "</p>"
];
export default _jsxTemplate($$_tpl_1, [
  x
]);
"#;
  assert_eq!(expected, transpile("a.tsx", MediaType::Tsx, code, options()));
}

#[test]
fn test_precompile_commonjs_script() {
  // A script requires the runtime functions that it uses after its directives.
  let code = "\"use strict\";\nconst a = <h1>Hello</h1>;\nconst b = <C a={1}/>;\nconst c = <a href={url}/>;";
  let expected = r#""use strict";
const { jsx: _jsx, jsxTemplate: _jsxTemplate } = require("custom/jsx-runtime");
const $$_tpl_1 = [
  "<h1>Hello</h1>"
];
const a = _jsxTemplate($$_tpl_1);
const b = _jsx(C, {
  a: 1
});
const c = _jsx("a", {
  href: url
});
"#;
  let options = TranspileOptions {
    module_kind: Some(ModuleKind::Cjs),
    ..precompile(&[], &[], Some("custom"))
  };
  assert_eq!(expected, transpile("a.jsx", MediaType::Jsx, code, options));
}

#[test]
fn test_jsx_development_fields_and_keys() {
  for development in [false, true] {
    let run = |code: &str| {
      transpile(
        "a.tsx",
        MediaType::Tsx,
        code,
        TranspileOptions {
          jsx: Some(JsxRuntime::Automatic(JsxAutomaticOptions {
            development,
            import_source: None,
          })),
          ..Default::default()
        },
      )
    };
    for name in ["__self", "__source"] {
      let js = run(&format!("<C><D {name}={{this}}/></C>;"));
      assert!(js.contains(name), "{js}");
      assert_eq!(development, js.contains("file:///a.tsx:1:7"), "{js}");
    }
    let js = run("<C __self={this} __source={here}/>;");
    assert_eq!(
      if development { 2 } else { 0 },
      js.matches("already supplies").count(),
      "{js}"
    );
    for attrs in [
      "key=<D/>",
      "key=<>Hi</>",
      "key=<D/> key=<>Hi</>",
      "{...p} key=<D/>",
      "key=<>Hi</> {...p}",
    ] {
      let js = run(&format!("const v=<C {attrs}/>;"));
      assert!(!js.contains('<') && !js.starts_with("error:"), "{js}");
      assert_javascript(&js);
    }
  }
}

#[test]
fn test_jsx_factory_validation() {
  let run = |jsx, code: &str| {
    transpile(
      "a.tsx",
      MediaType::Tsx,
      code,
      TranspileOptions {
        jsx,
        ..Default::default()
      },
    )
  };
  for jsx in [
    Some(JsxRuntime::default()),
    Some(JsxRuntime::Automatic(Default::default())),
    precompile(&[], &[], None).jsx,
  ] {
    for directive in ["@jsx a.", "@jsxFrag a.", "@jsx class"] {
      let js = run(jsx.clone(), &format!("const a=1;\n/** {directive} */\nconst b=2;"));
      assert!(
        js.starts_with("error: Invalid @jsx") && js.contains("file:///a.tsx:2:1"),
        "{js}"
      );
    }
    assert!(run(jsx, "/** @jsx a. */ <C/>;").contains("file:///a.tsx:1:1"));
  }
  let classic = |factory: &str, fragment: &str| {
    Some(JsxRuntime::Classic(JsxClassicOptions {
      factory: factory.into(),
      fragment_factory: fragment.into(),
    }))
  };
  for bad in ["", "bad.", "h extra", "h;", "/* missing */"] {
    for (jsx, option) in [(classic(bad, "F"), "factory"), (classic("h", bad), "fragmentFactory")] {
      let js = run(jsx, "<C/>;");
      assert!(js.starts_with("error:") && js.contains(option), "{bad} {js}");
    }
  }
  let js = run(classic("UI.h /* ok */", "UI.F"), "<><C/></>;");
  assert!(js.contains("UI.h(UI.F,") && js.contains("UI.h(C,"), "{js}");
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
  // The directive alone keeps the import. The exported binding must
  // remain a vnode because another module can inspect it.
  let expected = r#"import { jsx as _jsx } from "custom/jsx-runtime";
import "side";
import { h } from "lib";
export const el = _jsx("b", {});
"#;
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")))
  );
  // The file directive overrides the configured import source.
  let code = "/** @jsxImportSource other */\nexport default <b/>;\nexport const c = <C/>;";
  let output = transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("custom")));
  assert!(
    output.starts_with("import { jsx as _jsx, jsxTemplate as _jsxTemplate } from \"other/jsx-runtime\";\n"),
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
const { "default": d, a, "b": c } = ((ns)=>{
  if (!("default" in ns)) throw new SyntaxError("Missing export 'default'");
  if (!("a" in ns)) throw new SyntaxError("Missing export 'a'");
  if (!("b" in ns)) throw new SyntaxError("Missing export 'b'");
  return ns;
})(await import("./m.ts"));
const ns = await import("./ns.ts");
const { "default": json } = ((ns)=>{
  if (!("default" in ns)) throw new SyntaxError("Missing export 'default'");
  return ns;
})(await import("./d.json", {
  with: {
    type: "json"
  }
}));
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
const { v } = ((ns)=>{
  if (!("v" in ns)) throw new SyntaxError("Missing export 'v'");
  return ns;
})(await import("m"));
await import("a");
await import("side");
((ns)=>{
  if (!("w" in ns)) throw new SyntaxError("Missing export 'w'");
  return ns;
})(await import("w"));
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
const { "default": json } = ((ns)=>{
  if (!("default" in ns)) throw new SyntaxError("Missing export 'default'");
  return ns;
})(await import("./b.json", {
  with: {
    type: "json"
  }
}));
const ns = ((ns)=>{
  if (!("default" in ns)) throw new SyntaxError("Missing export 'default'");
  return ns;
})(await import("n")), { "default": d } = ns;
"#;
  let options = TranspileOptions {
    var_decl_imports: true,
    ..Default::default()
  };
  assert_eq!(expected, transpile("a.ts", MediaType::TypeScript, code, options));
}

#[test]
fn test_var_decl_imports_with_anonymous_default_class() {
  // The class is evaluated for its effects, such as static blocks, and its
  // name is still `default` when they run.
  let code = "export default class extends build() {\n  static value = register(this.name);\n  static { init(); }\n}";
  let expected = r#"({
  default: class extends build() {
    static value = register(this.name);
    static{
      init();
    }
  }
});
"#;
  let options = TranspileOptions {
    var_decl_imports: true,
    ..Default::default()
  };
  assert_eq!(
    expected,
    transpile("a.ts", MediaType::TypeScript, code, options.clone())
  );
  let code = "export default (class { static name2 = this.name; });";
  let expected = "({\n  default: class {\n    static name2 = this.name;\n  }\n});\n";
  assert_eq!(expected, transpile("a.ts", MediaType::TypeScript, code, options));
}

#[test]
fn test_var_decl_imports_with_directives() {
  let options = TranspileOptions {
    var_decl_imports: true,
    ..Default::default()
  };
  // A string after an import is not a directive, so the load goes before it.
  let code = "import \"register\";\n\"use server\";\nrun();";
  assert_eq!(
    "await import(\"register\");\n\"use server\";\nrun();\n",
    transpile("a.ts", MediaType::TypeScript, code, options.clone())
  );
  let code = "\"use client\";\nimport \"register\";\nrun();";
  assert_eq!(
    "\"use client\";\nawait import(\"register\");\nrun();\n",
    transpile("a.ts", MediaType::TypeScript, code, options.clone())
  );
  // Without a load before it, it stays an expression.
  let code = "import type { T } from \"t\";\n\"use server\";\nrun();";
  assert_eq!(
    "(\"use server\");\nrun();\n",
    transpile("a.ts", MediaType::TypeScript, code, options.clone())
  );
  let code = "export default \"use strict\";\nrun();";
  assert_eq!(
    "(\"use strict\");\nrun();\n",
    transpile("a.ts", MediaType::TypeScript, code, options)
  );
}

#[test]
fn test_var_decl_imports_with_comments() {
  // A load takes the place of its declaration, so the comments before and
  // after the declaration stay before and after the load.
  let code = "// Copyright\nimport { a } from \"a\"; // trailing\nconsole.log(a);";
  let emit = EmitOptions {
    inline_sources: false,
    remove_comments: false,
    source_map: SourceMapOption::None,
  };
  let options = TranspileOptions {
    var_decl_imports: true,
    ..Default::default()
  };
  assert_eq!(
    "// Copyright\nconst { a } = ((ns)=>{\n  if (!(\"a\" in ns)) throw new SyntaxError(\"Missing export 'a'\");\n  return ns;\n})(await import(\"a\")); // trailing\nconsole.log(a);\n",
    transpile_with("a.ts", MediaType::TypeScript, code, options, emit)
  );
}

#[test]
fn test_var_decl_imports_with_types() {
  let options = |verbatim_module_syntax, imports_not_used_as_values| TranspileOptions {
    imports_not_used_as_values,
    var_decl_imports: true,
    verbatim_module_syntax,
    ..Default::default()
  };
  // An export of a name that is only a type is removed, as without this
  // option.
  for code in [
    "interface Model {}\nexport default Model;",
    "type Model = string;\nexport default Model;",
    "import type { Model } from \"types\";\nexport default Model;",
  ] {
    assert_eq!(
      "",
      transpile(
        "a.ts",
        MediaType::TypeScript,
        code,
        options(false, ImportsNotUsedAsValues::Remove)
      ),
      "{code}"
    );
  }
  let code = "interface Model {}\nconst Model = 1;\nexport default Model;";
  assert_eq!(
    "const Model = 1;\nModel;\n",
    transpile(
      "a.ts",
      MediaType::TypeScript,
      code,
      options(false, ImportsNotUsedAsValues::Remove)
    )
  );
  // A name that the code uses only in types is not loaded, unless
  // `verbatimModuleSyntax` is set, and a name that it does not use at all is
  // loaded, so that a REPL can use it later.
  let code =
    "import { Foo, Bar, Baz } from \"types\";\nimport * as ns from \"ns\";\nlet thing: Foo = Bar;\nlet t: ns.T;";
  assert_eq!(
    "const { Bar, Baz } = ((ns)=>{\n  if (!(\"Bar\" in ns)) throw new SyntaxError(\"Missing export 'Bar'\");\n  if (!(\"Baz\" in ns)) throw new SyntaxError(\"Missing export 'Baz'\");\n  return ns;\n})(await import(\"types\"));\nlet thing = Bar;\nlet t;\n",
    transpile(
      "a.ts",
      MediaType::TypeScript,
      code,
      options(false, ImportsNotUsedAsValues::Remove)
    )
  );
  assert_eq!(
    "const { Bar, Baz } = ((ns)=>{\n  if (!(\"Bar\" in ns)) throw new SyntaxError(\"Missing export 'Bar'\");\n  if (!(\"Baz\" in ns)) throw new SyntaxError(\"Missing export 'Baz'\");\n  return ns;\n})(await import(\"types\"));\nawait import(\"ns\");\nlet thing = Bar;\nlet t;\n",
    transpile(
      "a.ts",
      MediaType::TypeScript,
      code,
      options(false, ImportsNotUsedAsValues::Preserve)
    )
  );
  assert_eq!(
    "const { Foo, Bar, Baz } = ((ns)=>{\n  if (!(\"Foo\" in ns)) throw new SyntaxError(\"Missing export 'Foo'\");\n  if (!(\"Bar\" in ns)) throw new SyntaxError(\"Missing export 'Bar'\");\n  if (!(\"Baz\" in ns)) throw new SyntaxError(\"Missing export 'Baz'\");\n  return ns;\n})(await import(\"types\"));\nconst ns = await import(\"ns\");\nlet thing = Bar;\nlet t;\n",
    transpile(
      "a.ts",
      MediaType::TypeScript,
      code,
      options(true, ImportsNotUsedAsValues::Remove)
    )
  );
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
  let expected = r#"const { a } = ((ns)=>{
  if (!("a" in ns)) throw new SyntaxError("Missing export 'a'");
  return ns;
})(await import("n"));
const { "default": d } = ((ns)=>{
  if (!("default" in ns)) throw new SyntaxError("Missing export 'default'");
  return ns;
})(await import("w"));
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
const { a } = ((ns)=>{
  if (!("a" in ns)) throw new SyntaxError("Missing export 'a'");
  return ns;
})(await import("n"));
const { "default": d } = ((ns)=>{
  if (!("default" in ns)) throw new SyntaxError("Missing export 'default'");
  return ns;
})(await import("w"));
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
const { a } = ((ns)=>{
  if (!("a" in ns)) throw new SyntaxError("Missing export 'a'");
  return ns;
})(await import("n"));
const { "default": d } = ((ns)=>{
  if (!("default" in ns)) throw new SyntaxError("Missing export 'default'");
  return ns;
})(await import("w"));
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
  let expected = r#""use strict";
const fs = require("fs");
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
  let expected = "\"use strict\";\nconst x = require(\"m\");\nmodule.exports = x;\n";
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
  // A `var` in a block or a loop is in the scope of the script as well.
  assert_eq!(
    error("require", "if (true) { var require = () => 99; }", 17),
    transpile_cts("import fs = require(\"fs\");\nif (true) { var require = () => 99; }\nexport = fs;")
  );
  assert_eq!(
    error("exports", "for (var exports of []) {}", 10),
    transpile_cts("export import a = Foo.Bar;\nfor (var exports of []) {}")
  );
  // Node.js passes them to the module as parameters, so a lexical declaration
  // of one of them is a syntax error, whether the script refers to it or not.
  assert_eq!(
    error("exports", "const exports = 1;", 7),
    transpile_cts("import fs = require(\"fs\");\nconst exports = 1;\nexport = fs;")
  );
  assert_eq!(
    error("require", "class require {}", 7),
    transpile_cts("export = 2;\nclass require {}")
  );
  // Ambient declarations, declarations in nested scopes, and a `var` or a
  // function that the script does not refer to are fine.
  let code = r#"declare var require: any;
declare const module: any;
var exports = 1;
import fs = require("fs");
function f() { const module = fs; var require = 1; return module; }
export = f;"#;
  let expected = r#""use strict";
var exports = 1;
const fs = require("fs");
function f() {
  const module1 = fs;
  var require1 = 1;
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
fn test_commonjs_with_only_type_declarations() {
  // CommonJS output of a module whose declarations are all types is a script,
  // so the JSX runtime is required, not imported.
  let options = |jsx: JsxRuntime| TranspileOptions {
    jsx: Some(jsx),
    module_kind: Some(ModuleKind::Cjs),
    ..Default::default()
  };
  let automatic = JsxRuntime::Automatic(JsxAutomaticOptions {
    development: false,
    import_source: Some("preact".to_owned()),
  });
  let expected = "\"use strict\";\nconst { jsx: _jsx } = require(\"preact/jsx-runtime\");\nmodule.exports = _jsx(C, {\n  prop: 3\n});\n";
  for code in [
    "import type lib = require(\"x\");\nmodule.exports = <C prop={3}/>;",
    "import type { X } from \"x\";\nmodule.exports = <C prop={3}/>;",
  ] {
    assert_eq!(
      expected,
      transpile("a.tsx", MediaType::Tsx, code, options(automatic.clone()))
    );
    let precompile = precompile(&[], &[], Some("preact")).jsx.unwrap();
    assert_eq!(expected, transpile("a.tsx", MediaType::Tsx, code, options(precompile)));
  }
}

#[test]
fn test_commonjs_with_emptied_imports() {
  // An import or a re-export with only specifiers of types loads the module if
  // the options keep it, as without CommonJS output.
  let code = "import { type T } from \"register\";\nexport { type U } from \"reexport\";\nexport = 1;";
  let options = |imports_not_used_as_values, verbatim_module_syntax| TranspileOptions {
    imports_not_used_as_values,
    verbatim_module_syntax,
    ..Default::default()
  };
  assert_eq!(
    "\"use strict\";\nmodule.exports = 1;\n",
    transpile(
      "a.cts",
      MediaType::Cts,
      code,
      options(ImportsNotUsedAsValues::Remove, false)
    )
  );
  assert_eq!(
    "\"use strict\";\nrequire(\"register\");\nmodule.exports = 1;\n",
    transpile(
      "a.cts",
      MediaType::Cts,
      code,
      options(ImportsNotUsedAsValues::Preserve, false)
    )
  );
  assert_eq!(
    "\"use strict\";\nrequire(\"register\");\nrequire(\"reexport\");\nmodule.exports = 1;\n",
    transpile(
      "a.cts",
      MediaType::Cts,
      code,
      options(ImportsNotUsedAsValues::Remove, true)
    )
  );
  // Declarations of types are always removed.
  let code = "import type { T } from \"register\";\nexport type { U } from \"reexport\";\nexport = 1;";
  assert_eq!(
    "\"use strict\";\nmodule.exports = 1;\n",
    transpile(
      "a.cts",
      MediaType::Cts,
      code,
      options(ImportsNotUsedAsValues::Preserve, true)
    )
  );
}

#[test]
fn test_commonjs_with_types_of_other_kinds() {
  // A default interface and a namespace with only types are types too, in
  // either order.
  let expected = "\"use strict\";\nconst fs = require(\"node:fs\");\nconsole.log(fs);\n";
  for code in [
    "export default interface Shape { size: number }\nexport namespace N { export interface I {} }\nimport fs = require(\"node:fs\");\nconsole.log(fs);",
    "import fs = require(\"node:fs\");\nexport namespace N { export interface I {} }\nexport default interface Shape { size: number }\nconsole.log(fs);",
  ] {
    assert_eq!(
      expected,
      transpile("a.cts", MediaType::Cts, code, TranspileOptions::default())
    );
  }
  // A namespace with a value is not.
  let code = "import fs = require(\"node:fs\");\nexport namespace N { export const a = fs; }";
  assert!(
    transpile("a.cts", MediaType::Cts, code, TranspileOptions::default())
      .starts_with("error: SyntaxError: 'import', and 'export' cannot be used outside of module code")
  );
}

#[test]
fn test_commonjs_constant_enum_paths() {
  for (decl, key) in [
    ("namespace K {export const k='E'}", "K.k"),
    ("enum K {k='E'}", "K.k"),
    ("const k=['E'] as const", "k[0]"),
    ("const k=Object.freeze({e:'E'})", "k.e"),
    ("const {k}={k:'E'} as const", "k"),
    ("const k:'E'='E'; const alias=k", "alias"),
    ("let k='E' as const", "k"),
    ("function key():'E'{return 'E'}", "key()"),
  ] {
    let code = format!("{decl}; namespace N{{export const enum E{{A=42}}}} export=N?.[{key}]?.A");
    let js = transpile("a.ts", MediaType::TypeScript, &code, TranspileOptions::default());
    assert!(js.contains("module.exports = 42;"), "{code}\n{js}");
  }
  for (code, value) in [
    (
      "declare global {namespace N{const enum E{A=42}}} namespace N{export const enum E{A=7}} export=N.E.A",
      7,
    ),
    (
      "const enum K{E='E'} namespace N{export const enum E{A=42}} export=N[K['E']].A",
      42,
    ),
    (
      "const key='E'; namespace N {export const enum E {A=42}} export=N[key].A",
      42,
    ),
    (
      "const enum K{E='E'} namespace N{export const enum E{A=42} export const v=1} export=N[K.E].A",
      42,
    ),
    (
      "const key='E'; namespace N{export const enum E{A=42} export const v=1} export=N[key]?.A",
      42,
    ),
    ("const enum E{A=4,B=E?.A} export=E.B", 4),
    ("const enum E{A=4,B=E?.['A']+2} export=E.B", 6),
    ("namespace N {export const k=42} const enum E{A=N.k} export=E.A", 42),
    (
      "namespace N {export const k=1+2} import v=N.k; const enum E{A=v} export=E.A",
      3,
    ),
    (
      "declare global {namespace N{const enum E{A=42}}} type N=string; export=N.E.A",
      42,
    ),
    (
      "declare global {namespace N{const enum E{A=42}}} namespace N{export type X=string} export=N?.E.A",
      42,
    ),
  ] {
    let js = transpile("a.ts", MediaType::TypeScript, code, TranspileOptions::default());
    assert!(js.contains(&format!("module.exports = {value};")), "{code}\n{js}");
  }
  for code in [
    "declare const k:string; namespace N{export const enum E{A=42}} export=N[k].A",
    "const enum E{A=E?.Missing} export=E.A",
    "namespace N {export let k=42} const enum E{A=N.k} export=E.A",
    "const k=v, v=k; const enum E{A=k} export=E.A",
  ] {
    let js = transpile("a.ts", MediaType::TypeScript, code, TranspileOptions::default());
    assert!(js.contains("Cannot resolve const enum member"), "{code}\n{js}");
  }
}

#[test]
fn test_commonjs_export_of_types() {
  // An export of a name that is only a type is removed, as TypeScript does,
  // unless the name is a value too.
  for code in [
    "import type { Foo } from \"types\";\nexport = Foo;",
    "interface Foo {}\nexport = Foo;",
    "type globalThis=string; export=globalThis",
    "type Intl=string; export=Intl",
    "interface Reflect{} export=Reflect",
    "type Date=string; export=Date",
    "declare global {namespace Date {type T=string}} import V=Date.T; export=V",
    "declare global {namespace Date {namespace T {type K=string}}} import V=globalThis.Date.T.K; export=V",
    "declare global {namespace Promise {namespace T {type K=string}}} import V=globalThis.Promise.T.K; export=V",
    "type Foo = string;\nexport = Foo;",
    "namespace Foo { export type T = string; }\nexport = Foo.T;",
  ] {
    assert_eq!(
      "",
      transpile("a.cts", MediaType::Cts, code, TranspileOptions::default()),
      "{code}"
    );
  }
  let code = "interface Foo {}\nconst Foo = 1;\nexport = Foo;";
  assert_eq!(
    "\"use strict\";\nconst Foo = 1;\nmodule.exports = Foo;\n",
    transpile("a.cts", MediaType::Cts, code, TranspileOptions::default())
  );
}

#[test]
fn test_commonjs_export_assignment_at_end() {
  // As in TypeScript, `module.exports` is assigned after the statements, which
  // may declare the value.
  let code = "export = value;\nconst value = 1;\nconsole.log(\"body\");";
  assert_eq!(
    "\"use strict\";\nconst value = 1;\nconsole.log(\"body\");\nmodule.exports = value;\n",
    transpile("a.cts", MediaType::Cts, code, TranspileOptions::default())
  );
  let expected = r#"error: SyntaxError: Duplicate identifier 'export='.
  |
2 | export = 2;
  | ~~~~~~~~~~~
    at file:///a.cts:2:1"#;
  assert_eq!(
    expected,
    transpile(
      "a.cts",
      MediaType::Cts,
      "export = 1;\nexport = 2;",
      TranspileOptions::default()
    )
  );
}

#[test]
fn test_commonjs_module_kind_by_code() {
  // A `.ts` or `.tsx` file may be either kind, so its code decides.
  let code = "import fs = require(\"node:fs\");\nexport = fs;";
  let expected = "\"use strict\";\nconst fs = require(\"node:fs\");\nmodule.exports = fs;\n";
  assert_eq!(
    expected,
    transpile("a.ts", MediaType::TypeScript, code, TranspileOptions::default())
  );
  assert_eq!(
    expected,
    transpile("a.tsx", MediaType::Tsx, code, TranspileOptions::default())
  );
  assert_eq!(
    expected,
    transpile("a.cts", MediaType::Cts, code, TranspileOptions::default())
  );
  // ES output cannot have them, as in TypeScript.
  let error = transpile("a.mts", MediaType::Mts, code, TranspileOptions::default());
  assert!(
    error.starts_with("error: Import assignment cannot be used when targeting ECMAScript modules."),
    "{error}"
  );
  assert!(
    error.contains("Export assignment cannot be used when targeting ECMAScript modules."),
    "{error}"
  );
  let esm = TranspileOptions {
    module_kind: Some(ModuleKind::Esm),
    ..Default::default()
  };
  let error = transpile("a.ts", MediaType::TypeScript, code, esm.clone());
  assert!(error.starts_with("error: Import assignment cannot be used"), "{error}");
  // An alias is fine in ES output.
  let code = "import x = A.B;\nexport default x;";
  assert_eq!(
    "const x = A.B;\nexport default x;\n",
    transpile("a.ts", MediaType::TypeScript, code, esm)
  );
}

#[test]
fn test_commonjs_in_declaration_files() {
  // A declaration file declares only types, so it has no code, in either kind.
  let code = "import x = require(\"m\");\nimport type { T } from \"types\";\nexport = x;";
  for (name, media_type) in [
    ("a.d.ts", MediaType::Dts),
    ("a.d.cts", MediaType::Dcts),
    ("a.d.mts", MediaType::Dmts),
  ] {
    for module_kind in [ModuleKind::Cjs, ModuleKind::Esm] {
      let options = TranspileOptions {
        module_kind: Some(module_kind),
        ..Default::default()
      };
      assert_eq!("", transpile(name, media_type, code, options), "{name} {module_kind:?}");
    }
  }
}

#[test]
fn test_jsx_commonjs_require_conflict() {
  for jsx in [
    Some(JsxRuntime::Automatic(Default::default())),
    precompile(&[], &[], None).jsx,
  ] {
    let run = |code: &str| {
      transpile(
        "a.tsx",
        MediaType::Tsx,
        code,
        TranspileOptions {
          jsx: jsx.clone(),
          module_kind: Some(ModuleKind::Cjs),
          ..Default::default()
        },
      )
    };
    for value in ["<C/>", "<></>", "<div/>"] {
      let js = run(&format!("function require() {{}} export = {value};"));
      assert!(
        js.contains("Duplicate identifier 'require'") && js.contains("file:///a.tsx:1:10"),
        "{js}"
      );
    }
    for fragment in ["<></>", "<>{/* comment */}</>", "<><></></>"] {
      let js = run(&format!(
        "function require(){{return 42;}} {fragment}; export=require();"
      ));
      if matches!(jsx, Some(JsxRuntime::Precompile(_))) {
        assert!(
          js.contains("null;") && js.contains("module.exports = require();"),
          "{js}"
        );
      } else {
        assert!(js.contains("Duplicate identifier 'require'"), "{js}");
      }
    }
    for expression in ["<C><></></C>", "[<></>]"] {
      let js = run(&format!("function require(){{}} {expression}; export=require();"));
      assert!(js.contains("Duplicate identifier 'require'"), "{js}");
    }
    let js = run("function require() {} export = require();");
    assert!(
      js.contains("function require()") && js.contains("module.exports = require();"),
      "{js}"
    );
  }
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
fn test_diagnostic_batches() {
  for (jsx, input, column) in [(false, "export const a=1;", 3), (true, "<class.Y/>;", 4)] {
    let options = TranspileOptions {
      jsx: Some(JsxRuntime::Automatic(Default::default())),
      module_kind: Some(if jsx { ModuleKind::Esm } else { ModuleKind::Cjs }),
      ..Default::default()
    };
    let code = ["\r\n", "\r", "\n", "\u{2028}", "\u{2029}"]
      .iter()
      .enumerate()
      .map(|(i, sep)| format!("\t{}{sep}", input.replace("const a", &format!("const a{i}"))))
      .collect::<String>();
    let prefix = "/*🌳é*/\t".repeat(80);
    let compact = format!("x();\r\n{prefix}{input}");
    let errors = transpile("a.tsx", MediaType::Tsx, &compact, options.clone());
    assert!(
      errors.ends_with(&format!("file:///a.tsx:2:{}", 80 * 8 + column - 2)),
      "{errors}"
    );
    if !jsx {
      assert!(
        errors.contains(&format!("2 | ...*🌳é*/  {}export const a=1;", "/*🌳é*/  ".repeat(7))),
        "{errors}"
      );
    }
    let errors = transpile("a.tsx", MediaType::Tsx, &code, options);
    for line in 1..=5 {
      assert_eq!(
        errors.matches(&format!("file:///a.tsx:{line}:{column}")).count(),
        1,
        "{errors}"
      );
    }
  }
}

#[test]
fn test_transform_error_after_each_line_terminator() {
  // The position of a transform error counts lines as the syntax errors do.
  let options = TranspileOptions {
    jsx: Some(JsxRuntime::Automatic(JsxAutomaticOptions::default())),
    ..Default::default()
  };
  for separator in ["\n", "\r", "\r\n", "\u{2028}", "\u{2029}"] {
    let code = format!("const a=1;{separator}/** @jsx h */{separator}const b=<p/>;");
    assert_eq!(
      "error: pragma cannot be set when runtime is automatic at file:///a.tsx:2:1",
      transpile("a.tsx", MediaType::Tsx, &code, options.clone()),
      "{separator:?}"
    );
  }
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
    ParseParams::new(
      ModuleSpecifier::parse("file:///a.ts").unwrap(),
      code.to_owned(),
      MediaType::TypeScript,
    ),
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

#[test]
fn test_source_maps_of_generated_code() {
  // Loads and templates map to the declarations and the JSX they come from.
  let emit = EmitOptions {
    inline_sources: true,
    remove_comments: true,
    source_map: SourceMapOption::Separate,
  };
  let var_decl_imports = TranspileOptions {
    var_decl_imports: true,
    ..Default::default()
  };
  for (name, media_type, code, options) in [
    (
      "a.js",
      MediaType::JavaScript,
      "import \"register\";",
      var_decl_imports.clone(),
    ),
    (
      "a.js",
      MediaType::JavaScript,
      "export * from \"lib\";",
      var_decl_imports,
    ),
    ("a.jsx", MediaType::Jsx, "<p>hello</p>;", precompile(&[], &[], None)),
    ("a.jsx", MediaType::Jsx, "<>hello</>;", precompile(&[], &[], None)),
  ] {
    let parsed = parse(
      ParseParams::new(
        ModuleSpecifier::parse(&format!("file:///{name}")).unwrap(),
        code.to_owned(),
        media_type,
      ),
      ParseMode::Program,
      |program, _| program,
    )
    .unwrap();
    let source_map = parsed.transpile(&options, &emit).unwrap().source_map.unwrap();
    assert!(
      source_map.contains(&format!(r#""sources":["file:///{name}"]"#)),
      "{source_map}"
    );
    assert!(source_map.contains("\"sourcesContent\":["), "{source_map}");
    assert!(source_map.contains("AAAA"), "{source_map}");
  }
}

#[test]
fn test_commonjs_hoists_aliases_and_erased_bindings() {
  let emit = EmitOptions {
    inline_sources: false,
    remove_comments: true,
    source_map: SourceMapOption::None,
  };
  for scope_analysis in [false, true] {
    let run = |text: &str| {
      let source = parse(
        ParseParams {
          scope_analysis,
          ..ParseParams::new(
            ModuleSpecifier::parse("file:///a.cts").unwrap(),
            text.to_owned(),
            MediaType::Cts,
          )
        },
        ParseMode::Program,
        |program, _| program,
      )
      .unwrap();
      source.transpile(&TranspileOptions::default(), &emit).unwrap().text
    };
    for stmt in [
      "if (true) { var Foo = 3; }",
      "for (var {Foo} of [{Foo:3}]) {}",
      "{var [Foo] = [3]}",
    ] {
      let output = run(&format!("interface Foo {{}} {stmt} export = Foo;"));
      assert!(output.ends_with("module.exports = Foo;\n"), "{output}");
    }
    assert!(!run("interface Foo {} function f() { var Foo = 3; } export = Foo;").contains("module.exports"));
    assert_eq!(
      "",
      run("namespace A { export type B = string } import B = A.B; import C = B; export = C;")
    );
    let merged =
      run("namespace A { export type B = string } namespace A { export const v = 3; } import C = A.v; export = C;");
    let erased = run("namespace A { export type T=number; } namespace A {export const x=1;} import T=A.T; export = T;");
    assert!(
      !erased.contains("A.T") && !erased.contains("module.exports"),
      "{erased}"
    );
    assert!(merged.contains("const C = A.v;"), "{merged}");
    assert!(merged.contains("module.exports = C;\n"), "{merged}");
    assert_eq!(
      "\"use strict\";\nmodule.exports = 1;\n",
      run("namespace module { export type T = number } export = 1;")
    );
    assert_eq!(
      "\"use strict\";\nvar module;\n",
      run("interface T {} export = T; var module;")
    );
    for (name, target) in [("X", "N.x"), ("fs", "require(\"node:fs\")")] {
      let output = run(&format!(
        "namespace N {{ export const x = 42; }} export = {name}; import {name} = {target};"
      ));
      assert!(
        output.contains(&format!("const {name} = {target};\nmodule.exports = {name};")),
        "{output}"
      );
    }
    for (param, live) in [("", true), ("X: number", false)] {
      let output = run(&format!(
        "namespace N {{ export const x=42; }} function read({param}) {{ return X; }} import X=N.x; type T=typeof X; export = read;"
      ));
      assert_eq!(live, output.contains("const X = N.x;"), "{output}");
      assert!(output.contains("return X;"), "{output}");
    }
    for code in [
      "interface X {} namespace N {export const y=1;} import X=N.y; export = X;",
      "namespace M {export const y=1;} namespace N {export interface Y {}} namespace N {export import Y=M.y;} import X=N.Y; export = X;",
      "namespace M {export const y=1;} namespace N {export import Y=M.y;} namespace N {export interface Y {}} import X=N.Y; export = X;",
      "namespace N.S {export const v=1;} import A=N; import B=A; import X=B.S.v; export = X;",
      "declare namespace N {const y:number;} import X=N.y; export = X;",
    ] {
      let output = run(code);
      assert!(
        output.contains("const X = ") && output.contains("module.exports = X;"),
        "{output}"
      );
    }
    for code in [
      "interface X {} namespace N {export interface Y {}} import X=N.Y; export = X;",
      "namespace N {export namespace S {export interface T {}} export const a=1;} import X=N.S.T; export = X;",
      "namespace N.S {export interface T {}} namespace N {export const v=1;} import X=N.S.T; export = X;",
      "namespace N {export interface T {} export const a=1;} import A=N; import B=A; import X=B.T; export = X;",
      "declare namespace Types {interface X {}} import X=Types.X; export = X;",
      "declare namespace Types {interface X {}} export = Types;",
      "declare namespace Types {interface X {} const v:number;} import X=Types.X; export = X;",
    ] {
      let output = run(code);
      assert!(
        !output.contains("module.exports") && !output.contains("const "),
        "{code} => {output}"
      );
    }
    assert!(run("import X=Y; import Y=X; export = X;").contains("module.exports = X;"));
  }
}

#[test]
fn test_declaration_files_have_no_executable_body() {
  for media_type in [MediaType::Dts, MediaType::Dcts, MediaType::Dmts] {
    for module_kind in [None, Some(ModuleKind::Esm), Some(ModuleKind::Cjs)] {
      for var_decl_imports in [false, true] {
        let options = TranspileOptions {
          module_kind,
          var_decl_imports,
          ..Default::default()
        };
        for code in [
          "import fs = require('fs'); export default fs;",
          "import fs = require('fs'); export {fs};",
          "import 'side'; declare const a:1; export = a;",
          "export class C { m(): void; } export enum E { A } export * from 'lib';",
          "declare class C {} declare enum E { A }",
        ] {
          assert_eq!("", transpile("a.d.ts", media_type, code, options.clone()), "{code}");
        }
      }
    }
  }
}

#[test]
fn test_import_assignment_module_selection() {
  let code = "import fs = require('node:fs'); export type Stats = fs.Stats;";
  let run = |code: &str, options| transpile("a.ts", MediaType::TypeScript, code, options);
  assert_eq!("", run(code, Default::default()));
  assert_eq!(
    "export const n = 1;\n",
    run(
      "import fs = require('node:fs'); import Stats=fs.Stats; type A=Stats; export const n=1;",
      Default::default()
    )
  );
  assert_eq!(
    "",
    run(
      "namespace X {export type T=number;} import T=X.T; export default T;",
      Default::default()
    )
  );
  assert_eq!(
    "export const a = 1;\n",
    run(&format!("{code} export const a = 1;"), Default::default())
  );
  assert_eq!(
    "const a = 3;\n",
    run(
      "namespace X { export type T=number; } import T=X.T; const a:T=3;",
      Default::default()
    )
  );
  for options in [
    TranspileOptions {
      verbatim_module_syntax: true,
      ..Default::default()
    },
    TranspileOptions {
      imports_not_used_as_values: ImportsNotUsedAsValues::Preserve,
      ..Default::default()
    },
  ] {
    assert!(run(code, options).contains("require("));
  }
  assert!(run("import fs = require('node:fs'); fs.readFile();", Default::default()).contains("require("));
  let esm = |code: &str, verbatim_module_syntax| {
    transpile(
      "a.mts",
      MediaType::Mts,
      code,
      TranspileOptions {
        verbatim_module_syntax,
        ..Default::default()
      },
    )
  };
  assert_eq!("", esm(code, false));
  assert_eq!("", esm("import fs = require('node:fs');", false));
  assert!(esm(code, true).starts_with("error: Import assignment"));
  assert!(esm("import fs = require('node:fs'); fs.readFile();", false).starts_with("error: Import assignment"));
}

#[test]
fn test_commonjs_final_script_checks() {
  for (media, module_kind) in [(MediaType::Cts, None), (MediaType::TypeScript, Some(ModuleKind::Cjs))] {
    let run = |code: &str| {
      transpile(
        "a.cts",
        media,
        code,
        TranspileOptions {
          module_kind,
          ..Default::default()
        },
      )
    };
    for code in [
      "export const n: number = 4;",
      "import { x } from 'lib'; console.log(x);",
      "import x = require('x'); await x(); export = x;",
      "for await (const x of xs) f(x);",
      "function f() { return import.meta.url; }",
      "namespace module { export const x = 1; } export = 1;",
    ] {
      let result = run(code);
      assert!(
        result.starts_with("error: SyntaxError:") && result.contains("file:///a.cts:1:"),
        "{code} => {result}"
      );
    }
    for name in ["__filename", "__dirname", "module", "require", "exports"] {
      for prefix in ["", "export {};", "export = 1;"] {
        let result = run(&format!("{prefix}const {name} = 1;"));
        assert!(result.contains(&format!("Duplicate identifier '{name}'")), "{result}");
      }
      assert!(!run(&format!("function f() {{ const {name} = 1; }}")).starts_with("error:"));
    }
    assert!(run("async function f(){ await import('m'); }").contains("await import("));
    assert!(run("export = 3; 'use strict'; f();").starts_with("\"use strict\";\n('use strict');"));
    // The code of a `.cts` file is strict, and so is a file with an import or an export.
    let directive = if module_kind.is_none() { "\"use strict\";\n" } else { "" };
    let result = run("'use client'; interface X {} 'use server'; f();");
    assert!(
      result.starts_with(&format!("'use client';\n{directive}('use server');")),
      "{result}"
    );
    let result = run("'use client'; interface X {} 'use server'; export = 1;");
    assert!(
      result.starts_with("'use client';\n\"use strict\";\n('use server');\n"),
      "{result}"
    );
    // The source already has the directive, or no code that needs it.
    let result = run("'use client'; 'use strict'; import 'm'; export = 1;");
    assert!(
      result.starts_with("'use client';\n'use strict';\nrequire(\"m\");\n"),
      "{result}"
    );
    assert_eq!("", run("export {};"));
  }
}

#[test]
fn test_commonjs_jsx_after_type_stripping() {
  let run = |code: &str, jsx| {
    transpile(
      "a.tsx",
      MediaType::Tsx,
      code,
      TranspileOptions {
        jsx: Some(jsx),
        module_kind: Some(ModuleKind::Cjs),
        ..Default::default()
      },
    )
  };
  let code = "let a = 1;\n/** @jsx h */\nimport type { X } from 'm';\nconst x = <C/>;";
  assert!(run(code, JsxRuntime::default()).contains("h(C, null)"));
  let automatic = JsxRuntime::Automatic(Default::default());
  assert!(run(code, automatic.clone()).starts_with("error: pragma cannot be set"));
  for jsx in [automatic.clone(), precompile(&[], &[], None).jsx.unwrap()] {
    for prefix in ["import { T } from 'm';", "export {};", "import 'side';"] {
      let output = run(&format!("{prefix} const x: T = <C/>;"), jsx.clone());
      assert!(
        output.contains("require(\"react/jsx-runtime\")") && !output.contains("import "),
        "{output}"
      );
      if prefix.contains("side") {
        assert!(output.contains("require(\"side\")"));
      }
    }
    assert!(run(&code.replace("@jsx h", "@jsxImportSource preact"), jsx).contains("require(\"preact/jsx-runtime\")"));
  }
  let output = transpile(
    "a.tsx",
    MediaType::Tsx,
    "function C() {return null;} namespace N {export const x=1;} import X=N.x; const y=<C n={X}/>;",
    TranspileOptions {
      jsx: Some(automatic),
      ..Default::default()
    },
  );
  assert!(
    output.starts_with("import ") && !output.contains("require("),
    "{output}"
  );
}

#[test]
fn test_variable_imports_after_type_stripping() {
  let options = TranspileOptions {
    var_decl_imports: true,
    ..Default::default()
  };
  let run = |code: &str, options| transpile("a.ts", MediaType::TypeScript, code, options);
  for usage in [
    "export type { Foo };",
    "export { type Foo };",
    "export default interface A extends Foo {}",
    "declare class C extends Foo {}",
  ] {
    let code = format!("import {{ Foo }} from 'foo'; {usage}");
    assert_eq!("", run(&code, options.clone()), "{usage}");
    assert_eq!(
      "await import(\"foo\");\n",
      run(
        &code,
        TranspileOptions {
          imports_not_used_as_values: ImportsNotUsedAsValues::Preserve,
          ..options.clone()
        }
      )
    );
    assert!(
      run(
        &code,
        TranspileOptions {
          verbatim_module_syntax: true,
          ..options.clone()
        }
      )
      .contains("const { Foo }")
    );
  }
  for code in [
    "import { Foo } from 'foo'; export {Foo as F}; type T=Foo;",
    "import * as Foo from 'foo'; export {Foo}; type T=Foo.T;",
  ] {
    assert_eq!(1, run(code, options.clone()).matches("await import(").count());
  }
  let output = run(
    "namespace N {export const x=1;} export import y = N.x; export const z=y;",
    options.clone(),
  );
  assert!(
    output.contains("const y = N.x;") && output.contains("const z = y;") && !output.contains("export "),
    "{output}"
  );
  for code in [
    "import {x} from 'm'; type X = typeof x; 'use server'; f();",
    "interface X {} 'use server'; f();",
    "export default 'use server' as const; f();",
  ] {
    let output = run(code, options.clone());
    assert!(output.starts_with("('use server');"), "{output}");
  }
  for class in ["class {} as any", "(class {})!", "class {} satisfies Object"] {
    let output = run(&format!("export default ({class});"), options.clone());
    assert!(output.contains("default: class"), "{output}");
  }
  let jsx = Some(JsxRuntime::default());
  for (name, code) in [
    ("React", "import React from 'm'; const c: React.ReactElement=<div/>;"),
    (
      "h",
      "/** @jsx h */ import {h} from 'm'; type T=typeof h; const c=<div/>;",
    ),
    (
      "F",
      "/** @jsxFrag F */ import {F} from 'm'; type T=typeof F; const c=<>x</>;",
    ),
  ] {
    let output = transpile(
      "a.tsx",
      MediaType::Tsx,
      code,
      TranspileOptions {
        jsx: jsx.clone(),
        ..options.clone()
      },
    );
    assert!(output.contains("await import(") && output.contains(name), "{output}");
  }
  for import in ["import {a} from 'a'", "import a from 'a'"] {
    let output = transpile_with(
      "a.ts",
      MediaType::TypeScript,
      &format!("{import} // trailing\nconsole.log(a);"),
      options.clone(),
      EmitOptions {
        inline_sources: false,
        remove_comments: false,
        source_map: SourceMapOption::None,
      },
    );
    assert!(output.contains("await import(\"a\")); // trailing\n"), "{output}");
  }
  let output = transpile(
    "a.cts",
    MediaType::Cts,
    "'use client'; init(); import {type T} from 'register'; require('local'); export {type U} from 'more'; export = 1;",
    TranspileOptions {
      verbatim_module_syntax: true,
      ..options
    },
  );
  assert_eq!(
    "'use client';\n\"use strict\";\nrequire(\"register\");\nrequire(\"more\");\ninit();\nrequire('local');\nmodule.exports = 1;\n",
    output
  );
}

#[test]
fn test_precompile_runtime_managed_values() {
  let run = |code: &str| transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("preact")));
  for code in [
    "<textarea value='x'/>",
    "<textarea value={v}/>",
    "<input defaultValue='x' defaultChecked/>",
    "<input defaultValue={v} defaultChecked={b}/>",
    "<select value='b'><option value='b'>B</option></select>",
    "<select value={v}><optgroup><option value={v}>V</option></optgroup></select>",
    "<div aria-hidden={false} aria-expanded={true} data-a={b} draggable={false}/>",
    "<div id='a' id='b'/>",
    "<div id={a()} id={b()}/>",
    "<div className='a' class='b'/>",
  ] {
    let output = run(code);
    assert!(
      output.contains("jsx as _jsx") && !output.contains("jsxTemplate"),
      "{code} => {output}"
    );
  }
  let output = run("const v = <C><></><>{1}{2}</>{3}</C>;");
  assert_eq!(2, output.matches("_jsx(_Fragment,").count(), "{output}");
  let output = run("const a = Object.freeze(['&']); const v = <div>{a}{a}{...a}{get()}</div>;");
  assert_eq!(1, output.matches("get()").count());
  assert_eq!(2, output.matches("[\n  a\n]").count(), "{output}");
  assert!(
    !output.contains("jsxEscape") && !output.contains("Array.isArray"),
    "{output}"
  );
}

#[test]
fn test_precompile_keys_and_namespaced_dynamic_props() {
  let run = |code: &str| {
    transpile(
      "a.tsx",
      MediaType::Tsx,
      code,
      precompile(
        &[],
        &["key", "xlink:href", "custom:Mixed", "aria-hidden"],
        Some("preact"),
      ),
    )
  };
  for code in [
    "<div key/>",
    "<C key/>",
    "<div><span key/></div>",
    "<div {...props} key/>",
  ] {
    let output = run(code);
    assert!(
      output.starts_with("error: The value of property 'key' should not be empty at file:///a.tsx:1:"),
      "{output}"
    );
  }
  let output = run("<svg><use xlink:href='#a' custom:Mixed='b'/></svg>");
  assert!(
    output.contains("_jsxAttr(\"xlink:href\", \"#a\")") && output.contains("_jsxAttr(\"custom:Mixed\", \"b\")"),
    "{output}"
  );
  let output = run("<div aria-hidden={flag}/>");
  assert!(
    output.contains("jsx as _jsx") && !output.contains("jsxAttr"),
    "{output}"
  );
}

#[test]
fn test_precompile_surrogates_and_entity_spaces() {
  let run = |code: &str| transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("preact")));
  let output = run(r#"export default <div id={"\uD800"}>{"\uD800"}{"\uDC00"}</div>;"#);
  assert!(!output.contains('\u{fffd}'), "{output}");
  assert_eq!(2, output.to_uppercase().matches("\\UD800").count(), "{output}");
  assert_eq!(1, output.to_uppercase().matches("\\UDC00").count(), "{output}");
  for (text, expected) in [
    ("hi&#32;\n there", "hi  there"),
    ("hi\n &#x20;there", "hi  there"),
    ("hi&#9;\n there", "hi\t there"),
    ("hi\n &#9;there", "hi \tthere"),
  ] {
    let output = run(&format!("const x=<C>{text}</C>; const y=<p>{text}</p>;"));
    assert_eq!(2, output.matches(expected).count(), "{output}");
  }
}

/// An alias of a script is a property of the global object, which other scripts can use, unless it is only a type.
#[test]
fn test_script_aliases() {
  for (code, expected) in [
    ("namespace N {export const k=1} import V=N.k;", "var V = N.k;"),
    ("namespace N {export const k=1} import V=N.k; V;", "var V = N.k;"),
    (
      "namespace N {export const k=1} import V=N.k; let x: typeof V;",
      "var V = N.k;",
    ),
    ("import V=globalThis;", "var V = globalThis;"),
    ("import V=Intl.Collator;", "var V = Intl.Collator;"),
    (
      "declare namespace Intl {interface Collator {}} import V=Intl.Collator;",
      "var V = Intl.Collator;",
    ),
    ("declare namespace N {const k: number} import V=N.k;", "var V = N.k;"),
    ("import G=globalThis; import V=G.Date;", "var V = G.Date;"),
    ("namespace N {export type T=1} import V=N.T; let x: V;", ""),
    ("namespace N {export const enum E {A=1}} import V=N.E; V.A;", ""),
    ("import V=Intl.CollatorOptions;", ""),
    ("namespace N {export const k=1} import V=N.k; export {};", ""),
    (
      "namespace N {export const k=1} import V=N.k; V; export {};",
      "const V = N.k;",
    ),
  ] {
    for module_kind in [None, Some(ModuleKind::Cjs)] {
      let options = TranspileOptions {
        module_kind,
        ..Default::default()
      };
      let js = transpile("a.ts", MediaType::TypeScript, code, options);
      assert_eq!(js.contains(" V = "), !expected.is_empty(), "{code}\n{js}");
      assert!(js.contains(expected), "{code}\n{js}");
    }
  }
  // Such a file is always a module, whatever its code is.
  for (name, media_type) in [("a.mts", MediaType::Mts), ("a.cts", MediaType::Cts)] {
    let run = |code: &str| transpile(name, media_type, code, Default::default());
    let js = run("namespace N {export const k=1} import V=N.k;");
    assert!(!js.contains(" V = "), "{name}\n{js}");
    let js = run("namespace N {export const k=1} import V=N.k; V;");
    assert!(js.contains("const V = N.k;"), "{name}\n{js}");
  }
}

#[test]
fn test_script_and_local_constant_enums() {
  for prefix in ["", "namespace Other {export type T=string} "] {
    for access in ["E?.A", "E?.['A']"] {
      let code = format!("{prefix}declare const enum E{{A=42}} {access}");
      let js = transpile("a.ts", MediaType::TypeScript, &code, TranspileOptions::default());
      assert_eq!(js.trim(), "42;", "{code}");
    }
  }
  for code in [
    "const enum E{A=-0} Object.is(E.A,-0)",
    "function f(){const enum E{A=-0} return Object.is(E.A,-0)} export=f()",
    "{const enum E{A=-0} (globalThis as any).r=Object.is(E.A,-0)} export=(globalThis as any).r",
  ] {
    let js = transpile("a.ts", MediaType::TypeScript, code, TranspileOptions::default());
    assert!(js.contains("Object.is(0, -0)") && !js.contains("E."), "{code}\n{js}");
  }
}

#[test]
fn test_script_resolution_and_function_directives() {
  for (media, kind) in [(MediaType::Cjs, None), (MediaType::JavaScript, Some(ModuleKind::Cjs))] {
    for prefix in ["", "function f(){ return 1; }"] {
      let code = format!("{prefix} if (true) {{ function f() {{return 42;}} }} console.log(f());");
      let output = transpile(
        "a.js",
        media,
        &code,
        TranspileOptions {
          module_kind: kind,
          ..Default::default()
        },
      );
      assert!(
        output.contains("function f()") && !output.contains("f1") && output.contains("console.log(f())"),
        "{output}"
      );
    }
  }
  for var_decl_imports in [false, true] {
    let run = |code: &str| {
      transpile(
        "a.ts",
        MediaType::TypeScript,
        code,
        TranspileOptions {
          var_decl_imports,
          ..Default::default()
        },
      )
    };
    for code in [
      "type T = number; 'use strict'; f();",
      "import type {X} from 'x'; 'use server'; f();",
      "function f(x = 1) { type T = number; 'use strict'; return x; } export = f;",
      "const f = (...xs: number[]) => { interface I {} 'use strict'; return xs; };",
      "class C { f({x}) { type T = number; 'use strict'; return x; } }",
      "function f(){ 'use client'; type T = string; 'use server'; return this; }",
    ] {
      let output = run(code);
      assert!(
        output.contains("('use strict');") || output.contains("('use server');"),
        "{code} => {output}"
      );
      assert_javascript(&output);
    }
    assert!(run("function f(){ 'use strict'; return this; }").contains("  'use strict';"));
  }
}

#[test]
fn test_import_liveness_in_namespaces_and_class_keys() {
  let run = |code: &str, var_decl_imports| {
    transpile(
      "a.ts",
      MediaType::TypeScript,
      code,
      TranspileOptions {
        var_decl_imports,
        ..Default::default()
      },
    )
  };
  assert_eq!(
    "export const a = 1;\n",
    run("import M = require('a'); export const a=1;", false)
  );
  assert_eq!("", run("import M=require('a');", false));
  assert!(run("import M=require('a');", true).contains("require("));
  for import in ["import X = require('./a');", "import * as X from './a';"] {
    for repl in [false, true] {
      for body in [
        "namespace N {import Alias = X.T; export type T = Alias; export const a=1;}",
        "class C {declare [X.sym]: string}",
        "abstract class C {abstract [X.sym](): void;}",
      ] {
        let output = run(&format!("{import} {body} export const k=1;"), repl);
        assert!(
          output.contains("const k = 1;") && !output.contains("./a"),
          "{import} {body} => {output}"
        );
      }
      for body in [
        "class C { [X.sym] = 1; }",
        "namespace N { import Alias=X.T; export const a=Alias; }",
      ] {
        let output = run(&format!("{import} {body}"), repl);
        assert!(!output.starts_with("error:") && output.contains("./a"), "{output}");
      }
    }
  }
  assert!(!run("import {sym} from 'a'; class C {declare [sym]: string}", true).contains("import("));
}

#[test]
fn test_static_dependencies_and_loader_diagnostics() {
  for var_decl_imports in [false, true] {
    let run = |code: &str| {
      transpile(
        "a.ts",
        MediaType::TypeScript,
        code,
        TranspileOptions {
          module_kind: Some(ModuleKind::Cjs),
          var_decl_imports,
          ..Default::default()
        },
      )
    };
    let output = run("'use client'; init(); import 'a'; require('local'); export {} from 'b'; export = 1;");
    assert_eq!(
      "'use client';\n\"use strict\";\nrequire(\"a\");\nrequire(\"b\");\ninit();\nrequire('local');\nmodule.exports = 1;\n",
      output
    );
    for declaration in ["import 'a.cjs'", "export {} from 'a.json'"] {
      let output = run(&format!("\n{declaration} with {{type:'json'}}; export = 1;"));
      assert!(
        output.contains("Import attributes") && output.contains("file:///a.ts:2:"),
        "{output}"
      );
    }
    for (code, location) in [
      ("await using stream = open(); export = 1;", "3:1"),
      ("for (await using x of z) {}", "3:6"),
      ("export namespace N {export const x = 1;}", "3:1"),
      ("namespace module { export const x = 1; } export = module;", "3:11"),
    ] {
      let output = run(&format!("const ok=1;\n\n{code}"));
      assert!(output.starts_with("error:") && output.ends_with(location), "{output}");
    }
    let output = run("using a=f(); async function read(){await using stream = open();}");
    assert!(
      output.contains("using a") && output.contains("await using stream"),
      "{output}"
    );
  }
  for code in [
    "export default import.meta.url;",
    "function read(){return import.meta.url;}",
  ] {
    let options = TranspileOptions {
      var_decl_imports: true,
      ..Default::default()
    };
    let output = transpile("a.ts", MediaType::TypeScript, code, options);
    assert!(
      output.contains("import.meta cannot") && output.contains("file:///a.ts:1:"),
      "{output}"
    );
  }
}

#[test]
fn test_javascript_module_initialization() {
  for media_type in [MediaType::JavaScript, MediaType::Mjs, MediaType::Jsx] {
    let run = |code: &str, module_kind| {
      transpile(
        "a.js",
        media_type,
        code,
        TranspileOptions {
          module_kind,
          ..Default::default()
        },
      )
    };
    for import in [
      "import {value} from 'm';",
      "import {missing} from 'm';",
      "import X from 'm';",
    ] {
      assert!(run(import, None).starts_with("import "), "{import}");
      assert!(run(import, Some(ModuleKind::Cjs)).starts_with("error:"), "{import}");
    }
    assert!(run("export {} from 'm';", None).contains("'m'"));
    assert_eq!(
      "\"use strict\";\nrequire(\"m\");\n",
      run("export {} from 'm';", Some(ModuleKind::Cjs))
    );
    assert_eq!("", run("export {};", Some(ModuleKind::Cjs)));
  }
  assert_eq!(
    "",
    transpile(
      "a.ts",
      MediaType::TypeScript,
      "import {X} from 'm'; export {type T} from 't';",
      Default::default()
    )
  );
}

#[test]
fn test_phase_import_elision() {
  for import in ["import defer * as ns from 'm';", "import source ns from 'm';"] {
    let code = format!("{import} type T=typeof ns;");
    let run = |options| transpile("a.ts", MediaType::TypeScript, &code, options);
    assert_eq!("", run(Default::default()));
    for options in [
      TranspileOptions {
        verbatim_module_syntax: true,
        ..Default::default()
      },
      TranspileOptions {
        imports_not_used_as_values: ImportsNotUsedAsValues::Preserve,
        ..Default::default()
      },
    ] {
      let output = run(options.clone());
      assert_eq!(output.trim(), import);
      assert_javascript(&output);
      let phase = if import.starts_with("import defer") {
        "defer"
      } else {
        "source"
      };
      let variable = run(TranspileOptions {
        var_decl_imports: true,
        ..options.clone()
      });
      assert_eq!(format!(r#"const ns = await import.{phase}("m");"#), variable.trim());
      assert_javascript(&variable);
      let error = run(TranspileOptions {
        module_kind: Some(ModuleKind::Cjs),
        ..options
      });
      assert!(
        error.contains("imports cannot be used in CommonJS") && error.ends_with(":1:1"),
        "{error}"
      );
    }
  }
}

#[test]
fn test_import_comments_and_source_map_directives() {
  let emit = EmitOptions {
    inline_sources: true,
    remove_comments: false,
    source_map: SourceMapOption::None,
  };
  let run = |code: &str, var_decl_imports| {
    transpile_with(
      "a.ts",
      MediaType::TypeScript,
      code,
      TranspileOptions {
        var_decl_imports,
        ..Default::default()
      },
      emit,
    )
  };
  for comment in ["// after", "/* after */"] {
    for decl in [
      "import data from 'x.json'",
      "export {} from 'x.json'",
      "export {a} from 'x.json'",
    ] {
      let output = run(&format!("{decl} with {{type:'json'}} {comment}\nuse(data);"), true);
      let suffix = if decl.starts_with("export {}") { "});" } else { "}));" };
      assert!(output.contains(&format!("{suffix} {comment}")), "{output}");
    }
    for semi in ["", ";"] {
      let output = run(
        &format!("import x = require(/* inside */ 'm'){semi} {comment}\nuse(x);"),
        false,
      );
      assert!(
        output.contains("require(/* inside */ \"m\");") && output.find(comment) > output.find(");"),
        "{output}"
      );
    }
  }
  let output = run(
    "init();\nimport type {X} from 'x'; // banner\nimport /* source */ { a /* local */ } from 'a'; // end\nf(a);",
    true,
  );
  assert_eq!(
    "// banner\nconst { /* source */ a } = ((ns)=>{\n  if (!(\"a\" in ns)) throw new SyntaxError(\"Missing export 'a'\");\n  return ns;\n})(await import(/* local */ \"a\")); // end\ninit();\nf(a);\n",
    output
  );
  let output = run(
    "// license\nimport type {X} from 'x'; // banner\ninterface I {}\nexport type T = X;\nexport function f() {}",
    true,
  );
  assert_eq!("// license\n// banner\nfunction f() {}\n", output);
  let output = run(
    "init();\nimport type {X} from 'x'; // banner\nexport const x = 1;",
    true,
  );
  assert_eq!("init();\n// banner\nconst x = 1;\n", output);
  for source_map in [
    SourceMapOption::None,
    SourceMapOption::Inline,
    SourceMapOption::Separate,
  ] {
    for (name, media, code) in [
      ("a.ts", MediaType::TypeScript, "const x = 1;"),
      ("a.d.ts", MediaType::Dts, "export declare const x:number;"),
    ] {
      let output = transpile_with(
        name,
        media,
        &format!("{code}\n//# sourceMappingURL=old.map"),
        Default::default(),
        EmitOptions { source_map, ..emit },
      );
      assert_eq!(
        output.matches("sourceMappingURL=").count(),
        usize::from(source_map == SourceMapOption::Inline),
        "{output}"
      );
      assert!(!output.contains("old.map"));
    }
  }
}

#[test]
fn test_commonjs_proto_alias() {
  let output = transpile(
    "a.ts",
    MediaType::TypeScript,
    "const Object = 42; export import __proto__ = require('node:path');",
    Default::default(),
  );
  assert!(
    output.contains("Object.defineProperty(exports, \"__proto__\", {") && !output.contains("exports.__proto__ ="),
    "{output}"
  );
  for property in ["enumerable", "writable", "configurable"] {
    assert!(output.contains(&format!("{property}: true")), "{output}");
  }
}

#[test]
fn test_precompile_directives_and_runtime_boundaries() {
  let run = |code: &str| transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("preact")));
  for kind in [ModuleKind::Esm, ModuleKind::Cjs] {
    let output = transpile(
      "a.tsx",
      MediaType::Tsx,
      "/** @jsxImportSource preact */ interface T{} const x=<main><b {...props} key='x'/></main>;",
      TranspileOptions {
        module_kind: Some(kind),
        ..precompile(&[], &[], Some("react"))
      },
    );
    assert!(
      output.contains("\"preact/jsx-runtime\"") && output.contains("\"preact\""),
      "{output}"
    );
    assert_eq!(output.contains("require("), kind == ModuleKind::Cjs, "{output}");
  }
  for element in [
    "<div onClick='hello'/>",
    "<div onLoad={log()}/>",
    "<img onError={callback}/>",
    "<script>{'let x = 1 > 0;'}</script>",
    "<style>{css}</style>",
    "<a href={new URL('https://example.test/')}/>",
    "<a href={url}/>",
    "<div class={classes}/>",
    "<div style={{fontWeight:500, lineHeight:2}}/>",
    "<div style={null}/>",
    "<div style={style}/>",
    "<div __self='self' __source='src'/>",
    "<div __source={log()}/>",
    "<input disabled={0} checked=''/>",
    "<input disabled={0} checked='' aria-hidden={false}/>",
    "<input disabled={flag} {...props}/>",
  ] {
    let output = run(element);
    assert!(
      output.contains("jsx as _jsx") && !output.contains("jsxTemplate"),
      "{element} => {output}"
    );
    assert_eq!(element.matches("log()").count(), output.matches("log()").count());
  }
  let output = run("<main><script>{code}</script><style>{css}</style><img onLoad={log()}/></main>");
  assert!(
    output.contains("_jsx(\"script\"") && output.contains("_jsx(\"style\"") && output.contains("onLoad: log()"),
    "{output}"
  );
  assert!(run("<div style='line-height:2'/>").contains("jsxTemplate"));
  assert!(run("<input disabled checked={false}/>").contains("<input disabled>"));
  let output = run("<div key={f(1)} id={f(2)}>{f(3)}</div>");
  assert!(
    output.find("f(2)") < output.find("f(3)") && output.find("f(3)") < output.find("f(1)"),
    "{output}"
  );
  assert_eq!(output.matches("f(").count(), 3);
}

#[test]
fn test_precompile_component_children_and_props() {
  let run = |code: &str| transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("preact")));
  for child in [
    "<></>",
    "{ok ? <></> : null}",
    "{ok && <></>}",
    "{[<></>]}",
    "{<><i/></>}",
  ] {
    let output = run(&format!("<C icon=<></> extra={{<i title='Hi' key='k'/>}}>{child}</C>"));
    assert_eq!(2, output.matches("_jsx(_Fragment,").count(), "{output}");
    assert!(
      output.contains("title: \"Hi\"") && output.contains("}, \"k\")") && !output.contains("jsxTemplate"),
      "{output}"
    );
  }
  let output = run("<div><C><i title='Hi' /></C></div>");
  assert!(
    output.contains("children: _jsx(\"i\"") && output.contains("title: \"Hi\""),
    "{output}"
  );
  let output =
    run("const Array=42, _jsxChild=1, _jsxTemplate=7, $$_tpl_1=8; const x=<p>{_jsxChild}{/a/}{obj}{read()}</p>;");
  assert!(
    output.contains("Array = 42")
      && output.contains("_jsxChild = 1")
      && output.contains("_jsxTemplate = 7")
      && output.contains("$$_tpl_1 = 8"),
    "{output}"
  );
  assert!(
    output.contains("as _jsxTemplate1") && output.contains("const $$_tpl_2") && !output.contains("jsxEscape"),
    "{output}"
  );
  assert_eq!(1, output.matches("read()").count());
}

#[test]
fn test_precompile_svg_namespace() {
  let run = |code: &str| transpile("a.tsx", MediaType::Tsx, code, precompile(&[], &[], Some("preact")));
  for child in [
    "<path strokeWidth={2} aria-checked={false}/>",
    "<path tabIndex={-1}/>",
    "<path {...props}/>",
    "<C/>",
    "{path}",
    "<foreignObject><p className='text'>x</p></foreignObject>",
    "<filter unknownCase='x'/>",
  ] {
    let output = run(&format!("<main><svg>{child}</svg></main>"));
    assert!(output.contains("_jsx(\"svg\""), "{child} => {output}");
  }
  let output = run(
    "<svg xmlnsXlink='x' viewBox='0 0'><filter filterRes='2'/><animate autoReverse='true'/><use xlinkHref='#a'/></svg>",
  );
  for name in ["xmlns:xlink", "viewBox", "filterRes", "autoReverse", "xlink:href"] {
    assert!(output.contains(&format!(" {name}=")), "{output}");
  }
}

#[test]
fn test_namespace_alias_scopes() {
  let run = |code: &str| transpile("a.ts", MediaType::TypeScript, code, TranspileOptions::default());
  for private in ["namespace M { export const y=42; }", "import M=V;"] {
    let source = format!(
      "namespace V {{ export const y=42; }} namespace M {{ export interface y {{}} }} namespace A {{ {private} export import Z=M.y; }} namespace A {{ export import T=M.y; }}"
    );
    let value = run(&format!("{source} import B=A.Z; export = B;"));
    assert!(
      value.contains("const B = A.Z;") && value.contains("module.exports = B;"),
      "{value}"
    );
    let ty = run(&format!("{source} import B=A.T; export = B;"));
    assert!(!ty.contains("module.exports") && !ty.contains("const B"), "{ty}");
  }
  for private in ["namespace X { export interface T {} }", "import X=N;"] {
    let output = run(&format!(
      "namespace N {{ export interface T {{}} }} namespace A {{ {private} export import Y=X.T; }} import B=A.Y; export = B;"
    ));
    assert!(
      !output.contains("module.exports") && !output.contains("const B"),
      "{output}"
    );
  }
}

#[test]
fn test_early_namespace_imports() {
  let prefix = "namespace K {export const b = 1; export namespace M {export const c = 2}}";
  for (code, early) in [
    ("class A {static [k]() {}} import k = K.b;", true),
    ("const a = typeof k; import k = K.b;", true),
    ("const f = () => k; f(); import k = K.b;", true),
    ("f(); import k = K.b; function f() {return k}", true),
    (
      "f(); import k = K.b; function f() {return g()} function g() {return k}",
      true,
    ),
    (
      "namespace N {export function f() {return k}} N.f(); import k = K.b;",
      true,
    ),
    ("import j = k.c; import k = K.M; f(j);", true),
    ("f(k); export import k = K.b;", true),
    ("import k = K.b; f(k);", false),
    ("function f() {return k} import k = K.b; f();", false),
    ("import k = K.b; f(); function f() {return k}", false),
    ("function f(k) {return k} f(1); import k = K.b; f(k);", false),
    ("let a: typeof k; import k = K.b; a = k;", false),
    (
      "namespace N {export function f() {return k}} import k = K.b; N.f();",
      false,
    ),
  ] {
    for module_kind in [ModuleKind::Esm, ModuleKind::Cjs] {
      // The alias of a script is always a property of the global object.
      for (export, early) in [(" export {};", early), ("", early || !code.contains("export import"))] {
        let js = transpile(
          "a.ts",
          MediaType::TypeScript,
          &format!("{prefix} {code}{export}"),
          TranspileOptions {
            module_kind: Some(module_kind),
            ..Default::default()
          },
        );
        let kind = if early { "var" } else { "const" };
        assert!(js.contains(&format!("{kind} k = K.")), "{code}\n{js}");
      }
    }
  }
  // A namespace has the same rules. The statement keeps its place.
  let js = transpile(
    "a.ts",
    MediaType::TypeScript,
    &format!("{prefix} namespace N {{f(k); import k = K.b; import j = K.b; f(j);}}"),
    Default::default(),
  );
  assert!(
    js.contains("  f(k);\n  var k = K.b;\n  const j = K.b;\n  f(j);"),
    "{js}"
  );
  // A loaded module has no value before, as in TypeScript.
  let js = transpile(
    "a.ts",
    MediaType::TypeScript,
    "f(m); import m = require('m');",
    Default::default(),
  );
  assert!(js.contains("const m = require(\"m\");"), "{js}");
}

#[test]
fn test_erased_fields_with_ecma_decorators() {
  let run = |code: &str| {
    transpile(
      "a.ts",
      MediaType::TypeScript,
      code,
      TranspileOptions {
        decorators: DecoratorsTranspileOption::Ecma,
        ..Default::default()
      },
    )
  };
  for code in [
    "declare class A {[f()]: number; static accessor [f()]: number; [f()](): void}",
    "abstract class A {abstract [f()]: number; abstract accessor [f()]: number; declare [f()]: number}",
  ] {
    assert!(!run(code).contains("f()"), "{}", run(code));
  }
  let js = run("abstract class A {abstract [f()]: number; m() {return class {[g()] = 1}} [h()] = 1}");
  assert!(!js.contains("f()") && js.contains("g()") && js.contains("h()"), "{js}");
}

#[test]
fn test_forward_namespace_imports() {
  for scope_analysis in [false, true] {
    for name in ["A", "A.B"] {
      for (dep, target) in [
        ("namespace N {export const x=42;}", "N.x"),
        ("import fs=require('node:fs');", "fs.readFile"),
      ] {
        let text = format!(
          "{dep} namespace {name} {{ export function read() {{return X;}} export function local(X: number) {{return X;}} import X={target}; }} export = {name}.read;"
        );
        let params = ParseParams {
          scope_analysis,
          ..ParseParams::new(
            ModuleSpecifier::parse("file:///a.ts").unwrap(),
            text,
            MediaType::TypeScript,
          )
        };
        let parsed = parse(params, ParseMode::Program, |program, _| program).unwrap();
        let code = parsed
          .transpile(
            &Default::default(),
            &EmitOptions {
              inline_sources: false,
              remove_comments: true,
              source_map: SourceMapOption::None,
            },
          )
          .unwrap()
          .text;
        assert!(
          code.contains(&format!("const X = {target};"))
            && code.contains("function local(X)")
            && code.contains("return X;"),
          "{code}"
        );
        assert_eq!(target == "fs.readFile", code.contains("require("), "{code}");
      }
    }
  }
}

/// The types of the keys and the objects decide the member of a constant enum, also where a value has another one.
#[test]
fn test_constant_enums_decided_by_types() {
  let namespace = "namespace N {export const enum E {A=42} export const enum F {A=7} export const t=0} declare function f(...x: any[]): any;";
  for (code, count_e, count_f) in [
    (r#"let k:"E"|"F"="E"; f(N[k].A); k="F"; f(N[k].A);"#, 1, 1),
    (r#"let k="E" as "E"|"F"; k="F"; f(N[k].A);"#, 0, 1),
    (r#"var k:"E"|"F"="E"; f(N[k].A);"#, 1, 0),
    (r#"function g(k:"E"|"F"){return k==="E"?f(N[k].A):f(N[k].A)}"#, 1, 1),
    (
      r#"function g(k:"E"|"F"){if(k==="E")return f(N[k].A);return f(N[k].A)}"#,
      1,
      1,
    ),
    (r#"function g(){let k:"E"|"F"="E"; return f(N[k].A)}"#, 1, 0),
    (
      r#"function g(k:"E"|"F"){switch(k){case "E":return f(N[k].A);default:return f(N[k].A)}}"#,
      1,
      1,
    ),
    (r#"function g(k:string){if(k==="E")f(N[k].A)}"#, 1, 0),
    (r#"function g(k?:"E"){if(!k)return;f(N[k].A)}"#, 1, 0),
    (
      r#"function g(k:string):asserts k is "E"{} function h(k:"E"|"F"){g(k);f(N[k].A)}"#,
      1,
      0,
    ),
    (
      r#"function g(k:"E",b=true){if(b)throw 1;return k} f(N[g("E")].A);"#,
      1,
      0,
    ),
    (
      r#"function g<T extends string>(k:T){return k} f(N[g("E")].A,N[g("F")].A);"#,
      1,
      1,
    ),
    (r#"const g=(k:"E")=>k; f(N[g("E")].A);"#, 1, 0),
    (r#"const a="F" as const; function g(){return a} f(N[g()].A);"#, 0, 1),
    (
      r#"const x={key:"E"} as const; function g(){return x.key} f(N[g()].A);"#,
      1,
      0,
    ),
    (r#"const x=["E"] as const; const g=()=>x[0]; f(N[g()].A);"#, 1, 0),
    (r#"function g<T extends "E">(k:T){return f(N[k].A)}"#, 1, 0),
    ("function g<T extends keyof {F:1}>(k:T){return f(N[k].A)}", 0, 1),
    (
      r#"type K=keyof typeof N; function g<T extends Extract<K,"E">>(k:T,l:Exclude<K,"E"|"t">){return f(N[k].A,N[l].A)}"#,
      1,
      1,
    ),
    (r#"const k="F" as "E"; f(N[k].A); f(N[k!].A);"#, 2, 0),
    (r#"const k:"E"="F" as any; f(N[k].A);"#, 1, 0),
    (r#"const k="F"; f(N[k as "E"].A); f(N[<"E">k].A); f(N[k].A);"#, 2, 1),
    (r#"f(N[("F" as "E")].A); f(N["F"!].A);"#, 1, 1),
    (r#"const n=N; f(n.E.A); f(n["F"]["A"]); const {E:e}=N; "#, 1, 1),
    ("function g(n:typeof N,e:typeof N.F){f(n.E.A);f(e.A)}", 1, 1),
    ("const v=(N as unknown as {E:typeof N.F}); f(v.E.A);", 0, 1),
    (
      "f((N as typeof N).E.A); f((N!).F.A); f((N satisfies unknown).E.A);",
      2,
      1,
    ),
    (
      r#"class C {n=N; constructor(private k:"E",public j=f(N[k].A)){f(N[this.k].A);f(this.n.F.A)}}"#,
      2,
      1,
    ),
    (
      r#"["E" as const].forEach(k=>f(N[k].A)); for(const k of ["F"] as const) f(N[k].A);"#,
      1,
      1,
    ),
    (
      r#"const g:(k:"E")=>number=k=>f(N[k].A); const o:{h(k:"F"):number}={h(k){return f(N[k].A)}};"#,
      1,
      1,
    ),
    (r#"f(N?.[(["E"] as const)[0]]?.["A"]);"#, 1, 0),
    (r#"const k="E"; f({[N[k].A]:N[k].A},`${N[k].A}`,!N[k].A);"#, 4, 0),
    (
      r#"function o(k:"E"){class L {m(){return ()=>f(N[k].A)}} return L}"#,
      1,
      0,
    ),
    (
      r#"type R=Promise<"E"> extends Promise<infer V>?V:never; declare const r:R; f(N[r].A);"#,
      1,
      0,
    ),
    (
      r#"type R=((x:"F")=>1) extends ((...x:infer V)=>1)?V:never; declare const r:R; f(N[r[0]].A);"#,
      0,
      1,
    ),
  ] {
    for decorators in [
      DecoratorsTranspileOption::Ecma,
      DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true },
    ] {
      let code = format!("{namespace} {code} export {{}};");
      let options = TranspileOptions {
        decorators,
        ..Default::default()
      };
      let js = transpile("a.ts", MediaType::TypeScript, &code, options);
      assert_eq!(js.matches("42").count(), count_e, "{code}\n{js}");
      assert_eq!(js.matches('7').count(), count_f, "{code}\n{js}");
      assert!(!js.contains(".A"), "{code}\n{js}");
    }
  }
  // The type of a name outside of the namespace does not matter if the member of the enum is known without it.
  for code in [
    "namespace N{export const enum E{A=42}} globalThis.globalThis.N.E.A",
    "namespace N{export const enum E{A=42}} globalThis.globalThis.N?.[\"E\"]?.A",
    "declare namespace Intl{const enum E{A=42}} globalThis.globalThis.Intl.E.A",
    "namespace Reflect{export const enum E{A=42}} globalThis.globalThis.Reflect.E.A",
    "declare global {namespace N{const enum E{A=42}}} import G=globalThis; f(G.globalThis.N.E.A); export {};",
    "declare global {namespace N{const enum E{A=42}}} f(globalThis.globalThis.globalThis.N[\"E\"].A); export {};",
  ] {
    let js = transpile("a.ts", MediaType::TypeScript, code, TranspileOptions::default());
    assert!(js.contains("42") && !js.contains(".E"), "{code}\n{js}");
  }
}

/// The code that calculates the member of an enum can already use the variable of the enum, as in the output of TypeScript.
/// Other enums stay in a single declaration, and tools can remove them if nothing uses them.
#[test]
fn test_enums_with_calculated_members() {
  let pure = "/*#__PURE__*/ function(C)";
  let calculated = "var C; (function(C) { C[C[\"A\"] = 1] = \"A\"; })(C || (C = {}));";
  let pure_enum = format!("var C = {pure} {{ C[C[\"A\"] = 1] = \"A\"; return C; }}(C || {{}});");
  for (code, expected) in [
    (
      "enum C { A, B = A + 1, D = -1, F = NaN }",
      format!(
        "var C = {pure} {{ C[C[\"A\"] = 0] = \"A\"; C[C[\"B\"] = 1] = \"B\"; C[C[\"D\"] = -1] = \"D\"; C[C[\"F\"] = NaN] = \"F\"; return C; }}(C || {{}});"
      ),
    ),
    (
      "export enum C { A = 1 }",
      format!("export var C = {pure} {{ C[C[\"A\"] = 1] = \"A\"; return C; }}({{}});"),
    ),
    (
      "enum C { A = f(), B = A }",
      "var C; (function(C) { C[C[\"A\"] = f()] = \"A\"; C[C[\"B\"] = C.A] = \"B\"; })(C || (C = {}));".into(),
    ),
    (
      "export enum C { A = f() }",
      "export var C; (function(C) { C[C[\"A\"] = f()] = \"A\"; })(C || (C = {}));".into(),
    ),
    // The name can be an accessor of the global object.
    (
      "enum C { A = 1, B = x }",
      "var C; (function(C) { C[C[\"A\"] = 1] = \"A\"; C[C[\"B\"] = x] = \"B\"; })(C || (C = {}));".into(),
    ),
    (
      "enum C { A = `${f()}` }",
      "var C; (function(C) { C[\"A\"] = `${f()}`; })(C || (C = {}));".into(),
    ),
    // An assignment also runs the code before it and a setter.
    (
      "enum C { A = f().x = 3 }",
      "var C; (function(C) { C[C[\"A\"] = f().x = 3] = \"A\"; })(C || (C = {}));".into(),
    ),
    (
      "enum C { A = o[\"x\"] ||= 3 }",
      "var C; (function(C) { C[C[\"A\"] = o[\"x\"] ||= 3] = \"A\"; })(C || (C = {}));".into(),
    ),
    // This is no number.
    (
      "const NaN = { valueOf() { return 1 } }; enum C { A = +NaN }",
      "var C; (function(C) { C[C[\"A\"] = +NaN] = \"A\"; })(C || (C = {}));".into(),
    ),
    // A setter of all objects can use the variable, too.
    (
      "Object.defineProperty(Object.prototype, \"A\", { set() {} }); enum C { A = 1 }",
      "var C; (function(C) { C[C[\"A\"] = 1] = \"A\"; })(C || (C = {}));".into(),
    ),
    (
      "Object.prototype[\"__defineSetter__\"](\"A\", g); enum C { A = 1 }",
      "var C; (function(C) { C[C[\"A\"] = 1] = \"A\"; })(C || (C = {}));".into(),
    ),
    (
      "const x = \"__defineSetter__\"; Object.prototype[x](\"A\", g); enum C { A = 1 }",
      "var C; (function(C) { C[C[\"A\"] = 1] = \"A\"; })(C || (C = {}));".into(),
    ),
    (
      "Reflect[\"define\" + \"Property\"](f(), \"A\", g); enum C { A = 1 }",
      "var C; (function(C) { C[C[\"A\"] = 1] = \"A\"; })(C || (C = {}));".into(),
    ),
    (
      "f({}, \"A\", {}, Object.defineProperty(f(), \"A\", g)); enum C { A = 1 }",
      "var C; (function(C) { C[C[\"A\"] = 1] = \"A\"; })(C || (C = {}));".into(),
    ),
    (
      "Object.defineProperty({}, \"A\", {}, h()); enum C { A = 1 }",
      "var C; (function(C) { C[C[\"A\"] = 1] = \"A\"; })(C || (C = {}));".into(),
    ),
    // The descriptor can inherit a setter.
    (
      "Object.defineProperty(f(), \"A\", {}); enum C { A = 1 }",
      calculated.into(),
    ),
    (
      "Object.defineProperty(f(), \"A\", { get() {}, __proto__: g }); enum C { A = 1 }",
      calculated.into(),
    ),
    // A spread can run arbitrary code.
    (
      "Object.defineProperty(f(), \"A\", { ...g, value: 1 }); enum C { A = 1 }",
      calculated.into(),
    ),
    (
      "Object.defineProperty(f(), \"A\", { __proto__: null, get() {} }); enum C { A = 1 }",
      calculated.into(),
    ),
    (
      "Object.defineProperty(Object.prototype, 'enumerable', { __proto__: null, get() { delete this.writable; this.set = f; } }); Object.defineProperty(Object.prototype, 'A', { writable: true }); enum C { A = 1 }",
      calculated.into(),
    ),
    (
      "Object.defineProperty(Object.prototype, 'A', { value: 5 }); enum C { A = 1 }",
      calculated.into(),
    ),
    (
      "Object.defineProperty(Object.prototype, '1', { writable: false }); enum C { A = 1 }",
      calculated.into(),
    ),
    (
      "Object.freeze(Object.prototype); enum C { valueOf = 1 }",
      "var C; (function(C) { C[C[\"valueOf\"] = 1] = \"valueOf\"; })(C || (C = {}));".into(),
    ),
    ("Object.seal(Object.prototype); enum C { A = 1 }", pure_enum.clone()),
    // The text of a name can have several parts and escape sequences.
    (
      "f()[`define\\u0050roperty`](f(), \"A\", g); enum C { A = 1 }",
      calculated.into(),
    ),
    (
      "f()[`${g}Property`](f(), \"A\", g); enum C { A = 1 }",
      calculated.into(),
    ),
    (
      "f()[\"def\" + `ine${\"Property\"}`](f(), \"A\", g); enum C { A = 1 }",
      calculated.into(),
    ),
    // The code in a string can do everything, also with the variable of the enum.
    ("eval(\"1\"); enum C { A = 1 }", calculated.into()),
    ("(0, eval)(g); enum C { A = 1 }", calculated.into()),
    ("globalThis[\"ev\" + \"al\"](g); enum C { A = 1 }", calculated.into()),
    ("new Function(g)(); enum C { A = 1 }", calculated.into()),
    ("g.constructor(\"return 1\")(); enum C { A = 1 }", calculated.into()),
    ("Reflect.get(f(), g); enum C { A = 1 }", calculated.into()),
    (
      "Object.getOwnPropertyDescriptors(f()); enum C { A = 1 }",
      calculated.into(),
    ),
    // A definition function can be obtained indirectly. None of these writes is pure.
    (
      "Object.getOwnPropertyDescriptor(Object,k).value; enum C { A = 1 }",
      calculated.into(),
    ),
    (
      "const {getOwnPropertyDescriptor:d}=Reflect; enum C { A = 1 }",
      calculated.into(),
    ),
    ("Reflect['g'+'et'](Object,k); enum C { A = 1 }", calculated.into()),
    ("const {['g'+'et']:read}=Reflect; enum C { A = 1 }", calculated.into()),
    ("const {[`constr${'uctor'}`]:F}=f; enum C { A = 1 }", calculated.into()),
    (
      "const p={f(){return super.get(Object,k)}}; enum C { A = 1 }",
      calculated.into(),
    ),
    (
      "const p={f(){return super['g'+'et'](Object,k)}}; enum C { A = 1 }",
      calculated.into(),
    ),
    // A computed read in the source can resemble the reverse mapping generated for an enum.
    (
      "const O:any=Object; O[O.key=k](Object.prototype,'A',d); enum C { A = 1 }",
      calculated.into(),
    ),
    (
      "const O:any=Object; O[O.key=k](Object.prototype,'1',d); enum C { A = 1 }",
      calculated.into(),
    ),
    // An unknown function might install a setter that observes the writes.
    ("f()[g()](f(), \"A\", {}); enum C { A = 1 }", calculated.into()),
    (
      "const { [g()]: h } = f(); export enum C { A = 1 }",
      format!("export {calculated}"),
    ),
    (
      "f()[g()](f(), \"A\", {}); function h() { enum C { A = 1 } }",
      "function h() { let C; (function(C) { C[C[\"A\"] = 1] = \"A\"; })(C || (C = {})); }".into(),
    ),
    (
      "const { defineProperty: define } = Object; define(f(), \"A\", g); enum C { A = 1 }",
      "var C; (function(C) { C[C[\"A\"] = 1] = \"A\"; })(C || (C = {}));".into(),
    ),
    // These properties have no setter.
    (
      "Object.defineProperty(Object.prototype, \"A\", { value: g, writable: true }); m.set(1); Object[\"keys\"](f)[0]; enum C { A = 1 }",
      format!("var C = {pure} {{ C[C[\"A\"] = 1] = \"A\"; return C; }}(C || {{}});"),
    ),
    // The object of the first declaration does not have to exist anymore.
    (
      "enum C { A = 1 } enum C { B = f() }",
      format!(
        "var C = {pure} {{ C[C[\"A\"] = 1] = \"A\"; return C; }}(C || {{}}); (function(C) {{ C[C[\"B\"] = f()] = \"B\"; }})(C || (C = {{}}));"
      ),
    ),
    (
      "namespace N { enum C { A = f() } g(C) }",
      "let C; (function(C) { C[C[\"A\"] = f()] = \"A\"; })(C || (C = {})); g(C);".into(),
    ),
    (
      "function g() { enum C { A = f() } return C }",
      "let C; (function(C) { C[C[\"A\"] = f()] = \"A\"; })(C || (C = {})); return C;".into(),
    ),
    (
      "switch (1) { case 1: enum C { A = f() } }",
      "case 1: let C; (function(C) { C[C[\"A\"] = f()] = \"A\"; })(C || (C = {}));".into(),
    ),
  ] {
    let code = format!("{code} export {{}};");
    let js = transpile("a.ts", MediaType::TypeScript, &code, Default::default());
    let js = js.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(js.contains(&expected), "{code}\n{js}");
  }
}

/// The object of a constant enum can have the type of the namespace in many ways.
#[test]
fn test_constant_enums_behind_objects() {
  let run = |code: &str| {
    let namespace = "namespace N { export const enum E { A = 42 } export const enum F { A = 7 } export const t = 0 }";
    let code = format!("{namespace} {code} export {{}};");
    transpile("a.ts", MediaType::TypeScript, &code, Default::default())
  };
  for code in [
    "class C { #n = N; f() { return this.#n.E.A } }",
    "class C { static #n = N; static f() { return C.#n.E.A } }",
    "class C { #n = N; f(o: C) { return o.#n.E.A } }",
    "class C { get #n() { return N } f() { return this.#n.E.A } }",
    "class C { accessor n = N; f() { return this.n.E.A } }",
    "class B { get n() { return N } } class C extends B { f() { return super.n.E.A } }",
    "class B { static n() { return N } } class C extends B { static f() { return super.n().E.A } }",
    "const load = () => N; const v = load?.().E.A;",
    "const o: { load?(): typeof N } = {}; const v = o.load?.()?.E.A;",
    "const o = { n: N, f() { return this.n.E.A } };",
    "const o = { n: N, get v() { return this.n.E.A } };",
    "const o = { n: N, f: function () { return this.n.E.A } };",
    "class C { n; constructor() { this.n = N } f() { return this.n.E.A } }",
    "class C { static n; static { this.n = N } static f() { return C.n.E.A } }",
    "function wrap<T>(v: T) { return { v } } const v = wrap(N).v.E.A;",
    "const l = []; l.push(N); const v = l[0].E.A;",
    r#"class C { k: "E" | "F" = "E"; f() { return this.k === "E" ? N[this.k].A : 0 } }"#,
    r#"class C { private k?: "E"; f() { this.k ??= "E"; return N[this.k].A } }"#,
    r#"type U = { t: 1, k: "E" } | { t: 2, k: "F" }; function f({ t, k }: U) { return t === 1 ? N[k].A : 0 }"#,
    r#"function f(k: "E" | "F"[]) { return Array.isArray(k) ? 0 : N[k].A }"#,
    r#"const o = { key: () => "E" } satisfies { key(): "E" | "F" }; const v = N[o.key()].A;"#,
  ] {
    let js = run(code);
    assert!(
      js.contains("42") && !js.contains(".A") && !js.contains("\"A\""),
      "{code}\n{js}"
    );
  }
  // If the type of the object is not known, the program reads its own member.
  for (code, is_hidden) in [
    ("declare const o: Missing; const v = o.n.E.A; f(N);", true),
    ("declare const o: Missing; const v = o.n.E.A;", false),
    // TypeScript also reads a member of `any` at runtime.
    ("const o: any = {}; const v = o.n.E.A; f(N);", false),
    // Another file does not have the type of this namespace.
    ("import { o } from \"m\"; const v = o.n.E.A; f(N);", false),
    ("import * as o from \"m\"; const v = o.E.A; f(N);", false),
    // The object has a member with the same name.
    ("const o = { E: { A: 1 } }; const v = o.E.A; f(N);", false),
    ("declare const o: Missing; const v = o.n.G.A; f(N);", false),
    ("declare const o: Missing; const v = o.n.E.B; f(N);", false),
  ] {
    let js = run(code);
    assert!(js.contains(".A;") || js.contains(".B;"), "{code}\n{js}");
    assert!(!js.starts_with("error"), "{code}\n{js}");
    assert_eq!(is_hidden, js.contains("_addEnums(N, "), "{code}\n{js}");
    // The namespace never gets a visible member.
    assert!(!js.contains("N.E =") && !js.contains("= 7"), "{code}\n{js}");
  }
}

#[test]
fn test_anonymous_assignment_targets() {
  for rhs in ["()=>1", "async ()=>1", "function() {}", "function*() {}"] {
    for op in ["=", "||=", "??="] {
      for (target, emitted) in [("(X)", "(X)"), ("((X) as any)", "(X)"), ("(X as any)", "X"), ("X", "X")] {
        let code = format!("let X: any; function f(x = ({target} {op} ({rhs}))) {{}} export {{}};");
        let js = transpile("a.ts", MediaType::TypeScript, &code, Default::default());
        assert!(js.contains(&format!("{emitted} {op} ")), "{code}\n{js}");
      }
    }
  }
}

#[test]
fn test_anonymous_destructuring_defaults() {
  for (target, emitted) in [("(X)", "(X)"), ("((X) as any)", "(X)"), ("(X as any)", "X"), ("X", "X")] {
    for assignment in [
      format!("[{target}=()=>0]=[]"),
      format!("({{a:[{target}=function*(){{}}]}}={{a:[]}})"),
      format!("for ({{a:{target}=class {{}}}} of [{{}}]) {{}}"),
    ] {
      let code = format!("let X:any; {assignment}; export {{}};");
      let js = transpile("a.ts", MediaType::TypeScript, &code, Default::default());
      assert!(js.contains(&format!("{emitted} = ")), "{code}\n{js}");
    }
  }
}

/// A computed key survives suspension and a class assignment keeps the runtime target's parentheses.
#[test]
fn test_constant_enums_in_class_initializers() {
  let code = r#"
    class N {}
    namespace N { export const enum E { A = 42 } export const v = 1 }
    function read(x: ID<typeof N>) { return x.E.A }
    let X: any;
    function f(x = (((X as any)) ??= class extends N {}), y = (((X) as any) ??= class extends N {})) {}
    function* g() {
      outer: while (a.push(class { [k] = class extends N {}; [yield k]() {} })) { continue outer; }
    }
    export {};
  "#;
  let js = transpile("a.ts", MediaType::TypeScript, code, Default::default());
  let text = js.split_whitespace().collect::<Vec<_>>().join(" ");
  for part in [
    "return X ??= class extends",
    "return (X) ??= class extends",
    "outer: for(;;){ let _field;",
    "[_field = _fieldKey(k)] = ((_key)=>",
    "})(_field); [yield k]()",
    "continue outer;",
  ] {
    assert!(text.contains(part), "{part}\n{js}");
  }
}

/// A member of an object without a known type stays as it is. The object can still be a namespace that the program passes on, so
/// that the read first looks for the constants of the object.
#[test]
fn test_constant_enums_of_unknown_objects() {
  let run = |code: &str| {
    let code = format!("declare const o: Missing, k: Missing; {code} export {{}};");
    let js = transpile("a.ts", MediaType::TypeScript, &code, Default::default());
    assert!(!js.starts_with("error"), "{js}");
    js
  };
  let without_spaces = |js: &str| js.split_whitespace().collect::<Vec<_>>().join(" ");
  let namespace =
    "namespace N { export const enum E { A = 42, B } export const enum G { A = 7 } export const t = 0 } f(N);";
  let missing = |value: &str| format!("_isMissing({value}) ? void 0 : ");
  let missing_method = |args: &str| format!("_isMissingMethod({args}) ? void 0 : ");
  let missing_call = |args: &str| format!("_isMissingCall({args}) ? void 0 : ");
  let read = |object: &str| format!("_enumOf({object}, \"E\", \"A\")");
  for (code, output) in [
    ("o.E.A;", read("o") + ".A;"),
    ("o.E?.A;", read("o") + "?.A;"),
    ("o?.E.A;", missing("o") + &read("_take()") + ".A;"),
    ("(o?.E).A;", format!("({}{}).A;", missing("o"), read("_take()"))),
    ("o![\"E\"]![`A`]!;", read("o") + "[`A`];"),
    ("o[k].A;", "_enumOf(o, k, \"A\").A;".into()),
    // The key runs once.
    ("o[k()].A;", "_enumOf(o, k(), \"A\").A;".into()),
    ("o.n.E.A.toFixed();", read("o.n") + ".A.toFixed();"),
    ("o.E?.A!.x;", read("o") + "?.A.x;"),
    ("typeof o.E.A;", format!("typeof {}.A;", read("o"))),
    ("new o.E.A();", format!("new ({}).A();", read("o"))),
    ("o.E.A.x = o.E.A;", format!("{0}.A.x = {0}.A;", read("o"))),
    ("o.E.A`x`;", read("o") + ".A`x`;"),
    ("o.E.A++;", read("o") + ".A++;"),
    ("o.E.A();", read("o") + ".A();"),
    ("o?.E.A();", missing("o") + &read("_take()") + ".A();"),
    ("o?.E?.A;", missing("o") + &read("_take()") + "?.A;"),
    ("o?.[k].A;", missing("o") + "_enumOf(_take(), k, \"A\").A;"),
    (
      "delete o?.E.A.x;",
      missing("o").replace("? void 0", "? true") + "delete " + &read("_take()") + ".A.x;",
    ),
    // Only a missing `o` ends these chains, and not a missing `o.n`.
    ("o?.n.E.A.x;", missing("o") + &read("_take().n") + ".A.x;"),
    ("o?.n!.E.A;", missing("o") + &read("_take().n") + ".A;"),
    (
      "o?.n?.E.A;",
      missing("o") + &missing("_take().n") + &read("_take()") + ".A;",
    ),
    // The key does not run without an object.
    ("o?.[k()].A;", missing("o") + "_enumOf(_take(), k(), \"A\").A;"),
    (
      "o?.n?.[k()].A;",
      missing("o") + &missing("_take().n") + "_enumOf(_take(), k(), \"A\").A;",
    ),
    (
      "delete o?.n.E.A.x;",
      missing("o").replace("? void 0", "? true") + "delete " + &read("_take().n") + ".A.x;",
    ),
    // A method keeps its object, and the code reads both of them once.
    (
      "o.m?.().E.A;",
      missing_method("o, (_target, _call)=>_call ? _target.m?.(..._call()) : _target.m") + &read("_take()") + ".A;",
    ),
    (
      "(o.m satisfies unknown)?.(1).E.A;",
      missing_call("o, (_target, _call)=>_target.m?.((_call(), 1))") + &read("_take()") + ".A;",
    ),
    (
      "o[k()]?.().E.A;",
      missing_method("o, (_target, _call, _key)=>_call ? _target[_key]?.(..._call()) : _target[_key], k()")
        + &read("_take()")
        + ".A;",
    ),
    (
      "o[k()]?.(...k, 1).E.A;",
      missing_call("o, (_target, _call, _key)=>_target[_key]?.(...(_call(), k), 1), k()") + &read("_take()") + ".A;",
    ),
    (
      "o[0]?.(1).E.A;",
      missing_call("o, (_target, _call)=>_target[0]?.((_call(), 1))") + &read("_take()") + ".A;",
    ),
    (
      "(o?.m)?.(1).E.A;",
      missing("o") + &missing_call("_take(), (_target, _call)=>_target.m?.((_call(), 1))") + &read("_take()") + ".A;",
    ),
    ("k?.().E.A;", missing("k") + &read("_take()()") + ".A;"),
    // The call needs the object of the last member.
    (
      "(o?.n.E.A)();",
      format!(
        "({}{}).A();",
        missing("o").replace("void 0", "_none"),
        read("_take().n")
      ),
    ),
    (
      "(o?.n.E.A[k()])(1);",
      format!(
        "_hold({}{}.A)[_take() === _none || k()](1);",
        missing("o").replace("void 0", "_none"),
        read("_take().n")
      ),
    ),
  ] {
    let js = run(&format!("{namespace} {code}"));
    assert!(js.contains(&format!("\n{output}\n")), "{code}\n{js}");
    let table = if output.contains("_enumOf(_take(), k") || output.contains("_enumOf(o, k") {
      "_addEnums(N, { __proto__: null, E: { __proto__: null, A: 42 }, G: { __proto__: null, A: 7 } });"
    } else {
      "_addEnums(N, { __proto__: null, E: { __proto__: null, A: 42 } });"
    };
    assert!(without_spaces(&js).contains(table), "{code}\n{js}");
    // The file only has the functions and variables that it uses.
    assert_eq!(output.contains("_take"), js.contains("var _link;"), "{code}\n{js}");
    assert_eq!(output.contains("_hold"), js.contains("function _hold"), "{code}\n{js}");
    // A call without arguments can be one with a list.
    let has_call = output.contains("_isMissingCall(") || output.contains("_isMissingMethod(");
    assert_eq!(has_call, js.contains("function _isMissingCall("), "{code}\n{js}");
    for name in ["_extend", "_isMissing", "_isMissingMethod", "_isSkipped", "_start"] {
      assert_eq!(
        output.contains(&format!("{name}(")),
        js.contains(&format!("function {name}(")),
        "{name}\n{code}\n{js}"
      );
    }
    assert_eq!(output.contains("_none"), js.contains("var _none = "), "{code}\n{js}");
    assert!(!js.contains("function _keepEnums"), "{code}\n{js}");
  }
  let table = "{ __proto__: null, E: { __proto__: null, A: 1 } });";
  for (code, expected) in [
    // The table exists before the namespace can use it, but not before its directives.
    (
      "namespace N { 'use strict'; export const enum E { A = 1 } export const t = f(N) }",
      "'use strict'; _addEnums(N, TABLE N.t = f(N);",
    ),
    // Freezing the object changes nothing.
    (
      "namespace N { export const t = 0 } Object.freeze(N); namespace N { export const enum E { A = 1 } } f(N);",
      "(function(N) { _addEnums(N, TABLE N.t = 0; })",
    ),
    // The static code of a class can already use it, and so can its decorators.
    (
      "class N { static x = f(this) } namespace N { export const enum E { A = 1 } } f(N);",
      "class N { static{ _addEnums(this, TABLE } static x = f(this); }",
    ),
    (
      "enum N { X } namespace N { export const enum E { A = 1 } } f(N);",
      "var N; (function(N) { _addEnums(N, TABLE N[N[\"X\"] = 0] = \"X\"; })(N || (N = {}));",
    ),
    (
      "enum N { X = f(N) } namespace N { export const enum E { A = 1 } }",
      "var N; (function(N) { _addEnums(N, TABLE N[N[\"X\"] = f(N)] = \"X\"; })(N || (N = {}));",
    ),
    // A function exists before all other statements.
    (
      "f(N); function N() {} namespace N { export const enum E { A = 1 } }",
      "_addEnums(N, TABLE f(N);",
    ),
    (
      "export namespace N.M { export const enum E { A = 1 } export const t = 0 }",
      "_addEnums(M, TABLE",
    ),
    (
      "namespace N { namespace M { export const enum E { A = 1 } export const t = 0 } export const get = () => M }",
      "_addEnums(M, TABLE",
    ),
    (
      "namespace N { export const enum D { A = 1 } export import E = D; export const t = 0 } f(N);",
      "_addEnums(N, TABLE",
    ),
    (
      "namespace N { export function self(this: unknown) { return this } export const enum E { A = 1 } } N.self();",
      "_addEnums(N, TABLE",
    ),
    // A derived class has the constants of its base class, whose value it keeps.
    (
      "class N {} namespace N { export const enum E { A = 1 } } class M extends N {} f(M);",
      "class M extends (_base = _extend(N), _take()) { static{ _inheritEnums(this, _base); } }",
    ),
    (
      "class N {} namespace N { export const enum E { A = 1 } } f(class extends N {});",
      "f(class extends (_base = _extend(N), _take()) { static{ _inheritEnums(this, _base); } });",
    ),
    (
      "class N {} namespace N { export const enum E { A = 1 } } const B = N; class M extends B {} f(M);",
      "class M extends (_base = _extend(B), _take()) { static{ _inheritEnums(this, _base); } }",
    ),
    (
      "class N {} namespace N { export const enum E { A = 1 } } f(N); class M extends (k as any) {}",
      "class M extends (_base = _extend(k), _take()) { static{ _inheritEnums(this, _base); } }",
    ),
    // The base class has no name.
    (
      "class N {} namespace N { export const enum E { A = 1 } } f(N); class M extends (class extends N {}) {}",
      "class M extends (_base1 = _extend(class extends (_base = _extend(N), _take()) { static{ _inheritEnums(this, _base); } }), _take()) { static{ _inheritEnums(this, _base1); } }",
    ),
    // The own constants of a derived class come next to the ones of its base class.
    (
      "class N {} namespace N { export const enum E { A = 1 } } class M extends N {} namespace M { export const enum E { B = 1 } } f(M); o.E.B;",
      "class M extends (_base = _extend(N), _take()) { static{ _inheritEnums(this, _base, { __proto__: null, E: { __proto__: null, B: 1 } }); } }",
    ),
    // An enum without code in its values stays in one statement.
    (
      "enum N { X } namespace N { export const enum D { A = 1 } } namespace M { export const enum E { A = 1 } export const t = 0 } f(M);",
      "_addEnums(M, TABLE",
    ),
    // Two names of an enum have the same values.
    (
      "namespace N { export const enum E { A = 1 } export import F = E; export const t = 0 } f(N); o.F.A;",
      "var _enum = { __proto__: null, A: 1 };",
    ),
    (
      "namespace N { export const enum E { A = 1, __proto__ = 2, 'a-b' = 3 } export const t = 0 } f(N); o.E.__proto__; o.E['a-b'];",
      "{ __proto__: null, A: 1, [\"__proto__\"]: 2, \"a-b\": 3 }",
    ),
    // The functions use no global name, so that all names of the program stay the same.
    (
      "class Reflect {} class WeakMap {} class Object {} function g(globalThis) {} namespace N { export const enum E { A = 1 } export const t = 0 } f(N); o.m?.().E.A;",
      "class Reflect { } class WeakMap { } class Object { } function g(globalThis) {}",
    ),
  ] {
    let js = run(&format!("{code} o.E.A;"));
    assert!(
      without_spaces(&js).contains(&expected.replace("TABLE", table)),
      "{code}\n{js}"
    );
    assert!(js.contains("_enumOf(o, \"E\", \"A\").A;"), "{code}\n{js}");
    // The file keeps the functions of the engine before any code of the program runs.
    let position = |text: &str| js.find(text).unwrap_or(usize::MAX);
    assert!(
      position("var _constants = class Table ") < position("_addEnums("),
      "{code}\n{js}"
    );
  }
  let js = run(
    "const _enumOf = 1, _constants = 2, _enum = 3, _addEnums = 4, _link = 5, _methodOf = 6, _hold = 7, _isMissing = 8, _take = 9, _enumOfKey = 10, _target = 11; namespace N { export const enum E { A = 1 } export const t = 0 } f(N); o.m?.(1)[k()].A;",
  );
  assert!(js.contains("_addEnums1(N, "), "{js}");
  assert!(
    js.contains(
      "_isMissingCall(o, (_target1, _call)=>_target1.m?.((_call(), 1))) ? void 0 : _enumOf1(_take1(), k(), \"A\").A;"
    ),
    "{js}"
  );
  assert!(js.contains("return _enumOfKey1(object, enums, name, member);"), "{js}");
  // No other expression can have these namespaces, or they do not exist at runtime.
  for code in [
    "namespace N { export const enum E { A = 1 } }",
    "class N {} namespace N { export const enum E { A = 1 } }",
    "namespace N { export const enum E { A = 1 } export const t = 0 } N.t; f(N.t);",
    "namespace N { export const enum E { A = 1 } export function t() { return 1 } } N.t(); N.t?.();",
    "namespace N { export namespace M { export const enum E { A = 1 } export const t = 0 } } import M = N.M; f(M.t);",
    "declare namespace N { const enum E { A = 1 } const t: 0; } f(N);",
    "declare class N {} namespace N { export const enum E { A = 1 } } f(N);",
    "namespace N { export const enum E { A = 1 } export const enum F { B = 1 } export const t = 0 } f(N); o.F.A;",
  ] {
    let js = run(&code.replace("o.F.A;", ""));
    assert!(!js.contains("_constants"), "{code}\n{js}");
    let js = run(&format!("{code} {}", if code.contains("F.A") { "" } else { "o.E.A;" }));
    assert!(!js.contains("_constants"), "{code}\n{js}");
  }
}

/// The read of a constant of an unknown object keeps the object of each call in front of it.
#[test]
fn test_constant_enums_of_unknown_methods() {
  let namespace = "namespace N { export const enum E { A = 42 } export const t = 0 } f(N);";
  let run = |code: &str, decorators: DecoratorsTranspileOption| {
    let code = format!("declare const o: Missing, k: Missing, f: Missing; {namespace} {code} export {{}};");
    let options = TranspileOptions {
      decorators,
      ..Default::default()
    };
    let js = transpile("a.ts", MediaType::TypeScript, &code, options);
    assert!(!js.starts_with("error"), "{js}");
    js
  };
  let call = |method: &str, args: &str| format!("{method}({args}) ? void 0 : _enumOf(_take(), \"E\", \"A\").A;");
  for (code, output) in [
    (
      "class C { #m() { return o } r() { return this.#m?.().E.A } }",
      call(
        "_isMissingMethod",
        "this, (_target, _call)=>_call ? _target.#m?.(..._call()) : _target.#m",
      ),
    ),
    (
      "class C { static #m = () => o; static r() { return C.#m?.(1).E.A } }",
      call("_isMissingCall", "C, (_target, _call)=>_target.#m?.((_call(), 1))"),
    ),
    // `super` is no value, and its methods run with `this`.
    (
      "class C extends k { r() { return super.m?.().E.A } }",
      call(
        "_isMissingMethod",
        "this, (_target, _call)=>_call ? super.m?.(..._call()) : super.m",
      ),
    ),
    (
      "class C extends k { static r() { return super[k()]?.(1).E.A } }",
      call(
        "_isMissingCall",
        "this, (_target, _call, _key)=>super[_key]?.((_call(), 1)), k()",
      ),
    ),
    (
      "async function g() { (await o).m?.(1).E.A }",
      call("_isMissingCall", "await o, (_target, _call)=>_target.m?.((_call(), 1))"),
    ),
    // Arguments that wait stay in their function, which has the variable of the call.
    (
      "async function g() { 'use strict'; o[k()]?.(await k).E.A }",
      "'use strict'; var _call; ".to_string()
        + &call(
          "_isSkipped",
          "_call = _start(o, k()), _take()[_call.key]?.((_call.isCalled = true, await k))",
        ),
    ),
    (
      "const g = async () => o.m?.(...await k).E.A;",
      "const g = async ()=>{ var _call; return ".to_string()
        + &call(
          "_isSkipped",
          "_call = _start(o), _take().m?.(...(_call.isCalled = true, await k))",
        ),
    ),
    (
      "function* g() { return o.m?.(class { [yield] = 1 }).E.A }",
      "function* g() { var _call; return ".to_string()
        + &call(
          "_isSkipped",
          "_call = _start(o), _take().m?.((_call.isCalled = true, class { [yield] = 1; }))",
        ),
    ),
    (
      "await o.m?.(await k).E.A;",
      call(
        "_isSkipped",
        "_call = _start(o), _take().m?.((_call.isCalled = true, await k))",
      )
      .replace("_isSkipped", "await (_isSkipped")
      .replace(".A;", ".A);"),
    ),
  ] {
    let js = run(code, Default::default());
    let text = js.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(text.contains(&output), "{code}\n{js}");
  }
  // Direct eval sees only reserved helper names. The arguments stay in the original scope.
  for (code, before, after) in [
    (
      r#"function g() { return o.m?.(async () => await k, eval("var x")).E.A }"#,
      "function g() { var _constants_",
      r#".isCalled = true, async ()=>await k), eval("var x"))) ? void 0 :"#,
    ),
    // A parameter has no place for a variable.
    (
      r#"function g(x = o.m?.(eval("1")).E.A) {}"#,
      "function g(x = _constants_",
      r#"()(eval("1")), "E", "A").A) {}"#,
    ),
  ] {
    let js = run(code, Default::default());
    let text = js.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(text.contains(before) && text.contains(after), "{code}\n{js}");
    for name in [
      "_call",
      "_enumOf",
      "_hold",
      "_isSkipped",
      "_methodOf",
      "_start",
      "_take",
    ] {
      assert!(!js.contains(name), "{code}\n{js}");
    }
  }
  let js = run("class C { static r = o.E.A; [o.E.A]() {} }", Default::default());
  assert_eq!(2, js.matches("_enumOf(o, \"E\", \"A\").A").count(), "{js}");
  // Keep the rest of the parameter outside the local scope of the class.
  let js = run(
    "class B {} namespace B { export const enum E { A = 1 } } function g(x = (eval('var a=1'), class extends B {})) { return x } f(g()); o.E.A;",
    Default::default(),
  );
  let text = js.split_whitespace().collect::<Vec<_>>().join(" ");
  assert!(
    text.contains("function g(x = (eval('var a=1'), (()=>{ var _constants_"),
    "{js}"
  );
  assert!(!js.contains("_bases") && !js.contains("_takeBase"), "{js}");
  // A decorator can return another class, which has the constants, too.
  let code = "class B {} namespace B { export const enum E { A = 1 } } @k class C extends B {} f(C); o.E.A;";
  for (decorators, decorator) in [
    (DecoratorsTranspileOption::Ecma, "_keepEnums(k, void 0, ()=>_base)"),
    (
      DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: false },
      "_keepEnums(k)",
    ),
    (DecoratorsTranspileOption::None, "_keepEnums(k, void 0, ()=>_base)"),
  ] {
    let js = run(code, decorators);
    assert!(js.contains(decorator), "{js}");
    assert!(js.contains("extends (_base = _extend(B), _take())"), "{js}");
  }
  // A decorator keeps its object.
  let js = run(
    "@o.d class C extends B {} f(C); o.E.A; class B {} namespace B { export const enum E { A = 1 } }",
    DecoratorsTranspileOption::None,
  );
  assert!(
    js.contains("@_keepEnums(_methodOf(_hold(o), _take().d), void 0, ()=>_base)"),
    "{js}"
  );
  let js = run("@k class C {} f(C); o.E.A;", DecoratorsTranspileOption::None);
  assert!(!js.contains("_keepEnums"), "{js}");
}

/// The names of a script belong to all scripts, so the functions and values for constant enums are in one object without such a
/// name.
#[test]
fn test_constant_enums_of_scripts() {
  let run = |code: &str| {
    let js = transpile("a.ts", MediaType::TypeScript, code, Default::default());
    assert!(!js.starts_with("error"), "{js}");
    js
  };
  // The variable of a script. Its name depends on the text. The scripts have another one for their table.
  let variable = |js: &str| {
    let name = js.strip_prefix("var _constants_shared_3;\nvar ");
    let name = name.and_then(|js| js.split(' ').next());
    let is_shared = |name: &str| {
      let hash = name.strip_prefix("_constants_");
      hash.is_some_and(|hash| hash.len() == 16 && hash.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')))
    };
    let name = name.filter(|name| is_shared(name));
    name.unwrap_or_else(|| panic!("{js}")).to_string()
  };
  let namespace = "namespace N { export const enum E { A = 1 } export import F = E; export const t = 0 } f(N);";
  let js = run(&format!(
    "declare const o: Missing, f: Missing; {namespace} o.E.A; o.m?.().E.A;"
  ));
  let object = variable(&js);
  for expected in [
    format!("var {object} = {object}?._addEnums ? {object} : (()=>{{\n  var _constants = "),
    "\n  _constants = _constants_shared_3 ??= _constants;\n".into(),
    format!("{object}._addEnums(N, {{"),
    format!("\n{object}._enumOf(o, \"E\", \"A\").A;\n"),
    format!(
      "\n{object}._isMissingMethod(o, (_target, _call)=>_call ? _target.m?.(..._call()) : _target.m) ? void 0 : "
    ),
    "\n})();\n".into(),
  ] {
    assert!(js.contains(&expected), "{expected}\n{js}");
  }
  assert!(!js.contains("globalThis"), "{js}");
  // Nothing else outside of a block or a function declares a name that the source does not have.
  let is_declaration = |line: &&str| {
    ["var ", "let ", "const ", "function ", "class "]
      .iter()
      .any(|start| line.starts_with(start))
  };
  assert_eq!(
    vec!["var N;"],
    js.lines().skip(2).filter(is_declaration).collect::<Vec<_>>(),
    "{js}"
  );
  // The variable also has the values that two names share.
  let name = |code: &str| {
    let js = run(&format!(
      "declare const o: Missing, f: Missing; {namespace} o.E.A; o.F.A; {code}"
    ));
    let object = variable(&js);
    assert_eq!(2, js.matches(&format!("{object}.values[0]")).count(), "{js}");
    object
  };
  assert_eq!(name("f(1);"), name("f(1);"));
  assert_ne!(name("f(1);"), name("f(2);"));
  // Each file is compiled on its own. The first one does not know that the other one reads `E`, and the other one does not know
  // that the first one has it, so none of them has a lookup. Both of them have to name such an enum and its member.
  for code in [
    "namespace N { export const enum E { A = 42 } export const x = 1 }",
    "function read(x: ID<typeof N>) { return x.E.A } var result = read(N);",
  ] {
    let js = run(code);
    assert!(!js.contains("_constants"), "{code}\n{js}");
  }
  for code in [
    "namespace N { export const enum E { A = 42 } export const x = 1 } declare const o: Missing; if (o) o.E.A;",
    "const enum E { A = 42 } namespace M { export const enum E { A = 7 } export const x = 1 } function read(x: ID<typeof N>) { return x.E.A } var result = read(N);",
  ] {
    let js = run(code);
    assert!(js.contains(&format!("{}._enumOf(", variable(&js))), "{code}\n{js}");
  }
  // A file that is a module for another reason than its code has functions of its own, and its enums are no global variables.
  let code = format!("declare const o: Missing, f: Missing; {namespace} enum G {{ A = 1 }} o.E.A;");
  let as_module = TranspileOptions {
    module_kind: Some(ModuleKind::Esm),
    ..Default::default()
  };
  for (name, media_type, options) in [
    ("a.mts", MediaType::Mts, TranspileOptions::default()),
    ("a.cts", MediaType::Cts, TranspileOptions::default()),
    ("a.ts", MediaType::TypeScript, as_module),
  ] {
    let js = transpile(name, media_type, &code, options);
    assert!(js.contains("var _constants = class Table "), "{name}\n{js}");
    assert!(js.contains("\n_enumOf(o, \"E\", \"A\").A;"), "{name}\n{js}");
    assert!(js.contains("var G = /*#__PURE__*/ function(G) {"), "{name}\n{js}");
  }
}

/// The program sees no difference between a namespace with such an enum and one without it: there is no property, whatever the
/// name of the enum is, and nothing looks into other objects than the ones of the program.
#[test]
fn test_constant_enums_without_properties() {
  for (declaration, name) in [
    ("function N() {}", "name"),
    ("function N() {}", "length"),
    ("class N {}", "call"),
    ("", "toString"),
    ("", "constructor"),
    ("class Base { static E = { A: 9 } } class N extends Base {}", "E"),
    ("class N extends (f as any) {}", "E"),
  ] {
    let code = format!(
      "declare const o: Missing, k: Missing, f: Missing; {declaration} namespace N {{ export const enum {name} {{ A = 42 }} export const t = 0 }} f(N);"
    );
    let run = |reads: &str| {
      let js = transpile(
        "a.ts",
        MediaType::TypeScript,
        &format!("{code} {reads} export {{}};"),
        Default::default(),
      );
      assert!(!js.starts_with("error"), "{js}");
      js
    };
    let js = run(&format!("o.{name}.A; o[k].A; o?.{name}.A; o.n.{name}['A'];"));
    assert!(js.contains(&format!("{name}: {{")), "{js}");
    assert!(
      !js.contains(&format!("(N, \"{name}\"")) && !js.contains(&format!("N.{name}")),
      "{js}"
    );
    for expected in [
      format!("\n_enumOf(o, \"{name}\", \"A\").A;\n"),
      "\n_enumOf(o, k, \"A\").A;\n".into(),
      format!("\n_isMissing(o) ? void 0 : _enumOf(_take(), \"{name}\", \"A\").A;\n"),
      format!("\n_enumOf(o.n, \"{name}\", \"A\")['A'];\n"),
    ] {
      assert!(js.contains(&expected), "{expected}\n{js}");
    }
    // Reads with other names stay the same, and so does the file if nothing else reads the enum.
    let js = run(&format!("o.{name}.B; o.other.A;"));
    assert!(js.contains(&format!("\no.{name}.B;\no.other.A;\n")), "{js}");
    assert!(!js.contains("_constants"), "{js}");
  }
}

/// Each namespace uses the same values, so the output grows with the source and not with the pairs of enums and namespaces.
#[test]
fn test_constant_enums_with_shared_values() {
  let run = |count: usize| {
    let names: String = (0..count).map(|index| format!("A{index} = {index}, ")).collect();
    let namespaces: String = (0..count)
      .map(|index| format!("namespace N{index} {{ export import F = N.E; export const t = 0 }} f(N{index}); "))
      .collect();
    let reads: String = (0..count).map(|index| format!("o.F.A{index}; ")).collect();
    let code = format!(
      "declare const o: Missing, f: Missing; namespace N {{ export const enum E {{ {names} }} export const t = 0 }} {namespaces} {reads} export {{}};"
    );
    transpile("a.ts", MediaType::TypeScript, &code, Default::default())
  };
  let js = run(64);
  assert_eq!(64, js.matches("F: _enum").count(), "{js}");
  assert_eq!(1, js.matches("A63: 63").count(), "{js}");
  assert!(run(128).len() < js.len() * 5 / 2, "{}", js.len());
}

/// Each read only looks at the enums with its names, also if only the running program knows the name of the enum.
#[test]
fn test_constant_enums_of_many_unknown_objects() {
  let count = 400;
  let enums: String = (0..count)
    .map(|index| format!("export const enum E{index} {{ A = {index}, A{index} = {index} }} "))
    .collect();
  let same = "o.E1.A; ".repeat(count);
  let different: String = (0..count).map(|index| format!("o.E{index}.A; ")).collect();
  let dynamic: String = (0..count).map(|index| format!("o[k].A{index}; ")).collect();
  let missing: String = (0..count).map(|index| format!("o.F{index}.A; ")).collect();
  // Three of the tables are in the functions.
  for (uses, tables) in [(same, 5), (different, count + 4), (dynamic, count + 4), (missing, 0)] {
    let code = format!(
      "namespace N {{ {enums} export const t = 0 }} f(N); declare const o: Missing, k: Missing; {uses} export {{}};"
    );
    let js = transpile("a.ts", MediaType::TypeScript, &code, Default::default());
    assert_eq!(tables, js.matches("__proto__: null").count());
    assert!(js.len() < count * 160, "{}", js.len());
    // The object leads to the values without a loop.
    let lookup = js
      .split("function _enumOf")
      .nth(1)
      .and_then(|code| code.split("\n}\n").next());
    assert!(
      !lookup.is_some_and(|code| code.contains("for") || code.contains("while")),
      "{js}"
    );
  }
  // The aliases of an enum share its members. All pairs of them would be too many for such a file.
  let run = |count: usize| {
    let members: String = (0..count).map(|index| format!("A{index} = {index}, ")).collect();
    let aliases: String = (0..count)
      .map(|index| format!("export import F{index} = E; "))
      .collect();
    let uses: String = (0..count).map(|index| format!("o.F{index}.A{index}; ")).collect();
    let code = format!(
      "namespace N {{ export const enum E {{ {members} }} {aliases} export const t = 0 }} f(N); declare const o: Missing; {uses} export {{}};"
    );
    transpile("a.ts", MediaType::TypeScript, &code, Default::default()).len()
  };
  assert!(run(128) < run(64) * 5 / 2);
  assert!(run(2_000) < run(1_000) * 5 / 2);
}

/// Only a namespace that other code can get has the table. Many expressions pass one on without naming it.
#[test]
fn test_constant_enums_of_passed_namespaces() {
  let is_passed = |code: &str| {
    let code = format!("declare const o: Missing, k: Missing; {code} o.E.A; export {{}};");
    let js = transpile("a.ts", MediaType::TypeScript, &code, Default::default());
    assert!(!js.starts_with("error"), "{js}");
    js.contains("_constants")
  };
  let members = "export const enum E { A = 1 }";
  for (code, expected) in [
    ("namespace N { MEMBERS export const t = 0 } o.x = N;", true),
    ("namespace N { MEMBERS export const t = 0 } o[N as any];", true),
    ("namespace N { MEMBERS export const t = 0 } const v = { N };", true),
    ("namespace N { MEMBERS export const t = 0 } const { t } = N;", true),
    ("namespace N { MEMBERS export const t = 0 } export { N };", true),
    ("namespace N { MEMBERS export const t = 0 } export default N;", true),
    ("export namespace N { MEMBERS export const t = 0 }", true),
    ("namespace N { MEMBERS export const t = 0 } N[k];", true),
    ("namespace N { MEMBERS export const t = 0 } eval(k);", true),
    (
      "namespace N { export namespace M { MEMBERS export const t = 0 } } f(N);",
      true,
    ),
    ("namespace N { MEMBERS export const t = 0 } N.t; N[\"t\"];", false),
    ("namespace N { MEMBERS export const t = 0 } typeof N.t;", false),
    // Code of the program can run with the namespace as `this`.
    (
      "namespace N { MEMBERS export function g(this: any) { return f(this) } } N.g();",
      true,
    ),
    (
      "namespace N { MEMBERS export function g(this: any) { return f(this) } } (N.g!)();",
      true,
    ),
    (
      "namespace N { MEMBERS export function g(this: any) { return f(this) } } (<any>N.g)?.();",
      true,
    ),
    (
      "namespace N { MEMBERS export function g(this: any) { return f(this) } } N?.g``;",
      true,
    ),
    (
      "namespace N { MEMBERS export function g() { return f(1) } } N.g();",
      false,
    ),
    // An object of a class leads to the class.
    ("class N {} namespace N { MEMBERS } new N();", true),
    ("class N {} namespace N { MEMBERS } class M extends N {}", true),
    (
      "class N { static m() { return f(this) } } namespace N { MEMBERS }",
      true,
    ),
    ("@f class N {} namespace N { MEMBERS }", true),
    ("class N {} namespace N { MEMBERS export const t = 0 } N.t;", false),
  ] {
    assert_eq!(expected, is_passed(&code.replace("MEMBERS", members)), "{code}");
  }
}

#[test]
fn test_ambient_namespace_members() {
  let run = |member: &str, usage: &str| {
    transpile(
      "a.ts",
      MediaType::TypeScript,
      &format!("namespace A {{ export {member} }} {usage}"),
      Default::default(),
    )
  };
  for member in [
    "declare let n: number;",
    "declare class X {}",
    "declare function f(): void;",
    "declare namespace X {let n: number;}",
  ] {
    let code = run(member, "export = A;");
    assert!(
      code.contains("function(A)") && code.contains("module.exports = A;"),
      "{code}"
    );
  }
  assert!(run("declare let n: number;", "A.n=42; import B=A.n; export = B;").contains("module.exports = B;"));
  assert_eq!("", run("interface X {}", "export = A;"));
}

#[test]
fn test_verbatim_local_module_marker() {
  for binding in [
    "import type X=require('m');",
    "import type {X} from 'm';",
    "namespace A {export const x=1;} import X=A.x;",
  ] {
    for export in ["export {};", "export { type X };", "export type { X };"] {
      for var_decl_imports in [false, true] {
        let output = transpile(
          "a.ts",
          MediaType::TypeScript,
          &format!("{binding} {export} console.log(this);"),
          TranspileOptions {
            var_decl_imports,
            verbatim_module_syntax: true,
            ..Default::default()
          },
        );
        assert_eq!(
          !var_decl_imports && !export.starts_with("export type"),
          output.contains("export { };"),
          "{output}"
        );
        assert_javascript(&output);
      }
    }
  }
}

#[test]
fn test_namespace_proto_alias() {
  for value in ["42", "{}"] {
    let code = transpile(
      "a.ts",
      MediaType::TypeScript,
      &format!(
        "namespace A {{export const y={value};}} namespace N.B {{const Object=1; export import __proto__=A.y;}} const o={{}}; o.__proto__=null; export = N.B;"
      ),
      Default::default(),
    );
    assert!(
      code.contains("names = [\n      \"__proto__\"\n    ];")
        && code.contains("_exports.__proto__ = A.y;")
        && code.contains("o.__proto__ = null;"),
      "{code}"
    );
  }
}

#[test]
fn test_variable_import_attributes_and_names() {
  let options = TranspileOptions {
    var_decl_imports: true,
    ..Default::default()
  };
  for kind in ["import", "export * from"] {
    for key in ["__proto__", "'__proto__'"] {
      let code = transpile(
        "a.js",
        MediaType::JavaScript,
        &format!("{kind} 'm' with {{ {key}: 'foo' }};"),
        options.clone(),
      );
      assert!(code.replace('\'', "\"").contains("[\"__proto__\"]: \"foo\""), "{code}");
    }
  }
  let code = transpile(
    "a.ts",
    MediaType::TypeScript,
    "import d, {'a b' as x, foo as bar, type T} from 'm'; export {x as y, 'a b' as z} from 'n'; const SyntaxError=1; run();",
    options,
  );
  for name in ["default", "a b", "foo", "x"] {
    assert!(code.contains(&format!("\"{name}\" in ns")), "{code}");
  }
  assert!(
    !code.contains("\"T\" in")
      && code.contains("throw new globalThis.SyntaxError(")
      && code.contains("const SyntaxError = 1;"),
    "{code}"
  );
  assert_eq!(2, code.matches("await import(").count());
  assert!(code.rfind("await import(") < code.find("run();"));
}

#[test]
fn test_variable_import_license() {
  for next in [
    "export default function() {}\nexport const after=3;",
    "export namespace N {export const a=1;}",
    "export default function() {}",
    "const enum N { X } console.log(N.X);",
    "const enum N { X }",
    "export enum N { X }",
    "",
  ] {
    let code = transpile_with(
      "a.ts",
      MediaType::TypeScript,
      &format!("/*! license */\nimport type {{T}} from 'm';\n{next}"),
      TranspileOptions {
        var_decl_imports: true,
        ..Default::default()
      },
      EmitOptions {
        inline_sources: false,
        remove_comments: false,
        source_map: SourceMapOption::None,
      },
    );
    assert!(code.trim_start().starts_with("/*! license */"), "{code}");
    assert_eq!(1, code.matches("license").count());
  }
}

#[test]
fn test_precompile_indirect_values() {
  let options = precompile(&[], &[], Some("preact"));
  for (source, expected) in [
    (
      "const child=<p title='A'/>; export default <C>{child}</C>;",
      "title: \"A\"",
    ),
    ("const icon=<></>; export default <C icon={icon}/>;", "_jsx(_Fragment,"),
    ("export default <path strokeDashArray='5 5'/>;", "strokeDashArray:"),
    (
      "export default <path externalResourcesRequired='true'/>;",
      "externalResourcesRequired:",
    ),
    ("const item={icon:<b/>}; export default <C {...item}/>;", "_jsx(\"b\""),
    ("const make=()=> <i/>; export default <C icon={make()}/>;", "_jsx(\"i\""),
    (
      "function Stroke(){return <path strokeDashArray='5 5'/>;} export default <svg><Stroke/></svg>;",
      "strokeDashArray:",
    ),
    (
      "const path=<path externalResourcesRequired='true'/>; export default <svg>{path}</svg>;",
      "externalResourcesRequired:",
    ),
  ] {
    let code = transpile("a.tsx", MediaType::Tsx, source, options.clone());
    assert!(code.contains(expected) && !code.contains("jsxTemplate"), "{code}");
  }
}

#[test]
fn test_precompile_classic_override() {
  let prefix = "/** @jsxRuntime classic */\n/** @jsx h */\n";
  for (module_kind, var_decl_imports) in [(None, false), (Some(ModuleKind::Cjs), false), (None, true)] {
    let options = TranspileOptions {
      module_kind,
      var_decl_imports,
      ..precompile(&[], &[], Some("preact"))
    };
    for factory in ["function h() {return 'classic';}", "import h=require('factory');"] {
      let code = transpile(
        "a.tsx",
        MediaType::Tsx,
        &format!("{prefix}{factory} module.exports=<p/>;"),
        options.clone(),
      );
      assert!(
        code.contains("h(\"p\", null)") && !code.contains("jsx-runtime"),
        "{code}"
      );
      assert_eq!(
        factory.starts_with("import"),
        code.contains("require(\"factory\")"),
        "{code}"
      );
    }
  }
}

#[test]
fn test_precompile_deep_static_elements() {
  for depth in [10, 50, 100] {
    let markup = format!("{}a{}", "<div>".repeat(depth), "</div>".repeat(depth));
    let code = transpile(
      "a.tsx",
      MediaType::Tsx,
      &format!("export default {markup}"),
      precompile(&[], &[], None),
    );
    assert_eq!(1, code.matches(&markup).count());
    assert_eq!(1, code.matches("_jsxTemplate(").count());
  }
}

#[test]
fn test_precompile_optional_attributes() {
  for attr in ["ref={null}", "ref={callback}", "title={read()}"] {
    let code = transpile(
      "a.tsx",
      MediaType::Tsx,
      &format!("export default <div id='a' {attr} dir='ltr'/>;"),
      precompile(&[], &["ref", "title"], Some("preact")),
    );
    assert!(
      code.contains("attr && \" \" + attr") && code.contains("id=\"a\"'"),
      "{code}"
    );
    assert_eq!(1, code.matches("_jsxAttr(").count());
    assert_eq!(attr.matches("read()").count(), code.matches("read()").count());
  }
  // The hook could run the code of a reference, so only the option selects it.
  for attr in ["ref={null}", "ref={callback()}", "ref='a'"] {
    let code = transpile(
      "a.tsx",
      MediaType::Tsx,
      &format!("export default <p><b {attr}/></p>;"),
      precompile(&[], &[], Some("preact")),
    );
    assert!(
      code.contains("_jsxTemplate(") && code.contains("_jsx(\"b\", {\n  ref: ") && !code.contains("_jsxAttr"),
      "{code}"
    );
    assert_eq!(
      attr.matches("callback()").count(),
      code.matches("callback()").count(),
      "{code}"
    );
  }
}

#[test]
fn test_jsx_component_identifiers() {
  for jsx in [
    Some(JsxRuntime::Classic(Default::default())),
    Some(JsxRuntime::Automatic(Default::default())),
    precompile(&[], &[], None).jsx,
  ] {
    let run = |tag| {
      transpile(
        "a.tsx",
        MediaType::Tsx,
        &format!("export default <{tag}/>;"),
        TranspileOptions {
          jsx: jsx.clone(),
          ..Default::default()
        },
      )
    };
    for tag in [
      "X-Y",
      "Foo-",
      "UI.foo-bar",
      "X-Y.C",
      "UI.foo-bar.Baz",
      "class.X",
      "import.meta",
      "default.X",
      "new.X",
      "await.X",
      "yield.X",
    ] {
      let error = run(tag);
      assert!(
        error.starts_with("error: Invalid JSX component identifier") && error.contains("file:///a.tsx:1:"),
        "{error}"
      );
    }
    for tag in ["my-tag", "UI.Component", "UI.class", "this.X"] {
      let js = run(tag);
      assert!(js.contains(tag), "{js}");
      assert_javascript(&js);
    }
  }
}

#[test]
fn test_jsx_directive_order() {
  for jsx in [
    Some(JsxRuntime::Automatic(Default::default())),
    precompile(&[], &[], None).jsx,
  ] {
    let run = |directives| {
      transpile(
        "a.tsx",
        MediaType::Tsx,
        &format!("{directives} const el=<p/>;"),
        TranspileOptions {
          jsx: jsx.clone(),
          ..Default::default()
        },
      )
    };
    let automatic = run("/* @jsxRuntime classic */ /* @jsxImportSource preact */");
    assert!(
      automatic.contains("preact/jsx-runtime") && !automatic.contains("React.createElement"),
      "{automatic}"
    );
    let classic = run("/* @jsxImportSource preact */ /* @jsxRuntime classic */");
    assert!(
      classic.contains("React.createElement") && !classic.contains("jsx-runtime"),
      "{classic}"
    );
  }
}

#[test]
fn test_namespace_directive_boundary() {
  for prefix in ["", "\"use strict\";"] {
    for (before, expected) in [("", "\"use strict\";"), ("type T=0;", "(\"use strict\");")] {
      let js = transpile(
        "a.ts",
        MediaType::TypeScript,
        &format!("{prefix} namespace N {{{before}\"use strict\";export const f=function(){{return this;}};}}"),
        Default::default(),
      );
      assert!(js.contains(&format!("function(N) {{\n  {expected}")), "{js}");
      assert_javascript(&js);
    }
  }
}

#[test]
fn test_namespace_own_members() {
  for child in ["__proto__", "constructor", "toString"] {
    for decl in [
      format!("namespace N.{child} {{export const y=42;}}"),
      format!("namespace N {{export enum {child} {{y=42}}}}"),
      format!("namespace N {{export namespace {child} {{export const y=42;}}}}"),
    ] {
      let js = transpile(
        "a.ts",
        MediaType::TypeScript,
        &format!("{decl} export=N;"),
        Default::default(),
      );
      assert!(
        js.contains(&format!(
          r#"Object.getOwnPropertyDescriptor(N, "{child}") && N.{child}"#
        )),
        "{js}"
      );
      let created = if child == "__proto__" {
        "(_exports.__proto__ = {})".to_owned()
      } else {
        format!(r#"Object.defineProperty(N, "{child}""#)
      };
      assert!(js.contains(&created), "{js}");
      assert_javascript(&js);
    }
  }
  for member in [
    "const __proto__=42;",
    "let a=1,__proto__={k:42},c=3;",
    "class __proto__ {}",
    "function __proto__(){}",
    "const {x:__proto__}={x:42};",
  ] {
    let js = transpile(
      "a.ts",
      MediaType::TypeScript,
      &format!("namespace N {{export {member} const o={{}};o.__proto__=null;}} export=N;"),
      Default::default(),
    );
    assert!(
      js.contains("names = [\n    \"__proto__\"\n  ];")
        && js.contains("Object.defineProperty(_exports, name, {\n      __proto__: null,")
        && js.contains("_exports.__proto__")
        && js.contains("o.__proto__ = null;"),
      "{js}"
    );
    assert_javascript(&js);
  }
  // The first assignment creates the export.
  let js = transpile(
    "a.ts",
    MediaType::TypeScript,
    "namespace N {export let __proto__: unknown; __proto__={k:42};} export=N;",
    Default::default(),
  );
  assert!(
    js.contains("Object.defineProperty(N, name,") && js.contains("_exports.__proto__ = {"),
    "{js}"
  );
  assert_javascript(&js);
  let js = transpile(
    "a.ts",
    MediaType::TypeScript,
    "enum E {__proto__=42} export=E;",
    Default::default(),
  );
  assert!(
    js.contains(r#"E[Object.defineProperty(E, "__proto__""#) && js.contains(r#").__proto__] = "__proto__";"#),
    "{js}"
  );
  assert_javascript(&js);
}

#[test]
fn test_precompile_attribute_context() {
  let run = |element, dynamic: &[&str]| {
    transpile(
      "a.tsx",
      MediaType::Tsx,
      &format!("export default {element};"),
      precompile(&[], dynamic, Some("preact")),
    )
  };
  for (element, prop) in [
    ("<div defaultSelected={true}/>", "defaultSelected"),
    ("<div tabIndex={0}/>", "tabIndex"),
    ("<label htmlFor='id'/>", "htmlFor"),
    ("<label className='x'/>", "className"),
    ("<svg><path strokeWidth={2}/></svg>", "strokeWidth"),
  ] {
    let js = run(element, &[prop]);
    assert!(js.contains(&format!("{prop}:")) && !js.contains("jsxTemplate"), "{js}");
  }
  // The renderer writes these in lower case, except inside of SVG.
  for (element, name) in [
    ("<svg contentScriptType='a'/>", "contentScriptType"),
    ("<svg contentStyleType='a'><g/></svg>", "contentStyleType"),
    ("<p autoReverse='a'/>", "autoReverse"),
    ("<x-star colorInterpolation='ok'/>", "colorInterpolation"),
    // It uses the letters of all alphabets, keeps a name with a hyphen after four characters, and looks at the start of a
    // name with a namespace.
    ("<p colÖ='a'/>", "colÖ"),
    ("<p colA-B='a'/>", "\"colA-B\""),
    ("<p colA:b='a'/>", "\"colA:b\""),
  ] {
    let js = run(element, &[]);
    assert!(js.contains(&format!("{name}:")) && !js.contains("jsxTemplate"), "{js}");
  }
  for (element, expected) in [
    ("<td colSpan='2'/>", r#"<td colspan="2""#),
    ("<x-star color='ok'/>", r#"<x-star color="ok""#),
    (
      "<svg><path colorInterpolation='ok'/></svg>",
      r#"<path color-interpolation="ok""#,
    ),
    ("<x-star strokeWidth='3'/>", r#"<x-star strokeWidth="3""#),
    (
      "<svg strokeWidth='2'><circle strokeWidth='3'/></svg>",
      r#"<svg strokeWidth="2"><circle stroke-width="3""#,
    ),
    (
      "<svg><circle contentScriptType='x' contentStyleType='y'/></svg>",
      r#"contentScriptType="x" contentStyleType="y""#,
    ),
    (
      "<svg><foreignObject><x-star strokeWidth='3'/></foreignObject></svg>",
      "strokeWidth:",
    ),
  ] {
    let js = run(element, &[]);
    assert!(js.contains(expected), "{js}");
    assert_javascript(&js);
  }
}

#[test]
fn test_precompile_inspectable_bindings() {
  for (source, var_decl_imports) in [
    ("export const el=<p title='ok'/>;const f=<></>;", true),
    (
      "const el=<p title='ok'/>;const f=<></>;export default eval('el.props.title');",
      false,
    ),
  ] {
    let js = transpile(
      "a.tsx",
      MediaType::Tsx,
      source,
      TranspileOptions {
        var_decl_imports,
        ..precompile(&[], &[], Some("preact"))
      },
    );
    assert!(
      js.contains("title: \"ok\"") && js.contains("_jsx(_Fragment,") && !js.contains("jsxTemplate"),
      "{js}"
    );
    assert_javascript(&js);
  }
}

#[test]
fn test_repeated_namespace_alias() {
  let run = |tail| {
    transpile(
      "a.ts",
      MediaType::TypeScript,
      &format!(
        "namespace A {{export const y=12;export import Self=A;export interface T{{}}}} import V=A.Self.Self.{tail};export=V;"
      ),
      Default::default(),
    )
  };
  let erased = run("T");
  assert!(
    !erased.contains("module.exports") && !erased.contains("const V"),
    "{erased}"
  );
  let value = run("y");
  assert!(
    value.contains("const V = A.Self.Self.y;") && value.contains("module.exports = V;"),
    "{value}"
  );
  let cycle = transpile(
    "a.ts",
    MediaType::TypeScript,
    "import A=B;import B=A;export=A;",
    Default::default(),
  );
  assert!(cycle.contains("module.exports = A;"), "{cycle}");
}

#[test]
fn test_variable_import_error_binding() {
  let js = transpile(
    "a.ts",
    MediaType::TypeScript,
    "import {self,global} from 'm'; const globalThis=1,SyntaxError=2;",
    TranspileOptions {
      var_decl_imports: true,
      ..Default::default()
    },
  );
  assert!(
    js.contains("const { self, global }") && js.contains("const globalThis = 1, SyntaxError = 2;"),
    "{js}"
  );
  assert_javascript(&js);
  let isolated = transpile(
    "a.ts",
    MediaType::TypeScript,
    "const SyntaxError = 1, globalThis = 2; import {missing} from 'm';",
    TranspileOptions {
      var_decl_imports: true,
      ..Default::default()
    },
  );
  assert!(
    isolated.contains("Missing export 'missing'")
      && isolated.contains("return error.constructor;")
      && !isolated.contains("typeof self"),
    "{isolated}"
  );
  for (input, binding, constructor) in [
    (
      "import {x} from 'm'; function f(){ const SyntaxError=123; return eval('SyntaxError'); }",
      "const SyntaxError = 123;",
      "globalThis.SyntaxError",
    ),
    (
      "import {SyntaxError} from 'm';",
      "const { SyntaxError }",
      "globalThis.SyntaxError",
    ),
    (
      "import {x} from 'm';const globalThis=1;",
      "const globalThis = 1;",
      "SyntaxError",
    ),
  ] {
    let js = transpile(
      "a.ts",
      MediaType::TypeScript,
      input,
      TranspileOptions {
        var_decl_imports: true,
        ..Default::default()
      },
    );
    assert!(
      js.contains(binding) && js.contains(&format!("throw new {constructor}(")),
      "{js}"
    );
  }
}

#[test]
fn test_variable_reexport_comments() {
  for export in ["{ /*! terms */ foo }", "{ foo as /*! terms */ bar }", "/*! terms */ *"] {
    let js = transpile_with(
      "a.ts",
      MediaType::TypeScript,
      &format!("/*! before */\nexport {export} from 'm'; // after\nrun();"),
      TranspileOptions {
        var_decl_imports: true,
        ..Default::default()
      },
      EmitOptions {
        inline_sources: false,
        remove_comments: false,
        source_map: SourceMapOption::None,
      },
    );
    for text in ["before", "terms", "after"] {
      assert_eq!(1, js.matches(text).count(), "{js}");
    }
    assert!(
      js.find("before") < js.find("terms")
        && js.find("terms") < js.find("\"m\"")
        && js.find("\"m\"") < js.find("after"),
      "{js}"
    );
  }
}

#[test]
fn test_commonjs_namespace_locations() {
  let run = |code| {
    transpile(
      "a.ts",
      MediaType::TypeScript,
      code,
      TranspileOptions {
        module_kind: Some(ModuleKind::Cjs),
        ..Default::default()
      },
    )
  };
  let js = run("namespace require {export type T=1;}\nnamespace require {export const x=1;}\nimport 'm';");
  assert!(
    js.contains("file:///a.ts:2:11") && !js.contains("file:///a.ts:1:"),
    "{js}"
  );
  let js = run(
    "export namespace Foo {export type T=1;}\nexport namespace Foo {export const x=1;}\nexport namespace Foo {export const y=2;}\nexport namespace Bar {export const y=2;}",
  );
  assert_eq!(js.matches("file:///a.ts:").count(), 2, "{js}");
  assert!(
    js.contains("file:///a.ts:2:1") && js.contains("file:///a.ts:4:1"),
    "{js}"
  );
}

#[test]
fn test_commonjs_decorator_scope() {
  let run = |source: &str| transpile("a.cts", MediaType::Cts, source, Default::default());
  for class in [
    "@dec(await f()) class A {}",
    "class A { @dec(await f()) x = 1; }",
    "class A { @dec(await f()) get x() {return 1;} }",
    "class A { @dec(await f()) async m() {} }",
    "class A { @dec(await f()) m() {} }",
    "class A { m(@dec(await f()) arg: number) {} }",
  ] {
    let output = run(class);
    assert!(
      output.contains("Top-level await") && output.ends_with(&format!(":1:{}", class.find("await").unwrap() + 1)),
      "{output}"
    );
    let nested = run(&format!("async function f() {{ {class} }}"));
    assert!(
      nested.contains("@dec(await f())") && !nested.starts_with("error:"),
      "{nested}"
    );
  }
  assert!(run("class A { async m() { await f(); } }").contains("await f();"));
}

#[test]
fn test_erased_declaration_comments() {
  for (module_kind, var_decl_imports) in [
    (ModuleKind::Esm, true),
    (ModuleKind::Esm, false),
    (ModuleKind::Cjs, false),
  ] {
    for decl in [
      "interface X {}",
      "type X = number;",
      "const enum X {A}",
      "import type X = require('m');",
      "import type {X} from 'm';",
      "export {type T};",
      "export type {T} from 'm';",
      "export type T=number;",
    ] {
      let code = transpile_with(
        "a.ts",
        MediaType::TypeScript,
        &format!("foo();\n/*! terms */ {decl}\nbar();\n//# sourceMappingURL=old.map"),
        TranspileOptions {
          module_kind: Some(module_kind),
          var_decl_imports,
          ..Default::default()
        },
        EmitOptions {
          inline_sources: false,
          remove_comments: false,
          source_map: SourceMapOption::None,
        },
      );
      assert_eq!(1, code.matches("/*! terms */").count(), "{code}");
      assert!(
        code.find("foo()") < code.find("terms") && code.find("terms") < code.find("bar()") && !code.contains("old.map"),
        "{code}"
      );
    }
  }
}

#[test]
fn test_erased_local_comments() {
  let emit = EmitOptions {
    inline_sources: false,
    remove_comments: false,
    source_map: SourceMapOption::None,
  };
  for (module_kind, var_decl_imports) in [
    (ModuleKind::Esm, true),
    (ModuleKind::Esm, false),
    (ModuleKind::Cjs, false),
  ] {
    let options = TranspileOptions {
      module_kind: Some(module_kind),
      var_decl_imports,
      ..Default::default()
    };
    let js = transpile_with(
      "a.ts",
      MediaType::TypeScript,
      "first();interface T { /*! adjacent */ k:number; }second();",
      options.clone(),
      emit,
    );
    assert_eq!(1, js.matches("/*! adjacent */").count(), "{js}");
    if var_decl_imports {
      let js = transpile_with(
        "a.ts",
        MediaType::TypeScript,
        "const x=1;export { /*! adjacent */ x };second();",
        options.clone(),
        emit,
      );
      assert_eq!(1, js.matches("/*! adjacent */").count(), "{js}");
    }
    for block in ["function f()", "namespace N", "if (ok)"] {
      let input = format!(
        "{block} {{first();\n/*! one */ interface T {{}}\nsecond();\n/*! two */ type U=string;\n//# sourceMappingURL=old.map\n}}\nthird();"
      );
      let js = transpile_with("a.ts", MediaType::TypeScript, &input, options.clone(), emit);
      for notice in ["/*! one */", "/*! two */"] {
        assert_eq!(js.matches(notice).count(), 1, "{js}");
      }
      assert!(
        js.find("first()") < js.find("/*! one") && js.find("/*! one") < js.find("second()"),
        "{js}"
      );
      assert!(
        js.find("second()") < js.find("/*! two") && js.find("/*! two") < js.find('}') && !js.contains("old.map"),
        "{js}"
      );
    }
  }
}

#[test]
fn test_erased_specifier_comments() {
  let emit = EmitOptions {
    inline_sources: false,
    remove_comments: false,
    source_map: SourceMapOption::None,
  };
  for keyword in ["import", "export"] {
    for var_decl_imports in [false, true] {
      let input = format!(
        "first();\n{keyword} {{ /*! a */ type A, x, /*! b */ type B, /*! y */ y, /*! c */ type C }} from 'm';\nx(y);"
      );
      let js = transpile_with(
        "a.ts",
        MediaType::TypeScript,
        &input,
        TranspileOptions {
          var_decl_imports,
          ..Default::default()
        },
        emit,
      );
      for name in ["a", "b", "c", "y"] {
        assert_eq!(js.matches(&format!("/*! {name} */")).count(), 1, "{js}");
      }
      if !var_decl_imports {
        assert!(js.contains("/*! y */ y"), "{js}");
      }
    }
  }
  let js = transpile_with(
    "a.ts",
    MediaType::TypeScript,
    "first();\nimport { /*! keep T */ type T } from 'm';",
    TranspileOptions {
      module_kind: Some(ModuleKind::Cjs),
      imports_not_used_as_values: ImportsNotUsedAsValues::Preserve,
      ..Default::default()
    },
    emit,
  );
  assert!(js.contains("require(/*! keep T */ \"m\")"), "{js}");
}

#[test]
fn test_import_comment_ranges() {
  let fields = (0..1000)
    .map(|i| format!("/*notice{i}*/x{i}"))
    .collect::<Vec<_>>()
    .join(",");
  let code = transpile_with(
    "a.ts",
    MediaType::TypeScript,
    &format!("import {{ {fields}, /*terms*/type T, /*end*/y }} from 'm';"),
    TranspileOptions {
      var_decl_imports: true,
      ..Default::default()
    },
    EmitOptions {
      inline_sources: false,
      remove_comments: false,
      source_map: SourceMapOption::None,
    },
  );
  assert_eq!(1000, code.matches("/*notice").count());
  for notice in ["/*notice0*/", "/*notice999*/", "/*terms*/", "/*end*/"] {
    assert_eq!(1, code.matches(notice).count(), "{notice}");
  }
  assert!(!code.contains("type T"));
  let source = "import { /*left*/a, /*type*/type T, /*right*/b } from 'm';";
  let params = ParseParams::new(
    ModuleSpecifier::parse("file:///a.ts").unwrap(),
    source.to_owned(),
    MediaType::TypeScript,
  );
  let parsed = parse(params, ParseMode::Program, |mut program, _| {
    let swc::ast::ModuleItem::ModuleDecl(swc::ast::ModuleDecl::Import(import)) =
      &mut program.as_mut_module().unwrap().body[0]
    else {
      panic!("expected an import")
    };
    import.specifiers.reverse();
    program
  })
  .unwrap();
  let output = parsed
    .transpile(
      &TranspileOptions {
        var_decl_imports: true,
        ..Default::default()
      },
      &EmitOptions {
        inline_sources: false,
        remove_comments: false,
        source_map: SourceMapOption::None,
      },
    )
    .unwrap()
    .text;
  for notice in ["/*left*/", "/*type*/", "/*right*/"] {
    assert_eq!(output.matches(notice).count(), 1, "{output}");
  }
  assert!(output.contains("/*right*/ b"), "{output}");
}

#[test]
fn test_jsx_runtime_binding_collisions() {
  for jsx in [
    Some(JsxRuntime::Automatic(Default::default())),
    precompile(&[], &[], None).jsx,
  ] {
    for binding in ["const _jsx = 42;", "import { _jsx } from 'm';"] {
      let code = transpile(
        "a.tsx",
        MediaType::Tsx,
        &format!("{binding} const _jsxs = 43, _Fragment = 44, _jsx1 = 45; const v = <><C/><C/></>; eval('_jsx');"),
        TranspileOptions {
          jsx: jsx.clone(),
          var_decl_imports: true,
          ..Default::default()
        },
      );
      assert!(
        code.contains("_jsx2(")
          && code.contains("_jsxs = 43")
          && code.contains("_Fragment = 44")
          && code.contains("_jsx1 = 45"),
        "{code}"
      );
      assert!(
        code.contains("const _jsx = 42;") || code.contains("const { _jsx }"),
        "{code}"
      );
      assert_javascript(&code);
    }
  }
}

#[test]
fn test_function_writes_and_computed_aliases() {
  let run = |src: &str| transpile("a.ts", MediaType::TypeScript, src, Default::default());
  for stmt in [
    "const saved=F.x=42;",
    "F.a=1,F.x=42;",
    "void(F.x=42);",
    "true ? F.x=42 : null;",
    "{ F.x=42; }",
    "if(true) F.x=42;",
    "for(let i=0;i<1;i++) F.x=42;",
  ] {
    let js = run(&format!(
      "function F(){{}} {stmt} namespace F{{export interface x{{}}}} import V=F.x;export=V+1;"
    ));
    assert_eq!(1, js.matches("const V = F.x;").count(), "{js}");
    assert_eq!(1, js.matches("F.x = 42").count(), "{js}");
  }
  for path in ["N", "N.More"] {
    let js = run(&format!(
      "namespace {path}{{ export function F(){{}} }} {path}.F.x=42; namespace {path}{{export namespace F{{export interface x{{}}}}}} import V={path}.F.x;export=V+1;"
    ));
    assert!(js.contains(&format!("const V = {path}.F.x;")), "{js}");
  }
  for stmt in [
    "{function F(){} F.x=42;}",
    "function unused(){F.x=42;}",
    "class X{f(){F.x=42;}}",
  ] {
    let js = run(&format!(
      "function F(){{}} {stmt} namespace F{{export interface x{{}}}} import V=F.x;export=V;"
    ));
    assert!(!js.contains("module.exports"), "{js}");
  }
  for (decl, expr) in [
    ("const k='x' satisfies string;", "k"),
    ("const k='x'!;", "k"),
    ("enum K{key='x'}", "K.key"),
    ("namespace K{export const key='x'}", "K.key"),
    ("const K={key:'x'} as const;", "K.key"),
    ("class K{static readonly key='x'}", "K.key"),
  ] {
    for value in ["x", "foo"] {
      let decl = decl.replace("'x'", &format!("'{value}'"));
      for owner in [
        format!("function F(){{}}F[{expr}]=42;"),
        format!("class F{{ static [{expr}]=42 }}"),
      ] {
        let js = run(&format!(
          "{decl} {owner} namespace F{{export interface x{{}}}}import V=F.x;export=V;"
        ));
        assert_eq!(value == "x", js.contains("module.exports = V;"), "{js}");
      }
    }
  }
  let js = run(
    "class A{ static [globalThis.Symbol.iterator](){} }namespace A{export interface name{}}import V=A.name;export=V;",
  );
  assert!(!js.contains("module.exports"), "{js}");
}

#[test]
fn test_inherited_namespace_descriptors() {
  let run = |src: &str| transpile("a.ts", MediaType::TypeScript, src, Default::default());
  for base in [
    "namespace N{export class P{#}} import B=N.P;class A extends B{}",
    "namespace N{export class P{#}}class A extends N['P']{}",
    "class P{#}class A extends (P as typeof P){}",
    "class P{#}class A extends P!{}",
    "class P{#}class A extends (P satisfies typeof P){}",
    "const P=class{#};class A extends P{}",
    "class P<T>{#} const B=P<number>;class A extends B{}",
  ] {
    let js = run(&format!(
      "{} namespace A{{export interface name{{}}}}import V=A.name;export=V;",
      base.replace('#', "")
    ));
    assert!(!js.contains("module.exports"), "{js}");
    for accessor in ["static get x(){return 1;}", "static set x(v:number){}"] {
      let js = run(&format!(
        "{} namespace A{{export const x=42;}}export=A;",
        base.replace('#', accessor)
      ));
      assert!(js.contains("_exports.x = 42;"), "{js}");
    }
  }
  let prefix = "class P{static set x(v:number){}}class B extends P{}class A extends B{}";
  for body in [
    "namespace Z{export const x=42;}namespace A{export import x=Z.x;}",
    "namespace A{export const x=42;}namespace B{export const x=7;}",
    "namespace B{export const x=7;}namespace A{export const x=42;}",
    "declare namespace B{const x:number;}namespace A{export const x=42;}",
  ] {
    let js = run(&format!("{prefix}{body} export=A;"));
    assert!(js.contains("_exports.x = "), "{js}");
  }
  let js = run(&format!(
    "{prefix}namespace Z{{export interface x{{}}}}namespace A{{export import x=Z.x;}}export=A;"
  ));
  assert!(!js.contains("defineProperty") && !js.contains("A.x ="), "{js}");
  for receiver in ["class F{}", "function F(){}"] {
    let js = run(&format!(
      "{receiver} namespace F{{export const caller=42;}}export=F.caller;"
    ));
    assert!(js.contains("_exports.caller = 42;"), "{js}");
  }
}

#[test]
fn test_namespace_merged_aliases_and_empty_statements() {
  for scope_analysis in [false, true] {
    let run = |code: &str| {
      let params = ParseParams {
        scope_analysis,
        ..ParseParams::new(
          ModuleSpecifier::parse("file:///a.ts").unwrap(),
          code.to_owned(),
          MediaType::TypeScript,
        )
      };
      parse(params, ParseMode::Program, |program, _| program)
        .unwrap()
        .transpile(
          &Default::default(),
          &EmitOptions {
            inline_sources: false,
            remove_comments: true,
            source_map: SourceMapOption::None,
          },
        )
        .unwrap()
        .text
    };
    for local in ["type A = string;", "interface A {}", "namespace A {export const y=7;}"] {
      let js = run(&format!(
        "namespace A {{export const y=42;}} namespace B {{{local} export import Y=A.y;}} import T=B.Y; export=()=>T;"
      ));
      assert!(js.contains("const T = B.Y;") && js.contains("B.Y = A.y;"), "{js}");
      if local.starts_with("namespace") {
        assert!(js.contains("A.y = 7;"));
      }
    }
    for declaration in [
      "class A {static y=42;} namespace A {export namespace y {export type T=number}}",
      "class A {static y=42;} namespace A.y {export type T=number}",
      "const A = () => 0; A.y=42; namespace A {export interface y{}}",
      "const A = function(){}; A.y=42; namespace A {export interface y{}}",
      "function A(){} A.x=(A.y=42); namespace A {export interface y{}}",
      "function A(){} function B(){} B.x=A.y=42; namespace A {export interface y{}}",
      "function A(){} A[`y`]=42; namespace A {export interface y{}}",
      r"const k=`\x79`; class A {static [k]=42} namespace A {export interface y{}}",
      "const k='y'; class A {static [k]=42} namespace A {export interface y{}}",
      "function A(){} A.y=42; namespace A {export interface y{}}",
      "function A(){} A['y']=42; namespace A {export interface y{}}",
    ] {
      for suffix in ["export=V;", "export const result=V;"] {
        let js = run(&format!("{declaration} import V=A.y; {suffix}"));
        assert!(js.contains("const V = A.y;") && js.contains(" = V;"), "{js}");
      }
      let js = run(&format!("{declaration} namespace B {{export import V=A.y;}} export=B;"));
      assert!(js.contains("B.V = A.y;"), "{js}");
    }
    for declaration in [
      "class P{} class A extends P {}",
      "class P{static y=42} class A extends P {}",
      "class A extends external() {}",
      "const A=()=>0; function f(A:any){ A.y=42; }",
      "const A=function(){};",
      "function A(){} function f(){A.y=42;}",
      "const k='other'; class A {static [k]=42;}",
      "function A(){} function f(A:any){A.y=42;}",
    ] {
      let js = run(&format!(
        "{declaration} namespace A {{export interface y{{}}}} import V=A.y; export=V;"
      ));
      assert!(!js.contains("module.exports") && !js.contains("const V"), "{js}");
    }
    for declaration in [
      "class A {static [1]=42}",
      "class A {static [-1]=42}",
      "class A {static [+1]=42}",
      "class A {static [-1n]=42}",
      "class A {static [Symbol.iterator](){}}",
      "class A {static [Symbol.for('name')]=42}",
      "const k=Symbol(); class A {static [k]=42}",
      "class A {static [`other`]=42}",
      "namespace N {export class P{}} class A extends N.P {}",
      "class P{} const Base=P; const Parent=Base; class A extends Parent {}",
    ] {
      let js = run(&format!(
        "{declaration} namespace A {{export interface name{{}}}} import V=A.name; export=V;"
      ));
      assert!(!js.contains("module.exports") && !js.contains("const V"), "{js}");
    }
    for (declaration, expected) in [
      (
        "import m = require('m'); class A {static [m.k]() {}}",
        "const _object = A, _own = Object.getOwnPropertyDescriptor(_object, \"y\"), V = _own ? _object.y : void 0;\nif (_own) module.exports = V;",
      ),
      (
        "class P{static y=0;} class A extends P {static y=42}",
        "const V = A.y;\nmodule.exports = V;",
      ),
    ] {
      let js = run(&format!(
        "{declaration} namespace A {{export interface y{{}}}} import V=A.y; export=V;"
      ));
      assert!(js.contains(expected), "{js}");
    }
    let js = run("class P {static y=42} class A extends P {} namespace A {export interface y{}} export=A.y;");
    assert!(js.contains("module.exports = A.y;"), "{js}");
    let js =
      run("class A {static x=42} namespace A.x {export interface T{}} import V=A.x; import T=A.x.T; export=V+1;");
    assert!(js.contains("const V = A.x;") && !js.contains("const T"), "{js}");
    for local in ["", "function F(){}"] {
      let js = run(&format!(
        "namespace N {{export function F(){{}}}} namespace N {{{local} F.y=42; export namespace F {{export interface y{{}}}}}} import V=N.F.y; export=V;"
      ));
      assert_eq!(local.is_empty(), js.contains("const V = N.F.y;"), "{js}");
    }
    let js = run("class A {} namespace A {export interface prototype{}} import V=A.prototype; export=V===A.prototype;");
    assert!(js.contains("const V = A.prototype;"), "{js}");
    let js =
      run("class A {static y={};} namespace A {export namespace y {export const k=42;}} import V=A.y; export=V.k;");
    assert!(js.contains(".k = 42;") && js.contains("const V = A.y;"), "{js}");
    let js = run(
      "class A {static x=42;} namespace A {export namespace x {export type T=number}} namespace B {export import V=A.x.T; export import W=A.x;} export=B;",
    );
    assert!(!js.contains("B.V") && js.contains("B.W = A.x;"), "{js}");
    let js = run(
      "class A {static x=42;} namespace A {export namespace x {export type T=number}} namespace B {export import V=A.x.T;} export=B;",
    );
    assert!(!js.contains("B.V") && js.contains("B || (B = {})"), "{js}");
    for member in [
      "static y=42;",
      "static y(){return 42;}",
      "static get y(){return 42;}",
      "static ['y']=42;",
    ] {
      let class = format!("class A {{{member}}}");
      let ns = "namespace A {export interface y {}}";
      for merged in [format!("{class} {ns}"), format!("{ns} {class}")] {
        let js = run(&format!("{merged} import V=A.y; export=V;"));
        assert!(
          js.contains("const V = A.y;") && js.contains("module.exports = V;"),
          "{js}"
        );
      }
    }
    assert!(
      !run("class A {static x=42;} namespace A {export interface y {}} import V=A.y; export=V;")
        .contains("module.exports")
    );
    let js = run("class A {static y=42;} namespace A {export interface y{}} import V=A.y; export const marker=V;");
    assert!(
      js.contains("const V = A.y;") && js.contains("export const marker = V;"),
      "{js}"
    );
    let js = run(
      "namespace N {export class A {static y=42;} export namespace A {export interface y{}} export import V=A.y;} import T=N.V; export=T;",
    );
    assert!(js.contains("N.V = A.y;") && js.contains("const T = N.V;"), "{js}");
    let js = run("class A {static ['x']=42;} namespace A {export interface y{}} import V=A.y; export=V;");
    assert!(!js.contains("module.exports"), "{js}");
    for body in [";", "export interface T {};"] {
      for export in ["N", "()=>N"] {
        let js = run(&format!("namespace N {{{body}}} export={export};"));
        assert!(js.contains("N || (N = {})") && js.contains("module.exports"), "{js}");
      }
    }
    assert!(run("namespace N {export interface T {}} export=N;").is_empty());
  }
}

#[test]
fn test_namespace_property_semantics() {
  let run = |code: &str| transpile("a.ts", MediaType::TypeScript, code, Default::default());
  let js =
    run(r#"namespace N {"use strict"; set(); export var __proto__: any; function set(){__proto__={k:42};}} export=N;"#);
  assert!(
    js.find("use strict") < js.find("const _exports = {}")
      && js.find("Object.getOwnPropertyDescriptor") < js.find("set();")
      && js.contains("_exports.__proto__ = {"),
    "{js}"
  );
  assert_eq!(2, js.matches("defineProperty").count());
  for receiver in ["function N(){}", "class N {}"] {
    let js = run(&format!(
      "'use strict'; {receiver} namespace N {{export class name {{}} export const length=3, other=4;}} export=N;"
    ));
    assert!(
      js.contains("_exports.name = name;") && js.contains("_exports.length = 3, N.other = 4;"),
      "{js}"
    );
  }
  let js = run(
    "function N(a,b){} namespace N {'use strict'; set(); export var length:number,name=42;function set(){length=41;}} namespace N {export var name:number;} export=N;",
  );
  assert!(
    js.contains("names = [\n    \"name\",\n    \"length\"\n  ];")
      // Only the values that the function has at first are replaced.
      && js.contains("own && (name !== \"name\" || Object.setPrototypeOf(own, null).value !== \"N\" ||")
      && js.contains("(name !== \"length\" || Object.setPrototypeOf(own, null).value !== 2 || own.writable || own.enumerable)")
      && js.contains("_exports.name = 42;")
      && js.contains("_exports.length = 41;"),
    "{js}"
  );
  // The second block assigns nothing.
  assert_eq!(1, js.matches("const _exports = {}").count(), "{js}");
  for block in [
    "namespace N.F {export const length=3,name='x';}",
    "namespace N {export namespace F {export const length=3,name='x';}}",
  ] {
    let js = run(&format!("namespace N {{export function F(){{}}}} {block} export=N.F;"));
    assert!(
      js.contains("get: ()=>F[name]") && js.contains("_exports.length = 3, _exports.name = 'x';"),
      "{js}"
    );
  }
  for accessor in ["static get x(){return 1;}", "static set x(v:number){calls++;}"] {
    for own in ["", "static x=0;"] {
      let js = run(&format!(
        "class P{{{accessor}}} class A extends P{{{own}}} namespace A {{export const x=42, y=1;}} export=A;"
      ));
      // A base class can also get an accessor while it is initialized.
      assert!(js.contains("_exports.x = 42, _exports.y = 1;"), "{js}");
    }
  }
  for value in ["42", "{ k:42 }"] {
    let js = run(&format!(
      "namespace N {{ export const __proto__={value}; export const copy={{__proto__}}; export const explicit={{__proto__:null}}; }} export=N;"
    ));
    assert!(
      js.contains(r#"["__proto__"]: N.__proto__"#) && js.contains("__proto__: null"),
      "{js}"
    );
  }
  for binding in ["const Object = 3;", "function Object() {}"] {
    let js = run(&format!(
      "namespace N.A {{export const y=1;}} function read() {{{binding} return eval('Object');}} export=read;"
    ));
    assert!(
      js.contains(binding) && js.contains("globalThis.Object.defineProperty") && !js.contains("Object1"),
      "{js}"
    );
  }
  for child in ["name", "length", "f"] {
    let js = run(&format!(
      "function N(a) {{}} namespace N {{export function f(){{}} export namespace {child} {{export const x=42;}} }} export=N;"
    ));
    assert!(
      js.contains("Object(value) === value") && js.contains(&format!("|| (_exports.{child} = {{}})")),
      "{js}"
    );
  }
  for (init, expected) in [
    ("class { static seen=this.name; }", "_exports.__proto__ = class {"),
    ("()=>1", "_exports.__proto__ = ()=>1;"),
    ("class Named {}", "_exports.__proto__ = class Named {"),
  ] {
    let js = run(&format!("namespace N {{export const __proto__={init};}} export=N;"));
    assert!(js.contains(expected), "{js}");
  }
}

#[test]
fn test_precompile_helper_collisions() {
  let declarations = (1..=1000).map(|n| format!("_jsx{n}=0")).collect::<Vec<_>>().join(",");
  let code = format!(
    "const _jsx=42,{declarations}; export default <C>{}</C>;",
    "<X/>".repeat(1000)
  );
  let output = transpile("a.tsx", MediaType::Tsx, &code, precompile(&[], &[], None));
  assert!(output.contains("jsx as _jsx1001") && output.contains("const _jsx = 42"));
  assert_eq!(1001, output.matches("_jsx1001(").count());
}

#[test]
fn test_variable_import_alias_liveness() {
  let run = |source: &str| {
    transpile(
      "a.ts",
      MediaType::TypeScript,
      source,
      TranspileOptions {
        var_decl_imports: true,
        ..Default::default()
      },
    )
  };
  for root in ["namespace A {export const y=2;}", "import * as A from 'm';"] {
    for export in [
      "export const marker=1;",
      "export type T=string;",
      "export default eval('x');",
    ] {
      let js = run(&format!("{root} import B=A; import x=B.y; {export}"));
      let kind = if export.contains("eval") { "var" } else { "const" };
      assert!(
        js.contains(&format!("{kind} B = A;")) && js.contains(&format!("{kind} x = B.y;")),
        "{js}"
      );
    }
  }
  let js = run(
    "import * as API from './self'; export class C extends Base {} export namespace C {export type T=API.T;} namespace A {export const y=2;} import x=A.y;",
  );
  assert!(js.contains("const x = A.y;") && !js.contains("./self"), "{js}");
  let js = run("import * as A from 'm'; import x=A.y; type T=typeof x; export const marker=1;");
  assert_eq!("const marker = 1;\n", js);
}

#[test]
fn test_decorator_intrinsic_scopes() {
  let run = |src: &str, decorators| {
    transpile(
      "a.ts",
      MediaType::TypeScript,
      src,
      TranspileOptions {
        decorators,
        ..Default::default()
      },
    )
  };
  let legacy = DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true };
  for unrelated in [
    "function unused(Reflect, globalThis){}",
    "interface Reflect{} type globalThis=unknown;",
  ] {
    let js = run(
      &format!("{unrelated} function d(){{}} class C {{ @d f(x:string){{}} }} export=1;"),
      legacy.clone(),
    );
    assert!(
      js.contains("Reflect.metadata(") && js.contains("Reflect.decorate(") && !js.contains("Reflect1"),
      "{js}"
    );
  }
  let js = run(
    "function d(){} class String{} class C { @d f(a:string,b:String,c:object,d:number,e:boolean,f:number[]){} } const Object=42,Number=1,Boolean=1,Array=1,Function=1; export=Object;",
    legacy,
  );
  for name in ["Object", "Function", "Number", "String", "Boolean", "Array"] {
    assert!(js.contains(&format!("globalThis.{name}")), "{js}");
  }
  // The class of the program is a type of its own.
  assert!(js.contains("globalThis.String,\n    String,\n"), "{js}");
  for name in ["Map", "Object", "Symbol", "TypeError"] {
    let js = run(
      &format!("function f({name},globalThis){{return eval('{name}');}}function dec(){{}} @dec class A {{}}"),
      DecoratorsTranspileOption::Ecma,
    );
    assert!(js.contains(&format!("function f({name}, globalThis)")), "{js}");
    let js = run(
      &format!("const {name}=42,globalThis=7;function dec(){{}} @dec class A {{}}"),
      DecoratorsTranspileOption::Ecma,
    );
    match name {
      // Nothing uses it.
      "Map" => assert!(js.contains("const Map = 42"), "{js}"),
      "Object" => assert!(
        js.contains("const Object = 42") && js.contains("({}).constructor.defineProperty("),
        "{js}"
      ),
      _ => assert!(
        js.starts_with("error: Decorator transform cannot access") && js.contains(name),
        "{js}"
      ),
    }
  }
}

#[test]
fn test_decorator_binding_collision() {
  for decorators in [
    DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true },
    DecoratorsTranspileOption::Ecma,
  ] {
    for global in ["", ", globalThis=3"] {
      let js = transpile(
        "a.ts",
        MediaType::TypeScript,
        &format!(
          "const Object=42,Reflect=43{global}; const _class=44,_class1=45,_applyDecorators=46;function dec(){{}} @dec class A {{@dec f(){{}}}}"
        ),
        TranspileOptions {
          decorators: decorators.clone(),
          var_decl_imports: true,
          ..Default::default()
        },
      );
      assert!(
        js.contains("const Object = 42, Reflect = 43")
          && js.contains("const _class = 44, _class1 = 45, _applyDecorators = 46;"),
        "{js}"
      );
      if decorators == DecoratorsTranspileOption::Ecma {
        assert!(
          js.contains("return _class3;") && js.contains("_class3 = _applyDecorators1(this"),
          "{js}"
        );
      }
      assert_javascript(&js);
    }
  }
  let js = transpile(
    "a.ts",
    MediaType::TypeScript,
    "const _ts_decorate=12, _ts_decorate1=13; function dec(){} @dec class A {}",
    TranspileOptions {
      decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true },
      var_decl_imports: true,
      ..Default::default()
    },
  );
  assert!(
    js.contains("const _ts_decorate = 12")
      && js.contains("function _ts_decorate2(")
      && js.contains(" = _ts_decorate2("),
    "{js}"
  );
}

#[test]
fn test_jsx_attribute_evaluation() {
  for jsx in [
    Some(JsxRuntime::default()),
    Some(JsxRuntime::Automatic(Default::default())),
    precompile(&[], &[], None).jsx,
  ] {
    let run = |code| {
      transpile(
        "a.jsx",
        MediaType::Jsx,
        code,
        TranspileOptions {
          jsx: jsx.clone(),
          ..Default::default()
        },
      )
    };
    let js = run(
      "const obj={__proto__:null}; const x=<X {...{get n(){return ++i}}} n={2} __proto__={3} __proto__={{n:42}}/>;",
    );
    assert!(
      js.contains("...{") && js.contains("__proto__: null") && js.matches(r#"["__proto__"]:"#).count() == 2,
      "{js}"
    );
    assert_javascript(&js);
    if !matches!(jsx, Some(JsxRuntime::Classic(_))) {
      let js = run("const x=<X key={f(1)} key={f(2)} b={f(3)}/>;");
      assert!(js.contains("(f(1), f(2))") && js.find("f(3)") < js.find("f(1)"), "{js}");
      for input in ["<X {...s} key/>", "<X key {...s}/>"] {
        let js = run(input);
        assert_eq!(1, js.matches("should not be empty").count(), "{js}");
      }
      assert!(run("<X {...s} key={true}/>").contains("key: true"));
    }
  }
}

#[test]
fn test_jsx_automatic_runtime_names() {
  for module_kind in [ModuleKind::Esm, ModuleKind::Cjs] {
    let js = transpile(
      "a.jsx",
      MediaType::Jsx,
      "const _jsx = 42, _jsx1=1, _jsxs=2, _Fragment=3; const x=<><a/><a/></>;",
      TranspileOptions {
        jsx: Some(JsxRuntime::Automatic(Default::default())),
        module_kind: Some(module_kind),
        ..Default::default()
      },
    );
    assert!(
      js.contains("const _jsx = 42") && js.contains("_jsxs1(_Fragment1,") && js.contains("_jsx2("),
      "{js}"
    );
  }
}

#[test]
fn test_variable_import_public_export_names() {
  for alias in ["b", "'b'"] {
    for (import, expected) in [
      ("import {b} from 'm';", "await import("),
      ("namespace A {export const x=42;} import b=A.x;", "const b = A.x;"),
    ] {
      let js = transpile(
        "a.ts",
        MediaType::TypeScript,
        &format!("{import} const x=1; export {{x as {alias}}};"),
        TranspileOptions {
          var_decl_imports: true,
          ..Default::default()
        },
      );
      assert!(js.contains(expected), "{js}");
    }
  }
}

#[test]
fn test_classic_factory_scope_and_spreads() {
  let options = TranspileOptions {
    jsx: Some(JsxRuntime::default()),
    ..Default::default()
  };
  for var_decl_imports in [false, true] {
    let js = transpile(
      "a.tsx",
      MediaType::Tsx,
      "/** @jsx h\n * @jsxFrag F */ import { h,F } from 'm';type T=typeof h|typeof F;function f(h,F){return <><p/></>;}export const y=f(x=>x,42);",
      TranspileOptions {
        var_decl_imports,
        ..options.clone()
      },
    );
    assert!(
      js.contains("function f(h, F)") && js.contains("h(F, null, h(") && !js.contains("import"),
      "{js}"
    );
  }
  for spread in ["p", "read()"] {
    let js = transpile(
      "a.tsx",
      MediaType::Tsx,
      &format!("function f(React){{return <p {{...{spread}}}>{{i}}</p>;}}"),
      options.clone(),
    );
    assert!(
      js.contains("function f(React)") && js.contains(&format!("...{spread}")) && js.contains("}, i);"),
      "{js}"
    );
  }
}

#[test]
fn test_comments_on_erased_syntax_and_surviving_nodes() {
  for var_decl_imports in [false, true] {
    for (input, letters) in [
      (
        "import {type T,a /*! A */ as /*! B */ b} from 'm'; use(b); export {a /*! C */ as /*! D */ c} from 'm';",
        "ABCD",
      ),
      ("import 'm' with { /*! A */ type:'json' };", "A"),
      ("import 'm' with { /*! A */ type:'json' }", "A"),
      ("import 'm' with { /*! A */ };", "A"),
      (
        "function f</*! A */ T>(x:T){return x;} const v=f</*! B */ Array</*! C */ number>>([]); const g=f</*! D */ string>;",
        "ABCD",
      ),
      (
        "class X extends base()</*! A */ string> implements /*! B */ I, /*! C */ J {}",
        "ABC",
      ),
      (
        "const a=1 as /*! A */ const; const b=</*! B */ number>x; function f(/*! C */ this:any, /*! D */ x:number){}",
        "ABCD",
      ),
      (
        "class X { x:number; /*! A */ y:number; /*! B */ } switch(a){case 1: /*! C */ break;}",
        "ABC",
      ),
    ] {
      let js = transpile_with(
        "a.ts",
        MediaType::TypeScript,
        input,
        TranspileOptions {
          var_decl_imports,
          ..Default::default()
        },
        EmitOptions {
          inline_sources: false,
          remove_comments: false,
          source_map: SourceMapOption::None,
        },
      );
      let mut previous = None;
      for letter in letters.chars() {
        let notice = format!("/*! {letter} */");
        assert_eq!(1, js.matches(&notice).count(), "{input}\n{js}");
        assert!(js.find(&notice) > previous, "{input}\n{js}");
        previous = js.find(&notice);
      }
      if input.contains("base()") {
        assert_eq!(1, js.matches("base()").count(), "{js}");
      }
      assert_javascript(&js);
    }
  }
}

#[test]
fn test_erased_member_and_annotation_comments() {
  let cases = [
    ("class C {y=1; /*! a */declare x:string;}", "a"),
    ("namespace N {export const x: /*! a */string=foo();}", "a"),
    ("class C {\n/*! a */constructor(x:string); constructor(x:any){} }", "a"),
    (
      "switch (s){case 1: /*! a */type T=string;\n/*! b */interface A{} run();\n/*! c */ type C=string; case 2: /*! d */type Y=any;default:\n/*! e */type Z=any;}",
      "abcde",
    ),
    (
      "class C { /*! a */declare x: string;\n/*! b */ declare z:string; y=42;\n/*! c */declare foo:string; }",
      "abc",
    ),
    (
      "abstract class C {\n/*! a */ abstract a():void;\n/*! b */ foo(x:number):number; foo(x:any){return x;} }",
      "ab",
    ),
    (
      "function f(){\n/*! a */ function g(x:number):number; function g(x:any){return x;} return g(42);}",
      "a",
    ),
    (
      "function f() { /*! a */ interface A {} return 42; } const a: /*! b */ string = 'hello'; const b = x as /*! c */ string;",
      "abc",
    ),
    ("function f() { /*! a */ return 42; }\n/*! b */ const c = 1;", "ab"),
  ];
  for (input, letters) in cases {
    let js = transpile_with(
      "a.ts",
      MediaType::TypeScript,
      input,
      Default::default(),
      EmitOptions {
        inline_sources: false,
        remove_comments: false,
        source_map: SourceMapOption::None,
      },
    );
    let mut previous = None;
    for letter in letters.chars() {
      let notice = format!("/*! {letter} */");
      assert_eq!(1, js.matches(&notice).count(), "{js}");
      assert!(js.find(&notice) > previous, "{js}");
      previous = js.find(&notice);
    }
  }
}

#[test]
fn test_import_punctuation_comments() {
  for var_decl_imports in [false, true] {
    for specifiers in ["a", "a, type T", ""] {
      for suffix in [
        "\n/*! end */;",
        " /*! end */;",
        " with {type:'json'}\n/*! end */;",
        " /*! end */\n",
      ] {
        let input = format!("import {{ /*! terms */ {specifiers} }} from 'm'{suffix}\nlog(a);");
        let js = transpile_with(
          "a.ts",
          MediaType::TypeScript,
          &input,
          TranspileOptions {
            var_decl_imports,
            ..Default::default()
          },
          EmitOptions {
            inline_sources: false,
            remove_comments: false,
            source_map: SourceMapOption::None,
          },
        );
        for notice in ["/*! terms */", "/*! end */"] {
          assert_eq!(1, js.matches(notice).count(), "{input}\n{js}");
        }
      }
    }
  }
}

#[test]
fn test_jsx_delimiter_comments() {
  for jsx in [
    Some(JsxRuntime::default()),
    Some(JsxRuntime::Automatic(Default::default())),
    precompile(&[], &[], None).jsx,
  ] {
    for input in [
      "<C a={/*! A */ x}>{/*! B */}</C>",
      "<C\n/*! A */ a={x} /*! B */ />",
      "<C a=/*! A */ {x} /*! B */ />",
      "<C>{/*! A */x}{/*! B */}</C>",
      "<C a='x' /*! A */>{/*! B */}</C>",
      "<C {...p} /*! A */>{/*! B */}</C>",
      "<C key={x} /*! A */>{/*! B */}</C>",
      "<p /*! A */ title='x' /*! B */ />",
      "<><p /*! A */ title='x' /*! B */ /></>",
      "<>{/*! A */}{/*! B */}</>",
    ] {
      let js = transpile_with(
        "a.tsx",
        MediaType::Tsx,
        &format!("export default {input};"),
        TranspileOptions {
          jsx: jsx.clone(),
          ..Default::default()
        },
        EmitOptions {
          inline_sources: false,
          remove_comments: false,
          source_map: SourceMapOption::None,
        },
      );
      assert_eq!(1, js.matches("/*! A */").count(), "{js}");
      assert_eq!(1, js.matches("/*! B */").count(), "{js}");
      assert!(js.find("/*! A */") < js.find("/*! B */"), "{js}");
      if matches!(&jsx, Some(JsxRuntime::Precompile(_))) && input.starts_with("<>{") {
        assert!(!js.contains("import") && js.contains("null"), "{js}");
      }
      assert_javascript(&js);
    }
  }
}

#[test]
fn test_jsx_attribute_comments() {
  for jsx in [
    Some(JsxRuntime::default()),
    Some(JsxRuntime::Automatic(Default::default())),
    precompile(&[], &[], None).jsx,
  ] {
    let js = transpile_with(
      "a.tsx",
      MediaType::Tsx,
      "const a=<C first='a'\n/*! prop */second='b' />;const b=<C\n/*! one */key={1}\n/*! two */key={2}/>;const c=<C\n/*! single */key='x'/>;const d=<C {...p}\n/*! last */key={3}/>;const e=<C {...p} /*! spread */ key={4}/>;",
      TranspileOptions {
        jsx,
        ..Default::default()
      },
      EmitOptions {
        inline_sources: false,
        remove_comments: false,
        source_map: SourceMapOption::None,
      },
    );
    let mut previous = None;
    for key in ["prop", "one", "two", "single", "last", "spread"] {
      let notice = format!("/*! {key} */");
      assert_eq!(1, js.matches(&notice).count(), "{js}");
      assert!(js.find(&notice) > previous, "{js}");
      previous = js.find(&notice);
    }
  }
}

#[test]
fn test_variable_imports_with_phases_and_attributes() {
  let run = |code: &str, var_decl_imports| {
    let options = TranspileOptions {
      var_decl_imports,
      ..Default::default()
    };
    transpile("a.mjs", MediaType::Mjs, code, options)
  };
  let code = "import source s from 'm' with { type: 'x' };\ns;";
  assert!(run(code, false).contains("import source s from"));
  let js = run(code, true);
  assert!(js.contains("import.source() takes one argument"), "{js}");
  for (code, expected) in [
    ("import source s from 'm'; s;", "await import.source(\"m\")"),
    (
      "import defer * as s from 'm' with { type: 'x' }; s;",
      "await import.defer(\"m\", {",
    ),
    ("import s from 'm' with { type: 'x' }; s;", "import(\"m\", {"),
  ] {
    let js = run(code, true);
    assert!(js.contains(expected), "{js}");
  }
}

#[test]
fn test_variable_imports_of_types_with_local_values() {
  // Only a type can share its name with a value of the file.
  for (code, expected) in [
    ("export default function P(): P {return null!}", "function P()"),
    ("function P(): P {return null!} P();", "function P()"),
    ("const P = 1; let a: P; f(P);", "const P = 1;"),
    ("class P {} f(P);", "class P {"),
    ("enum P {a} f(P);", "var P ="),
    ("export namespace P {export const x = 1} f(P);", "var P;"),
    ("const {a: [P]} = f(P);", "[P]"),
    // A `var` in a block belongs to the module.
    ("if (true) {var P: P = 1} f(P);", "var P = 1;"),
    ("for (var P: P = 1;;) f(P);", "var P = 1;"),
    ("try {} catch {var P: P = 1} f(P);", "var P = 1;"),
    ("l: switch (1) {case 1: var [P]: P[] = [1]} f(P);", "var [P] = "),
    ("using P: P = r; f(P);", "using P = r;"),
    ("await using P: P = r; f(P);", "await using P = r;"),
    // The value exists elsewhere.
    ("declare const P: P; f(P);", "f(P);"),
    ("declare function P(x: P): P; f(P);", "f(P);"),
    ("declare namespace P {const a: P} f(P);", "f(P);"),
    ("export declare let P: P; f(P);", "f(P);"),
  ] {
    for import in ["{P}", "P", "* as P"] {
      for var_decl_imports in [false, true] {
        let options = TranspileOptions {
          var_decl_imports,
          ..Default::default()
        };
        let js = transpile(
          "a.ts",
          MediaType::TypeScript,
          &format!("import {import} from './p'; {code}"),
          options,
        );
        assert!(js.contains(expected) && !js.contains("./p"), "{js}");
      }
    }
  }
  // Variables of other scopes do not matter.
  for code in [
    "{let P = 1} f(P);",
    "(() => {var P = 1})(); f(P);",
    "class C {static {var P = 1}} f(P);",
    "namespace N {export declare const P: number} f(P);",
  ] {
    let js = transpile(
      "a.ts",
      MediaType::TypeScript,
      &format!("import {{P}} from './p'; {code}"),
      Default::default(),
    );
    assert!(js.contains("import { P } from './p';"), "{js}");
  }
  let options = TranspileOptions {
    imports_not_used_as_values: ImportsNotUsedAsValues::Preserve,
    ..Default::default()
  };
  let js = transpile(
    "a.ts",
    MediaType::TypeScript,
    "import {P} from './p'; {var P: P = 1}",
    options,
  );
  assert!(js.starts_with("import './p';"), "{js}");
}

#[test]
fn test_variable_import_infer_scope() {
  for (conditional, keep) in [
    ("T extends infer X ? X : never", true),
    ("T extends infer U ? U : never", true),
    ("T extends {x:infer X} ? X : never", true),
    ("T extends infer X ? X : X", false),
    ("T extends infer X ? typeof X : never", false),
    ("T extends infer X ? { [X]: 1 } : never", false),
    ("T extends infer Y extends X ? Y : never", false),
    ("T extends X ? T : never", false),
  ] {
    let js = transpile(
      "a.ts",
      MediaType::TypeScript,
      &format!("import {{X}} from 'm'; type Foo<T>={conditional};"),
      TranspileOptions {
        var_decl_imports: true,
        ..Default::default()
      },
    );
    assert_eq!(keep, js.contains("await import("), "{conditional}\n{js}");
  }
}

#[test]
fn test_alias_with_constant_keys() {
  // Each declaration writes F[key], where # is the name of the property.
  for (setup, key) in [
    (
      "const K = {key: 'x'} as const; { const K = {key: '#'} as const; WRITE }",
      "K.key",
    ),
    ("const k = 'x'; { const k = '#'; WRITE }", "k"),
    ("enum K {key = 'x'} { enum K {key = '#'} WRITE }", "K.key"),
    (
      "class K {static readonly key = 'x'} { class K {static readonly key = '#'} WRITE }",
      "K.key",
    ),
    ("if (true) { const k = '#'; WRITE }", "k"),
    ("for (const k of ['#'] as const) WRITE", "k"),
    ("for (const [k] of [['#']] as const) WRITE", "k"),
    ("const K = {key: '#'} as const; const {key: k} = K; WRITE", "k"),
    ("const K = {key: '#'} as const; const {key} = K; WRITE", "key"),
    ("const [k] = ['#'] as const; WRITE", "k"),
    ("const {a, ...r} = {a: 'x', key: '#'} as const; WRITE", "r.key"),
    ("const [a, ...[k]] = ['x', '#'] as const; WRITE", "k"),
    ("let k: '#' = '#'; WRITE", "k"),
    ("let k: '#'; k = '#'; WRITE", "k"),
    ("let k = '#' as const; WRITE", "k"),
    ("enum K {a = '#', b = a} WRITE", "K.b"),
    ("const a = 'x'; enum K {a = '#', b = a} WRITE", "K.b"),
    ("enum K {a = '#'} enum K {b = `${a}`} WRITE", "K.b"),
    ("enum K {b = '' + '#'} WRITE", "K.b"),
    ("const a = '#'; const k = `${a}` as const; WRITE", "k"),
    ("const K = {key: '#' as const}; WRITE", "K.key"),
    ("const K: {readonly key: '#'} = {key: '#'}; WRITE", "K.key"),
    ("const K: {key: '#'} = {key: '#'}; WRITE", "K.key"),
    ("const K = {key: '#'} as const satisfies object; WRITE", "K.key"),
    ("const K = ({key: '#'} as const)!; WRITE", "K.key"),
    ("const K = Object.freeze({key: '#'}); WRITE", "K.key"),
    ("const K = {get key(): '#' { return '#'; }}; WRITE", "K.key"),
    ("const key = '#'; const K = {key} as const; WRITE", "K.key"),
    ("const K = {['key']: '#'} as const; WRITE", "K.key"),
    ("const n = 'key'; const K = {[n]: '#'} as const; WRITE", "K.key"),
    ("const K = {key: 'x', a: {key: '#'}} as const; WRITE", "K.a.key"),
    ("const K = {...unknown, key: '#'} as const; WRITE", "K.key"),
    (
      "const L = {key: '#'} as const; const K = {key: 'x', ...L} as const; WRITE",
      "K.key",
    ),
    ("const K = {key: '#', f() {}} as const; WRITE", "K.key"),
    ("namespace K {export const b = '#'} import k = K.b; WRITE", "k"),
    (
      "namespace Z {export namespace K {export const b = '#'}} import L = Z.K; WRITE",
      "L.b",
    ),
    ("enum K {b = '#'} const L = K; const M = L; WRITE", "M.b"),
    ("class K {static readonly b = '#'} const L = K; WRITE", "L.b"),
    (
      "class P {static readonly key = '#'} class Q extends P {} class K extends Q {} WRITE",
      "K.key",
    ),
    (
      "class P {static readonly key = 'x'} class K extends P {static readonly key = '#'} WRITE",
      "K.key",
    ),
    ("class K {static get key(): '#' {return '#';}} WRITE", "K.key"),
  ] {
    for name in ["x", "other"] {
      let setup = setup.replace('#', name).replace("WRITE", &format!("F[{key}] = 42;"));
      for scope_analysis in [false, true] {
        for var_decl_imports in [false, true] {
          let input =
            format!("function F() {{}} {setup} namespace F {{export interface x {{}}}} import V = F.x; export = V;");
          let params = ParseParams {
            scope_analysis,
            ..ParseParams::new(
              ModuleSpecifier::parse("file:///a.ts").unwrap(),
              input.clone(),
              MediaType::TypeScript,
            )
          };
          let js = parse(params, ParseMode::Program, |program, _| program)
            .unwrap()
            .transpile(
              &TranspileOptions {
                var_decl_imports,
                ..Default::default()
              },
              &EmitOptions {
                inline_sources: false,
                remove_comments: true,
                source_map: SourceMapOption::None,
              },
            )
            .unwrap()
            .text;
          let live = js.contains("const V = F.x;") && js.contains("module.exports = V;");
          assert_eq!(name == "x", live, "{input}\n{js}");
          assert_eq!(name == "x", js.contains('V'), "{input}\n{js}");
        }
      }
    }
  }
}

/// The first item is the property that `F[key] = 1` declares in TypeScript 5.9.
#[test]
fn test_alias_with_inferred_key_types() {
  for (declared, code) in [
    ("x", "let k = 'z' as const as 'x' | 'z'; k = 'x'; F[k] = 1;"),
    (
      "x",
      "const K = {key: 'z'} as const as {key: 'x' | 'z'}; K.key = 'x'; F[K.key] = 42;",
    ),
    (
      "x",
      "class K { static key = 'z' as 'x' | 'z' } K.key = 'x'; F[K.key] = 42;",
    ),
    ("x", "const n = 'z' as 'x' | 'z'; let k: typeof n = 'x'; F[k] = 1;"),
    ("z", "let k: 'x' | 'z' = 'z'; F[k] = 1;"),
    ("z", "let k: 'x' | 'z' = 'z'; const j = k; F[j] = 42;"),
    ("z", "let k: 'x' | 'z' = 'z'; let j = k; F[j] = 42;"),
    ("x", "let k: 'x' | 'z' = 'z'; { k = 'x'; } F[k] = 1;"),
    (
      "x",
      "let k: 'x' | 'z' = 'z'; if (Math.random()) k = 'x'; else k = 'x'; F[k] = 1;",
    ),
    ("x", "let k = 'z' as 'x' | 'z'; if (k === 'x') F[k] = 1;"),
    ("z", "let k = 'z' as 'x' | 'z'; if (k !== 'x') F[k] = 1;"),
    ("x", "let k = 'z' as string; if (k === 'x') F[k] = 1;"),
    ("x", "let k = 'z' as unknown; if (k === 'x') F[k] = 1;"),
    ("x", "let k = 'z' as 'x' | 'z'; switch (k) { case 'x': F[k] = 1; }"),
    (
      "z",
      "let k = 'z' as 'x' | 'z'; switch (k) { case 'x': break; default: F[k] = 1; }",
    ),
    ("z", "let k = 'z' as 'x' | 'z'; if (k === 'x') throw 1; F[k] = 1;"),
    ("x", "let k = 'z' as 'x' | 'z'; k === 'x' && (F[k] = 42);"),
    ("z", "let k = 'z' as 'x' | 'z'; k === 'x' || (F[k] = 42);"),
    (
      "z",
      "let k: 'x' | 'z' = 'z'; for (const i of [1, 2]) { F[k] = 1; k = 'z'; }",
    ),
    (
      "x",
      "let k: 'x' | 'z' = 'z'; while (Math.random()) { k = 'x'; F[k] = 1; }",
    ),
    ("x", "let k: 'x' | 'z' = 'z'; try { k = 'x'; } finally {} F[k] = 1;"),
    ("x", "let k: 'x' | number = 'x'; F[k] = 1;"),
    ("x", "let k: 'x' | 'z' | undefined; k = 'x'; F[k] = 1;"),
    ("z", "const k: 'z' = 'z'; let j = k; F[j] = 42;"),
    ("z", "enum E { Z = 'z' } let k = E.Z; F[k] = 1;"),
    ("z", "enum E { Z = 'z', X = 'x' } let k = E.Z; F[k] = 1;"),
    ("x", "enum E { Z = 'z', X = 'x' } let k: E = E.Z; k = E.X; F[k] = 1;"),
    ("x", "enum E { Z = 'z', X = 'x' } const k: E.X = E.X; F[k] = 1;"),
    ("z", "type Key = 'z'; let k: Key = 'z'; F[k] = 1;"),
    ("z", "type A = 'x' | 'z'; type Key = A; let k: Key = 'z'; F[k] = 1;"),
    ("z", "type Key<T> = T; let k: Key<'z'> = 'z'; F[k] = 1;"),
    ("z", "interface I { key: 'z' } const o: I = {key: 'z'}; F[o.key] = 42;"),
    (
      "z",
      "interface J { key: 'z' } interface I extends J {} const o: I = {key: 'z'}; F[o.key] = 42;",
    ),
    ("z", "type T = {key: 'z'}; let k: T['key'] = 'z'; F[k] = 1;"),
    ("z", "type T = {z: 1}; let k: keyof T = 'z'; F[k] = 1;"),
    (
      "z",
      "const a = ['z'] as const; let k: (typeof a)[number] = 'z'; F[k] = 1;",
    ),
    ("z", "const a = ['z'] as const; const [k] = [...a] as const; F[k] = 1;"),
    (
      "z",
      "const a = ['z'] as const; const [, k] = ['x', ...a] as const; F[k] = 1;",
    ),
    ("z", "const {k = 'z' as const} = {} as {k?: 'z'}; F[k] = 1;"),
    ("z", "const {k = 'z'} = {} as {k?: 'z'}; F[k] = 1;"),
    ("z", "const {k = 'z' as const} = {}; F[k] = 1;"),
    ("z", "let {k = 'z'} = {} as {k?: 'z'}; F[k] = 1;"),
    ("z", "const get = (): 'z' => 'z'; const k = get(); F[k] = 1;"),
    ("z", "const get = () => 'z' as const; const k = get(); F[k] = 1;"),
    ("z", "function get() { return 'z' as const } const k = get(); F[k] = 1;"),
    ("z", "function get(): 'z' { return 'z' } const k = get(); F[k] = 1;"),
    (
      "z",
      "const o = { get() { return 'z' as const } }; const k = o.get(); F[k] = 1;",
    ),
    ("z", "const o = { get key() { return 'z' as const } }; F[o.key] = 42;"),
    (
      "z",
      "class K { static get key() { return 'z' as const } } F[K.key] = 42;",
    ),
    ("z", "const k = true ? 'z' : 'z'; F[k] = 1;"),
    (
      "z",
      "const c = Math.random() ? 'z' : 'z' as const; let k = c; F[k] = 1;",
    ),
    ("z", "const K = {key: 'z'} satisfies {key: 'z'}; F[K.key] = 42;"),
    ("z", "const k = 'z' satisfies string; F[k] = 1;"),
    ("z", "const K = {key: 'z' as const}; F[K.key] = 42;"),
    ("z", "const K = Object.freeze({key: 'z'}); F[K.key] = 42;"),
    ("z", "class K { static readonly key = 'z' } F[K.key] = 42;"),
    ("z", "class K { readonly key = 'z' } const c = new K(); F[c.key] = 42;"),
    (
      "z",
      "class K { constructor(readonly key: 'z') {} } const c = new K('z'); F[c.key] = 42;",
    ),
    ("z", "class K { readonly key = 'z' } declare const c: K; F[c.key] = 42;"),
    (
      "z",
      "class P { static readonly key = 'z' } class K extends P {} F[K.key] = 42;",
    ),
    ("z", "namespace K { export const key = 'z' } F[K.key] = 42;"),
    (
      "x",
      "namespace K { export let key: 'x' | 'z' = 'z' } K.key = 'x'; F[K.key] = 42;",
    ),
    (
      "z",
      "namespace K { export const key = 'z' } import k = K.key; F[k] = 1;",
    ),
    (
      "z",
      "F[k] = 1; namespace K { export const key = 'z' } import k = K.key;",
    ),
    ("z", "enum E { a = '' + 'z' } F[E.a] = 42;"),
    ("z", "const p = 'z'; const o = {p} as const; F[o.p] = 42;"),
    ("z", "const p = 'k'; const o = {[p]: 'z'} as const; F[o.k] = 42;"),
    ("x", "const o = {...{a: 'z'}, a: 'x'} as const; F[o.a] = 42;"),
    ("z", "const b = {a: 'z'} as const; const o = {...b}; F[o.a] = 42;"),
    ("z", "for (const k of ['z'] as const) F[k] = 1;"),
    ("z", "for (const k of ['z' as const, 'z' as const]) F[k] = 1;"),
    ("z", "for (const {k} of [{k: 'z'}] as const) F[k] = 1;"),
    ("z", "let k: 'x' | 'z'; [k] = ['z']; F[k] = 1;"),
    ("z", "let k: 'x' | 'z'; ({k} = {k: 'z'}); F[k] = 1;"),
    ("x", "let k: 'x' | undefined; k ??= 'x'; F[k] = 1;"),
    ("x", "let k = 'x' as 'x' | undefined; if (k) F[k] = 1;"),
    ("x", "let k = 'x' as 'x' | undefined; if (!k) throw 1; F[k] = 1;"),
    ("x", "let k = 'x' as 'x' | 1; if (typeof k === 'string') F[k] = 1;"),
    ("z", "let k: `${'z'}` = 'z'; F[k] = 1;"),
    ("z", "const k = 'z' as string as 'z'; F[k] = 1;"),
    ("z", "let o: {k: 'x'} | {k: 'z'} = {k: 'z'}; F[o.k] = 42;"),
    ("z", "const o: {k: 'x' | 'z'} = {k: 'z'}; o.k = 'z'; F[o.k] = 42;"),
    ("x", "let k: 'x' | 'z' = 'z'; (() => { k = 'x' })(); F[k] = 1;"),
    (
      "z",
      "let k: 'x' | 'z' = 'z'; const s = () => { k = 'x' }; s(); F[k] = 1;",
    ),
    (
      "x",
      "declare const c: boolean; let k = 'z' as 'x' | 'z'; const r = c ? (k = 'x') : (k = 'x'); F[k] = 1;",
    ),
    (
      "z",
      "declare const c: boolean; const k = c ? 'z' : undefined; if (k) F[k] = 1;",
    ),
    (
      "z",
      "let k: 'x' | 'z' = 'x'; do {if (a) {k = 'z'; continue;} k = 'x';} while (b); if (k === 'z') F[k] = 1;",
    ),
    ("z", "let k: 'x' | 'z' = 'x'; while (true) {k = 'z'; break;} F[k] = 1;"),
    (
      "z",
      "let k: 'x' | 'z' = 'x'; a: for (;;) {for (;;) {k = 'z'; break a;}} F[k] = 1;",
    ),
    (
      "z",
      "let k: 'x' | 'z' = 'x'; switch (a) {case 1: k = 'z'; break; default: throw 1;} F[k] = 1;",
    ),
    (
      "x",
      "let k: 'x' | 'z' = 'x'; for (const i of a) {k = null! as 'x';} F[k] = 1;",
    ),
    (
      "x",
      "let k: 'x' | 'z' = 'z'; if (a) k = 'x'; else if (b) k = 'x'; else throw 1; F[k] = 1;",
    ),
  ] {
    for name in ["x", "z", "name", "caller"] {
      for scope_analysis in [false, true] {
        let params = ParseParams {
          scope_analysis,
          ..ParseParams::new(
            ModuleSpecifier::parse("file:///a.ts").unwrap(),
            format!(
              "function F() {{}} {code} namespace F {{export interface {name} {{}}}} import V = F.{name}; export = V;"
            ),
            MediaType::TypeScript,
          )
        };
        let js = parse(params, ParseMode::Program, |program, _| program)
          .unwrap()
          .transpile(
            &TranspileOptions::default(),
            &EmitOptions {
              inline_sources: false,
              remove_comments: true,
              source_map: SourceMapOption::None,
            },
          )
          .unwrap()
          .text;
        assert_eq!(
          name == declared,
          js.contains("module.exports = V;"),
          "{name}: {code}\n{js}"
        );
      }
    }
  }
}

#[test]
fn test_alias_with_large_types() {
  let run = |code: &str| {
    transpile(
      "a.ts",
      MediaType::TypeScript,
      &format!("{code} namespace F {{export interface x {{}}}} import V = F.x; export = V;"),
      Default::default(),
    )
  };
  let repeat = |count: usize, part: &dyn Fn(usize) -> String| (0..count).map(part).collect::<String>();
  let count = 4000;
  // Two objects share each level, so reading every path would never end.
  let levels = |prefix: &str| {
    repeat(60, &|i| {
      let next = i + 1;
      format!("const {prefix}{next} = {{l: {prefix}{i}, r: {prefix}{i}}} as const;")
    })
  };
  let graph = format!(
    "function F() {{}} const a0 = {{x: 'x'}} as const, b0 = {{x: 'x'}} as const; {} {}",
    levels("a"),
    levels("b")
  );
  let path = "l.r".repeat(30).replace("rl", "r.l");
  for (loops, live) in [
    ("for (const t of [a60, a60]) {}".to_owned(), false),
    (format!("for (const t of [a60, b60] as const) F[t.{path}.x] = 1;"), true),
  ] {
    let js = run(&format!("{graph} {loops}"));
    assert_eq!(live, js.contains("module.exports = V;"));
  }
  // Each spread of an open type can replace all earlier properties. TypeScript knows nothing about an object with a spread
  // of `any`.
  let fields = repeat(count, &|i| format!("k{i}: 'z',"));
  for (ty, live) in [("{[k: string]: any}", true), ("any", false)] {
    let js = run(&format!(
      "function F() {{}} declare const o: {ty}; const K = {{{fields} {} x: 'x'}} as const; F[K.x] = 1;",
      "...o,".repeat(count)
    ));
    assert_eq!(live, js.contains("module.exports = V;"), "{ty}");
  }
  // Each loop reads the same array.
  let js = run(&format!(
    "function F() {{}} const K = [{}] as const; {}",
    "'z',".repeat(count),
    "for (const k of K) F[k] = 1;".repeat(count)
  ));
  assert!(!js.contains("module.exports"));
  // A long chain and a long sum do not overflow the stack.
  let js = run(&format!(
    "function F() {{}} const a0 = 'x'; {} F[a{count}] = 1; const s = {}; F[s] = 1;",
    repeat(count, &|i| format!("const a{} = a{i};", i + 1)),
    vec!["a0"; 200].join(" + ")
  ));
  assert!(js.contains("module.exports = V;"));
}

#[test]
fn test_alias_with_declared_and_unknown_members() {
  let run = |src: &str| transpile("a.ts", MediaType::TypeScript, src, Default::default());
  let types = "namespace A {export interface x {} export interface name {}}";
  for types in [types, ""] {
    for export in ["export = V;", "export = V + 1;"] {
      let js = run(&format!(
        "class A {{declare static x: number}} A.x = 42; {types} import V = A.x; {export}"
      ));
      assert!(
        js.contains("const V = A.x;") && js.contains("\nmodule.exports = V"),
        "{js}"
      );
    }
  }
  // The generated code looks for a member whose name is not known, unless the program uses it as a value.
  for class in [
    "function A() {} for (const k of ['x', 'y'] as const) A[k] = 42;",
    "import m = require('m'); function A() {} A[m.k] = 42;",
    "import m = require('m'); class A extends m.B {static [m.k]() {}}",
    "function A() {} const K = {key: 'other', ...unknown} as const; A[K.key] = 42;",
  ] {
    let js = run(&format!("{class} {types} import V = A.x; import W = V; export = W;"));
    assert!(
      js.contains(
        "const _object = A, _own = Object.getOwnPropertyDescriptor(_object, \"x\"), V = _own ? _object.x : void 0;\nconst W = V;\nif (_own) module.exports = W;"
      ),
      "{js}"
    );
    // An ES module cannot leave the export out.
    if !class.contains("require") {
      let js = run(&format!("{class} {types} import V = A.x; export default V;"));
      assert!(
        js.contains("\"x\") ? _object.x : void 0)(A);") && js.contains("export default V;"),
        "{js}"
      );
    }
    let js = run(&format!("{class} {types} import V = A.x; export = V + 1;"));
    assert!(
      js.contains("const V = A.x;") && js.contains("\nmodule.exports = V + 1;"),
      "{js}"
    );
  }
  // TypeScript only looks at literals and names. Another use of the alias shows that it is a value.
  for class in [
    "class A {static [key()] = 42}",
    "class A {static ['x' + '']() {}}",
    "class A {static [('x')]() {}}",
    "class A {static [`${dynamic}`]() {}}",
    "const Symbol = () => 'x'; class A {static [Symbol()] = 42}",
    "let k = 'x'; class A {static [k]() {}}",
    "let k: 'x' | 'z' = 'x'; class A {static [k]() {}}",
    "function A() {} A[key()] = 42;",
    "function A() {} const K = {b: 'x'} as const; A[K['b']] = 42;",
    "function A() {} const k = <string>'x'; A[k] = 42;",
  ] {
    let js = run(&format!("{class} {types} import V = A.x; export = V;"));
    assert!(!js.contains("module.exports") && !js.contains("V"), "{js}");
    let js = run(&format!(
      "{class} {types} import V = A.x; import W = V; export = W + 1;"
    ));
    assert!(
      js.contains("const V = A.x;\nconst W = V;\nmodule.exports = W + 1;"),
      "{js}"
    );
  }
  for class in [
    "class A {static [1 >>> 1]() {}}",
    "class A {static [Symbol['for']('k')]() {}}",
    "const get = Symbol['for']; const s = get('k'); class A {static [s]() {}}",
  ] {
    for name in ["name", "caller"] {
      let js = run(&format!(
        "{class} namespace A {{export interface {name} {{}}}} import V = A.{name}; export = V;"
      ));
      assert!(!js.contains("module.exports"), "{js}");
    }
  }
  // Each function has a name, so an own property is not enough.
  let class = "class A {constructor(a, private b, c = 1) {} static [m.k]() {}}";
  let function = "function A(a, b, c = 1) {} A[m.k] = 1;";
  for (declaration, name, value) in [
    (class, "name", Some("\"A\"")),
    (class, "length", Some("2")),
    // A class has no such property at first.
    (class, "caller", None),
    (function, "length", Some("2")),
    (function, "caller", Some("null")),
  ] {
    let js = run(&format!(
      "import m = require('m'); {declaration} namespace A {{export interface {name} {{}}}} import V = A.{name}; export = V;"
    ));
    let own = format!("Object.getOwnPropertyDescriptor(_object, \"{name}\")");
    let test = match value {
      Some(value) => format!(
        "((own)=>own && (Object.setPrototypeOf(own, null).value !== {value} || own.writable || own.enumerable))({own})"
      ),
      None => own,
    };
    assert!(
      js.contains(&format!(
        "const _object = A, _own = {test}, V = _own ? _object.{name} : void 0;"
      )),
      "{js}"
    );
  }
  for class in [
    "class A {static [Symbol['iterator']]() {}}",
    "class A {static [globalThis['Symbol']['iterator']]() {}}",
    "const S = Symbol; class A {static [S.iterator]() {}}",
    "const {iterator} = Symbol; class A {static [iterator]() {}}",
    "declare const s: unique symbol; class A {static [s]() {}}",
    "namespace O {export class B {}} import N = O; class A extends N.B {}",
    "namespace O {export class B {}} const {B} = O; class A extends B {}",
    "class P {} let B = P; class A extends B {}",
    "class A extends (class {}) {}",
    "class A extends Object {}",
    "function A() {} enum K {a = 1 << 2, b, c = ~b} A[K.a] = A[K.b] = A[K.c] = 1;",
    "function A() {} const o: any = {}; for (const k in o) (A as any)[k] = o[k];",
    "function A() {} for (const {k} of [{k: 'z'}, {k: 'z'}] as const) A[k] = 42;",
  ] {
    let js = run(&format!("{class} {types} import V = A.name; export = V;"));
    assert!(!js.contains('V') && !js.contains("module.exports"), "{js}");
  }
  let js = run(&format!(
    "const Symbol = {{iterator: 'x'}} as const; class A {{static [Symbol.iterator] = 42}} {types} import V = A.x; export = V;"
  ));
  assert!(js.contains("const V = A.x;"), "{js}");
}

#[test]
fn test_comments_in_each_gap() {
  let parse = |name: &str, code: &str, capture_tokens| {
    let media_type = if name.ends_with("x") {
      MediaType::Tsx
    } else if name.ends_with("cjs") {
      MediaType::Cjs
    } else if name.ends_with("mjs") {
      MediaType::Mjs
    } else {
      MediaType::TypeScript
    };
    let params = ParseParams {
      capture_tokens,
      ..ParseParams::new(
        ModuleSpecifier::parse(&format!("file:///{name}")).unwrap(),
        code.to_owned(),
        media_type,
      )
    };
    swc_ext::parse(params, ParseMode::Program, |program, _| program).ok()
  };
  let print = |source: &ParsedSource, options: &TranspileOptions, remove_comments| {
    let emit = EmitOptions {
      inline_sources: false,
      remove_comments,
      source_map: SourceMapOption::None,
    };
    source.transpile(options, &emit).ok().map(|output| output.text)
  };
  // The code with all semicolons, but without comments and parentheses.
  let normalize = |code: &str, script: bool| {
    let name = if script { "output.cjs" } else { "output.mjs" };
    let source = parse(name, code, false).unwrap_or_else(|| panic!("{code}"));
    let code = print(&source, &Default::default(), true).unwrap();
    code.replace(['(', ')', ' ', '\n'], "")
  };
  let base = TranspileOptions::default;
  let variable = || TranspileOptions {
    var_decl_imports: true,
    ..base()
  };
  let commonjs = || TranspileOptions {
    module_kind: Some(ModuleKind::Cjs),
    ..base()
  };
  let jsx = |runtime| TranspileOptions {
    jsx: Some(runtime),
    ..base()
  };
  let modules: &[TranspileOptions] = &[base(), variable()];
  let scripts: &[TranspileOptions] = &[base(), commonjs()];
  let runtimes: &[TranspileOptions] = &[
    jsx(JsxRuntime::default()),
    jsx(JsxRuntime::Automatic(Default::default())),
    precompile(&[], &[], None),
  ];
  for (name, code, options) in [
    (
      "a.ts",
      "import d, * as ns from 'm'; import * as o from 'm'; export * as p from 'm'; d(ns, o);",
      modules,
    ),
    (
      "a.ts",
      "import {type T, a as b, c} from 'm'; export {d as e, type U} from 'm'; b(c);",
      modules,
    ),
    (
      "a.ts",
      "import 'm' with {type: 'json', 'k': 'v'}; export {x} from 'm' with {type: 'json'};",
      modules,
    ),
    (
      "a.ts",
      "import X = require('m'); namespace N {export const a = 1} import Y = N.a; export = X;",
      &scripts[..1],
    ),
    (
      "a.ts",
      "function f<T>(x: T) {return x!;} const y = f<number>(1), z = <any>(y as const)!; type X = 1;",
      scripts,
    ),
    (
      "a.ts",
      "class C extends B<T> implements I {public readonly x = 1; constructor(private b: number) {super();} protected static m() {} g() {} declare d: 1; async h() {}}",
      scripts,
    ),
    (
      "a.ts",
      "enum E {x = 1, y} namespace N.M {export const z: number = 42; export let u;} abstract class A {abstract a();}",
      scripts,
    ),
    (
      "a.ts",
      "function f(n) {switch (n) {case 1: break; default: return n} l: for (;;) {if (n) break l; else continue l;}}",
      scripts,
    ),
    (
      "a.ts",
      "const a = {x: 1, async z() {}}; const {x, ...r} = a; const b = f(); i++; const c = [1, b.c]; if (a) {}",
      scripts,
    ),
    (
      "a.tsx",
      "const v = <C {...{x: 1}} a='b' {...p} key={k}>{...items}text{y}</C>;",
      runtimes,
    ),
    (
      "a.tsx",
      "const v = <><p title='x' /></>; const w = <a.b.c>{}</a.b.c>; const x = <></>;",
      runtimes,
    ),
  ] {
    let source = parse(name, code, true).unwrap();
    let mut gaps: Vec<_> = source
      .tokens()
      .unwrap()
      .iter()
      .flat_map(|token| [token.text_span.lo.0 as usize - 1, token.text_span.hi.0 as usize - 1])
      .collect();
    gaps.dedup();
    for (n, notice) in ["/*! N */", "//! N\n", "/*! N\n */"].into_iter().enumerate() {
      for &gap in &gaps {
        let input = format!("{} {notice}{}", &code[..gap], &code[gap..]);
        // A line break can end the statement, and a notice between tags is text.
        let Some(source) = parse(name, &input, false).filter(|source| !source.comments().get_vec().is_empty()) else {
          continue;
        };
        for options in options.iter().skip(if n == 0 { 0 } else { options.len() - 1 }) {
          let script = options.module_kind == Some(ModuleKind::Cjs);
          let Some(expected) = print(&source, options, true) else {
            continue;
          };
          let output = print(&source, options, false).unwrap();
          assert_eq!(1, output.matches(notice.trim_end()).count(), "{input}\n{output}");
          assert_eq!(
            normalize(&expected, script),
            normalize(&output, script),
            "{input}\n{output}"
          );
        }
      }
    }
  }
}

#[test]
fn test_comments_keep_order_and_annotations() {
  let run = |media_type, code: &str| {
    transpile_with(
      if media_type == MediaType::Tsx { "a.tsx" } else { "a.ts" },
      media_type,
      code,
      TranspileOptions {
        jsx: Some(JsxRuntime::Automatic(Default::default())),
        ..Default::default()
      },
      EmitOptions {
        inline_sources: false,
        remove_comments: false,
        source_map: SourceMapOption::None,
      },
    )
  };
  assert_eq!(
    "const list = [\n  'a',\n  // first\n  'b'\n] // second\n;\nf(a, // the argument\nb);\n",
    run(
      MediaType::TypeScript,
      "const list: string[] = [\n  'a', // first\n  'b', // second\n];\nf(\n  a as any, // the argument\n  b\n);"
    )
  );
  // Thousands of notices have one destination.
  let params = (0..5000)
    .map(|i| format!("x{i}: /*{i}*/ T"))
    .collect::<Vec<_>>()
    .join(",");
  let js = run(MediaType::TypeScript, &format!("function f({params}) {{}}"));
  assert!((0..5000).all(|i| js.contains(&format!("/*{i}*/"))));
  assert_eq!(5000, js.matches("/*").count());
  let js = run(
    MediaType::TypeScript,
    &format!("type T = [{}]; f();", params.replace("?", "")),
  );
  let notices: Vec<_> = js
    .split("/*")
    .skip(1)
    .map(|text| text.split_once("*/").unwrap().0.parse::<usize>().unwrap())
    .collect();
  assert_eq!((0..5000).collect::<Vec<_>>(), notices);
  // A declaration file has no output to hold its comments.
  for name in ["a.d.ts", "a.d.cts", "a.d.mts"] {
    for code in [
      "export interface A {/** The name. */ name: string}",
      "/*a*/ declare const t: /*b*/ T; //c",
      "// only a comment",
    ] {
      let media_type = match name {
        "a.d.ts" => MediaType::Dts,
        "a.d.cts" => MediaType::Dcts,
        _ => MediaType::Dmts,
      };
      let js = transpile_with(
        name,
        media_type,
        code,
        Default::default(),
        EmitOptions {
          inline_sources: false,
          remove_comments: false,
          source_map: SourceMapOption::None,
        },
      );
      assert_eq!("", js);
    }
  }
}

#[test]
fn test_annotations_stay_with_their_code() {
  let run = |name: &str, code: &str, options: TranspileOptions| {
    let media_type = if name.ends_with("x") {
      MediaType::Tsx
    } else {
      MediaType::TypeScript
    };
    transpile_with(
      name,
      media_type,
      code,
      options,
      EmitOptions {
        inline_sources: false,
        remove_comments: false,
        source_map: SourceMapOption::None,
      },
    )
  };
  for jsx in [
    Some(JsxRuntime::default()),
    Some(JsxRuntime::Automatic(Default::default())),
    precompile(&[], &[], None).jsx,
  ] {
    let js = run(
      "a.tsx",
      "const v = <C a={/*#__PURE__*/ a()} {.../*#__PURE__*/ b()} key={/*#__PURE__*/ c()}>{/*@__PURE__*/ d()}{/*#__PURE__*/ new E()}</C>;",
      TranspileOptions {
        jsx,
        ..Default::default()
      },
    );
    for call in [
      "/*#__PURE__*/ a()",
      "/*#__PURE__*/ b()",
      "/*#__PURE__*/ c()",
      "/*@__PURE__*/ d()",
      "/*#__PURE__*/ new E()",
    ] {
      assert!(js.contains(call), "{js}");
    }
  }
  for module_kind in [ModuleKind::Esm, ModuleKind::Cjs] {
    for (code, expected) in [
      // The code is gone.
      ("/*#__PURE__*/ type T = number; work();", "work();\n"),
      ("/*#__PURE__*/ interface T {} work();", "work();\n"),
      ("/*#__PURE__*/ import type {T} from 'm'; work();", "work();\n"),
      ("work(); type T = /*#__PURE__*/ X; work();", "work();\nwork();\n"),
      (
        "/*@__NO_SIDE_EFFECTS__*/ declare function d(): void; function side() {}",
        "function side() {}\n",
      ),
      (
        "/*#__PURE__*/ namespace N {work();}",
        "(function(N) {\n  work();\n})(N || (N = {}));\nvar N;\n",
      ),
      // The code is still there.
      ("type T = 1; /*#__PURE__*/ work();", "/*#__PURE__*/ work();\n"),
      (
        "const a = /*#__PURE__*/ (f()), b = /*#__PURE__*/ <T>g(), c = /*#__PURE__*/ (h as any)();",
        "const a = /*#__PURE__*/ f(), b = /*#__PURE__*/ g(), c = /*#__PURE__*/ h();\n",
      ),
      (
        "const a = /*#__PURE__*/ (f(), g());",
        "const a = /*#__PURE__*/ (f(), g());\n",
      ),
      (
        "namespace N {/*@__NO_SIDE_EFFECTS__*/ export function f() {} export const x = /*#__PURE__*/ f();}",
        "(function(N) {\n  /*@__NO_SIDE_EFFECTS__*/ function f() {}\n  N.f = f;\n  N.x = /*#__PURE__*/ f();\n})(N || (N = {}));\nvar N;\n",
      ),
      (
        "const o = {/*@__KEY__*/ 'a': /* text */ /*#__PURE__*/ f()};",
        "const o = {\n  /*@__KEY__*/ 'a': /* text */ /*#__PURE__*/ f()\n};\n",
      ),
      // These are not annotations.
      (
        "type T = /*@__license MIT*/ number; work();",
        "/*@__license MIT*/ work();\n",
      ),
      (
        "type T = /*#__docs__*/ number | /*#__PURE__LY*/ string; work();",
        "/*#__docs__*/ /*#__PURE__LY*/ work();\n",
      ),
    ] {
      let js = run(
        "a.ts",
        code,
        TranspileOptions {
          module_kind: Some(module_kind),
          ..Default::default()
        },
      );
      let is_strict = module_kind == ModuleKind::Cjs && code.contains("import ");
      let expected = if is_strict {
        format!("\"use strict\";\n{expected}")
      } else {
        expected.into()
      };
      assert_eq!(expected, js, "{code}");
    }
  }
  // Another statement can become the first one.
  let js = run("a.ts", "/*#__PURE__*/ f(); import 'x'; export = 1;", Default::default());
  assert_eq!(
    "\"use strict\";\nrequire(\"x\");\n/*#__PURE__*/ f();\nmodule.exports = 1;\n",
    js
  );
  // The key of a decorated field keeps its annotation, and so does its value.
  let js = run(
    "a.ts",
    "class A {@d /*#__PURE__*/ f = /*#__PURE__*/ g();}",
    TranspileOptions {
      decorators: DecoratorsTranspileOption::Ecma,
      ..Default::default()
    },
  );
  assert!(
    js.contains("  /*#__PURE__*/ f = _runInitializers(this, _init_f, /*#__PURE__*/ g());\n")
      && js.matches("#__PURE__").count() == 2,
    "{js}"
  );
  // The keys keep their annotations, and each other use of an annotated key gets one, too.
  let argument = "/*@__KEY__*/ \"f\", \"";
  for (code, expected, count) in [
    (
      "class A {@d() [/*#__KEY__*/ 'f']() {}}",
      &["  [/*#__KEY__*/ 'f']() {}\n", argument][..],
      2,
    ),
    (
      "class A {@d() [/*#__KEY__*/ 'f'] = 1}",
      &["  [/*#__KEY__*/ 'f'] = _runInitializers(this, _init_f, 1);\n", argument],
      2,
    ),
    (
      "class A {@d /*@__MANGLE_PROP__*/ f = 1}",
      &[
        "  /*@__MANGLE_PROP__*/ f = _runInitializers(this, _init_f, 1);\n",
        argument,
      ],
      2,
    ),
    (
      "class A {@d() /*@__MANGLE_PROP__*/ f() {}}",
      &["  /*@__MANGLE_PROP__*/ f() {}\n", argument],
      2,
    ),
    (
      "class A {@d accessor /*@__MANGLE_PROP__*/ f}",
      &[
        "get /*@__MANGLE_PROP__*/ f()",
        "set /*@__MANGLE_PROP__*/ f(_value)",
        argument,
      ],
      3,
    ),
    // The annotation of a key in brackets can also be before them. It is always the last thing before the key.
    (
      "class A {@d /*@__KEY__*/ ['f']() {}}",
      &["  [/*@__KEY__*/ 'f']() {}\n", argument],
      2,
    ),
    (
      "class A {@d /*@__KEY__*/ ['f'] = function() {}}",
      &[
        "  [/*@__KEY__*/ 'f'] = ",
        "/*@__KEY__*/ \"f\": function() {}",
        "}[/*@__KEY__*/ \"f\"])",
        argument,
      ],
      4,
    ),
    (
      "class A {@d accessor /*@__KEY__*/ ['f']}",
      &["get [/*@__KEY__*/ 'f']()", "set [/*@__KEY__*/ 'f'](_value)", argument],
      3,
    ),
    (
      "class A {@d static /*@__KEY__*/ ['f']; @e static async /*@__MANGLE_PROP__*/ g() {} static get /*@__KEY__*/ ['h']() {}}",
      &[
        "  static [/*@__KEY__*/ 'f'] = ",
        "  static async /*@__MANGLE_PROP__*/ g() {}",
        "  static get [/*@__KEY__*/ 'h']() {}",
      ],
      5,
    ),
    // Parentheses do not separate an annotation from its key.
    (
      "class A {@d [(/*@__KEY__*/'f')]() {}}",
      &["  [/*@__KEY__*/ 'f']() {}\n", argument],
      2,
    ),
    (
      "class A {@d [/*@__KEY__*/(('f'))]() {}}",
      &["  [/*@__KEY__*/ 'f']() {}\n", argument],
      2,
    ),
    (
      "class A {@d accessor [/*@__KEY__*/('f')]}",
      &["get [/*@__KEY__*/ 'f']()", "set [/*@__KEY__*/ 'f'](_value)", argument],
      3,
    ),
    // Each use has the annotation of a string, because no tool knows the others at these positions.
    (
      "class A {@d static /*@__MANGLE_PROP__*/ ['f']() {}}",
      &["  static [/*@__KEY__*/ 'f']() {}\n", "(this, /*@__KEY__*/ \"f\", "],
      2,
    ),
    (
      "class A {@d /*@__MANGLE_PROP__*/ 'f'() {}}",
      &["  [/*@__KEY__*/ 'f']() {}\n", argument],
      2,
    ),
    (
      "class A {@d /*@__KEY__*/ ['f'] = 1}",
      &["  [/*@__KEY__*/ 'f'] = ", argument],
      2,
    ),
    // The name of a value is another use of the key.
    (
      "class A {@d /*@__MANGLE_PROP__*/ f = () => 1}",
      &["    /*@__KEY__*/ \"f\": ()=>1\n", "  }[/*@__KEY__*/ \"f\"])", argument],
      4,
    ),
    (
      "class A {/*@__MANGLE_PROP__*/ f = @e class {}}",
      &[
        "    /*@__KEY__*/ \"f\": class {\n",
        "  })[/*@__KEY__*/ \"f\"];\n",
        "_applyDecorators(this, /*@__KEY__*/ \"f\", \"class\", ",
      ],
      4,
    ),
    (
      "const o = {/*@__MANGLE_PROP__*/ f: @e class {}}",
      &["_applyDecorators(this, /*@__KEY__*/ \"f\", \"class\", "],
      4,
    ),
    // The property around the class has the key, too.
    (
      "const o = {/*@__KEY__*/ ['f']: @e class {}}",
      &[
        "  [/*@__KEY__*/ 'f']: (()=>{\n",
        "_applyDecorators(this, /*@__KEY__*/ \"f\", \"class\", ",
      ],
      4,
    ),
    (
      "class A {/*@__KEY__*/ ['f'] = @e class {}; static /*@__KEY__*/ 'g' = @e class {}}",
      &[
        "  [/*@__KEY__*/ 'f'] = (()=>{\n",
        "  static [/*@__KEY__*/ 'g'] = (()=>{\n",
      ],
      8,
    ),
    (
      "const o = {/*@__KEY__*/ ['f']: class {}}",
      &["  /*@__KEY__*/ ['f']: class {\n"],
      1,
    ),
    // A function whose parameter needs another one around it, because V8 reserves the name in a static field.
    (
      "class A {static f = /*#__NO_SIDE_EFFECTS__*/ (await) => await}",
      &["  static f = /*#__NO_SIDE_EFFECTS__*/ (_arg)=>((await)=>await)(_arg);\n"],
      1,
    ),
    // The fields of a class that a decorator can replace.
    (
      "@d class A {static /*@__MANGLE_PROP__*/ f = 1; static [/*#__KEY__*/ 'g'] = 2}",
      &["  /*@__MANGLE_PROP__*/ f = 1;\n", "  [/*#__KEY__*/ 'g'] = 2;\n"],
      2,
    ),
    // A method can have another key until its decorators ran.
    (
      "class A {@d /*@__MANGLE_PROP__*/ f() {} [k]() {}}",
      &[
        argument,
        "const _method = _takeMethod(this.prototype, _methodKey, /*@__KEY__*/ \"f\"), ",
        "  [_methodKey]() {}\n",
      ],
      2,
    ),
    (
      "class A {@d f() {} [/*#__KEY__*/ 'g']() {} [k]() {}}",
      &[
        "_method1 = _takeMethod(this.prototype, _method1Key, /*@__KEY__*/ \"g\")",
        "_defineMethod(this.prototype, /*@__KEY__*/ \"g\", _method1)",
      ],
      2,
    ),
  ] {
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::Ecma,
      ..Default::default()
    };
    let js = run("a.js", code, options);
    for expected in expected {
      assert!(js.contains(expected), "{code}\n{expected}\n{js}");
    }
    assert_eq!(count, js.matches("__*/").count(), "{code}\n{js}");
  }
  let options = TranspileOptions {
    decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: false },
    ..Default::default()
  };
  let js = run(
    "a.js",
    "class A {@d /*@__MANGLE_PROP__*/ f = 1; @d /*@__KEY__*/ ['g']() {} @d ['h']() {}}",
    options,
  );
  for expected in [
    "  /*@__MANGLE_PROP__*/ f = 1;\n",
    "], A.prototype, /*@__KEY__*/ \"f\", ",
    "  [/*@__KEY__*/ 'g']() {}\n",
    "], A.prototype, /*@__KEY__*/ 'g', ",
    "], A.prototype, 'h', ",
  ] {
    assert!(js.contains(expected), "{expected}\n{js}");
  }
}

#[test]
fn test_decorator_metadata_scopes() {
  let run = |src: &str| {
    transpile(
      "a.ts",
      MediaType::TypeScript,
      &format!("function d(...args: any[]) {{}} {src}"),
      TranspileOptions {
        decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true },
        ..Default::default()
      },
    )
  };
  let class = "class C {@d f(s: symbol) {}}";
  for unrelated in [
    "function unused(Symbol: number, globalThis: number) {}",
    "type Symbol = 1; type globalThis = 1;",
    "import type {Symbol, globalThis} from 'm';",
    "{ let Symbol, globalThis; } try {} catch (Symbol) {} for (const globalThis of []) {}",
    "class D { m(Symbol) { var globalThis; } static { var Symbol; } }",
    // Only plain functions leave their block.
    "{ function* Symbol() {} async function globalThis() {} }",
    "function f() { if (a) { function Symbol() {} function globalThis() {} } }",
  ] {
    let js = run(&format!("{unrelated} {class} export = C;"));
    assert!(js.contains("[\n    Symbol\n  ]") && !js.contains("Symbol1"), "{js}");
  }
  for scope in [
    "function g(Symbol) {$}",
    "const g = (Symbol) => {{ let globalThis; } $};",
    "{ class Symbol {} $ }",
    // Outside of strict mode, a function in a block is also a variable of the function around it.
    "function g() {if (a) {function Symbol() {}} $}",
    "function g() {switch (a) {case 1: function Symbol() {}} $}",
    "const g = () => {l: {function Symbol() {}} $};",
    "{ function Symbol() {} } $",
  ] {
    for (directive, module_kind) in [
      ("", ModuleKind::Cjs),
      ("'use strict';", ModuleKind::Cjs),
      ("", ModuleKind::Esm),
    ] {
      let js = transpile(
        "a.ts",
        MediaType::TypeScript,
        &format!(
          "{directive} function d(...args: any[]) {{}} {}",
          scope.replace('$', class)
        ),
        TranspileOptions {
          decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true },
          module_kind: Some(module_kind),
          ..Default::default()
        },
      );
      let is_sloppy = directive.is_empty() && module_kind == ModuleKind::Cjs;
      let is_block_function = scope.contains("function Symbol");
      assert_eq!(
        !is_block_function || is_sloppy,
        js.contains("globalThis.Symbol"),
        "{js}"
      );
    }
  }
  // The default value of a parameter does not see the body, and the value of `switch` does not see its cases.
  for scope in [
    "function g(v = (() => {$})()) {let Symbol, globalThis;}",
    "function g(v = (() => {$})()) {var Symbol, globalThis;}",
    "const g = (v = (() => {$})()) => {let Symbol, globalThis;};",
    "class G {constructor(v = (() => {$})()) {let Symbol, globalThis;}}",
    "const g = {m(v = (() => {$})()) {let Symbol, globalThis;}};",
    "switch ((() => {$})()) {case 0: let Symbol, globalThis;}",
  ] {
    let js = run(&scope.replace('$', class));
    assert!(
      js.contains("Symbol\n") && !js.contains("globalThis.Symbol") && !js.starts_with("error"),
      "{js}"
    );
  }
  for scope in [
    "const Symbol = 1, globalThis = 2; $",
    "function g(Symbol, globalThis) {$}",
    "function g() {if (a) {var Symbol, globalThis;} $}",
    "const g = (Symbol) => () => {let globalThis; $};",
    "switch (a) {case 1: let Symbol, globalThis; $}",
    "for (let Symbol, globalThis;;) {$}",
    "function g(Symbol, globalThis, v = (() => {$})()) {}",
    "'use strict'; export = 1; function g(Symbol) {{function globalThis() {}} var globalThis; $}",
    "export = 1; function g() {{function Symbol() {} function globalThis() {}} $}",
  ] {
    let js = run(&scope.replace('$', class));
    assert!(
      js.starts_with("error: Decorator transform cannot access 'Symbol'"),
      "{js}"
    );
  }
}

#[test]
fn test_jsx_classic_development() {
  let run = |code: &str| {
    transpile(
      "a.tsx",
      MediaType::Tsx,
      code,
      TranspileOptions {
        jsx: Some(JsxRuntime::Automatic(JsxAutomaticOptions {
          development: true,
          import_source: Some("preact".to_owned()),
        })),
        ..Default::default()
      },
    )
  };
  let js = run("/** @jsxRuntime classic */\nconst v = <C __self={a()} __source={b()}/>;");
  assert!(
    js.contains("a.tsx:2:14") && js.matches("already supplies").count() == 2,
    "{js}"
  );
  for runtime in ["classic", "automatic"] {
    for separator in ["\n", "\r", "\u{2028}", "\u{2029}"] {
      let js = run(&format!("/** @jsxRuntime {runtime} */{separator}const v=<C/>"));
      assert!(js.contains("lineNumber: 2") && js.contains("columnNumber: 9"), "{js}");
    }
  }
}

#[test]
fn test_jsx_directive_values() {
  for jsx in [
    Some(JsxRuntime::default()),
    Some(JsxRuntime::Automatic(Default::default())),
    precompile(&[], &[], None).jsx,
  ] {
    for (directive, message) in [
      ("@jsx ui[0]", "Invalid @jsx factory expression 'ui[0]'"),
      ("@jsx h()", "Invalid @jsx factory expression 'h()'"),
      ("@jsxFrag F()", "Invalid @jsxFrag factory expression 'F()'"),
      ("@jsx", "Missing value of @jsx"),
      ("@jsxFrag", "Missing value of @jsxFrag"),
      ("@jsxImportSource", "Missing value of @jsxImportSource"),
      ("@jsxRuntime", "Missing value of @jsxRuntime"),
      ("@jsxFrag F @jsx", "Missing value of @jsx"),
      (
        "@jsxImportSource @jsxRuntime classic",
        "Missing value of @jsxImportSource",
      ),
      ("@jsxRuntime @jsxImportSource preact", "Missing value of @jsxRuntime"),
      ("@jsx @jsxFrag F", "Missing value of @jsx"),
      ("@jsx h .x", "Invalid @jsx factory expression 'h .x'"),
      ("@jsx h + x", "Invalid @jsx factory expression 'h + x'"),
      ("@jsx h ()", "Invalid @jsx factory expression 'h ()'"),
      ("@jsx h [0] @jsxFrag F", "Invalid @jsx factory expression 'h [0]'"),
      ("@jsx null", "Invalid @jsx factory expression 'null'"),
      ("@jsx true", "Invalid @jsx factory expression 'true'"),
      ("@jsxFrag false", "Invalid @jsxFrag factory expression 'false'"),
      ("@jsxRuntime preserve", "Runtime must be either"),
    ] {
      let js = transpile(
        "a.tsx",
        MediaType::Tsx,
        &format!("const a = 1;\n/** {directive} */\nconst v = <C/>;\n/** @jsx h */\nconst w = <C/>;"),
        TranspileOptions {
          jsx: jsx.clone(),
          ..Default::default()
        },
      );
      assert!(
        js.starts_with(&format!("error: {message}")) && js.contains("a.tsx:2:1"),
        "{js}"
      );
    }
  }
}

#[test]
fn test_jsx_directive_lines() {
  let run = |comment: &str| {
    transpile(
      "a.tsx",
      MediaType::Tsx,
      &format!("{comment}\nconst v = <><C/></>;"),
      TranspileOptions {
        jsx: Some(JsxRuntime::default()),
        ..Default::default()
      },
    )
  };
  for separator in ["\n", "\r\n", "\r", "\u{2028}", "\u{2029}"] {
    for (lines, expected) in [
      (
        ["/**", " * @jsx h", " * @jsxFrag F", " */"].as_slice(),
        "h(F, null, h(C, null))",
      ),
      (["/** @jsx h", " * @jsxFrag F */"].as_slice(), "h(F, null, h(C, null))"),
      (
        ["/** The factory", " * @jsx h", " * .x */"].as_slice(),
        "h(React.Fragment, null, h(C, null))",
      ),
      (
        ["/**", " * @jsxRuntime classic", " * @jsxImportSource @scope/ui", " */"].as_slice(),
        "from \"@scope/ui/jsx-runtime\"",
      ),
    ] {
      let js = run(&lines.join(separator));
      assert!(js.contains(expected), "{separator:?} {js}");
    }
  }
  for (directives, expected) in [
    ("@jsx h @jsxFrag F", "h(F, null, h(C, null))"),
    ("@jsxFrag F @jsx h", "h(F, null, h(C, null))"),
    (
      "@jsx h (see README) @jsxFrag F - the fragment",
      "h(F, null, h(C, null))",
    ),
    ("@jsx h // the factory", "h(React.Fragment, null, h(C, null))"),
    ("@jsx this.h @jsxFrag null", "this.h(null, null, this.h(C, null))"),
    ("@jsx import.meta.h", "import.meta.h(C, null)"),
    ("@jsxImportSource ./ui", "from \"./ui/jsx-runtime\""),
  ] {
    let js = run(&format!("/** {directives} */"));
    assert!(js.contains(expected), "{js}");
  }
  // The comment is still part of the output.
  let js = transpile_with(
    "a.tsx",
    MediaType::Tsx,
    "/** @jsx h\r * @jsxFrag F */\nconst v = <C/>;",
    TranspileOptions {
      jsx: Some(JsxRuntime::default()),
      ..Default::default()
    },
    EmitOptions {
      inline_sources: false,
      remove_comments: false,
      source_map: SourceMapOption::None,
    },
  );
  assert!(js.starts_with("/** @jsx h\r * @jsxFrag F */ const v"), "{js}");
}

#[test]
fn test_jsx_factories_in_lowered_code() {
  let run = |factory: &str, decorators: &DecoratorsTranspileOption, module_kind, code: &str| {
    transpile(
      "a.tsx",
      MediaType::Tsx,
      code,
      TranspileOptions {
        decorators: decorators.clone(),
        jsx: Some(JsxRuntime::Classic(JsxClassicOptions {
          factory: factory.into(),
          ..Default::default()
        })),
        module_kind: Some(module_kind),
        ..Default::default()
      },
    )
  };
  let legacy = DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: false };
  // The error points to the first invalid element, which is at the dollar sign.
  for (factory, decorators, code) in [
    ("await h", &legacy, "export namespace N {export const x = $}"),
    ("await h", &legacy, "namespace A.B {export const x = $}"),
    ("await h", &legacy, "export enum E {X = f($)}"),
    ("await h", &legacy, "const v = <C/>; namespace N {f($); f(<D/>)}"),
    // The decorators of the class run outside of it.
    ("obj.#p", &legacy, "@d($) class A {#p}"),
    ("obj.#p", &legacy, "class A {#q; constructor(@d($) a) {}}"),
  ] {
    let js = run(factory, decorators, ModuleKind::Esm, &code.replace('$', "<C/>"));
    let position = format!("a.tsx:1:{}", code.find('$').unwrap() + 1);
    assert!(
      js.starts_with(&format!("error: JSX factory '{factory}' is not a valid")) && js.contains(&position),
      "{code}\n{js}"
    );
  }
  for (factory, code) in [
    ("await h", "export const x = <C/>;"),
    ("await h", "namespace N {export async function f() {return <C/>}}"),
    ("obj.#p", "class A {#p; @d m() {return <C/>}}"),
    ("obj.#p", "declare class A {[render(<C/>)]: T}"),
    ("obj.#p", "class A {declare [render(<C/>)]: T}"),
    ("obj.#p", "abstract class A {abstract [render(<C/>)]: T}"),
  ] {
    for decorators in [&legacy, &DecoratorsTranspileOption::Ecma] {
      let js = run(factory, decorators, ModuleKind::Esm, code);
      assert!(!js.starts_with("error") && !js.contains("render"), "{js}");
    }
  }
  // A constructor parameter can capture its class's private environment in a computed key.
  let js = run(
    "obj.#p",
    &legacy,
    ModuleKind::Esm,
    "class A {#p; constructor(@d(<C/>) a) {}}",
  );
  assert!(js.contains("()=>d(obj.#p(C, null))"), "{js}");
  // The computed keys stay in the class, whose private names they can use.
  for code in ["class A {#p; [f(<C/>)] = 1}", "class A {#p; @d [f(<C/>)] = 1}"] {
    let js = run("obj.#p", &DecoratorsTranspileOption::Ecma, ModuleKind::Esm, code);
    assert!(js.contains("f(obj.#p(C, null))"), "{js}");
  }
  // The parameters of an arrow function follow the rules of the function around it.
  for (code, valid) in [
    ("/** @jsx await */ async function f() {return (a = <C/>) => a}", false),
    ("/** @jsx yield */ function* f() {return (a = <C/>) => a}", false),
    ("/** @jsx await */ function f() {return (a = <C/>) => a}", true),
    ("/** @jsx yield */ function f() {return (a = <C/>) => a}", true),
    ("/** @jsx await */ async function f() {return () => <C/>}", true),
  ] {
    let js = run("h", &legacy, ModuleKind::Cjs, code);
    assert_eq!(valid, !js.starts_with("error"), "{js}");
  }
  for factory in [
    "function() {return h}",
    "class {x = obj.#h}",
    "() => {return h}",
    "({m() {}}).m",
    "(a, a) => a",
    "({__proto__: h, '__proto__': h}).h",
    "delete h",
    "eval = h",
    "h++",
    "/h/.x",
    "super.h",
    "new.target.h",
  ] {
    let js = run(factory, &legacy, ModuleKind::Esm, "const v = 1;");
    assert!(js.starts_with("error: Invalid JSX factory option"), "{factory} {js}");
  }
  for (factory, sloppy_only) in [
    ("(eval) => eval", true),
    ("(arguments) => 1", true),
    ("h(010)", true),
    ("({['__proto__']: h, __proto__: h}).h", false),
    ("({a: h, a: h}).a", false),
    ("(a, {b}, ...c) => h(a, b, c)", false),
    ("(0, UI.h)", false),
  ] {
    let js = run(factory, &legacy, ModuleKind::Cjs, "const v = <C/>;");
    assert!(!js.starts_with("error"), "{js}");
    for (module_kind, code) in [
      (ModuleKind::Esm, "const v = <C/>;"),
      (ModuleKind::Cjs, "'use strict'; const v = <C/>;"),
      (ModuleKind::Cjs, "class A {m() {return <C/>}}"),
    ] {
      let js = run(factory, &legacy, module_kind, code);
      assert_eq!(sloppy_only, js.starts_with("error"), "{factory} {js}");
    }
  }
}

#[test]
fn test_jsx_member_tags_with_arguments() {
  for jsx in [
    Some(JsxRuntime::default()),
    Some(JsxRuntime::Automatic(Default::default())),
    precompile(&[], &[], None).jsx,
  ] {
    let run = |code: &str| {
      transpile(
        "a.tsx",
        MediaType::Tsx,
        code,
        TranspileOptions {
          decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: false },
          jsx: jsx.clone(),
          ..Default::default()
        },
      )
    };
    for code in [
      "export class A {v = $}",
      "export class A {static v = () => $}",
      "export class A {static {f($)}}",
      "export class A {v = class {@d($) m() {}}}",
    ] {
      let js = run(&code.replace('$', "<arguments.X.Y/>"));
      let position = format!("a.tsx:1:{}", code.find('$').unwrap() + 2);
      assert!(
        js.starts_with("error: Invalid JSX component identifier 'arguments'") && js.contains(&position),
        "{js}"
      );
    }
    for code in [
      "export function f() {return <arguments.X/>}",
      "export class A {m() {return () => <arguments.X/>}}",
      "export class A {v = function() {return <arguments.X/>}}",
      "export class A {declare [f(<arguments.X/>)]: T}",
    ] {
      let js = run(code);
      assert!(!js.starts_with("error"), "{js}");
    }
  }
}

#[test]
fn test_jsx_factory_sites() {
  let run = |factory: &str, fragment: &str, module_kind, code: &str| {
    transpile(
      "a.jsx",
      MediaType::Jsx,
      code,
      TranspileOptions {
        jsx: Some(JsxRuntime::Classic(JsxClassicOptions {
          factory: factory.into(),
          fragment_factory: fragment.into(),
        })),
        module_kind: Some(module_kind),
        ..Default::default()
      },
    )
  };
  let is_error = |js: &str| js.starts_with("error: JSX ") && js.contains("is not a valid JavaScript expression here");
  for name in [
    "await",
    "let",
    "yield",
    "static",
    "implements",
    "interface",
    "package",
    "private",
    "protected",
    "public",
  ] {
    for (directive, element) in [("@jsx", "<C/>"), ("@jsxFrag", "<></>")] {
      let code = format!("/** {directive} {name} */\nfunction f() {{ return {element}; }}");
      let js = run("h", "F", ModuleKind::Esm, &code);
      assert!(is_error(&js) && js.contains("a.jsx:2:23"), "{js}");
      // A sloppy script can use the names.
      let js = run("h", "F", ModuleKind::Cjs, &code);
      assert!(js.contains(name) && !js.starts_with("error"), "{js}");
      let js = run(
        "h",
        "F",
        ModuleKind::Cjs,
        &code.replace("function", "'use strict';\nfunction"),
      );
      assert_eq!(name != "await", is_error(&js), "{js}");
    }
    let js = run(
      "h",
      "F",
      ModuleKind::Esm,
      &format!("/** @jsx UI.{name} */\nconst v = <C/>;"),
    );
    assert!(js.contains(&format!("UI.{name}(C, null)")), "{js}");
    // Without a fragment, its factory is not used.
    let js = run("h", name, ModuleKind::Esm, "const v = <C/>;");
    assert!(js.contains("h(C, null)"), "{js}");
  }
  for (factory, valid, invalid) in [
    (
      "await h",
      vec![
        "const v = $;",
        "async function f() {return $}",
        "const f = async () => $;",
      ],
      vec![
        "function f() {return $}",
        "async function f(a = $) {}",
        "async function f() {return () => $}",
        "class A {x = $}",
        "class A {static {$}}",
      ],
    ),
    (
      "obj.#p",
      vec![
        "class A {#p; f() {return $}}",
        "class A {#p() {} x = () => class {y = $}}",
      ],
      vec![
        "const v = $;",
        "class A {#q; f() {return $}}",
        "class A {#p} const v = $;",
      ],
    ),
    (
      "arguments[0]",
      vec!["function f() {return $}", "class A {x = function() {return $}}"],
      vec!["class A {x = $}", "class A {static {() => $}}"],
    ),
    (
      "(async () => await h)",
      vec!["function f() {return $}", "class A {x = $}"],
      vec![],
    ),
  ] {
    for (code, expected) in valid
      .iter()
      .map(|code| (code, false))
      .chain(invalid.iter().map(|code| (code, true)))
    {
      let js = run(factory, "F", ModuleKind::Esm, &code.replace('$', "<C/>"));
      assert_eq!(expected, is_error(&js), "{factory} {code}\n{js}");
      let js = run("h", factory, ModuleKind::Esm, &code.replace('$', "<></>"));
      assert_eq!(expected, is_error(&js), "{factory} {code}\n{js}");
    }
  }
}

#[test]
fn test_namespace_exports_of_derived_classes() {
  let run = |src: &str| transpile("a.ts", MediaType::TypeScript, src, Default::default());
  for base in [
    "class B {static set [key()](v) {}}",
    "class B {static {Object.defineProperty(this, 'x', {set() {}});}}",
    "class B {}",
    "const B = Object;",
    "const B = external();",
  ] {
    let prefix = format!("{base} class A extends B {{}}");
    for export in [
      "const x = 42;",
      "let x = 42;",
      "function x() {}",
      "class x {}",
      "const {x} = {x: 42};",
      "enum x {a}",
      "namespace x {export const a = 1}",
      "let x: number; x = 42;",
      "var x: number; x = 42;",
      "let x: number; export function f() {x++; [x] = [1]; ({x} = {x: 1}); for (x of []); (x as any) = 2;}",
    ] {
      let js = run(&format!("{prefix} namespace A {{'use strict'; export {export}}}"));
      assert!(
        js.find("use strict") < js.find("names = [\n    \"x\"")
          && js.contains("if (own) A[name] = value;")
          && js.contains("_exports.x")
          && !js.contains("A.x =")
          && !js.contains("A.x+"),
        "{js}"
      );
    }
    // A declaration without a value does not touch the object.
    for kind in ["let", "var"] {
      let js = run(&format!(
        "{prefix} namespace A {{export {kind} x: number; export const y = x;}}"
      ));
      assert!(js.contains("_exports.y = A.x;") && !js.contains("\"x\""), "{js}");
      let js = run(&format!("{prefix} namespace A {{export {kind} x: number;}}"));
      assert!(!js.contains("_exports"), "{js}");
    }
  }
  // The object has no property before a default value or a getter runs.
  let js = run("class B {} class A extends B {} namespace A {export const {x = Object.hasOwn(A, 'x') ? 1 : 42} = {};}");
  assert!(
    js.contains("({ x: _exports.x = Object.hasOwn(A, 'x') ? 1 : 42 } = {});"),
    "{js}"
  );
  // An explicit assignment is not an export.
  let js = run("class B {} class A extends B {} namespace A {export let x = 1; A.x = 2; x = 3;} A.x = 4;");
  assert!(
    js.contains("_exports.x = 1;\n  A.x = 2;\n  _exports.x = 3;") && js.contains("\nA.x = 4;"),
    "{js}"
  );
  // Without a base class, only properties that each function has are special.
  let js = run("function A() {} namespace A {export const x = 1; export let y; y = 2;}");
  assert!(
    js.contains("A.x = 1;\n  A.y = 2;") && !js.contains("defineProperty"),
    "{js}"
  );
  // A nested name and a name of the program do not conflict with the generated one.
  let js = run(
    "const _exports = 1; class B {} class A extends B {} namespace A {export let x = 1; export namespace C {export let y = x; x = 2;}}",
  );
  assert!(
    js.contains("const _exports = 1;")
      && js.contains("C.y = A.x;\n    _exports1.x = 2;")
      && js.contains("(_exports1.C = {})"),
    "{js}"
  );
  let js = run("class A extends B {} namespace A {export var b = 1, a = 2; export var b, c, a; c = 3;}");
  assert!(js.contains("names = [\n    \"b\",\n    \"a\",\n    \"c\"\n  ]"), "{js}");
  // The names in every scope and a long chain of base classes take linear time and memory.
  let count = 2000;
  let getters: String = (0..count).map(|i| format!("static get a{i}() {{return 1;}}")).collect();
  let classes: String = (0..count)
    .map(|i| format!("class C{} extends C{i} {{}}", i + 1))
    .collect();
  let exports: String = (0..count).map(|i| format!("export const a{i} = 1;")).collect();
  let js = run(&format!(
    "class Other {{{getters}}} class C0 {{}} {classes} namespace C{count} {{{exports}}}"
  ));
  assert_eq!(count, js.matches("_exports.a").count());
  assert_eq!(2, js.matches("Object.defineProperty(").count());
}

#[test]
fn test_namespace_exports_keep_protected_properties() {
  let run = |src: &str| transpile("a.ts", MediaType::TypeScript, src, Default::default());
  let js =
    run("class B {} class A extends B {} namespace A {export let x = 1; export const update = (v: number) => x = v;}");
  // Each existing property gets an ordinary assignment, so it can be read-only.
  assert!(js.contains("if (own) A[name] = value;"), "{js}");
  // A program can replace the iterator of arrays, or add fields to `Object.prototype`.
  assert!(!js.contains(" of "), "{js}");
  let descriptors = js.matches("defineProperty(").count();
  assert_eq!(descriptors, js.matches("__proto__: null").count(), "{js}");
  let js = run(
    "namespace N {export const __proto__ = 1; export enum E {__proto__ = 1}} export import __proto__ = N.__proto__;",
  );
  let descriptors = js.matches("defineProperty(").count();
  assert!(descriptors > 1, "{js}");
  assert_eq!(descriptors, js.matches("__proto__: null").count(), "{js}");
}

/// Code in a namespace has variables for its exported enums and namespaces, which do not follow the object of the namespace.
#[test]
fn test_namespace_variables_of_members() {
  let object = |name: &str| {
    format!(
      "((value)=>Object(value) === value && value)(Object.getOwnPropertyDescriptor(N, \"{name}\") && N.{name}) || (Object.getOwnPropertyDescriptor(N, \"{name}\") ? N.{name} = {{}} : Object.defineProperty(N, \"{name}\", {{ __proto__: null, value: {{}}, enumerable: true, writable: true, configurable: true }}).{name})"
    )
  };
  for (code, expected) in [
    (
      "f(() => E); export enum E { A = 1 } E.A; N.E.A; f({ E }, typeof E, class E {});",
      format!(
        "f(()=>E); let E; (function(E) {{ E[E[\"A\"] = 1] = \"A\"; }})(E = {}); E.A; N.E.A; f({{ E: E }}, typeof E, class E {{ }});",
        object("E")
      ),
    ),
    // Without another use, the variable is not necessary.
    (
      "export enum E { A = f(E) } N.E;",
      format!(
        "(function(N) {{ (function(E) {{ E[E[\"A\"] = f(E)] = \"A\"; }})({}); N.E; }})",
        object("E")
      ),
    ),
    // Direct code can use it.
    (
      "export enum E { A = 1 } eval('E');",
      format!(
        "let E; (function(E) {{ E[E[\"A\"] = 1] = \"A\"; }})(E = {});",
        object("E")
      ),
    ),
    (
      "export enum E { A = 1 } export enum E { B = E.A } f(E);",
      format!(
        "(E = {}); (function(E) {{ E[E[\"B\"] = 1] = \"B\"; }})(E = N.E || (N.E = {{}})); f(E);",
        object("E")
      ),
    ),
    (
      "export namespace M { export const v = M; } f(M.v);",
      format!("let M; (function(M) {{ M.v = M; }})(M = {}); f(M.v);", object("M")),
    ),
    // The declaration of a class is a variable already.
    (
      "export class M {} export namespace M { export const v = 1; } f(M);",
      format!(
        "class M {{ }} N.M = M; (function(M) {{ M.v = 1; }})(M = {}); f(M);",
        object("M")
      ),
    ),
    (
      "f(() => M); namespace M { export const v = 1; } M.v;",
      "f(()=>M); let M; (function(M) { M.v = 1; })(M || (M = {})); M.v; })(N || (N = {}));".into(),
    ),
  ] {
    let code = format!("declare const f: any; namespace N {{ {code} }}");
    let js = transpile("a.ts", MediaType::TypeScript, &code, Default::default());
    let js = js.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(js.contains(&expected), "{expected}\n{code}\n{js}");
  }
  // Another declaration of the namespace has no such variable.
  let js = transpile(
    "a.ts",
    MediaType::TypeScript,
    "namespace N { export enum E { A = 1 } E; } namespace N { E.A; }",
    Default::default(),
  );
  assert!(js.contains("(function(N) {\n  N.E.A;\n})"), "{js}");
}

/// The code can see the name of a declaration, e.g. with `f.name` or `eval()`. So the generated names have to give way.
#[test]
fn test_names_of_declarations() {
  for (code, expected) in [
    // The parameter of the function around a namespace or an enum.
    (
      "namespace N { export class N {} export const a = { N }; }",
      "(function(N_1) { class N { } N_1.N = N; N_1.a = { N }; })(N || (N = {}));",
    ),
    (
      "namespace N { export const v = 1; function f(N) { return v; } f(2); }",
      "(function(N_1) { N_1.v = 1; function f(N) { return N_1.v; } f(2); })(N || (N = {}));",
    ),
    (
      "var N_1; namespace N { export function N() {} }",
      "(function(N_2) { function N() {} N_2.N = N; })(N || (N = {}));",
    ),
    (
      "enum E { A = 1, B = f(() => { class E {} return [E.name, A]; }) }",
      "(function(E_1) { E_1[E_1[\"A\"] = 1] = \"A\"; E_1[E_1[\"B\"] = f(()=>{ class E { } return [ E.name, E_1.A ]; })] = \"B\"; })(E || (E = {}));",
    ),
    // The code never uses both of them in the same place.
    (
      "enum E { A = f(() => { class E {} return E.name; }) }",
      "(function(E) { E[E[\"A\"] = f(()=>{ class E { } return E.name; })] = \"A\"; })(E || (E = {}));",
    ),
    (
      "namespace N { { let N = 1; f(N); } try {} catch (N) {} for (let N of []) f(N); export const v = [(N) => N, class N {}, function N() {}]; }",
      "(function(N) { { let N = 1; f(N); } try {} catch (N) {} for (let N of [])f(N); N.v = [ (N)=>N, class N { }, function N() {} ]; })",
    ),
    (
      "namespace N { export const v = 1; if (v) { var N = v; } }",
      "(function(N_1) { N_1.v = 1; if (N_1.v) { var N = N_1.v; } })",
    ),
    // The new name is no other one that the code could use.
    (
      "namespace N { export class N {} export const v = eval('N_1'); } globalThis.N_2 = 1;",
      "(function(N_3) { class N { } N_3.N = N; N_3.v = eval('N_1'); })",
    ),
    (
      "namespace N { export class N {} export const v = eval('N\\\\u005f1' + `(N_\\x32, 'N_' + 3)`); } globalThis['N' + '_4'] = 1;",
      "(function(N_3) { class N { }",
    ),
    (
      "namespace N { export class N {} } globalThis['N' + '_1'] = f(`N_\\x32`, eval('\"N_\\\\u0033\"')); f('N_' + 4, `N_${'5'}`);",
      "(function(N_6) { class N { }",
    ),
    (
      "namespace N { export const v = 1; export const w = v; }",
      "(function(N) { N.v = 1; N.w = N.v; })(N || (N = {}));",
    ),
    // A global with the same name in other code.
    (
      "declare const E: any; namespace N { enum E { A = 1 } eval('E'); } typeof E;",
      "(function(N) { let E; (function(E) { E[E[\"A\"] = 1] = \"A\"; })(E || (E = {})); eval('E'); })(N || (N = {})); typeof E;",
    ),
    (
      "f(C); { class C {} C.name; } for (let i = 0; i < 1; i++) g(i); typeof i;",
      "f(C); { class C { } C.name; }for(let i = 0; i < 1; i++)g(i); typeof i;",
    ),
    // SWC adds a number to one of two names, but not one that leads to another name of the source.
    (
      "declare const C1: any; function C() {} function f() { class C1 {} return C1.name; } typeof C1;",
      "function C() {} function f() { class C1 { } return C1.name; } typeof C1;",
    ),
    (
      "declare const N1: any; namespace N { const N1 = 1; eval('N1'); } typeof N1;",
      "(function(N) { const N1 = 1; eval('N1'); })(N || (N = {})); typeof N1;",
    ),
    // A second declaration cannot rely on the object of the first one.
    (
      "namespace N { export enum E { A = 1 } export enum E { B = 2 } }",
      "(function(E) { E[E[\"B\"] = 2] = \"B\"; })(N.E || (N.E = {}));",
    ),
  ] {
    let js = transpile("a.ts", MediaType::TypeScript, code, Default::default());
    let js = js.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(js.contains(expected), "{code}\n{js}");
  }
}

#[test]
fn test_nested_namespaces_keep_protected_properties() {
  let run = |code: &str| transpile("a.ts", MediaType::TypeScript, code, Default::default());
  // An existing property gets an ordinary assignment, which fails if it is read-only. Only a missing one is defined.
  for child in ["namespace x {export const y = 1}", "enum x {y}"] {
    let js = run(&format!(
      "namespace F {{export const a = 1}} namespace F {{export {child}}}"
    ));
    assert!(
      js.contains(
        "(Object.getOwnPropertyDescriptor(F, \"x\") && F.x) || (Object.getOwnPropertyDescriptor(F, \"x\") ? F.x = {} : Object.defineProperty(F, \"x\", {"
      ),
      "{js}"
    );
  }
  let js = run("class F {} namespace F {export namespace name {export const y = 1}}");
  assert!(
    js.contains("(Object.getOwnPropertyDescriptor(F, \"name\") && F.name) || (_exports.name = {})"),
    "{js}"
  );
  // SWC renames the function, because the code around it uses `module`.
  for (declaration, comment) in [("function module() {}", ""), ("class module {}", "/* a */ ")] {
    let code = format!(
      "namespace N {{export {} export namespace module {{export const name = 1}}}} export = N;",
      declaration.replace("module", &format!("{comment}module"))
    );
    let options = TranspileOptions {
      module_kind: Some(ModuleKind::Cjs),
      ..Default::default()
    };
    let js = transpile("a.ts", MediaType::TypeScript, &code, options);
    assert!(
      js.contains("module1") && js.contains("Object.setPrototypeOf(own, null).value !== \"module1\""),
      "{js}"
    );
  }
  // The values that a class or a function has at first.
  for (declaration, length) in [
    ("function F() {}", 0),
    ("function F(this: any, a, b?, c = 1, d) {}", 2),
    ("function F(a: 1); function F(a: 2, b); function F(a, ...b) {}", 1),
    ("class F {}", 0),
    ("class F extends B {constructor(private a, public b = 1) {super()}}", 1),
    (
      "class F {constructor(a); constructor(a, b); constructor(a, b, c?) {}}",
      3,
    ),
    ("export default function F(a) {}", 1),
    ("export default class F {constructor(a) {}}", 1),
  ] {
    let js = run(&format!(
      "{declaration} namespace F {{export const length = 9}} export {{}}"
    ));
    assert!(
      js.contains(&format!("Object.setPrototypeOf(own, null).value !== {length} ||")),
      "{js}"
    );
  }
}

#[test]
fn test_aliases_with_direct_eval() {
  let run = |code: &str| {
    let code = format!("namespace K {{export const b = 1}} {code}");
    transpile("a.ts", MediaType::TypeScript, &code, Default::default())
  };
  for code in [
    "const a = eval('k'); import k = K.b; export = [a, k];",
    "const a = (eval)('k'); import k = K.b; export = [a, k];",
    "const a = (eval as any)('k'); import k = K.b; export = [a, k];",
    "const a = eval('f()'); function f() {return k} import k = K.b; export = [a, k];",
    "namespace N {export const a = eval('k'); import k = K.b; export const c = k}",
  ] {
    let js = run(code);
    assert!(js.contains("var k = K.b;"), "{js}");
  }
  for code in [
    "const a = (0, eval)('k'); import k = K.b; export = [a, k];",
    "const a = globalThis.eval('k'); import k = K.b; export = [a, k];",
    "const a = eval?.('k'); import k = K.b; export = [a, k];",
  ] {
    let js = run(code);
    assert!(js.contains("const k = K.b;"), "{js}");
  }
  // The code of a module is strict.
  let js = run("function eval(v: any) {} const a = eval('k'); import k = K.b; export = [a, k];");
  assert!(js.contains("not allowed in strict mode"), "{js}");
}

#[test]
fn test_dynamic_import_arguments() {
  let run = |factory: &str, code: &str| {
    let options = TranspileOptions {
      jsx: Some(JsxRuntime::Classic(JsxClassicOptions {
        factory: factory.into(),
        ..Default::default()
      })),
      ..Default::default()
    };
    transpile("a.tsx", MediaType::Tsx, code, options)
  };
  for factory in [
    "import(...a)",
    "import('x', ...a)",
    "f(import(...a))",
    "import('x', {}, 1)",
  ] {
    let js = run(factory, "<C/>;");
    assert!(js.starts_with("error: Invalid JSX factory option."), "{js}");
  }
  for factory in ["import('x')", "import('x', {})", "f(...a)"] {
    let js = run(factory, "<C/>;");
    assert!(js.contains("(C, null)"), "{js}");
  }
  let js = run("h", "const a = ['x'];\nimport(...a);");
  assert!(
    js.contains("import() takes one or two arguments, and none of them can be a spread element")
      && js.ends_with("at file:///a.tsx:2:8"),
    "{js}"
  );
  // Erased code does not matter.
  let js = run(
    "h",
    "type T = typeof import('x'); declare const a: any; f(...a); import('x');",
  );
  assert!(js.contains("import('x');"), "{js}");
}

#[test]
fn test_recovered_expressions() {
  for (name, media_type) in [("a.js", MediaType::JavaScript), ("a.ts", MediaType::TypeScript)] {
    for (code, position) in [("!();", "1:2"), ("const a = 1;\ntypeof ();", "2:8")] {
      let js = transpile(name, media_type, code, Default::default());
      assert!(
        js.contains("Parenthesized expression cannot be empty")
          && js.ends_with(&format!("at file:///{name}:{position}")),
        "{js}"
      );
    }
  }
  let js = transpile("a.ts", MediaType::TypeScript, "f<string>!();", Default::default());
  assert!(js.starts_with("error:") && !js.contains("<invalid>"), "{js}");
  // Parsing alone recovers.
  let params = ParseParams::new(
    ModuleSpecifier::parse("file:///a.js").unwrap(),
    "!();".into(),
    MediaType::JavaScript,
  );
  assert!(parse(params, ParseMode::Program, |program, _| program).is_ok());
}

#[test]
fn test_scripts_with_jsx_runtime_import() {
  let run = |code: &str, jsx: Option<JsxRuntime>, module_kind| {
    let options = TranspileOptions {
      jsx,
      module_kind,
      ..Default::default()
    };
    transpile("a.jsx", MediaType::Jsx, &format!("{code}\nconst view = <C/>;"), options)
  };
  let automatic = || Some(JsxRuntime::Automatic(Default::default()));
  for (code, message, position) in [
    ("function f() { return await() }", "The name 'await'", "1:23"),
    ("var o = { await };", "The name 'await'", "1:11"),
    ("var static = 1;", "The name 'static'", "1:5"),
    ("yield: 1;", "The name 'yield'", "1:1"),
    ("function f(a, a) {}", "Another parameter 'a'", "1:15"),
    ("with (o) { f() }", "A 'with' statement", "1:1"),
    ("var x; delete (x);", "Deleting a variable", "1:8"),
    ("eval = 1;", "Another value for 'eval'", "1:1"),
    ("function f() { arguments++ }", "Another value for 'arguments'", "1:16"),
    ("[eval] = [1];", "Another value for 'eval'", "1:2"),
    ("l: function f() {}", "A label of a function", "1:13"),
    (
      "{ function f() {} function f() {} }",
      "Another declaration of 'f'",
      "1:28",
    ),
    ("var f; function f() {}", "Another declaration of 'f'", "1:17"),
    ("for (var i = 0 in o) ;", "An initial value in a for-in loop", "1:14"),
    ("var s = '\\8';", "An octal escape sequence", "1:9"),
    ("var s = '\\08';", "An octal escape sequence", "1:9"),
    ("var s = '\\09';", "An octal escape sequence", "1:9"),
  ] {
    for jsx in [automatic(), precompile(&[], &[], None).jsx] {
      let js = run(code, jsx.clone(), None);
      assert!(
        js.starts_with(&format!("error: SyntaxError: {message}"))
          && js.ends_with(&format!("at file:///a.jsx:{position}")),
        "{js}"
      );
      // A script allows them.
      let js = run(code, jsx, Some(ModuleKind::Cjs));
      assert!(js.contains("require("), "{js}");
    }
    let js = run(code, Some(JsxRuntime::Classic(Default::default())), None);
    assert!(!js.starts_with("error:"), "{js}");
  }
  for code in [
    "const o = { await: 1, static: 2 }; o.await;",
    "function f() { var f; function g() {} function g() {} return arguments }",
    "await (async () => {})();",
    "var x = {}; delete x.y; eval('1');",
    "try {} catch (e) { var e; }",
    "var s = '\\\\8 \\0 \\0a';",
  ] {
    let js = run(code, automatic(), None);
    assert!(js.contains("import { jsx as _jsx }"), "{js}");
  }
}

/// The decorators of a class can create the next one before the first one is complete.
#[test]
fn test_legacy_decorators_in_repeated_code() {
  for (code, expected) in [
    // The value of a field and the default value of a parameter have no variables of their own.
    ("class A { x = class { @d m() {} }; }", 1),
    ("class A { accessor x = class { @d m() {} }; }", 1),
    ("class A { #x = [class { @d m() {} }]; }", 1),
    ("class A { constructor(a = @d class {}) {} }", 1),
    ("function f({ a = class { @d [k]() {} } }) {}", 1),
    ("const f = (a = class { @d m() {} }) => a;", 1),
    ("class A { x = () => class { @d m() {} }; }", 0),
    ("class A { static x = class { @d m() {} }; }", 0),
    ("function f() { return class { @d m() {} }; }", 0),
  ] {
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: false },
      ..Default::default()
    };
    let js = transpile("a.ts", MediaType::TypeScript, code, options);
    assert_eq!(expected, js.matches("return _class;\n").count(), "{code}\n{js}");
  }
}

/// A tool that renames properties has to rename the key in the call, too, but only the one of the same member.
#[test]
fn test_legacy_decorators_with_annotated_keys() {
  for (member, key) in [
    ("@d /*@__KEY__*/ ['a']() {}", "/*@__KEY__*/ 'a'"),
    ("@d /*@__KEY__*/ [('a')]() {}", "/*@__KEY__*/ 'a'"),
    ("@d /*@__KEY__*/ ['a' as const]() {}", "/*@__KEY__*/ 'a'"),
    ("@d [/*@__KEY__*/ 'a']() {}", "/*@__KEY__*/ 'a'"),
    ("@d /*@__KEY__*/ 'a'() {} 'a' = 1", "/*@__KEY__*/ 'a'"),
    ("@d 'a'() {} static /*@__KEY__*/ 'a' = 1", "'a'"),
    ("@d /*@__MANGLE_PROP__*/ a() {}", "/*@__KEY__*/ \"a\""),
    // Nothing is left of these members.
    ("@d declare /*@__KEY__*/ 'a': string", "/*@__KEY__*/ 'a'"),
    ("@d abstract /*@__KEY__*/ 'a': string", "/*@__KEY__*/ 'a'"),
    ("@d abstract accessor /*@__KEY__*/ 'a': string", "/*@__KEY__*/ 'a'"),
    // Tools can rename these names without an annotation.
    ("@d _a() {}", "/*@__KEY__*/ \"_a\""),
    ("@d a_ = 1", "/*@__KEY__*/ \"a_\""),
    ("@d '_a'() {}", "'_a'"),
    ("@d a() {}", "\"a\""),
  ] {
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: false },
      ..Default::default()
    };
    let params = ParseParams::new(
      ModuleSpecifier::parse("file:///a.ts").unwrap(),
      format!("abstract class C {{ {member} }}"),
      MediaType::TypeScript,
    );
    let emit = EmitOptions {
      source_map: SourceMapOption::None,
      inline_sources: false,
      remove_comments: false,
    };
    let parsed = parse(params, ParseMode::Program, |program, _| program).unwrap();
    let js = parsed.transpile(&options, &emit).unwrap().text;
    assert!(js.contains(&format!("], C.prototype, {key}, ")), "{member}\n{js}");
  }
}

/// TypeScript looks for a type and for a value with the same name separately, at the position of the class.
#[test]
fn test_legacy_decorator_metadata_with_hidden_names() {
  for (code, expected) in [
    ("function f() { class C { @d a: Date; } const Date = 1; }", "Object"),
    ("function f(Date) { class C { @d a: Date; } }", "Object"),
    ("function f() { { const Date = 1; } class C { @d a: Date; } }", "Date"),
    ("class X {} function f(X: number) { class C { @d a: X; } }", "Object"),
    (
      "class X {} function f() { enum X { a } class C { @d a: X; } }",
      "Number",
    ),
    (
      "namespace N { export type S = string } function f(N) { class C { @d a: N.S; } }",
      "String",
    ),
    (
      "namespace N { export class X {} } function f(N) { class C { @d a: N.X; } }",
      "Object",
    ),
    (
      "class B { constructor() { type A = string; class C { @d a: A; } const A = 0; } }",
      "String",
    ),
    (
      "class B { static { type A = string; class C { @d a: A; } const A = 0; } }",
      "String",
    ),
    (
      "class C { @d a: A; } type A = InstanceType<typeof A>; const A = class {};",
      "A",
    ),
    ("class C { @d a: A; } interface A {} const A = 1;", "Object"),
    ("class C { @d a: A; } interface A {} const A = new Date();", "Object"),
    ("class C { @d a: A; } interface A {} const A: unknown = 1;", "Object"),
    ("interface A {} const A = Date.now; class C { @d a: A; }", "Object"),
    ("interface A {} const A = Date; class C { @d a: A; }", "A"),
    // The declarations of a type and of a value only belong together in the same scope.
    (
      "{ type A = number; class C { @d a: A; } } const A = class {};",
      "Number",
    ),
    ("{ type A = number; const A = class {}; class C { @d a: A; } }", "A"),
    (
      "function f() { interface A {} { var A = class {}; } class C { @d a: A; } }",
      "A",
    ),
    (
      "function f() { { interface A {} var A = class {}; class C { @d a: A; } } }",
      "Object",
    ),
    ("function f(A: any) { interface A {} class C { @d a: A; } }", "Object"),
    // The parameters do not see the declarations of the body.
    (
      "class A {} function f(a = () => { class C { @d a: A; } }) { type A = number; }",
      "A",
    ),
    (
      "class A {} const f = (a = () => { class C { @d a: A; } }) => { const A = 1; };",
      "A",
    ),
    (
      "class A {} class B { constructor(a = () => { class C { @d a: A; } }) { type A = number; } }",
      "A",
    ),
    (
      "class A {} function f(a = 1) { type A = number; class C { @d a: A; } }",
      "Number",
    ),
    // A namespace can export a type and a value with the same name.
    (
      "namespace N { export class A {} export interface A { a: 1 } } class C { @d a: N.A; }",
      "N.A",
    ),
    (
      "namespace N { export const A = class {}; export type A = string; } class C { @d a: N.A; }",
      "N.A",
    ),
    (
      "namespace N { export const A = 1; export type A = string; } class C { @d a: N.A; }",
      "String",
    ),
    (
      "namespace N { export const A = class {}; export type A = string; } import B = N.A; class C { @d a: B; }",
      "B",
    ),
    (
      "namespace N { export const A = class {}; export type A = string; } namespace N { class C { @d a: A; } }",
      "N.A",
    ),
    (
      "namespace N { export type A = string; } namespace N { const A = class {}; class C { @d a: A; } }",
      "String",
    ),
    ("class C { @d a: A; } interface A {} function A() {}", "Object"),
    // The name of the constructor stays free for the program.
    (
      "function f() { const Promise = 1; class C { @d async m() {} } }",
      "Function",
    ),
  ] {
    let js = legacy_metadata(code);
    let expected = format!("  _ts_metadata(\"design:type\", {expected})");
    assert!(js.contains(&expected), "{code} {expected}\n{js}");
    assert!(!js.contains("X1") && !js.contains("Promise1"), "{js}");
  }
  let js = legacy_metadata("function f() { const Promise = 1, globalThis = 2; class C { @d async m() {} } }");
  assert!(
    js.contains("\"design:returntype\", (async ()=>{})().constructor)"),
    "{js}"
  );
}

/// A name without a surely known value is read once, and its value can be missing. The getter of a global object can fail,
/// which the program has to know, but the variable of the program itself only fails before it has a value.
#[test]
fn test_legacy_decorator_metadata_of_uncertain_names() {
  for (code, expected) in [
    ("class C { @d a: X; }", r#"_readName(()=>X, "X")"#),
    ("class C { @d a: M.X.Y; }", r#"_readName(()=>M, "M")?.X?.Y"#),
    (
      "declare namespace M { class X {} } class C { @d a: M.X; }",
      r#"_readName(()=>M, "M")?.X"#,
    ),
    ("declare class X {} class C { @d a: X; }", r#"_readName(()=>X, "X")"#),
    // Not each JavaScript engine has this one.
    (
      "class C { @d a: SharedArrayBuffer; }",
      r#"_readName(()=>SharedArrayBuffer, "SharedArrayBuffer")"#,
    ),
    // The variable has no value yet, and only the other file knows whether it creates objects.
    (
      "import { f } from 'f'; class C { @d a: X; } interface X {} const X = f();",
      "_readLocal(()=>X)",
    ),
    ("import * as M from 'm'; class C { @d a: M.X; }", "M?.X"),
  ] {
    let js = legacy_metadata(code);
    let expected = format!("_ts_metadata(\"design:type\", _constructorOf({expected}))");
    assert!(js.contains(&expected), "{code} {expected}\n{js}");
    assert!(js.contains("function _constructorOf(value) {\n"), "{js}");
    let has_reader = js.contains("function _readName(read, globalName) {\n");
    assert_eq!(expected.contains("_readName"), has_reader, "{js}");
  }
}

/// The metadata uses a value with the name of a type if TypeScript has one table for both of them: the one of a function, a
/// block or a loop, or the exports that all declarations of a namespace share.
#[test]
fn test_legacy_decorator_metadata_with_tables_of_names() {
  let class = "class C { @d p!: X; }";
  for (code, expected) in [
    // `var` belongs to the function around a loop, and other variables to the loop.
    (format!("type X = string; for (var X of [Date]) {{ {class} }}"), "X"),
    (
      format!("type X = string; for (let X of [Date]) {{ {class} }}"),
      "String",
    ),
    (
      format!("function f() {{ type X = string; for (var X = () => {{}}; ;) break; {class} }}"),
      "String",
    ),
    (
      format!("function f() {{ type X = string; for (var X = Date; ;) break; {class} }}"),
      "X",
    ),
    (
      format!("function f() {{ type X = string; for (var X in {{}}) ; {class} }}"),
      "String",
    ),
    // Each declaration of a namespace has the exports of the other ones.
    (
      format!(
        "namespace A {{ export class X {{}} }} namespace A {{ export interface X {{ n: 1 }} }} namespace A {{ {class} }}"
      ),
      "A.X",
    ),
    (
      format!(
        "namespace A {{ export interface X {{ n: 1 }} }} namespace A {{ export class X {{}} }} namespace A {{ {class} }}"
      ),
      "A.X",
    ),
    (
      format!("namespace A {{ export type X = string }} namespace A {{ export const X = Date; {class} }}"),
      "A.X",
    ),
    (
      format!("namespace A {{ export const X = Date }} namespace A {{ export type X = string; {class} }}"),
      "A.X",
    ),
    (
      format!("namespace A {{ export type X = string }} namespace A {{ const X = Date; {class} }}"),
      "String",
    ),
    // `namespace M.N {}` is `namespace M { export namespace N {} }`.
    (
      "namespace M.N { export class X {} } namespace M { class C { @d p!: N.X; } }".into(),
      "M.N.X",
    ),
    (
      format!("namespace M {{ export type X = string; export const X = Date }} namespace M.N {{ {class} }}"),
      "M.X",
    ),
    (
      format!(
        "namespace M.N {{ export type X = string }} namespace M {{ export namespace N {{ export const X = Date; {class} }} }}"
      ),
      "N.X",
    ),
    (
      "namespace M.N { export type X = string } namespace M { class C { @d p!: N.X; } }".into(),
      "String",
    ),
    // A type parameter shares the table of its function.
    (
      format!("function f<X extends string>(X: DateConstructor) {{ {class} }}"),
      "X",
    ),
    (
      format!("function f<X extends string>() {{ const X = Date; {class} }}"),
      "X",
    ),
    (
      format!("function f<X extends string>(X: number) {{ {class} }}"),
      "String",
    ),
    (
      format!("function f<X extends string>() {{ {{ const X = Date; {class} }} }}"),
      "String",
    ),
    (
      format!("const f = <X extends string>() => {{ {{ type X = number; {class} }} }};"),
      "Number",
    ),
    // The function around the class declares what the variable depends on.
    (
      format!("function f() {{ type X = string; function g() {{ return () => {{}} }} const X = g(); {class} }}"),
      "String",
    ),
    (
      format!(
        "function f() {{ type X = string; function g(): DateConstructor {{ return Date }} const X = g(); {class} }}"
      ),
      "X",
    ),
    (
      format!("class A {{ static {{ type X = string; var X = Date; {class} }} }}"),
      "X",
    ),
    // Not every function creates objects.
    (
      format!("interface X {{}} {class} const X: ClassDecorator = () => {{}};"),
      "Object",
    ),
    (
      format!("interface X {{}} {class} const X: DateConstructor = Date;"),
      "X",
    ),
    (
      format!("type X = string; const X = Array.prototype.map; {class}"),
      "String",
    ),
    (format!("type X = string; const X = Promise.resolve; {class}"), "String"),
    (format!("type X = string; const X = Promise; {class}"), "X"),
  ] {
    let js = legacy_metadata(&code);
    let expected = format!("  _ts_metadata(\"design:type\", {expected})");
    assert!(js.contains(&expected), "{code} {expected}\n{js}");
  }
}

/// TypeScript distinguishes a direct reference to a global from an alias and a script interface from a module-local one.
#[test]
fn test_legacy_decorator_metadata_of_constructor_bindings() {
  for (params, target, expected) in [
    ("x=1,y=this", "D", "Number"),
    ("x=1,y=()=>this", "()=>D", "Number"),
    ("{p,...r}={p:1,q:1},y=r.q", "number", "String"),
    ("{p,...r}={p:1,q:1},y=r.q", "string", "Number"),
    ("x=1,y=async()=>x", "()=>Promise<number>", "String"),
    ("x=1,y=function*(){yield x}", "()=>number", "Number"),
    ("x=1,y=()=>x", "()=>number", "String"),
    ("x=1,y=function(){return x}", "()=>number", "String"),
    ("x=1,y=(a=x)=>a", "()=>number", "String"),
    ("{p}={p:1},y=p", "number", "String"),
    ("[p]=[1],y=p", "number", "String"),
    ("{q:p}={q:1},y=p", "number", "String"),
    ("{p=1}:{p?:number}={},y=p", "number", "String"),
    ("x=1,y=this.value", "number", "String"),
    ("x=1,y=this.value", "string", "Number"),
    ("x=1,y=()=>this.value", "()=>number", "String"),
    (
      "x=1,y=function(this:{value:string}){return this.value}",
      "()=>number",
      "Number",
    ),
    ("x:number|undefined=1,y=x+1", "number", "String"),
    ("x:number|undefined=1,y=x+1", "string", "Number"),
  ] {
    let code = format!(
      "const p='outer'; class D {{value=1;constructor({params}){{}}}} type T=typeof D extends new(x:any,y:{target})=>any ? string:number; class C {{@d p!:T}}"
    );
    let js = legacy_metadata(&code);
    assert!(
      js.contains(&format!(r#"_ts_metadata("design:type", {expected})"#)),
      "{code}\n{js}"
    );
  }
}

#[test]
fn test_legacy_decorator_metadata_of_global_types() {
  for (declarations, ty, expected) in [
    (
      "namespace N {export import G=globalThis}",
      "N.G.DateConstructor",
      "Function",
    ),
    (
      "namespace N {export import G=globalThis}",
      "N.G.Intl.RelativeTimeFormatStyle",
      "String",
    ),
    (
      "namespace N {export import G=globalThis}",
      "N.G.ReadonlyArray<number>",
      "Array",
    ),
    (
      "namespace Intl {export const k=1} export {}; import X=globalThis.Intl.NumberFormatPartTypes;",
      "X",
      "String",
    ),
    (
      "declare namespace Intl {type T=string} export {}; import X=globalThis.Intl.RelativeTimeFormatUnit;",
      "X",
      "String",
    ),
    ("declare namespace Intl {type T=number} export {};", "Intl.T", "Number"),
    (
      "declare namespace Array {type T=string} type X=Array<number>;",
      "X",
      "Array",
    ),
    (
      "declare namespace DateConstructor {type T=string} type X=DateConstructor;",
      "X",
      "Function",
    ),
    (
      "declare global{namespace Reflect{type ownKeys=string}} import V=globalThis.Reflect.ownKeys; export {};",
      "V",
      "String",
    ),
    (
      "declare global{namespace Date{type K=string}} import V=globalThis.Date.K; export {};",
      "V",
      "String",
    ),
    (
      "declare namespace Intl{interface Collator{extra:number}} import G=globalThis; type T='extra' extends keyof InstanceType<typeof Intl.Collator>?string:number;",
      "T",
      "String",
    ),
    (
      "var a=1; import G=globalThis; type T='a' extends keyof typeof globalThis?string:number;",
      "T",
      "String",
    ),
    (
      "var a=1; import G=globalThis; export {}; type T='a' extends keyof typeof globalThis?string:number;",
      "T",
      "Number",
    ),
    (
      "namespace N {export const x=1} type T='N' extends keyof typeof globalThis ? string : number;",
      "T",
      "String",
    ),
    (
      "if (true) {var x=42} type T=typeof globalThis.x extends number ? string : number;",
      "T",
      "String",
    ),
    (
      "for(var x=0;x<1;x++){} type T='x' extends keyof typeof globalThis ? string : number;",
      "T",
      "String",
    ),
    (
      "if (true) {var {x}={x:42}} type T='x' extends keyof typeof globalThis ? string : number;",
      "T",
      "String",
    ),
    (
      "if (true) {let x=42} type T='x' extends keyof typeof globalThis ? string : number;",
      "T",
      "Number",
    ),
    (
      "function f(){var x=42} type T='x' extends keyof typeof globalThis ? string : number;",
      "T",
      "Number",
    ),
    ("interface Date {extra:1}", "globalThis.Date", "Function"),
    (
      "interface Promise<T> {extra:T}",
      "globalThis.Promise<string>",
      "globalThis.Promise",
    ),
    ("interface Array<T> {extra:T}", "globalThis.Array<number>", "Function"),
    (
      "interface Array<T> {extra:T} type T=globalThis.Array<number>;",
      "T",
      "Array",
    ),
    (
      "namespace N {export const enum E {A=42}} type T='N' extends keyof typeof globalThis ? string:number;",
      "T",
      "String",
    ),
    ("declare namespace Date {type T=string}", "globalThis.Date", "Function"),
    (
      "declare namespace Number {type T=string}",
      "globalThis.Number",
      "Function",
    ),
    (
      "declare namespace SymbolConstructor {type T=string}",
      "SymbolConstructor",
      "Function",
    ),
    ("declare namespace BigInt {type T=string}", "BigInt", "Object"),
    ("import G=globalThis;", "G.DateConstructor", "Function"),
    ("import G=globalThis;", "G.ClassDecorator", "Function"),
    ("import G=globalThis; type T=G.Array<number>;", "T", "Array"),
    ("import G=globalThis;", "G.ReadonlyArray<number>", "Array"),
    ("import G=globalThis;", "G.Symbol", "Object"),
    ("import X=globalThis.Symbol;", "X", "Object"),
    ("import X=globalThis.BigInt;", "X", "Object"),
    ("import X=globalThis.Date;", "X", "X"),
    ("import X=globalThis.Intl.NumberFormat;", "X", "X"),
    ("import X=globalThis.Intl.Collator;", "X", "X"),
    ("import I=Intl;", "I.NumberFormatPartTypes", "String"),
    ("import I=Intl;", "I.NumberFormatConstructor", "Function"),
    ("import G=globalThis;", "G.Intl.PluralRuleType", "String"),
    (
      "import I=Intl; type T='x' extends keyof I.Collator ? string:number;",
      "T",
      "Number",
    ),
    (
      "declare namespace Intl {interface Collator {extra:42}}",
      "Intl.Collator",
      "Intl.Collator",
    ),
    ("declare namespace Intl {type X=42}", "Intl.Collator", "Intl.Collator"),
    (
      "declare namespace Intl {interface Segmenter {extra:42}}",
      "Intl.Segmenter",
      "Intl.Segmenter",
    ),
    ("type T=Intl.DateTimeRangeFormatPart['value'];", "T", "String"),
    ("type T=Intl.DateTimeRangeFormatPart['type'];", "T", "String"),
    (
      "interface N extends Intl.DateTimeFormatPart{} type T='type' extends keyof N ? string:number;",
      "T",
      "String",
    ),
    ("class X {}", "globalThis.X", "Function"),
    ("class X {}", "X", "X"),
    ("namespace N { export class X {} }", "globalThis.N.X", "Function"),
    ("", "globalThis.Intl.DateTimeFormat", "Function"),
    ("type T=Intl.PluralRuleType;", "T", "String"),
    ("", "Intl.NumberFormatPartTypes", "String"),
    ("", "Intl.LDMLPluralRule", "String"),
    ("", "Intl.RelativeTimeFormatUnit", "String"),
    (
      "type X=string; const X=new Intl.Collator().resolvedOptions;",
      "X",
      "String",
    ),
    (
      "type X=string; const X=new Intl.DateTimeFormat().resolvedOptions;",
      "X",
      "String",
    ),
    ("type X=string; const X=class {};", "X", "X"),
    ("", "globalThis.Date", "Function"),
    ("", "globalThis.DateConstructor", "Function"),
    ("", "globalThis.Symbol", "Object"),
    ("type T = globalThis.Date;", "T", "Object"),
    ("type T = globalThis.Array<number>;", "T", "Array"),
    ("type T = globalThis.ReturnType<Date['toISOString']>;", "T", "String"),
    ("interface Date {extra:string}", "Date", "Date"),
    ("interface Date {extra:string} export {};", "Date", "Object"),
    (
      "interface Date {x:1} type T = ReturnType<Date['getTime']>;",
      "T",
      "Number",
    ),
    (
      "namespace globalThis {export type Date = string}",
      "globalThis.Date",
      "String",
    ),
  ] {
    let code = format!("{declarations} class C {{ @d p!: {ty}; }}");
    let js = legacy_metadata(&code);
    assert!(
      js.contains(&format!(r#"_ts_metadata("design:type", {expected})"#)),
      "{code}\n{js}"
    );
  }
}

#[test]
fn test_legacy_decorator_metadata_of_inferred_and_open_types() {
  let receiver = "class D {v=1; constructor(y=this,z=this.v) {}} type Y=ConstructorParameters<typeof D>[0];";
  let next = "declare function h(): Generator<string,number,boolean>;";
  for (declarations, ty, expected) in [
    // TypeScript keeps conditions on `this` open, and they have no constructor.
    (receiver, "Y extends D|undefined ? string : number", "Object"),
    (receiver, "D extends Y ? string : number", "Object"),
    (receiver, "Y extends string ? string : number", "Object"),
    (receiver, "NonNullable<Y> extends D ? string : number", "Object"),
    (
      receiver,
      "ConstructorParameters<typeof D>[1] extends number|undefined ? string : number",
      "Object",
    ),
    (
      "",
      "((x:number)=>string) extends ((x:infer V)=>any) ? V : never",
      "Number",
    ),
    (
      "",
      "((x:number,y:string)=>boolean) extends ((...args:infer V)=>any) ? V : never",
      "Array",
    ),
    (
      "",
      "((x?:number)=>string) extends ((x:infer V)=>any) ? V : never",
      "Object",
    ),
    (
      "",
      "Map<number,string> extends Map<infer V,string> ? V : never",
      "Number",
    ),
    (
      "",
      "AsyncGenerator<number,string,boolean> extends AsyncGenerator<number,string,infer V> ? V : never",
      "Boolean",
    ),
    (
      "interface Box<T> {v:T}",
      "Box<string> extends Box<infer V> ? V : never",
      "String",
    ),
    ("", "[string,number] extends [infer V,...any] ? V : never", "String"),
    ("", "['x',1] extends ['x',...infer V] ? V : never", "Array"),
    ("", "'hello' extends `he${infer V}` ? V : never", "String"),
    (
      "function* g() {let x:number; x=yield 1}",
      "Parameters<ReturnType<typeof g>['next']> extends []|[number] ? string : number",
      "String",
    ),
    (
      next,
      "ReturnType<typeof h>['next'] extends (...x:infer V)=>any ? V : never",
      "Object",
    ),
    // An assignment changes the type of a variable in code without a function, too.
    ("let a:string|number=1; type A=typeof a;", "A", "Number"),
  ] {
    let js = legacy_metadata(&format!("{declarations} type T={ty}; class C {{@d p!:T}}"));
    assert!(
      js.contains(&format!(r#"_ts_metadata("design:type", {expected})"#)),
      "{declarations} {ty}\n{js}"
    );
  }
}

/// The metadata has the types that conditions and calls leave.
#[test]
fn test_legacy_decorator_metadata_of_narrowed_and_called_types() {
  for (declarations, ty, expected) in [
    (
      r#"function first<K extends string>(p: K | K[]): K { return p as K } const r = first(["a"]);"#,
      r#"typeof r extends "a" ? string : Date"#,
      "String",
    ),
    (
      r#"function tuple<T extends any[]>(p: [...T]): T { return p } const r = tuple(["a", 1]);"#,
      r#"(typeof r)["length"] extends 2 ? (typeof r)[1] : Date"#,
      "Number",
    ),
    (
      r#"function id<K extends string>(k: K) { return `${k}Id` as const } const r = id("user");"#,
      r#"{ userId: Date }[typeof r extends "userId" ? "userId" : never]"#,
      "Object",
    ),
    (
      r#"class R<T> { constructor(private v: T) {} } class U extends R<string> {}"#,
      "U extends R<infer I> ? I : Date",
      "String",
    ),
    (
      "",
      r#""-Infinity" extends `${infer N extends number}` ? N : string"#,
      "String",
    ),
    (
      r#"interface O { name: string } function f(a: string | O) { return typeof a !== "object" ? a : a.name }"#,
      "ReturnType<typeof f>",
      "String",
    ),
    (
      "function f(a: string | string[]) { return Array.isArray(a) ? a : [a] }",
      "ReturnType<typeof f>",
      "Array",
    ),
    (
      "type R = { ok: true, v: string } | { ok: false, v: Error }; function f({ ok, v }: R) { if (ok) return v; throw v }",
      "ReturnType<typeof f>",
      "String",
    ),
    (
      r#"type S = { t: "a", v: string } | { t: "b", v: Date }; function f(s?: S) { return s?.t === "a" ? s.v : "" }"#,
      "ReturnType<typeof f>",
      "String",
    ),
    (
      "function is(v: unknown): v is string { return true } function f(v: any) { return is(v) ? v : v }",
      "ReturnType<typeof f>",
      "Object",
    ),
    (
      "interface D { b: 1 } interface N { name: string } function is(v: object): v is N { return true } function f(v: D) { if (is(v)) return v; throw v }",
      r#"ReturnType<typeof f>["name"]"#,
      "String",
    ),
    (
      "type R = { error: null, v: string } | { error: Error, v: null }; function f(r: R) { return r.error === null ? r.v : \"\" }",
      "ReturnType<typeof f>",
      "String",
    ),
    (
      "type R = { size: string, v: 1 } | { size?: number, v: string }; function f(r: R) { if (r.size == null) return r.v; throw r }",
      "ReturnType<typeof f>",
      "Object",
    ),
    (
      "interface H { exit(code: number): never } declare const h: H; function f(v: string | null) { if (v === null) h.exit(1); return v }",
      "ReturnType<typeof f>",
      "String",
    ),
    (
      "const m: Record<string, string | undefined> = {}; function f(i: string) { if (m[i] === undefined) throw i; return m[i] }",
      "ReturnType<typeof f>",
      "String",
    ),
    (
      "const run = <T>(f: () => T) => f(); const r = run(() => Math.random() > 2 ? \"a\" : \"b\");",
      "typeof r",
      "String",
    ),
    (
      "async function load<T>(v: T) { return v } const r = load(\"a\");",
      "Awaited<typeof r>",
      "String",
    ),
    (
      "function box<T>(v: T) { return { v } } const r = box(1);",
      r#"(typeof r)["v"]"#,
      "Number",
    ),
    ("let n = 5n; const r = n *= 2n;", "typeof r", "BigInt"),
    (
      "function f() { const l = []; l.push(\"\"); return l[0] }",
      "ReturnType<typeof f>",
      "String",
    ),
    (
      "class K { private v: string | null = null; get() { if (this.v === null) this.v = \"\"; return this.v } }",
      r#"ReturnType<K["get"]>"#,
      "String",
    ),
    (
      "function f(v: Date | number) { return typeof v === \"number\" ? v : v.getTime() }",
      "ReturnType<typeof f>",
      "Number",
    ),
    (
      "function f(e: unknown) { return e instanceof Error ? e.message : String(e) }",
      "ReturnType<typeof f>",
      "String",
    ),
    (
      "class U { name; constructor() { this.name = \"a\" } }",
      r#"U["name"]"#,
      "String",
    ),
  ] {
    let js = legacy_metadata(&format!("{declarations} type T={ty}; class C {{@d p!:T}}"));
    assert!(
      js.contains(&format!(r#"_ts_metadata("design:type", {expected})"#)),
      "{declarations} {ty}\n{js}"
    );
  }
}

#[test]
fn test_legacy_decorator_metadata_of_inherited_and_default_parameters() {
  let base = "class A<T> {constructor(x:T){}} class D<U extends number> extends A<U> {}";
  for (declarations, condition, expected) in [
    (base, "typeof D extends new(x:unknown)=>any", "Number"),
    (
      "class D{constructor({p}={p:1},y=p){}}",
      "ConstructorParameters<typeof D> extends [any?,number?]",
      "String",
    ),
    (
      "class D{value='x';constructor(x=1,y=this.value){}}",
      "typeof D extends new(x:any,y:string)=>any",
      "String",
    ),
    (
      "class D{constructor(x:number|undefined=1,y=x){}}",
      "[undefined] extends ConstructorParameters<typeof D>",
      "String",
    ),
    (
      "class D{constructor(x:number|undefined=1,y=x){}}",
      "[] extends ConstructorParameters<typeof D>",
      "String",
    ),
    (
      "class D{constructor(x:number|null|undefined=1,y=x){}}",
      "null extends ConstructorParameters<typeof D>[1]",
      "String",
    ),
    (base, "typeof D extends new(x:string)=>any", "Number"),
    (base, "typeof D extends new(x:number)=>any", "String"),
    (
      "class D{constructor(x=1,y=x){}}",
      "typeof D extends new(x:number,y:number)=>any",
      "String",
    ),
    (
      "const x='other'; class D{constructor(x=1,y=x+1){}}",
      "ConstructorParameters<typeof D> extends [number?,number?]",
      "String",
    ),
    (
      "class D{constructor(x=/re/){}}",
      "typeof D extends new(x:string)=>any",
      "Number",
    ),
    (
      "class D{constructor(public x=/re/){}}",
      "ConstructorParameters<typeof D> extends [RegExp?]",
      "String",
    ),
    (
      "class D{constructor(x=new RegExp('re')){}}",
      "ConstructorParameters<typeof D> extends [RegExp?]",
      "String",
    ),
  ] {
    let code = format!("{declarations} type T={condition} ? string : number; class C {{ @d p!: T; }}");
    let js = legacy_metadata(&code);
    assert!(
      js.contains(&format!(r#"_ts_metadata("design:type", {expected})"#)),
      "{code}\n{js}"
    );
  }
}

/// An object with a declared name has its own keys and signatures even before another field uses it.
#[test]
fn test_legacy_decorator_metadata_of_named_objects() {
  for (declarations, ty, expected) in [
    (
      "namespace N { export const a=1; const b='s'; export interface I {} }",
      "keyof typeof N",
      "String",
    ),
    (
      "namespace N { export const a=1; const b='s'; export interface I {} }",
      "(typeof N)[keyof typeof N]",
      "Number",
    ),
    (
      "namespace N { export const a=1 }",
      "typeof N extends {length:number} ? 1 : 'x'",
      "String",
    ),
    ("function f() {}", "keyof typeof f", "void 0"),
    ("function f() {}", "typeof f extends Promise<any> ? 1 : 'x'", "String"),
    ("function f() {}", "(typeof f) & {}", "Function"),
    ("function f() {} f.x = 1;", "(typeof f)[keyof typeof f]", "Number"),
    (
      "function f() {} namespace f { export const a=1 }",
      "keyof typeof f",
      "String",
    ),
    (
      "class X {}",
      "typeof X extends new (...args:any[]) => any ? 'x' : 1",
      "String",
    ),
    (
      "abstract class X {}",
      "typeof X extends new (...args:any[]) => any ? 'x' : 1",
      "Number",
    ),
    (
      "class X { private constructor() {} }",
      "typeof X extends new (...args:any[]) => any ? 'x' : 1",
      "Number",
    ),
    ("enum E {a}", "(typeof E)['length' & keyof typeof E]", "String"),
    ("enum E {a}", "E[never]", "void 0"),
    ("", "null[never]", "void 0"),
    ("", "Function extends NewableFunction ? number : string", "Number"),
    ("", "Function extends CallableFunction ? number : string", "Number"),
    ("", "Awaited<{then:any}>", "void 0"),
    ("", "Awaited<any>", "Object"),
    ("", "Awaited<{then:unknown}>", "Object"),
    ("", "Awaited<{then?:any}>", "Object"),
    ("", "(typeof Array.prototype.map) & {}", "Function"),
    ("", "((typeof Array.prototype.map) & { x: 1 })['x']", "Number"),
  ] {
    let code = format!("{declarations} type T = {ty}; class C {{ @d p!: T; }}");
    let js = legacy_metadata(&code);
    assert!(
      js.contains(&format!(r#"_ts_metadata("design:type", {expected})"#)),
      "{code}\n{js}"
    );
  }
  for fields in ["@d p!: T; @d k!: K;", "@d k!: K; @d p!: T;"] {
    for extra in ["", "namespace E {export const b = 2}"] {
      let js = legacy_metadata(&format!(
        "enum E {{a}} {extra} type T = typeof E extends Function ? 1 : 'x'; type K = keyof typeof E; class C {{ {fields} }}"
      ));
      assert_eq!(js.matches(r#"_ts_metadata("design:type", String)"#).count(), 2, "{js}");
    }
  }
}

#[test]
fn test_legacy_decorator_metadata_of_merged_and_inferred_types() {
  for (code, expected) in [
    (
      "interface Array<T> { ():string }; type T = Array<string>; class C { @d p!: T }",
      "Function",
    ),
    ("type T = (Date | string[])[never]; class C { @d p!: T }", "void 0"),
    (
      "var prop = 1; type T = 'prop' extends keyof typeof globalThis ? string : number; class C { @d p!: T }",
      "String",
    ),
    (
      "function prop(){}; type T = typeof globalThis.prop extends ()=>void ? string : number; class C { @d p!: T }",
      "String",
    ),
    (
      "declare global { type Foo = string }; export {}; class C { @d p!: Foo }",
      "String",
    ),
    (
      "export {}; declare global { interface Foo { ():string } }; class C { @d p!: Foo }",
      "Function",
    ),
    ("type A = string; class C { @d p!: globalThis.A }", "String"),
    (
      "interface Foo {(): void}; type T = globalThis.Foo; class C { @d p!: T }",
      "Function",
    ),
    ("enum Foo {a}; class C { @d p!: globalThis.Foo }", "Number"),
    (
      "interface ArrayLike<T> { ():string }; class C { @d p!: ArrayLike<string> }",
      "Function",
    ),
    (
      "interface PropertyDescriptor { ():string }; class C { @d p!: PropertyDescriptor }",
      "Function",
    ),
    (
      "class A<T> {constructor(x:T){}} class D extends A<number> {}; type T = ConstructorParameters<typeof D> extends [number] ? string : number; class C { @d p!: T }",
      "String",
    ),
    (
      "class A<T> {constructor(x:T){}} class D extends A<number> {}; type T = typeof D extends new (x:string)=>any ? string : number; class C { @d p!: T }",
      "Number",
    ),
    (
      "class D<T extends string> {constructor(x:T){}}; type T = typeof D extends new (x:number)=>any ? string : number; class C { @d p!: T }",
      "Number",
    ),
    (
      "class D {constructor(public x=1){}}; type T = InstanceType<typeof D> extends {x:number} ? string : number; class C { @d p!: T }",
      "String",
    ),
    (
      "type T = (number & {}) extends {length:number} ? string : number; class C { @d p!: T }",
      "Number",
    ),
    (
      "type T = (string & {}) extends Record<string,unknown> ? string : number; class C { @d p!: T }",
      "Number",
    ),
    ("type T = (string & {})[never]; class C { @d p!: T }", "String"),
    ("type T = (string & {x:1})[never]; class C { @d p!: T }", "String"),
    (
      "let prop = 1; type T = 'prop' extends keyof typeof globalThis ? string : number; class C { @d p!: T }",
      "Number",
    ),
    (
      "export {}; declare global { type Foo = string }; type Foo = number; class C { @d p!: Foo }",
      "Number",
    ),
    ("interface Date { ():string }; class C { @d p!: Date }", "Date"),
    (
      "interface Array<T> { ():string }; class C { @d p!: Array<string> }",
      "Array",
    ),
    (
      "class A<T> {constructor(x:T){}} class D<U extends string> extends A<U> {} type T = ConstructorParameters<typeof D> extends [string] ? string : number; class C { @d p!: T }",
      "String",
    ),
  ] {
    let js = legacy_metadata(code);
    let expected = format!(r#"_ts_metadata("design:type", {expected})"#);
    assert!(js.contains(&expected), "{code} {expected}\n{js}");
  }
}

/// A variable can displace an alias only when it has a construct signature.
#[test]
fn test_legacy_decorator_metadata_of_optional_and_bound_values() {
  for value in [
    "new Map().clear",
    "new Map(null).get",
    "new Map(undefined).has",
    "new Set(null).values().next().value",
    "new WeakMap().get",
    "new WeakSet().add",
    "new WeakRef({}).deref",
    "new ArrayBuffer(8).slice",
    "new Number(0).toFixed",
    "new Uint8Array(0).slice",
    "new RegExp('abc').test",
    "Date.now['bind'](null)",
    "Date.now.bind?.(null)",
    "Date.now.bind(...[null] as const)",
    "new Set().add",
    "Map.prototype",
    "Set.prototype",
    "Array.from.bind(null)",
    "(() => null).bind(null)",
    "(() => null).bind(null).bind(null)",
    "[Date.now].find(() => true)",
    "[Date.now].find(() => false)",
    "new Set([Date.now]).values().next().value",
    "Object.getOwnPropertyDescriptor({}, 'x')?.get",
    "Object.getOwnPropertyDescriptor({get x(){return 1}}, 'x')?.get",
  ] {
    let js = legacy_metadata(&format!("type X = string; const X = {value}; class C {{ @d p!: X }}"));
    assert!(js.contains(r#"_ts_metadata("design:type", String)"#), "{value}\n{js}");
  }
  for value in [
    "Map",
    "Date.bind(null)",
    "Date.bind(null).bind(null)",
    "class { static bind() {return Date} }.bind()",
  ] {
    let js = legacy_metadata(&format!("type X = string; const X = {value}; class C {{ @d p!: X }}"));
    assert!(js.contains(r#"_ts_metadata("design:type", X)"#), "{value}\n{js}");
  }
}

/// An alias of a type from the ES2022 library has the constructor of the type that TypeScript finds.
#[test]
fn test_legacy_decorator_metadata_with_library_types() {
  let declarations = "interface P extends Promise<number> {} class E { a = 1 }";
  for (ty, expected) in [
    ("typeof Promise.resolve", "Function"),
    ("typeof Date.prototype.getTime", "Function"),
    ("typeof Math.PI", "Number"),
    ("Error['message']", "String"),
    ("RegExp['exec']", "Function"),
    ("ReturnType<typeof String.raw>", "String"),
    ("ReturnType<typeof Array.from>", "Array"),
    ("ReturnType<typeof Object.entries>", "Array"),
    ("ReturnType<Date['getTime']>", "Number"),
    ("Parameters<typeof parseInt>[0]", "String"),
    ("typeof Map extends Function ? 1 : 'x'", "Number"),
    ("typeof Math extends Function ? 1 : 'x'", "String"),
    ("number[] extends Function ? 1 : 'x'", "String"),
    ("E extends Error ? 1 : 'x'", "String"),
    ("typeof E extends Promise<any> ? 1 : 'x'", "String"),
    ("keyof number", "String"),
    ("keyof Error", "String"),
    ("keyof PromiseLike<1>", "String"),
    // These have numbers or symbols, too.
    ("keyof string", "Object"),
    ("keyof Promise<1>", "Object"),
    ("Awaited<{ then(f: string): void }>", "void 0"),
    ("Awaited<{ then(f: ((v: number) => void) | string): void }>", "Number"),
    ("Awaited<{ then(...args: [(n: number) => void]): void }>", "Number"),
    (
      "Awaited<{ then(f: (v: number) => void): void } & { then(f: (v: string) => void): void }>",
      "String",
    ),
    (
      "Awaited<{ then(f: (v: string) => void): void } & { then(f: (v: number) => void): void }>",
      "Number",
    ),
    ("Awaited<{ then: number }>", "Object"),
    ("Awaited<{ then(): void }>", "void 0"),
    ("Awaited<Promise<number> & { id: number }>", "Number"),
    ("Awaited<Promise<number> & Promise<string>>", "String"),
    ("Awaited<P>", "Number"),
  ] {
    let js = legacy_metadata(&format!("{declarations} type A = {ty}; class C {{ @d p!: A; }}"));
    let expected = format!("  _ts_metadata(\"design:type\", {expected})");
    assert!(js.contains(&expected), "{ty} {expected}\n{js}");
  }
}

/// The decorators of members and parameters in a class expression can use its name, which only the code of the class knows. So
/// they run there, with the `this` and the `arguments` of the function around the class.
#[test]
fn test_legacy_decorators_with_names_of_class_expressions() {
  for (code, expected) in [
    (
      "const C = class X { @X.d a: X; }; class X {}",
      &[
        "(_class = class X { a; static{ _ts_decorate([ X.d, _ts_metadata(\"design:type\", X) ], this.prototype, \"a\", void 0); } }, _class)",
      ][..],
    ),
    // The metadata reads the name immediately, so it needs no code in the class.
    (
      "const C = class X { @d a: X; };",
      &["(_class = class X { a; }, _ts_decorate([ d, _ts_metadata(\"design:type\", _class) ], _class.prototype"],
    ),
    (
      "const C = class X { @d(() => X, this, () => ({ arguments })) a; };",
      &[
        "(_this = ()=>this, _arguments = ()=>arguments, _class = class X {",
        "d(()=>X, _this(), ()=>({ arguments: _arguments() }))",
      ],
    ),
    // The decorators of a parameter run with the ones of the class, whose name is another one.
    (
      "class X {} const C = @d(() => X) class X { constructor(@d(() => X) a: X) {} };",
      &[
        "static{ _decorator = ()=>d(()=>X); }",
        "[ d(()=>X), _ts_param(0, _decorator()), _ts_metadata(\"design:paramtypes\", [ _X ]) ], _class)",
      ],
    ),
    (
      "const C = class X { @d(() => eval('X')) a; };",
      &["const X = _class; return d(()=>eval('X'));"],
    ),
    (
      "const C = class X { @d(() => { X = 1; }) a; };",
      &["static{ _ts_decorate([ d(()=>{ X = 1; })"],
    ),
    // This code belongs to the function around the class, so an object has the name.
    (
      "async () => class X { @d(await a, () => { X = 1; }, () => X) b; };",
      &[
        "_constant = { get X () { return _class; }, set X (_value){ const _constant = 0; _constant = 1; } }",
        "d(await a, ()=>{ ({ set _ (_value){ _constant.X = _value; } })._ = 1; }, ()=>_constant.X)",
      ],
    ),
    (
      "class A { m() { return class X { @d(super.a, () => X) b; }; } }",
      &["const X = _class; return d(super.a, ()=>X);"],
    ),
    // The private names of a class are in its code, too.
    (
      "class A { #a; @d((a) => a.#a, this) b; }",
      &["let _this = ()=>this; class A {", "d((a)=>a.#a, _this())"],
    ),
    // The name of a member is something else.
    (
      "const C = class X { @a.X b: string; };",
      &["_ts_decorate([ a.X, _ts_metadata(\"design:type\", String)"],
    ),
    // The class around the decorated one.
    (
      "const C = class X { m() { class Y { @d a: X; } } };",
      &["_ts_metadata(\"design:type\", X)"],
    ),
  ] {
    let js = legacy_metadata(code);
    let js = js.split_whitespace().collect::<Vec<_>>().join(" ");
    for expected in expected {
      assert!(js.contains(expected), "{code} {expected}\n{js}");
    }
  }
}

/// The generated throws and missing-name checks preserve application bindings.
#[test]
fn test_legacy_decorators_with_shadowed_error_constructors() {
  let js = legacy_metadata("function* f(){ return class X { static #p=1; @d(yield 1, X.#p) q } }");
  assert!(js.contains("private environment cannot suspend"), "{js}");
  let js = legacy_metadata("function f(ReferenceError) {class C { @d p!: Foo }} declare class Foo {}");
  assert!(js.contains("function f(ReferenceError)"), "{js}");
  let js = legacy_metadata(
    "class C { @d p!: Foo } declare class Foo {} export function globalThis() {} export const ok = eval('globalThis') === globalThis;",
  );
  assert!(
    js.contains("function globalThis()") && !js.contains("globalThis1"),
    "{js}"
  );
  let js = legacy_metadata("function* f(TypeError, globalThis) { const C = class X { @d(yield 1, () => X = 1) p; }; }");
  assert!(
    js.contains("const _constant = 0;") && !js.contains("new TypeError"),
    "{js}"
  );
  let js = legacy_metadata(
    "function ReferenceError() {} function globalThis() {} declare class Foo {} class A { @d p!: Foo }",
  );
  assert!(
    js.contains("let missing = missing;") && !js.contains("instanceof ReferenceError"),
    "{js}"
  );
}

/// A loop stays the same if the classes in its head need no variables of their own, so a script keeps its last value.
#[test]
fn test_legacy_decorators_in_heads_of_loops() {
  for (code, is_moved) in [
    ("while (f(class X { @d(() => X) a; })) b();", false),
    ("do b(); while (f(class X { @d(() => X) a; }));", false),
    (
      "for (; f(class X { @d(() => X) a; }); f(class Y { @d a: Y; })) b();",
      false,
    ),
    ("for (const { a = class X { @d(() => X) a; } } of b) c(a);", false),
    ("while (f(class { @d a; })) b();", false),
    // The non-suspending decorator has its own lexical constant.
    (
      "class A { m() { while (f(class X { @d(super.a, () => X) a; })) b(); } }",
      false,
    ),
    (
      "async () => { while (f(class X { @d(await a, () => X) a; })) b(); };",
      true,
    ),
  ] {
    let js = legacy_metadata(code);
    assert_eq!(is_moved, js.contains("break;"), "{code}\n{js}");
  }
}

/// A getter and a setter have one call if their keys stand for the same name, however the keys are written.
#[test]
fn test_legacy_decorators_of_accessors_with_computed_keys() {
  for (declaration, key) in [
    ("const k = 'x';", "k"),
    ("const k = Symbol();", "k"),
    ("", "Symbol.iterator"),
    ("enum K { a = 'x' }", "K.a"),
  ] {
    for code in [
      format!("class C {{ @d get [{key}]() {{ return 1; }} set [{key}](@p v: number) {{}} }}"),
      format!("class C {{ set [{key}](@p v: number) {{}} @d get [{key}]() {{ return 1; }} }}"),
    ] {
      let js = legacy_metadata(&format!("{declaration} function f() {{ {code} }}"));
      let js = js.split_whitespace().collect::<Vec<_>>().join(" ");
      let expected = "_ts_decorate([ d, _ts_param(0, p), _ts_metadata(\"design:type\", Number), _ts_metadata(\"design:paramtypes\", [ Number ]) ], C.prototype, _key, null);";
      assert!(js.contains(expected), "{code}\n{js}");
      assert_eq!(2, js.matches("_ts_decorate(").count(), "{code}\n{js}");
    }
  }
}

/// The key can also depend on the functions and on the classes in the function around the class.
#[test]
fn test_legacy_decorators_of_accessors_with_local_declarations() {
  for (declaration, key) in [
    ("function g(): 'x' { return 'x'; } const k = g();", "k"),
    ("function g() { return 'x' as const; } const k = g();", "k"),
    (
      "function h() { type T = 'x'; const a: T = 'x'; return a; } function g() { return h(); } const k = g();",
      "k",
    ),
    ("class A { static get k(): 'x' { return 'x'; } }", "A.k"),
    ("class A { static get k() { return 'x' as const; } }", "A.k"),
    (
      "class B { static get k(): 'x' { return 'x'; } } class A extends B {}",
      "A.k",
    ),
    ("class A { static k(): 'x' { return 'x'; } } const k = A.k();", "k"),
    ("enum K { a = 'x' } function g() { return K.a; } const k = g();", "k"),
  ] {
    for wrap in [|code: String| code, |code: String| format!("function f() {{ {code} }}")] {
      let js = legacy_metadata(&wrap(format!(
        "{declaration} class C {{ @d get [{key}]() {{ return 1; }} set x(@p v: number) {{}} }}"
      )));
      assert_eq!(2, js.matches("_ts_decorate(").count(), "{declaration}\n{js}");
      assert!(js.contains("_ts_param(0, p),\n"), "{declaration}\n{js}");
      let js = legacy_metadata(&wrap(format!(
        "{declaration} class C {{ @d get [{key}]() {{ return 1; }} @d set x(v: number) {{}} }}"
      )));
      assert!(js.contains("multiple get/set accessors of the same name"), "{js}");
    }
  }
  // The names can be different.
  for declaration in [
    "function k() { return 'x'; }",
    "class A { static get k(): string { return 'x'; } } const k = () => A.k;",
  ] {
    let js = legacy_metadata(&format!(
      "function f() {{ {declaration} const a = k(); class C {{ @d get [a]() {{ return 1; }} @d set x(v: number) {{}} }} }}"
    ));
    assert_eq!(3, js.matches("_ts_decorate(").count(), "{js}");
  }
}

/// An alias gives the constructor of its declaration, whatever its arguments are.
#[test]
fn test_legacy_decorator_metadata_with_aliases() {
  let modules = "import M = require('m'); import X = M.Foo; import type T = require('t'); import Y = T.Foo; ";
  let namespaces = "namespace A { export class K {} export interface I {} export type S = string; export type B = bigint; export type P = `a${string}`; export type G<T> = T; } namespace B { export import K = A.K; export import I = A.I; export import S = A.S; } import N = A.B; ";
  let types = "type Id<T> = T; type Text<T extends string> = T; type List<T extends string[]> = T; type If<T> = T extends number ? string : never; type Else<T> = T extends number ? never : string; type Any<T> = T extends number ? any : string; type Limit<T extends number> = T extends number ? string : boolean; type Item<T extends { a: string }> = T['a']; type Both = (() => 1) & (() => 2); type Args = Parameters<typeof f>; type Part = Partial<[1]>; type Map1<T> = { [P in keyof T]: 1 }; type Items = Map1<string[]>; type Call = typeof Date; type Constructor = StringConstructor; enum Empty {} enum Length { a = 'a'.length } declare function f(a: string): 1; \
    type Prototype = typeof Date.prototype; type Count = typeof Array.length; type Text1 = typeof Date.name; type Now = typeof Date.now; type Mapped = Readonly<typeof Date>; type Neutral = (() => 1) & {}; interface Nothing {} type Neutral1 = (() => 1) & Nothing; type E = string; type Lists = E[] | E[]; type Lists1 = string[] | string[]; type Lists2 = [E] | [E]; type L = string[]; type Lists3 = L | L; type Args1 = Readonly<Args>; type Constructor1 = [DateConstructor][0]; type Result = Awaited<Promise<number>>; type Result1 = Awaited<{ then(f: (v: string) => void): void }>; type Choice = Date extends string ? string : number; type Choice1 = (() => 1) extends Function ? string : number; ";
  for (ty, expected) in [
    ("X", "typeof X === \"function\" ? X : Object"),
    ("Y", "Object"),
    ("B.K", "B.K"),
    ("B.I", "Object"),
    ("B.S", "String"),
    ("A.B", "BigInt"),
    ("N", "BigInt"),
    ("A.P", "String"),
    ("A.G<string>", "Object"),
    ("Id<string>", "Object"),
    ("Text<'a'>", "String"),
    ("List<[]>", "Object"),
    ("If<1>", "String"),
    ("Else<1>", "String"),
    ("Any<1>", "String"),
    ("Limit<1>", "String"),
    ("Item<{ a: 'a' }>", "String"),
    ("Both", "Object"),
    ("Args", "Array"),
    ("Part", "Array"),
    ("Items", "Array"),
    ("Call", "Function"),
    ("Constructor", "Function"),
    ("Prototype", "Object"),
    ("Count", "Number"),
    ("Text1", "String"),
    ("Now", "Function"),
    ("Mapped", "Object"),
    ("Neutral", "Function"),
    ("Neutral1", "Object"),
    ("Lists", "Object"),
    ("Lists1", "Array"),
    ("Lists2", "Object"),
    ("Lists3", "Array"),
    ("Args1", "Array"),
    ("Constructor1", "Function"),
    ("Result", "Number"),
    ("Result1", "String"),
    ("Choice", "Number"),
    ("Choice1", "String"),
    ("Empty", "Number"),
    ("Length", "Number"),
    ("U", "Number"),
    ("V", "Number"),
    ("W", "Object"),
  ] {
    let code = format!(
      "{modules}{namespaces}{types}class C<U extends number, V extends U, W extends string[]> {{ @d a: {ty}; }}"
    );
    let js = legacy_metadata(&code);
    let expected = format!("  _ts_metadata(\"design:type\", {expected})");
    assert!(js.contains(&expected), "{ty} {expected}\n{js}");
  }
  // The parameters of a method belong to its body.
  let js = legacy_metadata("class C { @d m<T extends string>(a: T): T { return a; } @d async *n() {} }");
  assert!(
    js.contains("\"design:paramtypes\", [\n    Object\n") && !js.contains("Promise"),
    "{js}"
  );
}

/// Repeated aliases need no more time than single ones.
#[test]
fn test_legacy_decorator_metadata_with_many_aliases() {
  for (first, args) in [("bigint", ""), ("X", ""), ("P", "<P>")] {
    let mut code = format!("import {{ X }} from 'x'; type T0{args} = {first};");
    for i in 0..60 {
      code += &format!("type T{}{args} = T{i}{args} | T{i}{args};", i + 1);
    }
    let args = args.replace('P', "1");
    let js = legacy_metadata(&format!(
      "{code} class C {{ @d a = 1; b: T60{args}; @d c: T12{args}; }}"
    ));
    let expected = if first == "bigint" { "BigInt" } else { "Object" };
    let expected = format!("\"design:type\", {expected})\n], C.prototype, \"c\"");
    assert!(js.contains(&expected), "{js}");
  }
}

fn legacy_metadata(code: &str) -> String {
  let options = TranspileOptions {
    decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true },
    ..Default::default()
  };
  transpile("a.ts", MediaType::TypeScript, code, options)
}

#[test]
fn test_jsx_directives_with_descriptions() {
  let run = |directive: &str| {
    let options = TranspileOptions {
      jsx: Some(JsxRuntime::Classic(Default::default())),
      ..Default::default()
    };
    let code = format!("/** @jsx {directive} */\nconst el = <C/>;");
    transpile("a.tsx", MediaType::Tsx, &code, options)
  };
  for directive in [
    "h () note",
    "h (see) note",
    "h + x trailing",
    "h . x note",
    "h [x] text",
    "h ?. x note",
    "h `x` note",
    "h ()",
    "h .x",
    "h - x",
    "h || backup note",
    "h && x (see README)",
    "h ?? x note",
    "h . create (see README)",
    "h . #x note",
    "h () (see README)",
    "h + see (README foo)",
    "h = x (see README)",
    "h == x note",
    "h | x",
    "h ? x : y",
    "h ? x : y note",
    "h ? (x) : y (see README)",
    "h ((((((((((x))))))))))",
    "h (((((((((((x))))))))))) note",
    "h [[[[[[[[[[[[x]]]]]]]]]]]] note",
    "h (\")\") note",
    "h (x) (see README)",
    "h ? x : y (f (see README))",
    // The call is complete before the operator without an operand.
    "h ()||",
    "h ()|| (see README)",
    "h [x].",
    "h (x)?. note",
    "h `x`+",
    "h (x) =",
    "h ().x.",
    "h in obj",
    "h in obj.x (a) (see README)",
    "h in obj || x.",
    "h in obj + x.",
    "h in obj ? a : b.",
    "h (\"(\")||",
    "h ('[')||",
    "h ('\\'(')||",
    "h (`(`)||",
    "h (`${'('}(${{ a: '(' }}`)||",
    "h in {}",
    "h instanceof",
    "h instanceof UI",
    "h instanceof UI (see README)",
    "h instanceof UI note",
    // An operator is no description, even without an operand.
    "h * x note",
    "h ** x note",
    "h -- note",
    "h --",
    "h , x note",
    "h ,",
    "h in",
    "h in + ",
    "h in + note",
    "h in ||",
    "h in ? x : y",
    "h in =",
    "h in - the file",
    "h in obj ||",
    "h in typeof x ||",
    "h in typeof x && typeof",
    "h in typeof x in y ||",
    "h in typeof x ? a",
    "h in void 0 || note",
    "h in new X ||",
    "h in new X() +",
    "h in delete x.y ||",
    "h in -x ||",
    "h in class {} ||",
    "h in `a${b}` || note",
    "h in x => 1",
    "h in obj || note",
    "h in obj.x + (see README)",
    "h in obj ?",
    "h in obj ? a",
    "h in obj ? a :",
    "h in obj instanceof",
    "h in obj in",
    "h in obj in a &&",
    "h in 'obj' ||",
    "h in (a, b) ||",
    "h in [')'] ||",
    "h . \\u0061 note",
    "h . \\u{61}",
    "h & x note",
    "h | x note",
    "h |",
    "h ?",
    "h ? a",
    "h ? a :",
    "h ? : b",
    "h ? (maybe) note",
    "h (/[(]/)||",
    "h (/[)]/)|| note",
    "h (/\\(/)||",
  ] {
    let js = run(directive);
    assert!(js.starts_with("error: Invalid @jsx factory expression"), "{js}");
  }
  for directive in [
    "h",
    "h (see README)",
    "h (see README for f(x))",
    "h [see docs]",
    "h ... the factory",
    "h . The factory".trim_end_matches("The factory"),
    "h . \\ the factory",
    "h -> the factory",
    "h // the factory",
    "h : the factory",
    "h (((((((((((see README)))))))))))",
    "h [a (b] c)",
    "h in ./this/file",
    "h in this file",
    "h in this file (see README)",
    "h in this file.",
    "h in obj (see README)",
    "h in obj.x (see README)",
    "h in obj [see README]",
    "h in obj {@link C}",
    "h in obj \"C\"",
    "h in obj.",
    "h in this file, see README",
    "h in this file || that one",
    "h in this file - typeof x ||",
    "h in new files of the docs",
    "h in the typeof x ||",
    "h in README.",
    "h in (the) file",
    "h in 'the' file",
    "h (don't use (it) here)",
    "h (see 'README')",
    "h instances of UI",
    "h inside obj",
    "h (see [1] there)",
    "h (see README",
    "h - the factory",
    "h // the factory",
    "h creates elements",
    "h @jsxFrag Fragment",
  ] {
    let js = run(directive);
    assert!(js.contains("const el = h(C, null);"), "{js}");
  }
}

#[test]
fn test_jsx_factory_positions() {
  let run = |factory: &str, fragment_factory: &str, module_kind, code: &str| {
    let options = TranspileOptions {
      jsx: Some(JsxRuntime::Classic(JsxClassicOptions {
        factory: factory.into(),
        fragment_factory: fragment_factory.into(),
      })),
      module_kind: Some(module_kind),
      ..Default::default()
    };
    transpile("a.tsx", MediaType::Tsx, code, options)
  };
  // The body of an arrow function has its own rules for `await`.
  for code in [
    "class A { static { (() => <C/>)() } }",
    "class A { static { (() => { return <C/> })() } }",
    "async function f(a = () => <C/>) {}",
  ] {
    let js = run("await", "F", ModuleKind::Cjs, code);
    assert!(js.contains("await(C, null)"), "{js}");
    let js = run("await", "F", ModuleKind::Esm, code);
    assert!(js.starts_with("error:"), "{js}");
  }
  for code in [
    "class A { static { <C/> } }",
    "class A { static { ((a = <C/>) => 1)() } }",
    "async function f(a = <C/>) {}",
    "async () => <C/>;",
  ] {
    let js = run("await", "F", ModuleKind::Cjs, code);
    assert!(js.starts_with("error:"), "{js}");
  }
  // The generated factory has no position, so the error points to the first element that stays.
  let code = "const a = 1;\ntype T = typeof a; declare namespace N { const el: 1; }\nconst el = [<C/>, <></>, <C/>];";
  for (factory, fragment, message, position) in [
    (
      "await h",
      "F",
      "Top-level await cannot be used in CommonJS output",
      "3:13",
    ),
    (
      "import.meta.h",
      "F",
      "import.meta cannot be used in CommonJS output",
      "3:13",
    ),
    (
      "h",
      "import.meta.F",
      "import.meta cannot be used in CommonJS output",
      "3:19",
    ),
  ] {
    let js = run(factory, fragment, ModuleKind::Cjs, code);
    assert!(
      js.contains(message) && js.ends_with(&format!("at file:///a.tsx:{position}")),
      "{js}"
    );
    assert_eq!(1, js.matches(message).count(), "{js}");
  }
  // A deletion and an update need a function of the source.
  for factory in ["(delete cache.old, h)", "(i++, h)", "(--i, h)"] {
    let js = run(factory, "F", ModuleKind::Esm, "<C/>;");
    assert!(
      js.contains("'++', '--', 'delete'") && js.contains("Declare a function"),
      "{js}"
    );
  }
  let js = run(
    "factory",
    "F",
    ModuleKind::Esm,
    "function factory() { delete cache.old; return h() }\n<C/>;",
  );
  assert!(js.contains("factory(C, null);"), "{js}");
}

#[test]
fn test_annotations_of_members_and_decorators() {
  let run = |code: &str, options: TranspileOptions| {
    let emit = EmitOptions {
      inline_sources: false,
      remove_comments: false,
      source_map: SourceMapOption::None,
    };
    transpile_with("a.tsx", MediaType::Tsx, code, options, emit)
  };
  let classic = || TranspileOptions {
    jsx: Some(JsxRuntime::Classic(Default::default())),
    ..Default::default()
  };
  let automatic = || TranspileOptions {
    jsx: Some(JsxRuntime::Automatic(Default::default())),
    ..Default::default()
  };
  for annotation in ["/*#__PURE__*/", "/*@__NOINLINE__*/"] {
    for options in [classic(), automatic()] {
      let js = run(
        &format!("const v = <C {{...{annotation} (props as any)()}}/>;"),
        options,
      );
      assert!(js.contains(&format!("{{\n  ...{annotation} props()\n}}")), "{js}");
    }
  }
  for options in [classic(), automatic()] {
    let js = run(
      "const a = /*@__PURE__ @__NOINLINE__*/ <C/>;\nconst b = /*! @license MIT @__PURE__ */ <C/>;\nconst c = /*@__PURE__*/ <C/>;\nconst d = /*@__NOINLINE__*/ <C/>;",
      options,
    );
    assert!(js.contains("a = /*@__PURE__ @__NOINLINE__*/ "), "{js}");
    assert!(js.contains("b = /*! @license MIT @__PURE__ */ "), "{js}");
    assert!(js.contains("c = /*#__PURE__*/ "), "{js}");
    assert!(js.contains("d = /*#__PURE__*/ /*@__NOINLINE__*/ "), "{js}");
    assert_eq!(4, js.matches("PURE__").count(), "{js}");
  }
  let js = run(
    "const o = { /*@__MANGLE_PROP__*/ p, /*@__MANGLE_PROP__*/ q: 1 };\nconst v = o./*@__MANGLE_PROP__*/p;\nconst w = o?./*@__MANGLE_PROP__*/p;\nconst { /*@__MANGLE_PROP__*/ r } = o;",
    Default::default(),
  );
  for expected in [
    "*/ p,",
    "*/ q: 1",
    "o./*@__MANGLE_PROP__*/ p;",
    "o?./*@__MANGLE_PROP__*/ p;",
    "{ /*@__MANGLE_PROP__*/ r }",
  ] {
    assert!(js.contains(expected), "{js}");
  }
  assert_eq!(5, js.matches("MANGLE_PROP").count(), "{js}");
  for jsx in [
    JsxRuntime::Classic(Default::default()),
    JsxRuntime::Automatic(Default::default()),
    precompile(&[], &[], None).jsx.unwrap(),
  ] {
    let is_precompiled = matches!(jsx, JsxRuntime::Precompile(_));
    let options = TranspileOptions {
      jsx: Some(jsx),
      ..Default::default()
    };
    let js = run(
      "const v = <C /*@__MANGLE_PROP__*/a:b={1} c:d-e={2} __proto__={3}/>;",
      options.clone(),
    );
    assert!(
      js.contains("/*@__MANGLE_PROP__*/ \"a:b\": 1")
        && js.contains("\"c:d-e\": 2")
        && js.contains("[\"__proto__\"]: 3"),
      "{js}"
    );
    assert_eq!(1, js.matches("MANGLE_PROP").count(), "{js}");
    if is_precompiled {
      continue;
    }
    // Only an annotation replaces the one of the transform.
    for (comment, count) in [
      ("/*@__NOINLINE__ __PURE__*/", 1),
      ("/*@__NOINLINE__ #__PURE__LY*/", 1),
      ("/*@__NOINLINE__ @__PURE__*/", 0),
      ("/*#__PURE__*/", 0),
    ] {
      let js = run(&format!("const v = {comment} <C/>;"), options.clone());
      assert_eq!(1, js.matches(comment).count(), "{js}");
      assert_eq!(1 + count, js.matches("__PURE__").count(), "{js}");
    }
  }
  // SWC expands the shorthand of an exported name.
  let js = run(
    "namespace N { export const p = 1; export const o = { /*@__KEY__*/ p }; }",
    Default::default(),
  );
  assert!(js.contains("/*@__KEY__*/ p: N.p"), "{js}");
  let code = "class A {\n  @d(/*#__PURE__*/foo(), /*#__PURE__*/ new B(), /*#__NO_SIDE_EFFECTS__*/ () => 1) m(/*#__PURE__*/ @p(/*#__PURE__*/q()) a) {}\n}";
  for decorators in [
    DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: false },
    DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true },
  ] {
    let options = TranspileOptions {
      decorators,
      ..Default::default()
    };
    let js = run(code, options);
    assert!(
      js.contains("d(/*#__PURE__*/ foo(), /*#__PURE__*/ new B(), /*#__NO_SIDE_EFFECTS__*/ ()=>1)")
        && js.contains("p(/*#__PURE__*/ q())"),
      "{js}"
    );
    // The one before the decorator describes no call.
    assert_eq!(3, js.matches("#__PURE__").count(), "{js}");
  }
  // Many annotations take linear time.
  let count = 20_000;
  for part in ["/*#__PURE__*/", "/*#__PURE__*//*a*/"] {
    let js = run(&format!("{}foo();", part.repeat(count)), Default::default());
    assert_eq!(count, js.matches("PURE").count());
  }
}

#[test]
fn test_block_functions_behind_lexical_declarations() {
  let run = |body: &str| {
    let code =
      format!("function d(...a: any[]) {{}} function g() {{{body} class C {{@d f(x: symbol) {{}}}}}} g(); export = 1;");
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true },
      ..Default::default()
    };
    transpile("a.ts", MediaType::TypeScript, &code, options)
  };
  let functions = "{function Symbol() {} function globalThis() {}}";
  // The functions stay in their blocks if a variable for them would conflict.
  for body in [
    format!("{{let Symbol = 1, globalThis = 2; {functions}}}"),
    format!("{{class Symbol {{}} const globalThis = 2; {{{functions}}}}}"),
    format!("for (let Symbol = 0, globalThis = 0; ;) {functions}"),
    format!("for (const [Symbol, globalThis] of []) {functions}"),
    format!("switch (0) {{case 0: let Symbol, globalThis; {functions}}}"),
    format!("try {{}} catch ({{Symbol, globalThis}}) {{{functions}}}"),
    "{async function Symbol() {} function* globalThis() {}}".into(),
  ] {
    let js = run(&body);
    assert!(js.contains("_ts_metadata(\"design:paramtypes\""), "{js}");
    assert!(!js.contains("Symbol1") && !js.contains("globalThis1"), "{js}");
  }
  for body in [
    functions.to_owned(),
    format!("{{let other; {functions}}}"),
    format!("{{{{let Symbol, globalThis;}} {functions}}}"),
    format!("try {{}} catch (Symbol) {functions}"),
    format!("{{var Symbol, globalThis; {{{functions}}}}}"),
    format!("{{function Symbol() {{}} function globalThis() {{}} {functions}}}"),
  ] {
    let js = run(&body);
    assert!(js.contains("both 'Symbol' and 'globalThis' are shadowed"), "{js}");
  }
  // Only the functions of a script leave their blocks, also in ES output.
  for (rest, is_shadowed) in [("", true), (" export {};", false)] {
    let js = transpile(
      "a.ts",
      MediaType::TypeScript,
      &format!("{{function Symbol() {{}}}} class C {{@d f(x: symbol) {{}}}}{rest}"),
      TranspileOptions {
        decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true },
        ..Default::default()
      },
    );
    assert_eq!(is_shadowed, js.contains("globalThis.Symbol"), "{js}");
  }
}

#[test]
fn test_block_functions_keep_their_names() {
  let compact = |code: &str| code.split_whitespace().collect::<String>();
  // Engines disagree about some of these, so the output has to be the same code.
  for code in [
    "{ function f() { return 1; } { function f() { return 2; } } } module.exports = f();",
    "{ let f = 1; switch (1) { case 0: f(); case 1: function f() { return 2; } module.exports = f(); } }",
    "try { throw 1; } catch (f) { { function f() {} } } module.exports = typeof f;",
    "try { throw [1]; } catch ([f]) { { function f() {} } } module.exports = typeof f;",
    "{ let f = 1; (()=>{ { function f() { return 2; } } module.exports = f(); })(); }",
    "{ let f = 1; (function() { { function f() { return 2; } } return f(); })(); }",
    "{ let f = 1; (()=>{ if (0) { function f() {} } return f; })(); }",
    "{ let f = 1; (()=>{ 'use strict'; { function f() {} } return typeof f; })(); }",
    "{ let f = 1; { f(); function f() {} function f() {} } } typeof f;",
    "for (let f of []) { { function f() {} } } typeof f;",
    "function g(f) { { function f() {} } return f; }",
    "{ async function f() {} } { async function f() {} } typeof f;",
    "{ function test() {} } { function test() {} } test.name;",
  ] {
    for (name, media_type) in [("a.js", MediaType::JavaScript), ("a.ts", MediaType::TypeScript)] {
      for module_kind in [ModuleKind::Cjs, ModuleKind::Esm] {
        let options = TranspileOptions {
          module_kind: Some(module_kind),
          ..Default::default()
        };
        let js = transpile(name, media_type, code, options);
        assert_eq!(compact(code), compact(&js));
      }
    }
  }
  // SWC stores this script as a module.
  let js = transpile(
    "a.ts",
    MediaType::TypeScript,
    "namespace N { export const v = 1; } import V = N.v; { function f() {} } f(V);",
    Default::default(),
  );
  assert!(js.contains("function f() {}") && js.contains("f(V);"), "{js}");
  // A class in the value of a decorated one keeps its name, too.
  let options = TranspileOptions {
    decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: false },
    ..Default::default()
  };
  let js = transpile(
    "a.ts",
    MediaType::TypeScript,
    "f(class A { static q = class A { static v = 1; @d m() {} }; }); { { function A() {} } }",
    options,
  );
  assert!(
    js.matches("class A {").count() == 2 && js.contains("function A() {}"),
    "{js}"
  );
  // The exports of a namespace are other variables.
  let js = transpile(
    "a.ts",
    MediaType::TypeScript,
    "namespace N { export const f = 1; { function f() {} f(); } f; }",
    Default::default(),
  );
  assert!(
    js.contains("N.f = 1;") && js.contains("    f();") && js.contains("  N.f;"),
    "{js}"
  );
}

#[test]
fn test_await_in_scripts_with_jsx_runtime_import() {
  let run = |code: &str, options: TranspileOptions| {
    let code = format!("{code}\nconst view = <C/>;");
    transpile("a.jsx", MediaType::Jsx, &code, options)
  };
  let runtimes = || {
    [
      JsxRuntime::Automatic(Default::default()),
      precompile(&[], &[], None).jsx.unwrap(),
    ]
    .into_iter()
    .flat_map(|jsx| {
      [false, true].map(|var_decl_imports| TranspileOptions {
        jsx: Some(jsx.clone()),
        var_decl_imports,
        ..Default::default()
      })
    })
  };
  // The output waits for the same value as the one of a module.
  for code in [
    "globalThis.a = (await(p)).id;",
    "const a = (await(2)) ** 2;",
    "await (p).id;",
    "await (f)(1)`x`.y[2];",
    "await (p)?.id;",
    "await [p, q].length;",
    "await `x${y}`.length;",
    "await (p, q);",
    "await + x * 2 - y;",
    "await - x;",
    "await (p).x++;",
    "a = 1 + await + x;",
    "typeof await + x;",
    "2 * await - x;",
    "await /x/g;",
    "await /[/]/.source;",
    "const a = await\n++x;",
    "const a = await // comment\r\n  p;",
    "f(await\n  (p), 1);",
    "await (p, q).r?.();",
    "f(await (await (p)));",
    "const o = { [await (p)]: await (q), m() {} };",
    "class A { [await (1)]() {} static [await (2)] = 1; }",
    "class A extends (await (B)) {}",
    "for (const a of await (p)) a;",
    "if (await (p)) await (q); else await (r);",
    "const other = <C a={await (p)}/>;",
  ] {
    for options in runtimes() {
      let js = run(code, options.clone());
      let expected = run(&format!("export {{}};\n{code}"), options);
      assert!(js.contains("await") && !js.starts_with("error:"), "{js}");
      assert_eq!(expected.replace("export { };\n", ""), js, "{code}");
    }
  }
  // An ordinary function can have the name for itself, but not in a module.
  for (code, position) in [
    ("function f(await) { return await; } const r = await(p);", "1:12"),
    (
      "const f = () => { var await = 1; return await\n(2); }; f(await (p));",
      "1:23",
    ),
    ("class A { m() { return { await }; } } await (p);", "1:26"),
    (
      "(function await() { await: for (;;) break await; }); await (p);",
      "1:11",
    ),
    ("const o = { get x() { return () => await(1); } }; await (p);", "1:36"),
    (
      "function f(aw\\u0061it) { return { \\u{61}wait }; } const r = await(p);",
      "1:12",
    ),
  ] {
    for options in runtimes() {
      let js = run(code, options.clone());
      if options.var_decl_imports {
        assert!(js.contains("await p") && js.contains("await import("), "{code}\n{js}");
        assert!(js.matches("await").count() > 2 && !js.contains("_0000"), "{code}\n{js}");
      } else {
        assert!(
          js.contains("The name 'await' is not allowed in an ES module") && js.ends_with(&format!("a.jsx:{position}")),
          "{code}\n{js}"
        );
      }
    }
  }
  for (code, position) in [
    ("await (2) ** 2;", "1:1"),
    ("await * 2;", "1:1"),
    ("await + x ** 2;", "1:1"),
    ("await ();", "1:1"),
    ("await (...p);", "1:1"),
    ("await.x;", "1:1"),
    ("new await (p);", "1:5"),
    ("await (p).x = 1;", "1:1"),
    ("--await (p).x;", "1:3"),
    ("[await (p).x] = [1];", "1:2"),
    ("class A extends await (B) {}", "1:17"),
    ("var await = 1;", "1:5"),
    ("function await() {}", "1:10"),
    ("await: 1;", "1:1"),
  ] {
    for options in runtimes() {
      let reason = if options.var_decl_imports {
        "The name 'await' is not allowed at the top level"
      } else {
        "The name 'await' is not allowed in an ES module"
      };
      let js = run(code, options.clone());
      assert!(
        js.contains(reason) && js.ends_with(&format!("at file:///a.jsx:{position}")),
        "{code} {js}"
      );
      // CommonJS output loads the runtime without `await`.
      let js = run(
        code,
        TranspileOptions {
          module_kind: Some(ModuleKind::Cjs),
          ..options
        },
      );
      assert!(js.contains("require("), "{js}");
    }
  }
  for code in [
    "function f() { return await (1); }",
    "const f = () => await;",
    "class A { x = await (1); }",
    "function f(await) {}",
  ] {
    for options in runtimes() {
      let var_decl_imports = options.var_decl_imports;
      let js = run(code, options);
      // In a function around the output, the functions in it can use the name.
      assert_eq!(!var_decl_imports, js.starts_with("error:"), "{js}");
    }
  }
  // Code that needs a function around it cannot become a module.
  for (code, message, position) in [
    ("return <C/>;", "A 'return' statement outside of a function", "1:1"),
    (
      "const f = () => new.target; <C/>;",
      "'new.target' outside of a function",
      "1:17",
    ),
  ] {
    for options in runtimes() {
      let var_decl_imports = options.var_decl_imports;
      let js = run(code, options);
      assert_eq!(
        !var_decl_imports,
        js.contains(&format!(
          "{message} is not allowed in an ES module, and the import of the JSX runtime"
        )) && js.ends_with(&format!("a.jsx:{position}")),
        "{js}"
      );
    }
  }
  // The default values of an arrow function follow the rules of the code around it.
  for code in ["const f = (a = await(p)) => a;", "const f = ({ a = await(p) }) => a;"] {
    for options in runtimes() {
      let js = run(code, options);
      assert!(js.contains("'await' is not possible here"), "{js}");
    }
  }
  // An annotation stays with the call that it describes.
  for (code, expected) in [
    ("await(/*#__PURE__*/f(), g());", "await (/*#__PURE__*/ f(), g());"),
    ("await(f(), /*#__PURE__*/g());", "await (f(), /*#__PURE__*/ g());"),
    ("await(/*#__NOINLINE__*/f());", "await /*#__NOINLINE__*/ f();"),
  ] {
    let options = runtimes().next().unwrap();
    let code = format!("{code} <C/>;");
    let emit = EmitOptions {
      inline_sources: false,
      remove_comments: false,
      source_map: SourceMapOption::None,
    };
    let js = transpile_with("a.jsx", MediaType::Jsx, &code, options, emit);
    assert!(js.contains(expected), "{js}");
  }
  // Type arguments do not end the operand.
  for options in runtimes() {
    let code = "const r = await (f)<number>?.(); <C/>;";
    let js = transpile("a.tsx", MediaType::Tsx, code, options);
    assert!(js.contains("const r = await f?.();"), "{js}");
  }
  // SWC stores a script with an alias as a module.
  for runtime in runtimes() {
    let code = "namespace N { export const a = f(); } import K = N.a; const r = await (K).x; <C/>;";
    let js = transpile("a.tsx", MediaType::Tsx, code, runtime);
    assert!(js.contains("const r = await K.x;"), "{js}");
  }
  for runtime in runtimes() {
    let js = transpile(
      "a.tsx",
      MediaType::Tsx,
      "namespace N { export const value = 1; } import K = N.value; var await = K; const view = <C/>;",
      runtime,
    );
    assert!(js.contains("The name 'await' is not allowed"), "{js}");
  }
}

#[test]
fn test_factory_syntax_that_depends_on_the_output() {
  let run = |factory: &str, code: &str, module_kind| {
    let options = TranspileOptions {
      jsx: Some(JsxRuntime::Classic(JsxClassicOptions {
        factory: factory.into(),
        fragment_factory: factory.into(),
      })),
      module_kind: Some(module_kind),
      ..Default::default()
    };
    transpile("a.jsx", MediaType::Jsx, code, options)
  };
  for factory in [r#"r["\8"]"#, r#"r["\09"]"#, r#"r["\1"]"#] {
    for (code, module_kind, is_valid) in [
      ("<C/>;", ModuleKind::Esm, false),
      ("<></>;", ModuleKind::Esm, false),
      ("<C/>;", ModuleKind::Cjs, true),
      ("function f() { 'use strict'; <C/>; }", ModuleKind::Cjs, false),
      ("class A { x = <C/>; }", ModuleKind::Cjs, false),
    ] {
      let js = run(factory, code, module_kind);
      let is_error = js.starts_with("error:") && js.contains("is not a valid JavaScript expression here");
      assert_eq!(is_valid, !is_error, "{factory} {code} {js}");
    }
  }
  for factory in [
    r#"r["\\8"]"#,
    r#"r["\0"]"#,
    "import.source('m')",
    "import.defer('m', {})",
    "new (import('m'))",
    "new (import('m').x)",
    "new a.b('m')",
    r"a.\u{161}",
  ] {
    let js = run(factory, "<C/>;", ModuleKind::Esm);
    assert!(js.contains("(C, null)"), "{js}");
  }
  for factory in [
    "import.source('m', {})",
    "import.source()",
    "import.source(...a)",
    "import.defer('m', {}, 1)",
    // The program does not show these errors, because it has no positions in the text of the option.
    "new import('m')",
    "new import('m').x",
    "a(new import('m')())",
    r"\u{1_61}",
    r"a.\u{1_61}",
    r"({ \u{1_61}: 1 }).a",
    r"'\u{1_61}'.a",
  ] {
    let js = run(factory, "<C/>;", ModuleKind::Esm);
    assert!(js.starts_with("error: Invalid JSX factory option."), "{js}");
    // The parser rejects the wrong number of arguments itself in some cases.
    if factory.starts_with("import") && (factory.contains('{') != factory.contains('1') || factory.contains("...")) {
      let js = run("h", &format!("{factory};"), ModuleKind::Esm);
      assert!(js.starts_with("error: SyntaxError: import"), "{js}");
    }
  }
}

#[test]
fn test_invalid_programs() {
  let run = |code: &str| {
    let [js, ts] = [("a.js", MediaType::JavaScript), ("a.ts", MediaType::TypeScript)]
      .map(|(name, media_type)| transpile(name, media_type, code, Default::default()).replace("a.ts:", "a.js:"));
    assert_eq!(js.starts_with("error:"), ts.starts_with("error:"), "{js}\n{ts}");
    js
  };
  for (code, message, position) in [
    ("for (using let of []) {}", "cannot declare the name 'let'", "1:12"),
    ("{ using let = null; }", "cannot declare the name 'let'", "1:9"),
    (
      "async () => { await using let = null; };",
      "cannot declare the name 'let'",
      "1:27",
    ),
    ("const s = '\\u{1F_639}';", "escape sequence", "1:11"),
    ("const s = `a${1}\\u{1F_639}`;", "escape sequence", "1:17"),
    // The name itself would be valid.
    ("let \\u{1_61};", "escape sequence", "1:5"),
    ("a.\\u{1_61};", "escape sequence", "1:3"),
    ("({ b\\u{1_61}: 1 });", "escape sequence", "1:4"),
    ("class A { #\\u{1_61}; }", "escape sequence", "1:11"),
    ("export { a as \\u{1_61} }; let a;", "escape sequence", "1:15"),
    // The strings of a module.
    ("import '\\u{1_2}';", "escape sequence", "1:8"),
    ("import a from '\\8'; a;", "is not allowed in an ES module", "1:15"),
    ("export * from '\\u{1_2}';", "escape sequence", "1:15"),
    ("export * as a from '\\8';", "is not allowed in an ES module", "1:20"),
    ("export { a } from '\\u{1_2}';", "escape sequence", "1:19"),
    ("import { '\\u{1_2}' as a } from 'b'; a;", "escape sequence", "1:10"),
    (
      "export { '\\8' as a } from 'b';",
      "is not allowed in an ES module",
      "1:10",
    ),
    ("let a; export { a as '\\u{1_2}' };", "escape sequence", "1:22"),
    ("export * as '\\u{1_2}' from 'b';", "escape sequence", "1:13"),
    (
      "import { '\\uD800' as a } from 'b'; a;",
      "an unpaired surrogate",
      "1:10",
    ),
    ("let a; export { a as 'b\\uDC00' };", "an unpaired surrogate", "1:22"),
    ("import 'a' with { type: '\\u{1_2}' };", "escape sequence", "1:25"),
    ("import 'a' with { \\u{1_61}: 'b' };", "escape sequence", "1:19"),
    (
      "export * from 'a' with { '\\8': 'b' };",
      "is not allowed in an ES module",
      "1:26",
    ),
    // The output has parentheses around the call, which the source needs.
    ("new import('a');", "'new' cannot be used with import()", "1:5"),
    (
      "new /* ( */ import('a').b();",
      "'new' cannot be used with import()",
      "1:13",
    ),
    (
      "new new import.source('a')()();",
      "'new' cannot be used with import()",
      "1:9",
    ),
    ("var \\u200Cx = 2;", "'\\u{200c}x' is not a valid name", "1:5"),
    ("class A { \\u200Dx = 2; }", "'\\u{200d}x' is not a valid name", "1:11"),
    ("class A { #\\u200Cx = 2; }", "'\\u{200c}x' is not a valid name", "1:11"),
    (
      "class A { #x = 1; m() { return this.\\u0023x; } }",
      "'#x' is not a valid name",
      "1:37",
    ),
    ("a.\\u0023y;", "'#y' is not a valid name", "1:3"),
    (
      "class A { #x; m() { #x in #x in this; } }",
      "A private name can only be on the left of 'in'",
      "1:27",
    ),
    (
      "class A { #x; m() { 1 + #x in this; } }",
      "A private name can only be on the left of 'in'",
      "1:25",
    ),
    ("class A { #x; m() { f(#x); } }", "A private name can only be", "1:23"),
    ("function f(a, ...rest,) {}", "Trailing comma", "1:22"),
    ("(...a,) => 1;", "Trailing comma", "1:6"),
    ("class A { constructor(...a,) {} }", "Trailing comma", "1:27"),
    ("const [...a,] = b;", "Trailing comma", "1:12"),
    (
      "import 'a' with { type: 'json', type: 'json' };",
      "Another import attribute has the same name",
      "1:33",
    ),
    (
      "import 'a' with { type: 'json', 'type': 'json' };",
      "Another import attribute has the same name",
      "1:33",
    ),
    (
      "import 'a' with { type: 1 };",
      "The value of an import attribute must be a string",
      "1:25",
    ),
    (
      "export * from 'a' with { type: 1 };",
      "The value of an import attribute must be a string",
      "1:32",
    ),
    (
      "export { a } from 'a' with { type: 1 };",
      "The value of an import attribute must be a string",
      "1:36",
    ),
    ("const data = ({ a = 3 });", "A shorthand property", "1:17"),
    ("f({ a = 3 });", "A shorthand property", "1:5"),
    (
      "({ __proto__: null, '__proto__': {} });",
      "one '__proto__' field",
      "1:21",
    ),
    ("function f(x = 1) { 'use strict'; }", "'use strict'", "1:21"),
    ("(...x) => { 'use strict'; };", "'use strict'", "1:13"),
    (
      "function f() { 'use strict'; with (o) {} }",
      "A 'with' statement",
      "1:30",
    ),
    ("class A { m() { with (o) {} } }", "A 'with' statement", "1:17"),
    ("function f() { 'use strict'; return '\\1'; }", "octal escape", "1:38"),
    ("function f() { 'use strict'; return 010; }", "Legacy octal", "1:37"),
    (
      "function f() { 'use strict'; delete x; }",
      "Deleting a variable",
      "1:30",
    ),
    (
      "function f() { 'use strict'; [eval] = [1]; }",
      "Another value for 'eval'",
      "1:31",
    ),
    (
      "function f() { 'use strict'; var arguments; }",
      "Another value for 'arguments'",
      "1:34",
    ),
    ("function f(a, a) { 'use strict'; }", "Another parameter 'a'", "1:15"),
    ("(a, a) => 1;", "Another parameter", "1:5"),
    ("({ m(a, a) {} });", "Another parameter", "1:9"),
    ("function f(a, [a]) {}", "Another parameter", "1:16"),
    ("class static {}", "The name 'static'", "1:7"),
    ("class A { #x = 0; #x = 1; }", "'#x' has already been declared", "1:19"),
    (
      "class A { get #x() {} static set #x(v) {} }",
      "'#x' has already been declared",
      "1:34",
    ),
    (
      "class A { get #x() {} set #x(v) {} #x }",
      "'#x' has already been declared",
      "1:36",
    ),
    ("class A { m() { return this.#y; } }", "'#y' must be declared", "1:29"),
    ("class A { #x; m() { delete this.#x; } }", "cannot be deleted", "1:21"),
    ("class A { x = arguments; }", "'arguments'", "1:15"),
    (
      "class A { constructor() {} constructor() {} }",
      "one constructor",
      "1:28",
    ),
    ("class A { static prototype = 1; }", "'prototype'", "1:18"),
    ("class A { static 'prototype'() {} }", "'prototype'", "1:18"),
    ("class A { constructor() { super(); } }", "super()", "1:27"),
    ("class A extends B { m() { super(); } }", "super()", "1:27"),
    ("function f() { super.x; }", "'super'", "1:16"),
    ("let x; let x;", "'x' has already been declared", "1:12"),
    ("var x; let x;", "'x' has already been declared", "1:12"),
    ("let x; { var x; }", "'x' has already been declared", "1:14"),
    ("function f(a) { let a; }", "'a' has already been declared", "1:21"),
    ("try {} catch (e) { let e; }", "'e' has already been declared", "1:24"),
    (
      "switch (1) { case 1: let a; case 2: let a; }",
      "'a' has already been declared",
      "1:41",
    ),
    ("{ function f() {} let f; }", "'f' has already been declared", "1:23"),
    ("break;", "'break'", "1:1"),
    ("a: a: 1;", "Label 'a'", "1:4"),
    ("const a;", "must be initialized", "1:7"),
    ("const [...a, b] = c;", "Rest element", "1:8"),
    ("/a/gg;", "regular expression flag", "1:1"),
    ("`\\8`;", "A template cannot have", "1:2"),
    // The directive of a function applies to its name.
    ("function yield() { 'use strict'; }", "The name 'yield'", "1:10"),
    (
      "(function implements() { 'use strict'; });",
      "The name 'implements'",
      "1:11",
    ),
    ("class A { get constructor() {} }", "A constructor cannot be", "1:15"),
    ("class A { set 'constructor'(v) {} }", "A constructor cannot be", "1:15"),
    ("class A { *constructor() {} }", "A constructor cannot be", "1:12"),
    ("function f(...a, b) {}", "A rest parameter", "1:12"),
    ("(...a, b) => 1;", "A rest parameter", "1:2"),
    ("async (x, ...a, ...b) => 1;", "A rest parameter", "1:11"),
    ("({ m(...a, b) {} });", "A rest parameter", "1:6"),
    // The parameters of a function and the fields of a class cannot wait.
    ("async function f(x = await 1) {}", "'await' is not possible", "1:22"),
    ("async (x = await 1) => {};", "'await' is not possible", "1:12"),
    (
      "async function f() { (x = await 1) => x; }",
      "'await' is not possible",
      "1:27",
    ),
    ("class A { static { await(1); } }", "'await'", "1:20"),
    ("function* g() { (x = yield) => x; }", "'yield'", "1:22"),
    // A declaration needs a block around it.
    ("if (a) class A {}", "A declaration needs a block", "1:8"),
    ("if (a) b; else class A {}", "A declaration needs a block", "1:16"),
    ("while (a) class A {}", "A declaration needs a block", "1:11"),
    ("do class A {} while (a);", "A declaration needs a block", "1:4"),
    (
      "for (const a in b) l: function f() {}",
      "A declaration needs a block",
      "1:23",
    ),
    ("with (a) class A {}", "A declaration needs a block", "1:10"),
    ("l: class A {}", "A declaration needs a block", "1:4"),
    (
      "switch (1) { case 1: using a = b; }",
      "A 'using' declaration needs a block",
      "1:22",
    ),
    ("for (var [a] = 1 in b) ;", "An initial value", "1:16"),
    ("class A { static { return; } }", "'return'", "1:20"),
    ("class A { static { arguments; } }", "'arguments'", "1:20"),
    ("class A { x = () => arguments; }", "'arguments'", "1:21"),
    ("for (;;) { () => { break; }; }", "'break'", "1:20"),
    ("l: { continue l; }", "'continue'", "1:6"),
    ("while (a) { class A { static { continue; } } }", "'continue'", "1:32"),
    ("var \\u0062reak = 1;", "The keyword 'break'", "1:5"),
  ] {
    let js = run(code);
    assert!(
      js.starts_with("error: SyntaxError:")
        && js.contains(message)
        && js.ends_with(&format!("at file:///a.js:{position}")),
      "{code}\n{js}"
    );
  }
  for code in [
    "({ a = 3 } = {}); [{ a = 3 }] = []; for ({ a = 3 } of []) ; ({ a: { b = 1 } } = {});",
    "({ __proto__: null, ['__proto__']: 1, __proto__() {} }); ({ __proto__: a, __proto__: b } = {});",
    "function f(x) { 'use strict'; }",
    "with (o) { x; } function f(a, a) {} delete x; eval = 1; '\\8'; var static, let, yield, await;",
    "class A { get #x() {} set #x(v) {} static get #y() {} m(o) { return #x in o || this.#x; } }",
    "class A { #x; m(o) { #x in (#x in o); (#x in o) in o; #x in o in o; o == #x in o; } }",
    "var a\\u200C\\u200Db = '\\u{1F639} \\\\u{1_2} \\u{10ffff}', c = `\\u{0}`, \\u0061 = f`\\u{1_2}`; class A { #\\u0061 = 1; }",
    "let \\u{0000061}, \\u{62}c, \\u0064; a.\\u{69}f; ({ \\u{69}f: 1 });",
    "new (import('a')); new (import('a').b)(); new (import('a'))().c; new a(import('a')); new import.meta.a();",
    "f(...a,); [...a,]; const [a2,] = b; function f(a,) {} ((a,) => 1);",
    "import '\\\\u{1_2}'; import { 'k-v' as a, '\\uD83D\\uDE00' as b } from '\\uD800'; a, b, '\\uD800';",
    "import 'a' with { t\\u{79}pe: 'json', if: '\\\\8' }; export * as '\\u{1F600}' from 'a';",
    "import 'a' with { type: 'json', 'other': 'json' }; import('a', { with: { type: 1 } });",
    "var let = 1; let; { let; } using2: 1; for (const a of []) ;",
    "class A { #x; m() { return class { #x; n() { return this.#x; } }; } }",
    "class A { x = function () { return arguments; }; y() { return arguments; } prototype() {} static ['prototype2']() {} }",
    "class A extends B { constructor() { super(); (() => super.x)(); } x = super.y; static { super.z; } } ({ m() { super.x; } });",
    "class A extends null { constructor() { return () => super(); } }",
    "class A { constructor() {} ['constructor']() {} static get constructor() {} }",
    "var x; var x; function x() {} function x() {} { let x; { let x; } }",
    "function f(a) { var a; function a() {} { let a; } } (function a() { let a; }); let f2 = class f2 {};",
    "try {} catch (e) { var e; { let e; } } { function g() {} function g() {} } for (let i of i2) { let i; }",
    "if (a) function f() {} else function f() {}",
    "{ let f; if (a) function f() {} }",
    "l: for (;;) { l2: for (;;) { continue l; } } l: 1; l: 1; l: { (() => { l: 1; })(); class A { static { l: 1; } } }",
    "function* g() { (function yield() {}); } async function h() { (function await() {}); return class { x = await; }; }",
    "String.raw`\\1 \\u`; f`\\8`;",
    "for (var i = 0 in {}) ;",
    "export { x as static, x as await, x as let }; let x; export * as default from 'm';",
    "function yield() {} (function implements() {}); function f(...a) {} ((a, ...b) => 1); ({ m(...[a, b]) {} });",
    "class A { static get constructor() {} static *constructor2() {} get ['constructor']() {} }",
    "async function f(x = async () => await 1) { await x; class A { [await 1]() {} } for await (const y of x) ; }",
    "function* g() { yield; class A { [yield]() {} } function* h(x = function* () { yield; }) {} }",
    "async () => { await 1; }; async function f() { return () => async () => await 1; }",
    "if (a) { class A {} } while (a) { const b = 1; } l: { class A {} } switch (1) { case 1: { using a = b; } }",
    "for (;;) var x = 1; if (a) var y = 1; while (a) var z; l: var w; do var v = 1; while (a);",
    "if (a) function f() {} l: function g() {} l: for (;;) { while (a) { continue l; } break l; }",
    "class A { static { (function () { return arguments; })(); for (;;) { break; } x: { break x; } } }",
    "return; new.target; () => new.target; function f() { return new.target; }",
    "class A { x = new.target; static { new.target; } constructor() { return; } }",
    "switch (1) { case 1: break; } for (const a of b) { switch (a) { case 1: continue; } }",
  ] {
    let js = run(code);
    assert!(!js.starts_with("error:"), "{code}\n{js}");
  }
  // Only the file name, the parse mode or `import.meta` can tell that a file is a module.
  for (name, media_type, code) in [
    ("a.js", MediaType::JavaScript, "import.meta.url; return 1;"),
    ("a.js", MediaType::JavaScript, "import.meta.url; new.target;"),
    ("a.mjs", MediaType::Mjs, "return 1;"),
    ("a.mjs", MediaType::Mjs, "new.target;"),
    ("a.mjs", MediaType::Mjs, "function f() {} function f() {}"),
    ("a.mjs", MediaType::Mjs, "with (a) {}"),
    ("a.mts", MediaType::Mts, "return 1;"),
    ("a.ts", MediaType::TypeScript, "import type { A } from 'a'; return 1;"),
  ] {
    let js = transpile(name, media_type, code, Default::default());
    assert!(js.contains("is not allowed in an ES module"), "{code}\n{js}");
    // The body of an async function has no such rules.
    if !code.starts_with("with") && !code.contains("import.meta") {
      let options = TranspileOptions {
        var_decl_imports: true,
        ..Default::default()
      };
      let js = transpile(name, media_type, code, options);
      assert!(!js.starts_with("error:"), "{code}\n{js}");
    }
  }
  for code in [
    "const r = await f(); return r;",
    "import('a'); return 1;",
    "import.source('a'); function f() {} function f() {}",
  ] {
    let options = TranspileOptions {
      module_kind: Some(ModuleKind::Esm),
      ..Default::default()
    };
    let js = transpile("a.js", MediaType::JavaScript, code, options);
    assert!(!js.starts_with("error:"), "{code}\n{js}");
  }
  // An object could have attributes that no import has.
  let options = TranspileOptions {
    var_decl_imports: true,
    ..Default::default()
  };
  let code = "import { a } from 'a' with { type: 'json', type: 'json' }; a;";
  let js = transpile("a.js", MediaType::JavaScript, code, options);
  assert!(js.contains("Another import attribute has the same name"), "{js}");
  // A module has no function around it, but the body of an async function has one.
  for (code, message, position) in [
    (
      "import 'a'; return;",
      "A 'return' statement outside of a function",
      "1:13",
    ),
    ("import 'a'; new.target;", "'new.target' outside of a function", "1:13"),
    (
      "import 'a'; () => { new.target; };",
      "'new.target' outside of a function",
      "1:21",
    ),
  ] {
    let js = run(code);
    assert!(
      js.contains(message) && js.ends_with(&format!("at file:///a.js:{position}")),
      "{js}"
    );
    let options = TranspileOptions {
      var_decl_imports: true,
      ..Default::default()
    };
    let js = transpile("a.js", MediaType::JavaScript, code, options);
    assert!(!js.starts_with("error:"), "{js}");
  }
  // TypeScript code would only lose the import.
  let js = transpile(
    "a.js",
    MediaType::JavaScript,
    "import a from 'a'; let a;",
    Default::default(),
  );
  assert!(
    js.contains("'a' has already been declared") && js.ends_with(":1:24"),
    "{js}"
  );
  // Code that disappears does not matter.
  for code in [
    "type F = (arguments: any, eval: any, static: any) => void; interface yield {} declare let eval: any; f();",
    "function f(a: 1): void; function f(a: 2): void; function f(this: any, a: any) { 'use strict'; } f(1);",
    "class A { constructor(); constructor(a?: any) {} m(): void; m(a?: any) {} declare x: any; x2 = 1; }",
    "export interface A {} export type B = A; interface A {} class A {} namespace A {} enum E {} enum E {} namespace E {}",
    "declare namespace N { let a: any; const b: any; let static: any; } declare const x: any; declare const x2; f();",
    "abstract class A { abstract get x(): any; abstract set x(v); abstract m(): void; abstract m(a: any): void; }",
    "class A { m(@d(await f()) a: any) {} }",
    "function f(...a: any[], b: any): void; function f(...a: any[]) {} type T = (...a: any[], b: any) => void;",
    "(a: (...a: any[], b: any) => void) => 1; interface I { m(...a: any[], b: any): void; new (...a: any[], b: any): I; }",
    "if (f) interface I {} declare class C { get constructor(): any; }",
  ] {
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: false },
      ..Default::default()
    };
    let js = transpile("a.ts", MediaType::TypeScript, &format!("export {{}}; {code}"), options);
    assert!(!js.starts_with("error:"), "{code}\n{js}");
  }
}

#[test]
fn test_jsx_preserves_reserved_element_names() {
  let js = transpile(
    "a.jsx",
    MediaType::Jsx,
    "export const a = <static let=\"1\"><public/></static>;",
    Default::default(),
  );
  assert!(js.contains("<static let=\"1\"><public/></static>"), "{js}");
  // Without a JSX option, the names keep their hyphens.
  let code = "const a = <my-tag data-x=\"1\" xlink:href={b}><c-d aria-label/></my-tag>;\n";
  assert_eq!(code, transpile("a.jsx", MediaType::Jsx, code, Default::default()));
}

/// A script can have this variable in a static field, but V8 only accepts it in a function there.
#[test]
fn test_static_fields_with_await() {
  let run = |code: &str| {
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::Ecma,
      ..Default::default()
    };
    transpile("a.js", MediaType::JavaScript, code, options)
  };
  for (code, expected) in [
    (
      "class A { static x = await; }",
      "class A {\n  static x = (()=>await)();\n}\n",
    ),
    // Only the name needs a function, so that the value keeps its place and gets the name of the field.
    (
      "class A { static #x = [await]; }",
      "  static #x = [\n    (()=>await)()\n  ];\n",
    ),
    (
      "class A { static x = { a: await, await, get [await]() {} }; }",
      "    a: (()=>await)(),\n    await: (()=>await)(),\n    get [(()=>await)()] () {}\n",
    ),
    (
      "class A { static x = (1, await); }",
      "  static x = (1, (()=>await)());\n",
    ),
    (
      "class A { static x = (a = await) => a; }",
      "  static x = (a = (()=>await)())=>a;\n",
    ),
    (
      "class A { static [k] = class { [await]() {} }; }",
      "  static [k] = class {\n    [(()=>await)()]() {}\n  };\n",
    ),
    (
      "class A { static x = await(1) + await.y; }",
      "  static x = (()=>await)()(1) + (()=>await)().y;\n",
    ),
    (
      "class A { static x = typeof await; }",
      "  static x = (()=>typeof await)();\n",
    ),
    (
      "class A { static x = [await++, await = () => 1, { await } = y]; }",
      "    (()=>await++)(),\n    (()=>await = ()=>1)(),\n    (()=>({ await } = y))()\n",
    ),
    (
      "class A { static x = class await { static y = await; }; }",
      "  static x = (()=>class await {\n      static y = (()=>await)();\n    })();\n",
    ),
    (
      "class A { static x = (_arg, await, a = 1) => await; }",
      "  static x = (_arg1, _arg2, _arg3 = void 0)=>((_arg, await, a = 1)=>await)(_arg1, _arg2, _arg3);\n",
    ),
    // No iterator of the program runs.
    (
      "class A { static x = (a, ...await) => await; }",
      "  static x = (_arg, ..._arg1)=>((a, await)=>await)(_arg, _arg1);\n",
    ),
    (
      "class A { static x = (...[await, b]) => await; }",
      "  static x = (..._arg)=>(([await, b])=>await)(_arg);\n",
    ),
    // The code of an `eval()` cannot see the parameters.
    (
      "class A { static x = (await) => eval('typeof _arg + \\\\x5farg1'); }",
      "  static x = (_arg2)=>((await)=>",
    ),
    // The generated call is no argument list of `new`.
    (
      "class A { static x = new await(); static #y = new await.B(1); static z = new await; }",
      "  static x = new ((()=>await)())();\n  static #y = new ((()=>await)().B)(1);\n  static z = new ((()=>await)());\n",
    ),
    (
      "class A { static x = new await`a`(); static y = new (await)(await); static z = new b[await](); }",
      "  static x = new ((()=>await)()`a`)();\n  static y = new ((()=>await)())((()=>await)());\n  static z = new b[(()=>await)()]();\n",
    ),
    (
      "class A { static accessor x = await; }",
      "  static #_x = (()=>await)();\n",
    ),
    (
      "class A { @d static x = await; }",
      "    static x = _runInitializers(this, _init_x, (()=>await)());\n",
    ),
    // The late static fields of a class are the ones of an object.
    ("@d class A { static x = await; }", "          x = await;\n"),
  ] {
    let js = run(code);
    assert!(js.contains(expected), "{code}\n{js}");
    assert!(!run(&js).starts_with("error"), "{js}");
  }
  for code in [
    "class A {\n  static x = ()=>await;\n  static y = function(a = await) {};\n  z = await;\n}\n",
    "class A {\n  static x = {\n    a () {\n      return await;\n    }\n  };\n  static [await] = 1;\n}\n",
  ] {
    assert_eq!(code, run(code));
  }
  let js = transpile(
    "a.mjs",
    MediaType::Mjs,
    "class A { static x = await; }",
    Default::default(),
  );
  assert!(js.starts_with("error: "), "{js}");
}

/// The methods with the same key, as far as it is known.
#[test]
fn test_ecma_decorators_with_equal_keys() {
  let run = |code: &str| {
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::Ecma,
      ..Default::default()
    };
    transpile("a.js", MediaType::JavaScript, code, options)
  };
  for (code, is_hidden) in [
    ("class A { @d a() {} b() {} }", false),
    ("class A { @d a() {} static a() {} }", false),
    ("class A { @d a() {} [k]() {} }", true),
    ("class A { [k]() {} b() {} @d a() {} }", true),
    ("class A { a() {} b() {} @d a() {} }", true),
    ("class A { a() {} a() {} @d b() {} }", false),
    ("class A { @d get a() {} set a(v) {} }", false),
    ("class A { @d get a() {} set a(v) {} get a() {} }", true),
    ("class A { @d get a() {} get [k]() {} }", true),
    ("class A { @d get a() {} set [k](v) {} }", false),
    ("class A { @d accessor a; set a(v) {} }", true),
    ("class A { @d [1]() {} '1'() {} }", true),
    // A program can replace `Symbol`.
    (
      "class A { @d [Symbol.iterator]() {} [Symbol.asyncIterator]() {} }",
      true,
    ),
    ("class A { @d x; [Symbol.iterator]() {} a() {} }", false),
    // The temporary key of a private method is one of the class.
    ("class A { @d #a() {} [k]() {} }", true),
    ("class A { @d #a() {} b() {} }", true),
  ] {
    let js = run(code);
    assert_eq!(
      is_hidden,
      js.contains("_method = _takeMethod(this.prototype, _methodKey, "),
      "{code}\n{js}"
    );
  }
}

/// A temporary key is different from all known ones, and no method with an unknown one has it at the same time.
#[test]
fn test_ecma_decorators_with_temporary_keys() {
  let run = |code: &str| {
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::Ecma,
      ..Default::default()
    };
    transpile("a.js", MediaType::JavaScript, code, options)
  };
  for (code, expected) in [
    (
      "class A { @d #a() {} _method() {} static ['_method1'] = 1; }",
      &[
        "var _method2Key = \"_method2\";\n",
        "const _method = _takeMethod(this.prototype, _method2Key, \"#a\");",
        "    [_method2Key]() {}\n",
      ][..],
    ),
    (
      "class A { @d #a() {} [k]() {} }",
      &[
        "_method1 = _takeMethod(this.prototype, _method1Key, _key);",
        "_defineMethod(this.prototype, _key, _method1);",
      ],
    ),
    // The last decorators run in the key of a method, which has a name of its own, too.
    (
      "class A { static [k]() {} @d(this) x; }",
      &[
        "_defineMethod(this, _key, _method);",
        "      delete this[_hostKey];\n",
        "    static [(_key = _toKey(k, true), _decorators = [\n      void 0,\n      d(this)\n    ], _hostKey)]() {}\n",
      ],
    ),
    (
      "function* f() { class A { static accessor [k] = 1; @d(yield) x; } }",
      &["static get [_methodKey]() {", "delete this[_hostKey];"],
    ),
    // Only these keys can be `prototype`, and the class would not see that.
    (
      "class A { @d static [Symbol.iterator]() {} static ['prototype']() {} }",
      &[
        "_key = _toKey(Symbol.iterator, true);",
        "_key1 = _toKey('prototype', true);",
      ],
    ),
    (
      "@d class A { static ['prototype'] = 1; static [`prototype`] = 2; [k] = 3; }",
      &["_key = _toKey('prototype', true), _key1 = _toKey(`prototype`, true), k)] = 3;"],
    ),
    (
      "class A { @d static ['prototype']() {} }",
      &["static [(_decorators = [", "], _key = _toKey('prototype'))]() {}\n"],
    ),
  ] {
    let js = run(code);
    for expected in expected {
      assert!(js.contains(expected), "{code}\n{expected}\n{js}");
    }
    assert!(!js.contains("Symbol("), "{js}");
  }
}

/// `super` belongs to the original class, whatever its base class is at that time.
#[test]
fn test_ecma_decorators_with_static_super() {
  let run = |code: &str| {
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::Ecma,
      ..Default::default()
    };
    transpile("a.js", MediaType::JavaScript, code, options)
  };
  let js = run("@d class A extends B { static x = super.x; static [k] = () => super.y; static z = 1; }");
  for expected in [
    "x = _call(_static, this);\n",
    "[_key] = _call(_static1, this);\n",
    "z = 1;\n",
    "static #_static() {\n        return super.x;\n",
    "[_key]: ()=>super.y\n        })[_key];\n",
  ] {
    assert!(js.contains(expected), "{expected}\n{js}");
  }
  assert!(!js.contains("_withSuper"), "{js}");
  // The code of an `eval()` can use it, but not the `arguments` of a method.
  let js = run("@d class A extends B { static { a; } static { eval('super.x'); } static { super.y; } }");
  assert!(js.contains("_withSuper(class extends _returnObject {"), "{js}");
  assert_eq!(2, js.matches("static #_static").count(), "{js}");
  // The other uses next to it stay in the original class.
  let js = run(
    "@d class A extends B { static x = (eval('0'), super[k()] = super.b(...c, () => super.d)); static { eval('1'); [super.y] = [super.z?.(1)]; } }",
  );
  for expected in [
    "_call(_super2, this, ()=>k(), ()=>_call(_call(_super, this), this, ...c, ()=>_call(_super1, this)))",
    "[_call(_super3, this).value] = [",
    "_bind(_call(_super4, this), this)?.(1)",
    "static #_super2(_part, _part1) {\n        return super[_part()] = _part1();\n",
    "static #_super() {\n        return super.b;\n",
    "static #_super1() {\n        return super.d;\n",
    "static #_super3() {\n        return _createReference(()=>super.y, (_value)=>super.y = _value);\n",
    "static #_super4() {\n        return super.z;\n",
  ] {
    assert!(js.contains(expected), "{expected}\n{js}");
  }
  // An async arrow function waits itself.
  for (code, expected) in [
    ("super.a(await b)", "_call(_call(_super, this), this, await b)"),
    ("super.a?.(await b).c", "_bind(_call(_super, this), this)?.(await b).c"),
    (
      "(super.a?.(await b)).c",
      "(_bind(_call(_super, this), this)?.(await b)).c",
    ),
    ("super.a`${await b}`", "_bind(_call(_super, this), this)`${await b}`"),
    ("super[await b]", "_call(_super, this, await b)"),
    ("super.a ??= await b", "_call(_super, this).value ??= await b"),
    ("super[a()] += await b", "_call(_super, this, a()).value += await b"),
  ] {
    let js = run(&format!(
      "@d class A extends B {{ static x = (eval('0'), async () => {code}); }}"
    ));
    assert!(js.contains(&format!("async ()=>{expected})")), "{code}\n{js}");
  }
}

/// A quoted attribute has no escape sequences.
#[test]
fn test_jsx_attributes_with_backslashes() {
  let run = |code: &str| transpile("a.jsx", MediaType::Jsx, code, Default::default());
  for code in [
    "const a = <b c=\"C:\\users\"/>;\n",
    "const a = <b c='\\x' d=\"\\8\"/>;\n",
    "export const a = <b c=\"\\u{1_2}\">\\u</b>;\n",
  ] {
    assert_eq!(code, run(code));
  }
  for code in [
    "const a = <b c={\"\\u{1_2}\"}/>;",
    "export const a = <b c={d = \"\\8\"}/>;",
    "const a = <b>{\"\\u{1_2}\"}</b>;",
  ] {
    assert!(run(code).starts_with("error: "), "{code}");
  }
  // A template has the value of the string, but not its spelling.
  let run = |code: &str| {
    let options = TranspileOptions {
      jsx: Some(JsxRuntime::Precompile(Default::default())),
      ..Default::default()
    };
    transpile("a.jsx", MediaType::Jsx, code, options)
  };
  for (value, message) in [
    ("{\"\\u{1_2}\"}", "escape sequence"),
    ("{(\"\\u{1_2}\")}", "escape sequence"),
    ("{\"\\8\"}", "is not allowed in an ES module"),
    ("{010}", "in strict mode"),
    ("{-010}", "in strict mode"),
  ] {
    for code in [
      format!("export default <b>{value}</b>;"),
      format!("export default <b c={value}/>;"),
      format!("export default <b><a.b>{value}</a.b></b>;"),
    ] {
      let js = run(&code);
      assert!(js.starts_with("error: ") && js.contains(message), "{code}\n{js}");
    }
  }
  let code = "export default <b c=\"\\u{1_2}\" d='\\8'>\\8{\"\\\\8\"}{8}</b>;";
  let js = run(code);
  assert!(js.contains("_jsxTemplate`") || js.contains("$$_tpl"), "{code}\n{js}");
  // A script can have such a string, but not with the import of the runtime.
  for code in ["const a = <b>{\"\\8\"}</b>;", "const a = <b c={\"\\9\"}/>;"] {
    let js = run(code);
    assert!(
      js.starts_with("error: ") && js.contains("the import of the JSX runtime makes the file one"),
      "{code}\n{js}"
    );
    for (module_kind, var_decl_imports) in [(ModuleKind::Cjs, false), (ModuleKind::Esm, true)] {
      let options = TranspileOptions {
        jsx: Some(JsxRuntime::Precompile(Default::default())),
        module_kind: Some(module_kind),
        var_decl_imports,
        ..Default::default()
      };
      let js = transpile("a.jsx", MediaType::Jsx, code, options);
      assert!(!js.starts_with("error"), "{code}\n{js}");
    }
  }
}

#[test]
fn test_ecma_decorators_keep_classes_in_place() {
  let run = |media_type, code: &str| {
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::Ecma,
      ..Default::default()
    };
    let js = transpile("a", media_type, code, options);
    assert!(!js.starts_with("error"), "{code}\n{js}");
    assert_javascript(&js);
    js
  };
  // Without decorators and accessors, nothing changes.
  for code in [
    "const f = (k)=>class {\n    [k()]() {}\n    \"a b\"() {}\n    1 = 1;\n    [(x, y)]() {}\n  };\n",
    "async function f() {\n  return async (k)=>class {\n      [await k]() {}\n    };\n}\n",
  ] {
    assert_eq!(code, run(MediaType::JavaScript, code));
  }
  // The keys of other classes stay the same, too.
  let code = "class A { [a()]() {} 'b c' = 1; 2() {} [d]() {} } class B { @e() m() {} }";
  let js = run(MediaType::JavaScript, code);
  assert!(
    js.contains("class A {\n  [a()]() {}\n  'b c' = 1;\n  2() {}\n  [d]() {}\n}"),
    "{js}"
  );
  for (code, expected) in [
    // The first static block evaluates the decorators if nobody can notice.
    (
      "class A { @d m() {} @e() static n = 1; }",
      &[
        "let A = (()=>{\n",
        "  return class A {\n    static{\n      const _decorators = [\n        void 0,\n        d\n      ], _decorators1 = [\n        void 0,\n        e()\n      ];\n",
        "    m() {}\n    static n = _runInitializers(this, _init_n, 1);\n    static{\n      _runInitializers(this, _extra_n);\n    }\n",
      ][..],
    ),
    // No variable has to outlive a class with a decorated static method.
    (
      "class A { @d static m() {} }",
      &["\nclass A {\n  static{", "_applyDecorators(this, \"m\", \"method\", "],
    ),
    // Otherwise the next key does it.
    (
      "let d; class A { @d m() {} [d = 1] = 2; }",
      &[
        "    m() {}\n    [(_decorators = [\n      void 0,\n      d\n    ], d = 1)] = (_runInitializers(this, _extra), 2);\n",
      ],
    ),
    (
      "class A { [k()]() {} @d(this) #x; }",
      &[
        "    static [(_decorators = [\n      void 0,\n      d(this)\n    ], _hostKey)]() {}",
        "delete this[_hostKey];",
      ],
    ),
    // The receiver of a decorator is evaluated once.
    (
      "class A { @a.b.c() @a.b.c m() {} }",
      &[
        "void 0,\n",
        "        a.b.c(),\n        _object = a.b,\n        _object.c\n",
      ],
    ),
    (
      "class A { @a.b m() {} }",
      &[
        "  let _object, _extra = [];\n",
        "        _object = a,\n        _object.b\n",
      ],
    ),
    (
      "({ f() { class A { @(a[b()]) m() {} @(a?.b) n() {} @(super.c) o() {} @(this.d) p() {} } } });",
      &[
        "_object = a,",
        "_object[b()]",
        "_object?.b",
        "          this,\n          super.c\n",
        "          this,\n          this.d\n",
      ],
    ),
    // An optional chain can end before the receiver, and the function in it can have a receiver, too.
    (
      "class A { @(a?.b.c) m() {} }",
      &[
        "(_base = a) === null || _base === void 0 ? void 0 : _object = _base.b,",
        "_base === null || _base === void 0 ? void 0 : _object.c\n",
      ],
    ),
    (
      "class A { @(a.b?.(1).c) m() {} }",
      &[
        "(_object = a, (_base = _object.b) === null || _base === void 0) ? void 0 : _object = _call(_base, _object, 1),",
      ],
    ),
    // The decorators can replace the class.
    (
      "@d class A { @e() static [k()] = 1; m() { return A; } }",
      &[
        "let A = (()=>{\n",
        "    \"A\": class {\n",
        "        _static = class extends _returnObject {\n          [_key] = _runInitializers(this, _init, 1);\n        };\n",
        "  const A = _class;\n  new _static(A);\n  _runInitializers(A, _extra);\n  _runInitializers(A, _classExtra);\n",
      ],
    ),
    // Static fields and blocks keep their rules. Only a field tells `eval()` that there are no `arguments`.
    (
      "@d class A extends B { static x = super.x; static { f(this); } static y = eval('A'); static #z = eval('1'); static #w = 1; static { eval('2'); } }",
      &[
        "_static = this.#_static;\n",
        "_static1 = class extends _returnObject {\n            x = _call(_static, this);\n          };\n",
        "_static2 = this.#_static1;\n",
        "_static3 = _withSuper(class extends _returnObject {\n            y = eval('A');\n          }, this);\n",
        "#_static2 = _value = eval('1');\n",
        "#_static3 = (()=>{\n",
        "#z = (new _static1(this), _call(_static2, this), new _static3(this), new _static4(this), _value);\n",
        "    #w = 1;\n",
        "  const A = _class;\n  new _Statics(A);\n  new _static5(A);\n",
        "static #_static() {\n          return super.x;\n        }\n",
      ],
    ),
    // The name of a class has no value while its decorators run.
    (
      "class A { @d m() { return A; } static x = 1; static #y = 2; }",
      &[
        "  const _Statics = class extends _returnObject {\n    static [(_class = ({\n      \"A\": class {\n",
        "  const A = _class;\n  new _Statics(A);\n  return A;\n",
      ],
    ),
    (
      "class A { @d m() { return A; } }",
      &["  const A = {\n    \"A\": class {\n", "  }[\"A\"];\n  return A;\n"],
    ),
    (
      "class A { @d static m() { eval('A'); } }",
      &["  const A = {\n    \"A\": class {\n"],
    ),
    // Its static fields and blocks run after them.
    (
      "class A { @d static x = A; static { f(A); } }",
      &[
        "  return class A {\n",
        "    static x = _runInitializers(this, _init_x, A);\n",
      ],
    ),
    // The private static members have to work for the original class and for the final one.
    (
      "@d class A { static #x = 1; static #m() { return A.#x; } }",
      &[
        "  const _Statics = class extends _returnObject {\n    static [(_Methods = class extends _returnObject {\n",
        "      get #m() {\n        return _m;\n      }\n",
        "    #x = 1;\n",
        "  new _Methods(_original);\n  _apply();\n  const A = _class;\n  if (A !== _original) new _Methods(A);\n  new _Statics(A);\n",
      ],
    ),
    (
      "class A { accessor [k()] = 1; }",
      &["get [_key = _toKey(k())]()", "set [_key](_value)", "#_accessor = 1;"],
    ),
    (
      "class A { accessor x; static accessor #y = 1; #_x; }",
      &["return this.#_x1;", "  static #_y = 1;", "  static get #y() {"],
    ),
    // The last initializers of a derived class run after `super()`, which can return the same object again.
    (
      "class A { @d m() {} }",
      &["    #_init = _runInitializers(this, _extra);\n"],
    ),
    (
      "class A extends B { @d m() {} }",
      &["    constructor(){\n      _runInitializers(super(..._iterate(arguments)), _extra);\n    }\n"],
    ),
    // Such an object cannot get private fields of the class again anyway.
    (
      "class A extends B { @d m() {} #x; n() {} }",
      &["    #x = (_runInitializers(this, _extra), void 0);\n    n() {}\n  };\n"],
    ),
    (
      "class A extends B { @d x; constructor() { eval('super()'); } }",
      &[
        "      constructor(){\n        eval('super()');\n      }\n",
        "      #_init = _runInitializers(this, _extra_x);\n",
      ],
    ),
    (
      "class A extends B { @d x; constructor() { const f = () => super(); class C extends super() {} } }",
      &[
        "(_runInitializers(super(), _extra_x), this)",
        "class C extends (_runInitializers(super(), _extra_x), this) {",
      ],
    ),
    // A private method cannot change. The original one keeps `super`.
    (
      "class A extends B { @d #m() { return super.m(); } }",
      &[
        "    get #m() {\n      return _m;\n    }\n",
        "    [_methodKey]() {\n      return super.m();\n    }\n",
      ],
    ),
    // Each method keeps its own function until its decorators ran.
    (
      "class A { @d x() {} y() {} x() {} }",
      &["_method2 = _takeMethod(this.prototype, _method2Key, \"x\");\n"],
    ),
    (
      "class A { @d x() {} static [k]() {} get y() {} @d set y(v) {} }",
      &[
        "    x() {}\n",
        "    static [(_decorators = [\n      void 0,\n      d\n    ], k)]() {}\n    get y() {}\n    set y(v) {}\n",
      ],
    ),
    // A class that waits or yields stays in its function, as a part of another one that holds its variables.
    (
      "async () => class { @d(await a) x; @e [k()] = 1; }",
      &[
        "async ()=>{\n  let _key, _decorators, _decorators1, _class, _apply, _Scope;\n  return (class {\n",
        "    static [(_class = (0, class {\n",
        "        d(await a)\n",
        "      #_init = _runInitializers(this, _Scope._extra);\n    }), \"_\")];\n",
        "    static _extra_x = [];\n",
        "    static{\n      _Scope = this;\n      _apply();\n      _Scope._value = _class;\n    }\n  })._value;\n};\n",
      ],
    ),
    (
      "function* f() { @(yield) class A extends (yield 1) { [yield 2]() {} [this.k(arguments)]() {} } }",
      &[
        "  let A = (class {\n    static [(_classDecorators = [\n      void 0,\n      (yield)\n    ], _classExtra = [], ",
        "class A extends (yield 1) {",
        "[yield 2]() {}",
        "[this.k(arguments)]() {}",
      ],
    ),
    (
      "async function* f() { 'use strict'; class A { @(await a) x; @(yield) async y() { A = 1; } } }",
      &[
        "  'use strict';\n  let _decorators, _decorators1, _class, _apply, _Scope;\n  let A = (class {\n",
        "            _Scope._A = _value;\n          }\n        })._ = 1;\n",
        "    static get _A() {\n      return _Scope._read();\n    }\n",
        "      _Scope._read = ()=>A;\n",
      ],
    ),
    // Each iteration of a loop has its own variables.
    (
      "async () => { for (;;) { class A { @d x; [await a]() {} } } }",
      &[
        "  for(;;){\n    let _decorators, _class, _apply, _Scope;\n    let A = (class {\n",
        "_runInitializers(this, _Scope._init_x, ",
      ],
    ),
    (
      "async () => { while (a) f(class { @d x; [await a]() {} }); }",
      &["  while(a){\n    let _decorators, _class, _apply, _Scope;\n    f((class {\n"],
    ),
    // The head of a loop becomes a part of its body, so that each iteration has its own variables.
    (
      "async () => { while (class { @d x; [await a]() {} }); }",
      &[
        "  for(;;){\n    let _decorators, _class, _apply, _Scope;\n    if (!(class {\n",
        "_runInitializers(this, _Scope._init_x, ",
      ],
    ),
    (
      "async () => { a: do b(); while (class { @d x; [await a]() {} }); }",
      &[
        "  let _next;\n  a: for(_next = false;;){\n",
        "    if (_next && !(class {\n",
        "    _next = true;\n    b();\n",
      ],
    ),
    (
      "async () => { for (const a = 0; a < 1; f(class { @d x; [await a]() {} })) b(); }",
      &[
        "  for(const a = 0, _start = _next = false;;){\n",
        "    if (_next) f((class {\n",
        "    _next = true;\n    if (!(a < 1)) break;\n    b();\n",
      ],
    ),
    (
      "async () => { for (const { a = class { @d x; [await a]() {} } } of b) c(); }",
      &["  for (const _item of b){\n", "    const { a = (class {\n"],
    ),
    (
      "async () => { class A { @d x; [await f(() => A)]() {} } }",
      &[
        "  let A = (class {\n",
        "_Scope = {\n      get _A () {\n        let A = A;\n",
        "await f(()=>_Scope._A)",
      ],
    ),
    (
      "async () => { class A extends f(() => A, await a) { @d x; } }",
      &["  let A = (class {\n", "class A extends f(()=>_Scope._A, await a) {\n"],
    ),
    // The object of the loop can use the variables, but they never have a value there.
    (
      "async () => { a: for (const { b = class { @d x; [await a]() {} } } of [{ b }]) continue a; }",
      &[
        "  {\n    let _items;\n    do {\n      _items = [\n        {\n          b\n        }\n      ];\n      break;\n      let b;\n    }while (false)\n    a: for (const _item of _items){\n",
      ],
    ),
    (
      "async () => { for (let { b = class { @d x; [await a]() {} }, c } in f(() => c)) ; }",
      &[
        "do {\n      _items = f(()=>c);\n      break;\n      let b, c;\n    }while (false)\n    for(const _item in _items){\n",
      ],
    ),
    (
      "async () => { for (var { b = class { @d x; [await a]() {} } } of [{ b }]) ; }",
      &["  for (const _item of [\n"],
    ),
    (
      "async () => { while (a) { async () => { class A { @d x; [await a]() {} } } } }",
      &["      let A = (class {\n", "          _Scope = this;\n"],
    ),
    (
      "function* f() { return class { accessor [yield] }; }",
      &["  return class {\n    get [_key = _toKey((yield))]() {\n"],
    ),
    // A name in JSX and a call of the class do not use the scope as `this`.
    (
      "async () => class A { @d x() { return [A, { A }, A(), A?.(), A``, A.b()]; } [await 1]() {} }",
      &[
        "          _Scope._A,\n          {\n            A: _Scope._A\n          },\n",
        "          (0, _Scope._A)(),\n          (0, _Scope._A)?.(),\n          (0, _Scope._A)``,\n          _Scope._A.b()\n",
      ],
    ),
    // All code of a class has strict mode.
    ("@(x = 1, d) class A {}", &["let A = (()=>{\n  \"use strict\";\n"]),
    // Names stay.
    ("const A = @d class {};", &["\"A\": class {"]),
    ("const A = (@d class {});", &["\"A\": class {"]),
    (
      "const o = { [k()]: @d class {} };",
      &[
        "var _key;\n",
        "[_key = _toKey(k())]: ((_name)=>{\n",
        "        const _className = _setName(this, _name);\n",
        "  })(_key)\n",
      ],
    ),
    (
      "class A { @d x = () => 1; }",
      &["_runInitializers(this, _init_x, {\n      \"x\": ()=>1\n    }[\"x\"])"],
    ),
    (
      "class A { @d __proto__ = () => 1; @d x = class { static name() {} }; }",
      &["[\"__proto__\"]: ()=>1\n", "_runInitializers(this, _init_x, class {\n"],
    ),
    (
      "export default @d class {}",
      &["export default (()=>{\n", "\"default\": class {"],
    ),
    (
      "export default (class { @d x; });",
      &["export default (()=>{\n", "\"default\": class {"],
    ),
    (
      "export default @d class A {}",
      &["let A = (()=>{\n", "export { A as default };\n"],
    ),
    ("export @d class A {}", &["export let A = (()=>{\n"]),
    (
      "export default class { @d static m() {} }",
      &["export default class {\n  static{\n"],
    ),
  ] {
    let js = run(MediaType::JavaScript, code);
    for expected in expected {
      assert!(js.contains(expected), "{code} {expected}\n{js}");
    }
  }
  // The decorators of an asynchronous method belong to the code around the class.
  let js = run(
    MediaType::JavaScript,
    "function* f() { class A { @(class { @d m() {} [yield]() {} }, d) async m() {} } }",
  );
  assert!(
    js.matches(" = this;\n").count() == 2 && js.matches("  let _").count() == 1,
    "{js}"
  );
  // An assignment to the name of the class fails after its value, and only then the time tells how.
  let js = run(
    MediaType::JavaScript,
    "function* f() { class A { @d x; [yield]() { A = 1; [A = 2] = b; ({ A } = b); for (A of b); A += 3; A++; } } }",
  );
  let target = "({\n          set _ (_value){\n            _Scope._A = _value;\n          }\n        })._ = 1;\n";
  for expected in [
    target,
    "        _Scope._A += 3;\n        _Scope._A++;\n",
    "    static set _A(_value) {\n      _Scope._write(_value);\n    }\n",
    "      _Scope._write = (_value)=>A = _value;\n",
  ] {
    assert!(js.contains(expected), "{expected}\n{js}");
  }
  assert_eq!(4, js.matches("            _Scope._A = _value;\n").count(), "{js}");
  // Parentheses around the name do not change that. A class without a name still gets the one of the variable.
  let js = run(
    MediaType::JavaScript,
    "function* f() { class A { @d x; [yield]() { [(A) = 1] = b; ({ c: (A) = 2 } = b); (A) += 3; A = class {}; [A = class {}] = b; ({ A = class {} } = b); } } }",
  );
  assert_eq!(5, js.matches("_Scope._A = _value;\n").count(), "{js}");
  assert_eq!(3, js.matches("\"A\": class {").count(), "{js}");
  assert!(
    js.contains("_Scope._A += 3;") && js.contains("static set _A(_value) {"),
    "{js}"
  );
  // The object of the statement cannot replace the variables.
  let js = run(
    MediaType::JavaScript,
    "function* f() { with (@d class { [yield 1]() {} }) { class A { @d x; [yield 2]() {} } } }",
  );
  assert!(
    js.contains("  let _classDecorators, ")
      && js.contains("{\n    let _decorators, _class, _apply, _Scope;\n    let A = "),
    "{js}"
  );
  // Another name for the variable does not set the prototype.
  for code in [
    "function* f() { class __proto__ { @d x; [yield]() { return { __proto__ }; } } }",
    "function f() { let __proto__ = 1; { let __proto__ = 2; g({ __proto__ }); } }",
  ] {
    let js = run(MediaType::JavaScript, code);
    assert!(js.contains("[\"__proto__\"]: "), "{js}");
  }
  // The variables of the module are the ones of the file.
  let js = run(MediaType::Mjs, "class A { @d x; [await 1]() {} }");
  assert!(js.contains("\nvar _decorators, _class, _apply, _Scope;\n"), "{js}");
  // The numbers of the generated private names go on, without the ones of the file.
  let js = run(
    MediaType::JavaScript,
    "class A { static #_init; @d m() {} } class B { static #_init2; @d m() {} } class C { @d m() {} }",
  );
  for name in ["#_init1 = ", "#_init3 = ", "#_init4 = "] {
    assert_eq!(1, js.matches(name).count(), "{js}");
  }
  // The export of a namespace is a property, which does not name a class.
  let js = run(MediaType::TypeScript, "namespace N { export const C = @d class {}; }");
  assert!(
    js.contains("N.C = (()=>{\n") && js.contains("_class = _applyDecorators(this, \"\", \"class\", "),
    "{js}"
  );
  // Types have no code.
  let js = run(
    MediaType::TypeScript,
    "class A { declare [a()]: 1; @d() m(): void {} m2(): void; m2() {} [b()]?: number; } export default @d class {}",
  );
  assert!(!js.contains("a()") && js.contains("], b())] = "), "{js}");
}

/// The static code of a decorated class becomes a method, where more would be possible.
#[test]
fn test_ecma_decorators_with_invalid_static_code() {
  for (code, message, position) in [
    (
      "@d class A { static { return 1; } }",
      "A static block has no 'return' statement",
      "1:23",
    ),
    (
      "@d class A { static { if (1) { return; } } }",
      "A static block has no 'return' statement",
      "1:32",
    ),
    (
      "@d class A { static { arguments; } }",
      "'arguments' is only allowed in functions",
      "1:23",
    ),
    (
      "@d class A { static x = () => arguments; }",
      "'arguments' is only allowed in functions",
      "1:31",
    ),
    (
      "@d class A { static { class B { [arguments]() {} } } }",
      "'arguments' is only allowed in functions",
      "1:34",
    ),
    (
      "@d class A { static { await; } }",
      "The name 'await' is not allowed here",
      "1:23",
    ),
    // The lowered class would separate or rename these members.
    (
      "@d class A { static #a; #a; }",
      "Private name '#a' has already been declared",
      "1:25",
    ),
    (
      "class A { @d #a() {} set #a(v) {} }",
      "Private name '#a' has already been declared",
      "1:26",
    ),
    (
      "@d class A { static #a() {} static set #a(v) {} }",
      "Private name '#a' has already been declared",
      "1:40",
    ),
    (
      "class A { @d get constructor() {} [k]() {} }",
      "A constructor cannot be a getter",
      "1:18",
    ),
    (
      "class A { @d static prototype() {} static [k]() {} }",
      "A class cannot have a static member with the name 'prototype'",
      "1:21",
    ),
    (
      "@d class A { static prototype = 1; }",
      "A class cannot have a static member with the name 'prototype'",
      "1:21",
    ),
    (
      "@d class A { static \\u0023x = 1; }",
      "'#x' is not a valid name",
      "1:21",
    ),
    // The decorators have strict mode, too.
    (
      "@(function (a, a) {}) class A {}",
      "Another parameter 'a' is not allowed in strict mode",
      "1:16",
    ),
    ("@('\\8', d) class A {}", "is not allowed in strict mode", "1:3"),
    (
      "@((eval) => 1) class A {}",
      "Another value for 'eval' is not allowed in strict mode",
      "1:4",
    ),
    (
      "@(() => { with (o) x; }) class A {}",
      "A 'with' statement is not allowed in strict mode",
      "1:11",
    ),
    // Other expressions need parentheses.
    ("@o?.d class A {}", "A decorator needs parentheses", "1:1"),
    ("class A { @o?.d() x; }", "A decorator needs parentheses", "1:11"),
    ("class A { @d`` x; }", "A decorator needs parentheses", "1:11"),
    ("class A { @(d)() x; }", "A decorator needs parentheses", "1:11"),
    // The changed classes come first.
    (
      "class B { #b; #b; } @d class A { static { await; } }",
      "The name 'await' is not allowed here",
      "1:43",
    ),
    (
      "class B { #b; #b; } @d class A {}",
      "Private name '#b' has already been declared",
      "1:15",
    ),
  ] {
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::Ecma,
      ..Default::default()
    };
    let js = transpile("a.js", MediaType::JavaScript, code, options);
    assert!(
      js.starts_with("error:") && js.contains(message) && js.contains(&format!("a.js:{position}")),
      "{code}\n{js}"
    );
  }
  for code in [
    "@d class A { static { function f() { return arguments; } (() => { return 1; })(); } }",
    "@d class A { static { class B { m() { return arguments; } } async function f() { await 1; } } }",
    "@d class A { static x = () => await; static { () => await; } static y = await; }",
    "@d class A { static get #a() {} static set #a(v) {} static ['prototype']() {} ['constructor'] = 1; }",
    "function* f() { (class A { @d(yield) x; [(() => A)()]() {} static [yield] = 1; }); }",
    "async () => { @d class A { #x; [(o => o.#x, await 1)]() {} } }",
    "@o.d class A { @o.a.b(c) x; #p; @(o?.d) y; @(o[d]) z; @(d()()) a; @ (d``) b; @/**/d c; }",
    "class A { #d; m() { @a.#d class B { @a.#d.e(1) x; } } }",
  ] {
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::Ecma,
      ..Default::default()
    };
    let js = transpile("a.js", MediaType::JavaScript, code, options);
    assert!(!js.starts_with("error:"), "{code}\n{js}");
  }
}

/// The parser drops decorators before other code.
#[test]
fn test_decorators_at_invalid_positions() {
  let run = |media_type, code: &str, decorators: &DecoratorsTranspileOption| {
    let options = TranspileOptions {
      decorators: decorators.clone(),
      ..Default::default()
    };
    transpile("a.ts", media_type, code, options)
  };
  let options = [
    DecoratorsTranspileOption::None,
    DecoratorsTranspileOption::Ecma,
    DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: false },
  ];
  for (code, position) in [
    ("class A { @d constructor() {} }", "1:11"),
    ("class A { @d static {} }", "1:11"),
    ("@d const f = 1;", "1:1"),
    ("@d function f() {}", "1:1"),
    ("@d async function f() {}", "1:1"),
    ("a; @d if (a) {}", "1:4"),
    ("@d export const a = 1;", "1:1"),
    ("@d export function f() {}", "1:1"),
    ("@d export default 1;", "1:1"),
    ("@d @e a;", "1:4"),
    // Only the parameters of a class member can have decorators.
    ("const o = { m(@d a) {} };", "1:15"),
    ("const o = { async *[k](a, @d b) {} };", "1:27"),
    ("class A { m() { return { m(@d a) {} }; } }", "1:28"),
    ("class A { x = { m(@d a) {} }; }", "1:19"),
  ] {
    for (media_type, decorators) in [MediaType::Mjs, MediaType::Mts]
      .into_iter()
      .flat_map(|media_type| options.iter().map(move |options| (media_type, options)))
    {
      let js = run(media_type, code, decorators);
      assert!(
        js.contains("Decorators are not valid here") && js.ends_with(&format!("a.ts:{position}")),
        "{code}\n{js}"
      );
    }
  }
  for code in [
    "@d enum E {}",
    "@d interface I {}",
    "@d namespace N { f(); }",
    "class A { @d [key: string]: any; }",
    // An overload has no code, and neither has an abstract method.
    "class A { @d m(x: string): void; m(x: any) {} }",
    "class A { @d static m(x: string): void; @e static m(x: any) {} }",
    "class A { m(@d x: string): void; m(x: any) {} }",
    "class A { constructor(@d x: string); constructor(x: any) {} }",
    "abstract class A { @d abstract m(): void; }",
    "abstract class A { @d abstract get x(): number; }",
    "declare class A { @d m(): void; }",
    "class A { m(@d this: A, x: any) {} }",
    "const o = { set x(@d a: number) {} };",
  ] {
    for options in &options {
      let js = run(MediaType::TypeScript, code, options);
      assert!(js.contains("Decorators are not valid here"), "{code}\n{js}");
    }
  }
  // A class can have decorators before or after `export`.
  for code in [
    "@d export class A {}",
    "@d export default class A {}",
    "@d export default class {}",
    "export @d class A {}",
    "export default @d class {}",
    "@(class { @e static m() {} }) class A {}",
    "const r = /@/, s = '@d', t = `@${/@d/}@`;",
  ] {
    for media_type in [MediaType::Mjs, MediaType::Mts] {
      let js = run(media_type, code, &options[1]);
      assert!(!js.starts_with("error"), "{code}\n{js}");
    }
  }
  // Only TypeScript reads this method as a constructor.
  let js = run(MediaType::Mjs, "class A { @d static constructor() {} }", &options[1]);
  assert!(js.contains("\"constructor\", \"method\""), "{js}");
  let code = "class A { static f(): void; static f(a: 1): void; @d static f() {} m(@d a, b = { m(x = class { @d y() {} }) {} }) {} constructor(@d private x) {} set x(@d a) {} }";
  let js = run(MediaType::TypeScript, code, &options[2]);
  assert!(!js.starts_with("error"), "{js}");
  // The syntax tree has no place for this modifier.
  for (code, position) in [
    ("class A { @d declare accessor x: number; }", "a.ts:1:14"),
    (
      "class A { @d /* declare */ declare static accessor x: number; }",
      "a.ts:1:28",
    ),
    ("class A { declare accessor x: number; }", "a.ts:1:11"),
  ] {
    for option in &options {
      let js = run(MediaType::TypeScript, code, option);
      assert!(
        js.contains("'accessor' modifier cannot be used with 'declare' modifier") && js.contains(position),
        "{code}\n{js}"
      );
    }
  }
  let js = run(
    MediaType::TypeScript,
    "class A { accessor /* declare */ x = 1; accessor declare = 2; accessor; declare; }",
    &options[1],
  );
  assert!(!js.starts_with("error"), "{js}");
  // Two accessors with the same name share one descriptor, which only counts for legacy decorators.
  for (code, is_valid) in [
    ("class A { @d get x() { return 1; } @d set x(v) {} }", false),
    (
      "class A { @d static set ['x'](v) {} @d static get x() { return 1; } }",
      false,
    ),
    ("class A { @d get x() { return 1; } @d static set x(v) {} }", true),
    ("class A { @d get x() { return 1; } set x(@d v) {} }", true),
    ("class A { @d get [x]() { return 1; } @d set [x](v) {} }", true),
    // The name can also be the one of a constant.
    (
      "const k = 'x'; class A { @d get [k]() { return 1; } @d set [k](v) {} }",
      false,
    ),
    (
      "const k = 'x'; class A { @d get [k]() { return 1; } @d set x(v) {} }",
      false,
    ),
    (
      "function f() { const k = 1; class A { @d get 1() { return 1; } @d set [k](v) {} } }",
      false,
    ),
    (
      "const s = Symbol(); class A { @d get [s]() { return 1; } @d set [s](v) {} }",
      false,
    ),
    (
      "class A { @d get [Symbol.iterator]() { return 1; } @d set [Symbol.iterator](v) {} }",
      false,
    ),
    (
      "enum E { a = 'x' } class A { @d static get [E.a]() { return 1; } @d static set x(v) {} }",
      false,
    ),
    (
      "const k = 'x'; class A { @d get [k]() { return 1; } @d static set [k](v) {} }",
      true,
    ),
    (
      "const k = 'x', l = 'y'; class A { @d get [k]() { return 1; } @d set [l](v) {} }",
      true,
    ),
    (
      "let k = 'x'; class A { @d get [k]() { return 1; } @d set [k](v) {} }",
      true,
    ),
    ("class A { @d get [f()]() { return 1; } @d set [f()](v) {} }", true),
    // Everything around the class can give the key its type.
    (
      "function f(k: 'x') { class A { @d get [k]() { return 1; } @d set x(v) {} } }",
      false,
    ),
    (
      "function f(k: 'y') { class A { @d get [k]() { return 1; } @d set x(v) {} } }",
      true,
    ),
    (
      "class B { constructor(private k: 'x') { class A { @d get [k]() { return 1; } @d set x(v) {} } } }",
      false,
    ),
    (
      "const f = ({ k }: { k: 'x' }) => { class A { @d get [k]() { return 1; } @d set x(v) {} } };",
      false,
    ),
    (
      "function f() { enum K { a = 'x' } class A { @d get [K.a]() { return 1; } @d set x(v) {} } }",
      false,
    ),
    (
      "function f() { class K { static readonly a = 'x'; } class A { @d get [K.a]() { return 1; } @d set x(v) {} } }",
      false,
    ),
    (
      "function f() { type T = 'x'; const k: T = 'x'; class A { @d get [k]() { return 1; } @d set x(v) {} } }",
      false,
    ),
    // No string is the name of a symbol.
    (
      "class A { @d get [Symbol.iterator]() { return 1; } @d set ['\\0@iterator'](v) {} }",
      true,
    ),
  ] {
    let js = run(MediaType::TypeScript, code, &options[2]);
    assert_eq!(
      !is_valid,
      js.contains("Decorators cannot be applied to multiple get/set accessors of the same name"),
      "{code}\n{js}"
    );
    if !code.contains("@d v") {
      let js = run(MediaType::TypeScript, code, &options[1]);
      assert!(!js.starts_with("error"), "{code}\n{js}");
    }
  }
  // Legacy decorators know neither private members nor accessors, and the other ones no fields without code.
  for (code, option, message) in [
    (
      "class A { @d #x = 1; }",
      2,
      "A private member cannot have a legacy decorator",
    ),
    (
      "class A { @d #m() {} }",
      2,
      "A private member cannot have a legacy decorator",
    ),
    (
      "class A { #m(@d a) {} }",
      2,
      "A private member cannot have a legacy decorator",
    ),
    (
      "class A { @d accessor #x = 1; }",
      2,
      "A private member cannot have a legacy decorator",
    ),
    (
      "class A { @d declare x: number; }",
      1,
      "A field without code cannot have a decorator",
    ),
    (
      "abstract class A { @d abstract x: number; }",
      1,
      "A field without code cannot have a decorator",
    ),
    (
      "abstract class A { @d abstract accessor x: number; }",
      1,
      "A field without code cannot have a decorator",
    ),
  ] {
    let js = run(MediaType::TypeScript, code, &options[option]);
    assert!(js.contains(message), "{code}\n{js}");
    let js = run(MediaType::TypeScript, code, &options[3 - option]);
    assert!(!js.starts_with("error"), "{code}\n{js}");
  }
  // An ambient class has no code at all.
  let js = run(
    MediaType::TypeScript,
    "@d declare class A { @e x: number; constructor(y: string); } f();",
    &options[1],
  );
  assert_eq!("f();\n", js);
  for code in [
    "declare class A { @d x: number; @d static y: string; }",
    "@d declare class A {}",
    "@d declare abstract class A { @d abstract x: number; }",
    "declare namespace N { @d class A { @d x: number; } namespace M { class B { @d x: number; } } }",
    "declare global { class A { @d x: number; } }",
    "declare module 'm' { class A { @d x: number; } }",
  ] {
    let js = run(MediaType::TypeScript, &format!("{code} f();"), &options[2]);
    assert_eq!("f();\n", js, "{code}");
  }
  let js = run(
    MediaType::TypeScript,
    "namespace N { export declare class A { @d x: number; } export class B { @d y: A; } }",
    &options[2],
  );
  assert!(js.contains("B.prototype, \"y\"") && !js.contains("A.prototype"), "{js}");
  let js = transpile("a.jsx", MediaType::Jsx, "<a b='@c'>@d {'@'}</a>;", Default::default());
  assert_eq!("<a b='@c'>@d {'@'}</a>;\n", js);
}

/// The generated variables cannot have the names that the code of a direct `eval()` uses.
#[test]
fn test_names_in_direct_eval() {
  let run_as = |media_type: MediaType, code: &str| {
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::Ecma,
      ..Default::default()
    };
    transpile("a.js", media_type, code, options)
  };
  // A call stays direct without the types.
  for call in [
    "eval!",
    "(eval as any)",
    "(<any>eval)",
    "((eval satisfies any)!)",
    "eval<string>",
  ] {
    let code = format!("class C {{ @d x; m() {{ {call}('_init_x'); {call}('#_init in this'); }} }}");
    let js = run_as(MediaType::TypeScript, &code);
    assert!(
      js.contains("_init_x1 = []") && js.contains("#_init1 = "),
      "{code}\n{js}"
    );
  }
  let js = run_as(
    MediaType::TypeScript,
    "class C { @d x; m() { (0, eval!)('_init_x'); } }",
  );
  assert!(js.contains("_init_x = []"), "{js}");
  let run = |code: &str| run_as(MediaType::JavaScript, code);
  for (code, expected, unexpected) in [
    (
      "class C { @d x; m() { eval('_init_x.push(1)'); } }",
      "_init_x1 = []",
      "_init_x = []",
    ),
    (
      "class C { @d x; m() { eval(`f(_extra_x, ${y}) + _init_x1`); } }",
      "_extra_x1 = []",
      "_extra_x = []",
    ),
    (
      "class A { @d x; } class C { @d x; m() { eval('_init_x1'); } }",
      "_init_x2 = []",
      "_init_x1 = []",
    ),
    (
      "async () => { class C { @d x; [await 1]() { eval('_Scope'); } } }",
      "      _Scope2 = this;",
      "      _Scope = this;",
    ),
    (
      "class C { @d x; m() { eval('_toKey'); } [k] = @d class {}; }",
      "function _toKey1(",
      "function _toKey(",
    ),
    // An escape sequence can be a part of the name, and private names count, too.
    (
      "class C { @d x; m() { eval(`\\x5finit_x.push(1)`); } }",
      "_init_x1 = []",
      "_init_x = []",
    ),
    (
      "class C { @d x; m() { eval('\\\\u{5F}init_x'); } }",
      "_init_x1 = []",
      "_init_x = []",
    ),
    (
      "class C { @d x; m() { eval('this.#_init'); } }",
      "#_init1 = ",
      "#_init = ",
    ),
    (
      "class C { @d accessor x; m() { eval('this.#_x'); } }",
      "#_x1 = ",
      "#_x = ",
    ),
    // The object of a `with` statement can have any property of the file.
    (
      "o = { _init_x: 1, get _toKey() {} }; with (o) { class C { @d x; [k] = @d class {}; } }",
      "_init_x1 = []",
      "function _toKey(",
    ),
    // No code uses these strings.
    ("class C { @d x; m() { f('_init_x'); } }", "_init_x = []", "_init_x1"),
    ("o = { _init_x: 1 }; class C { @d x; }", "_init_x = []", "_init_x1"),
    (
      "class C { @d x; m() { (0, eval)('_init_x'); } }",
      "_init_x = []",
      "_init_x1",
    ),
  ] {
    let js = run(code);
    assert!(js.contains(expected) && !js.contains(unexpected), "{code}\n{js}");
  }
  // The class keeps its name, although another function uses the global `Event`.
  let js = run("f(Event); function g() { class Event { @d x; } } function h() { @(Event, d) class Event {} }");
  assert!(
    js.contains("f(Event);") && js.contains("return class Event {") && !js.contains("Event1"),
    "{js}"
  );
}

/// SWC visits these parts of a class twice, so that the work would double with each level.
#[test]
fn test_deeply_nested_classes() {
  let nest = |wrap: &dyn Fn(String) -> String| (0..24).fold("1".to_owned(), |code, _| wrap(code));
  for decorators in [
    DecoratorsTranspileOption::None,
    DecoratorsTranspileOption::Ecma,
    DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true },
  ] {
    for code in [
      nest(&|code| format!("(class A extends {code} {{}})")),
      nest(&|code| format!("(() => {{ @({code}) class A {{}} return A; }})()")),
    ] {
      let options = TranspileOptions {
        decorators: decorators.clone(),
        ..Default::default()
      };
      let js = transpile("a.ts", MediaType::TypeScript, &format!("f({code});"), options);
      assert!(!js.starts_with("error:"), "{js}");
    }
  }
  let options = TranspileOptions {
    decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true },
    ..Default::default()
  };
  let code =
    nest(&|code| format!("(() => {{ class A {{ m(@({code}) a) {{}} constructor(@d private b) {{}} }} return A; }})()"));
  let js = transpile("a.ts", MediaType::TypeScript, &format!("f({code});"), options);
  assert_eq!(24, js.matches("m(a) {").count());
}

/// `let [` starts a declaration, and `for (let of` a loop with one.
#[test]
fn test_variable_with_the_name_let() {
  let run = |code: &str| {
    let options = TranspileOptions {
      module_kind: Some(ModuleKind::Cjs),
      ..Default::default()
    };
    transpile("a.js", MediaType::JavaScript, code, options)
  };
  for code in [
    "(let)[0] = 42;\n",
    "if (true) (let)[0] = 42;\n",
    "a: (let)[0].b;\n",
    "while(b)(let)[0]++;\n",
    "(let)[0](1);\n",
    "(let)[0] + 1, 2;\n",
    "(let)[0] ? 1 : 2;\n",
    "for((let)[0] = 1;;);\n",
    "for ((let) of [\n  1\n])let.a;\n",
    "for ((let).a of b);\n",
    "for ((let)[0] of b);\n",
    "for((let)[0] in b);\n",
    // These need no parentheses.
    "let;\n",
    "let.a = 1;\n",
    "let(1);\n",
    "a = let[0];\n",
    "for(let.a = 1;;);\n",
    "for(let in b);\n",
    "for(let.a in b);\n",
    "()=>let[0];\n",
  ] {
    assert_eq!(code, run(code));
  }
  assert_eq!("(let)[0] = 42;\n", run("(let[0] = 42);"));
}

#[test]
fn test_base_classes() {
  let run = |code: &str| transpile("a.js", MediaType::JavaScript, code, Default::default());
  for (code, expected) in [
    ("class A extends (() => {}) {}", "class A extends (()=>{}) {"),
    ("(class extends (async (x) => x) {});", "extends (async (x)=>x) {"),
    ("class A extends (a++) {}", "class A extends (a++) {"),
    // The name of an expression also belongs to its base class.
    (
      "var A; f(class A extends f(() => A) { m() { return A; } });",
      "class A extends f(()=>A) {",
    ),
    (
      "var A; f(class A extends f((A) => A, function A() { A; }) { m() { return A; } });",
      "extends f((A)=>A, function A() {\n  A;\n}) {",
    ),
  ] {
    let js = run(code);
    assert!(js.contains(expected), "{js}");
  }
}

/// The text of a script is read again if its output becomes a module, which would undo the changes of a plugin.
#[test]
fn test_await_in_scripts_with_plugins() {
  use swc_ext::swc::ast::{EmptyStmt, Program, Stmt};
  let run = |is_changed: bool, code: &str| {
    let params = ParseParams::new(
      ModuleSpecifier::parse("file:///a.jsx").unwrap(),
      code.into(),
      MediaType::Jsx,
    );
    let plugin = |mut program: Program, _: &str| {
      if is_changed && let Program::Script(script) = &mut program {
        script.body.push(Stmt::Empty(EmptyStmt { span: script.span }));
      }
      program
    };
    let options = TranspileOptions {
      jsx: Some(JsxRuntime::Automatic(Default::default())),
      ..Default::default()
    };
    let emit = EmitOptions {
      inline_sources: false,
      remove_comments: false,
      source_map: SourceMapOption::None,
    };
    let source = parse(params, ParseMode::Program, plugin).unwrap();
    source.transpile(&options, &emit).map(|output| output.text)
  };
  let code = "await (p).x; <C/>;";
  assert!(run(false, code).unwrap().contains("await p.x;"));
  let error = run(true, code).unwrap_err().to_string();
  assert!(
    error.contains("The name 'await' is not allowed in an ES module"),
    "{error}"
  );
  assert!(
    run(true, &format!("export {{}}; {code}"))
      .unwrap()
      .contains("await p.x;")
  );
}

/// The source of an import or an export is checked before a transform replaces it.
#[test]
fn test_module_strings_of_replaced_declarations() {
  let run = |media_type, module_kind, code: &str| {
    let options = TranspileOptions {
      module_kind: Some(module_kind),
      var_decl_imports: module_kind == ModuleKind::Esm,
      ..Default::default()
    };
    transpile("a.ts", media_type, code, options)
  };
  let escape = "Invalid Unicode or hexadecimal escape sequence";
  let octal = "An octal escape sequence, \\8 or \\9 is not allowed in an import or an export";
  let surrogate = "The name of an import or an export cannot have an unpaired surrogate";
  for (code, message, position) in [
    ("import \"\\u{1_2}\";", escape, "1:8"),
    ("import \"\\u{1_2}\"", escape, "1:8"),
    ("import \"\\8\";", octal, "1:8"),
    ("export {} from \"\\u{1_2}\";", escape, "1:16"),
  ] {
    for module_kind in [ModuleKind::Cjs, ModuleKind::Esm] {
      let js = run(MediaType::TypeScript, module_kind, code);
      assert!(
        js.contains(message) && js.ends_with(&format!("a.ts:{position}")),
        "{code}\n{js}"
      );
    }
  }
  for code in [
    "import q = require(\"\\u{1_2}\"); export = q;",
    "import q = require(\"\\8\"); q();",
  ] {
    let js = run(MediaType::TypeScript, ModuleKind::Cjs, code);
    assert!(js.contains(escape) || js.contains(octal), "{code}\n{js}");
  }
  for (code, message) in [
    ("import x from \"\\u{1_2}\"; x;", escape),
    ("export * from \"\\u{1_2}\";", escape),
    ("export * as x from \"\\8\";", octal),
    ("export { x } from \"\\u{1_2}\"", escape),
    ("import { \"\\uD800\" as x } from \"m\"; x;", surrogate),
    ("import { \"\\u{1_2}\" as x } from \"m\"; x;", escape),
    ("import { \\u{1_61} as x } from \"m\"; x;", escape),
    ("export { x as \"\\uD800\" } from \"m\";", surrogate),
    ("export { \"\\uD800\" as x } from \"m\";", surrogate),
    ("export { x as \"\\u{1_2}\" } from \"m\";", escape),
    ("export * as \"\\uD800\" from \"m\";", surrogate),
    ("const x = 1; export { x as \"\\uD800\" };", surrogate),
    ("const x = 1; export { x as \\u{1_61} };", escape),
    ("import \"m\" with { type: \"\\u{1_2}\" };", escape),
    (
      "import \"m\" with { type: 1 };",
      "The value of an import attribute must be a string",
    ),
  ] {
    let js = run(MediaType::Mjs, ModuleKind::Esm, code);
    assert!(js.contains(message), "{code}\n{js}");
  }
  // Nothing is left of the types, and other spellings are fine.
  for (code, expected) in [
    ("import { \"\\uD800\" as x } from \"m\"; let y: x;", "let y;\n"),
    ("import type { x } from \"\\u{1_2}\";", ""),
    ("export { type x as \"\\uD800\" } from \"m\";", ""),
    ("import \"\\u{12}\\\\8\";", "await import(\"\\x12\\\\8\");\n"),
    (
      "import { \"\\uD83D\\uDE00\" as x, \"\\uFFFD\" as y } from \"m\"; x + y;",
      "x + y;\n",
    ),
  ] {
    let js = run(MediaType::Mts, ModuleKind::Esm, code);
    assert!(!js.starts_with("error") && js.ends_with(expected), "{code}\n{js}");
  }
}

/// `await` before a line break is an operator, unless it names a member of a class. Nothing else depends on the head of
/// the class, or on the number of the classes.
#[test]
fn test_await_after_many_class_heads() {
  let run = |media_type, code: &str| transpile("a.ts", media_type, code, Default::default());
  for (media_type, head) in [
    (MediaType::Mjs, "extends ns.default"),
    (MediaType::Mjs, "extends ns.class.await.if?.new"),
    (MediaType::Mjs, "extends 'x'.constructor"),
    (MediaType::Mjs, "extends 1..constructor"),
    (MediaType::Mjs, "extends /x/.constructor[0]"),
    (MediaType::Mjs, "extends new class { a = {}; }().b"),
    (MediaType::Mjs, "extends async function* () {}"),
    (MediaType::Mts, "<T extends { a: 1 } | \"x\"[] = [{}]>"),
    (
      MediaType::Mts,
      "extends B<() => { a: 1 }, keyof { b: 2 }, C<D<1>>> implements E<typeof ns.class>, F",
    ),
    (MediaType::Mts, "extends B<A extends 1 ? { a: 1 } : { b: 2 }>"),
  ] {
    for count in [1, 33, 100] {
      let classes: Vec<_> = (0..count)
        .map(|index| format!("class C{index} {head} {{ await\nx = 42 }}"))
        .collect();
      let classes = classes.join("\n").replace("class C0 <", "class C0<");
      let js = run(media_type, &format!("{classes}\nexport const r = await\n(42);"));
      assert!(js.ends_with("export const r = await 42;\n"), "{head} {count}\n{js}");
      assert_eq!(count, js.matches("  await;\n  x = 42;\n").count(), "{js}");
    }
  }
  // The value of an attribute is an expression.
  let js = transpile(
    "a.jsx",
    MediaType::Jsx,
    "export const a = <b c={await\nd}/>;",
    Default::default(),
  );
  assert_eq!("export const a = <b c={await d}/>;\n", js);
}

/// Only a file with JSX has an import of the runtime, which can turn a script into a module.
#[test]
fn test_module_errors_without_jsx() {
  let run = |code: &str, parse_mode: ParseMode, jsx: JsxRuntime| {
    let params = ParseParams::new(
      ModuleSpecifier::parse("file:///a.jsx").unwrap(),
      code.to_owned(),
      MediaType::Jsx,
    );
    let options = TranspileOptions {
      jsx: Some(jsx),
      ..Default::default()
    };
    let emit = EmitOptions {
      inline_sources: false,
      remove_comments: false,
      source_map: SourceMapOption::None,
    };
    let parsed = parse(params, parse_mode, |program, _| program).unwrap();
    parsed.transpile(&options, &emit).unwrap_err().to_string()
  };
  for jsx in [
    JsxRuntime::Automatic(Default::default()),
    JsxRuntime::Precompile(Default::default()),
  ] {
    for (code, parse_mode, has_runtime) in [
      ("return;", ParseMode::Module, false),
      ("return; <a/>;", ParseMode::Module, false),
      ("return; <a/>;", ParseMode::Program, true),
      ("return; <a/>; export {};", ParseMode::Program, false),
    ] {
      let error = run(code, parse_mode, jsx.clone());
      assert!(error.contains("'return'") || error.contains("Return"), "{code} {error}");
      assert_eq!(
        has_runtime,
        error.contains("the import of the JSX runtime"),
        "{code} {error}"
      );
    }
  }
}

/// TypeScript 5.9 gave the expected order and the expected metadata.
#[test]
fn test_legacy_decorators() {
  let run = |code: &str, emit_metadata: bool| {
    let options = TranspileOptions {
      decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata },
      ..Default::default()
    };
    let js = transpile("a.ts", MediaType::TypeScript, code, options);
    let start = js.rfind("\n}\nfunction _ts_").map_or(0, |start| start + 3);
    let helpers = js[start..].find("\n}\n").map_or(start, |end| start + end + 3);
    // The code after the helpers without its line breaks.
    let lines: Vec<_> = js[helpers..].lines().map(str::trim).collect();
    lines.join(" ")
  };
  for (code, expected) in [
    // The members of the objects come first, and the class last.
    (
      "@d class C { @d static a = 1; @d b = 2; @d static c() {} @d e() {} constructor(@p f) {} }",
      "class C { static a = 1; b = 2; static c() {} e() {} constructor(f){} } _ts_decorate([ d ], C.prototype, \"b\", void 0); _ts_decorate([ d ], C.prototype, \"e\", null); _ts_decorate([ d ], C, \"a\", void 0); _ts_decorate([ d ], C, \"c\", null); C = _ts_decorate([ d, _ts_param(0, p) ], C);",
    ),
    // A getter and a setter share the call.
    (
      "class C { @d get a() { return 1; } set a(@p b) {} set c(@p e) {} @d get c() { return 1; } set f(@p g) {} }",
      "class C { get a() { return 1; } set a(b) {} set c(e) {} get c() { return 1; } set f(g) {} } _ts_decorate([ d, _ts_param(0, p) ], C.prototype, \"a\", null); _ts_decorate([ d, _ts_param(0, p) ], C.prototype, \"c\", null); _ts_decorate([ _ts_param(0, p) ], C.prototype, \"f\", null);",
    ),
    // A key stays where it is, and `this` is no parameter.
    (
      "class C extends f() { @d [k()] = 1; @d ['a'](this: C, @p b) {} @d 1() {} }",
      "let _key; class C extends f() { [_key = k()] = 1; ['a'](b) {} 1() {} } _ts_decorate([ d ], C.prototype, _key, void 0); _ts_decorate([ d, _ts_param(0, p) ], C.prototype, 'a', null); _ts_decorate([ d ], C.prototype, 1, null);",
    ),
    // The code of the class sees the result of its decorators, too.
    (
      "@d class C { static a = C; b() { return { C }; } } class E { @d b() { return E; } }",
      "let _C; class C { static{ _C = this; } static a = _C; b() { return { C: _C }; } } C = _C = _ts_decorate([ d ], C); class E { b() { return E; } } _ts_decorate([ d ], E.prototype, \"b\", null);",
    ),
    // Each evaluation has variables of its own.
    (
      "for (;;) { @d class C { a = C; } }",
      "for(;;){ let _C; class C { static{ _C = this; } a = _C; } C = _C = _ts_decorate([ d ], C); }",
    ),
    // An export gets the result.
    (
      "namespace N { @d export class C {} }",
      "(function(N) { class C { } C = _ts_decorate([ d ], C); N.C = C; })(N || (N = {})); var N;",
    ),
    (
      "@d export class C {} export default @d class {}",
      "export class C { } C = _ts_decorate([ d ], C); let _default = { \"default\": class { } }[\"default\"]; export { _default as default }; _default = _ts_decorate([ d ], _default);",
    ),
    (
      "const C = @d class { @d a = 1; };",
      "var _class; const C = (_class = ({ \"C\": class { a = 1; } })[\"C\"], _ts_decorate([ d ], _class.prototype, \"a\", void 0), _class = _ts_decorate([ d ], _class), _class);",
    ),
    // Engines do not know `accessor`.
    (
      "class C { @d accessor a = 1; static accessor b; } abstract class E { @d abstract accessor a; @d abstract b; @d declare c; }",
      "class C { get a() { return this.#_a; } set a(_value) { this.#_a = _value; } #_a = 1; static get b() { return this.#_b; } static set b(_value) { this.#_b = _value; } static #_b; } _ts_decorate([ d ], C.prototype, \"a\", null); class E { } _ts_decorate([ d ], E.prototype, \"a\", void 0); _ts_decorate([ d ], E.prototype, \"b\", void 0); _ts_decorate([ d ], E.prototype, \"c\", void 0);",
    ),
    // Only the class can use its private names.
    (
      "class C { static #a = 1; @d(C.#a) b = 2; @e static c = 3; }",
      "class C { static #a = 1; b = 2; static c = 3; static{ _ts_decorate([ d(C.#a) ], this.prototype, \"b\", void 0); _ts_decorate([ e ], this, \"c\", void 0); } }",
    ),
  ] {
    assert_eq!(expected, run(code, false).trim_end(), "{code}");
  }
  // The metadata comes after the decorators.
  for (code, expected) in [
    ("@d class C {}", "d"),
    (
      "@d class C { constructor() {} }",
      "d, _ts_metadata(\"design:paramtypes\", [])",
    ),
    (
      "@d class C { constructor(a: number, private b: C, ...c: string[]) {} }",
      "d, _ts_metadata(\"design:paramtypes\", [ Number, C, String ])",
    ),
    (
      "class C { @d a(this: C, b, c = 1, e?: string, ...f: Array<number>): b is C {} }",
      "d, _ts_metadata(\"design:type\", Function), _ts_metadata(\"design:paramtypes\", [ Object, Object, String, Number ]), _ts_metadata(\"design:returntype\", Boolean)",
    ),
    (
      "class C { @d async a() {} }",
      "d, _ts_metadata(\"design:type\", Function), _ts_metadata(\"design:paramtypes\", []), _ts_metadata(\"design:returntype\", Promise)",
    ),
    (
      "class C { @d get a() { return 1; } set a(@p b: number) {} }",
      "d, _ts_param(0, p), _ts_metadata(\"design:type\", Number), _ts_metadata(\"design:paramtypes\", [ Number ])",
    ),
    (
      "class C { @d get a(): string { return ''; } }",
      "d, _ts_metadata(\"design:type\", String), _ts_metadata(\"design:paramtypes\", [])",
    ),
  ] {
    let js = run(code, true);
    assert!(js.contains(&format!("_ts_decorate([ {expected} ], C")), "{code}\n{js}");
  }
}

/// The metadata has the constructor that TypeScript 5.9 writes for a type. The types of other files are checked at runtime.
#[test]
fn test_legacy_decorator_metadata() {
  let declarations = "import { X } from 'x'; import type { Y } from 'y'; import * as ns from 'z'; type S = string; type P = 1 | 2; type M = string | 1; type F = () => void; type L = S[]; type O = { a: 1 }; type G<T> = T; type H<T> = T extends string ? 1 : 2; type N = S | null; type B = bigint; type T1 = `a${string}`; type A = K; interface I { a: 1 } interface J { (): void } interface Q extends Array<string> {} enum E { a, b } enum E1 { a = 'a' } enum E2 { a = 'a', b = 1 } class K {} declare class D {} namespace U { export class K {} export type S = string; export enum E { a } } import V = U.K; const W = 1; type W = string;";
  for (ty, expected) in [
    ("string", "String"),
    ("'a' | S", "String"),
    ("`a${string}`", "String"),
    ("P", "Number"),
    ("-1", "Number"),
    ("true | false", "Boolean"),
    ("bigint", "BigInt"),
    ("B", "BigInt"),
    ("unique symbol", "Object"),
    ("symbol", "Symbol"),
    ("null", "void 0"),
    ("void", "void 0"),
    ("never", "void 0"),
    ("string | never", "String"),
    ("string | null", "Object"),
    ("string & never", "void 0"),
    ("string & unknown", "String"),
    ("string | unknown", "Object"),
    ("string | any", "Object"),
    ("object", "Object"),
    ("readonly string[]", "Array"),
    ("[1, 2]", "Array"),
    ("() => void", "Function"),
    ("new () => K", "Function"),
    ("{ a: 1 }", "Object"),
    ("typeof W", "Object"),
    ("I['a']", "Object"),
    ("(string)", "String"),
    // The declarations of the program.
    ("S", "String"),
    ("M", "Object"),
    ("N", "Object"),
    ("F", "Function"),
    ("L", "Array"),
    ("O", "Object"),
    ("G<string>", "Object"),
    ("H<'a'>", "Number"),
    ("T1", "String"),
    ("I", "Object"),
    ("J", "Function"),
    ("Q", "Object"),
    ("E", "Number"),
    ("E.a", "Number"),
    ("E1", "String"),
    ("E2", "Object"),
    ("A", "Object"),
    // A value with the name of a type is something else.
    ("W", "String"),
    ("K", "K"),
    ("K | K", "K"),
    ("K | S", "Object"),
    ("O & never", "Object"),
    ("S & never", "void 0"),
    ("C", "C"),
    ("U.K", "U.K"),
    ("U.S", "String"),
    ("U.E", "Number"),
    ("V", "V"),
    ("Z", "Object"),
    ("Z1", "String"),
    // The ones of other files and of the libraries.
    ("X", "typeof X === \"function\" ? X : Object"),
    ("ns.X", "_constructorOf(ns?.X)"),
    ("ns.X.Y.Z", "_constructorOf(ns?.X?.Y?.Z)"),
    ("StringConstructor", "Function"),
    ("MethodDecorator", "Function"),
    ("MapConstructor", "Object"),
    (
      "HTMLElement",
      "_constructorOf(_readName(()=>HTMLElement, \"HTMLElement\"))",
    ),
    ("ReturnType<F>", "void 0"),
    ("InstanceType<typeof K>", "void 0"),
    ("Date", "Date"),
    ("Y", "Object"),
    ("Array<string>", "Array"),
    ("ReadonlyArray<string>", "Array"),
    ("Function", "Function"),
    ("Symbol", "Object"),
  ] {
    for (start, end) in [("", ""), ("function f() { ", " }")] {
      // Only declarations at the top level can be imports and namespaces.
      let code = format!("{declarations} {start}class C<Z, Z1 extends string> {{ @d a: {ty}; }}{end}");
      let options = TranspileOptions {
        decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true },
        ..Default::default()
      };
      let js = transpile("a.ts", MediaType::TypeScript, &code, options);
      let expected = format!("  _ts_metadata(\"design:type\", {expected})\n");
      assert!(js.contains(&expected), "{ty} {expected}\n{js}");
    }
  }
  // A function has types of its own.
  let code = "type A = string; const f = () => { type A = number; interface B {} class C { @d a: A; @d b: B; c() { class E { @d e: A } } } }; const A = 1, B = 2;";
  let options = TranspileOptions {
    decorators: DecoratorsTranspileOption::LegacyTypeScript { emit_metadata: true },
    ..Default::default()
  };
  let js = transpile("a.ts", MediaType::TypeScript, code, options);
  assert!(
    js.contains("\"design:type\", Number)") && js.contains("\"design:type\", Object)") && !js.contains("typeof A"),
    "{js}"
  );
}

/// Another module could not tell which of the values it gets.
#[test]
fn test_repeated_export_names() {
  let run = |code: &str, var_decl_imports: bool| {
    let options = TranspileOptions {
      var_decl_imports,
      ..Default::default()
    };
    transpile("a.ts", MediaType::TypeScript, code, options)
  };
  for (code, name, position) in [
    ("export default 1;\nexport default 2;", "default", "2:1"),
    (
      "export default class {} export { a as default }; let a;",
      "default",
      "1:39",
    ),
    ("const x = 1; export { x, x };", "x", "1:26"),
    ("export const x = 1; export { x };", "x", "1:30"),
    (
      "export { a as 'b c' } from 'a'; export * as 'b c' from 'd';",
      "b c",
      "1:45",
    ),
    ("export const { a, b: [c] } = d; export function c() {}", "c", "1:49"),
    (
      "export * from 'a'; export { default } from 'b'; export default A;",
      "default",
      "1:49",
    ),
  ] {
    for var_decl_imports in [false, true] {
      let js = run(code, var_decl_imports);
      let expected = format!("error: A module cannot export the name '{name}' twice at file:///a.ts:{position}");
      assert_eq!(expected, js, "{code}");
    }
  }
  // Declarations of the same thing, types and `export *` do not repeat a name.
  for code in [
    "export function a(): void; export function a(b: 1): void; export function a() {}",
    "export class A {} export namespace A { export const b = 1; } export interface A {}",
    "export namespace N { export const a = 1; } export namespace N { export const b = 1; }",
    "export enum E { a } export enum E { b = 1 }",
    "export type A = 1; export const A = 1; export default interface B {} export default 1;",
    "export * from 'a'; export * from 'b'; export const a = 1; export { a as b };",
    "const a = 1; export type { a }; export { a };",
  ] {
    for var_decl_imports in [false, true] {
      let js = run(code, var_decl_imports);
      assert!(!js.starts_with("error"), "{code}\n{js}");
    }
  }
}

/// The metadata of a generic alias follows from its declaration. A condition about a type parameter stays open, and its
/// constraint only sometimes selects a branch.
#[test]
fn test_legacy_decorator_metadata_of_generic_aliases() {
  let rows: &[(&str, &[(&str, &str)])] = &[
    (
      "",
      &[
        ("T", "Object"),
        ("T&string", "String"),
        (r#"T[] extends number[]?"x":"y""#, "String"),
        (r#"T extends unknown?1:"a""#, "Object"),
        (r#"T extends T?1:"a""#, "Object"),
        ("T extends string?T:never", "String"),
        ("T extends string?T:string", "String"),
        ("Extract<T,string>", "String"),
        ("{[K in keyof T]:1}[keyof T]", "Number"),
        (r#"T extends string?"p":(T extends number?"q":"r")"#, "String"),
        ("`${T&string}`", "String"),
        ("Uppercase<T&string>", "String"),
        ("(T extends string?1:2)&{}", "Number"),
        ("((x:T)=>void) extends ((x:string)=>void)?1:2", "Number"),
      ],
    ),
    (
      "extends string",
      &[
        ("{a:T}", "Object"),
        ("T extends number?string:never", "String"),
        ("[T] extends [number]?string:never", "String"),
        ("{a:T} extends {a:number}?string:1", "Object"),
        ("T extends string?T:never", "String"),
        ("Exclude<T,1>", "String"),
        ("Extract<T,string>", "String"),
        ("{[K in keyof T]:1}", "Object"),
        ("{[K in keyof T]:1}[keyof T]", "Number"),
        ("Awaited<T>", "String"),
        ("Cond<T>", "Number"),
        ("Uppercase<T&string>", "String"),
        (r#"boolean extends T?"a":"b""#, "String"),
      ],
    ),
    (
      "extends number",
      &[
        ("[T] extends [number]?string:never", "String"),
        ("{a:T} extends {a:number}?string:1", "Object"),
        ("keyof T", "Object"),
        ("Exclude<T,1>", "Number"),
        ("Extract<T,string>", "void 0"),
        ("Partial<T>", "Object"),
        ("{[K in keyof T]:1}", "Object"),
        ("{[K in keyof T]:1}[keyof T]", "Number"),
        ("Awaited<T>", "Number"),
        ("T|null", "Object"),
        ("Uppercase<T&string>", "void 0"),
      ],
    ),
    (
      "extends string[]",
      &[
        ("T&string", "String"),
        ("T extends number?string:never", "String"),
        ("[T] extends [number]?string:never", "String"),
        ("{a:T} extends {a:number}?string:1", "Object"),
        ("T extends {a:infer U}?U:string", "String"),
        ("T extends string?T:never", "String"),
        ("Extract<T,string>", "String"),
        ("{[K in keyof T]:1}[keyof T]", "Number"),
        ("Promise<T>", "Object"),
        ("`${T&string}`", "String"),
        ("Uppercase<T&string>", "String"),
        (r#"T extends never?1:"a""#, "String"),
      ],
    ),
    (
      "extends {a:string}",
      &[
        ("()=>T", "Function"),
        ("T extends number?string:never", "String"),
        ("[T] extends [number]?string:never", "String"),
        ("{a:T} extends {a:number}?string:1", "Object"),
        ("T extends string?T:never", "String"),
        ("keyof T", "Object"),
        ("Exclude<T,1>", "Object"),
        ("Extract<T,string>", "String"),
        ("`${T&string}`", "String"),
        ("Cond<T>", "Number"),
        ("Uppercase<T&string>", "String"),
        (r#"boolean extends T?"a":"b""#, "String"),
      ],
    ),
    (
      "extends object",
      &[
        ("T extends number?string:never", "String"),
        ("[T] extends [number]?string:never", "String"),
        ("{a:T} extends {a:number}?string:1", "Object"),
        ("string extends T?1:2", "Number"),
        ("T extends (infer U)[]?U:string", "Object"),
        ("T extends {a:infer U}?U:string", "Object"),
        ("keyof T", "Object"),
        ("Extract<T,string>", "void 0"),
        ("{[K in keyof T]:1}[keyof T]", "Number"),
        (r#"T extends string?"p":(T extends number?"q":"r")"#, "String"),
        ("Uppercase<T&string>", "void 0"),
        ("(T extends string?1:2)|3", "Number"),
      ],
    ),
    (
      "extends unknown",
      &[
        ("T[]", "Array"),
        (r#"T extends string?1:"a""#, "Object"),
        ("T extends number?string:never", "String"),
        ("[T] extends [number]?string:never", "String"),
        ("{a:T} extends {a:number}?string:1", "Object"),
        ("T extends (infer U)[]?U:string", "Object"),
        ("T extends {a:infer U}?U:string", "Object"),
        ("T extends string?T:never", "String"),
        ("keyof T", "Object"),
        ("Exclude<T,1>", "Object"),
        ("Extract<T,string>", "String"),
        ("{[K in keyof T]:1}[keyof T]", "Number"),
        ("Cond<T>", "Number"),
        ("Uppercase<T&string>", "String"),
        (r#"boolean extends T?"a":"b""#, "String"),
      ],
    ),
    (
      r#"extends "a"|"b""#,
      &[
        ("T extends number?string:never", "String"),
        ("[T] extends [number]?string:never", "String"),
        ("{a:T} extends {a:number}?string:1", "Object"),
        ("string extends T?1:2", "Number"),
        ("Exclude<T,1>", "String"),
        ("Extract<T,string>", "String"),
        ("{[K in keyof T]:1}", "Object"),
        ("{[K in keyof T]:1}[keyof T]", "Number"),
        (r#"T extends string?(T extends "a"?1:2):3"#, "Number"),
        ("Awaited<T>", "String"),
        ("Uppercase<T&string>", "String"),
        ("(T extends string?1:2)|3", "Number"),
      ],
    ),
    (
      r#"extends 1|"a""#,
      &[
        ("T[]", "Array"),
        ("[T] extends [number]?string:never", "String"),
        ("{a:T} extends {a:number}?string:1", "Object"),
        ("T extends {a:infer U}?U:string", "String"),
        ("keyof T", "Object"),
        ("Exclude<T,1>", "String"),
        ("Extract<T,string>", "String"),
        ("{[K in keyof T]:1}[keyof T]", "Number"),
        ("Awaited<T>", "Object"),
        ("Uppercase<T&string>", "String"),
        (r#"T extends never?1:"a""#, "String"),
      ],
    ),
    (
      "extends null|string",
      &[
        ("T&{z:1}", "Object"),
        (r#"T extends string?1:"a""#, "Object"),
        ("T extends number?string:never", "String"),
        ("[T] extends [number]?string:never", "String"),
        ("{a:T} extends {a:number}?string:1", "Object"),
        ("keyof T", "Object"),
        ("Exclude<T,1>", "Object"),
        ("Extract<T,string>", "String"),
        ("NonNullable<T>", "String"),
        ("{[K in keyof T]:1}[keyof T]", "Number"),
        ("Cond<string>", "Number"),
        ("Uppercase<T&string>", "String"),
      ],
    ),
    (
      "extends ()=>void",
      &[
        ("T", "Object"),
        ("T extends number?string:never", "String"),
        ("[T] extends [number]?string:never", "String"),
        ("{a:T} extends {a:number}?string:1", "Object"),
        (r#"T extends unknown?1:"a""#, "Number"),
        ("T extends string?T:never", "String"),
        ("keyof T", "Object"),
        ("Extract<T,string>", "String"),
        ("{[K in keyof T]:1}[keyof T]", "Number"),
        (r#"T extends string?"p":(T extends number?"q":"r")"#, "String"),
        ("`${T&string}`", "String"),
        ("Uppercase<T&string>", "String"),
        ("(T extends string?1:2)&{}", "Number"),
      ],
    ),
    (
      "extends keyof {a:1}",
      &[
        ("[T]", "Array"),
        ("T extends number?string:never", "String"),
        ("[T] extends [number]?string:never", "String"),
        ("{a:T} extends {a:number}?string:1", "Object"),
        ("T extends any?T:never", "String"),
        ("Exclude<T,1>", "String"),
        ("Extract<T,string>", "String"),
        ("{[K in keyof T]:1}", "Object"),
        ("{[K in keyof T]:1}[keyof T]", "Number"),
        ("Awaited<T>", "String"),
        ("Id<T>", "String"),
        ("Uppercase<T&string>", "String"),
        ("T extends boolean?true:false", "Boolean"),
      ],
    ),
    (
      "extends any",
      &[
        ("T&{z:1}", "Object"),
        ("T&string", "String"),
        ("{a:T} extends {a:number}?string:1", "Object"),
        (r#"T[] extends number[]?"x":"y""#, "String"),
        ("T extends string?T:never", "String"),
        ("T extends string?T:string", "String"),
        ("Extract<T,string>", "String"),
        ("{[K in keyof T]:1}", "Object"),
        ("{[K in keyof T]:1}[keyof T]", "Number"),
        ("T|undefined", "Object"),
        ("Uppercase<T&string>", "String"),
      ],
    ),
  ];
  for (constraint, aliases) in rows {
    for (alias, expected) in *aliases {
      let types = "type Id<T> = T; type Cond<T> = T extends string ? 1 : 2;";
      let js = legacy_metadata(&format!(
        "{types} type A<T {constraint}> = {alias}; class C {{ @d a: A<any>; }}"
      ));
      let expected = format!("_ts_metadata(\"design:type\", {expected})");
      assert!(js.contains(&expected), "{constraint} | {alias} | {expected}\n{js}");
    }
  }
}

/// What an alias has if its type parameter only has a constraint. The rules of TypeScript for its utilities, conditions and
/// members decide, and not the type arguments.
#[test]
fn test_legacy_decorator_metadata_of_constrained_aliases() {
  let rows: &[(&str, &[(&str, &str)])] = &[
    (
      "",
      &[
        (r#"Pick<{a:1,b:"x"},T&"a">["a"&T]"#, "Number"),
        ("Exclude<NonNullable<T>,any>", "void 0"),
        (r#"((x:T)=>void) extends ((x:never)=>void)?1:"x""#, "Number"),
        ("Extract<[T],T>", "Object"),
        ("NonNullable<T> extends any?string[]:never", "Object"),
        ("Exclude<T[],T|number>", "Object"),
        ("Exclude<T|null,T>", "void 0"),
      ],
    ),
    (
      "extends string",
      &[
        ("Exclude<T[],T>", "Object"),
        ("ReturnType<T&(()=>string)>", "String"),
        ("T extends number?string[]:never", "Object"),
        (r#"NonNullable<T> extends T|number?1:"x""#, "Number"),
        ("NonNullable<T> extends (infer U)[]?string[]:never", "Object"),
        ("T&string extends never?T:never", "void 0"),
        ("Extract<NonNullable<T>,object>", "void 0"),
      ],
    ),
    (
      "extends number",
      &[
        (r#"Extract<T["x"&keyof T],unknown>"#, "Object"),
        ("[T] extends [string]?T:never", "void 0"),
        ("NonNullable<T> extends number?T:string", "Number"),
        ("Exclude<T,unknown>", "void 0"),
        (r#"Exclude<T["x"&keyof T],object>"#, "Object"),
        ("ReturnType<T&(()=>T)>", "Number"),
        ("NonNullable<T> extends T?any:number", "void 0"),
      ],
    ),
    (
      "extends string[]",
      &[
        ("T extends any?never:T", "void 0"),
        ("Exclude<[T],T|number>", "Object"),
        ("T extends {x:infer U,y:infer U extends string}?U:never", "String"),
        (r#"Extract<T|null,"a">"#, "String"),
        ("T extends object?string[]:never", "Object"),
        (r#"{a:T} extends {a:unknown}?1:"x""#, "Number"),
        ("T&string extends unknown?string[]:never", "Object"),
      ],
    ),
    (
      "extends {x:number}",
      &[
        ("Extract<NonNullable<T>,number>", "Number"),
        ("T extends (infer U)[]?string[]:never", "Object"),
        (r#"T[] extends unknown[]?1:"x""#, "Number"),
        ("Extract<Extract<T,string>,number>", "void 0"),
        ("Extract<T&string,object>", "void 0"),
        ("T&string extends {x:infer U}?string[]:never", "Object"),
        ("NonNullable<T> extends T|number?string[]:never", "Object"),
      ],
    ),
    (
      "extends object",
      &[
        ("Extract<T|null,number>", "void 0"),
        (r#"Extract<NonNullable<T>,"a">"#, "void 0"),
        ("T&string extends T|number?string[]:never", "Object"),
        ("NonNullable<T> extends null|undefined?string[]:never", "Object"),
        (r#"NonNullable<T> extends null|undefined?1:"x""#, "String"),
        ("NonNullable<T> extends never?T:never", "void 0"),
        (r#"NonNullable<T> extends "a"?string[]:never"#, "Object"),
      ],
    ),
    (
      "extends unknown",
      &[
        ("T extends never?string[]:never", "Object"),
        ("{[K in keyof T]:()=>T}[keyof T]", "Object"),
        ("{[K in keyof T]:string[]}[keyof T]", "Object"),
        (r#"Extract<T["x"&keyof T],"a">"#, "String"),
        ("Extract<T&string,number>", "void 0"),
        ("Exclude<T|null,T|number>", "void 0"),
        (r#"T extends "a"?any:number"#, "void 0"),
      ],
    ),
    (
      r#"extends "a"|"b""#,
      &[
        (r#"NonNullable<T> extends T?1:"x""#, "Number"),
        ("T&string extends number?1:any", "void 0"),
        ("Exclude<NonNullable<T>,T|number>", "void 0"),
        ("Extract<T|null,string>", "String"),
        ("Exclude<Extract<T,string>,string>", "void 0"),
        ("T extends string?string[]:never", "Object"),
        (r#"T&string extends unknown?1:"x""#, "Number"),
      ],
    ),
    (
      r#"extends 1|"a""#,
      &[
        (r#"NonNullable<T> extends "a"?T:string"#, "String"),
        ("NonNullable<T> extends object?string[]:never", "Object"),
        (r#"NonNullable<T> extends object?1:"x""#, "String"),
        ("NonNullable<T> extends number?any:number", "void 0"),
        ("NonNullable<T> extends number?T:never", "Number"),
        ("NonNullable<T> extends string?1:any", "void 0"),
        ("NonNullable<T> extends string?never:T", "Number"),
      ],
    ),
    (
      "extends null|string",
      &[
        ("Exclude<T|null,any>", "void 0"),
        ("T extends [infer V extends number]?V:never", "Number"),
        ("T extends unknown?string[]:never", "Object"),
        ("Exclude<NonNullable<T>,object>", "void 0"),
        (r#"Extract<T["x"&keyof T],number>"#, "Number"),
        ("Exclude<Extract<T,string>,unknown>", "void 0"),
        ("T[number&keyof T]", "Object"),
      ],
    ),
    (
      "extends null|number",
      &[
        ("T extends object?T:never", "void 0"),
        ("keyof T&string", "String"),
        (r#"T["x"&keyof T]"#, "Object"),
        ("NonNullable<T> extends number?string[]:never", "Object"),
        (r#"Extract<T["x"&keyof T],any>"#, "Object"),
        ("Exclude<T,T|number>", "void 0"),
        ("Extract<string|number,T>", "Number"),
      ],
    ),
    (
      "extends boolean",
      &[
        ("Exclude<T|null,unknown>", "void 0"),
        ("T extends string[]?T[number]:never", "String"),
        ("T&string extends T?string[]:never", "Object"),
        ("{[K in keyof T]-?:number}[keyof T]", "Number"),
        ("Extract<NonNullable<T>,string>", "void 0"),
        ("NonNullable<T> extends number?1:any", "void 0"),
        ("NonNullable<T> extends (infer U)[]?T:string", "String"),
      ],
    ),
    (
      "extends ()=>string",
      &[
        ("T&(string|undefined)", "String"),
        ("Two<string,T>", "String"),
        ("T extends unknown?T[]:never", "Object"),
        ("T extends null|undefined?string[]:never", "Object"),
        (r#"Extract<T["x"&keyof T],T>"#, "Object"),
        ("T extends infer U extends string?U:never", "String"),
        ("T extends null|undefined?T:never", "void 0"),
      ],
    ),
    (
      "extends keyof {a:1}",
      &[
        ("NonNullable<T> extends null|undefined?1:any", "void 0"),
        ("T&string extends never?1:any", "void 0"),
        ("NonNullable<T> extends string?any:number", "void 0"),
        ("T&string extends string?string[]:never", "Object"),
        (r#"T&string extends null|undefined?1:"x""#, "String"),
        ("unknown extends T?unknown:never", "String"),
        ("Extract<T|null,T>", "String"),
      ],
    ),
    (
      "extends any",
      &[
        ("Exclude<Extract<T,string>,any>", "void 0"),
        ("T extends T?string[]:never", "Object"),
        (r#"T extends Set<infer U extends string>?U:"a""#, "String"),
        (r#"Extract<T["x"&keyof T],T|number>"#, "Object"),
        ("T extends T|number?string[]:never", "Object"),
        ("Exclude<T&string,unknown>", "void 0"),
        ("T extends string?1:any", "void 0"),
      ],
    ),
    (
      "extends string|number",
      &[
        ("ReturnType<(()=>string)&T>", "String"),
        ("Exclude<T,any>", "void 0"),
        (r#"T extends "a"?1:any"#, "void 0"),
        ("Extract<T|null,object>", "void 0"),
        (r#"Exclude<T["x"&keyof T],T|number>"#, "Object"),
        ("Extract<T[],T|number>", "Object"),
        ("NonNullable<T> extends {x:infer U}?string[]:never", "Object"),
      ],
    ),
    (
      "extends undefined",
      &[
        ("Mx<T>[keyof T]", "Object"),
        ("Extract<any,T>", "void 0"),
        ("Exclude<[T],T>", "Object"),
        (r#"T extends string?(T extends "x"?1:"x"):never"#, "Object"),
        ("Extract<1,T>", "void 0"),
        ("1 extends T?1:never", "void 0"),
        (r#"1 extends T?1:"x""#, "String"),
      ],
    ),
    (
      "extends [string,number]",
      &[
        (r#"If<T extends string?true:false,1,"x">"#, "String"),
        ("Exclude<NonNullable<T>,T>", "void 0"),
        ("T extends unknown?never:T", "void 0"),
        ("T extends {x:infer U}?string[]:never", "Object"),
        ("Exclude<T&string,any>", "void 0"),
        ("T&string extends object?string[]:never", "Object"),
        ("T&string extends null|undefined?string[]:never", "Object"),
      ],
    ),
    (
      "extends symbol|bigint",
      &[
        ("string|number extends T?string|number:never", "void 0"),
        ("Extract<T[],T>", "Object"),
        (r#"Extract<T["x"&keyof T],string>"#, "String"),
        ("Extract<T,object>", "void 0"),
        ("NonNullable<T> extends never?T:string", "String"),
        ("NonNullable<T> extends (infer U)[]?1:any", "void 0"),
        (r#"NonNullable<T> extends (infer U)[]?1:"x""#, "String"),
      ],
    ),
    (
      "extends Record<string,number>",
      &[
        ("T extends `a${infer U}`?U:never", "String"),
        ("T extends {x:infer V extends string}?V:never", "String"),
        ("Exclude<T&string,T|number>", "void 0"),
        ("T extends {x:infer U}?1:any", "void 0"),
        ("T extends unknown?[T]:never", "Object"),
        ("Exclude<Extract<T,string>,T|number>", "void 0"),
        (r#"T extends {x:infer U}?1:"x""#, "String"),
      ],
    ),
    (
      "extends {x?:string}",
      &[
        (r#"{a:T} extends {b:unknown}?1:"x""#, "String"),
        (r#"Extract<T["x"&keyof T],object>"#, "void 0"),
        ("ReturnType<T&(()=>1|2)>", "Number"),
        ("Exclude<any,T>", "void 0"),
        ("Exclude<T&string,string>", "void 0"),
        ("NonNullable<T> extends never?string[]:never", "Object"),
        ("T&string extends never?string[]:never", "Object"),
      ],
    ),
  ];
  for (constraint, aliases) in rows {
    for (alias, expected) in *aliases {
      let types = concat!(
        "type Id<A> = A; type Cond<A> = A extends string ? 1 : 2; type Two<A, B> = A extends B ? A : never; ",
        "type Un<A> = A extends (infer U)[] ? U : A; type Rec<A> = A extends [infer H, ...infer R] ? H | Rec<R> : never; ",
        "type Mx<A> = { [K in keyof A]: A[K] extends string ? 1 : \"x\" }; type If<C, A, B> = C extends true ? A : B; ",
        "type Df<A = string> = A; declare const N1: number;",
      );
      let js = legacy_metadata(&format!(
        "{types} type A<T {constraint}> = {alias}; class C {{ @d a: A<any>; }}"
      ));
      let expected = format!("_ts_metadata(\"design:type\", {expected})");
      assert!(js.contains(&expected), "{constraint} | {alias} | {expected}\n{js}");
    }
  }
}

/// Conditions about types with type parameters, whose variances, overloads and constraints decide about the constructor.
#[test]
fn test_legacy_decorator_metadata_of_open_types() {
  for (declarations, ty, expected) in [
    (
      "interface Box<T> { get value(): string; set value(v: string | T) } type P = Box<1> extends Box<2> ? string : number;",
      "P",
      "String",
    ),
    (
      r#"class Box<T> { get value(): string { return "" } set value(v: string | T) {} } type P = Box<1> extends Box<2> ? string : number;"#,
      "P",
      "String",
    ),
    (
      "class Box<T> { f(x: string): void; f(x: string | T) {} } type P = Box<1> extends Box<2> ? string : number;",
      "P",
      "String",
    ),
    (
      "class Box<T> { f(x: string): void; f(x: string | number): void; f(x: string | number | T) {} } type P = Box<1> extends Box<2> ? string : number;",
      "P",
      "String",
    ),
    (
      "class Box<T> {} interface Box<T> { x: T } type P = Box<1> extends Box<2> ? string : number;",
      "P",
      "Number",
    ),
    (
      "interface Box<T> { x: T } class Box<T> {} type P = Box<number> extends Box<1> ? string : number;",
      "P",
      "Number",
    ),
    (
      "interface Box<T> { a: 1 } interface Box<out T> { b: 1 } type P = Box<1> extends Box<2> ? string : number;",
      "P",
      "Number",
    ),
    (
      "interface Box<out T> { a: 1 } interface Box<in T> { b: 1 } type P = Box<1> extends Box<number> ? string : number;",
      "P",
      "Number",
    ),
    (
      "interface Box<T> { a: 1 } interface Box<in out T> { b: T } type P = Box<1> extends Box<number> ? string : number;",
      "P",
      "Number",
    ),
    (
      "interface Box<T> { x: T extends T ? T : never } type P = Box<1> extends Box<number> ? string : number;",
      "P",
      "String",
    ),
    (
      "interface Box<T> { x: T extends T ? T : T } type P = Box<1> extends Box<number> ? string : number;",
      "P",
      "Number",
    ),
    (
      "interface Box<T> { x: T extends any ? never : T } type P = Box<1> extends Box<2> ? string : number;",
      "P",
      "String",
    ),
    (
      "interface Box<T> { x: T extends never ? T : number } type P = Box<number> extends Box<1> ? string : number;",
      "P",
      "String",
    ),
    (
      "interface Box<T> { x: { a: T } | { a: unknown } } type P = Box<1> extends Box<2> ? string : number;",
      "P",
      "String",
    ),
    (
      "interface Box<T> { x: { a: T } & { a: any } } type P = Box<1> extends Box<2> ? string : number;",
      "P",
      "String",
    ),
    (
      "interface Box<T> { x: (T & { a: 1 }) | { a: 1 } } type P = Box<1> extends Box<2> ? string : number;",
      "P",
      "String",
    ),
    (
      "interface Box<T> { x: Awaited<T> } type P = Box<1> extends Box<number> ? string : number;",
      "P",
      "String",
    ),
    (
      "type R<T> = Promise<T>; interface Box<T> { x: Awaited<R<T>> } type P = Box<1> extends Box<number> ? string : number;",
      "P",
      "String",
    ),
    (
      "interface A<T> { x: Promise<T> } interface B<T> { x: Promise<T> } type P = A<A<A<number>>> extends B<B<B<1>>> ? string : number;",
      "P",
      "String",
    ),
    (
      "interface A<T> { x: Set<T> } interface B<T> { x: Set<T> } type P = A<A<A<number>>> extends B<B<B<1>>> ? string : number;",
      "P",
      "String",
    ),
    (
      "interface A<T> { x: Map<number, T> } interface B<T> { x: Map<number, T> } type P = A<A<A<number>>> extends B<B<B<1>>> ? string : number;",
      "P",
      "String",
    ),
    (
      "interface A<T> { x: T[] } interface B<T> { x: T[] } type P = A<A<A<number>>> extends B<B<B<1>>> ? string : number;",
      "P",
      "Number",
    ),
    (
      r#"function get() { return ([["E"]] as const).flat(-2) } type P = ReturnType<typeof get>[number] extends "E" ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"function get() { return ([["E"]] as const).flat(-1.5) } type P = ReturnType<typeof get>[number] extends "E" ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"function get() { return ([["E"]] as const).flat(1 as any) } type P = ReturnType<typeof get>[number] extends "E" ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"function get() { return ([["E"]] as const).flat(1 as never) } type P = ReturnType<typeof get>[number] extends "E" ? string : number;"#,
      "P",
      "String",
    ),
    (
      r#"function f<D extends number>(d: D) { return ([["E"]] as const).flat(d)[0] } function get() { return f(1) } type P = ReturnType<typeof get> extends "E" ? string : number;"#,
      "P",
      "String",
    ),
    (
      r#"function f<D extends number>(d: D) { return ([["E"]] as const).flat(d)[0] } function get() { return f(0) } type P = ReturnType<typeof get> extends "E" ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"function all<T extends readonly unknown[]>(a: T) { return Promise.all(a) } function get() { return all([1, "a"]) } type P = Awaited<ReturnType<typeof get>> extends [number, string] ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"function all<T extends readonly unknown[]>(a: T) { return Promise.all(a) } function get() { return all([1, "a"] as const) } type P = Awaited<ReturnType<typeof get>> extends [number, string] ? string : number;"#,
      "P",
      "String",
    ),
    (
      r#"function all<T extends readonly unknown[]>(a: T) { return Promise.all(a) } function get() { return all([Promise.resolve(1), "a"]) } type P = Awaited<ReturnType<typeof get>> extends [number, string] ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"declare const h: () => "x"; declare function f<T>(p: T, q: NoInfer<T>): T; function get() { return f(() => "x", h) } type P = ReturnType<typeof get> extends (() => "x") ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"declare function f<T>(p: T, q: NoInfer<T>): T; function get() { return f(() => { return "x" }, (): "x" => "x") } type P = ReturnType<typeof get> extends (() => "x") ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"declare function f<const T>(a: () => T): T; function get() { return f(() => "x") } type P = ReturnType<typeof get> extends "x" ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"declare function f<const T>(a: T | (() => T)): T; function get() { return f(() => "x") } type P = ReturnType<typeof get> extends "x" ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"declare function f<const T>(a: NoInfer<T> | (() => T)): T; function get() { return f(() => "x") } type P = ReturnType<typeof get> extends "x" ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"declare function f<T = "x">(v: Readonly<NoInfer<T>>): T; function get() { return f("x") } type P = ReturnType<typeof get> extends "x" ? string : number;"#,
      "P",
      "String",
    ),
    (
      r#"declare function f<T>(v: Readonly<NoInfer<T>>): T; function get() { return f("x") } type P = ReturnType<typeof get> extends "x" ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"declare const f: (<T>(x: T) => T) | ((this: void, x: number) => 1); function get() { return f(1) } type P = ReturnType<typeof get> extends 1 | "g" ? string : number;"#,
      "P",
      "String",
    ),
    (
      r#"declare const f: ((this: void, x: number) => 1) | (<T>(x: T) => T); function get() { return f(1) } type P = ReturnType<typeof get> extends 1 | "g" ? string : number;"#,
      "P",
      "String",
    ),
    (
      r#"declare const f: (<T>(this: void, x: T) => T) | (<U>(this: void, x: U) => "g"); function get() { return f(1) } type P = ReturnType<typeof get> extends 1 | "g" ? string : number;"#,
      "P",
      "String",
    ),
    (
      "declare const f: (<T extends unknown[]>(...args: T) => 1) | ((x: number) => 2); function get() { return f(1) } type P = ReturnType<typeof get> extends 1 | 2 ? string : number;",
      "P",
      "String",
    ),
    (
      "declare const f: (<T extends unknown[]>(...args: T) => 1) | (<U extends unknown[]>(...args: U) => 2); function get() { return f(1) } type P = ReturnType<typeof get> extends 1 | 2 ? string : number;",
      "P",
      "String",
    ),
    (
      "declare const f: (<T extends unknown[]>(...args: [...T, number]) => T[0]) | ((x: 1, y: 2) => 2); function get() { return f(1, 2) } type P = ReturnType<typeof get> extends 1 | 2 ? string : number;",
      "P",
      "Number",
    ),
    (
      "declare const f: (<T extends unknown[]>(...args: [...T]) => T[0]) | ((x: number) => 2); function get() { return f(1) } type P = ReturnType<typeof get> extends number ? string : number;",
      "P",
      "Number",
    ),
    (
      "declare const f: (<T extends unknown[]>(...args: [...T]) => T[0]) | ((x: number) => 2); function get() { return f(1 as const) } type P = unknown extends ReturnType<typeof get> ? string : number;",
      "P",
      "String",
    ),
    (
      "declare const f: (<T extends unknown[]>(...args: [...T]) => T) | ((x: number, y: number) => 2); function get() { return f(1, 2) } type P = unknown extends ReturnType<typeof get> ? string : number;",
      "P",
      "Number",
    ),
    (
      r#"declare const f: (<T>(x: T | undefined) => T) | (<U>(x: U) => "g"); function get() { return f(1) } type P = ReturnType<typeof get> extends 1 | "g" ? string : number;"#,
      "P",
      "String",
    ),
    (
      r#"declare const f: (<T>(x: T | T[]) => T) | (<U>(x: U) => "g"); function get() { return f(1) } type P = ReturnType<typeof get> extends 1 | "g" ? string : number;"#,
      "P",
      "String",
    ),
    (
      "declare const f: (<T>(x: T | T[]) => T) | { <T>(x: (v: string) => T): T; (): 1 }; function get() { return f(() => null) } type P = ReturnType<typeof get> extends 1 | (() => null) ? string : number;",
      "P",
      "String",
    ),
    (
      "declare const f: (<T>(x: T | T[]) => T) | { <T>(x: (v: string) => T): T; (): 1 }; function get() { return f(() => null) } type P = null extends ReturnType<typeof get> ? string : number;",
      "P",
      "Number",
    ),
    (
      r#"declare const f: (<T>(x: (v: T) => void) => T) | (<T>(x: T) => T); function get() { return f(() => "x") } type P = ReturnType<typeof get> extends (() => string) ? string : number;"#,
      "P",
      "String",
    ),
    (
      "type A<T extends string> = NoInfer<T> extends infer U ? U : never;",
      "A<string>",
      "Object",
    ),
    (
      "type A<T extends number> = NoInfer<T> extends infer U ? U : never;",
      "A<number>",
      "Object",
    ),
    (
      "type A<T extends boolean> = NoInfer<T> extends infer U ? U : never;",
      "A<boolean>",
      "Object",
    ),
    (r#"type A<T> = ({ a: T } & { a: number })["a"];"#, "A<string>", "Number"),
    (
      r#"type A<T extends string | number> = ({ a: T } & { a: number })["a"];"#,
      "A<string | number>",
      "Number",
    ),
    (
      r#"type A<T extends Promise<string>> = ({ a: T } & { a: number })["a"];"#,
      "A<Promise<string>>",
      "Number",
    ),
    (
      r#"type A<T extends { a: string }> = ({ a: T } & { a: number })["a"];"#,
      "A<{ a: string }>",
      "Number",
    ),
    ("type A<T> = keyof (T | { a: string });", "A<string>", "String"),
    ("type A<T> = keyof (T | { 1: string });", "A<string>", "Number"),
    (
      "type A<T> = keyof (T | { a: number, b: string });",
      "A<string>",
      "String",
    ),
    (
      "type A<T extends [string, number]> = Extract<[T], T>;",
      "A<[string, number]>",
      "void 0",
    ),
    (
      "type A<T extends [string, number]> = Extract<T, [T]>;",
      "A<[string, number]>",
      "void 0",
    ),
    (
      "type A<T extends [string, number]> = Extract<T, [T, T, T]>;",
      "A<[string, number]>",
      "void 0",
    ),
    (
      "type A<T extends [string, number]> = Extract<[T, T, T], T>;",
      "A<[string, number]>",
      "void 0",
    ),
    (
      "type A<T extends Promise<string>> = Parameters<(x: T & string) => void>[0];",
      "A<Promise<string>>",
      "String",
    ),
    (
      "type A<T extends Promise<string>> = Parameters<(x: Exclude<T, T>) => void>[0];",
      "A<Promise<string>>",
      "void 0",
    ),
    (
      "type A<T extends Promise<string>> = ConstructorParameters<new (x: T & string) => {}>[0];",
      "A<Promise<string>>",
      "String",
    ),
    (
      "type A<T extends Promise<string>> = ConstructorParameters<new (x: Exclude<T, T>) => {}>[0];",
      "A<Promise<string>>",
      "void 0",
    ),
    (
      "type OnlyNumbers<V> = Extract<V, number>; type A<T extends { a: string }> = OnlyNumbers<Awaited<T>>;",
      "A<{ a: string }>",
      "Number",
    ),
    (
      "type OnlyNumbers<V> = Extract<V, number>; type A<T extends string[]> = OnlyNumbers<Awaited<T>>;",
      "A<string[]>",
      "Number",
    ),
    (
      "type OnlyNumbers<V> = Extract<V, number>; type A<T extends () => number> = OnlyNumbers<Awaited<T>>;",
      "A<() => number>",
      "Number",
    ),
    (
      "type A<T extends string[]> = Extract<Awaited<T>, number>;",
      "A<string[]>",
      "Number",
    ),
    (
      "type A<T extends string, U extends number> = T & U;",
      "A<string, number>",
      "Boolean",
    ),
    (
      "type A<T extends string, U extends number> = U & T;",
      "A<string, number>",
      "Boolean",
    ),
    (
      "type A<T extends string, U extends number> = [T] extends [U] ? T : never;",
      "A<string, number>",
      "Boolean",
    ),
    (
      "type A<T extends number, U extends bigint> = T & U;",
      "A<number, bigint>",
      "Boolean",
    ),
    (
      "type A<T extends number, U extends bigint> = U & T;",
      "A<number, bigint>",
      "Boolean",
    ),
    (
      "type A<T extends number, U extends bigint> = [T] extends [U] ? T : never;",
      "A<number, bigint>",
      "Boolean",
    ),
    (
      "type A<T extends number | string, U extends T> = U extends string ? T : never;",
      "A<string | number, 1>",
      "Object",
    ),
    (
      "type A<T extends number | string, U extends T> = U extends number ? T : never;",
      "A<string | number, 1>",
      "Object",
    ),
    (
      "type A<T extends number | string, U extends T> = U extends string ? T : string;",
      "A<string | number, 1>",
      "Object",
    ),
    ("type A<T extends string[]> = FlatArray<T, 0>;", "A<string[]>", "String"),
    (
      "type A<T extends readonly number[]> = FlatArray<T, 1>;",
      "A<readonly number[]>",
      "Number",
    ),
    (
      "type A<T extends boolean> = FlatArray<T, 1> & string;",
      "A<boolean>",
      "void 0",
    ),
    (
      r#"type A<T extends { a: string }> = { [K in keyof T as K]: T[K] }["a"];"#,
      "A<{ a: string }>",
      "String",
    ),
    (
      r#"type A<T extends { a: string }> = { [K in keyof T as K]: number }["a"];"#,
      "A<{ a: string }>",
      "Number",
    ),
    (
      r#"type A<T extends { a: string }> = Omit<T, never>["a"];"#,
      "A<{ a: string }>",
      "String",
    ),
    (
      r#"type A<T extends { a: string }> = Omit<T, keyof {}>["a"];"#,
      "A<{ a: string }>",
      "String",
    ),
    (
      r#"type A<T extends { a: string, b: string }> = T[keyof Pick<T, "a">];"#,
      "A<{ a: string, b: string }>",
      "String",
    ),
    (
      r#"type A<T extends { a: string, b: string }> = T[keyof Pick<T, "a" | "b">];"#,
      "A<{ a: string, b: string }>",
      "String",
    ),
    (
      r#"type A<T extends { a: string, b: string }> = T[keyof Readonly<Pick<T, "a">>];"#,
      "A<{ a: string, b: string }>",
      "String",
    ),
    (
      r#"function get() { return ([["E"]] as const).flat(-1) } type P = ReturnType<typeof get>[number] extends "E" ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"function get() { return ([["E"]] as const).flat(1) } type P = ReturnType<typeof get>[number] extends "E" ? string : number;"#,
      "P",
      "String",
    ),
    (
      r#"function get() { return Promise.all([1, "a"]) } type P = Awaited<ReturnType<typeof get>> extends [number, string] ? string : number;"#,
      "P",
      "String",
    ),
    (
      r#"declare function f<T>(p: T, q: NoInfer<T>): T; function get() { return f(() => "x", () => "x") } type P = ReturnType<typeof get> extends (() => "x") ? string : number;"#,
      "P",
      "Number",
    ),
    (
      r#"declare function f<const T>(a: () => T): T; function get() { return f(() => "x" as const) } type P = ReturnType<typeof get> extends "x" ? string : number;"#,
      "P",
      "String",
    ),
    (
      r#"declare const f: (<T>(x: T) => T) | ((x: number) => 1); function get() { return f(1) } type P = ReturnType<typeof get> extends 1 | "g" ? string : number;"#,
      "P",
      "String",
    ),
    (
      r#"declare const f: (<T>(x: T) => T) | (<U>(x: U) => "g"); function get() { return f(1) } type P = ReturnType<typeof get> extends 1 | "g" ? string : number;"#,
      "P",
      "String",
    ),
    (
      "type A<T extends number> = T extends infer U ? U : never;",
      "A<number>",
      "Number",
    ),
    ("type A<T> = T & number;", "A<string>", "Number"),
    (
      "type A<T> = keyof (T | { a: number, 1: string });",
      "A<string>",
      "Object",
    ),
    (
      "type A<T extends [string, number]> = Extract<T, T>;",
      "A<[string, number]>",
      "Object",
    ),
    (
      "type A<T extends Promise<string>> = Parameters<(x: T) => void>[0];",
      "A<Promise<string>>",
      "Object",
    ),
    (
      "type A<T extends number | string, U extends T> = U extends string ? U : never;",
      "A<string | number, 1>",
      "String",
    ),
    (
      "type A<T extends string[]> = FlatArray<T, -1>;",
      "A<string[]>",
      "Object",
    ),
    (
      r#"type A<T extends { a: string }> = { [K in keyof T]: T[K] }["a"];"#,
      "A<{ a: string }>",
      "String",
    ),
    (
      r#"type A<T extends { a: string }> = T["a"];"#,
      "A<{ a: string }>",
      "String",
    ),
    (
      "type A<T extends { a: string, b: string }> = T[keyof { a: string }];",
      "A<{ a: string, b: string }>",
      "String",
    ),
  ] {
    let js = legacy_metadata(&format!(
      "{declarations} function d(...a: any[]) {{}} class C {{ @d a!: {ty} }}"
    ));
    let expected = format!("_ts_metadata(\"design:type\", {expected})");
    assert!(js.contains(&expected), "{declarations} | {ty} | {expected}\n{js}");
  }
}

/// A constraint of a type parameter does not tell which member of `{ [K in keyof T]: boolean }[keyof T]` a value is. So the
/// values that also have this constraint have no common type with it.
#[test]
fn test_legacy_decorator_metadata_of_mapped_members() {
  for (params, ty, arg, expected) in [
    (
      "T extends number",
      "Extract<[{[K in keyof T]:string}[keyof T]],[T]>[0]",
      "number",
      "Number",
    ),
    (
      "T extends number",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "number",
      "Number",
    ),
    (
      "T extends string",
      "Extract<[{[K in keyof T]:number}[keyof T]],[T]>[0]",
      "string",
      "Number",
    ),
    (
      "T extends string",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "string",
      "String",
    ),
    (
      "T extends string",
      "Extract<[{[K in keyof T]:string}[keyof T]],[T]>[0]",
      "string",
      "String",
    ),
    (
      "T extends number",
      "Extract<[{[K in keyof T]:number}[keyof T]],[T]>[0]",
      "number",
      "Number",
    ),
    (
      "T extends number",
      "Extract<{[K in keyof T]:string}[keyof T],T>",
      "number",
      "void 0",
    ),
    (
      "T extends number",
      "Exclude<{[K in keyof T]:string}[keyof T],T>",
      "number",
      "String",
    ),
    (
      "T extends number",
      "[{[K in keyof T]:string}[keyof T]] extends [T] ? string : number",
      "number",
      "Object",
    ),
    (
      "T extends number",
      "{[K in keyof T]:string}[keyof T]",
      "number",
      "String",
    ),
    (
      "T extends string",
      "Extract<[{[K in keyof T]:1}[keyof T]],[T]>[0]",
      "string",
      "Number",
    ),
    (
      "T extends bigint",
      "Extract<[{[K in keyof T]:string}[keyof T]],[T]>[0]",
      "bigint",
      "BigInt",
    ),
    (
      "T extends bigint",
      "Extract<[{[K in keyof T]:number}[keyof T]],[T]>[0]",
      "bigint",
      "Number",
    ),
    (
      "T extends bigint",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "bigint",
      "BigInt",
    ),
    (
      "T extends bigint",
      "Extract<[{[K in keyof T]:1}[keyof T]],[T]>[0]",
      "bigint",
      "Number",
    ),
    (
      "T extends 1",
      "Extract<[{[K in keyof T]:string}[keyof T]],[T]>[0]",
      "1",
      "Number",
    ),
    (
      "T extends 1",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "1",
      "Number",
    ),
    (
      r#"T extends "x""#,
      "Extract<[{[K in keyof T]:number}[keyof T]],[T]>[0]",
      r#""x""#,
      "Number",
    ),
    (
      r#"T extends "x""#,
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      r#""x""#,
      "String",
    ),
    (
      r#"T extends "x""#,
      "Extract<[{[K in keyof T]:1}[keyof T]],[T]>[0]",
      r#""x""#,
      "Number",
    ),
    (
      "T extends any",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "any",
      "Object",
    ),
    (
      "T extends unknown",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "unknown",
      "Object",
    ),
    (
      "T extends 1|2",
      "Extract<[{[K in keyof T]:string}[keyof T]],[T]>[0]",
      "1|2",
      "Number",
    ),
    (
      "T extends 1|2",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "1|2",
      "Number",
    ),
    (
      "T extends string|number",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "string|number",
      "Object",
    ),
    (
      "T extends string[]",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "string[]",
      "Object",
    ),
    (
      "T extends readonly string[]",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "readonly string[]",
      "Object",
    ),
    (
      "T extends [string,number]",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "[string,number]",
      "Object",
    ),
    (
      "T extends {x:number}",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "{x:number}",
      "Object",
    ),
    (
      "T extends {x:string}",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "{x:string}",
      "Object",
    ),
    (
      "T extends {x?:string}",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "{x?:string}",
      "Object",
    ),
    (
      "T extends Promise<string>",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "Promise<string>",
      "Object",
    ),
    (
      "T extends ()=>number",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "()=>number",
      "Object",
    ),
    (
      "T extends {x:string}|{x:number}",
      "Extract<[{[K in keyof T]:boolean}[keyof T]],[T]>[0]",
      "{x:string}|{x:number}",
      "Object",
    ),
  ] {
    let code = format!("type A<{params}> = {ty}; class C {{ @d p!: A<{arg}> }}");
    let js = legacy_metadata(&code);
    assert!(
      js.contains(&format!("_ts_metadata(\"design:type\", {expected})")),
      "{code}\n{js}"
    );
  }
}

/// TypeScript selects the branch of a condition as soon as the checked type has no type parameter, and reads the members of a
/// mapped type by its keys.
#[test]
fn test_legacy_decorator_metadata_of_selected_keys() {
  for (declarations, ty, expected) in [
    (
      r#"declare const f: {(p0:undefined):"r";<T>(p0:NoInfer<T>):1}|(<const T>(p0:T&{},...r:unknown[])=>T); function get() { return f(()=>1,[1] as const) } type T = [ReturnType<typeof get>] extends [1 | (() => 1)] ? string : number;"#,
      "T",
      "String",
    ),
    (
      r#"type A<T extends { x?: string }> = Extract<T["x" & keyof T], T | number>;"#,
      "A<{ x?: string }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string }> = Extract<T["x" & keyof T], T | string>;"#,
      "A<{ x?: string }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string }> = Extract<T["x" & keyof T], T | boolean>;"#,
      "A<{ x?: string }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string }> = Extract<T[keyof T & "x"], T | number>;"#,
      "A<{ x?: string }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string }> = Extract<T[keyof T & "x"], T | string>;"#,
      "A<{ x?: string }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string }> = Extract<T[keyof T & "x"], T | boolean>;"#,
      "A<{ x?: string }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: number }> = Extract<T["x" & keyof T], T | number>;"#,
      "A<{ x?: number }>",
      "Number",
    ),
    (
      r#"type A<T extends { x?: number }> = Extract<T["x" & keyof T], T | boolean>;"#,
      "A<{ x?: number }>",
      "Number",
    ),
    (
      r#"type A<T extends { x?: number }> = Extract<T[keyof T & "x"], T | number>;"#,
      "A<{ x?: number }>",
      "Number",
    ),
    (
      r#"type A<T extends { x?: number }> = Extract<T[keyof T & "x"], T | boolean>;"#,
      "A<{ x?: number }>",
      "Number",
    ),
    (
      r#"type A<T extends { x?: boolean }> = Extract<T["x" & keyof T], T | boolean>;"#,
      "A<{ x?: boolean }>",
      "Boolean",
    ),
    (
      r#"type A<T extends { x?: boolean }> = Extract<T[keyof T & "x"], T | boolean>;"#,
      "A<{ x?: boolean }>",
      "Boolean",
    ),
    (
      r#"type A<T extends { x?: bigint }> = Extract<T["x" & keyof T], T | number>;"#,
      "A<{ x?: bigint }>",
      "BigInt",
    ),
    (
      r#"type A<T extends { x?: bigint }> = Extract<T["x" & keyof T], T | string>;"#,
      "A<{ x?: bigint }>",
      "BigInt",
    ),
    (
      r#"type A<T extends { x?: bigint }> = Extract<T["x" & keyof T], T | boolean>;"#,
      "A<{ x?: bigint }>",
      "BigInt",
    ),
    (
      r#"type A<T extends { x?: bigint }> = Extract<T[keyof T & "x"], T | number>;"#,
      "A<{ x?: bigint }>",
      "BigInt",
    ),
    (
      r#"type A<T extends { x?: bigint }> = Extract<T[keyof T & "x"], T | string>;"#,
      "A<{ x?: bigint }>",
      "BigInt",
    ),
    (
      r#"type A<T extends { x?: bigint }> = Extract<T[keyof T & "x"], T | boolean>;"#,
      "A<{ x?: bigint }>",
      "BigInt",
    ),
    (
      r#"type A<T extends { x?: symbol }> = Extract<T["x" & keyof T], T | number>;"#,
      "A<{ x?: symbol }>",
      "Symbol",
    ),
    (
      r#"type A<T extends { x?: symbol }> = Extract<T["x" & keyof T], T | string>;"#,
      "A<{ x?: symbol }>",
      "Symbol",
    ),
    (
      r#"type A<T extends { x?: symbol }> = Extract<T["x" & keyof T], T | boolean>;"#,
      "A<{ x?: symbol }>",
      "Symbol",
    ),
    (
      r#"type A<T extends { x?: symbol }> = Extract<T[keyof T & "x"], T | number>;"#,
      "A<{ x?: symbol }>",
      "Symbol",
    ),
    (
      r#"type A<T extends { x?: symbol }> = Extract<T[keyof T & "x"], T | string>;"#,
      "A<{ x?: symbol }>",
      "Symbol",
    ),
    (
      r#"type A<T extends { x?: symbol }> = Extract<T[keyof T & "x"], T | boolean>;"#,
      "A<{ x?: symbol }>",
      "Symbol",
    ),
    (
      r#"type A<T extends { x: string }> = Extract<T["x" & keyof T], T | boolean>;"#,
      "A<{ x: string }>",
      "String",
    ),
    (
      r#"type A<T extends { x: string }> = Extract<T[keyof T & "x"], T | boolean>;"#,
      "A<{ x: string }>",
      "String",
    ),
    (
      r#"type A<T extends { x: string | undefined }> = Extract<T["x" & keyof T], T | number>;"#,
      "A<{ x: string | undefined }>",
      "String",
    ),
    (
      r#"type A<T extends { x: string | undefined }> = Extract<T["x" & keyof T], T | string>;"#,
      "A<{ x: string | undefined }>",
      "String",
    ),
    (
      r#"type A<T extends { x: string | undefined }> = Extract<T["x" & keyof T], T | boolean>;"#,
      "A<{ x: string | undefined }>",
      "String",
    ),
    (
      r#"type A<T extends { x: string | undefined }> = Extract<T[keyof T & "x"], T | number>;"#,
      "A<{ x: string | undefined }>",
      "String",
    ),
    (
      r#"type A<T extends { x: string | undefined }> = Extract<T[keyof T & "x"], T | string>;"#,
      "A<{ x: string | undefined }>",
      "String",
    ),
    (
      r#"type A<T extends { x: string | undefined }> = Extract<T[keyof T & "x"], T | boolean>;"#,
      "A<{ x: string | undefined }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string | null }> = Extract<T["x" & keyof T], T | number>;"#,
      "A<{ x?: string | null }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string | null }> = Extract<T["x" & keyof T], T | string>;"#,
      "A<{ x?: string | null }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string | null }> = Extract<T["x" & keyof T], T | boolean>;"#,
      "A<{ x?: string | null }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string | null }> = Extract<T[keyof T & "x"], T | number>;"#,
      "A<{ x?: string | null }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string | null }> = Extract<T[keyof T & "x"], T | string>;"#,
      "A<{ x?: string | null }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string | null }> = Extract<T[keyof T & "x"], T | boolean>;"#,
      "A<{ x?: string | null }>",
      "String",
    ),
    (
      r#"type A<T extends {x:string, y:number}> = Extract<T["x" & keyof T], T | boolean>;"#,
      "A<{x:string, y:number}>",
      "String",
    ),
    (
      r#"type A<T extends {x:string, y:number}> = Extract<T[keyof T & "x"], T | boolean>;"#,
      "A<{x:string, y:number}>",
      "String",
    ),
    (
      r#"type A<T extends {x:1, y:2}> = Extract<T["x" & keyof T], T | boolean>;"#,
      "A<{x:1, y:2}>",
      "Number",
    ),
    (
      r#"type A<T extends {x:1, y:2}> = Extract<T[keyof T & "x"], T | boolean>;"#,
      "A<{x:1, y:2}>",
      "Number",
    ),
    (
      r#"type A<T extends {x?:string, y?:number}> = Extract<T["x" & keyof T], T | number>;"#,
      "A<{x?:string, y?:number}>",
      "String",
    ),
    (
      r#"type A<T extends {x?:string, y?:number}> = Extract<T["x" & keyof T], T | string>;"#,
      "A<{x?:string, y?:number}>",
      "String",
    ),
    (
      r#"type A<T extends {x?:string, y?:number}> = Extract<T["x" & keyof T], T | boolean>;"#,
      "A<{x?:string, y?:number}>",
      "String",
    ),
    (
      r#"type A<T extends {x?:string, y?:number}> = Extract<T[keyof T & "x"], T | number>;"#,
      "A<{x?:string, y?:number}>",
      "String",
    ),
    (
      r#"type A<T extends {x?:string, y?:number}> = Extract<T[keyof T & "x"], T | string>;"#,
      "A<{x?:string, y?:number}>",
      "String",
    ),
    (
      r#"type A<T extends {x?:string, y?:number}> = Extract<T[keyof T & "x"], T | boolean>;"#,
      "A<{x?:string, y?:number}>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string }> = Extract<T["x"], T | number>;"#,
      "A<{ x?: string }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string }> = Extract<T["x"], T | string>;"#,
      "A<{ x?: string }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string }> = Extract<T["x"], T | boolean>;"#,
      "A<{ x?: string }>",
      "String",
    ),
    (
      r#"type A<T extends { x?: string }> = T["x" & keyof T];"#,
      "A<{ x?: string }>",
      "Object",
    ),
    (
      r#"type A<T extends { x?: number }> = T["x" & keyof T];"#,
      "A<{ x?: number }>",
      "Object",
    ),
    (
      "type A<T extends number> = Extract<T[keyof T], T | number>;",
      "A<number>",
      "Number",
    ),
    (
      r#"type A<T extends {x?:string}> = Extract<T["x" & keyof T], T | number>;"#,
      "A<{x?:string}>",
      "String",
    ),
    (
      "type A<T extends string> = Extract<Readonly<T>[keyof T], T>;",
      "A<string>",
      "String",
    ),
    (
      "type A<T extends string> = Extract<Readonly<T>[keyof T], string>;",
      "A<string>",
      "String",
    ),
    (
      "type A<T extends number> = Extract<Readonly<T>[keyof T], string>;",
      "A<number>",
      "String",
    ),
    (
      "type A<T extends number> = Extract<Readonly<T>[keyof T], T | number>;",
      "A<number>",
      "Number",
    ),
    (
      "type A<T extends boolean> = Extract<Readonly<T>[keyof T], string>;",
      "A<boolean>",
      "String",
    ),
    (
      "type A<T extends bigint> = Extract<Readonly<T>[keyof T], string>;",
      "A<bigint>",
      "String",
    ),
    (
      "type A<T extends null> = Extract<Readonly<T>[keyof T], string>;",
      "A<null>",
      "String",
    ),
    (
      "type A<T extends undefined> = Extract<Readonly<T>[keyof T], string>;",
      "A<undefined>",
      "String",
    ),
    (
      r#"type A<T extends 1 | "x"> = Extract<Readonly<T>[keyof T], string>;"#,
      r#"A<1 | "x">"#,
      "String",
    ),
    (
      "type A<T extends unknown> = Extract<Readonly<T>[keyof T], string>;",
      "A<unknown>",
      "String",
    ),
    (
      "type A<T extends string[]> = Extract<Readonly<T>[keyof T], string>;",
      "A<string[]>",
      "String",
    ),
    (
      "type A<T extends readonly string[]> = Extract<Readonly<T>[keyof T], string>;",
      "A<readonly string[]>",
      "String",
    ),
    (
      "type A<T extends [string,number]> = Extract<Readonly<T>[keyof T], string>;",
      "A<[string,number]>",
      "String",
    ),
    (
      "type A<T extends {x:number}> = Extract<Readonly<T>[keyof T], string>;",
      "A<{x:number}>",
      "String",
    ),
    (
      "type A<T extends {x?:string}> = Extract<Readonly<T>[keyof T], string>;",
      "A<{x?:string}>",
      "String",
    ),
    (
      "type A<T extends Promise<string>> = Extract<Readonly<T>[keyof T], string>;",
      "A<Promise<string>>",
      "String",
    ),
    (
      "type A<T extends ()=>number> = Extract<Readonly<T>[keyof T], string>;",
      "A<()=>number>",
      "String",
    ),
    (
      "type A<T extends {x:string}|{x:number}> = Extract<Readonly<T>[keyof T], string>;",
      "A<{x:string}|{x:number}>",
      "String",
    ),
  ] {
    let js = legacy_metadata(&format!(
      "{declarations} function d(...a: any[]) {{}} class C {{ @d p!: {ty} }}"
    ));
    let expected = format!("_ts_metadata(\"design:type\", {expected})");
    assert!(js.contains(&expected), "{declarations} | {ty} | {expected}\n{js}");
  }
}

/// The type after `infer`, and the result of a function, depend on the type parameters of the condition around them.
#[test]
fn test_legacy_decorator_metadata_of_inferred_results() {
  for (declarations, ty, expected) in [
    (
      "type A<T extends string> = Extract<T extends infer U ? U : never, T>;",
      "A<string>",
      "String",
    ),
    (
      "type A<T extends string> = Extract<T extends infer U ? U : never, string>;",
      "A<string>",
      "String",
    ),
    (
      "type A<T extends string> = Extract<T extends infer U ? U : never, T | number>;",
      "A<string>",
      "String",
    ),
    (
      "type A<T extends string> = Extract<[T extends infer U ? U : never],[T]>[0];",
      "A<string>",
      "String",
    ),
    (
      "type A<T extends number> = Extract<T extends infer U ? U : never, T>;",
      "A<number>",
      "Number",
    ),
    (
      "type A<T extends number> = Extract<T extends infer U ? U : never, T | number>;",
      "A<number>",
      "Number",
    ),
    (
      "type A<T extends number> = (T extends infer U ? U : never) & number;",
      "A<number>",
      "Number",
    ),
    (
      "type A<T extends number> = Extract<[T extends infer U ? U : never],[T]>[0];",
      "A<number>",
      "Number",
    ),
    (
      "type A<T extends bigint> = Extract<T extends infer U ? U : never, T>;",
      "A<bigint>",
      "BigInt",
    ),
    (
      "type A<T extends bigint> = Extract<T extends infer U ? U : never, T | number>;",
      "A<bigint>",
      "BigInt",
    ),
    (
      "type A<T extends bigint> = Extract<[T extends infer U ? U : never],[T]>[0];",
      "A<bigint>",
      "BigInt",
    ),
    (
      "type A<T extends never> = Extract<T extends infer U ? U : never, string>;",
      "A<never>",
      "String",
    ),
    (
      "type A<T extends never> = Extract<T extends infer U ? U : never, T | number>;",
      "A<never>",
      "Number",
    ),
    (
      "type A<T extends never> = (T extends infer U ? U : never) & number;",
      "A<never>",
      "Number",
    ),
    (
      r#"type A<T extends 1 | "x"> = Extract<T extends infer U ? U : never, string>;"#,
      r#"A<1 | "x">"#,
      "String",
    ),
    (
      r#"type A<T extends 1 | "x"> = (T extends infer U ? U : never) & number;"#,
      r#"A<1 | "x">"#,
      "Number",
    ),
    (
      "type A<T extends unknown> = Extract<T extends infer U ? U : never, string>;",
      "A<unknown>",
      "String",
    ),
    (
      "type A<T extends unknown> = (T extends infer U ? U : never) & number;",
      "A<unknown>",
      "Number",
    ),
    (
      "type A<T extends string[]> = Extract<T extends infer U ? U : never, string>;",
      "A<string[]>",
      "String",
    ),
    (
      "type A<T extends string[]> = (T extends infer U ? U : never) & number;",
      "A<string[]>",
      "Number",
    ),
    (
      "type A<T extends readonly string[]> = Extract<T extends infer U ? U : never, string>;",
      "A<readonly string[]>",
      "String",
    ),
    (
      "type A<T extends readonly string[]> = (T extends infer U ? U : never) & number;",
      "A<readonly string[]>",
      "Number",
    ),
    (
      "type A<T extends [string,number]> = Extract<T extends infer U ? U : never, string>;",
      "A<[string,number]>",
      "String",
    ),
    (
      "type A<T extends [string,number]> = (T extends infer U ? U : never) & number;",
      "A<[string,number]>",
      "Number",
    ),
    (
      "type A<T extends {x:number}> = Extract<T extends infer U ? U : never, string>;",
      "A<{x:number}>",
      "String",
    ),
    (
      "type A<T extends {x:number}> = (T extends infer U ? U : never) & number;",
      "A<{x:number}>",
      "Number",
    ),
    (
      "type A<T extends {x?:string}> = Extract<T extends infer U ? U : never, string>;",
      "A<{x?:string}>",
      "String",
    ),
    (
      "type A<T extends {x?:string}> = (T extends infer U ? U : never) & number;",
      "A<{x?:string}>",
      "Number",
    ),
    (
      "type A<T extends Promise<string>> = Extract<T extends infer U ? U : never, string>;",
      "A<Promise<string>>",
      "String",
    ),
    (
      "type A<T extends Promise<string>> = (T extends infer U ? U : never) & number;",
      "A<Promise<string>>",
      "Number",
    ),
    (
      "type A<T extends ()=>number> = Extract<T extends infer U ? U : never, string>;",
      "A<()=>number>",
      "String",
    ),
    (
      "type A<T extends ()=>number> = (T extends infer U ? U : never) & number;",
      "A<()=>number>",
      "Number",
    ),
    (
      "type A<T extends {x:string}|{x:number}> = Extract<T extends infer U ? U : never, string>;",
      "A<{x:string}|{x:number}>",
      "String",
    ),
    (
      "type A<T extends {x:string}|{x:number}> = (T extends infer U ? U : never) & number;",
      "A<{x:string}|{x:number}>",
      "Number",
    ),
    (
      "type A<T extends string> = Exclude<ReturnType<() => T>, T>;",
      "A<string>",
      "void 0",
    ),
    (
      "type A<T extends string> = Exclude<ReturnType<() => T>, number>;",
      "A<string>",
      "String",
    ),
    (
      "type A<T extends string> = Extract<ReturnType<() => T>, T | number>;",
      "A<string>",
      "String",
    ),
    (
      "type A<T extends string> = (ReturnType<() => T>) & number;",
      "A<string>",
      "void 0",
    ),
    (
      "type A<T extends number> = Exclude<ReturnType<() => T>, T>;",
      "A<number>",
      "void 0",
    ),
    (
      "type A<T extends number> = Extract<ReturnType<() => T>, string>;",
      "A<number>",
      "void 0",
    ),
    (
      "type A<T extends number> = Exclude<ReturnType<() => T>, number>;",
      "A<number>",
      "Number",
    ),
    (
      "type A<T extends boolean> = Exclude<ReturnType<() => T>, T>;",
      "A<boolean>",
      "void 0",
    ),
    (
      "type A<T extends boolean> = Extract<ReturnType<() => T>, string>;",
      "A<boolean>",
      "void 0",
    ),
    (
      "type A<T extends boolean> = Exclude<ReturnType<() => T>, number>;",
      "A<boolean>",
      "Boolean",
    ),
    (
      "type A<T extends boolean> = Extract<ReturnType<() => T>, T | number>;",
      "A<boolean>",
      "Boolean",
    ),
    (
      "type A<T extends boolean> = (ReturnType<() => T>) & number;",
      "A<boolean>",
      "void 0",
    ),
    (
      "type A<T extends bigint> = Exclude<ReturnType<() => T>, T>;",
      "A<bigint>",
      "void 0",
    ),
    (
      "type A<T extends bigint> = Extract<ReturnType<() => T>, string>;",
      "A<bigint>",
      "void 0",
    ),
    (
      "type A<T extends bigint> = Exclude<ReturnType<() => T>, number>;",
      "A<bigint>",
      "BigInt",
    ),
    (
      "type A<T extends bigint> = Extract<ReturnType<() => T>, T | number>;",
      "A<bigint>",
      "BigInt",
    ),
    (
      "type A<T extends bigint> = (ReturnType<() => T>) & number;",
      "A<bigint>",
      "void 0",
    ),
    (
      "type A<T extends null> = Exclude<ReturnType<() => T>, T>;",
      "A<null>",
      "void 0",
    ),
    (
      "type A<T extends null> = Extract<ReturnType<() => T>, string>;",
      "A<null>",
      "void 0",
    ),
    (
      "type A<T extends null> = Exclude<ReturnType<() => T>, number>;",
      "A<null>",
      "void 0",
    ),
    (
      "type A<T extends null> = Extract<ReturnType<() => T>, T | number>;",
      "A<null>",
      "void 0",
    ),
    (
      "type A<T extends null> = (ReturnType<() => T>) & number;",
      "A<null>",
      "void 0",
    ),
    (
      "type A<T extends undefined> = Exclude<ReturnType<() => T>, T>;",
      "A<undefined>",
      "void 0",
    ),
    (
      "type A<T extends undefined> = Extract<ReturnType<() => T>, string>;",
      "A<undefined>",
      "void 0",
    ),
    (
      "type A<T extends undefined> = Exclude<ReturnType<() => T>, number>;",
      "A<undefined>",
      "void 0",
    ),
    (
      "type A<T extends undefined> = Extract<ReturnType<() => T>, T | number>;",
      "A<undefined>",
      "void 0",
    ),
    (
      "type A<T extends undefined> = (ReturnType<() => T>) & number;",
      "A<undefined>",
      "void 0",
    ),
    (
      "type A<T extends never> = Exclude<ReturnType<() => T>, T>;",
      "A<never>",
      "void 0",
    ),
    (
      "type A<T extends never> = Extract<ReturnType<() => T>, string>;",
      "A<never>",
      "void 0",
    ),
    (
      "type A<T extends never> = Exclude<ReturnType<() => T>, number>;",
      "A<never>",
      "void 0",
    ),
    (
      "type A<T extends never> = Extract<ReturnType<() => T>, T | number>;",
      "A<never>",
      "void 0",
    ),
    (
      "type A<T extends never> = (ReturnType<() => T>) & number;",
      "A<never>",
      "void 0",
    ),
    (
      r#"type A<T extends 1 | "x"> = Exclude<ReturnType<() => T>, T>;"#,
      r#"A<1 | "x">"#,
      "void 0",
    ),
    (
      r#"type A<T extends 1 | "x"> = Exclude<ReturnType<() => T>, number>;"#,
      r#"A<1 | "x">"#,
      "String",
    ),
    (
      "type A<T extends unknown> = Exclude<ReturnType<() => T>, T>;",
      "A<unknown>",
      "void 0",
    ),
    (
      "type A<T extends string[]> = Exclude<ReturnType<() => T>, T>;",
      "A<string[]>",
      "void 0",
    ),
    (
      "type A<T extends readonly string[]> = Exclude<ReturnType<() => T>, T>;",
      "A<readonly string[]>",
      "void 0",
    ),
    (
      "type A<T extends [string,number]> = Exclude<ReturnType<() => T>, T>;",
      "A<[string,number]>",
      "void 0",
    ),
    (
      "type A<T extends {x:number}> = Exclude<ReturnType<() => T>, T>;",
      "A<{x:number}>",
      "void 0",
    ),
    (
      "type A<T extends {x?:string}> = Exclude<ReturnType<() => T>, T>;",
      "A<{x?:string}>",
      "void 0",
    ),
    (
      "type A<T extends Promise<string>> = Exclude<ReturnType<() => T>, T>;",
      "A<Promise<string>>",
      "void 0",
    ),
    (
      "type A<T extends ()=>number> = Exclude<ReturnType<() => T>, T>;",
      "A<()=>number>",
      "void 0",
    ),
    (
      "type A<T extends {x:string}|{x:number}> = Exclude<ReturnType<() => T>, T>;",
      "A<{x:string}|{x:number}>",
      "void 0",
    ),
    (
      "type A<T extends string[]> = InstanceType<new () => T & object> & string;",
      "A<any>",
      "void 0",
    ),
    (
      "type A<T extends { x: 1 }> = [T & object][0] & string;",
      "A<any>",
      "void 0",
    ),
    (
      r#"type A<T extends { x: 1 }> = { a: T & object }["a"] & number;"#,
      "A<any>",
      "void 0",
    ),
    (
      "type A<T extends string[]> = Extract<InstanceType<new () => T & object>, string>;",
      "A<any>",
      "void 0",
    ),
    (
      "type A<T extends object> = InstanceType<new () => T & object>;",
      "A<any>",
      "Object",
    ),
  ] {
    let js = legacy_metadata(&format!(
      "{declarations} function d(...a: any[]) {{}} class C {{ @d p!: {ty} }}"
    ));
    let expected = format!("_ts_metadata(\"design:type\", {expected})");
    assert!(js.contains(&expected), "{declarations} | {ty} | {expected}\n{js}");
  }
}
