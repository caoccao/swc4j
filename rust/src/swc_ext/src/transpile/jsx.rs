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

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::comments::{Comment, CommentKind, SingleThreadedComments};
use swc_common::errors::HANDLER;
use swc_common::sync::Lrc;
use swc_common::{BytePos, DUMMY_SP, Mark, Span, Spanned, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_parser::error::SyntaxError;
use swc_ecma_parser::{Lexer, Parser, StringInput, unstable::Token};
use swc_ecma_transforms_react::{JsxDirectives, Runtime};
use swc_ecma_utils::{find_pat_ids, is_maybe_branch_directive};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_type};

use super::jsx_precompile::attr_value_expr;
use super::output_syntax::{
  constructed_import, has_import_arguments, has_invalid_escape, has_legacy_escape, is_prototype, raw_name,
};
use crate::parse::ES_VERSION;
use crate::tokens::{Captured, CapturingTokens};

/// A factory of the classic runtime. It is an expression, but not valid everywhere.
struct Factory {
  expr: Box<Expr>,
  syntax: FactorySyntax,
  text: String,
}

impl Factory {
  fn new(expr: Box<Expr>, text: String) -> Self {
    let mut syntax = FactorySyntax {
      text: text.clone(),
      ..Default::default()
    };
    expr.visit_with(&mut syntax);
    Self { expr, syntax, text }
  }

  /// SWC's own parser panics on an invalid factory and accepts a valid prefix.
  fn parse(text: &str) -> Option<Self> {
    let input = StringInput::new(text, BytePos(1), BytePos(1 + text.len() as u32));
    let mut parser = Parser::new(Default::default(), input, None);
    parser.allow_module_syntax();
    let expr = parser.parse_expr().ok()?;
    if parser.input().cur() != Token::Eof || !parser.take_errors().is_empty() {
      return None;
    }
    let mut factory = Self::new(expr, text.to_owned());
    if factory.syntax.invalid {
      return None;
    }
    // The name `await` is only reserved in modules and async functions.
    factory.syntax.sloppy |= parser
      .take_script_module_errors()
      .iter()
      .any(|error| !matches!(error.kind(), SyntaxError::InvalidIdentInAsync));
    Some(factory)
  }

  /// A name such as `h`, `React.createElement` or `this.h`.
  fn is_name(&self) -> bool {
    let mut expr = &*self.expr;
    while let Expr::Member(MemberExpr {
      obj,
      prop: MemberProp::Ident(_),
      ..
    }) = expr
    {
      expr = obj;
    }
    matches!(expr, Expr::Ident(_) | Expr::MetaProp(_) | Expr::This(_))
  }

  /// Whether the position of an element decides if the factory is valid there.
  fn is_restricted(&self) -> bool {
    self.syntax.sloppy || self.syntax.restricted
  }
}

#[derive(Default)]
struct FactorySyntax {
  /// Whether it has an error that the parser does not report. The final program does not show it, because it has no
  /// positions in the text of the factory.
  invalid: bool,
  /// Whether it depends on the function, the class or the module around it.
  restricted: bool,
  /// Whether strict mode forbids it, e.g. `(eval) => eval`.
  sloppy: bool,
  text: String,
  /// Whether it has syntax in which SWC's parser does not find all errors. No factory needs that.
  unsupported: bool,
}

impl FactorySyntax {
  fn check_name(&mut self, span: Span) {
    self.invalid |= has_invalid_escape(raw_name(&self.text, span));
  }
}

