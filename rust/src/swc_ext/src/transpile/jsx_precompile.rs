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

//! The precompile JSX runtime. HTML elements without spread attributes become
//! string templates, and everything that is not static becomes an argument:
//!
//! ```js
//! const $$_tpl_1 = ["<p class=\"a\">Hello ", "!</p>"];
//! const a = _jsxTemplate($$_tpl_1, [name]);
//! ```
//!
//! Components and elements that cannot be turned into strings become `_jsx()`
//! calls of the automatic runtime.

use std::collections::{HashMap, HashSet};

use swc_atoms::{Atom, Wtf8Atom, wtf8::Wtf8Buf};
use swc_common::errors::HANDLER;
use swc_common::{DUMMY_SP, Mark, Span, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_parser::jsx::decode_jsx_entity;
use swc_ecma_utils::number::ToJsString;
use swc_ecma_utils::{ExprFactory, is_maybe_branch_directive, prepend_stmt};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type};

const ATTR_FUNCTION: &str = "_jsxAttr";
const FRAGMENT: &str = "_Fragment";
const CREATE_ELEMENT_FUNCTION: &str = "_createElement";
const ESCAPE_FUNCTION: &str = "_jsxEscape";
const JSX_FUNCTION: &str = "_jsx";
const TEMPLATE_FUNCTION: &str = "_jsxTemplate";

/// HTML elements that cannot have children, so they have no closing tag.
const VOID_ELEMENTS: &[&str] = &[
  "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source", "track", "wbr",
];

/// HTML attributes whose presence means true.
const BOOLEAN_ATTRIBUTES: &[&str] = &[
  "allowfullscreen",
  "async",
  "autofocus",
  "autoplay",
  "checked",
  "controls",
  "default",
  "defer",
  "disabled",
  "formnovalidate",
  "inert",
  "ismap",
  "itemscope",
  "loop",
  "multiple",
  "muted",
  "nomodule",
  "novalidate",
  "open",
  "playsinline",
  "readonly",
  "required",
  "reversed",
  "selected",
];

/// JSX attribute names that are written in kebab case in HTML and SVG.
const KEBAB_CASE_ATTRIBUTES: &[&str] = &[
  "accentHeight",
  "acceptCharset",
  "alignmentBaseline",
  "arabicForm",
  "baselineShift",
  "capHeight",
  "clipPath",
  "clipRule",
  "colorInterpolation",
  "colorInterpolationFilters",
  "colorProfile",
  "colorRendering",
  "dominantBaseline",
  "enableBackground",
  "fillOpacity",
  "fillRule",
  "floodColor",
  "floodOpacity",
  "fontFamily",
  "fontSize",
  "fontSizeAdjust",
  "fontStretch",
  "fontStyle",
  "fontVariant",
  "fontWeight",
  "glyphName",
  "glyphOrientationHorizontal",
  "glyphOrientationVertical",
  "horizAdvX",
  "horizOriginX",
  "horizOriginY",
  "httpEquiv",
  "imageRendering",
  "letterSpacing",
  "lightingColor",
  "markerEnd",
  "markerMid",
  "markerStart",
  "overlinePosition",
  "overlineThickness",
  "paintOrder",
  "pointerEvents",
  "renderingIntent",
  "shapeRendering",
  "stopColor",
  "stopOpacity",
  "strikethroughPosition",
  "strikethroughThickness",
  "strokeDasharray",
  "strokeDashoffset",
  "strokeLinecap",
  "strokeLinejoin",
  "strokeMiterlimit",
  "strokeOpacity",
  "strokeWidth",
  "textAnchor",
  "textDecoration",
  "textRendering",
  "transformOrigin",
  "underlinePosition",
  "underlineThickness",
  "unicodeBidi",
  "unicodeRange",
  "unitsPerEm",
  "vAlphabetic",
  "vectorEffect",
  "vertAdvY",
  "vertOriginX",
  "vertOriginY",
  "vHanging",
  "vMathematical",
  "wordSpacing",
  "writingMode",
  "xHeight",
];

/// SVG attribute names that keep their camel case.
const CAMEL_CASE_ATTRIBUTES: &[&str] = &[
  "allowReorder",
  "attributeName",
  "attributeType",
  "autoReverse",
  "baseFrequency",
  "baseProfile",
  "calcMode",
  "clipPathUnits",
  "contentScriptType",
  "contentStyleType",
  "diffuseConstant",
  "edgeMode",
  "filterRes",
  "filterUnits",
  "glyphRef",
  "gradientTransform",
  "gradientUnits",
  "kernelMatrix",
  "kernelUnitLength",
  "keyPoints",
  "keySplines",
  "keyTimes",
  "lengthAdjust",
  "limitingConeAngle",
  "markerHeight",
  "markerUnits",
  "markerWidth",
  "maskContentUnits",
  "maskUnits",
  "numOctaves",
  "pathLength",
  "patternContentUnits",
  "patternTransform",
  "patternUnits",
  "pointsAtX",
  "pointsAtY",
  "pointsAtZ",
  "preserveAlpha",
  "preserveAspectRatio",
  "primitiveUnits",
  "referrerPolicy",
  "refX",
  "refY",
  "repeatCount",
  "repeatDur",
  "requiredExtensions",
  "requiredFeatures",
  "specularConstant",
  "specularExponent",
  "spreadMethod",
  "startOffset",
  "stdDeviation",
  "stitchTiles",
  "surfaceScale",
  "systemLanguage",
  "tableValues",
  "targetX",
  "targetY",
  "textLength",
  "viewBox",
  "xChannelSelector",
  "yChannelSelector",
  "zoomAndPan",
];

