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
use std::sync::Arc;

use anyhow::Result;
use swc_atoms::Atom;
use swc_common::comments::{Comment, SingleThreadedComments};
use swc_common::errors::HANDLER;
use swc_common::sync::Lrc;
use swc_common::{BytePos, SourceMap, Span, SyntaxContext};
use swc_ecma_ast::{
  AssignPat, AssignTarget, ComputedPropName, Decl, ExportDecl, Expr, FunctionBody, ImportDecl, ImportPhase,
  KeyValueProp, Lit, Module, ModuleDecl, ModuleItem, ParenExpr, Pat, Program, Prop, PropName, SimpleAssignTarget, Stmt,
  Str, TsImportEqualsDecl, TsModuleRef,
};
use swc_ecma_transforms_base::fixer::fixer;
use swc_ecma_transforms_base::helpers::{HELPERS, Helpers, inject_helpers};
use swc_ecma_transforms_react as react;
use swc_ecma_transforms_typescript::typescript;
use swc_ecma_utils::is_maybe_branch_directive;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type, visit_mut_pass};

use super::key_annotations::KeyAnnotations;
use super::output_syntax::{LetParens, Output};
use super::static_awaits::StaticAwaits;
use super::{
  DecoratorsTranspileOption, JsxRuntime, ModuleKind, TranspileOptions, cjs, jsx_precompile, var_decl_imports,
};
use crate::decorators::{AccessorNames, AmbientDecorators, DecoratorChecks};
use crate::diagnostics::{ParseDiagnosticsError, TransformDiagnostics};
use crate::emit::{EmitOptions, EmittedSourceText, emit};
use crate::emit_comments::{annotated_positions, place_annotations};
use crate::emit_literals::{BaseClassParens, prepare_for_emit};
use crate::parse::{Marks, ParsedSourceInner};
use crate::{MediaType, ParsedSource};

impl ParsedSource {
  /// Transpiles the file to JavaScript.
  ///
  /// Auto selects CommonJS for `.cjs` and `.cts`, and for `.ts` and `.tsx` with a surviving external import assignment or export assignment. Declaration files have no executable body.
  ///
  /// ES output rejects assignments that survive TypeScript elision. CommonJS rejects surviving ES value declarations and module-only expressions. Parser and transform errors include the source location.
  pub fn transpile(&self, options: &TranspileOptions, emit_options: &EmitOptions) -> Result<EmittedSourceText> {
    self.transpile_with(options, emit_options, false)
  }

  /// `keep_names` tells that each `await` is what it seems to be. The remaining names are errors if they are invalid.
  fn transpile_with(
    &self,
    options: &TranspileOptions,
    emit_options: &EmitOptions,
    keep_names: bool,
  ) -> Result<EmittedSourceText> {
    let source = &*self.0;
    let mut options = options.clone();
    if !source.media_type.is_jsx() {
      options.jsx = None;
    }
    // Even an unused JavaScript import links and initializes the module.
    if !source.media_type.is_typed() {
      options.verbatim_module_syntax = true;
    }
    let source_map = crate::source_map_for(&source.specifier, &source.text);
    let source_comments = if emit_options.remove_comments || source.media_type.is_declaration() {
      vec![]
    } else {
      source.comments.for_emit_vec()
    };
    let annotations = annotated_positions(&source.text, &source_comments);
    let run = || -> Result<_> {
      // The output of a declaration file is empty, and so are its comments.
      let comments = if source.media_type.is_declaration() {
        SingleThreadedComments::default()
      } else {
        source.comments.for_emit()
      };
      let diagnostics = TransformDiagnostics::default();
      let output = source.with_marks(|marks| {
        HANDLER.set(&diagnostics.handler(), || {
          HELPERS.set(&Helpers::new(false), || {
            run_passes(
              source,
              &options,
              &source_map,
              &comments,
              &annotations,
              marks,
              keep_names,
            )
          })
        })
      })?;
      let Some(mut output) = output else {
        return Ok(None);
      };
      diagnostics.check(&source_map, &source.text)?;
      let repairs = super::output_syntax::check(&output, source)?;
      if repairs.base_classes {
        output.program.visit_mut_with(&mut BaseClassParens);
      }
      if repairs.static_awaits {
        let mut awaits = StaticAwaits::new(&output.program);
        output.program.visit_mut_with(&mut awaits);
      }
      if repairs.variables {
        output.program.visit_mut_with(&mut LetParens);
      }
      Ok(Some((output.program, comments)))
    };
    let (program, comments) = match run()? {
      Some(output) => output,
      // Only the passes find out whether the output of a script loads something, so that `await (x)` waits.
      None => {
        return match source.with_top_level_await() {
          Some(source) => ParsedSource(Arc::new(source)).transpile_with(&options, emit_options, true),
          None => self.transpile_with(&options, emit_options, true),
        };
      }
    };
    place_annotations(&source.program, &annotations, &program, &comments);
    emit(&program, &comments, &source_comments, &source_map, emit_options)
  }
}

