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

//! Finds out whether an `await` at the end of a line is an operator.
//!
//! The parser takes it for a name that ends its expression. In a module it is an operator whose operand is on the next
//! line, unless it names a member, as in `class A { await }`.

use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};

use swc_common::BytePos;
use swc_ecma_parser::unstable::Token;

/// Hides the line break after each `await` that is an operator from the parser.
#[derive(Clone)]
pub(crate) struct JoinedAwaits {
  /// A position and the bracket around it, so that the next search does not start again.
  known: Cell<(BytePos, BytePos)>,
  /// The brackets around other members, e.g. the ones of a type. The parser fails there.
  members: HashSet<BytePos>,
  tokens: BTreeMap<BytePos, Token>,
}

fn is_opening(token: Token) -> bool {
  matches!(
    token,
    Token::LBrace | Token::LBracket | Token::LParen | Token::TemplateHead | Token::DollarLBrace
  )
}

fn is_closing(token: Token) -> bool {
  matches!(
    token,
    Token::RBrace | Token::RBracket | Token::RParen | Token::TemplateTail
  )
}

/// What is in a pair of braces.
#[derive(Clone, Copy, PartialEq)]
enum Body {
  Block,
  /// The members of a class or an interface.
  Class,
  /// The members of an object or a type, which also have other expressions between them.
  Object,
}

impl JoinedAwaits {
  pub fn new(members: HashSet<BytePos>) -> Self {
    Self {
      known: Default::default(),
      members,
      tokens: BTreeMap::new(),
    }
  }

  pub fn add(&mut self, position: BytePos, token: Token) {
    self.tokens.insert(position, token);
  }

  fn before(&self, position: BytePos) -> impl Iterator<Item = (BytePos, Token)> {
    let tokens = self.tokens.range(..position).rev();
    tokens.map(|(position, token)| (*position, *token))
  }

  /// The start of the innermost bracket around a position, or 0.
  pub fn bracket(&self, position: BytePos) -> BytePos {
    let (known, known_bracket) = self.known.get();
    let mut depth = 0;
    let mut bracket = BytePos(0);
    for (start, token) in self.before(position) {
      if is_closing(token) {
        depth += 1;
      } else if depth == 0 && (is_opening(token) || token == Token::TemplateMiddle) {
        // The middle of a template ends an expression and starts the next one.
        bracket = start;
        break;
      } else if is_opening(token) {
        depth -= 1;
      }
      if start == known && depth == 0 {
        bracket = known_bracket;
        break;
      }
    }
    if position > known {
      self.known.set((position, bracket));
    }
    bracket
  }

  /// The tokens before a `{` tell what it starts.
  fn body(&self, bracket: BytePos) -> Body {
    let mut depth = 0;
    let mut is_first = true;
    for (start, token) in self.before(bracket) {
      let is_first = std::mem::replace(&mut is_first, false);
      match token {
        Token::RBracket | Token::RParen | Token::TemplateTail => depth += 1,
        token if is_opening(token) && depth > 0 => depth -= 1,
        _ if depth > 0 => {}
        Token::Class | Token::Interface => {
          let previous = self.before(start).next();
          let is_name = previous.is_some_and(|(_, token)| matches!(token, Token::Dot | Token::OptionalChain));
          return if is_name { Body::Block } else { Body::Class };
        }
        // An operand or a type follows these tokens.
        Token::Ampersand
        | Token::Comma
        | Token::Eq
        | Token::Extends
        | Token::LBracket
        | Token::LParen
        | Token::Lt
        | Token::Pipe
        | Token::QuestionMark
        | Token::Return
          if is_first =>
        {
          return Body::Object;
        }
        // Otherwise a label or a `case` can have a block.
        Token::Colon if is_first => {
          let outer = self.bracket(start);
          let is_block = match self.tokens.get(&outer) {
            Some(Token::LBrace) => self.body(outer) == Body::Block,
            outer => outer.is_none(),
          };
          return if is_block { Body::Block } else { Body::Object };
        }
        // What the head of a class can have.
        Token::Comma
        | Token::Dot
        | Token::Extends
        | Token::Gt
        | Token::Ident
        | Token::Lt
        | Token::New
        | Token::NoSubstitutionTemplateLiteral
        | Token::Null
        | Token::OptionalChain
        | Token::Super
        | Token::This => {}
        token if token.is_known_ident() => {}
        _ => return Body::Block,
      }
    }
    Body::Block
  }

  /// `o.await` and `#await` are names.
  pub fn is_operator(&self, position: BytePos) -> bool {
    let previous = self.before(position).next().map(|(_, token)| token);
    if matches!(previous, Some(Token::Dot | Token::Hash | Token::OptionalChain)) {
      return false;
    }
    let bracket = self.bracket(position);
    if self.members.contains(&bracket) {
      return false;
    }
    if self.tokens.get(&bracket) != Some(&Token::LBrace) {
      return true;
    }
    match self.body(bracket) {
      Body::Block => true,
      Body::Class => false,
      Body::Object => !matches!(previous, Some(Token::Comma | Token::LBrace | Token::Semi)),
    }
  }
}