impl Visit for FactorySyntax {
  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    self.unsupported |= arrow.body.is_function_body();
    let mut names = HashSet::new();
    for (name, _) in find_pat_ids::<_, Id>(&arrow.params) {
      self.sloppy |= name == "eval" || name == "arguments";
      self.unsupported |= !names.insert(name);
    }
    arrow.visit_children_with(self);
  }

  fn visit_assign_expr(&mut self, _: &AssignExpr) {
    self.unsupported = true;
  }

  fn visit_await_expr(&mut self, expr: &AwaitExpr) {
    self.restricted = true;
    expr.visit_children_with(self);
  }

  fn visit_call_expr(&mut self, call: &CallExpr) {
    // SWC's parser accepts any arguments.
    if let Callee::Import(import) = &call.callee {
      self.unsupported |= !has_import_arguments(import, &call.args);
    }
    call.visit_children_with(self);
  }

  fn visit_class(&mut self, _: &Class) {
    self.unsupported = true;
  }

  fn visit_function(&mut self, _: &Function) {
    self.unsupported = true;
  }

  fn visit_ident(&mut self, id: &Ident) {
    self.check_name(id.span);
    self.restricted |= id.sym == "arguments" || id.is_reserved_in_strict_mode(true);
  }

  fn visit_ident_name(&mut self, name: &IdentName) {
    self.check_name(name.span);
  }

  /// CommonJS and scripts have no `import.meta`.
  fn visit_meta_prop_expr(&mut self, expr: &MetaPropExpr) {
    self.restricted |= expr.kind == MetaPropKind::ImportMeta;
  }

  fn visit_new_expr(&mut self, new: &NewExpr) {
    self.invalid |= constructed_import(new, &self.text).is_some();
    new.visit_children_with(self);
  }

  fn visit_object_lit(&mut self, object: &ObjectLit) {
    let is_prototype = |prop: &&PropOrSpread| {
      let prop = prop.as_prop().and_then(|prop| prop.as_key_value());
      prop.is_some_and(|pair| is_prototype(&pair.key))
    };
    self.unsupported |= object.props.iter().filter(is_prototype).count() > 1;
    object.visit_children_with(self);
  }

  fn visit_private_name(&mut self, name: &PrivateName) {
    self.check_name(name.span);
    self.restricted = true;
  }

  fn visit_regex(&mut self, _: &Regex) {
    self.unsupported = true;
  }

  fn visit_str(&mut self, value: &Str) {
    if let Some(raw) = &value.raw {
      self.invalid |= has_invalid_escape(raw);
      self.sloppy |= has_legacy_escape(raw);
    }
  }

  fn visit_unary_expr(&mut self, unary: &UnaryExpr) {
    self.unsupported |= unary.op == UnaryOp::Delete;
    unary.visit_children_with(self);
  }

  fn visit_update_expr(&mut self, _: &UpdateExpr) {
    self.unsupported = true;
  }
}

fn report(span: Span, message: &str) {
  HANDLER.with(|handler| handler.struct_span_err(span, message).emit());
}

/// The starts of the operators that no description starts with, even if an operand is missing. Only `-` and `/` can
/// separate a description from the name, as in `h - the factory`, so they only count if all of the text is an expression.
const OPERATORS: &[&str] = &[
  "!=", "%", "&", "*", "+", ",", "--", "-=", "/=", "<", "=", ">", "?", "^", "|",
];

fn starts_with_operator(text: &str) -> bool {
  OPERATORS.iter().any(|operator| text.starts_with(operator))
}

const DIRECTIVES: &[&str] = &["@jsx", "@jsxFrag", "@jsxImportSource", "@jsxRuntime"];

/// Reads the directives of the lines that start with one. Each has a value, and text can follow it.
/// SWC skips a directive that it does not support, which would select another factory, so that is an error.
fn read_directives(comments: &[Comment], top_level: Mark) -> Option<JsxDirectives> {
  let mut directives = JsxDirectives::default();
  for comment in comments.iter().filter(|c| c.kind == CommentKind::Block) {
    for line in comment.text.split(['\n', '\r', '\u{2028}', '\u{2029}']) {
      let line = line.trim();
      let line = line.strip_prefix('*').unwrap_or(line).trim_start();
      if !line.starts_with("@jsx") {
        continue;
      }
      let mut words = line.split_whitespace().peekable();
      while let Some(key) = words.next() {
        if !DIRECTIVES.contains(&key) {
          continue;
        }
        let Some(value) = words.next_if(|word| !DIRECTIVES.contains(word)) else {
          report(comment.span, &format!("Missing value of {key}"));
          return None;
        };
        match key {
          "@jsxImportSource" => {
            directives.runtime = Some(Runtime::Automatic);
            directives.import_source = Some(value.into());
          }
          "@jsxRuntime" => {
            directives.runtime = Some(match value {
              "automatic" => Runtime::Automatic,
              "classic" => Runtime::Classic,
              _ => {
                report(comment.span, "Runtime must be either `classic` or `automatic`.");
                return None;
              }
            });
          }
          _ => {
            let mut text = vec![value];
            while let Some(word) = words.next_if(|word| !DIRECTIVES.contains(word)) {
              text.push(word);
            }
            let mut expr = match read_factory(&text, key == "@jsxFrag") {
              Ok(factory) => factory.expr,
              Err(text) => {
                let message = format!(
                  "Invalid {key} factory expression '{text}'. Expected a name such as 'h' or 'React.createElement'"
                );
                report(comment.span, &message);
                return None;
              }
            };
            expr.set_span(comment.span);
            // The automatic runtime does not call the factory, but keeps its import.
            expr.visit_mut_with(&mut TopLevel(top_level));
            let directive = if key == "@jsx" {
              &mut directives.pragma
            } else {
              &mut directives.pragma_frag
            };
            *directive = Some(Lrc::new(expr));
          }
        }
      }
    }
  }
  Some(directives)
}

