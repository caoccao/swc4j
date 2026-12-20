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

use std::collections::BTreeMap;
use std::sync::OnceLock;

use anyhow::Result;
use jni::objects::{Global, JClass, JMethodID, JObject};
use jni::signature::RuntimeMethodSignature;
use jni::strings::JNIString;
use jni::Env;
use swc_ext::swc::common::source_map::SmallPos;
use swc_ext::swc::common::{BytePos, Span};

use crate::jni_utils::*;

#[derive(Debug, Copy, Clone)]
#[derive(Default)]
pub struct SpanEx {
  pub start: u32,
  pub end: u32,
  pub line: u32,
  pub column: u32,
}


impl ToJava for SpanEx {
  fn to_java<'local, 'a>(&self, env: &mut Env<'local>) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    JAVA_CLASS_SPAN.get().unwrap().construct(
      env,
      self.start as i32,
      self.end as i32,
      self.line as i32,
      self.column as i32,
    )
  }
}

pub trait RegisterWithMap<Map> {
  fn register_with_map(&self, map: &'_ mut Map);
}

pub trait ToJavaWithMap<Map> {
  fn to_java_with_map<'local, 'a>(&self, env: &mut Env<'local>, map: &'_ Map) -> Result<JObject<'a>>
  where
    'local: 'a;
}

#[derive(Debug)]
pub struct ByteToIndexMap {
  map: BTreeMap<usize, SpanEx>,
}

impl Default for ByteToIndexMap {
    fn default() -> Self {
        Self::new()
    }
}

impl ByteToIndexMap {
  pub fn new() -> Self {
    ByteToIndexMap { map: BTreeMap::new() }
  }

  /// The index of a byte position in the text, whose positions start at 1, or
  /// `None` for the dummy position 0 of a node without a span, such as a node
  /// that a plugin created.
  fn index(byte_pos: &BytePos) -> Option<usize> {
    byte_pos.to_usize().checked_sub(1)
  }

  /// The span of a byte position. The dummy position has the dummy span,
  /// whose start, end, line and column are 0.
  pub fn get_span_ex_by_byte_pos(&self, byte_pos: &BytePos) -> SpanEx {
    match Self::index(byte_pos) {
      Some(index) => *self
        .map
        .get(&index)
        .unwrap_or_else(|| panic!("Couldn't find {index}")),
      None => SpanEx::default(),
    }
  }

  pub fn get_span_ex_by_span(&self, span: &Span) -> SpanEx {
    let span_start = self.get_span_ex_by_byte_pos(&span.lo());
    let span_end = self.get_span_ex_by_byte_pos(&span.hi());
    SpanEx {
      start: span_start.start,
      end: span_end.end,
      line: span_start.line,
      column: span_start.column,
    }
  }

  pub fn register_by_byte_pos(&mut self, byte_pos: &BytePos) {
    if let Some(index) = Self::index(byte_pos) {
      self.map.entry(index).or_default();
    }
  }

  pub fn register_by_span(&mut self, span: &Span) {
    self.register_by_byte_pos(&span.lo());
    self.register_by_byte_pos(&span.hi());
  }

  pub fn update(&mut self, key: &usize, position: u32, line: u32, column: u32) {
    if let Some(v) = self.map.get_mut(key) {
      v.start = position;
      v.end = position;
      v.line = line;
      v.column = column;
    }
  }

