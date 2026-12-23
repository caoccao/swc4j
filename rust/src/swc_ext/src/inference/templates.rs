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

//! Which strings belong to a template literal type such as `a${number}`, with the rules of TypeScript.

use swc_atoms::Atom;
use swc_ecma_utils::{Value, num_from_str};

use super::types::Type;

/// The texts of a template and the types between them. A string has one text.
pub(crate) type Template = (Vec<Atom>, Vec<Type>);

/// Whether all strings of a template belong to another one, if that is known.
pub(super) fn is_part_of(source: &Template, target: &Template) -> Option<bool> {
  let parts = if source.0 == target.0 {
    let empty = || vec![Atom::default(), Atom::default()];
    Some(source.1.iter().map(|ty| (empty(), vec![ty.clone()])).collect())
  } else {
    parts(source, target)?
  };
  let Some(parts) = parts else { return Some(false) };
  let mut is_part = Some(true);
  for (part, ty) in parts.iter().zip(&target.1) {
    match is_value_of(part, ty) {
      Some(true) => {}
      Some(false) => return Some(false),
      None => is_part = None,
    }
  }
  is_part
}

/// Whether a type between the texts of a template accepts a part of another one.
fn is_value_of((texts, types): &Template, ty: &Type) -> Option<bool> {
  Some(match (types.as_slice(), ty) {
    (_, Type::Any | Type::String) => true,
    ([], Type::BigInt) => is_bigint(&texts[0]),
    // An empty text is no number.
    ([], Type::Number) if texts[0].is_empty() => false,
    ([], Type::Number) => match num_from_str(&texts[0]) {
      Value::Known(value) => value.is_finite(),
      Value::Unknown => return None,
    },
    ([known], ty) => (known.is_any() || known == ty) && texts.iter().all(|text| text.is_empty()),
    _ => false,
  })
}

/// Whether a text is a number for `BigInt()` that a program can also write with the suffix `n`.
fn is_bigint(text: &str) -> bool {
  let digits = text.strip_prefix('-').unwrap_or(text);
  let prefix = digits.get(..2).map(str::to_ascii_lowercase);
  let (digits, radix) = match prefix.as_deref() {
    Some("0b") => (&digits[2..], 2),
    Some("0o") => (&digits[2..], 8),
    Some("0x") => (&digits[2..], 16),
    _ if digits.len() > 1 && digits.starts_with('0') => return false,
    _ => (digits, 10),
  };
  !digits.is_empty() && digits.chars().all(|digit| digit.is_digit(radix))
}

/// The parts of a template that stand for the types between the texts of another one. The inner option is none if the
/// texts do not match.
fn parts(source: &Template, target: &Template) -> Option<Option<Vec<Template>>> {
  let (texts, targets) = (&source.0, &target.0);
  let (Some(first), Some(last), Some(start), Some(end)) =
    (texts.first(), texts.last(), targets.first(), targets.last())
  else {
    return None;
  };
  if texts.len() == 1 && first.len() < start.len() + end.len()
    || !first.starts_with(&**start)
    || !last.ends_with(&**end)
  {
    return Some(None);
  }
  // The end of the last text belongs to the target.
  let text = |index: usize| {
    let text = &*texts[index];
    if index + 1 == texts.len() {
      &text[..text.len() - end.len()]
    } else {
      text
    }
  };
  let mut parts: Vec<Template> = vec![];
  let (mut index, mut position) = (0, start.len());
  let mut add = |index: &mut usize, position: &mut usize, end: usize, end_position: usize| {
    let part = if *index == end {
      (vec![text(end)[*position..end_position].into()], vec![])
    } else {
      let between = texts[*index + 1..end].iter().cloned();
      let texts = std::iter::once(Atom::from(&texts[*index][*position..]))
        .chain(between)
        .chain([text(end)[..end_position].into()]);
      (texts.collect(), source.1[*index..end].to_vec())
    };
    parts.push(part);
    (*index, *position) = (end, end_position);
  };
  for delimiter in &targets[1..targets.len().max(2) - 1] {
    if !delimiter.is_empty() {
      let (mut end, mut start) = (index, position);
      let found = loop {
        if let Some(found) = text(end)[start..].find(&**delimiter) {
          break start + found;
        }
        end += 1;
        start = 0;
        if end == texts.len() {
          return Some(None);
        }
      };
      add(&mut index, &mut position, end, found);
      position += delimiter.len();
    } else if let Some(next) = text(index)[position..].chars().next() {
      if next.len_utf16() > 1 {
        // TypeScript takes one half of the character.
        return None;
      }
      let end = position + next.len_utf8();
      let current = index;
      add(&mut index, &mut position, current, end);
    } else if index + 1 < texts.len() {
      let end = index + 1;
      add(&mut index, &mut position, end, 0);
    } else {
      return Some(None);
    }
  }
  let end = texts.len() - 1;
  add(&mut index, &mut position, end, text(end).len());
  Some(Some(parts))
}