/// The name at the start of the text of a directive. Fails if the text goes on as an expression, e.g. `h .x` or `h + x`.
/// A fragment can also be `null`, because the factory of the elements only receives it.
fn read_factory(words: &[&str], is_fragment: bool) -> Result<Factory, String> {
  let name = words[0];
  let is_name = |c: char| c == '.' || Ident::is_valid_continue(c);
  let factory = Factory::parse(name)
    .filter(|factory| factory.is_name() && name.chars().all(is_name) || is_fragment && name == "null");
  let Some(factory) = factory else {
    return Err(name.to_owned());
  };
  let text = words.join(" ");
  if continues_name(&text, name.len()) {
    return Err(text);
  }
  Ok(factory)
}

/// Whether the text after a name belongs to the expression, e.g. `h () note` or `h || x note`, but not `h (see README)`.
fn continues_name(text: &str, length: usize) -> bool {
  let rest = text[length..].trim_start();
  if rest.is_empty() || rest.starts_with("//") || rest.starts_with("/*") {
    return false;
  }
  // Another word starts a description, and so does `in` in `h in the file`.
  if rest.starts_with(Ident::is_valid_start) {
    let word = rest.split(|c| !Ident::is_valid_continue(c)).next();
    if word != Some("in") {
      // No description starts with `instanceof`, even if its operand is missing.
      return word == Some("instanceof");
    }
    let operand = &rest["in".len()..];
    // No description goes on with another operator, even if the operand is not complete.
    let next = operand.trim_start();
    if next.is_empty() || next.starts_with(['-', '!', '~']) || starts_with_operator(next) {
      return true;
    }
    let start = text.len() - operand.len();
    if is_condition(text, start) {
      return true;
    }
    let end = expression_end(&format!("{}&&{operand}", &text[..start - "in".len()]));
    if end <= length {
      return false;
    }
    // A description can be in brackets, e.g. in `h in x (see README)`, but not after a call such as `h in x() (see README)`.
    let has_brackets = text[start..end].contains(['(', '[', '`']);
    let is_description =
      |c: char| Ident::is_valid_start(c) || !has_brackets && matches!(c, '(' | '[' | '{' | '"' | '\'');
    return !text[end..].trim_start().starts_with(is_description);
  }
  // A description can be in brackets, so only the complete expression counts.
  if rest.starts_with(['(', '[', '`']) {
    return expression_end(text) > length;
  }
  // A name can follow the dot of `h . x`, also one that starts with an escape sequence, but not the one of a sentence or
  // an ellipsis.
  let is_member = |name: &str| name.starts_with("\\u") || name.starts_with(|c| c == '#' || Ident::is_valid_start(c));
  let member = rest.strip_prefix('.').map(str::trim_start);
  member.is_some_and(is_member) || starts_with_operator(rest) || Factory::parse(text).is_some()
}

/// Parses a text as an expression. An error can also belong to a complete one, e.g. to `f() = 1`.
fn parse_expression(text: &str) -> (Parser<CapturingTokens<Lexer<'_>>>, Result<Option<Span>, Span>) {
  let input = StringInput::new(text, BytePos(1), BytePos(1 + text.len() as u32));
  let lexer = Lexer::new(Default::default(), ES_VERSION, input, None);
  let mut parser = Parser::new_from(CapturingTokens::new(lexer, true, None));
  parser.allow_module_syntax();
  let result = match parser.parse_expr() {
    Ok(_) => Ok(parser.take_errors().first().map(|error| error.span())),
    Err(error) => Err(error.span()),
  };
  (parser, result)
}