/// The HTML name of a JSX attribute. React names such as `className` map to
/// their HTML names, some SVG names keep their case or become kebab case, and
/// every other name is lower case.
fn html_attribute_name(name: &str, svg: bool) -> String {
  match name {
    "className" => "class".to_owned(),
    "htmlFor" => "for".to_owned(),
    "dangerouslySetInnerHTML" => name.to_owned(),
    _ if name.contains(':') => name.to_owned(),
    _ if !svg && name.starts_with("col") => name.to_ascii_lowercase(),
    "panose1" if svg => "panose-1".to_owned(),
    "xmlnsXlink" => "xmlns:xlink".to_owned(),
    "xlinkHref" | "xlink:href" => "xlink:href".to_owned(),
    "xlinkActuate" | "xlinkArcrole" | "xlinkRole" | "xlinkShow" | "xlinkTitle" | "xlinkType" => {
      format!("xlink:{}", name["xlink".len()..].to_lowercase())
    }
    "xmlBase" | "xmlLang" | "xmlSpace" => format!("xml:{}", name["xml".len()..].to_lowercase()),
    _ if !svg && !matches!(name, "acceptCharset" | "httpEquiv") && KEBAB_CASE_ATTRIBUTES.contains(&name) => {
      name.to_owned()
    }
    _ if KEBAB_CASE_ATTRIBUTES.contains(&name) => {
      let mut kebab = String::with_capacity(name.len() + 4);
      for c in name.chars() {
        if c.is_ascii_uppercase() {
          kebab.push('-');
          kebab.push(c.to_ascii_lowercase());
        } else {
          kebab.push(c);
        }
      }
      kebab
    }
    _ if CAMEL_CASE_ATTRIBUTES.contains(&name) => name.to_owned(),
    _ => name.to_lowercase(),
  }
}

/// The name of a prop of a runtime call, which is the JSX name, e.g.
/// `className` or `xlink:href`, as in the automatic runtime.
fn prop_name(attr: &JSXAttr) -> String {
  match &attr.name {
    JSXAttrName::Ident(ident) => ident.sym.to_string(),
    JSXAttrName::JSXNamespacedName(name) => format!("{}:{}", name.ns.sym, name.name.sym),
  }
}

/// The key of a prop. `__proto__` is computed, because as a plain key it
/// would set the prototype of the props instead.
fn prop_key(name: &str) -> PropName {
  if name == "__proto__" {
    PropName::Computed(ComputedPropName {
      span: DUMMY_SP,
      expr: Box::new(string_expr(name)),
    })
  } else if is_identifier(name) {
    PropName::Ident(IdentName::new(name.into(), DUMMY_SP))
  } else {
    PropName::Str(Str {
      span: DUMMY_SP,
      value: name.into(),
      raw: None,
    })
  }
}

fn escape_html(text: &str) -> String {
  let mut escaped = String::with_capacity(text.len());
  for c in text.chars() {
    match c {
      '&' => escaped.push_str("&amp;"),
      '<' => escaped.push_str("&lt;"),
      '>' => escaped.push_str("&gt;"),
      '\'' => escaped.push_str("&#39;"),
      '"' => escaped.push_str("&quot;"),
      c => escaped.push(c),
    }
  }
  escaped
}

/// ` name="value"`, escaped.
fn html_attribute(name: &str, value: &str) -> String {
  format!(" {}=\"{}\"", escape_html(name), escape_html(value))
}

/// Whether a tag name is an HTML element rather than a component. As in the
/// JSX transform, it is one if it starts with a lowercase ASCII letter, unless
/// it is `this`.
fn is_intrinsic_tag(name: &str) -> bool {
  name != "this" && name.starts_with(|c: char| c.is_ascii_lowercase())
}

/// An identifier of a JSX tag name as an expression, where `this` is `this`.
fn tag_ident_to_expr(ident: &Ident) -> Expr {
  if ident.sym == "this" {
    Expr::This(ThisExpr { span: ident.span })
  } else {
    Expr::Ident(ident.clone())
  }
}

fn is_identifier(text: &str) -> bool {
  let mut chars = text.chars();
  chars.next().is_some_and(Ident::is_valid_start) && chars.all(Ident::is_valid_continue)
}

/// Trim indentation at physical line boundaries, preserving spaces and tabs
/// written as entities. Read values from the decoded node (including plugin
/// edits), and use the raw spelling only to mark entity-derived units.
fn jsx_text_content(text: &JSXText) -> Wtf8Atom {
  if !text.raw.contains(['\n', '\r', '\u{2028}', '\u{2029}', '&']) {
    return text.value.clone();
  }
  let mut raw = text.raw.as_str();
  let mut output = Wtf8Buf::new();
  let mut line = Wtf8Buf::new();
  let mut end = 0;
  let mut first = true;
  for point in text.value.code_points() {
    let entity = raw.starts_with('&').then(|| decode_jsx_entity(raw)).flatten();
    let len = entity.map_or_else(|| raw.chars().next().map_or(0, char::len_utf8), |(_, n)| n);
    raw = &raw[len..];
    if let Some((lead, _)) = entity
      && (0xd800..=0xdbff).contains(&lead.to_u32())
      && point.to_u32() > 0xffff
      && let Some((_, n)) = decode_jsx_entity(raw)
    {
      raw = &raw[n..];
    }
    match point.to_char() {
      Some('\n' | '\r' | '\u{2028}' | '\u{2029}') => {
        line.truncate(end);
        if !line.is_empty() {
          if !output.is_empty() {
            output.push_char(' ');
          }
          output.push_wtf8(&line);
        }
        line.truncate(0);
        end = 0;
        first = false;
      }
      Some(' ' | '\t') if entity.is_none() => {
        if first || !line.is_empty() {
          line.push(point);
        }
      }
      _ => {
        line.push(point);
        end = line.len();
      }
    }
  }
  if !line.is_empty() {
    if !output.is_empty() {
      output.push_char(' ');
    }
    output.push_wtf8(&line);
  }
  Wtf8Atom::new(output)
}

/// A quoted attribute value as a JavaScript string. Its raw text is JSX, where
/// a backslash is not an escape and an entity is decoded, so it is dropped.
fn attr_str_expr(value: &Str) -> Expr {
  Expr::Lit(Lit::Str(Str {
    span: value.span,
    value: value.value.clone(),
    raw: None,
  }))
}

