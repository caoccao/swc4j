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
  let expected = r#"var exports = 1;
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
  let expected = "const { jsx: _jsx } = require(\"preact/jsx-runtime\");\nmodule.exports = _jsx(C, {\n  prop: 3\n});\n";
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
    "module.exports = 1;\n",
    transpile(
      "a.cts",
      MediaType::Cts,
      code,
      options(ImportsNotUsedAsValues::Remove, false)
    )
  );
  assert_eq!(
    "require(\"register\");\nmodule.exports = 1;\n",
    transpile(
      "a.cts",
      MediaType::Cts,
      code,
      options(ImportsNotUsedAsValues::Preserve, false)
    )
  );
  assert_eq!(
    "require(\"register\");\nrequire(\"reexport\");\nmodule.exports = 1;\n",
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
    "module.exports = 1;\n",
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
  let expected = "const fs = require(\"node:fs\");\nconsole.log(fs);\n";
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
fn test_commonjs_export_of_types() {
  // An export of a name that is only a type is removed, as TypeScript does,
  // unless the name is a value too.
  for code in [
    "import type { Foo } from \"types\";\nexport = Foo;",
    "interface Foo {}\nexport = Foo;",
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
    "const Foo = 1;\nmodule.exports = Foo;\n",
    transpile("a.cts", MediaType::Cts, code, TranspileOptions::default())
  );
}

#[test]
fn test_commonjs_export_assignment_at_end() {
  // As in TypeScript, `module.exports` is assigned after the statements, which
  // may declare the value.
  let code = "export = value;\nconst value = 1;\nconsole.log(\"body\");";
  assert_eq!(
    "const value = 1;\nconsole.log(\"body\");\nmodule.exports = value;\n",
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
  let expected = "const fs = require(\"node:fs\");\nmodule.exports = fs;\n";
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
      "module.exports = 1;\n",
      run("namespace module { export type T = number } export = 1;")
    );
    assert_eq!("var module;\n", run("interface T {} export = T; var module;"));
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
    assert!(run("export = 3; 'use strict'; f();").starts_with("('use strict');"));
    assert!(run("'use client'; interface X {} 'use server'; f();").starts_with("'use client';\n('use server');"));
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
    "'use client';\nrequire(\"register\");\nrequire(\"more\");\ninit();\nrequire('local');\nmodule.exports = 1;\n",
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
      "'use client';\nrequire(\"a\");\nrequire(\"b\");\ninit();\nrequire('local');\nmodule.exports = 1;\n",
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
    assert_eq!("require(\"m\");\n", run("export {} from 'm';", Some(ModuleKind::Cjs)));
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
      code.contains("Object.defineProperty(B, \"__proto__\"")
        && code.contains("value: A.y")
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
      precompile(&[], &["title"], Some("preact")),
    );
    assert!(
      code.contains("attr && \" \" + attr") && code.contains("id=\"a\"'"),
      "{code}"
    );
    assert_eq!(1, code.matches("_jsxAttr(").count());
    assert_eq!(attr.matches("read()").count(), code.matches("read()").count());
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
      assert!(js.contains(&format!(r#"Object.defineProperty(N, "{child}""#)), "{js}");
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
      js.contains(r#"Object.defineProperty(N, "__proto__""#) && js.contains("o.__proto__ = null;"),
      "{js}"
    );
    assert_javascript(&js);
  }
  // Nothing assigns the export, so reserve its slot before the first statement.
  let js = transpile(
    "a.ts",
    MediaType::TypeScript,
    "namespace N {export let __proto__: unknown; __proto__={k:42};} export=N;",
    Default::default(),
  );
  assert!(
    js.contains("Object.defineProperty(N, name,") && js.find("\"__proto__\"") < js.find("N.__proto__ ="),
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
  for (element, expected) in [
    (
      "<x-star colorInterpolation='ok'/>",
      r#"<x-star colorinterpolation="ok""#,
    ),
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
    ("const k=<string>'x';", "k"),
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
      assert!(js.contains("defineProperty(A, \"x\""), "{js}");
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
    assert!(js.contains("defineProperty(A, \"x\""), "{js}");
  }
  let js = run(&format!(
    "{prefix}namespace Z{{export interface x{{}}}}namespace A{{export import x=Z.x;}}export=A;"
  ));
  assert!(!js.contains("defineProperty") && !js.contains("A.x ="), "{js}");
  for receiver in ["class F{}", "function F(){}"] {
    let js = run(&format!(
      "{receiver} namespace F{{export const caller=42;}}export=F.caller;"
    ));
    assert!(js.contains("defineProperty(F, \"caller\""), "{js}");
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
    for declaration in [
      "const Symbol=()=> 'y'; class A {static [Symbol()]=42}",
      "const Symbol={for:()=> 'y'}; class A {static [Symbol.for('key')]=42}",
      "class A {static [`${dynamic}`]=42}",
      "class P{static y=0;} class A extends P {static y=42}",
    ] {
      let js = run(&format!(
        "{declaration} namespace A {{export interface y{{}}}} import V=A.y; export=V;"
      ));
      assert!(
        js.contains("module.exports = V;") && js.contains("const V = A.y;"),
        "{js}"
      );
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
    js.find("use strict") < js.find("Object.getOwnPropertyDescriptor")
      && js.find("Object.defineProperty") < js.find("set();"),
    "{js}"
  );
  assert_eq!(1, js.matches("defineProperty").count());
  for receiver in ["function N(){}", "class N {}"] {
    let js = run(&format!(
      "'use strict'; {receiver} namespace N {{export class name {{}} export const length=3;}} export=N;"
    ));
    for key in ["name", "length"] {
      assert!(js.contains(&format!("Object.defineProperty(N, \"{key}\"")), "{js}");
    }
  }
  let js = run(
    "function N(a,b){} namespace N {'use strict'; set(); export var length:number,name=42;function set(){length=41;}} namespace N {export var name:number;} export=N;",
  );
  assert!(
    js.find("!slot.writable") < js.find("set();")
      && js.matches("!slot.writable").count() == 2
      && js.matches("\"length\"").count() == 1
      && js.matches("\"name\"").count() == 2
      && js.matches("N.name =").count() == 1,
    "{js}"
  );
  for block in [
    "namespace N.F {export const length=3,name='x';}",
    "namespace N {export namespace F {export const length=3,name='x';}}",
  ] {
    let js = run(&format!("namespace N {{export function F(){{}}}} {block} export=N.F;"));
    for key in ["name", "length"] {
      assert!(js.contains(&format!("Object.defineProperty(F, \"{key}\"")), "{js}");
    }
  }
  for accessor in ["static get x(){return 1;}", "static set x(v:number){calls++;}"] {
    for own in ["", "static x=0;"] {
      let js = run(&format!(
        "class P{{{accessor}}} class A extends P{{{own}}} namespace A {{export const x=42, y=1;}} export=A;"
      ));
      assert_eq!(own.is_empty(), js.contains("Object.defineProperty(A, \"x\""), "{js}");
      // A base class can also get an accessor while it is initialized.
      assert!(js.contains("Object.defineProperty(A, \"y\""), "{js}");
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
      js.contains("Object(value) === value") && js.contains(&format!("Object.defineProperty(N, \"{child}\"")),
      "{js}"
    );
  }
  for (init, expected) in [
    ("class { static seen=this.name; }", "value: (0, class"),
    ("()=>1", "value: (0, ()=>1)"),
    ("class Named {}", "value: class Named"),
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
      assert!(js.contains("const B = A;") && js.contains("const x = B.y;"), "{js}");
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
  assert!(js.contains("typeof String") && js.contains(": String,"), "{js}");
  for name in ["Map", "Symbol", "Array", "TypeError", "Error"] {
    let js = run(
      &format!("function f({name},globalThis){{return eval('{name}');}}function dec(){{}} @dec class A {{}}"),
      DecoratorsTranspileOption::Ecma,
    );
    assert!(js.contains(&format!("function f({name}, globalThis)")), "{js}");
    let js = run(
      &format!("const {name}=42,globalThis=7;function dec(){{}} @dec class A {{}}"),
      DecoratorsTranspileOption::Ecma,
    );
    if name == "Array" {
      assert!(js.contains("const Array = 42") && js.contains("[].constructor"), "{js}");
    } else {
      assert!(
        js.starts_with("error: Decorator transform cannot access") && js.contains(name),
        "{js}"
      );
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
          "const Object=42,Reflect=43{global}; const _initClass=44,_initClass1=45,_initProto=46;function dec(){{}} @dec class A {{@dec f(){{}}}}"
        ),
        TranspileOptions {
          decorators: decorators.clone(),
          var_decl_imports: true,
          ..Default::default()
        },
      );
      assert!(
        js.contains("const Object = 42, Reflect = 43")
          && js.contains("const _initClass = 44, _initClass1 = 45, _initProto = 46;"),
        "{js}"
      );
      if decorators == DecoratorsTranspileOption::Ecma {
        assert!(
          js.contains("_initClass2();") && js.contains("_initProto1(this)"),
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
    ("const [a, ...r] = ['x', '#'] as const; WRITE", "r[0]"),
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

#[test]
fn test_alias_with_declared_and_unknown_members() {
  let run = |src: &str| transpile("a.ts", MediaType::TypeScript, src, Default::default());
  let types = "namespace A {export interface x {} export interface name {}}";
  for class in [
    "class A {declare static x: number} A.x = 42;",
    "class A {static [key()] = 42}",
    "function A() {} A[key()] = 42;",
    "function A() {} for (const k of ['x', 'y'] as const) A[k] = 42;",
    "function A() {} const K = {key: 'other', ...unknown} as const; A[K.key] = 42;",
  ] {
    for types in [types, ""] {
      if types.is_empty() && class.starts_with("function") {
        continue;
      }
      for export in ["export = V;", "export = V + 1;"] {
        let js = run(&format!("{class} {types} import V = A.x; {export}"));
        assert!(
          js.contains("const V = A.x;") && js.contains("module.exports = V"),
          "{js}"
        );
      }
    }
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
  // An annotation belongs to its own call, which is gone.
  let js = run(MediaType::TypeScript, "type T = /*#__PURE__*/ X; f(); /*! end */");
  assert_eq!("f(); /*! end */ \n", js);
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
  let js = transpile_with(
    "a.d.ts",
    MediaType::Dts,
    "export interface A {/** The name. */ name: string}",
    Default::default(),
    EmitOptions {
      inline_sources: false,
      remove_comments: false,
      source_map: SourceMapOption::None,
    },
  );
  assert_eq!("", js.trim());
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
  ] {
    let js = run(&format!("{unrelated} {class} export = C;"));
    assert!(js.contains("[\n    Symbol\n  ]") && !js.contains("Symbol1"), "{js}");
  }
  for scope in [
    "function g(Symbol) {$}",
    "const g = (Symbol) => {{ let globalThis; } $};",
    "{ class Symbol {} $ }",
  ] {
    let js = run(&scope.replace('$', class));
    assert!(js.contains("globalThis.Symbol"), "{js}");
  }
  for scope in [
    "const Symbol = 1, globalThis = 2; $",
    "function g(Symbol, globalThis) {$}",
    "function g() {if (a) {var Symbol, globalThis;} $}",
    "const g = (Symbol) => () => {let globalThis; $};",
    "switch (a) {case 1: let Symbol, globalThis; $}",
    "for (let Symbol, globalThis;;) {$}",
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
    ] {
      let js = run(&format!("{prefix} namespace A {{export {export}}}"));
      assert!(js.contains("Object.defineProperty(A, \"x\""), "{js}");
    }
    // An export without a value must not appear before it is assigned.
    for kind in ["let", "var"] {
      let js = run(&format!(
        "{prefix} namespace A {{'use strict'; export {kind} x: number; x = 42;}}"
      ));
      assert!(
        js.find("use strict") < js.find("of [\n    \"x\"\n  ]")
          && js.contains("if (slot && !slot.writable) Object.defineProperty(A, name")
          && js.find("!slot.writable") < js.find("A.x = 42;"),
        "{js}"
      );
    }
  }
  let js = run("class B {} class A extends B {static x = 0} namespace A {export const y = 1} export = A;");
  assert!(
    js.contains("static x = 0;") && js.contains("defineProperty(A, \"y\""),
    "{js}"
  );
  // Each repeated name uses one slot, in source order.
  let js = run("class A extends B {} namespace A {export var b = 1, a = 2; export var b, c, a;}");
  assert!(js.contains("of [\n    \"b\",\n    \"a\",\n    \"c\"\n  ]"), "{js}");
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
  assert_eq!(count, js.matches("Object.defineProperty(").count());
}
