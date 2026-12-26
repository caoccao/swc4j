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

use anyhow::Result;
use base64::Engine;
use swc_common::comments::{Comment, Comments, SingleThreadedComments};
use swc_common::source_map::SourceMapGenConfig;
use swc_common::sync::Lrc;
use swc_common::{BytePos, FileName, LineCol, SourceMap};
use swc_ecma_ast::Program;
use swc_ecma_codegen::text_writer::JsWriter;
use swc_ecma_codegen::{Config, Emitter, Node};

use crate::ModuleSpecifier;
use crate::emit_comments::PrintedComments;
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

/// Generates the code of a transpiled program, and its source map. Each of the
/// `source_comments` that the program has lost is printed near its place.
pub(crate) fn emit(
  program: &Program,
  comments: &SingleThreadedComments,
  source_comments: &[Comment],
  source_map: &Lrc<SourceMap>,
  options: &EmitOptions,
) -> Result<EmittedSourceText> {
  let (code, mut mappings) = if options.remove_comments {
    print(program, None, source_map)?
  } else {
    let printed = PrintedComments::new(comments, program);
    let output = print(program, Some(&printed), source_map)?;
    let end = source_map
      .files()
      .first()
      .map_or(BytePos::DUMMY, |source| source.end_pos);
    if printed.relocate(program, source_comments, end) {
      print(program, Some(&PrintedComments::new(comments, program)), source_map)?
    } else {
      output
    }
  };
  let mut text = String::from_utf8(code)?;
  if options.source_map == SourceMapOption::None {
    return Ok(EmittedSourceText { text, source_map: None });
  }
  let map = SourceMapSettings {
    inline_sources: options.inline_sources,
  }
  .encode_output(source_map, &mut mappings, &text)?;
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

type Mappings = Vec<(BytePos, LineCol)>;

fn print(
  program: &Program,
  comments: Option<&dyn Comments>,
  source_map: &Lrc<SourceMap>,
) -> Result<(Vec<u8>, Mappings)> {
  let mut code = vec![];
  let mut mappings = vec![];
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
    comments,
    cm: source_map.clone(),
    wr: Box::new(writer),
  };
  program.emit_with(&mut emitter)?;
  drop(emitter);
  Ok((code, mappings))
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

/// Creates SWC's source file with exactly the buffer indexed by parser spans.
/// SWC consumes a BOM on registration, but parsing already consumed one.
pub fn source_map_for(specifier: &ModuleSpecifier, text: &str) -> Lrc<SourceMap> {
  source_map_with_text(Lrc::new(FileName::Url(specifier.clone())), text.to_owned())
}

fn source_map_with_text(name: Lrc<FileName>, mut source: String) -> Lrc<SourceMap> {
  let map = Lrc::new(SourceMap::default());
  if source.starts_with('\u{feff}') {
    source.insert(0, '\u{feff}');
  }
  map.new_source_file(name, source);
  map
}

/// Give SWC byte-equivalent line breaks when looking up JS locations.
/// Keep the original file for emission, source content and diagnostics.
fn corrected_lines(source: &swc_common::SourceFile) -> Option<Lrc<SourceMap>> {
  source.src.contains(['\u{2028}', '\u{2029}']).then(|| {
    source_map_with_text(
      source.name.clone(),
      source.src.replace(['\u{2028}', '\u{2029}'], "  \n"),
    )
  })
}

pub(crate) fn js_line_map(map: &Lrc<SourceMap>) -> Lrc<SourceMap> {
  map
    .files()
    .first()
    .and_then(|source| corrected_lines(source))
    .unwrap_or_else(|| map.clone())
}

impl SourceMapSettings {
  /// JsWriter counts CR, LF and CRLF, but treats Unicode separators as
  /// single UTF-16 columns. Walk its ordered mapping positions and account
  /// for the missing generated lines without changing any emitted text.
  pub fn encode_output(self, map: &SourceMap, mappings: &mut [(BytePos, LineCol)], code: &str) -> Result<Vec<u8>> {
    if code.contains(['\u{2028}', '\u{2029}']) {
      let mut chars = code.chars().peekable();
      let (mut line, mut column) = (0, 0);
      let (mut extra_lines, mut line_start) = (0, 0);
      for (_, generated) in mappings.iter_mut() {
        while (line, column) < (generated.line, generated.col) {
          let Some(c) = chars.next() else { break };
          match c {
            '\r' | '\n' => {
              if c == '\r' {
                chars.next_if_eq(&'\n');
              }
              line += 1;
              column = 0;
              line_start = 0;
            }
            '\u{2028}' | '\u{2029}' => {
              extra_lines += 1;
              column += 1;
              line_start = column;
            }
            _ => column += c.len_utf16() as u32,
          }
        }
        generated.line += extra_lines;
        generated.col = generated.col.saturating_sub(line_start);
      }
    }
    self.encode(map, mappings)
  }

  /// SWC's line table omits JS line and paragraph separators. For mapping
  /// only, give each separator a newline with the same three-byte footprint
  /// and put the unchanged source back into sourcesContent.
  pub fn encode(self, map: &SourceMap, mappings: &[(BytePos, LineCol)]) -> Result<Vec<u8>> {
    let source = map
      .files()
      .first()
      .cloned()
      .ok_or_else(|| anyhow::anyhow!("Missing source file"))?;
    let inline_sources = self.inline_sources;
    let result = if let Some(lines) = corrected_lines(&source) {
      let mut result = lines.build_source_map(mappings, None, self);
      if inline_sources && result.get_source_count() > 0 {
        result.set_source_contents(0, Some(source.src.clone()));
      }
      result
    } else {
      map.build_source_map(mappings, None, self)
    };
    let mut buffer = vec![];
    result.to_writer(&mut buffer)?;
    Ok(buffer)
  }
}