fn identifier(name: &str) -> Ident {
  Ident::new(name.into(), DUMMY_SP, SyntaxContext::default())
}

fn string_expr(value: impl Into<Wtf8Atom>) -> Expr {
  Expr::Lit(Lit::Str(Str {
    span: DUMMY_SP,
    value: value.into(),
    raw: None,
  }))
}

fn bool_expr(value: bool) -> Expr {
  Expr::Lit(Lit::Bool(Bool { span: DUMMY_SP, value }))
}

fn argument(expr: Expr) -> ExprOrSpread {
  ExprOrSpread {
    spread: None,
    expr: Box::new(expr),
  }
}

/// `function(args)`, with the span of the JSX that it comes from, if any.
fn call(function: Ident, args: Vec<Expr>, span: Span) -> Expr {
  Expr::Call(CallExpr {
    span,
    ctxt: SyntaxContext::default(),
    callee: Callee::Expr(Box::new(Expr::Ident(function))),
    args: args.into_iter().map(argument).collect(),
    type_args: None,
  })
}

/// The value of a JSX attribute as an expression. JSX in it, such as
/// `<Icon/>` in `icon=<Icon/>`, is converted afterwards with the rest of the
/// new expression.
fn attr_value_expr(value: &JSXAttrValue) -> Option<Expr> {
  match value {
    JSXAttrValue::Str(string) => Some(attr_str_expr(string)),
    JSXAttrValue::JSXExprContainer(JSXExprContainer {
      expr: JSXExpr::Expr(expr),
      ..
    }) => Some(*expr.clone()),
    JSXAttrValue::JSXExprContainer(_) => None,
    JSXAttrValue::JSXElement(element) => Some(Expr::JSXElement(element.clone())),
    JSXAttrValue::JSXFragment(fragment) => Some(Expr::JSXFragment(fragment.clone())),
  }
}

/// The text of a string or number literal as an HTML attribute value, or
/// `None` for other values.
fn literal_text(value: &Expr) -> Option<String> {
  match value {
    Expr::Lit(Lit::Str(string)) => string.value.as_str().map(str::to_owned),
    Expr::Lit(Lit::Num(number)) => Some(number.value.to_js_string()),
    Expr::Unary(UnaryExpr {
      op: UnaryOp::Minus,
      arg,
      ..
    }) => match &**arg {
      Expr::Lit(Lit::Num(number)) => Some((-number.value).to_js_string()),
      _ => None,
    },
    _ => None,
  }
}

/// `...values` of a spread child.
fn spread_argument(spread: &JSXSpreadChild) -> ExprOrSpread {
  ExprOrSpread {
    spread: Some(DUMMY_SP),
    expr: spread.expr.clone(),
  }
}

fn key_value(key: PropName, value: Expr) -> PropOrSpread {
  PropOrSpread::Prop(Box::new(Prop::KeyValue(KeyValueProp {
    key,
    value: Box::new(value),
  })))
}

/// `a.b.c` of a JSX tag name as an expression.
fn jsx_member_to_expr(member: &JSXMemberExpr) -> Expr {
  let object = match &member.obj {
    JSXObject::Ident(ident) => tag_ident_to_expr(ident),
    JSXObject::JSXMemberExpr(inner) => jsx_member_to_expr(inner),
  };
  Expr::Member(MemberExpr {
    span: DUMMY_SP,
    obj: Box::new(object),
    prop: MemberProp::Ident(member.prop.clone()),
  })
}

fn empty_child(child: &JSXElementChild) -> bool {
  match child {
    JSXElementChild::JSXText(text) => jsx_text_content(text).is_empty(),
    JSXElementChild::JSXExprContainer(container) => match &container.expr {
      JSXExpr::JSXEmptyExpr(_) => true,
      JSXExpr::Expr(expr) => {
        matches!(&**expr, Expr::Lit(Lit::Bool(_))) || matches!(&**expr, Expr::Lit(Lit::Str(s)) if s.value.is_empty())
      }
    },
    _ => false,
  }
}

/// The strings of a template and the expressions between them.
#[derive(Default)]
struct TemplateParts {
  strings: Vec<String>,
  values: Vec<Expr>,
}

impl TemplateParts {
  fn push_str(&mut self, text: &str) {
    if let Some(last) = self.strings.last_mut() {
      last.push_str(text);
    }
  }

  fn push_value(&mut self, value: Expr) {
    self.strings.push(String::new());
    self.values.push(value);
  }
}

#[derive(Default)]
struct SourceNames {
  locals: HashMap<&'static str, Ident>,
  reserved: HashSet<Atom>,
  referenced: HashSet<Id>,
  inspect_bindings: bool,
}

impl SourceNames {
  fn local(&self, name: &str) -> Ident {
    self.locals[name].clone()
  }

  fn reserve_helpers(&mut self) {
    for name in [
      ATTR_FUNCTION,
      CREATE_ELEMENT_FUNCTION,
      ESCAPE_FUNCTION,
      FRAGMENT,
      JSX_FUNCTION,
      TEMPLATE_FUNCTION,
    ] {
      let sym = reserve(&mut self.reserved, name);
      self
        .locals
        .insert(name, Ident::new(sym, DUMMY_SP, SyntaxContext::empty()));
    }
  }
}

impl Visit for SourceNames {
  fn visit_binding_ident(&mut self, binding: &BindingIdent) {
    self.reserved.insert(binding.id.sym.clone());
  }

  fn visit_call_expr(&mut self, call: &CallExpr) {
    if let Callee::Expr(callee) = &call.callee
      && matches!(callee.unwrap_parens(), Expr::Ident(id) if id.sym == "eval")
    {
      self.inspect_bindings = true;
    }
    call.visit_children_with(self);
  }

  fn visit_ident(&mut self, ident: &Ident) {
    self.reserved.insert(ident.sym.clone());
    self.referenced.insert(ident.to_id());
  }
}

fn reserve(names: &mut HashSet<Atom>, name: &str) -> Atom {
  let mut candidate = Atom::from(name);
  let mut suffix = 0;
  while !names.insert(candidate.clone()) {
    suffix += 1;
    candidate = format!("{name}{suffix}").into();
  }
  candidate
}