  /// Maps the registered byte positions of a text to the positions in the
  /// Java string, which count UTF-16 code units, so that a character outside
  /// the Basic Multilingual Plane counts twice. The columns count characters.
  /// A line ends at a line feed, a carriage return, U+2028 or U+2029, as in
  /// JavaScript, and a CRLF ends one line.
  pub fn update_by_str(&mut self, s: &str) {
    let mut utf8_byte_length: usize = 0;
    let mut utf16_index = 0u32;
    let mut line = 1u32;
    let mut column = 1u32;
    let mut after_carriage_return = false;
    s.chars().for_each(|c| {
      self.update(&utf8_byte_length, utf16_index, line, column);
      utf8_byte_length += c.len_utf8();
      utf16_index += c.len_utf16() as u32;
      match c {
        // The carriage return before it has ended the line.
        '\n' if after_carriage_return => {}
        '\n' | '\r' | '\u{2028}' | '\u{2029}' => {
          line += 1;
          column = 1;
        }
        _ => column += 1,
      }
      after_carriage_return = c == '\r';
    });
    column = 1;
    self.update(&utf8_byte_length, utf16_index, line, column);
  }
}

// Scoped to one plugin reconstruction. Nested JNI calls restore the previous
// mapping and parallel calls on other threads use their own source text.
scoped_tls::scoped_thread_local!(static BYTE_POSITIONS: Vec<BytePos>);

pub fn with_source_positions<T>(source: &str, read: impl FnOnce() -> T) -> T {
  let mut positions = Vec::with_capacity(source.len() + 1);
  for (byte, ch) in source.char_indices() {
    positions.push(BytePos(byte as u32 + 1));
    if ch.len_utf16() == 2 {
      positions.push(BytePos(0)); // Inside a surrogate pair.
    }
  }
  positions.push(BytePos(source.len() as u32 + 1));
  BYTE_POSITIONS.set(&positions, read)
}

pub fn span_from_java(env: &mut Env<'_>, obj: JObject<'_>) -> Result<Span> {
  let class = JAVA_CLASS_SPAN.get().unwrap();
  let start = class.get_start(env, &obj)?;
  let end = class.get_end(env, &obj)?;
  delete_local_ref!(env, obj);
  if start < 0 || end < start || !BYTE_POSITIONS.is_set() {
    return Ok(Span::default());
  }
  Ok(BYTE_POSITIONS.with(|positions| {
    match (positions.get(start as usize), positions.get(end as usize)) {
      (Some(&lo), Some(&hi)) if lo.0 != 0 && hi.0 != 0 => Span::new(lo, hi),
      _ => Span::default(),
    }
  }))
}

/* JavaSwc4jSpan Begin */
#[allow(dead_code)]
struct JavaSwc4jSpan {
  class: Global<JClass<'static>>,
  method_construct: JMethodID,
  method_get_column: JMethodID,
  method_get_end: JMethodID,
  method_get_line: JMethodID,
  method_get_start: JMethodID,
}

#[allow(dead_code)]
impl JavaSwc4jSpan {
  pub fn new<'local>(env: &mut Env<'local>) -> Self {
    let class = env
      .find_class(JNIString::from("com/caoccao/swc4j/span/Swc4jSpan"))
      .expect("Couldn't find class Swc4jSpan");
    let class = env
      .new_global_ref(class)
      .expect("Couldn't globalize class Swc4jSpan");
    let method_construct = env
      .get_method_id(
        &class,
        JNIString::from("<init>"),
        RuntimeMethodSignature::from_str("(IIII)V").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jSpan::new");
    let method_get_column = env
      .get_method_id(
        &class,
        JNIString::from("getColumn"),
        RuntimeMethodSignature::from_str("()I").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jSpan.getColumn");
    let method_get_end = env
      .get_method_id(
        &class,
        JNIString::from("getEnd"),
        RuntimeMethodSignature::from_str("()I").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jSpan.getEnd");
    let method_get_line = env
      .get_method_id(
        &class,
        JNIString::from("getLine"),
        RuntimeMethodSignature::from_str("()I").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jSpan.getLine");
    let method_get_start = env
      .get_method_id(
        &class,
        JNIString::from("getStart"),
        RuntimeMethodSignature::from_str("()I").unwrap().method_signature(),
      )
      .expect("Couldn't find method Swc4jSpan.getStart");
    JavaSwc4jSpan {
      class,
      method_construct,
      method_get_column,
      method_get_end,
      method_get_line,
      method_get_start,
    }
  }

  pub fn construct<'local, 'a>(
    &self,
    env: &mut Env<'local>,
    start: i32,
    end: i32,
    line: i32,
    column: i32,
  ) -> Result<JObject<'a>>
  where
    'local: 'a,
  {
    let start = int_to_jvalue!(start);
    let end = int_to_jvalue!(end);
    let line = int_to_jvalue!(line);
    let column = int_to_jvalue!(column);
    let return_value = call_as_construct!(
        env,
        &self.class,
        self.method_construct,
        &[start, end, line, column],
        "Swc4jSpan construct()"
      )?;
    Ok(return_value)
  }

  pub fn get_column<'local>(
    &self,
    env: &mut Env<'local>,
    obj: &JObject<'_>,
  ) -> Result<i32>
  {
    let return_value = call_as_int!(
        env,
        obj,
        self.method_get_column,
        &[],
        "int get_column()"
      )?;
    Ok(return_value)
  }

  pub fn get_end<'local>(
    &self,
    env: &mut Env<'local>,
    obj: &JObject<'_>,
  ) -> Result<i32>
  {
    let return_value = call_as_int!(
        env,
        obj,
        self.method_get_end,
        &[],
        "int get_end()"
      )?;
    Ok(return_value)
  }

  pub fn get_line<'local>(
    &self,
    env: &mut Env<'local>,
    obj: &JObject<'_>,
  ) -> Result<i32>
  {
    let return_value = call_as_int!(
        env,
        obj,
        self.method_get_line,
        &[],
        "int get_line()"
      )?;
    Ok(return_value)
  }

  pub fn get_start<'local>(
    &self,
    env: &mut Env<'local>,
    obj: &JObject<'_>,
  ) -> Result<i32>
  {
    let return_value = call_as_int!(
        env,
        obj,
        self.method_get_start,
        &[],
        "int get_start()"
      )?;
    Ok(return_value)
  }
}
/* JavaSwc4jSpan End */

static JAVA_CLASS_SPAN: OnceLock<JavaSwc4jSpan> = OnceLock::new();

pub fn init<'local>(env: &mut Env<'local>) {
  log::debug!("init()");
  unsafe {
    JAVA_CLASS_SPAN.set(JavaSwc4jSpan::new(env)).unwrap_unchecked();
  }
}
