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

use std::collections::HashSet;

use swc_atoms::Atom;
use swc_common::comments::{Comment, CommentKind, SingleThreadedComments};
use swc_common::errors::HANDLER;
use swc_common::{BytePos, DUMMY_SP, Span, Spanned, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_parser::{Parser, StringInput, unstable::Token};
use swc_ecma_utils::is_maybe_branch_directive;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_type};

use super::jsx_precompile::attr_value_expr;

/// SWC's own parser panics on an invalid factory and accepts a valid prefix.
fn parse_factory(text: &str) -> Option<Box<Expr>> {
  let input = StringInput::new(text, BytePos(1), BytePos(1 + text.len() as u32));
  let mut parser = Parser::new(Default::default(), input, None);
  parser.allow_module_syntax();
  let expr = parser.parse_expr().ok()?;
  (parser.input().cur() == Token::Eof && parser.take_errors().is_empty()).then_some(expr)
}

fn report(span: Span, message: &str) {
  HANDLER.with(|handler| handler.struct_span_err(span, message).emit());
}

/// The factories of the classic runtime, after the directives of the file.
pub(super) struct Factories {
  factory: String,
  fragment: String,
}

#[derive(Default)]
struct Directives {
  factory: Option<String>,
  fragment: Option<String>,
  found: bool,
}

impl Directives {
  /// Read the directives that SWC reads from a list of comments. SWC skips
  /// those that it does not support, which would select another factory, so
  /// they are errors.
  fn read(&mut self, comments: &[Comment]) -> bool {
    for comment in comments.iter().filter(|c| c.kind == CommentKind::Block) {
      for line in comment.text.lines() {
        let line = line.trim();
        let line = line.strip_prefix('*').unwrap_or(line).trim_start();
        if !line.starts_with("@jsx") {
          continue;
        }
        let mut words = line.split_whitespace();
        while let Some(key) = words.next() {
          let value = words.next();
          if !matches!(key, "@jsx" | "@jsxFrag" | "@jsxImportSource" | "@jsxRuntime") {
            continue;
          }
          let Some(value) = value else {
            report(comment.span, &format!("Missing value of {key}"));
            return false;
          };
          let factory = match key {
            "@jsx" => &mut self.factory,
            "@jsxFrag" => &mut self.fragment,
            _ => {
              self.found |= key == "@jsxImportSource" || matches!(value, "classic" | "automatic");
              continue;
            }
          };
          let supported =
            value.starts_with(Ident::is_valid_start) && value.chars().all(|c| c == '.' || Ident::is_valid_continue(c));
          if !supported || parse_factory(value).is_none() {
            report(
              comment.span,
              &format!(
                "Invalid {key} factory expression '{value}'. Expected a name such as 'h' or 'React.createElement'"
              ),
            );
            return false;
          }
          *factory = Some(value.to_owned());
          self.found = true;
        }
      }
    }
    true
  }
}

/// The factories in effect, or none after reporting an invalid directive.
pub(super) fn read_factories(
  module: &Module,
  comments: &SingleThreadedComments,
  runtime: &super::JsxRuntime,
) -> anyhow::Result<Option<Factories>> {
  let options = runtime.classic().cloned().unwrap_or_default();
  for (name, value) in [
    ("factory", &options.factory),
    ("fragmentFactory", &options.fragment_factory),
  ] {
    anyhow::ensure!(
      parse_factory(value).is_some(),
      "Invalid JSX {name} option. Expected a complete JavaScript expression."
    );
  }
  // SWC reads program comments (e.g. after a shebang) and the first item with effective directives, even if it is later erased.
  let read = |span: Span| {
    let mut directives = Directives::default();
    comments
      .with_leading(span.lo, |comments| directives.read(comments))
      .then_some(directives)
  };
  let mut program = Directives::default();
  if module.body.first().map(Spanned::span_lo) != Some(module.span.lo) {
    let Some(directives) = read(module.span) else {
      return Ok(None);
    };
    program = directives;
  }
  let mut first = Directives::default();
  for item in &module.body {
    let Some(directives) = read(item.span()) else {
      return Ok(None);
    };
    if directives.found {
      first = directives;
      break;
    }
  }
  Ok(Some(Factories {
    factory: first.factory.or(program.factory).unwrap_or(options.factory),
    fragment: first.fragment.or(program.fragment).unwrap_or(options.fragment_factory),
  }))
}

/// The syntax of a factory that is not valid everywhere, although it can be parsed on its own.
#[derive(Default)]
struct FactorySyntax {
  arguments: bool,
  awaits: bool,
  names: Vec<Atom>,
  privates: Vec<Atom>,
}

impl FactorySyntax {
  fn new(text: &str) -> Self {
    let mut syntax = Self::default();
    parse_factory(text).visit_with(&mut syntax);
    syntax
  }