/// Only generated imports remain after variable-import conversion. Rename SWC's private helper IDs before the second conversion and hygiene.
pub(super) fn rename_runtime_imports(program: &mut Program, names: &mut HashSet<Atom>) {
  let Some(module) = program.as_mut_module() else { return };
  let mut entries = Vec::new();
  for item in &module.body {
    if let ModuleItem::ModuleDecl(ModuleDecl::Import(import)) = item
      && import.span.is_dummy()
    {
      for specifier in &import.specifiers {
        let id = specifier.local();
        if id.ctxt != SyntaxContext::empty() && names.contains(&id.sym) {
          entries.push((id.to_id(), (reserve(names, &id.sym), id.ctxt)));
        }
      }
    }
  }
  if !entries.is_empty() {
    let renames = entries.into_iter().collect();
    module.visit_mut_with(&mut swc_ecma_utils::IdentRenamer::new(&renames));
  }
}

pub(crate) struct JsxPrecompile {
  import_source: String,
  skip_elements: Vec<String>,
  dynamic_props: Vec<String>,
  /// The number of templates so far. Templates are numbered from 1.
  template_index: usize,
  /// The templates in the order they are completed, with their numbers.
  templates: Vec<(usize, Vec<String>)>,
  uses_jsx: bool,
  uses_fragment: bool,
  uses_template: bool,
  uses_attr: bool,
  uses_escape: bool,
  names: SourceNames,
  uses_create_element: bool,
  /// The context of global names, such as `require`, which a binding of the
  /// same name in the file must not capture.
  unresolved: SyntaxContext,
}

impl JsxPrecompile {
  pub fn new(
    import_source: Option<String>,
    skip_elements: Option<Vec<String>>,
    dynamic_props: Option<Vec<String>>,
    unresolved: Mark,
    variable_imports: bool,
  ) -> Self {
    JsxPrecompile {
      unresolved: SyntaxContext::empty().apply_mark(unresolved),
      import_source: import_source.unwrap_or_else(|| "react".to_owned()),
      skip_elements: skip_elements.unwrap_or_default(),
      dynamic_props: dynamic_props.unwrap_or_default(),
      template_index: 0,
      templates: vec![],
      uses_jsx: false,
      uses_fragment: false,
      uses_template: false,
      uses_attr: false,
      uses_escape: false,
      names: SourceNames {
        inspect_bindings: variable_imports,
        ..Default::default()
      },
      uses_create_element: false,
    }
  }

  fn next_template_index(&mut self) -> usize {
    loop {
      self.template_index += 1;
      if !self
        .names
        .reserved
        .contains(&Atom::from(format!("$$_tpl_{}", self.template_index)))
      {
        return self.template_index;
      }
    }
  }

  /// An element can become a string if it is an HTML element that is not
  /// skipped, without spread attributes, `dangerouslySetInnerHTML` or a
  /// `children` attribute, which the runtime renders as the content. A void
  /// element, such as `img`, has no closing tag, so it must not have children.
  fn is_template_element(&self, element: &JSXElement) -> bool {
    // A runtime child only sees SVG mode if the renderer also sees the
    // SVG root. Keep a template only when the entire subtree is safe.
    if matches!(&element.opening.name, JSXElementName::Ident(id) if id.sym == "svg") {
      self.can_write_svg(element, false)
    } else {
      self.can_write_tag(element, false)
    }
  }

  fn can_write_svg(&self, element: &JSXElement, svg: bool) -> bool {
    if !self.can_write_tag(element, svg)
      || matches!(&element.opening.name, JSXElementName::Ident(id) if id.sym == "foreignObject")
    {
      return false;
    }
    element.children.iter().all(|child| match child {
      JSXElementChild::JSXText(_) => true,
      JSXElementChild::JSXElement(child) => self.can_write_svg(child, true),
      JSXElementChild::JSXExprContainer(container) => match &container.expr {
        JSXExpr::JSXEmptyExpr(_) => true,
        JSXExpr::Expr(expr) => matches!(
          &**expr,
          Expr::Lit(Lit::Str(_) | Lit::Num(_) | Lit::Bool(_) | Lit::Null(_))
        ),
      },
      _ => false,
    })
  }

  fn can_write_tag(&self, element: &JSXElement, svg: bool) -> bool {
    let opening = &element.opening;
    let JSXElementName::Ident(ident) = &opening.name else {
      return false;
    };
    if !is_intrinsic_tag(&ident.sym) || self.skip_elements.iter().any(|name| *name == *ident.sym) {
      return false;
    }
    if VOID_ELEMENTS.contains(&&*ident.sym) && !element.children.iter().all(empty_child) {
      return false;
    }
    // The renderer propagates the selected value to option descendants and
    // writes textarea values as children.
    if matches!(
      ident.sym.as_str(),
      "select" | "option" | "optgroup" | "textarea" | "script" | "style"
    ) {
      return false;
    }
    let mut names = HashSet::new();
    for attr in &opening.attrs {
      let JSXAttrOrSpread::JSXAttr(attr) = attr else {
        return false;
      };
      let name = prop_name(attr);
      if matches!(
        name.as_str(),
        "dangerouslySetInnerHTML"
          | "children"
          | "defaultChecked"
          | "defaultSelected"
          | "defaultValue"
          | "__self"
          | "__source"
          | "key"
      ) || name.get(..2).is_some_and(|prefix| prefix.eq_ignore_ascii_case("on"))
      {
        return false;
      }
      let html = html_attribute_name(&name, svg);
      // The hook takes the JSX spelling. When serialization needs another name, let the renderer handle the entire element.
      if self.dynamic_props.contains(&name) && html != name {
        return false;
      }
      // A detached element may later be rendered under SVG. Let the
      // renderer choose the spelling of unfamiliar mixed-case attributes.
      // Preact lowercases tabIndex in HTML but preserves it in SVG.
      if html != name
        && html == name.to_lowercase()
        && (svg || (name != "tabIndex" && !name.starts_with("col")))
        && !self.dynamic_props.contains(&name)
      {
        return false;
      }
      // Object-valued props, including URL, class and style, depend on
      // renderer semantics. Keep the explicit jsxAttr hook for opted-in names.
      let enumerated =
        html.starts_with("aria-") || html.starts_with("data-") || matches!(html.as_str(), "draggable" | "spellcheck");
      if enumerated || (!self.dynamic_props.contains(&name) && name != "ref") {
        if BOOLEAN_ATTRIBUTES.contains(&html.as_str()) {
          // Preact serializes 0 and the empty string as present attributes.
          // Only bare and literal boolean props are unambiguous in HTML.
          if let Some(value) = &attr.value
            && !matches!(attr_value_expr(value), Some(Expr::Lit(Lit::Bool(_))))
          {
            return false;
          }
        } else if attr
          .value
          .as_ref()
          .is_none_or(|value| attr_value_expr(value).is_none_or(|expr| literal_text(&expr).is_none()))
        {
          return false;
        }
      }
      if !names.insert(html) {
        return false;
      }
    }
    true
  }

