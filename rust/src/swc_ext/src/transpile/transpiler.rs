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

use std::collections::{HashMap, HashSet};

use anyhow::Result;
use swc_atoms::Atom;
use swc_common::comments::SingleThreadedComments;
use swc_common::errors::HANDLER;
use swc_common::sync::Lrc;
use swc_common::{SourceMap, Span, SyntaxContext};
use swc_ecma_ast::{
  Decl, ExportDecl, Expr, FunctionBody, ImportDecl, ImportPhase, Module, ModuleDecl, ModuleItem, Program, Stmt,
  TsImportEqualsDecl, TsModuleRef,
};
use swc_ecma_transforms_base::fixer::fixer;
use swc_ecma_transforms_base::helpers::{HELPERS, Helpers, inject_helpers};
use swc_ecma_transforms_base::hygiene::hygiene;
use swc_ecma_transforms_proposal::decorator_2022_03::decorator_2022_03;
use swc_ecma_transforms_proposal::decorators;
use swc_ecma_transforms_react as react;
use swc_ecma_transforms_typescript::typescript;
use swc_ecma_utils::is_maybe_branch_directive;
use swc_ecma_visit::{VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, visit_mut_pass};
use swc_visit::Optional;

use super::{
  DecoratorsTranspileOption, JsxRuntime, ModuleKind, TranspileOptions, cjs, jsx_precompile, var_decl_imports,
};
use crate::diagnostics::{ParseDiagnosticsError, TransformDiagnostics};
use crate::emit::{EmitOptions, EmittedSourceText, emit};
use crate::emit_literals::prepare_for_emit;
use crate::parse::{Marks, ParsedSourceInner};
use crate::{MediaType, ParsedSource};