  fn is_valid_everywhere(&self) -> bool {
    !self.arguments && !self.awaits && self.names.is_empty() && self.privates.is_empty()
  }
}

impl Visit for FactorySyntax {
  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    let awaits = self.awaits;
    arrow.visit_children_with(self);
    // An async arrow function in the factory has an await of its own.
    self.awaits = awaits || (self.awaits && !arrow.is_async);
  }

  fn visit_await_expr(&mut self, expr: &AwaitExpr) {
    self.awaits = true;
    expr.visit_children_with(self);
  }

  fn visit_class(&mut self, _: &Class) {}

  fn visit_function(&mut self, _: &Function) {}

  fn visit_ident(&mut self, id: &Ident) {
    self.arguments |= id.sym == "arguments";
    if id.is_reserved_in_strict_mode(true) {
      self.names.push(id.sym.clone());
    }
  }

  fn visit_private_name(&mut self, name: &PrivateName) {
    self.privates.push(name.name.clone());
  }
}

impl Factories {
  /// The first element or fragment where its factory would be invalid JavaScript.
  pub fn invalid_site(&self, program: &Program, module: bool) -> Option<(Span, String)> {
    let (factory, fragment) = (FactorySyntax::new(&self.factory), FactorySyntax::new(&self.fragment));
    if factory.is_valid_everywhere() && fragment.is_valid_everywhere() {
      return None;
    }
    let strict = module
      || match program {
        Program::Module(module) => has_use_strict(module.body.iter().map_while(ModuleItem::as_stmt)),
        Program::Script(script) => has_use_strict(&script.body),
      };
    let mut sites = FactorySites {
      factory,
      fragment,
      module,
      context: Context {
        arguments: true,
        awaits: module,
        await_reserved: module,
        strict,
        ..Default::default()
      },
      privates: vec![],
      invalid: None,
    };
    program.visit_with(&mut sites);
    let (span, is_fragment) = sites.invalid?;
    let (kind, text) = if is_fragment {
      ("fragment factory", &self.fragment)
    } else {
      ("factory", &self.factory)
    };
    Some((
      span,
      format!("JSX {kind} '{text}' is not a valid JavaScript expression here"),
    ))
  }
}

fn has_use_strict<'a>(stmts: impl IntoIterator<Item = &'a Stmt>) -> bool {
  stmts
    .into_iter()
    .take_while(|stmt| is_maybe_branch_directive(stmt))
    .any(Stmt::is_use_strict)
}

/// What an expression can use at a position.
#[derive(Clone, Copy, Default)]
struct Context {
  arguments: bool,
  awaits: bool,
  /// Whether `await` is not a name, although nothing can await here, e.g. in a function of a module.
  await_reserved: bool,
  generator: bool,
  strict: bool,
}

struct FactorySites {
  factory: FactorySyntax,
  fragment: FactorySyntax,
  module: bool,
  context: Context,
  privates: Vec<Atom>,
  invalid: Option<(Span, bool)>,
}

impl FactorySites {
  fn check(&mut self, span: Span, is_fragment: bool) {
    let syntax = if is_fragment { &self.fragment } else { &self.factory };
    let context = &self.context;
    let reserved = |name: &Atom| match name.as_str() {
      "await" => context.awaits || context.await_reserved,
      "yield" => context.strict || context.generator,
      _ => context.strict,
    };
    if self.invalid.is_none()
      && ((syntax.arguments && !context.arguments)
        || (syntax.awaits && !context.awaits)
        || syntax.names.iter().any(reserved)
        || syntax.privates.iter().any(|name| !self.privates.contains(name)))
    {
      self.invalid = Some((span, is_fragment));
    }
  }

  /// A field, unlike its computed key, runs like a method without `arguments`.
  fn initializer(&mut self, node: &impl VisitWith<Self>, is_static: bool) {
    let context = Context {
      await_reserved: self.module || is_static,
      strict: true,
      ..Default::default()
    };
    self.with_context(context, |this| node.visit_with(this));
  }

  fn with_context(&mut self, context: Context, visit: impl FnOnce(&mut Self)) {
    let parent = std::mem::replace(&mut self.context, context);
    visit(self);
    self.context = parent;
  }
}