  fn attr_call(&mut self, name: String, value: Expr) -> Expr {
    self.uses_attr = true;
    // jsxAttr can omit a value (including a ref). Evaluate the hook once
    // and add the separator only to a nonempty result.
    let attr = call(
      self.names.local(ATTR_FUNCTION),
      vec![string_expr(name), value],
      DUMMY_SP,
    );
    let result = Ident::new_private("attr".into(), DUMMY_SP);
    let spaced = string_expr(" ").make_bin(BinaryOp::Add, result.clone());
    result
      .clone()
      .make_bin(BinaryOp::LogicalAnd, spaced)
      .into_lazy_arrow(vec![result.into()])
      .as_call(DUMMY_SP, vec![attr.as_arg()])
  }

  /// The template runtime treats plain slots as already escaped text. A
  /// child list delegates unknown values to normal rendering without eager
  /// coercion, global helpers or mutating the caller's arrays.
  fn template_child(&mut self, value: Expr) -> Expr {
    match value {
      Expr::Array(_) | Expr::Lit(Lit::Null(_) | Lit::Num(_) | Lit::BigInt(_)) => value,
      Expr::Lit(Lit::Str(_)) => {
        self.uses_escape = true;
        call(self.names.local(ESCAPE_FUNCTION), vec![value], DUMMY_SP)
      }
      _ => Expr::Array(ArrayLit {
        span: DUMMY_SP,
        elems: vec![Some(argument(value))],
      }),
    }
  }

  fn template_call(&mut self, index: usize, parts: TemplateParts, span: Span) -> Expr {
    self.templates.push((index, parts.strings));
    self.uses_template = true;
    let mut args = vec![Expr::Ident(identifier(&format!("$$_tpl_{index}")))];
    args.extend(parts.values);
    call(self.names.local(TEMPLATE_FUNCTION), args, span)
  }

  /// Converts an element to a template call, or to a `_jsx()` call.
  fn convert_element(&mut self, element: &JSXElement) -> Expr {
    if self.is_template_element(element) {
      let index = self.next_template_index();
      let mut parts = TemplateParts::default();
      self.write_element(element, &mut parts, false);
      self.template_call(index, parts, element.span)
    } else {
      self.runtime_element(element)
    }
  }

  /// Components can inspect any nested prop or child before rendering it.
  fn runtime_element(&mut self, element: &JSXElement) -> Expr {
    let mut result = self.jsx_call(element);
    result.visit_mut_children_with(&mut RuntimeValues(self));
    result
  }

  /// `_jsx(type, props, key)` for an element that cannot become a string, as
  /// in the automatic runtime. The props have their JSX names, and the
  /// children keep their values and types.
  ///
  /// A key after a spread overrides the key in the spread, which the key
  /// argument cannot, so then the key stays in the props, and the element is
  /// created with `_createElement(type, props)`, as in the automatic runtime.
  fn jsx_call(&mut self, element: &JSXElement) -> Expr {
    let element_type = match &element.opening.name {
      JSXElementName::Ident(ident) if !is_intrinsic_tag(&ident.sym) => tag_ident_to_expr(ident),
      JSXElementName::Ident(ident) => string_expr(ident.sym.clone()),
      // A member expression may hold anything, so it counts as a component.
      JSXElementName::JSXMemberExpr(member) => jsx_member_to_expr(member),
      JSXElementName::JSXNamespacedName(name) => string_expr(format!("{}:{}", name.ns.sym, name.name.sym)),
    };
    let attrs = &element.opening.attrs;
    let is_key = |attr: &JSXAttrOrSpread| matches!(attr, JSXAttrOrSpread::JSXAttr(attr) if prop_name(attr) == "key");
    let key_after_spread = attrs
      .iter()
      .skip_while(|attr| matches!(attr, JSXAttrOrSpread::JSXAttr(_)))
      .any(is_key);
    // The key is the last argument, so it is evaluated after the props. If
    // there are several, each one is evaluated and the last one is the key.
    let mut keys = vec![];
    let mut props = vec![];
    for attr in attrs {
      let attr = match attr {
        JSXAttrOrSpread::SpreadElement(spread) => {
          props.push(PropOrSpread::Spread(spread.clone()));
          continue;
        }
        JSXAttrOrSpread::JSXAttr(attr) => attr,
      };
      let name = prop_name(attr);
      let value = match &attr.value {
        None if name == "key" => {
          HANDLER.with(|handler| {
            handler
              .struct_span_err(attr.span, "The value of property 'key' should not be empty")
              .emit()
          });
          continue;
        }
        None => bool_expr(true),
        Some(value) => match attr_value_expr(value) {
          Some(value) => value,
          None => continue,
        },
      };
      if name == "key" && !key_after_spread {
        keys.push(Box::new(value));
      } else {
        props.push(key_value(prop_key(&name), value));
      }
    }
    if let Some(children) = self.children_value(&element.children) {
      props.push(key_value(prop_key("children"), children));
    }
    // An empty object, as in the automatic runtime, which reads the props.
    let mut args = vec![element_type, Expr::Object(ObjectLit { span: DUMMY_SP, props })];
    if key_after_spread {
      self.uses_create_element = true;
      return call(self.names.local(CREATE_ELEMENT_FUNCTION), args, element.span);
    }
    match keys.len() {
      0 => {}
      1 => args.extend(keys.pop().map(|key| *key)),
      _ => args.push(Expr::Seq(SeqExpr {
        span: DUMMY_SP,
        exprs: keys,
      })),
    }
    self.uses_jsx = true;
    call(self.names.local(JSX_FUNCTION), args, element.span)
  }

