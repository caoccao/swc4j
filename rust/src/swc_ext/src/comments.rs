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

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use swc_common::comments::{Comment, SingleThreadedComments, SingleThreadedCommentsMapInner};

/// The comments of a parsed file. Unlike swc's `SingleThreadedComments`, this
/// can be shared between threads, because it never changes after parsing.
#[derive(Debug, Clone)]
pub struct ParsedComments {
  leading: Arc<SingleThreadedCommentsMapInner>,
  trailing: Arc<SingleThreadedCommentsMapInner>,
}

impl ParsedComments {
  pub(crate) fn new(comments: SingleThreadedComments) -> Self {
    let (leading, trailing) = comments.take_all();
    ParsedComments {
      leading: Arc::new(leading.take()),
      trailing: Arc::new(trailing.take()),
    }
  }

  /// The comments before a position, keyed by that position.
  pub fn leading_map(&self) -> &SingleThreadedCommentsMapInner {
    &self.leading
  }

  /// The comments after a position, keyed by that position.
  pub fn trailing_map(&self) -> &SingleThreadedCommentsMapInner {
    &self.trailing
  }

  /// All comments, sorted by position.
  pub fn get_vec(&self) -> Vec<Comment> {
    let mut comments: Vec<Comment> = self
      .leading
      .values()
      .chain(self.trailing.values())
      .flat_map(|comments| comments.iter().cloned())
      .collect();
    comments.sort_by_key(|comment| comment.span.lo);
    comments
  }

  /// Keep the captured comments intact. A source map directive describes
  /// the input and must not be copied to regenerated code.
  pub fn for_emit(&self) -> SingleThreadedComments {
    let comments = self.to_single_threaded();
    {
      let (mut leading, mut trailing) = comments.borrow_all_mut();
      for map in [&mut leading, &mut trailing] {
        map.retain(|_, list| {
          list.retain(|comment| !is_source_map_directive(comment));
          !list.is_empty()
        });
      }
    }
    comments
  }

  /// All comments that the regenerated code keeps, sorted by position.
  pub(crate) fn for_emit_vec(&self) -> Vec<Comment> {
    let mut comments = self.get_vec();
    comments.retain(|comment| !is_source_map_directive(comment));
    comments.dedup_by_key(|comment| comment.span.lo);
    comments
  }

  /// A copy that swc's transforms and code generator can use.
  pub fn to_single_threaded(&self) -> SingleThreadedComments {
    SingleThreadedComments::from_leading_and_trailing(
      Rc::new(RefCell::new((*self.leading).clone())),
      Rc::new(RefCell::new((*self.trailing).clone())),
    )
  }
}

fn is_source_map_directive(comment: &Comment) -> bool {
  comment
    .text
    .trim_start()
    .strip_prefix(['#', '@'])
    .is_some_and(|text| text.trim_start().starts_with("sourceMappingURL="))
}