impl ParsedSource {
  /// Transpiles the file to JavaScript.
  ///
  /// Auto selects CommonJS for `.cjs` and `.cts`, and for `.ts` and `.tsx` with a surviving external import assignment or export assignment. Declaration files have no executable body.
  ///
  /// ES output rejects assignments that survive TypeScript elision. CommonJS rejects surviving ES value declarations and module-only expressions. Parser and transform errors include the source location.
  pub fn transpile(&self, options: &TranspileOptions, emit_options: &EmitOptions) -> Result<EmittedSourceText> {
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
    let comments = source.comments.for_emit();
    let diagnostics = TransformDiagnostics::default();
    let program = source.with_marks(|marks| {
      HANDLER.set(&diagnostics.handler(), || {
        HELPERS.set(&Helpers::new(false), || {
          run_passes(source, &options, &source_map, &comments, marks)
        })
      })
    })?;
    diagnostics.check(&source_map, &source.text)?;
    // The output of a declaration file is empty, and so are its comments.
    let source_comments = if emit_options.remove_comments || source.media_type.is_declaration() {
      vec![]
    } else {
      source.comments.for_emit_vec()
    };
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
  let classic = jsx.and_then(JsxRuntime::classic);
  let automatic = jsx.and_then(JsxRuntime::automatic);
  #[allow(deprecated)]
  react::Options {
    pragma: classic.map(|classic| classic.factory.clone().into()),
    pragma_frag: classic.map(|classic| classic.fragment_factory.clone().into()),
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
struct TypeScriptSyntax {
  directives: HashMap<Span, usize>,
  property_exports: HashMap<Span, HashSet<Atom>>,
  children: HashSet<Span>,
  property_patterns: HashSet<Span>,
  merged_types: HashSet<Span>,
  namespace: Option<(Span, usize)>,
  properties: crate::type_only::NamespaceProperties,
  slots: HashMap<Span, cjs::NamespaceSlots>,
}

impl TypeScriptSyntax {
  fn needs_descriptor(&self, name: &Atom) -> bool {
    self
      .namespace
      .is_some_and(|(span, _)| self.properties.needs_descriptor(span, name))
  }
}

impl VisitMut for TypeScriptSyntax {
  noop_visit_mut_type!();

  fn visit_mut_export_decl(&mut self, export: &mut swc_ecma_ast::ExportDecl) {
    if self.namespace.is_none() {
      return export.visit_mut_children_with(self);
    }
    match &mut export.decl {
      Decl::TsModule(namespace) => {
        if let Some(id) = namespace.id.as_ident() {
          self.children.insert(id.span);
        }
      }
      Decl::TsEnum(enumeration) => {
        self.children.insert(enumeration.id.span);
      }
      Decl::Fn(f) if self.needs_descriptor(&f.ident.sym) => {
        self
          .property_exports
          .entry(export.span)
          .or_default()
          .insert(f.ident.sym.clone());
      }
      Decl::Class(c) if self.needs_descriptor(&c.ident.sym) => {
        self
          .property_exports
          .entry(export.span)
          .or_default()
          .insert(c.ident.sym.clone());
      }
      Decl::Var(var) if !var.declare => {
        for decl in &var.decls {
          let simple = decl.name.is_ident();
          for id in swc_ecma_utils::find_pat_ids::<_, swc_ecma_ast::Ident>(&decl.name) {
            if !self.needs_descriptor(&id.sym) {
              continue;
            }
            if var.kind == swc_ecma_ast::VarDeclKind::Var || decl.init.is_none() {
              // Nothing assigns the export here, or a hoisted function can do so earlier.
              if let Some((span, directives)) = self.namespace {
                self
                  .slots
                  .entry(span)
                  .or_insert_with(|| cjs::NamespaceSlots::new(directives))
                  .insert(id.sym);
              }
            } else if simple {
              self.property_exports.entry(var.span).or_default().insert(id.sym);
            } else {
              self.property_patterns.insert(id.span);
            }
          }
        }
      }
      _ => {}
    }
    export.visit_mut_children_with(self);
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

  fn visit_mut_prop(&mut self, prop: &mut swc_ecma_ast::Prop) {
    use swc_ecma_ast::{ComputedPropName, KeyValueProp, Prop, PropName, Str};
    // SWC expands namespace shorthands to key-value pairs. A bare __proto__ key would set the prototype.
    if self.namespace.is_some()
      && let Prop::Shorthand(id) = prop
      && id.sym == "__proto__"
    {
      *prop = Prop::KeyValue(KeyValueProp {
        key: PropName::Computed(ComputedPropName {
          span: id.span,
          expr: Box::new(Str::from(id.sym.clone()).into()),
        }),
        value: Box::new(Expr::Ident(id.clone())),
      });
    } else {
      prop.visit_mut_children_with(self);
    }
  }

  fn visit_mut_ts_enum_member(&mut self, member: &mut swc_ecma_ast::TsEnumMember) {
    use swc_ecma_ast::TsEnumMemberId;
    if match &member.id {
      TsEnumMemberId::Ident(id) => id.sym == "__proto__",
      TsEnumMemberId::Str(s) => s.value == "__proto__",
    } {
      self
        .property_exports
        .entry(member.span)
        .or_default()
        .insert("__proto__".into());
    }
    member.visit_mut_children_with(self);
  }

  fn visit_mut_ts_import_equals_decl(&mut self, alias: &mut TsImportEqualsDecl) {
    if alias.is_export && self.needs_descriptor(&alias.id.sym) {
      self
        .property_exports
        .entry(alias.span)
        .or_default()
        .insert(alias.id.sym.clone());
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
    let parent = self.namespace.replace((block.span, count));
    block.visit_mut_children_with(self);
    self.namespace = parent;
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
    self.children.insert(decl.id.span);
    decl.visit_mut_children_with(self);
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

struct GuardDirectives(HashMap<Span, usize>);

impl VisitMut for GuardDirectives {
  fn visit_mut_function_body(&mut self, body: &mut FunctionBody) {
    if let Some(&count) = self.0.get(&body.span) {
      var_decl_imports::guard_directive(body.stmts.get_mut(count));
    }
    body.visit_mut_children_with(self);
  }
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

fn run_passes(
  source: &ParsedSourceInner,
  options: &TranspileOptions,
  source_map: &Lrc<SourceMap>,
  comments: &SingleThreadedComments,
  marks: &Marks,
) -> Result<Program> {
  let mut program = (*source.program).clone();
  let script = program.is_script();
  if !source.scope_analysis && options.jsx.is_none() && !source.media_type.is_declaration() {
    marks.resolve(&mut program);
  }
  let mut module = into_module(program);
  if source.media_type.is_declaration() {
    check_parse_diagnostics(source, options.module_kind.unwrap_or(ModuleKind::Esm))?;
    module.body.clear();
    module.shebang = None;
    return Ok(Program::Module(module));
  }
  let jsx = options.jsx.as_ref();
  let directives = var_decl_imports::count_directives(&module.body);
  let mut factories = None;
  if let Some(runtime) = jsx {
    factories = super::jsx::read_factories(&module, comments, runtime)?;
    if factories.is_none() {
      // The diagnostic carries the source comment's span. Stop before SWC parses the invalid directive.
      return Ok(Program::Module(module));
    }
  }
  let mut jsx_directives =
    jsx.map(|_| react::JsxDirectives::from_module(source_map, comments, &module, marks.top_level));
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
  let mut invalid_factories = None;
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
      // Reserved words depend on the module kind, which import elision can change.
      if let Some(factories) = factories {
        invalid_factories = Some([false, true].map(|module| factories.invalid_site(&program, module)));
      }
      // A pragma's comment span is useful for diagnostics, but the generated callee belongs to each JSX call.
      if let Some(directives) = &mut jsx_directives {
        for expr in [&mut directives.pragma, &mut directives.pragma_frag]
          .into_iter()
          .flatten()
        {
          Lrc::make_mut(expr).set_span(swc_common::DUMMY_SP);
        }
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
    }
    marks.resolve(&mut program);
    module = into_module(program);
  }
  let unresolved = SyntaxContext::empty().apply_mark(marks.unresolved);
  let mut host_names = super::names::HostNames::new(unresolved);
  if options.var_decl_imports
    || source.media_type.is_typed()
    || jsx.is_some()
    || options.decorators != DecoratorsTranspileOption::None
  {
    module.visit_with(&mut host_names);
  }
  let legacy_decorators = match options.decorators {
    DecoratorsTranspileOption::LegacyTypeScript { emit_metadata } => Some(emit_metadata),
    _ => None,
  };
  let mut program = Program::Module(module).apply((
    Optional::new(
      decorators::decorators(decorators::Config {
        legacy: true,
        emit_metadata: legacy_decorators.unwrap_or(false),
        use_define_for_class_fields: true,
      }),
      legacy_decorators.is_some(),
    ),
    Optional::new(
      decorator_2022_03(),
      options.decorators == DecoratorsTranspileOption::Ecma,
    ),
    inject_helpers(marks.top_level),
  ));
  if options.decorators != DecoratorsTranspileOption::None {
    host_names.protect_decorators(&mut program);
  }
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
  let crate::type_only::ResolvedNames {
    types,
    merged_types,
    properties,
  } = if has_assignments || has_namespace || options.var_decl_imports {
    crate::type_only::resolve_names(&module.body, unresolved)
  } else {
    Default::default()
  };
  if !merged_types.is_empty() {
    module.visit_mut_with(&mut AliasReferences {
      aliases: Default::default(),
      unresolved,
    });
  }
  let type_uses = if (options.var_decl_imports || has_assignments) && !options.verbatim_module_syntax {
    var_decl_imports::imports_to_remove(&module.body, &types, options.var_decl_imports)
  } else {
    Default::default()
  };
  let emptied = options.emptied_declarations();
  if has_assignments {
    cjs::filter_assignments(module, &types, &type_uses, emptied, source)?;
  }
  let kind = module_kind(options, source.media_type, module);
  check_parse_diagnostics(source, kind)?;
  if let Some(sites) = invalid_factories
    && let Some((span, message)) = &sites[usize::from(kind == ModuleKind::Esm)]
  {
    HANDLER.with(|handler| handler.struct_span_err(*span, message).emit());
  }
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
  let mut references = if kind == ModuleKind::Cjs {
    cjs::lower_assignments(module, unresolved, &object)
  } else {
    Default::default()
  };
  let variable_imports = options.var_decl_imports && kind == ModuleKind::Esm;
  let import_error = variable_imports.then(|| var_decl_imports::syntax_error(&host_names.names, unresolved));
  if let Some(error) = &import_error {
    program.mutate(visit_mut_pass(var_decl_imports::ImportsToVarDecls {
      emptied,
      types: &types,
      error,
      type_uses,
      directives,
    }));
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
  if options.decorators != DecoratorsTranspileOption::None {
    host_names.protect_intrinsics(&mut program, SyntaxContext::empty().apply_mark(marks.top_level));
  }
  if !syntax.slots.is_empty()
    || !syntax.property_exports.is_empty()
    || !syntax.children.is_empty()
    || !syntax.property_patterns.is_empty()
  {
    program.mutate(visit_mut_pass(cjs::NamespaceExports {
      spans: &syntax.property_exports,
      slots: &syntax.slots,
      children: &syntax.children,
      patterns: &syntax.property_patterns,
      object: &object,
    }));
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
      unresolved,
    )?);
  } else {
    if variable_imports {
      program.mutate(visit_mut_pass(var_decl_imports::StripExports));
      cjs::check_script_import_meta(program.as_module().unwrap(), source)?;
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
      let mut pass = jsx_precompile::JsxPrecompile::new(
        import_source,
        precompile.skip_elements.clone(),
        precompile.dynamic_props.clone(),
        marks.unresolved,
        variable_imports,
      );
      program.visit_mut_with(&mut pass);
      if let Program::Script(script) = &program
        && pass.requires_runtime
      {
        cjs::check_runtime_require(script, source)?;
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
  if !jsx_syntax.proto_attrs.is_empty() {
    program.visit_mut_with(&mut super::jsx::ProtoAttributes(jsx_syntax.proto_attrs));
  }
  if jsx.is_some() || options.decorators != DecoratorsTranspileOption::None {
    host_names.rename_helpers(&mut program);
  }
  if jsx.is_some()
    && let Some(error) = &import_error
  {
    program.mutate(visit_mut_pass(var_decl_imports::ImportsToVarDecls {
      emptied,
      types: &types,
      error,
      type_uses: Default::default(),
      directives,
    }));
  }
  prepare_for_emit(&mut program, false, false, crate::parse::ES_VERSION)
    .map_err(|(_, message)| anyhow::anyhow!(message))?;
  program.mutate((fixer(Some(comments)), hygiene()));
  host_names.restore_globals(&mut program);
  // Apply the guard to the final statements, after stripping and fixing.
  if !syntax.directives.is_empty() {
    program.mutate(visit_mut_pass(GuardDirectives(syntax.directives)));
  }
  Ok(program)
}