impl Visit for FactorySites {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    let mut context = Context {
      awaits: false,
      await_reserved: self.context.await_reserved || arrow.is_async,
      generator: false,
      ..self.context
    };
    if let ArrowFunctionBody::FunctionBody(body) = &*arrow.body {
      context.strict |= has_use_strict(&body.stmts);
    }
    self.with_context(context, |this| arrow.params.visit_with(this));
    context.await_reserved = self.context.await_reserved;
    context.awaits = arrow.is_async;
    self.with_context(context, |this| arrow.body.visit_with(this));
  }

  fn visit_auto_accessor(&mut self, accessor: &AutoAccessor) {
    accessor.decorators.visit_with(self);
    accessor.key.visit_with(self);
    self.initializer(&accessor.value, accessor.is_static);
  }

  fn visit_class(&mut self, class: &Class) {
    class.decorators.visit_with(self);
    let context = Context {
      strict: true,
      ..self.context
    };
    self.with_context(context, |this| {
      class.super_class.visit_with(this);
      let count = this.privates.len();
      for member in &class.body {
        match member {
          ClassMember::AutoAccessor(AutoAccessor {
            key: swc_ecma_ast::Key::Private(name),
            ..
          }) => this.privates.push(name.name.clone()),
          ClassMember::PrivateMethod(method) => this.privates.push(method.key.name.clone()),
          ClassMember::PrivateProp(prop) => this.privates.push(prop.key.name.clone()),
          _ => {}
        }
      }
      class.body.visit_with(this);
      this.privates.truncate(count);
    });
  }

  fn visit_class_prop(&mut self, prop: &ClassProp) {
    prop.decorators.visit_with(self);
    prop.key.visit_with(self);
    self.initializer(&prop.value, prop.is_static);
  }

  fn visit_constructor(&mut self, constructor: &Constructor) {
    let context = Context {
      arguments: true,
      await_reserved: self.module,
      strict: true,
      ..Default::default()
    };
    self.with_context(context, |this| constructor.visit_children_with(this));
  }

  fn visit_function(&mut self, function: &Function) {
    function.decorators.visit_with(self);
    let mut context = Context {
      arguments: true,
      await_reserved: self.module || function.is_async,
      generator: function.is_generator,
      strict: self.context.strict || function.body.as_ref().is_some_and(|body| has_use_strict(&body.stmts)),
      ..Default::default()
    };
    // A parameter of an async function cannot await.
    self.with_context(context, |this| function.params.visit_with(this));
    context.await_reserved = self.module;
    context.awaits = function.is_async;
    self.with_context(context, |this| function.body.visit_with(this));
  }

  fn visit_jsx_element(&mut self, element: &JSXElement) {
    self.check(element.span, false);
    element.visit_children_with(self);
  }

  fn visit_jsx_fragment(&mut self, fragment: &JSXFragment) {
    self.check(fragment.span, false);
    self.check(fragment.span, true);
    fragment.visit_children_with(self);
  }

  fn visit_private_prop(&mut self, prop: &PrivateProp) {
    prop.decorators.visit_with(self);
    self.initializer(&prop.value, prop.is_static);
  }

  fn visit_static_block(&mut self, block: &StaticBlock) {
    self.initializer(&block.body, true);
  }
}

/// Classic factories are inserted with the top-level mark. Resolve the lowered tree in its original lexical scopes, including when parsing already performed scope analysis.
pub(super) struct ClearContexts;

impl VisitMut for ClearContexts {
  fn visit_mut_syntax_context(&mut self, ctxt: &mut SyntaxContext) {
    *ctxt = SyntaxContext::empty();
  }
}

#[derive(Default)]
pub(super) struct JsxSyntax {
  pub automatic: bool,
  pub development: bool,
  pub has_jsx: bool,
  pub precompile: bool,
  pub proto_attrs: HashSet<Span>,
}

impl VisitMut for JsxSyntax {
  fn visit_mut_jsx_fragment(&mut self, fragment: &mut JSXFragment) {
    self.has_jsx = true;
    fragment.visit_mut_children_with(self);
  }