/// Parse-mode compatibility also counts local aliases. Only an external
/// assignment or an export assignment selects CommonJS emission in Auto.
fn module_kind(options: &TranspileOptions, media_type: MediaType, module: &Module) -> ModuleKind {
  options.module_kind.unwrap_or_else(|| match media_type {
    MediaType::Cjs | MediaType::Cts => ModuleKind::Cjs,
    MediaType::TypeScript | MediaType::Tsx
      if module.body.iter().any(|item| match item {
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => {
          matches!(import.module_ref, TsModuleRef::TsExternalModuleRef(_))
        }
        ModuleItem::ModuleDecl(ModuleDecl::TsExportAssignment(_)) => true,
        _ => false,
      }) =>
    {
      ModuleKind::Cjs
    }
    _ => ModuleKind::Esm,
  })
}

/// Fails with the errors that the parser recovered from but that would
/// produce broken code. Some errors only count in modules.
fn check_parse_diagnostics(source: &ParsedSourceInner, module_kind: ModuleKind) -> Result<(), ParseDiagnosticsError> {
  let module_diagnostics = match module_kind {
    ModuleKind::Esm => source.module_diagnostics.as_slice(),
    ModuleKind::Cjs => &[],
  };
  let fatal: Vec<_> = source
    .diagnostics
    .iter()
    .chain(module_diagnostics)
    .filter(|diagnostic| diagnostic.is_fatal())
    .cloned()
    .collect();
  if fatal.is_empty() {
    Ok(())
  } else {
    Err(ParseDiagnosticsError(fatal))
  }
}

fn react_options(jsx: Option<&JsxRuntime>) -> react::Options {
  let automatic = jsx.and_then(JsxRuntime::automatic);
  #[allow(deprecated)]
  react::Options {
    // The directives hold the factories.
    pragma: None,
    pragma_frag: None,
    // Spread props with `Object.assign()` instead of a helper.
    use_builtins: Some(true),
    runtime: matches!(jsx, Some(JsxRuntime::Automatic(_))).then_some(react::Runtime::Automatic),
    development: automatic.map(|automatic| automatic.development),
    import_source: automatic
      .and_then(|automatic| automatic.import_source.as_deref())
      .map(Into::into),
    next: None,
    refresh: None,
    throw_if_namespace: Some(false),
    use_spread: None,
  }
}

/// Retain the source locations needed to repair namespace exports before
/// hygiene and directive boundaries after the fixer.
#[derive(Default)]
pub(super) struct TypeScriptSyntax {
  /// The body of each namespace and the number of its directives.
  pub blocks: HashMap<Span, usize>,
  /// The names of nested namespaces and enums.
  pub children: HashSet<Span>,
  /// The enums.
  pub enums: HashSet<Span>,
  pub properties: crate::symbols::NamespaceProperties,
  /// The enum members named `__proto__`.
  pub proto_members: HashSet<Span>,
  /// The names in the declarations and assignments of a namespace.
  pub writes: HashSet<Span>,
  directives: HashMap<Span, usize>,
  parenthesized_targets: HashSet<Span>,
  wrapped_class_targets: HashSet<Span>,
  in_namespace: bool,
  merged_types: HashSet<Span>,
}

impl TypeScriptSyntax {
  fn add_writes(&mut self, target: &impl VisitWith<WrittenNames>) {
    if self.in_namespace {
      let mut names = WrittenNames(vec![]);
      target.visit_with(&mut names);
      self.writes.extend(names.0);
    }
  }
}

/// The variables that an assignment or a pattern writes, without the ones that it reads.
struct WrittenNames(Vec<Span>);

impl Visit for WrittenNames {
  noop_visit_type!();

  fn visit_binding_ident(&mut self, id: &swc_ecma_ast::BindingIdent) {
    self.0.push(id.span);
  }

  fn visit_expr(&mut self, expr: &Expr) {
    if let Expr::Ident(id) = crate::type_only::value_expr(expr) {
      self.0.push(id.span);
    }
  }

  fn visit_assign_pat(&mut self, pat: &swc_ecma_ast::AssignPat) {
    pat.left.visit_with(self);
  }

  fn visit_assign_pat_prop(&mut self, prop: &swc_ecma_ast::AssignPatProp) {
    self.0.push(prop.key.span);
  }

  fn visit_member_expr(&mut self, _: &swc_ecma_ast::MemberExpr) {}

  fn visit_prop_name(&mut self, _: &swc_ecma_ast::PropName) {}
}

/// Only parentheses around the runtime target survive erasure of a type assertion.
fn has_target_parens(mut expr: &Expr, mut parens: bool) -> bool {
  loop {
    expr = match expr {
      Expr::Ident(_) => return parens,
      Expr::Paren(inner) => {
        parens = true;
        &inner.expr
      }
      Expr::TsNonNull(inner) => &inner.expr,
      Expr::TsAs(inner) => {
        parens = false;
        &inner.expr
      }
      Expr::TsTypeAssertion(inner) => {
        parens = false;
        &inner.expr
      }
      Expr::TsSatisfies(inner) => {
        parens = false;
        &inner.expr
      }
      _ => return false,
    };
  }
}

