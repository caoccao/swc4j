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

use anyhow::Result;
use swc_atoms::Atom;
use swc_common::comments::SingleThreadedComments;
use swc_common::errors::HANDLER;
use swc_common::sync::Lrc;
use swc_common::{SourceMap, SyntaxContext};
use swc_ecma_ast::{Expr, Module, ModuleDecl, ModuleItem, Pass, Program, TsModuleRef};
use swc_ecma_transforms_base::fixer::fixer;
use swc_ecma_transforms_base::helpers::{HELPERS, Helpers, inject_helpers};
use swc_ecma_transforms_base::hygiene::hygiene;
use swc_ecma_transforms_base::resolver;
use swc_ecma_transforms_proposal::decorator_2022_03::decorator_2022_03;
use swc_ecma_transforms_proposal::decorators;
use swc_ecma_transforms_react as react;
use swc_ecma_transforms_typescript::typescript;
use swc_ecma_visit::visit_mut_pass;
use swc_visit::Optional;

use super::{
  DecoratorsTranspileOption, JsxPrecompileOptions, JsxRuntime, ModuleKind, TranspileOptions, cjs, jsx_precompile,
  var_decl_imports,
};
use crate::diagnostics::{ParseDiagnosticsError, TransformDiagnostics};
use crate::emit::{EmitOptions, EmittedSourceText, emit};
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
    let source_map = crate::source_map_for(&source.specifier, &source.text);
    let comments = source.comments.to_single_threaded();
    let diagnostics = TransformDiagnostics::default();
    let program = source.with_marks(|marks| {
      HANDLER.set(&diagnostics.handler(), || {
        HELPERS.set(&Helpers::new(false), || {
          run_passes(source, &options, &source_map, &comments, marks)
        })
      })
    })?;
    diagnostics.check(&source_map, &source.text)?;
    emit(&program, &comments, &source_map, emit_options)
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

/// Classic JSX creates references after the import pass, including the
/// fragment factory. File pragmas override the configured roots.
fn jsx_roots(jsx: Option<&JsxRuntime>, directives: &react::JsxDirectives) -> Vec<Atom> {
  let Some(jsx) = jsx else { return vec![] };
  if directives
    .runtime
    .map_or(jsx.classic().is_none(), |runtime| runtime != react::Runtime::Classic)
  {
    return vec![];
  }
  let classic = jsx.classic().cloned().unwrap_or_default();
  let root = |pragma: Option<&Expr>, fallback: &str| {
    let mut expr = pragma;
    while let Some(Expr::Member(member)) = expr {
      expr = Some(&member.obj);
    }
    match expr {
      Some(Expr::Ident(id)) => id.sym.clone(),
      _ => fallback.split('.').next().unwrap_or_default().into(),
    }
  };
  vec![
    root(directives.pragma.as_deref().map(Box::as_ref), &classic.factory),
    root(
      directives.pragma_frag.as_deref().map(Box::as_ref),
      &classic.fragment_factory,
    ),
  ]
}

fn run_passes(
  source: &ParsedSourceInner,
  options: &TranspileOptions,
  source_map: &Lrc<SourceMap>,
  comments: &SingleThreadedComments,
  marks: &Marks,
) -> Result<Program> {
  let mut module = match (*source.program).clone() {
    Program::Module(module) => module,
    Program::Script(script) => Module {
      span: script.span,
      body: script.body.into_iter().map(ModuleItem::Stmt).collect(),
      shebang: script.shebang,
    },
  };
  if source.media_type.is_declaration() {
    check_parse_diagnostics(source, options.module_kind.unwrap_or(ModuleKind::Esm))?;
    module.body.clear();
    module.shebang = None;
    return Ok(Program::Module(module));
  }
  let jsx = options.jsx.as_ref();
  let directives = var_decl_imports::count_directives(&module.body);
  let jsx_directives = jsx.map(|_| react::JsxDirectives::from_module(source_map, comments, &module, marks.top_level));
  let legacy_decorators = match options.decorators {
    DecoratorsTranspileOption::LegacyTypeScript { emit_metadata } => Some(emit_metadata),
    _ => None,
  };
  let mut program = Program::Module(module).apply((
    resolver(marks.unresolved, marks.top_level, true),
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
  let module = program.as_mut_module().unwrap();
  let has_assignments = module.body.iter().any(|item| {
    matches!(
      item,
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(_) | ModuleDecl::TsExportAssignment(_))
    )
  });
  let type_uses = if (options.var_decl_imports || has_assignments) && !options.verbatim_module_syntax {
    let roots = jsx_directives.as_ref().map(|d| jsx_roots(jsx, d)).unwrap_or_default();
    var_decl_imports::names_used_only_in_types(&module.body, &roots)
  } else {
    Default::default()
  };
  let emptied = options.emptied_declarations();
  if has_assignments {
    cjs::filter_assignments(module, &type_uses, emptied.keep_imports, source)?;
  }
  let kind = module_kind(options, source.media_type, module);
  check_parse_diagnostics(source, kind)?;
  let unresolved = SyntaxContext::empty().apply_mark(marks.unresolved);
  let references = if kind == ModuleKind::Cjs {
    cjs::lower_assignments(module, unresolved)
  } else {
    Default::default()
  };
  let variable_imports = options.var_decl_imports && kind == ModuleKind::Esm;
  if variable_imports {
    program.mutate(visit_mut_pass(var_decl_imports::ImportsToVarDecls {
      emptied,
      type_uses,
      directives,
    }));
  }
  let typescript_config = options.typescript_config(kind);
  let react_options = react_options(jsx);
  if jsx.is_some() {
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
  if kind == ModuleKind::Cjs {
    program = Program::Script(cjs::to_commonjs_script(
      program.module().unwrap(),
      source,
      references,
      options.var_decl_imports,
      directives,
      unresolved,
    )?);
  } else if variable_imports {
    // At this point TS wrappers are gone and exported aliases have become
    // ordinary declarations. The original directive boundary still applies.
    program.mutate(visit_mut_pass(var_decl_imports::StripExports));
    var_decl_imports::guard_directive(
      program
        .as_mut_module()
        .unwrap()
        .body
        .get_mut(directives)
        .and_then(ModuleItem::as_mut_stmt),
    );
  }
  if let Some(jsx) = jsx {
    let precompile = jsx.precompile();
    let import_source = jsx.automatic().and_then(|a| a.import_source.clone()).or_else(|| {
      jsx_directives
        .as_ref()
        .and_then(|d| d.import_source.as_ref().map(ToString::to_string))
    });
    program.mutate((
      precompile_pass(precompile, import_source, marks),
      react::react(
        source_map.clone(),
        Some(comments),
        react_options,
        jsx_directives,
        marks.top_level,
        marks.unresolved,
      ),
    ));
    if variable_imports {
      program.mutate(visit_mut_pass(var_decl_imports::ImportsToVarDecls {
        emptied,
        type_uses: Default::default(),
        directives,
      }));
    }
  }
  Ok(program.apply((fixer(Some(comments)), hygiene())))
}

fn precompile_pass(
  precompile: Option<&JsxPrecompileOptions>,
  import_source: Option<String>,
  marks: &Marks,
) -> impl Pass {
  Optional::new(
    visit_mut_pass(jsx_precompile::JsxPrecompile::new(
      import_source,
      precompile.and_then(|precompile| precompile.skip_elements.clone()),
      precompile.and_then(|precompile| precompile.dynamic_props.clone()),
      marks.unresolved,
    )),
    precompile.is_some(),
  )
}