/// Whether a text such as `h in typeof x ||` is an expression, even if a part of it is missing. The words of a description
/// have an error before the end, and there is no operator until then. `start` is the end of the first `in`.
fn is_condition(text: &str, start: usize) -> bool {
  // The parser only reads `in` inside of other code.
  let code = format!("({text})");
  let (mut parser, result) = parse_expression(&code);
  let Err(error) = result else { return true };
  let tokens = parser.input_mut().iter.take();
  // The error of a wrong operand, e.g. in `h in (x) => 1`, has all of its tokens, and the operator comes after it.
  let is_token = tokens.iter().any(|token| token.span() == error);
  let end = if is_token { error.lo } else { error.hi }.0 as usize - 1;
  // Only the end of the text is missing, but a sentence can end with a name.
  let is_incomplete = end + 1 >= code.len() && !text.ends_with('.');
  let mut depth = 0;
  let mut is_before_error = true;
  let has_operator = tokens.iter().any(|token| {
    let (lo, hi) = (token.span().lo.0 as usize - 1, token.span().hi.0 as usize - 1);
    if lo <= start || !is_before_error {
      return false;
    }
    // The operator with the error also counts.
    is_before_error = lo < end;
    match &code[lo..hi] {
      "(" | "[" | "{" => depth += 1,
      text if text.ends_with("${") => depth += 1,
      ")" | "]" | "}" => depth -= 1,
      "instanceof" => return depth == 0,
      operator => return depth == 0 && starts_with_operator(operator),
    }
    false
  });
  is_incomplete || has_operator
}

/// No description has more brackets that are no part of an expression.
const MAX_DESCRIPTIONS: usize = 100;

/// The end of the expression at the start of a text. A description such as `(see README)` can follow it.
fn expression_end(text: &str) -> usize {
  let mut rest = text;
  for _ in 0..MAX_DESCRIPTIONS {
    let (mut parser, result) = parse_expression(rest);
    let error = match result {
      Ok(None) => return parser.last_pos().0 as usize - 1,
      Ok(Some(error)) | Err(error) => error,
    };
    // An invalid target of an assignment starts with the expression.
    let end = if error.lo.0 > 1 { error.lo } else { error.hi };
    let end = (end.0.max(1) as usize - 1).min(rest.len());
    let before = rest.get(..end).unwrap_or(rest).trim_end();
    let brackets = Brackets::read(&parser.input_mut().iter.take(), before.len());
    rest = match (brackets.open, brackets.closed) {
      // The brackets around the error are no part of the expression.
      (Some(start), _) => &before[..start],
      // The expression before an operator without an operand, e.g. in `h () ||`.
      (None, Some((_, end))) if end < rest.trim_end().len() => &before[..end],
      (None, Some((start, _))) => &before[..start],
      (None, None) => return 0,
    }
    .trim_end();
  }
  text.len()
}

/// The last brackets in a text.
struct Brackets {
  /// The start of the innermost ones that do not end.
  open: Option<usize>,
  closed: Option<(usize, usize)>,
}

impl Brackets {
  /// Reads the tokens before an error. Strings, templates and regular expressions can also have brackets in them.
  fn read(tokens: &[Captured], end: usize) -> Self {
    let mut open: Vec<(usize, Token)> = vec![];
    let mut closed = None;
    for token in tokens {
      let (start, token_end) = (token.span().lo.0 as usize - 1, token.span().hi.0 as usize - 1);
      if token_end > end {
        break;
      }
      match token.token() {
        token @ (Token::LBrace | Token::LBracket | Token::LParen | Token::TemplateHead) => open.push((start, token)),
        Token::NoSubstitutionTemplateLiteral => closed = Some((start, token_end)),
        Token::RBrace => drop(open.pop_if(|(_, token)| *token == Token::LBrace)),
        Token::RBracket | Token::RParen | Token::TemplateTail => {
          closed = open.pop().map(|(start, _)| (start, token_end)).or(closed);
        }
        _ => {}
      }
    }
    Self {
      open: open
        .iter()
        .rfind(|(_, token)| *token != Token::LBrace)
        .map(|(start, _)| *start),
      closed,
    }
  }
}

