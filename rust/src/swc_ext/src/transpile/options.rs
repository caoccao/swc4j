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

use swc_ecma_transforms_typescript::typescript;

use super::cjs::EmptiedDeclarations;

/// How decorators are transpiled.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum DecoratorsTranspileOption {
  /// Decorators stay as they are.
  #[default]
  None,
  /// The decorators of the TC39 proposal.
  Ecma,
  /// TypeScript's experimental decorators.
  LegacyTypeScript {
    /// Whether to emit the design type metadata as well.
    emit_metadata: bool,
  },
}

/// What happens to imports that are only used as types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportsNotUsedAsValues {
  /// They are removed.
  Remove,
  /// They are kept for their side effects.
  Preserve,
  /// TypeScript reports them during type checking. Transpiling removes them.
  Error,
}

/// The classic JSX runtime, which calls a factory function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsxClassicOptions {
  /// The function that creates an element, `React.createElement` by default.
  pub factory: String,
  /// The fragment, `React.Fragment` by default.
  pub fragment_factory: String,
}

impl Default for JsxClassicOptions {
  fn default() -> Self {
    JsxClassicOptions {
      factory: "React.createElement".to_owned(),
      fragment_factory: "React.Fragment".to_owned(),
    }
  }
}

/// The automatic JSX runtime, which imports its functions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JsxAutomaticOptions {
  /// Whether to import `jsxDEV` from `jsx-dev-runtime` with debug information.
  pub development: bool,
  /// The module to import the runtime from, `react` by default.
  pub import_source: Option<String>,
}

/// The automatic JSX runtime, with static HTML turned into strings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JsxPrecompileOptions {
  pub automatic: JsxAutomaticOptions,
  /// Elements that are never turned into strings.
  pub skip_elements: Option<Vec<String>>,
  /// Source names passed to `jsxAttr()` in templates. The renderer handles attributes that need renaming. For eligible props, the hook takes precedence over normal object handling.
  pub dynamic_props: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsxRuntime {
  Classic(JsxClassicOptions),
  Automatic(JsxAutomaticOptions),
  Precompile(JsxPrecompileOptions),
}

impl Default for JsxRuntime {
  fn default() -> Self {
    JsxRuntime::Classic(JsxClassicOptions::default())
  }
}

impl JsxRuntime {
  pub fn classic(&self) -> Option<&JsxClassicOptions> {
    match self {
      JsxRuntime::Classic(classic) => Some(classic),
      _ => None,
    }
  }

  /// The automatic options, which the precompile runtime has as well.
  pub fn automatic(&self) -> Option<&JsxAutomaticOptions> {
    match self {
      JsxRuntime::Classic(_) => None,
      JsxRuntime::Automatic(automatic) => Some(automatic),
      JsxRuntime::Precompile(precompile) => Some(&precompile.automatic),
    }
  }

  pub fn precompile(&self) -> Option<&JsxPrecompileOptions> {
    match self {
      JsxRuntime::Precompile(precompile) => Some(precompile),
      _ => None,
    }
  }
}

/// Whether the output is an ES module or a CommonJS script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleKind {
  Esm,
  Cjs,
}

#[derive(Debug, Clone)]
pub struct TranspileOptions {
  pub decorators: DecoratorsTranspileOption,
  pub imports_not_used_as_values: ImportsNotUsedAsValues,
  /// How JSX is transpiled. JSX stays as it is if `None`.
  pub jsx: Option<JsxRuntime>,
  /// The module kind, or `None` to choose it from the media type and surviving TypeScript assignments.
  pub module_kind: Option<ModuleKind>,
  /// Whether imports become `await import()` and exports are removed, so that
  /// the code runs as a script.
  pub var_decl_imports: bool,
  /// Whether only imports marked with `type` are removed.
  pub verbatim_module_syntax: bool,
}

impl Default for TranspileOptions {
  fn default() -> Self {
    TranspileOptions {
      decorators: DecoratorsTranspileOption::None,
      imports_not_used_as_values: ImportsNotUsedAsValues::Remove,
      jsx: None,
      module_kind: None,
      var_decl_imports: false,
      verbatim_module_syntax: false,
    }
  }
}

impl TranspileOptions {
  /// What an import or a re-export with only types becomes.
  pub(crate) fn emptied_declarations(&self) -> EmptiedDeclarations {
    EmptiedDeclarations {
      keep_imports: self.imports_not_used_as_values == ImportsNotUsedAsValues::Preserve || self.verbatim_module_syntax,
      keep_exports: self.verbatim_module_syntax,
    }
  }

  /// CommonJS assignments are already lowered. ES mode diagnoses assignments that remain after TypeScript removes unused and type-only imports.
  pub(crate) fn typescript_config(&self, module_kind: ModuleKind) -> typescript::Config {
    typescript::Config {
      flow_syntax: false,
      import_export_assign_config: match module_kind {
        ModuleKind::Esm => typescript::TsImportExportAssignConfig::EsNext,
        ModuleKind::Cjs => typescript::TsImportExportAssignConfig::Preserve,
      },
      import_not_used_as_values: match self.imports_not_used_as_values {
        ImportsNotUsedAsValues::Preserve => typescript::ImportsNotUsedAsValues::Preserve,
        ImportsNotUsedAsValues::Remove | ImportsNotUsedAsValues::Error => typescript::ImportsNotUsedAsValues::Remove,
      },
      native_class_properties: false,
      no_empty_export: true,
      // Enum members are not inlined, because other code may change them.
      ts_enum_is_mutable: true,
      verbatim_module_syntax: self.verbatim_module_syntax,
    }
  }
}
