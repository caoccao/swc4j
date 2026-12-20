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
use swc_ecma_utils::{is_maybe_branch_directive, prepend_stmt};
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

/// The value of a JSX attribute as an expression. JSX in it, such as
/// `<Icon/>` in `icon=<Icon/>`, is converted afterwards with the rest of the
/// new expression.
fn attr_value_expr(value: &JSXAttrValue) -> Option<Expr> {
  match value {
    JSXAttrValue::Str(string) => Some(Expr::Lit(joined_string_value(string))),
    JSXAttrValue::JSXExprContainer(JSXExprContainer {
      expr: JSXExpr::Expr(expr),
      ..
    }) => Some(*expr.clone()),
    JSXAttrValue::JSXExprContainer(_) => None,
    JSXAttrValue::JSXElement(element) => Some(Expr::JSXElement(element.clone())),
    JSXAttrValue::JSXFragment(fragment) => Some(Expr::JSXFragment(fragment.clone())),
  }
}

/// The truthiness of a literal value, or `None` if the value is only known at
/// runtime.
fn literal_truthiness(value: &Expr) -> Option<bool> {
  match value {
    Expr::Lit(Lit::Bool(Bool { value, .. })) => Some(*value),
    Expr::Lit(Lit::Num(number)) => Some(number.value != 0.0 && !number.value.is_nan()),
    Expr::Lit(Lit::Str(string)) => Some(!string.value.is_empty()),
    Expr::Lit(Lit::Null(_)) => Some(false),
    Expr::Unary(UnaryExpr {
      op: UnaryOp::Minus,
      arg,
      ..
    }) => literal_truthiness(arg).filter(|_| matches!(&**arg, Expr::Lit(Lit::Num(_)))),
    _ => None,
  }
}