/// The classic factories in effect.
pub(super) struct Factories {
  factory: Factory,
  fragment: Factory,
}

/// The directives of the file with the factories in effect, or none after reporting an invalid directive.
pub(super) fn read_factories(
  module: &Module,
  comments: &SingleThreadedComments,
  runtime: &super::JsxRuntime,
  top_level: Mark,
) -> anyhow::Result<Option<(JsxDirectives, Factories)>> {
  let options = runtime.classic().cloned().unwrap_or_default();
  let option = |name: &str, value: &str| {
    let factory = Factory::parse(value).filter(|factory| !factory.syntax.unsupported);
    factory.ok_or_else(|| {
      anyhow::anyhow!(
        "Invalid JSX {name} option. Expected a complete JavaScript expression without assignments, '++', '--', 'delete', function bodies, classes, regular expressions, spread arguments of import() and options of import.source(). Declare a function in the source and use its name instead."
      )
    })
  };
  let mut factories = [
    option("factory", &options.factory)?,
    option("fragmentFactory", &options.fragment_factory)?,
  ];
  // Program comments (e.g. after a shebang) and the first item with directives count, even if that item is later erased.
  let read = |span: Span| comments.with_leading(span.lo, |comments| read_directives(comments, top_level));
  let mut program = JsxDirectives::default();
  if module.body.first().map(Spanned::span_lo) != Some(module.span.lo) {
    let Some(directives) = read(module.span) else {
      return Ok(None);
    };
    program = directives;
  }
  let mut first = JsxDirectives::default();
  for item in &module.body {
    let Some(directives) = read(item.span()) else {
      return Ok(None);
    };
    if directives != JsxDirectives::default() {
      first = directives;
      break;
    }
  }
  let directives = JsxDirectives {
    runtime: first.runtime.or(program.runtime),
    import_source: first.import_source.or(program.import_source),
    pragma: first.pragma.or(program.pragma),
    pragma_frag: first.pragma_frag.or(program.pragma_frag),
  };
  for (factory, directive) in factories.iter_mut().zip([&directives.pragma, &directives.pragma_frag]) {
    if let Some(expr) = directive {
      *factory = Factory::new((**expr).clone(), name_text(expr));
    }
  }
  let [factory, fragment] = factories;
  Ok(Some((directives, Factories { factory, fragment })))
}

fn name_text(expr: &Expr) -> String {
  match expr {
    Expr::Ident(id) => id.sym.to_string(),
    Expr::Member(MemberExpr {
      obj,
      prop: MemberProp::Ident(name),
      ..
    }) => format!("{}.{}", name_text(obj), name.sym),
    Expr::Lit(_) => "null".into(),
    Expr::This(_) => "this".into(),
    _ => "import.meta".into(),
  }
}

impl Factories {
  /// The expressions that the transform inserts. They get their scopes and positions from each element.
  pub fn insert_into(&self, directives: &mut JsxDirectives) {
    let copy = |factory: &Factory| {
      let mut expr = factory.expr.clone();
      expr.visit_mut_with(&mut ClearSpans);
      Some(Lrc::new(expr))
    };
    directives.pragma = copy(&self.factory);
    directives.pragma_frag = copy(&self.fragment);
  }

  pub fn is_restricted(&self) -> bool {
    self.factory.is_restricted() || self.fragment.is_restricted()
  }
}

struct TopLevel(Mark);

impl VisitMut for TopLevel {
  fn visit_mut_ident(&mut self, id: &mut Ident) {
    id.ctxt = SyntaxContext::empty().apply_mark(self.0);
  }
}

struct ClearSpans;

impl VisitMut for ClearSpans {
  fn visit_mut_span(&mut self, span: &mut Span) {
    *span = DUMMY_SP;
  }
}

pub(super) fn has_use_strict<'a>(stmts: impl IntoIterator<Item = &'a Stmt>) -> bool {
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
  strict: bool,
  /// Whether `yield` is not a name outside of strict mode.
  yield_reserved: bool,
}

/// Marks the call of each element, because decorators lose the positions of their arguments.
pub(super) struct MarkCalls<'a>(pub &'a mut JsxSyntax);

