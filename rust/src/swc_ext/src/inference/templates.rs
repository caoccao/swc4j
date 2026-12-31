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

//! Which strings belong to a template literal type such as `a${number}`, with the rules of TypeScript.

use swc_atoms::Atom;
use swc_ecma_utils::{Value, num_from_str};

use super::types::{Literal, Type};

/// The texts of a template and the types between them. A string has one text.
pub(crate) type Template = (Vec<Atom>, Vec<Type>);

/// The generic types of TypeScript that change the letters of a string.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum StringCase {
  Capitalize,
  Lowercase,
  Uncapitalize,
  Uppercase,
}

impl StringCase {
  pub fn new(name: &str) -> Option<Self> {
    Some(match name {
      "Capitalize" => Self::Capitalize,
      "Lowercase" => Self::Lowercase,
      "Uncapitalize" => Self::Uncapitalize,
      "Uppercase" => Self::Uppercase,
      _ => return None,
    })
  }

  /// The type after the change. All strings that have the case already are a template with a type of its own.
  pub fn apply(self, ty: &Type) -> Type {
    match ty {
      Type::Literal(Literal::String(text), _) => Type::string(self.change(text)),
      Type::Template(template) => Type::Template(self.change_template(template).into()),
      ty if is_placeholder(ty) => Type::Template((vec![Atom::default(); 2], vec![self.change_type(ty)]).into()),
      ty => ty.clone(),
    }
  }

  fn change(self, text: &str) -> String {
    match self {
      Self::Capitalize => change_first(text, str::to_uppercase),
      Self::Lowercase => text.to_lowercase(),
      Self::Uncapitalize => change_first(text, str::to_lowercase),
      Self::Uppercase => text.to_uppercase(),
    }
  }

  fn change_template(self, (texts, types): &Template) -> Template {
    let (mut texts, mut types) = (texts.clone(), types.clone());
    let is_first = matches!(self, Self::Capitalize | Self::Uncapitalize);
    // Only the first character counts for some of them, which can belong to the first type.
    let has_first = texts.first().is_some_and(|text| !text.is_empty());
    let count = if is_first { 1 } else { texts.len() };
    texts
      .iter_mut()
      .take(count)
      .for_each(|text| *text = self.change(text).into());
    let count = if !is_first {
      types.len()
    } else {
      usize::from(!has_first)
    };
    types.iter_mut().take(count).for_each(|ty| *ty = self.change_type(ty));
    (texts, types)
  }

  /// The change of a type between the texts of a template.
  fn change_type(self, ty: &Type) -> Type {
    let operand = match ty {
      Type::Mapping(mapping) if mapping.0 == self => return ty.clone(),
      Type::BigInt | Type::Number => Type::Template((vec![Atom::default(); 2], vec![ty.clone()]).into()),
      ty => ty.clone(),
    };
    Type::Mapping((self, operand).into())
  }
}

/// Whether a type stands for many texts in a template.
fn is_placeholder(ty: &Type) -> bool {
  matches!(
    ty,
    Type::Any | Type::BigInt | Type::Mapping(_) | Type::Number | Type::String
  )
}

/// Whether a template is a type such as `Uppercase<any>`.
pub(super) fn is_any_case((texts, types): &Template) -> bool {
  let [first] = types.as_slice() else { return false };
  let mut ty = first;
  while let Type::Mapping(mapping) = ty {
    ty = &mapping.1;
  }
  texts.iter().all(|text| text.is_empty()) && *first != Type::Any && *ty == Type::Any
}

/// Changes the first code unit of a string. The half of a surrogate pair has no other case.
fn change_first(text: &str, change: impl Fn(&str) -> String) -> String {
  match text.chars().next() {
    Some(first) if first.len_utf16() == 1 => {
      let (first, rest) = text.split_at(first.len_utf8());
      change(first) + rest
    }
    _ => text.to_owned(),
  }
}