  /// The `children` prop of a runtime call: one value, an array, or `None`.
  fn children_value(&mut self, children: &[JSXElementChild]) -> Option<Expr> {
    let mut values = vec![];
    self.push_child_values(children, &mut values);
    if let [ExprOrSpread { spread: None, .. }] = values.as_slice() {
      return values.pop().map(|value| *value.expr);
    }
    (!values.is_empty()).then(|| {
      Expr::Array(ArrayLit {
        span: DUMMY_SP,
        elems: values.into_iter().map(Some).collect(),
      })
    })
  }

  /// Adds the values of children, as in the automatic runtime. Text follows
  /// the JSX rules for white space, an expression keeps its value and type,
  /// an element is converted, a spread child stays a spread, and a fragment
  /// remains a single vnode, even when empty.
  fn push_child_values(&mut self, children: &[JSXElementChild], values: &mut Vec<ExprOrSpread>) {
    for child in children {
      match child {
        JSXElementChild::JSXText(text) => {
          let content = jsx_text_content(text);
          if !content.is_empty() {
            values.push(argument(string_expr(content)));
          }
        }
        JSXElementChild::JSXExprContainer(JSXExprContainer {
          expr: JSXExpr::Expr(expr),
          ..
        }) => match expr.unwrap_parens() {
          Expr::JSXFragment(fragment) => values.push(argument(self.fragment_child(fragment))),
          _ => values.push(argument(*expr.clone())),
        },
        JSXElementChild::JSXExprContainer(_) => {}
        JSXElementChild::JSXElement(element) => values.push(argument(self.jsx_call(element))),
        JSXElementChild::JSXFragment(fragment) => values.push(argument(self.fragment_child(fragment))),
        JSXElementChild::JSXSpreadChild(spread) => values.push(spread_argument(spread)),
      }
    }
  }

  fn fragment_child(&mut self, fragment: &JSXFragment) -> Expr {
    let props = self
      .children_value(&fragment.children)
      .map(|children| key_value(prop_key("children"), children))
      .into_iter()
      .collect();
    self.uses_fragment = true;
    self.uses_jsx = true;
    call(
      self.names.local(JSX_FUNCTION),
      vec![
        Expr::Ident(self.names.local(FRAGMENT)),
        Expr::Object(ObjectLit { span: DUMMY_SP, props }),
      ],
      fragment.span,
    )
  }

  fn write_attribute(&mut self, attr: &JSXAttr, parts: &mut TemplateParts, svg: bool) {
    let jsx_name = prop_name(attr);
    if self.dynamic_props.contains(&jsx_name) {
      let value = match &attr.value {
        None
        | Some(JSXAttrValue::JSXExprContainer(JSXExprContainer {
          expr: JSXExpr::JSXEmptyExpr(_),
          ..
        })) => bool_expr(true),
        Some(JSXAttrValue::Str(string)) => attr_str_expr(string),
        Some(JSXAttrValue::JSXExprContainer(JSXExprContainer {
          expr: JSXExpr::Expr(expr),
          ..
        })) => *expr.clone(),
        Some(JSXAttrValue::JSXElement(element)) => Expr::JSXElement(element.clone()),
        Some(JSXAttrValue::JSXFragment(fragment)) => Expr::JSXFragment(fragment.clone()),
      };
      let value = self.attr_call(jsx_name, value);
      parts.push_value(value);
      return;
    }
    let name = html_attribute_name(&jsx_name, svg);
    let value = match &attr.value {
      None => bool_expr(true),
      Some(JSXAttrValue::Str(string)) => attr_str_expr(string),
      Some(JSXAttrValue::JSXExprContainer(JSXExprContainer {
        expr: JSXExpr::Expr(expr),
        ..
      })) => *expr.clone(),
      // Elements and fragments are not HTML, so the runtime renders them.
      Some(JSXAttrValue::JSXElement(element)) => Expr::JSXElement(element.clone()),
      Some(JSXAttrValue::JSXFragment(fragment)) => Expr::JSXFragment(fragment.clone()),
      Some(JSXAttrValue::JSXExprContainer(_)) => return,
    };
    if name == "ref" {
      let value = self.attr_call(name, value);
      parts.push_value(value);
      return;
    }
    if BOOLEAN_ATTRIBUTES.contains(&name.as_str()) {
      if matches!(value, Expr::Lit(Lit::Bool(Bool { value: true, .. }))) {
        parts.push_str(&format!(" {}", escape_html(&name)));
      }
      return;
    }
    if let Some(text) = literal_text(&value) {
      parts.push_str(&html_attribute(&name, &text));
      return;
    }
    let value = self.attr_call(name, value);
    parts.push_value(value);
  }