impl VisitMut for MarkCalls<'_> {
  fn visit_mut_call_expr(&mut self, call: &mut CallExpr) {
    if let Some(&is_fragment) = self.0.elements.get(&call.span) {
      call.ctxt = SyntaxContext::empty().apply_mark(Mark::new());
      self.0.calls.insert(call.ctxt, (call.span, is_fragment));
    }
    call.visit_mut_children_with(self);
  }
}

/// Checks the generated references of the final program. Type erasure, namespaces, enums and decorators have removed or moved the elements by then.
struct GeneratedReferences<'a> {
  /// The calls of the elements, and whether each is a fragment.
  calls: &'a HashMap<SyntaxContext, (Span, bool)>,
  factories: Option<&'a Factories>,
  /// The names `arguments` in tags.
  arguments: &'a HashSet<Span>,
  module: bool,
  context: Context,
  /// The element and the factory that contain the current expression.
  factory: Option<(Span, &'a Factory, &'static str)>,
  privates: Vec<Atom>,
  /// The first invalid element in the source.
  invalid: Option<(Span, String)>,
}

/// Reports the first element where the generated code would not be valid JavaScript.
pub(super) fn check_references(program: &Program, syntax: &JsxSyntax, factories: Option<&Factories>, module: bool) {
  let factories = factories.filter(|factories| factories.is_restricted());
  if factories.is_none() && syntax.arguments.is_empty() {
    return;
  }
  let strict = module
    || match program {
      Program::Module(module) => has_use_strict(module.body.iter().map_while(ModuleItem::as_stmt)),
      Program::Script(script) => has_use_strict(&script.body),
    };
  let mut references = GeneratedReferences {
    calls: &syntax.calls,
    factories,
    arguments: &syntax.arguments,
    module,
    context: Context {
      arguments: true,
      awaits: module,
      await_reserved: module,
      strict,
      yield_reserved: false,
    },
    factory: None,
    privates: vec![],
    invalid: None,
  };
  program.visit_with(&mut references);
  if let Some((span, message)) = references.invalid {
    report(span, &message);
  }
}

impl<'a> GeneratedReferences<'a> {
  fn add_invalid(&mut self, span: Span, message: String) {
    if self.invalid.as_ref().is_none_or(|(first, _)| span.lo < first.lo) {
      self.invalid = Some((span, message));
    }
  }

  fn check(&mut self, valid: bool) {
    if let Some((span, factory, kind)) = self.factory
      && !valid
    {
      let text = &factory.text;
      self.add_invalid(
        span,
        format!("JSX {kind} '{text}' is not a valid JavaScript expression here"),
      );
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

  fn visit_factory(&mut self, span: Span, factory: &'a Factory, kind: &'static str, expr: &Expr) {
    self.factory = Some((span, factory, kind));
    self.check(!(factory.syntax.sloppy && self.context.strict));
    expr.visit_with(self);
    self.factory = None;
  }

  fn with_context(&mut self, context: Context, visit: impl FnOnce(&mut Self)) {
    let parent = std::mem::replace(&mut self.context, context);
    visit(self);
    self.context = parent;
  }
}

impl Visit for GeneratedReferences<'_> {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    // The parameters follow the rules of the code around the function.
    let mut context = Context {
      awaits: false,
      await_reserved: self.context.await_reserved || self.context.awaits || arrow.is_async,
      ..self.context
    };
    if let ArrowFunctionBody::FunctionBody(body) = &*arrow.body {
      context.strict |= has_use_strict(&body.stmts);
    }
    self.with_context(context, |this| arrow.params.visit_with(this));
    // The restriction of a static block or of parameters does not apply to the body.
    context.await_reserved = self.module;
    context.awaits = arrow.is_async;
    context.yield_reserved = false;
    self.with_context(context, |this| arrow.body.visit_with(this));
  }

  fn visit_auto_accessor(&mut self, accessor: &AutoAccessor) {
    accessor.decorators.visit_with(self);
    accessor.key.visit_with(self);
    self.initializer(&accessor.value, accessor.is_static);
  }

  fn visit_await_expr(&mut self, expr: &AwaitExpr) {
    self.check(self.context.awaits);
    expr.visit_children_with(self);
  }

