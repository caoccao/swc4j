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
use base64::Engine;
use swc_common::comments::SingleThreadedComments;
use swc_common::source_map::SourceMapGenConfig;
use swc_common::sync::Lrc;
use swc_common::{FileName, SourceMap};
use swc_ecma_ast::Program;
use swc_ecma_codegen::text_writer::JsWriter;
use swc_ecma_codegen::{Config, Emitter, Node};

use crate::parse::ES_VERSION;

const INLINE_SOURCE_MAP_PREFIX: &str = "//# sourceMappingURL=data:application/json;base64,";

/// Where the source map goes.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SourceMapOption {
  /// Appended to the code as a base64 data URL.
  #[default]
  Inline,
  /// Returned next to the code.
  Separate,
  /// Not generated.
  None,
}

#[derive(Debug, Clone, Copy)]
pub struct EmitOptions {
  /// Whether the source map contains the original source.
  pub inline_sources: bool,
  /// Whether the comments are left out of the code.
  pub remove_comments: bool,
  pub source_map: SourceMapOption,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmittedSourceText {
  pub text: String,
  /// The source map, if it is separate.
  pub source_map: Option<String>,
}

/// Generates the code of a transpiled program, and its source map.
pub(crate) fn emit(
  program: &Program,
  comments: &SingleThreadedComments,
  source_map: &Lrc<SourceMap>,
  options: &EmitOptions,
) -> Result<EmittedSourceText> {
  let mut code = vec![];
  let mut mappings = vec![];
  {
    let mut writer = JsWriter::new(source_map.clone(), "\n", &mut code, Some(&mut mappings));
    writer.set_indent_str("  ");
    let mut config = Config::default();
    config.target = ES_VERSION;
    config.ascii_only = false;
    config.minify = false;
    config.omit_last_semi = false;
    config.emit_assert_for_import_attributes = false;
    config.inline_script = false;
    let mut emitter = Emitter {
      cfg: config,
      comments: if options.remove_comments { None } else { Some(comments) },
      cm: source_map.clone(),
      wr: Box::new(writer),
    };
    program.emit_with(&mut emitter)?;
  }
  let mut text = String::from_utf8(code)?;
  if options.source_map == SourceMapOption::None {
    return Ok(EmittedSourceText { text, source_map: None });
  }
  let mut map = vec![];
  source_map
    .build_source_map(
      &mappings,
      None,
      SourceMapSettings {
        inline_sources: options.inline_sources,
      },
    )
    .to_writer(&mut map)?;
  if options.source_map == SourceMapOption::Separate {
    return Ok(EmittedSourceText {
      text,
      source_map: Some(String::from_utf8(map)?),
    });
  }
  if !text.ends_with('\n') {
    text.push('\n');
  }
  text.push_str(INLINE_SOURCE_MAP_PREFIX);
  base64::prelude::BASE64_STANDARD.encode_string(map, &mut text);
  Ok(EmittedSourceText { text, source_map: None })
}

/// Names the source by its specifier, and includes its text if asked to.
pub struct SourceMapSettings {
  pub inline_sources: bool,
}

impl SourceMapGenConfig for SourceMapSettings {
  fn file_name_to_source(&self, file_name: &FileName) -> String {
    file_name.to_string()
  }

  fn inline_sources_content(&self, file_name: &FileName) -> bool {
    match file_name {
      FileName::Url(_) => self.inline_sources,
      FileName::Real(_) | FileName::Custom(_) => false,
      _ => true,
    }
  }
}