fn is_anonymous(expr: &Expr) -> bool {
  match crate::inference::skip_assertions(expr) {
    Expr::Arrow(_) => true,
    Expr::Fn(function) => function.ident.is_none(),
    Expr::Class(class) => class.ident.is_none(),
    _ => false,
  }
}

impl VisitMut for TypeScriptSyntax {
  noop_visit_mut_type!();

  fn visit_mut_assign_expr(&mut self, assign: &mut swc_ecma_ast::AssignExpr) {
    self.add_writes(&assign.left);
    // Parentheses on a runtime identifier can affect the inferred name of an anonymous function or class.
    let parenthesized = match &assign.left {
      AssignTarget::Simple(SimpleAssignTarget::Paren(target)) => has_target_parens(&target.expr, true),
      AssignTarget::Simple(SimpleAssignTarget::TsNonNull(target)) => has_target_parens(&target.expr, false),
      _ => false,
    };
    // Decorated classes only inherit a bare identifier, even when erasure removes all wrappers.
    if assign.left.as_ident().is_none()
      && matches!(crate::inference::skip_assertions(&assign.right), Expr::Class(class) if class.ident.is_none())
    {
      self.wrapped_class_targets.insert(assign.span);
    }
    if parenthesized && is_anonymous(&assign.right) {
      self.parenthesized_targets.insert(assign.span);
    }
    assign.visit_mut_children_with(self);
  }

  fn visit_mut_assign_pat(&mut self, pat: &mut AssignPat) {
    // Only assignment patterns can have an expression as their target, including in loop heads.
    if let Pat::Expr(target) = &*pat.left
      && has_target_parens(target, false)
      && is_anonymous(&pat.right)
    {
      self.parenthesized_targets.insert(pat.span);
    }
    pat.visit_mut_children_with(self);
  }

  fn visit_mut_export_decl(&mut self, export: &mut swc_ecma_ast::ExportDecl) {
    if self.in_namespace {
      match &export.decl {
        Decl::Class(class) => {
          self.writes.insert(class.ident.span);
        }
        Decl::Fn(function) => {
          self.writes.insert(function.ident.span);
        }
        Decl::TsEnum(enumeration) => {
          self.children.insert(enumeration.id.span);
        }
        Decl::TsModule(namespace) => {
          if let Some(id) = namespace.id.as_ident() {
            self.children.insert(id.span);
          }
        }
        Decl::Var(var) => var.decls.iter().for_each(|decl| self.add_writes(&decl.name)),
        _ => {}
      }
    }
    export.visit_mut_children_with(self);
  }

  fn visit_mut_for_head(&mut self, head: &mut swc_ecma_ast::ForHead) {
    if let swc_ecma_ast::ForHead::Pat(pat) = head {
      self.add_writes(pat);
    }
    head.visit_mut_children_with(self);
  }

  fn visit_mut_function_body(&mut self, body: &mut FunctionBody) {
    let count = body
      .stmts
      .iter()
      .take_while(|stmt| is_maybe_branch_directive(stmt))
      .count();
    if body.stmts[count..].iter().any(|stmt| matches!(stmt, Stmt::Expr(_))) {
      self.directives.insert(body.span, count);
    }
    body.visit_mut_children_with(self);
  }

  fn visit_mut_ts_enum_decl(&mut self, enumeration: &mut swc_ecma_ast::TsEnumDecl) {
    self.enums.insert(enumeration.span);
    enumeration.visit_mut_children_with(self);
  }

  fn visit_mut_ts_enum_member(&mut self, member: &mut swc_ecma_ast::TsEnumMember) {
    use swc_ecma_ast::TsEnumMemberId;
    if match &member.id {
      TsEnumMemberId::Ident(id) => id.sym == "__proto__",
      TsEnumMemberId::Str(s) => s.value == "__proto__",
    } {
      self.proto_members.insert(member.span);
    }
    member.visit_mut_children_with(self);
  }

  fn visit_mut_ts_import_equals_decl(&mut self, alias: &mut TsImportEqualsDecl) {
    if alias.is_export {
      self.writes.insert(alias.id.span);
    }
  }

