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

//! Checks that the final program is valid JavaScript, where neither the
//! parser nor the transforms do.
//!
//! The parser recovers from some errors, and does not know others. Types are
//! gone here, so that a name in one is no error, and the program has the
//! strictness of the output. An import of the JSX runtime turns a script into
//! an ES module, whose rules then apply to all of its code.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::{BytePos, Span, Spanned};
use swc_ecma_ast::*;
use swc_ecma_parser::error::SyntaxError;
use swc_ecma_utils::find_pat_ids;
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use super::jsx::has_use_strict;
use crate::diagnostics::{DiagnosticKind, ParseDiagnostic, ParseDiagnosticsError, span_to_range};
use crate::emit_literals::is_bare_base;
use crate::parse::ParsedSourceInner;

/// Fails if no JavaScript engine accepts the program. `loads_runtime` tells that the source is a script, and only the
/// JSX runtime can turn it into a module. Returns whether a base class needs parentheses that SWC does not print.
pub(super) fn check(
  program: &Program,
  source: &ParsedSourceInner,
  loads_runtime: bool,
) -> Result<bool, ParseDiagnosticsError> {
  // The parser drops a parameter such as `...a` in `(...a, b) => 1`, so only its error tells about it.
  let is_misplaced = |error: &&ParseDiagnostic| {
    matches!(error.kind(), DiagnosticKind::Syntax(SyntaxError::TS1014))
      && !is_in_signature(&source.program, BytePos(error.range().start as u32 + 1))
  };
  if let Some(error) = source.diagnostics.iter().find(is_misplaced) {
    return Err(ParseDiagnosticsError(vec![error.clone()]));
  }
  let mut syntax = Syntax::new(program);
  program.visit_with(&mut syntax);
  if syntax.has_await {
    for id in std::mem::take(&mut syntax.await_names) {
      syntax.reserved_name(&id);
    }
  }
  let is_module = syntax.is_module;
  let Some((span, error)) = syntax.errors.into_iter().min_by_key(|(span, _)| span.lo) else {
    return Ok(syntax.has_bare_base);
  };
  let kind = match error {
    Invalid::Expression => {
      // The parser reported why it recovered.
      let start = span_to_range(span).start;
      let known = source.diagnostics.iter().filter(|known| known.range().start >= start);
      if let Some(known) = known.min_by_key(|known| known.range().start) {
        return Err(ParseDiagnosticsError(vec![known.clone()]));
      }
      DiagnosticKind::Syntax(SyntaxError::TS1109)
    }
    Invalid::Syntax(message) => DiagnosticKind::Invalid(message.into()),
    Invalid::InModule(feature) if loads_runtime => DiagnosticKind::ScriptOnly {
      feature,
      // Without an import, the runtime is loaded with `await import()`.
      is_module,
    },
    Invalid::InModule(feature) => DiagnosticKind::Invalid(format!("{feature} is not allowed in an ES module").into()),
    Invalid::InStrictMode(feature) => {
      DiagnosticKind::Invalid(format!("{feature} is not allowed in strict mode").into())
    }
  };
  let error = ParseDiagnostic::new(kind, span_to_range(span), &source.specifier, &source.text);
  Err(ParseDiagnosticsError(vec![if span.is_dummy() {
    error.without_location()
  } else {
    error
  }]))
}

/// Whether a position belongs to a type or a function without a body, which have no code.
fn is_in_signature(program: &Program, position: BytePos) -> bool {
  let mut signatures = Signatures {
    position,
    is_found: false,
  };
  program.visit_with(&mut signatures);
  signatures.is_found
}

struct Signatures {
  position: BytePos,
  is_found: bool,
}

impl Signatures {
  fn add(&mut self, span: Span) {
    self.is_found |= span.lo <= self.position && self.position < span.hi;
  }
}

impl Visit for Signatures {
  fn visit_constructor(&mut self, constructor: &Constructor) {
    if constructor.body.is_none() {
      self.add(constructor.span);
    }
    constructor.visit_children_with(self);
  }

  fn visit_function(&mut self, function: &Function) {
    if function.body.is_none() {
      self.add(function.span);
    }
    function.visit_children_with(self);
  }

  fn visit_ts_type(&mut self, ty: &TsType) {
    self.add(ty.span());
    ty.visit_children_with(self);
  }

  fn visit_ts_type_element(&mut self, element: &TsTypeElement) {
    self.add(element.span());
    element.visit_children_with(self);
  }
}

/// Whether a call of `import()` has the arguments that engines accept. `import.source()` takes no options.
pub(super) fn has_import_arguments(import: &Import, args: &[ExprOrSpread]) -> bool {
  let count = if import.phase == ImportPhase::Source { 1 } else { 2 };
  (1..=count).contains(&args.len()) && args.iter().all(|arg| arg.spread.is_none())
}

