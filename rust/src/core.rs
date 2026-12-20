/*
* Copyright (c) 2024-2026. caoccao.com Sam Cao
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

use anyhow::{Error, Result};
use base64::Engine;
use swc_ext::swc::ast::{Module, Program, Script};
use swc_ext::swc::codegen::{text_writer::JsWriter, Config, Emitter};
use swc_ext::swc::common::util::take::Take;
use swc_ext::swc::common::{sync::Lrc, FileName, FilePathMapping, SourceMap};
use swc_ext::{
  EmitOptions, ModuleSpecifier, ParseParams, ParsedSource, ProgramRef, SourceMapOption, SourceMapSettings,
  TranspileOptions,
};

use crate::{enums, options, outputs, plugin_utils};

const VERSION: &str = "3.0.0";

fn parse_by_mode(
  parse_params: ParseParams,
  parse_mode: enums::ParseMode,
  plugin_host: &mut Option<plugin_utils::PluginHost>,
) -> Result<ParsedSource> {
  log::debug!("parse_by_mode({:?})", parse_mode);
  let mode = match parse_mode {
    enums::ParseMode::Module => swc_ext::ParseMode::Module,
    enums::ParseMode::Script => swc_ext::ParseMode::Script,
    _ => swc_ext::ParseMode::Program,
  };
  let Some(plugin_host) = plugin_host else {
    return swc_ext::parse(parse_params, mode, |program, _| program).map_err(Error::msg);
  };
  let mut error: Option<Error> = None;
  // The plugins receive the spans of the text without a byte order mark, as
  // the output does.
  let result = swc_ext::parse(parse_params, mode, |program, code| {
    let processed = match (parse_mode, program) {
      (enums::ParseMode::Module, Program::Module(module)) => plugin_host
        .process_module(code, module)
        .map(Program::Module)
        .map_err(|err| (err, Program::Module(Module::dummy()))),
      (enums::ParseMode::Script, Program::Script(script)) => plugin_host
        .process_script(code, script)
        .map(Program::Script)
        .map_err(|err| (err, Program::Script(Script::dummy()))),
      (_, program) => plugin_host
        .process_program(code, program)
        .map_err(|err| (err, Program::Script(Script::dummy()))),
    };
    match processed {
      Ok(program) => program,
      Err((err, dummy)) => {
        error = Some(err);
        dummy
      }
    }
  });
  match error {
    Some(error) => Err(error),
    None => result.map_err(Error::msg),
  }
}

fn parse_params(
  specifier: ModuleSpecifier,
  code: String,
  media_type: enums::MediaType,
  capture_tokens: bool,
  scope_analysis: bool,
) -> ParseParams {
  ParseParams {
    specifier,
    text: code,
    media_type,
    capture_tokens,
    scope_analysis,
  }
}

pub fn parse(code: String, options: &options::ParseOptions, plugin_host: &mut Option<plugin_utils::PluginHost>) -> Result<outputs::ParseOutput> {
  log::debug!("parse()");
  log::debug!("{:?}", options);
  let specifier = options.get_specifier()?;
  let parse_params = parse_params(
    specifier,
    code,
    options.media_type,
    options.capture_tokens,
    options.scope_analysis,
  );
  let parsed_source = parse_by_mode(parse_params, options.parse_mode, plugin_host)?;
  Ok(outputs::ParseOutput::new(options, &parsed_source))
}

pub fn transform(code: String, options: &options::TransformOptions, plugin_host: &mut Option<plugin_utils::PluginHost>) -> Result<outputs::TransformOutput> {
  log::debug!("transform()");
  log::debug!("{:?}", options);
  let specifier = options.get_specifier()?;
  let parse_params = parse_params(specifier.clone(), code, options.media_type, false, false);
  let parsed_source = parse_by_mode(parse_params, options.parse_mode, plugin_host)?;
  let source_map = Lrc::new(SourceMap::new(FilePathMapping::empty()));
  let filename = Lrc::new(FileName::Url(specifier));
  source_map.new_source_file(filename, parsed_source.text().to_string());
  let mut buffer = vec![];
  let mut source_map_buffer = vec![];
  let mut writer = Box::new(JsWriter::new(
    source_map.clone(),
    "\n",
    &mut buffer,
    Some(&mut source_map_buffer),
  ));
  writer.set_indent_str("  "); // two spaces
  let config = Config::default()
    .with_minify(options.minify)
    .with_ascii_only(options.ascii_only)
    .with_omit_last_semi(options.omit_last_semi)
    .with_target(options.target)
    .with_emit_assert_for_import_attributes(options.emit_assert_for_import_attributes);
  let swc_comments = parsed_source.comments().to_single_threaded();
  let mut emitter = Emitter {
    cfg: config,
    comments: if options.keep_comments {
      Some(&swc_comments)
    } else {
      None
    },
    cm: source_map.clone(),
    wr: writer,
  };
  match parsed_source.program_ref() {
    ProgramRef::Module(module) => emitter.emit_module(module)?,
    ProgramRef::Script(script) => emitter.emit_script(script)?,
  };
  let mut code = String::from_utf8(buffer.to_vec()).map_err(Error::msg)?;
  if options.omit_last_semi && code.ends_with(";") {
    code.truncate(code.len() - 1);
  }
  let source_map: Option<String> = if options.source_map != SourceMapOption::None {
    let mut buffer = Vec::new();
    let source_map_settings = SourceMapSettings {
      inline_sources: options.inline_sources,
    };
    source_map
      .build_source_map(&source_map_buffer, None, source_map_settings)
      .to_writer(&mut buffer)?;
    if options.source_map == SourceMapOption::Inline {
      if !code.ends_with("\n") {
        code.push('\n');
      }
      code.push_str("//# sourceMappingURL=data:application/json;base64,");
      base64::prelude::BASE64_STANDARD.encode_string(buffer, &mut code);
      None
    } else {
      Some(String::from_utf8(buffer).map_err(Error::msg)?)
    }
  } else {
    None
  };
  Ok(outputs::TransformOutput::new(&parsed_source, code, source_map))
}

pub fn transpile(code: String, options: &options::TranspileOptions, plugin_host: &mut Option<plugin_utils::PluginHost>) -> Result<outputs::TranspileOutput> {
  log::debug!("transpile()");
  log::debug!("{:?}", options);
  let specifier = options.get_specifier()?;
  let parse_params = parse_params(
    specifier,
    code,
    options.media_type,
    options.capture_tokens,
    options.scope_analysis,
  );
  let parsed_source = parse_by_mode(parse_params, options.parse_mode, plugin_host)?;
  let transpile_options = TranspileOptions {
    decorators: options.decorators.clone(),
    imports_not_used_as_values: options.imports_not_used_as_values,
    jsx: options.jsx.clone(),
    module_kind: match options.module_kind {
      enums::ModuleKind::Auto => None,
      enums::ModuleKind::Esm => Some(swc_ext::ModuleKind::Esm),
      enums::ModuleKind::Cjs => Some(swc_ext::ModuleKind::Cjs),
    },
    var_decl_imports: options.var_decl_imports,
    verbatim_module_syntax: options.verbatim_module_syntax,
  };
  let emit_options = EmitOptions {
    inline_sources: options.inline_sources,
    remove_comments: !options.keep_comments,
    source_map: options.source_map,
  };
  parsed_source
    .transpile(&transpile_options, &emit_options)
    .map(|emitted_source| outputs::TranspileOutput::new(options, &parsed_source, emitted_source))
}

pub fn get_version<'local>() -> &'local str {
  VERSION
}