  /// Stream adjacent text into the current slot. Borrow element subtrees
  /// all the way down and copy only expressions that become runtime values.
  fn write_children(&mut self, children: &[JSXElementChild], parts: &mut TemplateParts, svg: bool) {
    for child in children {
      match child {
        JSXElementChild::JSXText(text) => {
          let content = jsx_text_content(text);
          if let Some(value) = content.as_str() {
            parts.push_str(&escape_html(value));
          } else {
            parts.push_value(self.template_child(string_expr(content)));
          }
        }
        JSXElementChild::JSXExprContainer(JSXExprContainer {
          expr: JSXExpr::Expr(expr),
          ..
        }) => match &**expr {
          Expr::Lit(Lit::Bool(_)) => {}
          Expr::Lit(Lit::Num(number)) => parts.push_str(&number.value.to_js_string()),
          Expr::Lit(Lit::Str(string)) => {
            if let Some(value) = string.value.as_str() {
              parts.push_str(&escape_html(value));
            } else {
              parts.push_value(self.template_child(*expr.clone()));
            }
          }
          value => parts.push_value(self.template_child(value.clone())),
        },
        JSXElementChild::JSXElement(element) => self.write_element(element, parts, svg),
        JSXElementChild::JSXFragment(fragment) => self.write_children(&fragment.children, parts, svg),
        JSXElementChild::JSXSpreadChild(spread) => {
          parts.push_value(Expr::Array(ArrayLit {
            span: DUMMY_SP,
            elems: vec![Some(spread_argument(spread))],
          }));
        }
        JSXElementChild::JSXExprContainer(_) => {}
      }
    }
  }

  /// Writes an element into a template. An element that cannot become a
  /// string is written as a `_jsx()` call value.
  fn write_element(&mut self, element: &JSXElement, parts: &mut TemplateParts, svg: bool) {
    // The SVG root already checked all descendants in their rendering context.
    if !svg && !self.is_template_element(element) {
      let value = self.runtime_element(element);
      parts.push_value(value);
      return;
    }
    if parts.strings.is_empty() {
      parts.strings.push(String::new());
    }
    let JSXElementName::Ident(ident) = &element.opening.name else {
      return;
    };
    let tag = ident.sym.as_str();
    parts.push_str(&format!("<{}", escape_html(tag)));
    for attr in &element.opening.attrs {
      if let JSXAttrOrSpread::JSXAttr(attr) = attr {
        self.write_attribute(attr, parts, svg);
      }
    }
    parts.push_str(">");
    if VOID_ELEMENTS.contains(&tag) {
      return;
    }
    self.write_children(&element.children, parts, svg || tag == "svg");
    parts.push_str(&format!("</{tag}>"));
  }

  /// Converts a fragment that is not a child of an element.
  fn convert_fragment(&mut self, fragment: &JSXFragment) -> Expr {
    // A fragment without anything to render, e.g. only comments, renders
    // nothing, also when it is nested.
    let empty = || Expr::Lit(Lit::Null(Null { span: fragment.span }));
    match fragment.children.as_slice() {
      [JSXElementChild::JSXElement(element)] => self.convert_element(element),
      [JSXElementChild::JSXFragment(inner)] => self.convert_fragment(inner),
      children if children.iter().all(empty_child) => empty(),
      // Text is always a template, so that it is not escaped twice.
      children => {
        let index = self.next_template_index();
        let mut parts = TemplateParts {
          strings: vec![String::new()],
          values: vec![],
        };
        self.write_children(children, &mut parts, false);
        self.template_call(index, parts, fragment.span)
      }
    }
  }

  /// The modules that the converted JSX uses, each with the local and imported
  /// names of its functions: `<import source>/jsx-runtime`, and
  /// `<import source>` for `createElement`, as in the automatic runtime.
  fn used_modules(&self) -> Vec<(String, Vec<(&'static str, &'static str)>)> {
    let runtime: Vec<_> = [
      (self.uses_jsx, JSX_FUNCTION, "jsx"),
      (self.uses_fragment, FRAGMENT, "Fragment"),
      (self.uses_template, TEMPLATE_FUNCTION, "jsxTemplate"),
      (self.uses_attr, ATTR_FUNCTION, "jsxAttr"),
      (self.uses_escape, ESCAPE_FUNCTION, "jsxEscape"),
    ]
    .into_iter()
    .filter(|(used, _, _)| *used)
    .map(|(_, local, imported)| (local, imported))
    .collect();
    let mut modules = vec![];
    if !runtime.is_empty() {
      modules.push((format!("{}/jsx-runtime", self.import_source), runtime));
    }
    if self.uses_create_element {
      modules.push((
        self.import_source.clone(),
        vec![(CREATE_ELEMENT_FUNCTION, "createElement")],
      ));
    }
    modules
  }

  /// `import { jsx as _jsx, ... } from "<import source>/jsx-runtime"`, and
  /// the import of `createElement`.
  fn runtime_imports(&self) -> Vec<ModuleItem> {
    self
      .used_modules()
      .into_iter()
      .map(|(source, functions)| {
        let specifiers = functions
          .into_iter()
          .map(|(local, imported)| {
            ImportSpecifier::Named(ImportNamedSpecifier {
              span: DUMMY_SP,
              local: self.names.local(local),
              imported: Some(ModuleExportName::Ident(identifier(imported))),
              is_type_only: false,
            })
          })
          .collect();
        ModuleItem::ModuleDecl(ModuleDecl::Import(ImportDecl {
          span: DUMMY_SP,
          specifiers,
          src: Box::new(source_str(source)),
          type_only: false,
          with: None,
          phase: ImportPhase::default(),
        }))
      })
      .collect()
  }

  /// `const { jsx: _jsx, ... } = require("<import source>/jsx-runtime")` for a
  /// script, as the automatic runtime does, and the same for `createElement`.
  fn runtime_requires(&self) -> Vec<Stmt> {
    self
      .used_modules()
      .into_iter()
      .map(|(source, functions)| {
        let properties = functions
          .into_iter()
          .map(|(local, imported)| {
            ObjectPatProp::KeyValue(KeyValuePatProp {
              key: PropName::Ident(IdentName::new(imported.into(), DUMMY_SP)),
              value: Box::new(Pat::Ident(BindingIdent {
                id: self.names.local(local),
                type_ann: None,
              })),
            })
          })
          .collect();
        // As in the automatic runtime, a binding of `require` in the file is
        // renamed, so that it does not capture the global one.
        let require = Expr::Call(CallExpr {
          span: DUMMY_SP,
          ctxt: SyntaxContext::default(),
          callee: Callee::Expr(Box::new(Expr::Ident(Ident::new(
            "require".into(),
            DUMMY_SP,
            self.unresolved,
          )))),
          args: vec![argument(Expr::Lit(Lit::Str(source_str(source))))],
          type_args: None,
        });
        const_declaration(
          Pat::Object(ObjectPat {
            span: DUMMY_SP,
            props: properties,
            optional: false,
            type_ann: None,
          }),
          require,
        )
      })
      .collect()
  }