/// Whether all strings of a template belong to another one, if that is known.
pub(super) fn is_part_of(source: &Template, target: &Template) -> Option<bool> {
  let mut types = source.1.iter().chain(&target.1);
  if types.any(|ty| matches!(ty, Type::Parameter(_))) {
    return None;
  }
  let is_single = |template: &Template| template.1.len() == 1 && template.0.iter().all(|text| text.is_empty());
  if is_single(source)
    && is_single(target)
    && matches!(
      (&source.1[0], &target.1[0]),
      (Type::Mapping(_), Type::Any) | (Type::Any, Type::Mapping(_))
    )
  {
    return Some(false);
  }
  if is_single(source) && matches!(source.1[0], Type::Mapping(_)) && !is_single(target) {
    // TypeScript finds no parts in such a type.
    return Some(false);
  }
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
fn is_value_of(part: &Template, ty: &Type) -> Option<bool> {
  let (texts, types) = part;
  Some(match (types.as_slice(), ty) {
    (_, Type::Any | Type::String) => true,
    (_, Type::Template(template)) => return is_part_of(part, template),
    ([Type::Any], _) if texts.iter().all(|text| text.is_empty()) => true,
    ([Type::Mapping(known)], Type::Mapping(mapping)) if texts.iter().all(|text| text.is_empty()) => {
      let operand = match &known.1 {
        Type::Template(template) => (**template).clone(),
        ty => (vec![Atom::default(); 2], vec![ty.clone()]),
      };
      return if known.0 == mapping.0 {
        is_value_of(&operand, &mapping.1)
      } else {
        Some(false)
      };
    }
    (_, Type::Mapping(mapping)) => {
      // The text needs to have the case after all changes, of which the inner ones come first.
      let (mut cases, mut operand) = (vec![mapping.0], &mapping.1);
      while let Type::Mapping(mapping) = operand {
        cases.push(mapping.0);
        operand = &mapping.1;
      }
      let changed = cases
        .iter()
        .rev()
        .fold(part.clone(), |part, case| case.change_template(&part));
      return if changed == *part {
        is_value_of(part, operand)
      } else {
        Some(false)
      };
    }
    ([], Type::BigInt) => is_bigint(&texts[0]),
    ([], Type::Number) => return is_number(&texts[0]),
    ([known], ty) => known == ty && texts.iter().all(|text| text.is_empty()),
    _ => false,
  })
}

/// Whether JavaScript has whitespace or the end of a line in a character. Unicode has other ones, e.g. U+0085.
fn is_space(c: char) -> bool {
  c == '\u{FEFF}' || c != '\u{85}' && c.is_whitespace()
}

/// Whether a text is a finite number for `Number()`. An empty one does not count, unless it has whitespace.
fn is_number(text: &str) -> Option<bool> {
  if text.is_empty() {
    return Some(false);
  }
  let digits = text.trim_matches(is_space);
  let has_prefix = |digits: &str| digits.starts_with('0') && digits[1..].starts_with(['B', 'O', 'X', 'b', 'o', 'x']);
  // A number such as `-0x1` has no sign in a string.
  let is_signed = digits.strip_prefix(['+', '-']).is_some_and(has_prefix);
  if is_signed || digits.contains(char::is_whitespace) {
    return Some(false);
  }
  match num_from_str(digits) {
    Value::Known(value) => Some(value.is_finite()),
    Value::Unknown => None,
  }
}

/// Whether a text is a number for `BigInt()` that a program can also write with the suffix `n`.
fn is_bigint(text: &str) -> bool {
  // TypeScript skips these characters in front of a number.
  let skipped = ['\u{85}', '\u{2028}', '\u{2029}'];
  let text = text.trim_start_matches(skipped);
  let digits = text
    .strip_prefix('-')
    .map_or(text, |digits| digits.trim_start_matches(skipped));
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
pub(super) fn parts(source: &Template, target: &Template) -> Option<Option<Vec<Template>>> {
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