/// The text of a string or number literal as an HTML attribute value, or
/// `None` for other values.
fn literal_text(value: &Expr) -> Option<String> {
  match value {
    Expr::Lit(Lit::Str(string)) => Some(string.value.to_string_lossy().into_owned()),
    Expr::Lit(Lit::Num(number)) => Some(number.value.to_string()),
    Expr::Unary(UnaryExpr {
      op: UnaryOp::Minus,
      arg,
      ..
    }) => match &**arg {
      Expr::Lit(Lit::Num(number)) => Some(format!("-{}", number.value)),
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
  /// skipped, without spread attributes or `dangerouslySetInnerHTML`. A void
  /// element, such as `img`, has no closing tag, so it must not have children.
  fn is_template_element(&self, element: &JSXElement) -> bool {
    let opening = &element.opening;
    let JSXElementName::Ident(ident) = &opening.name else {
      return false;
    };
    if !is_intrinsic_tag(&ident.sym) || self.skip_elements.iter().any(|name| *name == *ident.sym) {
      return false;
    }
    if VOID_ELEMENTS.contains(&&*ident.sym) && !self.merge_children(&element.children, true, true).children.is_empty() {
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
            Expr::Lit(Lit::Str(string)) => {
              let value = string.value.to_string_lossy();
              if escape {
                text.push_str(&escape_html(&value));
              } else {
                text.push_str(&value);
              }
            }
            _ => {
              flush(&mut text, &mut merged);
              merged.children.push(child.clone());
            }
          },
        },
        JSXElementChild::JSXElement(element) => {
          flush(&mut text, &mut merged);
          if self.is_template_element(element) {
            merged.template_count += 1;
          }
          merged.children.push(child.clone());
        }
        JSXElementChild::JSXFragment(_) => {
          flush(&mut text, &mut merged);
          merged.children.push(child.clone());
        }
        JSXElementChild::JSXSpreadChild(_) => {
          flush(&mut text, &mut merged);
          merged.children.push(child.clone());
        }
      }
    }
    flush(&mut text, &mut merged);
    merged
  }

  /// Converts an element to a template call, or to a `_jsx()` call.
  fn convert_element(&mut self, element: &JSXElement) -> Expr {
    if self.is_template_element(element) {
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
      JSXElementName::Ident(ident) if !is_intrinsic_tag(&ident.sym) => (tag_ident_to_expr(ident), true),
      JSXElementName::Ident(ident) => (string_expr(ident.sym.clone()), false),
      // A member expression may hold anything, so it counts as a component.
      JSXElementName::JSXMemberExpr(member) => (jsx_member_to_expr(member), true),
      JSXElementName::JSXNamespacedName(name) => (string_expr(format!("{}:{}", name.ns.sym, name.name.sym)), false),
    };
    let mut args = vec![element_type];
    // The key is the last argument, as in the automatic runtime, so it is
    // evaluated after the props. If there are several, each one is evaluated
    // and the last one is the key.
    let mut keys = vec![];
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
          keys.extend(attr_value_expr(value).map(Box::new));
          continue;
        }
        if let Some(value) = attr_value_expr(value) {
          props.push(key_value(prop_name, value));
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
    match keys.len() {
      0 => {}
      1 => args.extend(keys.pop().map(|key| *key)),
      _ => args.push(Expr::Seq(SeqExpr {
        span: DUMMY_SP,
        exprs: keys,
      })),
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
        JSXElementChild::JSXSpreadChild(spread) => Some(Expr::Array(ArrayLit {
          span: DUMMY_SP,
          elems: vec![Some(spread_argument(spread))],
        })),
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
      // The original children are merged again with escaping, so that the
      // text is escaped once.
      self.write_children(children, &mut parts, false);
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
          JSXElementChild::JSXSpreadChild(spread) => values.push(Some(spread_argument(&spread))),
          JSXElementChild::JSXExprContainer(_) => {}
        }
      }
    }
    if let [Some(value @ ExprOrSpread { spread: None, .. })] = values.as_slice() {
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
        // The children of the spread are rendered as an array.
        JSXElementChild::JSXSpreadChild(spread) => {
          let array = Expr::Array(ArrayLit {
            span: DUMMY_SP,
            elems: vec![Some(spread_argument(&spread))],
          });
          let value = self.escaped(array);
          parts.push_value(value);
        }
        JSXElementChild::JSXExprContainer(_) => {}
      }
    }
  }

  /// Writes an element into a template. An element that cannot become a
  /// string is written as a `_jsx()` call value.
  fn write_element(&mut self, element: &JSXElement, parts: &mut TemplateParts) {
    if !self.is_template_element(element) {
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
    let value = match &attr.value {
      None => bool_expr(true),
      Some(JSXAttrValue::Str(string)) => Expr::Lit(Lit::Str(string.clone())),
      Some(JSXAttrValue::JSXExprContainer(JSXExprContainer {
        expr: JSXExpr::Expr(expr),
        ..
      })) => *expr.clone(),
      // Elements and fragments are not HTML, so the runtime renders them.
      Some(JSXAttrValue::JSXElement(element)) => Expr::JSXElement(element.clone()),
      Some(JSXAttrValue::JSXFragment(fragment)) => Expr::JSXFragment(fragment.clone()),
      Some(JSXAttrValue::JSXExprContainer(_)) => return,
    };
    // Frameworks treat `key` and `ref` differently, so they always go to
    // `jsxAttr()`, whatever their value is.
    if name == "key" || name == "ref" {
      parts.push_str(" ");
      let value = self.attr_call(name, value);
      parts.push_value(value);
      return;
    }
    // A boolean attribute is present if its value is truthy, whether the
    // value is a literal or is only known at runtime.
    if BOOLEAN_ATTRIBUTES.contains(&name.as_str()) {
      match literal_truthiness(&value) {
        Some(true) => parts.push_str(&format!(" {}", escape_html(&name))),
        Some(false) => {}
        None => {
          parts.push_str(" ");
          parts.push_value(Expr::Cond(CondExpr {
            span: DUMMY_SP,
            test: Box::new(value),
            cons: Box::new(string_expr(name)),
            alt: Box::new(string_expr("")),
          }));
        }
      }
      return;
    }
    if let Some(text) = literal_text(&value) {
      parts.push_str(&html_attribute(&name, &text));
      return;
    }
    parts.push_str(" ");
    let value = self.attr_call(name, value);
    parts.push_value(value);
  }

  /// Converts a fragment that is not a child of an element.
  fn convert_fragment(&mut self, fragment: &JSXFragment) -> Expr {
    // A fragment without anything to render, e.g. only comments, renders
    // nothing, also when it is nested.
    let empty = || Expr::Lit(Lit::Null(Null { span: fragment.span }));
    match fragment.children.as_slice() {
      [JSXElementChild::JSXElement(element)] => self.convert_element(element),
      [JSXElementChild::JSXFragment(inner)] => self.children_value(&inner.children).unwrap_or_else(empty),
      children if self.merge_children(children, true, false).children.is_empty() => empty(),
      // Text is always a template, so that it is not escaped twice.
      children => {
        let index = self.next_template_index();
        let mut parts = TemplateParts {
          strings: vec![String::new()],
          values: vec![],
        };
        self.write_children(children, &mut parts, false);
        self.template_call(index, parts)
      }
    }
  }

  /// The runtime functions that the converted JSX uses, with their local and
  /// imported names.
  fn used_functions(&self) -> Vec<(&'static str, &'static str)> {
    [
      (self.uses_jsx, JSX_FUNCTION, "jsx"),
      (self.uses_template, TEMPLATE_FUNCTION, "jsxTemplate"),
      (self.uses_attr, ATTR_FUNCTION, "jsxAttr"),
      (self.uses_escape, ESCAPE_FUNCTION, "jsxEscape"),
    ]
    .into_iter()
    .filter(|(used, _, _)| *used)
    .map(|(_, local, imported)| (local, imported))
    .collect()
  }

  fn runtime_source(&self) -> Str {
    Str {
      span: DUMMY_SP,
      value: format!("{}/jsx-runtime", self.import_source).into(),
      raw: None,
    }
  }

  /// `import { jsx as _jsx, ... } from "<import source>/jsx-runtime"`.
  fn runtime_import(&self) -> Option<ModuleItem> {
    let specifiers: Vec<ImportSpecifier> = self
      .used_functions()
      .into_iter()
      .map(|(local, imported)| {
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
      src: Box::new(self.runtime_source()),
      type_only: false,
      with: None,
      phase: ImportPhase::default(),
    })))
  }

  /// `const { jsx: _jsx, ... } = require("<import source>/jsx-runtime")` for a
  /// script, as the automatic runtime does.
  fn runtime_require(&self) -> Option<Stmt> {
    let properties: Vec<ObjectPatProp> = self
      .used_functions()
      .into_iter()
      .map(|(local, imported)| {
        ObjectPatProp::KeyValue(KeyValuePatProp {
          key: PropName::Ident(IdentName::new(imported.into(), DUMMY_SP)),
          value: Box::new(Pat::Ident(BindingIdent {
            id: identifier(local),
            type_ann: None,
          })),
        })
      })
      .collect();
    if properties.is_empty() {
      return None;
    }
    let require = Expr::Call(CallExpr {
      span: DUMMY_SP,
      ctxt: SyntaxContext::default(),
      callee: Callee::Expr(Box::new(Expr::Ident(identifier("require")))),
      args: vec![argument(Expr::Lit(Lit::Str(self.runtime_source())))],
      type_args: None,
    });
    Some(const_declaration(
      Pat::Object(ObjectPat {
        span: DUMMY_SP,
        props: properties,
        optional: false,
        type_ann: None,
      }),
      require,
    ))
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

impl VisitMut for JsxPrecompile {
  noop_visit_mut_type!();

  /// Converts the JSX, then declares the templates after the directives and
  /// before the first item that runs code, and imports the runtime after the
  /// directives.
  fn visit_mut_module(&mut self, module: &mut Module) {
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
    if let Some(import) = self.runtime_import() {
      prepend_stmt(&mut module.body, import);
    }
  }

  /// Converts the JSX, then requires the runtime and declares the templates
  /// after the directives.
  fn visit_mut_script(&mut self, script: &mut Script) {
    script.visit_mut_children_with(self);
    let directives = script
      .body
      .iter()
      .take_while(|statement| is_maybe_branch_directive(statement))
      .count();
    let statements: Vec<Stmt> = self
      .runtime_require()
      .into_iter()
      .chain(self.template_declarations())
      .collect();
    script.body.splice(directives..directives, statements);
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    let converted = match expr {
      Expr::JSXElement(element) => Some(self.convert_element(element)),
      Expr::JSXFragment(fragment) => Some(self.convert_fragment(fragment)),
      _ => None,
    };
    if let Some(converted) = converted {
      *expr = converted;
    }
    // JSX in the values of the new expression is converted afterwards.
    expr.visit_mut_children_with(self);
  }
}