  fn visit_call_expr(&mut self, call: &CallExpr) {
    if let (Some(factories), Some(&(span, is_fragment))) = (self.factories, self.calls.get(&call.ctxt))
      && let Callee::Expr(callee) = &call.callee
    {
      self.visit_factory(span, &factories.factory, "factory", callee);
      let mut args = &call.args[..];
      if let [fragment, rest @ ..] = args
        && is_fragment
      {
        self.visit_factory(span, &factories.fragment, "fragment factory", &fragment.expr);
        args = rest;
      }
      args.visit_with(self);
    } else {
      call.visit_children_with(self);
    }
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
      strict: self.context.strict || function.body.as_ref().is_some_and(|body| has_use_strict(&body.stmts)),
      yield_reserved: function.is_generator,
      ..Default::default()
    };
    // A parameter of an async function cannot await.
    self.with_context(context, |this| function.params.visit_with(this));
    context.await_reserved = self.module;
    context.awaits = function.is_async;
    self.with_context(context, |this| function.body.visit_with(this));
  }

  fn visit_ident(&mut self, id: &Ident) {
    let context = &self.context;
    if self.factory.is_some() {
      let valid = match id.sym.as_str() {
        "arguments" => context.arguments,
        "await" => !context.awaits && !context.await_reserved,
        "yield" => !context.strict && !context.yield_reserved,
        _ => !context.strict || !id.is_reserved_in_strict_mode(true),
      };
      self.check(valid);
    } else if id.sym == "arguments" && !context.arguments {
      // Decorators lose the positions of their arguments.
      let span = if id.span.is_dummy() {
        self.arguments.iter().min_by_key(|span| span.lo)
      } else {
        self.arguments.get(&id.span)
      };
      if let Some(span) = span {
        self.add_invalid(*span, "Invalid JSX component identifier 'arguments'".into());
      }
    }
  }

  fn visit_private_name(&mut self, name: &PrivateName) {
    self.check(self.privates.contains(&name.name));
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
  /// The names `arguments` in tags such as `<arguments.X/>`.
  pub arguments: HashSet<Span>,
  pub calls: HashMap<SyntaxContext, (Span, bool)>,
  /// The elements, and whether each is a fragment. SWC gives their calls the same spans.
  pub elements: HashMap<Span, bool>,
  pub automatic: bool,
  pub development: bool,
  pub has_jsx: bool,
  pub precompile: bool,
  /// The attributes whose names are no identifiers in an object literal: `__proto__` and names such as `a:b`.
  pub special_attrs: HashSet<Span>,
}

impl VisitMut for JsxSyntax {
  fn visit_mut_jsx_element(&mut self, element: &mut JSXElement) {
    self.elements.insert(element.span, false);
    element.visit_mut_children_with(self);
  }

  fn visit_mut_jsx_fragment(&mut self, fragment: &mut JSXFragment) {
    self.has_jsx = true;
    self.elements.insert(fragment.span, true);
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
              if id.sym == "arguments" {
                self.arguments.insert(id.span);
              }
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
            // The object starts at the dots, so that it does not take the comments of its source.
            let span = s.dot3_token.shrink_to_lo();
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
          // The automatic transform would drop the position of a name such as `a:b`, but not the one of an identifier.
          if let JSXAttrName::JSXNamespacedName(name) = &attr.name
            && self.automatic
            && !self.precompile
          {
            let text = format!("{}:{}", name.ns.sym, name.name.sym);
            self.special_attrs.insert(name.span);
            attr.name = JSXAttrName::Ident(IdentName::new(text.into(), name.span));
            continue;
          }
          let JSXAttrName::Ident(id) = &attr.name else { continue };
          if id.sym == "__proto__" && !self.precompile {
            self.special_attrs.insert(id.span);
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
pub(super) struct SpecialAttributes<'a>(pub &'a HashSet<Span>);

impl VisitMut for SpecialAttributes<'_> {
  fn visit_mut_prop_name(&mut self, name: &mut PropName) {
    if let PropName::Ident(id) = name
      && self.0.contains(&id.span)
    {
      let span = id.span;
      let text = Str::from(id.sym.clone());
      *name = if id.sym == "__proto__" {
        let expr = Box::new(text.into());
        PropName::Computed(ComputedPropName { span, expr })
      } else {
        PropName::Str(Str { span, ..text })
      };
    } else {
      name.visit_mut_children_with(self);
    }
  }
}
