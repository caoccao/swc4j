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

use std::collections::HashSet;

use swc_common::BytePos;
use swc_ecma_parser::unstable::Token;

/// Hides the line break after each `await` that is an operator from the parser.
#[derive(Clone)]
pub(crate) struct JoinedAwaits {
  /// The brackets around other members, e.g. the ones of a type. The parser fails there.
  members: HashSet<BytePos>,
  /// The tokens before the current position, in the order of the source.
  tokens: Vec<Read>,
}

#[derive(Clone, Copy)]
struct Read {
  brace: Brace,
  /// The index of the innermost bracket around the token. For the end of a bracket, it is the bracket itself.
  bracket: Option<usize>,
  position: BytePos,
  token: Token,
}

/// What a `{` starts.
#[derive(Clone, Copy)]
struct Brace {
  body: Body,
  /// The index of the first token, if this is the body of a class or a function.
  head: Option<usize>,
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

/// The parts of a template end with `${`, except for the last one. The `}` is a token of its own.
fn is_opening(token: Token) -> bool {
  matches!(
    token,
    Token::LBrace | Token::LBracket | Token::LParen | Token::TemplateHead | Token::TemplateMiddle
  )
}

fn is_closing(token: Token) -> bool {
  matches!(token, Token::RBrace | Token::RBracket | Token::RParen)
}

impl JoinedAwaits {
  pub fn new(members: HashSet<BytePos>) -> Self {
    Self {
      members,
      tokens: vec![],
    }
  }

  /// Adds the next token. The parser can go back and read some of them again.
  pub fn add(&mut self, position: BytePos, token: Token) {
    while self.tokens.pop_if(|last| last.position >= position).is_some() {}
    let outer = |index: Option<usize>| index.and_then(|index| self.tokens[index].bracket);
    let bracket = match self.tokens.last() {
      Some(last) if is_opening(last.token) => Some(self.tokens.len() - 1),
      Some(last) if is_closing(last.token) => outer(last.bracket),
      Some(last) => last.bracket,
      None => None,
    };
    let brace = if token == Token::LBrace {
      self.brace(bracket)
    } else {
      Brace {
        body: Body::Block,
        head: None,
      }
    };
    self.tokens.push(Read {
      brace,
      bracket,
      position,
      token,
    });
  }

  fn index_of(&self, position: BytePos) -> usize {
    self.tokens.partition_point(|token| token.position < position)
  }

  /// The start of the innermost bracket around a position, or 0.
  pub fn bracket(&self, position: BytePos) -> BytePos {
    let bracket = self.tokens.get(self.index_of(position)).and_then(|token| token.bracket);
    bracket.map_or(BytePos(0), |index| self.tokens[index].position)
  }

  fn token(&self, index: Option<usize>) -> Option<Token> {
    index.and_then(|index| self.tokens.get(index)).map(|token| token.token)
  }

  /// The tokens before a `{` tell what it starts. All of them were read, and `bracket` is around it.
  fn brace(&self, bracket: Option<usize>) -> Brace {
    let block = Brace {
      body: Body::Block,
      head: None,
    };
    let object = Brace {
      body: Body::Object,
      ..block
    };
    match self.tokens.last().map(|token| token.token) {
      // An operand or a type follows these tokens.
      Some(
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
        | Token::TemplateHead
        | Token::TemplateMiddle,
      ) => return object,
      // Otherwise a label or a `case` can have a block.
      Some(Token::Colon) => {
        let outer = bracket.map(|index| &self.tokens[index]);
        let is_block = outer.is_none_or(|outer| outer.token == Token::LBrace && outer.brace.body == Body::Block);
        return if is_block { block } else { object };
      }
      _ => {}
    }
    if let Some(head) = self.function_head() {
      return Brace {
        head: Some(head),
        ..block
      };
    }
    let mut end = self.tokens.len();
    while let Some(index) = end.checked_sub(1) {
      let token = self.tokens[index];
      end = index;
      match token.token {
        Token::Class | Token::Interface => {
          let previous = self.token(index.checked_sub(1));
          return if matches!(previous, Some(Token::Dot | Token::OptionalChain)) {
            block
          } else {
            Brace {
              body: Body::Class,
              head: Some(index),
            }
          };
        }
        // The base class can have braces of its own, e.g. in `class A extends class {} {}`.
        Token::RBrace if self.token(token.bracket) == Some(Token::LBrace) => {
          let Some(start) = token.bracket else { return block };
          let Brace { body, head } = self.tokens[start].brace;
          end = match head {
            Some(head) if matches!(self.token(head.checked_sub(1)), Some(Token::Extends | Token::New)) => head,
            None if body == Body::Object => start,
            _ => return block,
          };
        }
        closing if is_closing(closing) => match token.bracket {
          Some(start) => end = start,
          None => return block,
        },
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
        | Token::TemplateTail
        | Token::This => {}
        token if token.is_known_ident() => {}
        _ => return block,
      }
    }
    block
  }

  /// The start of a function whose body comes next, e.g. `async function* f(a, b)`.
  fn function_head(&self) -> Option<usize> {
    let params = self.tokens.last().filter(|token| token.token == Token::RParen)?;
    let mut index = params.bracket?.checked_sub(1)?;
    if self.tokens[index].token != Token::Function && self.tokens[index].token != Token::Asterisk {
      index = index.checked_sub(1)?;
    }
    if self.tokens[index].token == Token::Asterisk {
      index = index.checked_sub(1)?;
    }
    if self.tokens[index].token != Token::Function {
      return None;
    }
    let is_async = |index: &usize| self.tokens[*index].token == Token::Async;
    Some(index.checked_sub(1).filter(is_async).unwrap_or(index))
  }

  /// `o.await` and `#await` are names.
  pub fn is_operator(&self, position: BytePos) -> bool {
    let index = self.index_of(position);
    let previous = self.token(index.checked_sub(1));
    if matches!(previous, Some(Token::Dot | Token::Hash | Token::OptionalChain)) {
      return false;
    }
    let Some(bracket) = self.tokens.get(index).and_then(|token| token.bracket) else {
      return true;
    };
    let bracket = &self.tokens[bracket];
    if self.members.contains(&bracket.position) {
      return false;
    }
    if bracket.token != Token::LBrace {
      return true;
    }
    match bracket.brace.body {
      Body::Block => true,
      Body::Class => false,
      Body::Object => !matches!(previous, Some(Token::Comma | Token::LBrace | Token::Semi)),
    }
  }
}