  fn visit_mut_jsx_opening_element(&mut self, opening: &mut JSXOpeningElement) {
    self.has_jsx = true;
    // JSX permits hyphens in names, but a component reference must be a JavaScript expression.
    let check = |name: &Atom, span, root: bool| {
      if name.contains('-') || (root && name != "this" && (name.is_reserved() || name.is_reserved_in_strict_mode(true)))
      {
        report(span, &format!("Invalid JSX component identifier '{name}'"));
      }
    };
    match &opening.name {
      JSXElementName::Ident(id) if !id.sym.starts_with(|c: char| c.is_ascii_lowercase()) => {
        check(&id.sym, id.span, true)
      }
      JSXElementName::JSXMemberExpr(member) => {
        let mut member = member;
        loop {
          check(&member.prop.sym, member.prop.span, false);
          match &member.obj {
            JSXObject::Ident(id) => {
              check(&id.sym, id.span, true);
              break;
            }
            JSXObject::JSXMemberExpr(parent) => member = parent,
          }
        }
      }
      _ => {}
    }
    opening.visit_mut_children_with(self);
    if self.development && !self.precompile {
      // The development transform injects both attributes and panics if it encounters either twice.
      opening.attrs.retain(|item| {
        if let JSXAttrOrSpread::JSXAttr(attr) = item
          && let JSXAttrName::Ident(id) = &attr.name
          && matches!(id.sym.as_str(), "__self" | "__source")
        {
          report(
            id.span,
            &format!("JSX development runtime already supplies '{}'", id.sym),
          );
          return false;
        }
        true
      });
    }
    let single_classic_spread = !self.automatic && opening.attrs.len() == 1;
    let mut spread = false;
    let mut key_after_spread = false;
    let mut keys = 0;
    for item in &mut opening.attrs {
      match item {
        JSXAttrOrSpread::SpreadElement(s) => {
          spread = true;
          let copy = match s.expr.unwrap_parens() {
            Expr::Object(obj) => obj.props.iter().any(needs_object_spread),
            _ => single_classic_spread,
          };
          if !self.precompile && copy {
            // Copy own values before children are evaluated, even when SWC would pass the sole spread directly to a classic factory.
            let span = s.expr.span();
            let source = std::mem::take(&mut s.expr);
            *s.expr = Expr::Object(ObjectLit {
              span,
              props: vec![PropOrSpread::Spread(SpreadElement {
                dot3_token: s.dot3_token,
                expr: source,
              })],
            });
          }
        }
        JSXAttrOrSpread::JSXAttr(attr) => {
          let JSXAttrName::Ident(id) = &attr.name else { continue };
          if id.sym == "__proto__" && !self.precompile {
            self.proto_attrs.insert(id.span);
          }
          if self.automatic && id.sym == "key" {
            if matches!(
              &attr.value,
              None
                | Some(JSXAttrValue::JSXExprContainer(JSXExprContainer {
                  expr: JSXExpr::JSXEmptyExpr(_),
                  ..
                }))
            ) {
              report(id.span, "The value of property 'key' should not be empty");
              // Avoid a second diagnostic from SWC for the same key.
              attr.value = Some(expression_value(true.into(), id.span));
            }
            // A direct JSX value would otherwise be extracted as a raw tag after the React pass visits the props.
            attr.value = match attr.value.take() {
              Some(JSXAttrValue::JSXElement(element)) => {
                let span = element.span;
                Some(expression_value(Expr::JSXElement(element), span))
              }
              Some(JSXAttrValue::JSXFragment(fragment)) => {
                let span = fragment.span;
                Some(expression_value(Expr::JSXFragment(fragment), span))
              }
              other => other,
            };
            key_after_spread |= spread;
            keys += 1;
          }
        }
      }
    }

    // A key after a spread stays in the props for createElement. Otherwise all explicit keys are evaluated together as the last argument.
    if keys > 1 && !key_after_spread {
      let mut exprs = Vec::with_capacity(keys);
      opening.attrs.retain_mut(|item| {
        if let JSXAttrOrSpread::JSXAttr(attr) = item
          && matches!(&attr.name, JSXAttrName::Ident(id) if id.sym == "key")
        {
          if let Some(value) = attr.value.as_ref().and_then(attr_value_expr) {
            exprs.push(Box::new(value));
          }
          keys -= 1;
          if keys > 0 {
            return false;
          }
          attr.value = Some(expression_value(
            Expr::Seq(SeqExpr {
              span: DUMMY_SP,
              exprs: std::mem::take(&mut exprs),
            }),
            attr.span,
          ));
        }
        true
      });
    }
  }
}

fn expression_value(expr: Expr, span: Span) -> JSXAttrValue {
  JSXAttrValue::JSXExprContainer(JSXExprContainer {
    span,
    expr: JSXExpr::Expr(Box::new(expr)),
  })
}

fn needs_object_spread(prop: &PropOrSpread) -> bool {
  let PropOrSpread::Prop(prop) = prop else { return false };
  match &**prop {
    Prop::Getter(_) | Prop::Setter(_) | Prop::Method(_) => true,
    Prop::KeyValue(pair) => match &pair.key {
      PropName::Ident(id) => id.sym == "__proto__",
      PropName::Str(s) => s.value == "__proto__",
      _ => false,
    },
    _ => false,
  }
}

/// Only keys originating from explicit JSX attributes are data properties. Keep JavaScript prototype initializers intact.
pub(super) struct ProtoAttributes(pub HashSet<Span>);

impl VisitMut for ProtoAttributes {
  fn visit_mut_prop_name(&mut self, name: &mut PropName) {
    if let PropName::Ident(id) = name
      && id.sym == "__proto__"
      && self.0.contains(&id.span)
    {
      *name = PropName::Computed(ComputedPropName {
        span: id.span,
        expr: Box::new(Str::from(id.sym.clone()).into()),
      });
    } else {
      name.visit_mut_children_with(self);
    }
  }
}
