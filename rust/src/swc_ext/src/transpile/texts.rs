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
//! The texts in a program, which can be names of its variables and properties.

use swc_ecma_ast::*;
use swc_ecma_utils::number::ToJsString;

use crate::inference::skip_assertions;

enum Constant {
  Number(f64),
  Text(String),
}

impl Constant {
  fn text(self) -> String {
    match self {
      Self::Number(value) => value.to_js_string(),
      Self::Text(text) => text,
    }
  }

  fn add(self, right: Self) -> Self {
    match (self, right) {
      (Self::Number(a), Self::Number(b)) => Self::Number(a + b),
      (left, right) => Self::Text(left.text() + &right.text()),
    }
  }
}

/// Keep additions numeric until a string operand makes them concatenations.
fn constant(expr: &Expr) -> Option<Constant> {
  match skip_assertions(expr) {
    Expr::Bin(bin) if bin.op == BinaryOp::Add => {
      let mut parts = vec![constant(&bin.right)?];
      let mut left = &*bin.left;
      while let Expr::Bin(bin) = skip_assertions(left)
        && bin.op == BinaryOp::Add
      {
        parts.push(constant(&bin.right)?);
        left = &bin.left;
      }
      Some(parts.into_iter().rev().fold(constant(left)?, Constant::add))
    }
    Expr::Lit(Lit::Num(number)) => Some(Constant::Number(number.value)),
    Expr::Lit(Lit::Str(text)) => Some(Constant::Text(text.value.to_string_lossy().into_owned())),
    Expr::Tpl(template) => template_text(template).map(Constant::Text),
    _ => None,
  }
}

pub(super) fn constant_text(expr: &Expr) -> Option<String> {
  constant(expr).map(Constant::text)
}

/// The text of a template without other values.
pub(super) fn template_text(template: &Tpl) -> Option<String> {
  let mut exprs = template.exprs.iter();
  let mut result = String::new();
  for text in &template.quasis {
    result += &text.cooked.as_ref()?.to_string_lossy();
    if let Some(expr) = exprs.next() {
      result += &constant_text(expr)?;
    }
  }
  Some(result)
}

/// The texts in `"a" + "b" + c + "d"`, which are `"ab"` and `"d"`, and its other parts.
pub(super) fn split_texts(bin: &BinExpr) -> (Vec<String>, Vec<&Expr>) {
  if bin.op != BinaryOp::Add {
    return (vec![], vec![&bin.left, &bin.right]);
  }
  let mut texts = vec![];
  let mut others = vec![];
  let mut parts = vec![&*bin.right];
  let mut left = &*bin.left;
  while let Expr::Bin(bin) = skip_assertions(left)
    && bin.op == BinaryOp::Add
  {
    parts.push(&bin.right);
    left = &bin.left;
  }
  parts.push(left);
  let mut current: Option<Constant> = None;
  for part in parts.into_iter().rev() {
    match constant(part) {
      Some(right) => {
        current = Some(match current {
          Some(left) => left.add(right),
          None => right,
        })
      }
      None => {
        texts.extend(current.take().map(Constant::text));
        others.push(part);
        // After an unknown operand the known suffix may be concatenated as text.
        current = Some(Constant::Text(String::new()));
      }
    }
  }
  texts.extend(current.map(Constant::text));
  (texts, others)
}

/// Finds the names in a text. An escape sequence can be a part of a name, or of a string in the code of an `eval()`.
pub(super) fn read_words(text: &str, mut read: impl FnMut(&str)) {
  let mut read_all = |text: &str| {
    let words = text.split(|c| !Ident::is_valid_continue(c));
    words.filter(|word| !word.is_empty()).for_each(&mut read);
  };
  read_all(text);
  if text.contains('\\') {
    read_all(&unescaped(text));
  }
}

/// Reads the number at the end of a reversed text.
fn take_digits(rest: &mut Vec<char>, radix: u32, count: usize) -> Option<u32> {
  let mut code = None;
  for _ in 0..count {
    let Some(digit) = rest.last().and_then(|c| c.to_digit(radix)) else {
      break;
    };
    rest.pop();
    // This is larger than any character.
    code = Some((code.unwrap_or(0) * radix + digit).min(0x11_0000));
  }
  code
}

/// The text without its escape sequences, and also without the ones that they make.
pub(super) fn unescaped(text: &str) -> String {
  let mut rest: Vec<char> = text.chars().rev().collect();
  let mut result = String::with_capacity(text.len());
  while let Some(c) = rest.pop() {
    if c != '\\' {
      result.push(c);
      continue;
    }
    let Some(c) = rest.pop() else { break };
    let code = match c {
      '0'..='7' => {
        rest.push(c);
        take_digits(&mut rest, 8, 3)
      }
      'u' if rest.last() == Some(&'{') => {
        rest.pop();
        let code = take_digits(&mut rest, 16, usize::MAX);
        rest.pop_if(|c| *c == '}');
        code
      }
      'u' => take_digits(&mut rest, 16, 4),
      'x' => take_digits(&mut rest, 16, 2),
      'b' | 'f' | 'n' | 'r' | 't' | 'v' => None,
      '\n' | '\r' | '\u{2028}' | '\u{2029}' => {
        rest.pop_if(|next| c == '\r' && *next == '\n');
        continue;
      }
      c => Some(c.into()),
    };
    // Anything else ends a name. The result can start the next escape sequence.
    rest.push(code.and_then(char::from_u32).unwrap_or(' '));
  }
  result
}
