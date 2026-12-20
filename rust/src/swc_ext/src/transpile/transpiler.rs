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
use swc_common::comments::SingleThreadedComments;
use swc_common::errors::HANDLER;
use swc_common::sync::Lrc;
use swc_common::{FileName, SourceMap};
use swc_ecma_ast::{Module, ModuleDecl, ModuleItem, Pass, Program};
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
use crate::parse::{Marks, ParsedSourceInner, is_commonjs_module};
use crate::type_only::is_type_only_declaration;
use crate::{MediaType, ParsedSource};

impl ParsedSource {
  /// Transpiles the file to JavaScript.
  ///
  /// Without a module kind, `.cjs` and `.cts` files are CommonJS, `.ts`,
  /// `.tsx` and `.d.ts` files are CommonJS if they use `import x = require()`
  /// or `export =`, and other files are ES modules.
  ///
  /// It fails if the file is a CommonJS script with ES imports or exports, if
  /// ES output is asked for a file that uses `import x = require()` or
  /// `export =`, if the parser recovered from an error that would produce
  /// broken code, or if a transform reports an error.
  pub fn transpile(&self, options: &TranspileOptions, emit_options: &EmitOptions) -> Result<EmittedSourceText> {
    let source = &*self.0;
    let mut program = (*source.program).clone();
    // `import x = require()` and `export =` in a declaration file declare
    // types, like the rest of it, so they produce no code.
    if let (Program::Module(module), true) = (&mut program, source.media_type.is_declaration()) {
      module.body.retain(|item| {
        !matches!(
          item,
          ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(_) | ModuleDecl::TsExportAssignment(_))
        )
      });
    }
    let module_kind = options.module_kind.unwrap_or(match (&program, source.media_type) {
      (_, MediaType::Cjs | MediaType::Cts) => ModuleKind::Cjs,
      // These may be either, so the code decides.
      (Program::Module(module), MediaType::TypeScript | MediaType::Tsx)
        if is_commonjs_module(module, source.media_type) =>
      {
        ModuleKind::Cjs
      }
      _ => ModuleKind::Esm,
    });
    let emptied = options.emptied_declarations();
    let program = match (program, module_kind) {
      (Program::Module(module), ModuleKind::Cjs)
        if is_commonjs_module(&module, source.media_type) || has_only_type_declarations(&module) =>
      {
        Program::Script(cjs::to_commonjs_script(
          module,
          emptied,
          &source.specifier,
          &source.text,
        )?)
      }
      // A script becomes a module, so that the JSX runtime is imported with an
      // import declaration instead of `require()`.
      (Program::Script(script), ModuleKind::Esm) => Program::Module(Module {
        span: script.span,
        body: script.body.into_iter().map(ModuleItem::Stmt).collect(),
        shebang: script.shebang,
      }),
      (program, _) => program,
    };
    check_parse_diagnostics(source, module_kind)?;
    // JSX is only transpiled in files that may contain it.
    let mut options = options.clone();
    if !source.media_type.is_jsx() {
      options.jsx = None;
    }
    let source_map = Lrc::new(SourceMap::default());
    source_map.new_source_file(
      Lrc::new(FileName::Url(source.specifier.clone())),
      source.text.to_string(),
    );
    let comments = source.comments.to_single_threaded();
    let program = source.with_marks(|marks| {
      run_passes(
        program,
        &options,
        module_kind,
        &source_map,
        &comments,
        marks,
        &source.text,
      )
    })?;
    emit(&program, &comments, &source_map, emit_options)
  }
}

/// Whether a module has module declarations, all of which declare types, e.g.
/// `import type { T } from "m"`. Without them, it is a script.
fn has_only_type_declarations(module: &Module) -> bool {
  let mut declarations = module.body.iter().filter_map(ModuleItem::as_module_decl).peekable();
  declarations.peek().is_some() && declarations.all(is_type_only_declaration)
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

/// Runs swc's transforms and swc4j's own in a fixed order.
fn run_passes(
  program: Program,
  options: &TranspileOptions,
  module_kind: ModuleKind,
  source_map: &Lrc<SourceMap>,
  comments: &SingleThreadedComments,
  marks: &Marks,
  text: &str,
) -> Result<Program> {
  let diagnostics = TransformDiagnostics::default();
  let program = HANDLER.set(&diagnostics.handler(), || {
    // Read the JSX directives, such as `@jsxImportSource`, before the
    // TypeScript transform can remove the import that carries them.
    let jsx_directives = program
      .as_module()
      .filter(|_| options.jsx.is_some())
      .map(|module| react::JsxDirectives::from_module(source_map, comments, module, marks.top_level));
    let passes = passes(options, module_kind, source_map, comments, marks, jsx_directives);
    HELPERS.set(&Helpers::new(false), || program.apply(passes))
  });
  diagnostics.check(source_map, text)?;
  Ok(program)
}

fn passes(
  options: &TranspileOptions,
  module_kind: ModuleKind,
  source_map: &Lrc<SourceMap>,
  comments: &SingleThreadedComments,
  marks: &Marks,
  jsx_directives: Option<react::JsxDirectives>,
) -> impl Pass {
  let jsx = options.jsx.as_ref();
  let precompile = jsx.and_then(JsxRuntime::precompile);
  let legacy_decorators = match options.decorators {
    DecoratorsTranspileOption::LegacyTypeScript { emit_metadata } => Some(emit_metadata),
    _ => None,
  };
  let typescript_config = options.typescript_config(module_kind);
  let react_options = react_options(jsx);
  // Imports and re-exports with only types are kept for their side effects
  // as the TypeScript transform keeps them.
  let imports_to_var_decls = || var_decl_imports::ImportsToVarDecls {
    emptied: options.emptied_declarations(),
    verbatim_module_syntax: options.verbatim_module_syntax,
  };
  (
    Optional::new(visit_mut_pass(var_decl_imports::StripExports), options.var_decl_imports),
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
    // Before the TypeScript transform, which would otherwise remove unused imports.
    Optional::new(visit_mut_pass(imports_to_var_decls()), options.var_decl_imports),
    Optional::new(
      typescript::typescript(typescript_config, marks.unresolved, marks.top_level),
      jsx.is_none(),
    ),
    Optional::new(
      typescript::tsx(
        source_map.clone(),
        typescript_config,
        typescript::TsxConfig::from(&react_options),
        comments,
        jsx_directives.clone(),
        marks.unresolved,
        marks.top_level,
      ),
      jsx.is_some(),
    ),
    precompile_pass(precompile, jsx, marks),
    Optional::new(
      react::react(
        source_map.clone(),
        Some(comments),
        react_options,
        jsx_directives,
        marks.top_level,
        marks.unresolved,
      ),
      jsx.is_some(),
    ),
    // The import of the JSX runtime becomes a variable as well.
    Optional::new(
      visit_mut_pass(imports_to_var_decls()),
      options.var_decl_imports && jsx.is_some(),
    ),
    (fixer(Some(comments)), hygiene()),
  )
}

fn precompile_pass(precompile: Option<&JsxPrecompileOptions>, jsx: Option<&JsxRuntime>, marks: &Marks) -> impl Pass {
  Optional::new(
    visit_mut_pass(jsx_precompile::JsxPrecompile::new(
      jsx
        .and_then(JsxRuntime::automatic)
        .and_then(|automatic| automatic.import_source.clone()),
      precompile.and_then(|precompile| precompile.skip_elements.clone()),
      precompile.and_then(|precompile| precompile.dynamic_props.clone()),
      marks.unresolved,
    )),
    precompile.is_some(),
  )
}