  fn visit_mut_ts_module_block(&mut self, block: &mut swc_ecma_ast::TsModuleBlock) {
    let count = var_decl_imports::count_directives(&block.body);
    if block.body[count..]
      .iter()
      .any(|item| matches!(item, ModuleItem::Stmt(Stmt::Expr(_))))
    {
      self.directives.insert(block.span, count);
    }
    // Wait until import analysis has seen references used only by the overlapping type declarations.
    if !self.merged_types.is_empty() {
      block.body.retain_mut(|item| match item {
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(alias)) if self.merged_types.contains(&alias.id.span) => {
          // A public alias still instantiates its parent, even when its target is erased.
          if !alias.is_export {
            return false;
          }
          *item = Stmt::Empty(swc_ecma_ast::EmptyStmt { span: alias.span }).into();
          true
        }
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => match &export.decl {
          Decl::TsInterface(interface) => !self.merged_types.contains(&interface.id.span),
          Decl::TsTypeAlias(alias) => !self.merged_types.contains(&alias.id.span),
          Decl::TsModule(namespace) => !namespace
            .id
            .as_ident()
            .is_some_and(|id| self.merged_types.contains(&id.span)),
          _ => true,
        },
        _ => true,
      });
    }
    // A standalone semicolon instantiates a TypeScript namespace. SWC discards empty statements when deciding whether to emit its initializer.
    if let Some(index) = block
      .body
      .iter()
      .position(|item| matches!(item, ModuleItem::Stmt(Stmt::Empty(_))))
      && !block
        .body
        .iter()
        .any(|item| !matches!(item, ModuleItem::Stmt(Stmt::Empty(_))) && crate::type_only::instantiates_namespace(item))
    {
      let span = swc_common::Spanned::span(&block.body[index]);
      block.body[index] = Stmt::Block(swc_ecma_ast::BlockStmt {
        span,
        ..Default::default()
      })
      .into();
    }
    self.blocks.insert(block.span, count);
    let parent = std::mem::replace(&mut self.in_namespace, true);
    block.visit_mut_children_with(self);
    self.in_namespace = parent;
  }

  fn visit_mut_ts_namespace_body(&mut self, body: &mut swc_ecma_ast::TsNamespaceBody) {
    use swc_ecma_ast::{TsModuleBlock, TsNamespaceBody};
    if let TsNamespaceBody::TsNamespaceDecl(child) = body
      && self.merged_types.contains(&child.id.span)
    {
      *body = TsNamespaceBody::TsModuleBlock(TsModuleBlock {
        span: child.span,
        body: vec![],
      });
    } else {
      body.visit_mut_children_with(self);
    }
  }

  fn visit_mut_ts_namespace_decl(&mut self, decl: &mut swc_ecma_ast::TsNamespaceDecl) {
    self.blocks.insert(decl.span, 0);
    self.children.insert(decl.id.span);
    decl.visit_mut_children_with(self);
  }

  fn visit_mut_update_expr(&mut self, update: &mut swc_ecma_ast::UpdateExpr) {
    self.add_writes(&update.arg);
    update.visit_mut_children_with(self);
  }
}

/// SWC can redirect a value alias to the global scope and erase its initializer when the namespace also declares a type with the static member's name. Restore the lexical alias references before checking liveness.
struct AliasReferences {
  aliases: HashMap<Atom, SyntaxContext>,
  unresolved: SyntaxContext,
}

impl VisitMut for AliasReferences {
  fn visit_mut_ident(&mut self, id: &mut swc_ecma_ast::Ident) {
    if id.ctxt == self.unresolved
      && let Some(&ctxt) = self.aliases.get(&id.sym)
    {
      id.ctxt = ctxt;
    }
  }

  fn visit_mut_module_items(&mut self, items: &mut Vec<ModuleItem>) {
    let mut previous = vec![];
    for item in items.iter() {
      if let ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(alias)) = item
        && !alias.is_type_only
      {
        let name = alias.id.sym.clone();
        let old = self.aliases.insert(name.clone(), alias.id.ctxt);
        previous.push((name, old));
      }
    }
    items.visit_mut_children_with(self);
    for (name, old) in previous.into_iter().rev() {
      if let Some(ctxt) = old {
        self.aliases.insert(name, ctxt);
      } else {
        self.aliases.remove(&name);
      }
    }
  }
}

/// `{ __proto__ }` defines a property. With another name for the variable, `{ __proto__: name }` would set the prototype.
struct PrototypeShorthands;

impl PrototypeShorthands {
  /// Whether a text can have the name, which can also have escape sequences.
  fn is_possible(text: &str) -> bool {
    text.contains("__proto__") || text.contains('\\')
  }
}

impl VisitMut for PrototypeShorthands {
  noop_visit_mut_type!();

  fn visit_mut_prop(&mut self, prop: &mut Prop) {
    prop.visit_mut_children_with(self);
    if let Prop::Shorthand(id) = prop
      && id.sym == "__proto__"
    {
      *prop = Prop::KeyValue(KeyValueProp {
        key: PropName::Computed(ComputedPropName {
          span: id.span,
          expr: Box::new(Str::from(id.sym.clone()).into()),
        }),
        value: Box::new(id.clone().into()),
      });
    }
  }
}

struct RestoreSyntax {
  directives: HashMap<Span, usize>,
  parenthesized_targets: HashSet<Span>,
}

impl VisitMut for RestoreSyntax {
  fn visit_mut_assign_expr(&mut self, assign: &mut swc_ecma_ast::AssignExpr) {
    assign.visit_mut_children_with(self);
    if self.parenthesized_targets.contains(&assign.span)
      && let AssignTarget::Simple(SimpleAssignTarget::Ident(id)) = &assign.left
    {
      assign.left = SimpleAssignTarget::Paren(ParenExpr {
        span: id.span,
        expr: Box::new(Expr::Ident(id.id.clone())),
      })
      .into();
    }
  }

  fn visit_mut_assign_pat(&mut self, pat: &mut AssignPat) {
    pat.visit_mut_children_with(self);
    if self.parenthesized_targets.contains(&pat.span) {
      let id = match &*pat.left {
        Pat::Ident(id) => &id.id,
        Pat::Expr(expr) if let Expr::Ident(id) = &**expr => id,
        _ => return,
      };
      *pat.left = Pat::Expr(Box::new(Expr::Paren(ParenExpr {
        span: id.span,
        expr: Box::new(Expr::Ident(id.clone())),
      })));
    }
  }