  /// The declarations of the templates, in the order they were completed.
  fn template_declarations(&self) -> Vec<Stmt> {
    self
      .templates
      .iter()
      .map(|(index, strings)| template_declaration(*index, strings))
      .collect()
  }
}

fn source_str(source: String) -> Str {
  Str {
    span: DUMMY_SP,
    value: source.into(),
    raw: None,
  }
}

/// `const name = init;`
fn const_declaration(name: Pat, init: Expr) -> Stmt {
  Stmt::Decl(Decl::Var(Box::new(VarDecl {
    span: DUMMY_SP,
    ctxt: SyntaxContext::default(),
    kind: VarDeclKind::Const,
    declare: false,
    decls: vec![VarDeclarator {
      span: DUMMY_SP,
      name,
      init: Some(Box::new(init)),
      definite: false,
    }],
  })))
}

fn template_declaration(index: usize, strings: &[String]) -> Stmt {
  let elements = strings
    .iter()
    .map(|string| Some(argument(string_expr(string.as_str()))))
    .collect();
  const_declaration(
    Pat::Ident(BindingIdent {
      id: identifier(&format!("$$_tpl_{index}")),
      type_ann: None,
    }),
    Expr::Array(ArrayLit {
      span: DUMMY_SP,
      elems: elements,
    }),
  )
}

/// Whether a module item runs code. Imports, re-exports and exports of names
/// do not, because they are linked before the module runs.
fn runs_code(item: &ModuleItem) -> bool {
  match item {
    ModuleItem::ModuleDecl(
      ModuleDecl::Import(_) | ModuleDecl::ExportNamed(_) | ModuleDecl::ExportAll(_) | ModuleDecl::TsNamespaceExport(_),
    ) => false,
    ModuleItem::ModuleDecl(_) => true,
    ModuleItem::Stmt(statement) => !matches!(statement, Stmt::Empty(_)),
  }
}

/// Keep the vnode boundary through branches, arrays and JSX-valued props.
struct RuntimeValues<'a>(&'a mut JsxPrecompile);

impl VisitMut for RuntimeValues<'_> {
  noop_visit_mut_type!();

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    match expr {
      Expr::JSXElement(element) => *expr = self.0.jsx_call(element),
      Expr::JSXFragment(fragment) => *expr = self.0.fragment_child(fragment),
      _ => {}
    }
    expr.visit_mut_children_with(self);
  }
}

impl VisitMut for JsxPrecompile {
  noop_visit_mut_type!();

  /// Converts the JSX, then declares the templates after the directives and
  /// before the first item that runs code, and imports the runtime after the
  /// directives.
  fn visit_mut_module(&mut self, module: &mut Module) {
    module.visit_with(&mut self.names);
    self.names.reserve_helpers();
    module.visit_mut_children_with(self);
    let directives = module
      .body
      .iter()
      .take_while(|item| item.as_stmt().is_some_and(is_maybe_branch_directive))
      .count();
    let position = module.body[directives..]
      .iter()
      .position(runs_code)
      .map_or(module.body.len(), |index| directives + index);
    let declarations = self.template_declarations().into_iter().map(ModuleItem::Stmt);
    module.body.splice(position..position, declarations);
    for import in self.runtime_imports().into_iter().rev() {
      prepend_stmt(&mut module.body, import);
    }
  }

  /// Converts the JSX, then requires the runtime and declares the templates
  /// after the directives.
  fn visit_mut_script(&mut self, script: &mut Script) {
    script.visit_with(&mut self.names);
    self.names.reserve_helpers();
    script.visit_mut_children_with(self);
    let directives = script
      .body
      .iter()
      .take_while(|statement| is_maybe_branch_directive(statement))
      .count();
    let statements: Vec<Stmt> = self
      .runtime_requires()
      .into_iter()
      .chain(self.template_declarations())
      .collect();
    script.body.splice(directives..directives, statements);
  }

  // A direct render root can use a template. A value passed through a
  // function, object or referenced binding can be inspected before render.
  fn visit_mut_export_default_expr(&mut self, export: &mut ExportDefaultExpr) {
    self.render_root(&mut export.expr);
  }

  fn visit_mut_expr_stmt(&mut self, stmt: &mut ExprStmt) {
    self.render_root(&mut stmt.expr);
  }

  fn visit_mut_export_decl(&mut self, export: &mut ExportDecl) {
    // Consumers of a named binding may inspect the exported vnode.
    if let Decl::Var(var) = &mut export.decl {
      var.visit_mut_with(&mut RuntimeValues(self));
    } else {
      export.visit_mut_children_with(self);
    }
  }

  fn visit_mut_var_declarator(&mut self, decl: &mut VarDeclarator) {
    if let Some(id) = decl.name.as_ident()
      && !self.names.inspect_bindings
      && !self.names.referenced.contains(&id.id.to_id())
      && let Some(init) = &mut decl.init
    {
      self.render_root(init);
    } else {
      decl.visit_mut_children_with(self);
    }
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    match expr {
      Expr::JSXElement(_) | Expr::JSXFragment(_) => expr.visit_mut_with(&mut RuntimeValues(self)),
      _ => expr.visit_mut_children_with(self),
    }
  }
}

impl JsxPrecompile {
  fn render_root(&mut self, expr: &mut Expr) {
    match expr {
      Expr::JSXElement(element) => *expr = self.convert_element(element),
      Expr::JSXFragment(fragment) => *expr = self.convert_fragment(fragment),
      Expr::Paren(paren) => return self.render_root(&mut paren.expr),
      _ => return expr.visit_mut_with(self),
    }
    expr.visit_mut_children_with(&mut RuntimeValues(self));
  }
}