/// Whether a string has an escape sequence that strict mode forbids: `\1`, `\8` or `\0` before a digit.
pub(super) fn has_legacy_escape(raw: &str) -> bool {
  let mut chars = raw.chars().peekable();
  while let Some(c) = chars.next() {
    if c == '\\'
      && match chars.next() {
        Some('0') => chars.peek().is_some_and(char::is_ascii_digit),
        Some(c) => c.is_ascii_digit(),
        None => false,
      }
    {
      return true;
    }
  }
  false
}

enum Invalid {
  /// A missing expression, e.g. in `!()`.
  Expression,
  InModule(String),
  InStrictMode(String),
  Syntax(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Strictness {
  /// All code of an ES module.
  Module,
  Sloppy,
  /// The code of a class, or after a directive.
  Strict,
}

/// Whether `await` is a name at a position.
#[derive(Clone, Copy, PartialEq)]
enum AwaitName {
  Allowed,
  Reserved,
  /// Only if nothing awaits at the top level, which needs an async function around the output.
  TopLevel,
}

#[derive(Clone, Copy)]
struct Context {
  await_name: AwaitName,
  /// Whether the function awaits or yields here. Its parameters do neither.
  can_await: bool,
  can_yield: bool,
  can_break: bool,
  can_continue: bool,
  can_return: bool,
  /// Fields and static blocks have no `arguments`.
  has_arguments: bool,
  has_new_target: bool,
  /// Whether `yield` is not a name outside of strict mode.
  in_generator: bool,
  strictness: Strictness,
  /// Whether `super()` and `super.x` are possible.
  super_call: bool,
  super_member: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Declaration {
  /// The parameter of `catch (e)`, which `var` can repeat.
  CatchParameter,
  /// A function in a block, which another one can repeat outside of strict mode.
  Function,
  Lexical,
  /// A function at the top level of a module, which a script could repeat.
  ModuleFunction,
  /// Also a parameter and a function of the scope of a function.
  Var,
}

#[derive(Default)]
struct Scope {
  is_function: bool,
  names: HashMap<Atom, Declaration>,
}

struct Syntax {
  /// The names `await` that are only invalid if something awaits at the top level.
  await_names: Vec<Ident>,
  context: Context,
  errors: Vec<(Span, Invalid)>,
  has_await: bool,
  /// Whether a class has a base class such as `() => {}`, which needs parentheses.
  has_bare_base: bool,
  is_module: bool,
  /// The labels around the current position in the same function, and whether each of them belongs to a loop.
  labels: Vec<(Atom, bool)>,
  /// The private names of the classes around the current position.
  privates: Vec<HashSet<Atom>>,
  scopes: Vec<Scope>,
}

impl Syntax {
  fn new(program: &Program) -> Self {
    let (is_module, is_strict) = match program {
      Program::Module(module) => (
        module.body.iter().any(ModuleItem::is_module_decl),
        has_use_strict(module.body.iter().map_while(ModuleItem::as_stmt)),
      ),
      Program::Script(script) => (false, has_use_strict(&script.body)),
    };
    let (await_name, strictness) = match (is_module, is_strict) {
      (true, _) => (AwaitName::Reserved, Strictness::Module),
      (false, true) => (AwaitName::TopLevel, Strictness::Strict),
      (false, false) => (AwaitName::TopLevel, Strictness::Sloppy),
    };
    Self {
      await_names: vec![],
      // A script can also be the body of a function, or of an async one.
      context: Context {
        await_name,
        can_await: true,
        can_yield: false,
        can_break: false,
        can_continue: false,
        can_return: !is_module,
        has_arguments: true,
        has_new_target: !is_module,
        in_generator: false,
        strictness,
        super_call: false,
        super_member: false,
      },
      errors: vec![],
      has_await: false,
      has_bare_base: false,
      is_module,
      labels: vec![],
      privates: vec![],
      scopes: vec![Scope {
        // The functions of a module are lexical declarations.
        is_function: !is_module,
        ..Default::default()
      }],
    }
  }

  fn add(&mut self, span: Span, message: impl Into<String>) {
    self.errors.push((span, Invalid::Syntax(message.into())));
  }

  /// Something that only sloppy code can do.
  fn sloppy(&mut self, span: Span, feature: impl Into<String>) {
    match self.context.strictness {
      Strictness::Module => self.errors.push((span, Invalid::InModule(feature.into()))),
      Strictness::Sloppy => {}
      Strictness::Strict => self.errors.push((span, Invalid::InStrictMode(feature.into()))),
    }
  }

  fn reserved_name(&mut self, id: &Ident) {
    let feature = format!("The name '{}'", id.sym);
    self.errors.push((id.span, Invalid::InModule(feature)));
  }

  /// A declared or assigned name.
  fn target(&mut self, id: &Ident) {
    if matches!(id.sym.as_str(), "arguments" | "eval") {
      self.sloppy(id.span, format!("Another value for '{}'", id.sym));
    }
  }

  fn target_expr(&mut self, expr: &Expr) {
    if let Expr::Ident(id) = expr.unwrap_parens() {
      self.target(id);
    }
  }

  fn declare(&mut self, id: &Ident, declaration: Declaration) {
    use Declaration::{CatchParameter, Function, ModuleFunction, Var};
    let mut is_valid = true;
    let mut is_sloppy = false;
    // A variable belongs to the function, but no block around it can have a lexical declaration of its name.
    for scope in self.scopes.iter_mut().rev() {
      let known = scope.names.get(&id.sym).copied();
      match (known, declaration) {
        (None, _) => drop(scope.names.insert(id.sym.clone(), declaration)),
        (Some(Var | CatchParameter), Var) => {}
        (Some(Function), Function) | (Some(ModuleFunction | Var), ModuleFunction) | (Some(ModuleFunction), Var) => {
          is_sloppy = true;
        }
        _ => is_valid = false,
      }
      if declaration != Var || scope.is_function {
        break;
      }
    }
    if !is_valid {
      self.add(id.span, format!("Identifier '{}' has already been declared", id.sym));
    } else if is_sloppy {
      self.sloppy(id.span, format!("Another declaration of '{}'", id.sym));
    }
  }

  fn declare_pat(&mut self, pat: &Pat, declaration: Declaration) {
    if let Pat::Ident(id) = pat {
      self.declare(id, declaration);
    } else {
      for id in find_pat_ids::<_, Ident>(pat) {
        self.declare(&id, declaration);
      }
    }
  }

  fn with_context(&mut self, context: Context, visit: impl FnOnce(&mut Self)) {
    let parent = std::mem::replace(&mut self.context, context);
    visit(self);
    self.context = parent;
  }

  fn with_scope(&mut self, is_function: bool, visit: impl FnOnce(&mut Self)) {
    self.scopes.push(Scope {
      is_function,
      ..Default::default()
    });
    visit(self);
    self.scopes.pop();
  }

  /// A function has a scope with its parameters and the declarations of its body.
  fn function(&mut self, context: Context, params: Vec<&Pat>, is_unique: bool, stmts: &[Stmt]) {
    self.function_with_params(context, context, params, is_unique, |this| stmts.visit_with(this));
  }

  /// The parameters of an arrow function follow the rules for names of the code around it.
  fn function_with_params(
    &mut self,
    context: Context,
    param_context: Context,
    params: Vec<&Pat>,
    is_unique: bool,
    visit_body: impl FnOnce(&mut Self),
  ) {
    let is_unique = is_unique || !params.iter().all(|pat| pat.is_ident());
    let labels = std::mem::take(&mut self.labels);
    let param_context = Context {
      can_await: false,
      can_yield: false,
      ..param_context
    };
    let last = params.len().saturating_sub(1);
    self.with_scope(true, |this| {
      this.with_context(param_context, |this| {
        for (index, pat) in params.into_iter().enumerate() {
          if let Pat::Rest(rest) = pat
            && (index != last || rest.arg.is_assign())
          {
            this.add(
              pat.span(),
              "A rest parameter must be the last one and has no default value",
            );
          }
          for id in find_pat_ids::<_, Ident>(pat) {
            let is_new = this.scopes.last_mut().is_some_and(|scope| {
              let known = scope.names.insert(id.sym.clone(), Declaration::Var);
              known.is_none()
            });
            if !is_new && is_unique {
              this.add(id.span, format!("Another parameter has the name '{}'", id.sym));
            } else if !is_new {
              this.sloppy(id.span, format!("Another parameter '{}'", id.sym));
            }
          }
          pat.visit_with(this);
        }
      });
      this.with_context(context, visit_body);
    });
    self.labels = labels;
  }

  /// The rules of a function that has nothing from the code around it but its strictness and its names.
  fn function_context(&self, is_async: bool, is_generator: bool, strictness: Strictness) -> Context {
    Context {
      await_name: self.await_name(is_async),
      can_await: is_async,
      can_yield: is_generator,
      can_break: false,
      can_continue: false,
      can_return: true,
      has_arguments: true,
      has_new_target: true,
      in_generator: is_generator,
      strictness,
      super_call: false,
      super_member: false,
    }
  }

  fn strictness_of(&self, stmts: &[Stmt]) -> Strictness {
    match self.context.strictness {
      Strictness::Sloppy if has_use_strict(stmts) => Strictness::Strict,
      strictness => strictness,
    }
  }

  fn plain_function(&mut self, function: &Function, is_method: bool) {
    function.decorators.visit_with(self);
    let stmts = function.body.as_ref().map_or(&[][..], |body| &body.stmts);
    let context = Context {
      super_member: is_method,
      ..self.function_context(function.is_async, function.is_generator, self.strictness_of(stmts))
    };
    let params = function.params.iter().map(|param| &param.pat).collect();
    self.function(context, params, is_method, stmts);
  }

  /// The directives of a function also apply to its name. The code around a declaration and the function itself tell
  /// whether an expression can have a name such as `await`.
  fn named_function(&mut self, id: &Ident, function: &Function, context: Context) {
    let stmts = function.body.as_ref().map_or(&[][..], |body| &body.stmts);
    let context = Context {
      strictness: self.strictness_of(stmts),
      ..context
    };
    self.with_context(context, |this| {
      this.target(id);
      id.visit_with(this);
    });
    self.plain_function(function, false);
  }

  /// Something at this position waits.
  fn awaits(&mut self, span: Span) {
    if !self.context.can_await {
      self.add(span, "'await' is not possible here");
    }
    self.has_await |= self.context.await_name == AwaitName::TopLevel;
  }

  /// The rule for `await` in a function.
  fn await_name(&self, is_async: bool) -> AwaitName {
    if is_async || self.is_module {
      AwaitName::Reserved
    } else {
      AwaitName::Allowed
    }
  }

  /// All code of a class is strict, including its name.
  fn class_context(&self) -> Context {
    let strictness = match self.context.strictness {
      Strictness::Sloppy => Strictness::Strict,
      strictness => strictness,
    };
    Context {
      strictness,
      ..self.context
    }
  }

  fn class_name(&mut self, id: &Ident) {
    self.with_context(self.class_context(), |this| {
      this.target(id);
      id.visit_with(this);
    });
  }

  /// The value of a field runs like a method.
  fn initializer(&mut self, value: &Option<Box<Expr>>) {
    let context = Context {
      has_arguments: false,
      super_member: true,
      ..self.function_context(false, false, self.context.strictness)
    };
    self.with_context(context, |this| this.with_scope(true, |this| value.visit_with(this)));
  }

  /// A loop, a branch or a label takes a statement, such as `var`, but no declaration, and no labeled one either.
  fn single_statement(&mut self, stmt: &Stmt) {
    if let Stmt::Decl(decl) = unlabeled(stmt)
      && !decl.as_var().is_some_and(|var| var.kind == VarDeclKind::Var)
    {
      self.add(decl.span(), "A declaration needs a block here");
    }
  }

  fn loop_body(&mut self, stmt: &Stmt) {
    self.single_statement(stmt);
    let context = Context {
      can_break: true,
      can_continue: true,
      ..self.context
    };
    self.with_context(context, |this| stmt.visit_with(this));
  }

  /// The private names that a class declares. Only a getter and a setter can share one.
  fn private_names(&mut self, class: &Class) -> HashSet<Atom> {
    let mut names: HashMap<&Atom, (MethodKind, bool)> = HashMap::new();
    for member in &class.body {
      let (name, kind, is_static) = match member {
        ClassMember::AutoAccessor(AutoAccessor {
          key: Key::Private(name),
          is_static,
          ..
        }) => (name, MethodKind::Method, *is_static),
        ClassMember::PrivateMethod(method) => (&method.key, method.kind, method.is_static),
        ClassMember::PrivateProp(prop) => (&prop.key, MethodKind::Method, prop.is_static),
        _ => continue,
      };
      let is_pair = |known: MethodKind| {
        matches!(
          (known, kind),
          (MethodKind::Getter, MethodKind::Setter) | (MethodKind::Setter, MethodKind::Getter)
        )
      };
      if let Some((known, known_static)) = names.insert(&name.name, (kind, is_static)) {
        if !is_pair(known) || known_static != is_static {
          self.add(
            name.span,
            format!("Private name '#{}' has already been declared", name.name),
          );
        }
        // Nothing can follow a pair.
        names.insert(&name.name, (MethodKind::Method, is_static));
      }
    }
    names.into_keys().cloned().collect()
  }

  /// The names that a member of a class cannot have. `is_method` excludes fields.
  fn member_name(&mut self, key: &PropName, is_static: bool, is_method: bool) {
    let has_name = |name: &str| match key {
      PropName::Ident(id) => id.sym == name,
      PropName::Str(value) => value.value == name,
      _ => false,
    };
    if has_name("constructor") && !(is_static && is_method) {
      // The parser reads an ordinary constructor as one.
      self.add(
        key.span(),
        if is_method {
          "A constructor cannot be a getter, a setter, a generator or an async function"
        } else {
          "A class cannot have a field with the name 'constructor'"
        },
      );
    }
    if is_static && has_name("prototype") {
      self.add(
        key.span(),
        "A class cannot have a static member with the name 'prototype'",
      );
    }
  }
}

impl Visit for Syntax {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    let stmts = match &*arrow.body {
      ArrowFunctionBody::Expr(_) => &[][..],
      ArrowFunctionBody::FunctionBody(body) => &body.stmts,
    };
    let context = Context {
      await_name: self.await_name(arrow.is_async),
      can_await: arrow.is_async,
      can_yield: false,
      can_break: false,
      can_continue: false,
      can_return: true,
      in_generator: false,
      strictness: self.strictness_of(stmts),
      ..self.context
    };
    let param_context = Context {
      await_name: if arrow.is_async {
        AwaitName::Reserved
      } else {
        self.context.await_name
      },
      in_generator: self.context.in_generator,
      ..context
    };
    let params = arrow.params.iter().collect();
    self.function_with_params(context, param_context, params, true, |this| match &*arrow.body {
      ArrowFunctionBody::Expr(expr) => expr.visit_with(this),
      ArrowFunctionBody::FunctionBody(body) => body.stmts.visit_with(this),
    });
  }

  fn visit_assign_pat_prop(&mut self, prop: &AssignPatProp) {
    self.target(&prop.key);
    prop.visit_children_with(self);
  }

  fn visit_auto_accessor(&mut self, accessor: &AutoAccessor) {
    accessor.decorators.visit_with(self);
    if let Key::Public(key) = &accessor.key {
      self.member_name(key, accessor.is_static, false);
      key.visit_with(self);
    }
    self.initializer(&accessor.value);
  }

  fn visit_await_expr(&mut self, expr: &AwaitExpr) {
    self.awaits(expr.span);
    expr.visit_children_with(self);
  }

  fn visit_binding_ident(&mut self, id: &BindingIdent) {
    self.target(id);
    id.visit_children_with(self);
  }

  fn visit_block_stmt(&mut self, block: &BlockStmt) {
    self.with_scope(false, |this| block.visit_children_with(this));
  }

  fn visit_call_expr(&mut self, call: &CallExpr) {
    match &call.callee {
      Callee::Import(import) if !has_import_arguments(import, &call.args) => {
        let span = call
          .args
          .iter()
          .find(|arg| arg.spread.is_some())
          .map_or(call.span, Spanned::span);
        let message = match import.phase {
          ImportPhase::Source => "import.source() takes one argument and no import attributes",
          _ => "import() takes one or two arguments, and none of them can be a spread element",
        };
        self.add(span, message);
      }
      Callee::Super(callee) if !self.context.super_call => {
        self.add(
          callee.span,
          "super() is only possible in the constructor of a derived class",
        );
      }
      _ => {}
    }
    call.visit_children_with(self);
  }

  fn visit_break_stmt(&mut self, stmt: &BreakStmt) {
    let is_valid = match &stmt.label {
      Some(label) => self.labels.iter().any(|(known, _)| *known == label.sym),
      None => self.context.can_break,
    };
    if !is_valid {
      self.add(stmt.span, "A 'break' statement has nothing to leave here");
    }
  }

  fn visit_catch_clause(&mut self, clause: &CatchClause) {
    self.with_scope(false, |this| {
      if let Some(pat) = &clause.param {
        let declaration = if pat.is_ident() {
          Declaration::CatchParameter
        } else {
          Declaration::Lexical
        };
        this.declare_pat(pat, declaration);
        pat.visit_with(this);
      }
      clause.body.stmts.visit_with(this);
    });
  }

  fn visit_class(&mut self, class: &Class) {
    class.decorators.visit_with(self);
    self.has_bare_base |= class.super_class.as_deref().is_some_and(is_bare_base);
    self.with_context(self.class_context(), |this| {
      class.super_class.visit_with(this);
      let names = this.private_names(class);
      this.privates.push(names);
      for member in &class.body {
        if let ClassMember::Constructor(constructor) = member {
          let stmts = constructor.body.as_ref().map_or(&[][..], |body| &body.stmts);
          let context = Context {
            super_call: class.super_class.is_some(),
            super_member: true,
            ..this.function_context(false, false, this.context.strictness)
          };
          let params = constructor.params.iter().filter_map(|param| match param {
            ParamOrTsParamProp::Param(param) => Some(&param.pat),
            ParamOrTsParamProp::TsParamProp(_) => None,
          });
          this.function(context, params.collect(), true, stmts);
        } else {
          member.visit_with(this);
        }
      }
      this.privates.pop();
    });
  }

  fn visit_class_decl(&mut self, class: &ClassDecl) {
    self.declare(&class.ident, Declaration::Lexical);
    self.class_name(&class.ident);
    class.class.visit_with(self);
  }

  fn visit_class_expr(&mut self, class: &ClassExpr) {
    class.ident.iter().for_each(|id| self.class_name(id));
    class.class.visit_with(self);
  }

  fn visit_class_method(&mut self, method: &ClassMethod) {
    self.member_name(&method.key, method.is_static, true);
    method.key.visit_with(self);
    self.plain_function(&method.function, true);
  }

  fn visit_class_prop(&mut self, prop: &ClassProp) {
    prop.decorators.visit_with(self);
    self.member_name(&prop.key, prop.is_static, false);
    prop.key.visit_with(self);
    self.initializer(&prop.value);
  }

  fn visit_continue_stmt(&mut self, stmt: &ContinueStmt) {
    let is_valid = match &stmt.label {
      Some(label) => self
        .labels
        .iter()
        .any(|(known, is_loop)| *known == label.sym && *is_loop),
      None => self.context.can_continue,
    };
    if !is_valid {
      self.add(stmt.span, "A 'continue' statement needs a loop around it");
    }
  }

  fn visit_do_while_stmt(&mut self, stmt: &DoWhileStmt) {
    self.loop_body(&stmt.body);
    stmt.test.visit_with(self);
  }

  fn visit_export_default_decl(&mut self, export: &ExportDefaultDecl) {
    match &export.decl {
      DefaultDecl::Class(ClassExpr { ident: Some(id), .. }) | DefaultDecl::Fn(FnExpr { ident: Some(id), .. }) => {
        self.declare(id, Declaration::Lexical);
      }
      _ => {}
    }
    export.visit_children_with(self);
  }

  fn visit_fn_decl(&mut self, function: &FnDecl) {
    let is_function_scope = self.scopes.last().is_some_and(|scope| scope.is_function);
    let declaration = if is_function_scope {
      Declaration::Var
    } else if self.scopes.len() == 1 {
      Declaration::ModuleFunction
    } else if function.function.is_async || function.function.is_generator {
      Declaration::Lexical
    } else {
      Declaration::Function
    };
    self.declare(&function.ident, declaration);
    self.named_function(&function.ident, &function.function, self.context);
  }

  fn visit_fn_expr(&mut self, function: &FnExpr) {
    let Some(id) = &function.ident else {
      return self.plain_function(&function.function, false);
    };
    // The name is only visible in the function.
    let context = Context {
      await_name: self.await_name(function.function.is_async),
      in_generator: function.function.is_generator,
      ..self.context
    };
    self.named_function(id, &function.function, context);
  }

  fn visit_for_in_stmt(&mut self, stmt: &ForInStmt) {
    if let ForHead::VarDecl(var) = &stmt.left
      && let Some(decl) = var.decls.iter().find(|decl| decl.init.is_some())
    {
      let feature = "An initial value in a for-in loop";
      if decl.name.is_ident() {
        self.sloppy(decl.init.span(), feature);
      } else {
        self.add(decl.init.span(), format!("{feature} is not allowed after a pattern"));
      }
    }
    self.with_scope(false, |this| {
      stmt.left.visit_with(this);
      stmt.right.visit_with(this);
      this.loop_body(&stmt.body);
    });
  }

  fn visit_for_of_stmt(&mut self, stmt: &ForOfStmt) {
    if stmt.is_await {
      self.awaits(stmt.span);
    }
    self.with_scope(false, |this| {
      stmt.left.visit_with(this);
      stmt.right.visit_with(this);
      this.loop_body(&stmt.body);
    });
  }

  fn visit_for_stmt(&mut self, stmt: &ForStmt) {
    self.with_scope(false, |this| {
      stmt.init.visit_with(this);
      stmt.test.visit_with(this);
      stmt.update.visit_with(this);
      this.loop_body(&stmt.body);
    });
  }

  fn visit_getter_prop(&mut self, getter: &GetterProp) {
    getter.key.visit_with(self);
    self.plain_function(&getter.function, true);
  }

  fn visit_ident(&mut self, id: &Ident) {
    match id.sym.as_str() {
      "arguments" if !self.context.has_arguments => self.add(id.span, "A field and a static block have no 'arguments'"),
      "await" => match self.context.await_name {
        AwaitName::Allowed => {}
        AwaitName::Reserved if self.is_module => self.reserved_name(id),
        AwaitName::Reserved => self.add(id.span, "The name 'await' is not allowed here"),
        AwaitName::TopLevel => self.await_names.push(id.clone()),
      },
      "yield" if self.context.in_generator => self.add(id.span, "The name 'yield' is not allowed here"),
      "implements" | "interface" | "let" | "package" | "private" | "protected" | "public" | "static" | "yield" => {
        self.sloppy(id.span, format!("The name '{}'", id.sym));
      }
      // Only an escape sequence can turn a keyword into a name.
      _ if id.is_reserved() => self.add(id.span, format!("The keyword '{}' cannot be a name", id.sym)),
      _ => {}
    }
  }

  fn visit_if_stmt(&mut self, stmt: &IfStmt) {
    stmt.test.visit_with(self);
    for branch in std::iter::once(&stmt.cons).chain(&stmt.alt) {
      match &**branch {
        Stmt::Decl(Decl::Fn(function)) if !function.function.is_async && !function.function.is_generator => {
          self.sloppy(function.ident.span, "A function without a block around it");
        }
        branch => self.single_statement(branch),
      }
      // `if (a) function f() {}` has a block of its own.
      self.with_scope(false, |this| branch.visit_with(this));
    }
  }

  fn visit_import_decl(&mut self, import: &ImportDecl) {
    for specifier in &import.specifiers {
      let id = specifier.local();
      self.target(id);
      self.declare(id, Declaration::Lexical);
      id.visit_with(self);
    }
  }

  /// The parser recovers from a missing expression.
  fn visit_invalid(&mut self, invalid: &swc_ecma_ast::Invalid) {
    self.errors.push((invalid.span, Invalid::Expression));
  }

  /// The name of an element is a string or was already checked.
  fn visit_jsx_element_name(&mut self, _: &JSXElementName) {}

  fn visit_labeled_stmt(&mut self, stmt: &LabeledStmt) {
    match &*stmt.body {
      Stmt::Decl(Decl::Fn(function)) if !function.function.is_async && !function.function.is_generator => {
        self.sloppy(function.ident.span, "A label of a function");
      }
      Stmt::Labeled(_) => {}
      body => self.single_statement(body),
    }
    let label = &stmt.label;
    if self.labels.iter().any(|(known, _)| *known == label.sym) {
      self.add(label.span, format!("Label '{}' has already been declared", label.sym));
    }
    let is_loop = matches!(
      unlabeled(&stmt.body),
      Stmt::DoWhile(_) | Stmt::For(_) | Stmt::ForIn(_) | Stmt::ForOf(_) | Stmt::While(_)
    );
    self.labels.push((label.sym.clone(), is_loop));
    label.visit_with(self);
    stmt.body.visit_with(self);
    self.labels.pop();
  }

  fn visit_meta_prop_expr(&mut self, expr: &MetaPropExpr) {
    if expr.kind == MetaPropKind::NewTarget && !self.context.has_new_target {
      let feature = "'new.target' outside of a function";
      self.errors.push((expr.span, Invalid::InModule(feature.into())));
    }
  }

  fn visit_method_prop(&mut self, method: &MethodProp) {
    method.key.visit_with(self);
    self.plain_function(&method.function, true);
  }

  /// Any word can be the name of an export.
  fn visit_named_export(&mut self, export: &NamedExport) {
    for specifier in &export.specifiers {
      if let ExportSpecifier::Named(ExportNamedSpecifier {
        orig: ModuleExportName::Ident(id),
        ..
      }) = specifier
        && export.src.is_none()
      {
        id.visit_with(self);
      }
    }
  }

  fn visit_number(&mut self, number: &Number) {
    if let Some(raw) = &number.raw
      && raw.len() > 1
      && raw.starts_with('0')
      && raw[1..].starts_with(|c: char| c.is_ascii_digit())
    {
      self.sloppy(number.span, "A number with a leading zero");
    }
  }

  fn visit_object_lit(&mut self, object: &ObjectLit) {
    let mut has_prototype = false;
    for prop in &object.props {
      let PropOrSpread::Prop(prop) = prop else { continue };
      match &**prop {
        Prop::Assign(assign) => self.add(
          assign.span,
          "A shorthand property can only have a default value in a destructuring pattern",
        ),
        Prop::KeyValue(pair) if is_prototype(&pair.key) && std::mem::replace(&mut has_prototype, true) => {
          self.add(pair.key.span(), "An object literal can only have one '__proto__' field");
        }
        _ => {}
      }
    }
    object.visit_children_with(self);
  }

  fn visit_pat(&mut self, pat: &Pat) {
    if let Pat::Expr(expr) = pat {
      self.target_expr(expr);
    }
    pat.visit_children_with(self);
  }

  fn visit_private_method(&mut self, method: &PrivateMethod) {
    self.plain_function(&method.function, true);
  }

  fn visit_private_name(&mut self, name: &PrivateName) {
    if !self.privates.iter().any(|names| names.contains(&name.name)) {
      self.add(
        name.span,
        format!("Private name '#{}' must be declared in an enclosing class", name.name),
      );
    }
  }

  fn visit_private_prop(&mut self, prop: &PrivateProp) {
    prop.decorators.visit_with(self);
    self.initializer(&prop.value);
  }

  fn visit_return_stmt(&mut self, stmt: &ReturnStmt) {
    if !self.context.can_return {
      let feature = "A 'return' statement outside of a function";
      if self.context.has_new_target {
        self.add(stmt.span, "A static block has no 'return' statement");
      } else {
        self.errors.push((stmt.span, Invalid::InModule(feature.into())));
      }
    }
    stmt.visit_children_with(self);
  }

  fn visit_setter_prop(&mut self, setter: &SetterProp) {
    setter.key.visit_with(self);
    self.plain_function(&setter.function, true);
  }

  fn visit_static_block(&mut self, block: &StaticBlock) {
    let context = Context {
      await_name: AwaitName::Reserved,
      can_return: false,
      has_arguments: false,
      super_member: true,
      ..self.function_context(false, false, self.context.strictness)
    };
    self.function(context, vec![], true, &block.body.stmts);
  }

  fn visit_str(&mut self, value: &Str) {
    if value.raw.as_ref().is_some_and(|raw| has_legacy_escape(raw)) {
      self.sloppy(value.span, "An octal escape sequence, \\8 or \\9");
    }
  }

  fn visit_super_prop_expr(&mut self, member: &SuperPropExpr) {
    if !self.context.super_member {
      self.add(member.obj.span, "'super' is only possible in a method");
    }
    member.visit_children_with(self);
  }

  fn visit_switch_stmt(&mut self, stmt: &SwitchStmt) {
    stmt.discriminant.visit_with(self);
    for case in &stmt.cases {
      if let Some(using) = case.cons.iter().find_map(|stmt| stmt.as_decl()?.as_using()) {
        self.add(using.span, "A 'using' declaration needs a block here");
      }
    }
    let context = Context {
      can_break: true,
      ..self.context
    };
    self.with_context(context, |this| {
      this.with_scope(false, |this| stmt.cases.visit_with(this))
    });
  }

  fn visit_tpl(&mut self, template: &Tpl) {
    // Only a tag can receive an invalid escape sequence.
    if let Some(quasi) = template.quasis.iter().find(|quasi| has_legacy_escape(&quasi.raw)) {
      self.add(
        quasi.span,
        "A template cannot have an octal escape sequence, \\8 or \\9",
      );
    }
    template.visit_children_with(self);
  }

  fn visit_tagged_tpl(&mut self, template: &TaggedTpl) {
    template.tag.visit_with(self);
    template.tpl.exprs.visit_with(self);
  }

  fn visit_unary_expr(&mut self, unary: &UnaryExpr) {
    if unary.op == UnaryOp::Delete {
      let arg = unary.arg.unwrap_parens();
      let member = match arg {
        Expr::Member(member) => Some(member),
        Expr::OptChain(chain) => chain.base.as_member(),
        _ => None,
      };
      if arg.is_ident() {
        self.sloppy(unary.span, "Deleting a variable");
      } else if member.is_some_and(|member| member.prop.is_private_name()) {
        self.add(unary.span, "A private member cannot be deleted");
      }
    }
    unary.visit_children_with(self);
  }

  fn visit_update_expr(&mut self, update: &UpdateExpr) {
    self.target_expr(&update.arg);
    update.visit_children_with(self);
  }

  fn visit_using_decl(&mut self, using: &UsingDecl) {
    if using.is_await {
      self.awaits(using.span);
    }
    for decl in &using.decls {
      self.declare_pat(&decl.name, Declaration::Lexical);
    }
    using.visit_children_with(self);
  }

  fn visit_var_decl(&mut self, var: &VarDecl) {
    let declaration = if var.kind == VarDeclKind::Var {
      Declaration::Var
    } else {
      Declaration::Lexical
    };
    for decl in &var.decls {
      self.declare_pat(&decl.name, declaration);
      if declaration == Declaration::Lexical
        && let Some(id) = find_pat_ids::<_, Ident>(&decl.name).iter().find(|id| id.sym == "let")
      {
        self.add(id.span, "'let' and 'const' cannot declare the name 'let'");
      }
    }
    var.visit_children_with(self);
  }

  fn visit_while_stmt(&mut self, stmt: &WhileStmt) {
    stmt.test.visit_with(self);
    self.loop_body(&stmt.body);
  }

  fn visit_with_stmt(&mut self, stmt: &WithStmt) {
    self.sloppy(stmt.span, "A 'with' statement");
    self.single_statement(&stmt.body);
    stmt.visit_children_with(self);
  }

  fn visit_yield_expr(&mut self, expr: &YieldExpr) {
    if !self.context.can_yield {
      self.add(expr.span, "'yield' is not possible here");
    }
    expr.visit_children_with(self);
  }
}

/// The statement after all of its labels.
fn unlabeled(mut stmt: &Stmt) -> &Stmt {
  while let Stmt::Labeled(labeled) = stmt {
    stmt = &labeled.body;
  }
  stmt
}

/// Whether a key such as `__proto__: value` sets the prototype.
pub(super) fn is_prototype(key: &PropName) -> bool {
  match key {
    PropName::Ident(id) => id.sym == "__proto__",
    PropName::Str(value) => value.value == "__proto__",
    _ => false,
  }
}
