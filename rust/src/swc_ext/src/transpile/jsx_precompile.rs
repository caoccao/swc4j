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
//! const a = _jsxTemplate($$_tpl_1, _jsxEscape(name));
//! ```
//!
//! Components and elements that cannot be turned into strings become `_jsx()`
//! calls of the automatic runtime.

use swc_atoms::{Atom, Wtf8Atom};
use swc_common::{DUMMY_SP, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::prepend_stmt;
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

const ATTR_FUNCTION: &str = "_jsxAttr";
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
  "contentScriptType",
  "contentStyleType",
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
  "baseFrequency",
  "baseProfile",
  "calcMode",
  "clipPathUnits",
  "diffuseConstant",
  "edgeMode",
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
fn html_attribute_name(name: &str) -> String {
  match name {
    "className" => "class".to_owned(),
    "htmlFor" => "for".to_owned(),
    "dangerouslySetInnerHTML" => name.to_owned(),
    "panose1" => "panose-1".to_owned(),
    // `xlink:href` is deprecated in SVG in favor of `href`.
    "xlinkHref" | "xlink:href" => "href".to_owned(),
    "xlinkActuate" | "xlinkArcrole" | "xlinkRole" | "xlinkShow" | "xlinkTitle" | "xlinkType" => {
      format!("xlink:{}", name["xlink".len()..].to_lowercase())
    }
    "xmlBase" | "xmlLang" | "xmlSpace" => format!("xml:{}", name["xml".len()..].to_lowercase()),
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

/// The name of an attribute. Namespaced names, such as `xlink:href`, are
/// always converted to their HTML name.
fn attribute_name(attr: &JSXAttr, to_html: bool) -> String {
  match &attr.name {
    JSXAttrName::Ident(ident) if to_html => html_attribute_name(&ident.sym),
    JSXAttrName::Ident(ident) => ident.sym.to_string(),
    JSXAttrName::JSXNamespacedName(name) => html_attribute_name(&format!("{}:{}", name.ns.sym, name.name.sym)),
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

fn is_component_name(name: &str) -> bool {
  name.starts_with(|c: char| c.is_ascii_uppercase())
}

fn is_identifier(text: &str) -> bool {
  let mut chars = text.chars();
  chars.next().is_some_and(Ident::is_valid_start) && chars.all(Ident::is_valid_continue)
}

/// The text of a JSX text node. Lines are trimmed and joined with a space, and
/// empty lines are dropped. The end of the last line is trimmed only if
/// `trim_last_line` is set.
fn jsx_text_content(text: &JSXText, escape: bool, trim_last_line: bool) -> String {
  let value = text.value.to_string_lossy();
  let mut content = String::new();
  let mut lines = value.lines().enumerate().peekable();
  while let Some((index, line)) = lines.next() {
    let mut line = if index == 0 { line } else { line.trim_start() };
    if trim_last_line || lines.peek().is_some() {
      line = line.trim_end();
    }
    if line.is_empty() {
      continue;
    }
    if index > 0 && !content.is_empty() {
      content.push(' ');
    }
    content.push_str(line);
  }
  if escape { escape_html(&content) } else { content }
}

/// A string attribute value with its lines trimmed at the start and joined with
/// a space.
fn joined_string_value(value: &Str) -> Lit {
  let value_text = value.value.to_string_lossy();
  let joined = value_text.lines().map(str::trim_start).collect::<Vec<_>>().join(" ");
  Lit::Str(Str {
    span: value.span,
    value: joined.into(),
    raw: None,
  })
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

fn null_expr() -> Expr {
  Expr::Lit(Lit::Null(Null { span: DUMMY_SP }))
}

fn argument(expr: Expr) -> ExprOrSpread {
  ExprOrSpread {
    spread: None,
    expr: Box::new(expr),
  }
}

fn call(function: &str, args: Vec<Expr>) -> Expr {
  Expr::Call(CallExpr {
    span: DUMMY_SP,
    ctxt: SyntaxContext::default(),
    callee: Callee::Expr(Box::new(Expr::Ident(identifier(function)))),
    args: args.into_iter().map(argument).collect(),
    type_args: None,
  })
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
    JSXObject::Ident(ident) => Expr::Ident(ident.clone()),
    JSXObject::JSXMemberExpr(inner) => jsx_member_to_expr(inner),
  };
  Expr::Member(MemberExpr {
    span: DUMMY_SP,
    obj: Box::new(object),
    prop: MemberProp::Ident(member.prop.clone()),
  })
}

fn jsx_text(text: String) -> JSXElementChild {
  let atom = Atom::new(text);
  JSXElementChild::JSXText(JSXText {
    span: DUMMY_SP,
    value: atom.clone().into(),
    raw: atom,
  })
}

/// The children of an element after merging text, with the number of text
/// parts and of children that can become strings.
struct MergedChildren {
  children: Vec<JSXElementChild>,
  text_count: usize,
  template_count: usize,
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

pub(crate) struct JsxPrecompile {
  import_source: String,
  skip_elements: Vec<String>,
  dynamic_props: Vec<String>,
  /// The number of templates so far. Templates are numbered from 1.
  template_index: usize,
  /// The templates in the order they are completed, with their numbers.
  templates: Vec<(usize, Vec<String>)>,
  uses_jsx: bool,
  uses_template: bool,
  uses_attr: bool,
  uses_escape: bool,
}

impl JsxPrecompile {
  pub fn new(
    import_source: Option<String>,
    skip_elements: Option<Vec<String>>,
    dynamic_props: Option<Vec<String>>,
  ) -> Self {
    JsxPrecompile {
      import_source: import_source.unwrap_or_else(|| "react".to_owned()),
      skip_elements: skip_elements.unwrap_or_default(),
      dynamic_props: dynamic_props.unwrap_or_default(),
      template_index: 0,
      templates: vec![],
      uses_jsx: false,
      uses_template: false,
      uses_attr: false,
      uses_escape: false,
    }
  }

  fn next_template_index(&mut self) -> usize {
    self.template_index += 1;
    self.template_index
  }

  /// An element can become a string if it is an HTML element that is not
  /// skipped, without spread attributes or `dangerouslySetInnerHTML`.
  fn is_template_element(&self, opening: &JSXOpeningElement) -> bool {
    let JSXElementName::Ident(ident) = &opening.name else {
      return false;
    };
    if is_component_name(&ident.sym) || self.skip_elements.iter().any(|name| *name == *ident.sym) {
      return false;
    }
    opening.attrs.iter().all(|attr| match attr {
      JSXAttrOrSpread::SpreadElement(_) => false,
      JSXAttrOrSpread::JSXAttr(attr) => attribute_name(attr, false) != "dangerouslySetInnerHTML",
    })
  }

  fn attr_call(&mut self, name: String, value: Expr) -> Expr {
    self.uses_attr = true;
    call(ATTR_FUNCTION, vec![string_expr(name), value])
  }

  /// Wraps a value in `_jsxEscape()`, unless it is a literal that needs no
  /// escaping.
  fn escaped(&mut self, value: Expr) -> Expr {
    let needs_escape = match &value {
      Expr::Lit(Lit::Str(string)) => {
        let text = string.value.to_string_lossy();
        escape_html(&text) != text
      }
      Expr::Lit(_) => false,
      _ => true,
    };
    if needs_escape {
      self.uses_escape = true;
      call(ESCAPE_FUNCTION, vec![value])
    } else {
      value
    }
  }

  fn template_call(&mut self, index: usize, parts: TemplateParts) -> Expr {
    self.templates.push((index, parts.strings));
    self.uses_template = true;
    let mut args = vec![Expr::Ident(identifier(&format!("$$_tpl_{index}")))];
    args.extend(parts.values);
    call(TEMPLATE_FUNCTION, args)
  }

  /// Merges adjacent text, and literal strings and numbers, into one text
  /// child. Booleans and empty expressions are dropped.
  fn merge_children(&self, children: &[JSXElementChild], escape: bool, trim_last_text: bool) -> MergedChildren {
    let mut merged = MergedChildren {
      children: vec![],
      text_count: 0,
      template_count: 0,
    };
    let mut text = String::new();
    let flush = |text: &mut String, merged: &mut MergedChildren| {
      if !text.is_empty() {
        merged.children.push(jsx_text(std::mem::take(text)));
      }
    };
    for (index, child) in children.iter().enumerate() {
      match child {
        JSXElementChild::JSXText(jsx) => {
          let is_last = index + 1 == children.len();
          let content = jsx_text_content(jsx, escape, trim_last_text && is_last);
          if !content.is_empty() {
            merged.text_count += 1;
            text.push_str(&content);
          }
        }
        JSXElementChild::JSXExprContainer(container) => match &container.expr {
          JSXExpr::JSXEmptyExpr(_) => {}
          JSXExpr::Expr(expr) => match &**expr {
            Expr::Lit(Lit::Bool(_)) => {}
            Expr::Lit(Lit::Num(number)) => text.push_str(&number.to_string()),
            Expr::Lit(Lit::Str(string)) => text.push_str(&escape_html(&string.value.to_string_lossy())),
            _ => {
              flush(&mut text, &mut merged);
              merged.children.push(child.clone());
            }
          },
        },
        JSXElementChild::JSXElement(element) => {
          flush(&mut text, &mut merged);
          if self.is_template_element(&element.opening) {
            merged.template_count += 1;
          }
          merged.children.push(child.clone());
        }
        JSXElementChild::JSXFragment(_) => {
          flush(&mut text, &mut merged);
          merged.children.push(child.clone());
        }
        JSXElementChild::JSXSpreadChild(_) => {}
      }
    }
    flush(&mut text, &mut merged);
    merged
  }

  /// Converts an element to a template call, or to a `_jsx()` call.
  fn convert_element(&mut self, element: &JSXElement) -> Expr {
    if self.is_template_element(&element.opening) {
      let index = self.next_template_index();
      let mut parts = TemplateParts::default();
      self.write_element(element, &mut parts);
      self.template_call(index, parts)
    } else {
      self.jsx_call(element)
    }
  }

  /// `_jsx(type, props, key)` for an element that cannot become a string.
  fn jsx_call(&mut self, element: &JSXElement) -> Expr {
    let (element_type, is_component) = match &element.opening.name {
      JSXElementName::Ident(ident) if is_component_name(&ident.sym) => (Expr::Ident(ident.clone()), true),
      JSXElementName::Ident(ident) => (string_expr(ident.sym.clone()), false),
      // A member expression may hold anything, so it counts as a component.
      JSXElementName::JSXMemberExpr(member) => (jsx_member_to_expr(member), true),
      JSXElementName::JSXNamespacedName(name) => (string_expr(format!("{}:{}", name.ns.sym, name.name.sym)), false),
    };
    let mut args = vec![element_type];
    let mut key = None;
    if element.opening.attrs.is_empty() && element.children.is_empty() {
      args.push(null_expr());
    } else {
      let mut props = vec![];
      for attr in &element.opening.attrs {
        let attr = match attr {
          JSXAttrOrSpread::SpreadElement(spread) => {
            props.push(PropOrSpread::Spread(spread.clone()));
            continue;
          }
          JSXAttrOrSpread::JSXAttr(attr) => attr,
        };
        let name = attribute_name(attr, !is_component);
        let prop_name = if is_identifier(&name) {
          PropName::Ident(IdentName::new(name.as_str().into(), DUMMY_SP))
        } else {
          PropName::Str(Str {
            span: DUMMY_SP,
            value: name.as_str().into(),
            raw: None,
          })
        };
        let Some(value) = &attr.value else {
          props.push(key_value(prop_name, bool_expr(true)));
          continue;
        };
        if name == "key" {
          key = match value {
            JSXAttrValue::Str(string) => Some(Expr::Lit(joined_string_value(string))),
            JSXAttrValue::JSXExprContainer(JSXExprContainer {
              expr: JSXExpr::Expr(expr),
              ..
            }) => Some(*expr.clone()),
            _ => None,
          };
          continue;
        }
        match value {
          JSXAttrValue::Str(string) => props.push(key_value(prop_name, Expr::Lit(joined_string_value(string)))),
          JSXAttrValue::JSXExprContainer(JSXExprContainer {
            expr: JSXExpr::Expr(expr),
            ..
          }) => props.push(key_value(prop_name, *expr.clone())),
          _ => {}
        }
      }
      if let Some(children) = self.children_value(&element.children) {
        props.push(key_value(
          PropName::Ident(IdentName::new("children".into(), DUMMY_SP)),
          children,
        ));
      }
      if props.is_empty() {
        args.push(null_expr());
      } else {
        args.push(Expr::Object(ObjectLit { span: DUMMY_SP, props }));
      }
    }
    if let Some(key) = key {
      args.push(key);
    }
    self.uses_jsx = true;
    call(JSX_FUNCTION, args)
  }

  /// The `children` prop of a `_jsx()` call: one value, an array, or `None`.
  fn children_value(&mut self, children: &[JSXElementChild]) -> Option<Expr> {
    if let [child] = children {
      return match child {
        JSXElementChild::JSXText(text) => Some(string_expr(jsx_text_content(text, false, true))),
        JSXElementChild::JSXExprContainer(JSXExprContainer {
          expr: JSXExpr::Expr(expr),
          ..
        }) => Some(*expr.clone()),
        JSXElementChild::JSXExprContainer(_) => None,
        JSXElementChild::JSXElement(element) => Some(self.convert_element(element)),
        JSXElementChild::JSXFragment(fragment) => self.children_value(&fragment.children),
        JSXElementChild::JSXSpreadChild(_) => None,
      };
    }
    if children.is_empty() {
      return None;
    }
    let merged = self.merge_children(children, false, false);
    let mut values: Vec<Option<ExprOrSpread>> = vec![];
    // Several HTML children, or one with text, become one template.
    if merged.template_count > 1 || (merged.template_count == 1 && merged.text_count > 0) {
      let index = self.next_template_index();
      let mut parts = TemplateParts {
        strings: vec![String::new()],
        values: vec![],
      };
      self.write_children(&merged.children, &mut parts, false);
      values.push(Some(argument(self.template_call(index, parts))));
    } else {
      for child in merged.children {
        match child {
          JSXElementChild::JSXText(text) => values.push(Some(argument(string_expr(text.value)))),
          JSXElementChild::JSXExprContainer(JSXExprContainer {
            expr: JSXExpr::Expr(expr),
            ..
          }) => values.push(Some(ExprOrSpread { spread: None, expr })),
          JSXElementChild::JSXElement(element) => values.push(Some(argument(self.convert_element(&element)))),
          JSXElementChild::JSXFragment(fragment) => match self.children_value(&fragment.children) {
            Some(Expr::Array(array)) => values.extend(array.elems),
            Some(value) => values.push(Some(argument(value))),
            None => {}
          },
          JSXElementChild::JSXExprContainer(_) | JSXElementChild::JSXSpreadChild(_) => {}
        }
      }
    }
    if let [Some(value)] = values.as_slice() {
      return Some((*value.expr).clone());
    }
    Some(Expr::Array(ArrayLit {
      span: DUMMY_SP,
      elems: values,
    }))
  }

  /// Writes children into a template.
  fn write_children(&mut self, children: &[JSXElementChild], parts: &mut TemplateParts, trim_last_text: bool) {
    let merged = self.merge_children(children, true, trim_last_text);
    for child in merged.children {
      match child {
        JSXElementChild::JSXText(text) => parts.push_str(&text.value.to_string_lossy()),
        JSXElementChild::JSXExprContainer(JSXExprContainer {
          expr: JSXExpr::Expr(expr),
          ..
        }) => {
          let value = self.escaped(*expr);
          parts.push_value(value);
        }
        JSXElementChild::JSXElement(element) => self.write_element(&element, parts),
        JSXElementChild::JSXFragment(fragment) => self.write_children(&fragment.children, parts, false),
        JSXElementChild::JSXExprContainer(_) | JSXElementChild::JSXSpreadChild(_) => {}
      }
    }
  }

  /// Writes an element into a template. An element that cannot become a
  /// string is written as a `_jsx()` call value.
  fn write_element(&mut self, element: &JSXElement, parts: &mut TemplateParts) {
    if !self.is_template_element(&element.opening) {
      let value = self.jsx_call(element);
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
        self.write_attribute(attr, parts);
      }
    }
    parts.push_str(">");
    if VOID_ELEMENTS.contains(&tag) {
      return;
    }
    self.write_children(&element.children, parts, true);
    parts.push_str(&format!("</{tag}>"));
  }

  fn write_attribute(&mut self, attr: &JSXAttr, parts: &mut TemplateParts) {
    let jsx_name = attribute_name(attr, false);
    if self.dynamic_props.contains(&jsx_name) {
      let value = match &attr.value {
        None
        | Some(JSXAttrValue::JSXExprContainer(JSXExprContainer {
          expr: JSXExpr::JSXEmptyExpr(_),
          ..
        })) => bool_expr(true),
        Some(JSXAttrValue::Str(string)) => Expr::Lit(Lit::Str(string.clone())),
        Some(JSXAttrValue::JSXExprContainer(JSXExprContainer {
          expr: JSXExpr::Expr(expr),
          ..
        })) => *expr.clone(),
        Some(JSXAttrValue::JSXElement(element)) => Expr::JSXElement(element.clone()),
        Some(JSXAttrValue::JSXFragment(fragment)) => Expr::JSXFragment(fragment.clone()),
      };
      parts.push_str(" ");
      let value = self.attr_call(jsx_name, value);
      parts.push_value(value);
      return;
    }
    let name = attribute_name(attr, true);
    let is_boolean = BOOLEAN_ATTRIBUTES.contains(&name.as_str());
    let expr = match &attr.value {
      None => {
        parts.push_str(" ");
        if is_boolean {
          parts.push_str(&escape_html(&name));
        } else {
          let value = self.attr_call(name, bool_expr(true));
          parts.push_value(value);
        }
        return;
      }
      Some(JSXAttrValue::Str(string)) => {
        // Frameworks treat `key` and `ref` differently, so they always go to `jsxAttr()`.
        if name == "key" || name == "ref" {
          parts.push_str(" ");
          let value = self.attr_call(name, string_expr(string.value.clone()));
          parts.push_value(value);
        } else {
          parts.push_str(&html_attribute(&name, &string.value.to_string_lossy()));
        }
        return;
      }
      Some(JSXAttrValue::JSXExprContainer(JSXExprContainer {
        expr: JSXExpr::Expr(expr),
        ..
      })) => &**expr,
      // Elements and fragments are not valid HTML attribute values.
      Some(_) => return,
    };
    match expr {
      Expr::Lit(Lit::Bool(Bool { value, .. })) if is_boolean => {
        if *value {
          parts.push_str(&format!(" {name}"));
        }
        return;
      }
      Expr::Lit(Lit::Num(number)) => {
        parts.push_str(&html_attribute(&name, &number.value.to_string()));
        return;
      }
      Expr::Lit(Lit::Str(string)) => {
        parts.push_str(&html_attribute(&name, &string.value.to_string_lossy()));
        return;
      }
      Expr::Unary(UnaryExpr {
        op: UnaryOp::Minus,
        arg,
        ..
      }) => {
        if let Expr::Lit(Lit::Num(number)) = &**arg {
          parts.push_str(&html_attribute(&name, &format!("-{}", number.value)));
          return;
        }
      }
      _ => {}
    }
    parts.push_str(" ");
    let value = if is_boolean {
      Expr::Cond(CondExpr {
        span: DUMMY_SP,
        test: Box::new(expr.clone()),
        cons: Box::new(string_expr(name)),
        alt: Box::new(string_expr("")),
      })
    } else {
      self.attr_call(name, expr.clone())
    };
    parts.push_value(value);
  }

  /// Converts a fragment that is not a child of an element.
  fn convert_fragment(&mut self, fragment: &JSXFragment) -> Option<Expr> {
    match fragment.children.as_slice() {
      // An empty fragment renders nothing.
      [] => Some(Expr::Lit(Lit::Null(Null { span: fragment.span }))),
      [JSXElementChild::JSXElement(element)] => Some(self.convert_element(element)),
      [JSXElementChild::JSXFragment(inner)] => self.children_value(&inner.children),
      [JSXElementChild::JSXSpreadChild(_)] => None,
      // Text is always a template, so that it is not escaped twice.
      children => {
        let index = self.next_template_index();
        let mut parts = TemplateParts {
          strings: vec![String::new()],
          values: vec![],
        };
        self.write_children(children, &mut parts, false);
        Some(self.template_call(index, parts))
      }
    }
  }

  /// `import { jsx as _jsx, ... } from "<import source>/jsx-runtime"`.
  fn runtime_import(&self) -> Option<ModuleItem> {
    let functions = [
      (self.uses_jsx, JSX_FUNCTION, "jsx"),
      (self.uses_template, TEMPLATE_FUNCTION, "jsxTemplate"),
      (self.uses_attr, ATTR_FUNCTION, "jsxAttr"),
      (self.uses_escape, ESCAPE_FUNCTION, "jsxEscape"),
    ];
    let specifiers: Vec<ImportSpecifier> = functions
      .into_iter()
      .filter(|(used, _, _)| *used)
      .map(|(_, local, imported)| {
        ImportSpecifier::Named(ImportNamedSpecifier {
          span: DUMMY_SP,
          local: identifier(local),
          imported: Some(ModuleExportName::Ident(identifier(imported))),
          is_type_only: false,
        })
      })
      .collect();
    if specifiers.is_empty() {
      return None;
    }
    Some(ModuleItem::ModuleDecl(ModuleDecl::Import(ImportDecl {
      span: DUMMY_SP,
      specifiers,
      src: Box::new(Str {
        span: DUMMY_SP,
        value: format!("{}/jsx-runtime", self.import_source).into(),
        raw: None,
      }),
      type_only: false,
      with: None,
      phase: ImportPhase::default(),
    })))
  }
}

fn template_declaration(index: usize, strings: &[String]) -> ModuleItem {
  let elements = strings
    .iter()
    .map(|string| Some(argument(string_expr(string.as_str()))))
    .collect();
  ModuleItem::Stmt(Stmt::Decl(Decl::Var(Box::new(VarDecl {
    span: DUMMY_SP,
    ctxt: SyntaxContext::default(),
    kind: VarDeclKind::Const,
    declare: false,
    decls: vec![VarDeclarator {
      span: DUMMY_SP,
      name: Pat::Ident(BindingIdent {
        id: identifier(&format!("$$_tpl_{index}")),
        type_ann: None,
      }),
      init: Some(Box::new(Expr::Array(ArrayLit {
        span: DUMMY_SP,
        elems: elements,
      }))),
      definite: false,
    }],
  }))))
}

impl VisitMut for JsxPrecompile {
  noop_visit_mut_type!();

  /// Converts the JSX, then declares the templates before the first statement
  /// or exported declaration, and imports the runtime.
  fn visit_mut_module(&mut self, module: &mut Module) {
    module.visit_mut_children_with(self);
    let position = module
      .body
      .iter()
      .position(|item| match item {
        ModuleItem::ModuleDecl(declaration) => {
          matches!(
            declaration,
            ModuleDecl::ExportDecl(_) | ModuleDecl::ExportDefaultDecl(_)
          )
        }
        ModuleItem::Stmt(statement) => !matches!(statement, Stmt::Empty(_)),
      })
      .unwrap_or(0);
    let declarations: Vec<ModuleItem> = self
      .templates
      .iter()
      .map(|(index, strings)| template_declaration(*index, strings))
      .collect();
    module.body.splice(position..position, declarations);
    if let Some(import) = self.runtime_import() {
      prepend_stmt(&mut module.body, import);
    }
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    let converted = match expr {
      Expr::JSXElement(element) => Some(self.convert_element(element)),
      Expr::JSXFragment(fragment) => self.convert_fragment(fragment),
      _ => None,
    };
    if let Some(converted) = converted {
      *expr = converted;
    }
    // JSX in the values of the new expression is converted afterwards.
    expr.visit_mut_children_with(self);
  }
}