  fn visit_mut_function_body(&mut self, body: &mut FunctionBody) {
    if let Some(&count) = self.directives.get(&body.span) {
      var_decl_imports::guard_directive(body.stmts.get_mut(count));
    }
    body.visit_mut_children_with(self);
  }
}

fn has_module_declaration(program: &Program) -> bool {
  matches!(program, Program::Module(module) if module.body.iter().any(ModuleItem::is_module_decl))
}

fn into_module(program: Program) -> Module {
  match program {
    Program::Module(module) => module,
    Program::Script(script) => Module {
      span: script.span,
      body: script.body.into_iter().map(ModuleItem::Stmt).collect(),
      shebang: script.shebang,
    },
  }
}

/// Returns nothing if the output of a script can await at the top level, and the script uses the name `await` there,
/// unless `keep_names` is set.
fn run_passes(
  source: &ParsedSourceInner,
  options: &TranspileOptions,
  source_map: &Lrc<SourceMap>,
  comments: &SingleThreadedComments,
  annotations: &[(&Comment, Option<BytePos>)],
  marks: &Marks,
  keep_names: bool,
) -> Result<Option<Output>> {
  let mut program = (*source.program).clone();
  if PrototypeShorthands::is_possible(&source.text) {
    program.visit_mut_with(&mut PrototypeShorthands);
  }
  let script = program.is_script();
  // An unexported internal alias alone does not make a script an external TypeScript module.
  // Classify the original program before any pass can add or remove a module declaration.
  let has_global_names = script
    || program.as_module().is_some_and(|module| {
      module.body.iter().all(|item| match item {
        ModuleItem::Stmt(_) => true,
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(alias)) => {
          !alias.is_export && alias.module_ref.is_ts_entity_name()
        }
        _ => false,
      }) && !super::output_syntax::has_import_meta(&program)
    });
  let global = has_global_names && !source.is_forced_module;
  if !source.scope_analysis && options.jsx.is_none() && !source.media_type.is_declaration() {
    marks.resolve(&mut program);
  }
  let mut module = into_module(program);
  // SWC also stores a script with an alias such as `import K = N.k` as a module.
  let is_script = !module.body.iter().any(super::block_functions::is_es_declaration);
  if source.media_type.is_declaration() {
    check_parse_diagnostics(source, options.module_kind.unwrap_or(ModuleKind::Esm))?;
    module.body.clear();
    module.shebang = None;
    return Ok(Some(Output::new(Program::Module(module))));
  }
  let jsx = options.jsx.as_ref();
  let directives = var_decl_imports::count_directives(&module.body);
  let mut jsx_directives = None;
  let mut factories = None;
  if let Some(runtime) = jsx {
    // The diagnostic carries the span of the comment.
    let Some((directives, classic)) = super::jsx::read_factories(&module, comments, runtime, marks.top_level)? else {
      return Ok(Some(Output::new(Program::Module(module))));
    };
    jsx_directives = Some(directives);
    factories = Some(classic);
  }
  // Honor the same file override during import analysis and emission.
  let classic = JsxRuntime::Classic(Default::default());
  let jsx = match (jsx, jsx_directives.as_ref().and_then(|d| d.runtime)) {
    (Some(JsxRuntime::Precompile(_)), Some(react::Runtime::Classic)) => Some(&classic),
    _ => jsx,
  };
  let react_options = react_options(jsx);
  // The classic runtime of a file directive also adds the debug information of the development options.
  let mut jsx_syntax = super::jsx::JsxSyntax {
    development: react_options.development == Some(true),
    ..Default::default()
  };
  let jsx_map = if jsx_syntax.development {
    crate::emit::js_line_map(source_map)
  } else {
    source_map.clone()
  };
  let automatic = jsx_directives.as_ref().and_then(|d| d.runtime).map_or_else(
    || jsx.is_some_and(|jsx| jsx.automatic().is_some()),
    |runtime| runtime == react::Runtime::Automatic,
  );
  if jsx.is_some() && (!source.scope_analysis || !automatic) {
    // Resolve classic calls like any other expression, including a factory or fragment shadowed at a JSX site. Keep script scope rules for non-strict block functions.
    let mut program = if script {
      Program::Script(swc_ecma_ast::Script {
        span: module.span,
        body: module.body.into_iter().map(|item| item.stmt().unwrap()).collect(),
        shebang: module.shebang,
      })
    } else {
      Program::Module(module)
    };
    if !automatic {
      if let (Some(directives), Some(factories)) = (&mut jsx_directives, &factories) {
        factories.insert_into(directives);
      }
      program.visit_mut_with(&mut jsx_syntax);
      program.mutate(react::react(
        jsx_map.clone(),
        Some(comments),
        react_options.clone(),
        jsx_directives.clone(),
        marks.top_level,
        marks.unresolved,
      ));
      program.visit_mut_with(&mut super::jsx::ClearContexts);
      if factories.as_ref().is_some_and(super::jsx::Factories::is_restricted) {
        program.visit_mut_with(&mut super::jsx::MarkCalls(&mut jsx_syntax));
      }
    }
    marks.resolve(&mut program);
    module = into_module(program);
  }
  let unresolved = SyntaxContext::empty().apply_mark(marks.unresolved);
  let scope = crate::symbols::ProgramScope { global, unresolved };
  let block_functions = super::block_functions::BlockFunctions::find(&module, unresolved);
  let mut host_names = super::names::HostNames::new(unresolved);
  if options.var_decl_imports
    || source.media_type.is_typed()
    || jsx.is_some()
    || options.decorators != DecoratorsTranspileOption::None
  {
    host_names.read(&module);
  }
  let legacy_decorators = match options.decorators {
    DecoratorsTranspileOption::LegacyTypeScript { emit_metadata } => Some(emit_metadata),
    _ => None,
  };
  let mut accessor_names = AccessorNames::default();
  if options.decorators != DecoratorsTranspileOption::None {
    let checks = DecoratorChecks::new(&module, legacy_decorators.is_some(), scope);
    for (span, message) in checks.errors {
      HANDLER.with(|handler| handler.struct_span_err(span, message).emit());
    }
    accessor_names = checks.accessor_names;
  }
  let key_annotations = KeyAnnotations::new(annotations, comments);
  let legacy_calls = legacy_decorators.map(|emit_metadata| {
    module.visit_mut_with(&mut AmbientDecorators::default());
    super::legacy_decorators::collect(&mut module, emit_metadata, &key_annotations, &accessor_names, scope)
  });
  let mut program = Program::Module(module);
  let module = program.as_mut_module().unwrap();
  let has_assignments = module.body.iter().any(|item| {
    matches!(
      item,
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(_) | ModuleDecl::TsExportAssignment(_))
    )
  });
  let has_namespace = module.body.iter().any(|item| {
    matches!(
      item,
      ModuleItem::Stmt(Stmt::Decl(Decl::TsModule(_)))
        | ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(ExportDecl {
          decl: Decl::TsModule(_),
          ..
        }))
    )
  });
  let needs_names = has_assignments || has_namespace || options.var_decl_imports;
  let crate::symbols::ResolvedNames {
    constants,
    types,
    type_exports,
    merged_types,
    properties,
    possible_aliases,
    possible_names,
    script_values,
  } = if needs_names || source.media_type.is_typed() {
    crate::symbols::resolve_names(module, scope, needs_names)
  } else {
    Default::default()
  };
  let enum_entries = super::enum_constants::inline_constants(module, &constants, &mut host_names, options, source)?;
  let script_aliases = has_assignments && scope.global;
  if script_aliases || !merged_types.is_empty() {
    module.visit_mut_with(&mut AliasReferences {
      aliases: Default::default(),
      unresolved,
    });
  }
  let type_uses = if (options.var_decl_imports || has_assignments) && !options.verbatim_module_syntax {
    let keeps_unused = options.var_decl_imports || scope.global;
    var_decl_imports::imports_to_remove(&module.body, &types, &script_values, keeps_unused)
  } else {
    Default::default()
  };
  let emptied = options.emptied_declarations();
  if has_assignments {
    cjs::filter_assignments(module, &types, &type_exports, &type_uses, emptied, source)?;
  }
  let kind = module_kind(options, source.media_type, module);
  check_parse_diagnostics(source, kind)?;
  // An explicitly empty re-export still evaluates its source. SWC can
  // otherwise erase it along with specifier lists emptied by type removal.
  let mut phase_imports = HashMap::new();
  for item in &mut module.body {
    match item {
      ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(export)) if !export.type_only && export.specifiers.is_empty() => {
        if let Some(src) = export.src.take() {
          *item = ModuleItem::ModuleDecl(ModuleDecl::Import(ImportDecl {
            span: export.span,
            src,
            with: export.with.take(),
            specifiers: vec![],
            type_only: false,
            phase: ImportPhase::Evaluation,
          }));
        }
      }
      ModuleItem::ModuleDecl(ModuleDecl::Import(import))
        if import.phase != ImportPhase::Evaluation && emptied.keep_imports =>
      {
        phase_imports.insert(import.span, import.specifiers.clone());
      }
      _ => {}
    }
  }
  let object = cjs::object_constructor(&host_names.names, unresolved);
  let early_aliases = if has_assignments || has_namespace {
    super::early_aliases::find(module, unresolved)
  } else {
    Default::default()
  };
  let mut descriptors = super::possible_aliases::Descriptors::new(&possible_aliases, &mut host_names.names);
  // The variables that tell whether the aliases in exports have a value.
  let mut owns = HashMap::new();
  if kind == ModuleKind::Cjs && !possible_names.is_empty() {
    for item in &module.body {
      let name = match item {
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) if import.is_export => &import.id.sym,
        ModuleItem::ModuleDecl(ModuleDecl::TsExportAssignment(export)) => match &*export.expr {
          Expr::Ident(id) => &id.sym,
          _ => continue,
        },
        _ => continue,
      };
      if let Some(alias) = possible_names.get(name).and_then(|span| possible_aliases.get(span)) {
        let own = descriptors.add(alias.source, &mut host_names.names);
        owns.insert(name.clone(), own);
      }
    }
  }
  // Internal aliases in a script have already passed value-use analysis. Lower them before
  // stripping an ambient namespace can discard its live library bindings.
  let mut references = if kind == ModuleKind::Cjs || script_aliases {
    cjs::lower_assignments(
      module,
      unresolved,
      &object,
      &owns,
      &constants,
      scope.global,
      &source.text,
    )
  } else {
    Default::default()
  };
  let variable_imports = options.var_decl_imports && kind == ModuleKind::Esm;
  let import_error = variable_imports.then(|| var_decl_imports::syntax_error(&host_names.names, unresolved));
  let mut exports = vec![];
  if let Some(error) = &import_error {
    let mut imports = var_decl_imports::ImportsToVarDecls {
      emptied,
      type_exports: &type_exports,
      error,
      exports,
      text: &source.text,
      type_uses,
      directives,
    };
    program.visit_mut_with(&mut imports);
    exports = imports.exports;
  }
  if !options.verbatim_module_syntax
    && program.as_module().is_some_and(|module| {
      module
        .body
        .iter()
        .any(|item| matches!(item, ModuleItem::ModuleDecl(ModuleDecl::Import(_))))
    })
  {
    program.mutate(visit_mut_pass(var_decl_imports::RemoveErasedMembers));
  }
  if !options.verbatim_module_syntax
    && let Program::Module(module) = &mut program
  {
    var_decl_imports::remove_shadowed_imports(module, emptied);
  }
  let mut syntax = TypeScriptSyntax {
    merged_types,
    properties,
    ..Default::default()
  };
  if source.media_type.is_typed() {
    program.visit_mut_with(&mut syntax);
  }
  let typescript_config = options.typescript_config(kind);
  if automatic {
    program.mutate(typescript::tsx(
      source_map.clone(),
      typescript_config,
      typescript::TsxConfig::from(&react_options),
      comments,
      jsx_directives.clone(),
      marks.unresolved,
      marks.top_level,
    ));
  } else {
    program.mutate(typescript::typescript(
      typescript_config,
      marks.unresolved,
      marks.top_level,
    ));
  }
  if !syntax.enums.is_empty() {
    let is_script = scope.global && options.module_kind != Some(ModuleKind::Esm);
    let observable_writes = super::enums::Definitions::find(&program, is_script);
    program.visit_mut_with(&mut super::enums::EnumObjects {
      enums: &syntax.enums,
      entries: enum_entries,
      observable_writes,
      unresolved,
    });
  }
  if !syntax.blocks.is_empty() {
    program.visit_mut_with(&mut super::namespace_members::NamespaceMembers::new(&syntax));
  }
  if !syntax.enums.is_empty() || !syntax.blocks.is_empty() {
    super::local_names::rename_parameters(&mut program, &syntax.blocks, host_names.numbered());
  }
  if kind == ModuleKind::Esm {
    // Only exports with a value are left now.
    super::output_syntax::check_exported_names(&program, exports);
  }
  if !early_aliases.is_empty() {
    program.visit_mut_with(&mut super::early_aliases::EarlyAliases(early_aliases));
  }
  if !possible_aliases.is_empty() {
    program.visit_mut_with(&mut super::possible_aliases::PossibleAliases {
      aliases: &possible_aliases,
      descriptors: &descriptors,
      object: &object,
      receiver: super::names::reserve(&mut host_names.names, "_object"),
      shared: vec![],
    });
  }
  // The output of a script can also run as one, unless the options ask for a module. Without its imports, a module runs
  // in an async function, which has its own strictness.
  let is_module = kind == ModuleKind::Esm && !options.var_decl_imports;
  let is_strict = is_module && (!is_script || options.module_kind.is_some());
  if options.decorators != DecoratorsTranspileOption::None {
    // The types are gone, so that everything before this point knows the original classes. The transform moves their
    // parts, where they could be valid.
    let (legacy_keys, helpers) = legacy_calls.unzip();
    if legacy_keys.is_none() {
      super::output_syntax::check_lowered_classes(&program, is_strict, source)?;
    }
    let settings = super::es_decorators::Settings {
      annotations: key_annotations,
      evaluated: host_names.evaluated().clone(),
      helpers: helpers.unwrap_or_default(),
      is_module: is_strict,
      wrapped_class_targets: std::mem::take(&mut syntax.wrapped_class_targets),
      legacy_keys,
      unresolved,
    };
    let class_names = super::es_decorators::transform(program.as_mut_module().unwrap(), settings);
    program.mutate(inject_helpers(marks.top_level));
    host_names.keep(class_names);
    host_names.protect_decorators(&mut program);
    host_names.protect_intrinsics(&mut program, is_strict);
  }
  // Whether the generated code compares the name of a function.
  let mut has_names = possible_aliases
    .values()
    .any(|alias| matches!(alias.built_in, Some(Lit::Str(_))));
  if !syntax.blocks.is_empty() || !syntax.proto_members.is_empty() {
    let exports = super::names::reserve(&mut host_names.names, "_exports");
    let mut exports = super::namespaces::NamespaceExports::new(&syntax, &object, exports);
    program.visit_mut_with(&mut exports);
    has_names |= exports.has_names;
  }
  // Neither import defer nor import source has a binding-free ES form.
  if !phase_imports.is_empty() && kind == ModuleKind::Esm {
    for item in &mut program.as_mut_module().unwrap().body {
      if let ModuleItem::ModuleDecl(ModuleDecl::Import(import)) = item
        && import.specifiers.is_empty()
        && let Some(bindings) = phase_imports.remove(&import.span)
      {
        import.specifiers = bindings;
      }
    }
  }
  if automatic {
    jsx_syntax.automatic = true;
    jsx_syntax.precompile = jsx.is_some_and(|jsx| jsx.precompile().is_some());
    program.visit_mut_with(&mut jsx_syntax);
    if !jsx_syntax.precompile && jsx_syntax.has_jsx {
      references.insert("require");
    }
  }
  if kind == ModuleKind::Cjs {
    program = Program::Script(cjs::to_commonjs_script(
      program.module().unwrap(),
      source,
      references,
      directives,
      !global,
      unresolved,
      &jsx_syntax.calls,
    )?);
  } else {
    if variable_imports {
      program.mutate(visit_mut_pass(var_decl_imports::StripExports { text: &source.text }));
      cjs::check_script_import_meta(program.as_module().unwrap(), source, &jsx_syntax.calls)?;
    }
    // Type erasure can expose a string even in ordinary output.
    var_decl_imports::guard_directive(
      program
        .as_mut_module()
        .unwrap()
        .body
        .get_mut(directives)
        .and_then(ModuleItem::as_mut_stmt),
    );
  }
  if let Some(jsx) = jsx.filter(|_| automatic) {
    let import_source = jsx_directives
      .as_ref()
      .and_then(|d| d.import_source.as_ref().map(ToString::to_string))
      .or_else(|| jsx.automatic().and_then(|a| a.import_source.clone()));
    if let Some(precompile) = jsx.precompile() {
      super::output_syntax::check_jsx_values(&program, is_strict, false, source)?;
      // The template does not show the spelling of a string any more, but its import gives all code strict mode.
      let strict_values = if kind == ModuleKind::Esm && !variable_imports && !is_strict {
        super::output_syntax::check_jsx_values(&program, false, true, source)
      } else {
        Ok(())
      };
      let mut pass = jsx_precompile::JsxPrecompile::new(
        import_source,
        precompile.skip_elements.clone(),
        precompile.dynamic_props.clone(),
        marks.unresolved,
        variable_imports,
      );
      program.visit_mut_with(&mut pass);
      if pass.loads_runtime {
        strict_values?;
        if let Program::Script(script) = &program {
          cjs::check_runtime_require(script, source)?;
        }
      }
    }
    program.mutate(react::react(
      jsx_map,
      Some(comments),
      react_options,
      jsx_directives,
      marks.top_level,
      marks.unresolved,
    ));
  }
  if !jsx_syntax.special_attrs.is_empty() {
    program.visit_mut_with(&mut super::jsx::SpecialAttributes(&jsx_syntax.special_attrs));
  }
  if jsx.is_some() || options.decorators != DecoratorsTranspileOption::None {
    host_names.rename_helpers(&mut program);
  }
  // The import of the JSX runtime turns a script into a module, or into the body of an async function.
  let loads_runtime = automatic && is_script && !source.is_forced_module && has_module_declaration(&program);
  if !keep_names
    && automatic
    && is_script
    && has_module_declaration(&program)
    && super::has_top_level_await_name(&source.program)
  {
    return Ok(None);
  }
  if jsx.is_some()
    && let Some(error) = &import_error
  {
    program.mutate(visit_mut_pass(var_decl_imports::ImportsToVarDecls {
      emptied,
      type_exports: &type_exports,
      error,
      exports: vec![],
      text: &source.text,
      type_uses: Default::default(),
      directives,
    }));
  }
  let factories = factories.as_ref().filter(|_| !automatic);
  super::jsx::check_references(&program, &jsx_syntax, factories, kind == ModuleKind::Esm);
  prepare_for_emit(&mut program, false, false, crate::parse::ES_VERSION)
    .map_err(|(_, message)| anyhow::anyhow!(message))?;
  block_functions.unite(&mut program);
  host_names.hide_globals(&mut program);
  program.mutate(fixer(Some(comments)));
  host_names.separate(&mut program);
  if has_names {
    super::namespaces::BuiltInNames::update(&mut program);
  }
  host_names.restore_globals(&mut program);
  // Restore observable parentheses and guard directives after stripping and fixing.
  if !syntax.directives.is_empty() || !syntax.parenthesized_targets.is_empty() {
    program.mutate(visit_mut_pass(RestoreSyntax {
      directives: syntax.directives,
      parenthesized_targets: syntax.parenthesized_targets,
    }));
  }
  // Code with a top-level `await` can also be the body of an async function.
  let is_module =
    is_module && (!is_script || source.is_forced_module || super::output_syntax::has_import_meta(&program));
  Ok(Some(Output {
    program,
    is_module,
    loads_runtime,
  }))
}
