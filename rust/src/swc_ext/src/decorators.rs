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

//! Finds decorators at positions where no JavaScript or TypeScript can have them, and removes the ones of declarations
//! that have no code.
//!
//! The parser reads decorators before any statement and any member of a class, and drops them if the syntax tree has no
//! place for them, e.g. before a constructor. It keeps other ones that are errors in TypeScript, e.g. before an overload.

use std::collections::HashSet;

use swc_common::{BytePos, Span, Spanned, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith};

use crate::skipped_lines::skip_space;
use crate::symbols::{MemberName, Symbols, member_name};

/// The invalid decorators, of all the ones that start at some positions.
pub(crate) fn invalid_decorators(program: &Program, positions: &[BytePos]) -> Vec<Span> {
  if positions.is_empty() {
    return vec![];
  }
  let mut valid = ValidDecorators::default();
  program.visit_with(&mut valid);
  let invalid = positions.iter().filter(|position| !valid.0.contains(position));
  invalid
    .map(|position| Span::new(*position, *position + BytePos(1)))
    .collect()
}

/// The decorators of classes, of their members and of the parameters there. An overload has none.
#[derive(Default)]
struct ValidDecorators(HashSet<BytePos>);

impl ValidDecorators {
  fn add(&mut self, decorators: &[Decorator]) {
    self.0.extend(decorators.iter().map(|decorator| decorator.span.lo));
  }

  /// The decorators of a method and of its parameters.
  fn method(&mut self, function: &Function) {
    if function.body.is_none() {
      return;
    }
    self.add(&function.decorators);
    for param in &function.params {
      let is_this = param.pat.as_ident().is_some_and(|id| id.sym == "this");
      if !is_this {
        self.add(&param.decorators);
      }
    }
  }
}

impl Visit for ValidDecorators {
  fn visit_auto_accessor(&mut self, accessor: &AutoAccessor) {
    self.add(&accessor.decorators);
    accessor.visit_children_with(self);
  }

  fn visit_class(&mut self, class: &Class) {
    self.add(&class.decorators);
    class.visit_children_with(self);
  }

  fn visit_class_method(&mut self, method: &ClassMethod) {
    self.method(&method.function);
    method.visit_children_with(self);
  }

  fn visit_class_prop(&mut self, prop: &ClassProp) {
    self.add(&prop.decorators);
    prop.visit_children_with(self);
  }

  fn visit_constructor(&mut self, constructor: &Constructor) {
    if constructor.body.is_some() {
      for param in &constructor.params {
        self.add(match param {
          ParamOrTsParamProp::Param(param) => &param.decorators,
          ParamOrTsParamProp::TsParamProp(param) => &param.decorators,
        });
      }
    }
    constructor.visit_children_with(self);
  }

  fn visit_private_method(&mut self, method: &PrivateMethod) {
    self.method(&method.function);
    method.visit_children_with(self);
  }

  fn visit_private_prop(&mut self, prop: &PrivateProp) {
    self.add(&prop.decorators);
    prop.visit_children_with(self);
  }
}

/// The accessors with the modifier `declare`, which TypeScript does not allow. The syntax tree has no place for it.
pub(crate) fn declared_accessors(program: &Program, text: &str) -> Vec<Span> {
  let mut accessors = DeclaredAccessors { found: vec![], text };
  if text.contains("declare") && text.contains("accessor") {
    program.visit_with(&mut accessors);
  }
  accessors.found
}

struct DeclaredAccessors<'a> {
  found: Vec<Span>,
  text: &'a str,
}

impl Visit for DeclaredAccessors<'_> {
  fn visit_auto_accessor(&mut self, accessor: &AutoAccessor) {
    let start = accessor.decorators.last().map_or(accessor.span.lo, |last| last.span.hi);
    let end = match &accessor.key {
      Key::Private(key) => key.span.lo,
      Key::Public(key) => key.span_lo(),
    };
    let (mut offset, end) = (start.0 as usize - 1, end.0 as usize - 1);
    // Only modifiers and comments are before the key.
    while let Some(rest) = self.text.get(offset..end) {
      let word = skip_space(rest, 0);
      let length = rest[word..].find(|c: char| !c.is_ascii_alphabetic());
      let length = length.unwrap_or(rest.len() - word);
      if length == 0 {
        break;
      }
      offset += word;
      if &rest[word..word + length] == "declare" {
        let lo = BytePos(offset as u32 + 1);
        self.found.push(Span::new(lo, lo + BytePos(length as u32)));
      }
      offset += length;
    }
    accessor.visit_children_with(self);
  }
}

/// The decorators that the selected kind of decorators does not allow, and why.
pub(crate) fn unsupported_decorators(
  module: &Module,
  is_legacy: bool,
  unresolved: SyntaxContext,
) -> Vec<(Span, &'static str)> {
  let mut unsupported = UnsupportedDecorators {
    accessors: vec![],
    errors: vec![],
    is_legacy,
    namespace: None,
  };
  module.visit_with(&mut unsupported);
  let UnsupportedDecorators {
    accessors, mut errors, ..
  } = unsupported;
  errors.extend(repeated_accessors(module, &accessors, unresolved));
  errors
}

/// A getter and a setter with the same name share one descriptor, so only one of them can have legacy decorators. The
/// name can also be a constant or a symbol.
fn repeated_accessors(
  module: &Module,
  classes: &[DecoratedAccessors],
  unresolved: SyntaxContext,
) -> Vec<(Span, &'static str)> {
  let mut variables = Variables::default();
  let mut symbols = None;
  let has_entity = |class: &DecoratedAccessors| {
    let is_entity = |accessor: &Accessor| matches!(member_name(&accessor.key), MemberName::Entity(_));
    class.accessors.len() > 1 && class.accessors.iter().any(is_entity)
  };
  if classes.iter().any(has_entity) {
    module.visit_with(&mut variables);
    let mut known = Symbols::new(&module.body, unresolved);
    for (namespace, stmt) in &variables.found {
      let block = namespace.and_then(|body| known.namespace_block(body));
      known.block_locals(block.unwrap_or_default(), std::slice::from_ref(stmt));
    }
    symbols = Some(known);
  }
  let mut errors = vec![];
  for class in classes {
    let mut names = HashSet::new();
    for accessor in &class.accessors {
      let name = match (member_name(&accessor.key), &mut symbols) {
        (MemberName::Known(name), _) => Some(name),
        (MemberName::Entity(key), Some(symbols)) => {
          let block = class.namespace.and_then(|body| symbols.namespace_block(body));
          symbols.key_name(block.unwrap_or_default(), key)
        }
        _ => None,
      };
      if name.is_some_and(|name| !names.insert((accessor.is_static, name))) {
        let message = "Decorators cannot be applied to multiple get/set accessors of the same name";
        errors.push((accessor.decorator, message));
      }
    }
  }
  errors
}

/// An accessor with a decorator.
struct Accessor {
  decorator: Span,
  is_static: bool,
  key: PropName,
}

/// The decorated accessors of a class, and the namespace around it.
struct DecoratedAccessors {
  accessors: Vec<Accessor>,
  namespace: Option<Span>,
}

/// The declarations of variables in functions, and the namespaces around them.
#[derive(Default)]
struct Variables {
  found: Vec<(Option<Span>, Stmt)>,
  in_function: bool,
  namespace: Option<Span>,
}

impl Variables {
  fn with_function(&mut self, visit: impl FnOnce(&mut Self)) {
    let parent = std::mem::replace(&mut self.in_function, true);
    visit(self);
    self.in_function = parent;
  }
}

impl Visit for Variables {
  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    self.with_function(|this| arrow.visit_children_with(this));
  }

  fn visit_constructor(&mut self, constructor: &Constructor) {
    self.with_function(|this| constructor.visit_children_with(this));
  }

  fn visit_function(&mut self, function: &Function) {
    self.with_function(|this| function.visit_children_with(this));
  }

  fn visit_static_block(&mut self, block: &StaticBlock) {
    self.with_function(|this| block.visit_children_with(this));
  }

  fn visit_stmt(&mut self, stmt: &Stmt) {
    if self.in_function && matches!(stmt, Stmt::Decl(Decl::Var(_))) {
      self.found.push((self.namespace, stmt.clone()));
    }
    stmt.visit_children_with(self);
  }

  fn visit_ts_module_block(&mut self, body: &TsModuleBlock) {
    let parent = self.namespace.replace(body.span);
    body.visit_children_with(self);
    self.namespace = parent;
  }
}

struct UnsupportedDecorators {
  /// The classes with accessors that have legacy decorators.
  accessors: Vec<DecoratedAccessors>,
  errors: Vec<(Span, &'static str)>,
  is_legacy: bool,
  namespace: Option<Span>,
}

impl UnsupportedDecorators {
  fn add(&mut self, decorators: &[Decorator], message: &'static str) {
    self
      .errors
      .extend(decorators.first().map(|decorator| (decorator.span, message)));
  }

  /// A legacy decorator gets the name of the member, which no code outside of the class can use.
  fn private(&mut self, decorators: &[Decorator]) {
    if self.is_legacy {
      self.add(decorators, "A private member cannot have a legacy decorator");
    }
  }

  /// Nothing is left of these fields at runtime. Legacy decorators run nevertheless.
  fn erased(&mut self, decorators: &[Decorator]) {
    if !self.is_legacy {
      self.add(decorators, "A field without code cannot have a decorator");
    }
  }
}

impl Visit for UnsupportedDecorators {
  fn visit_class(&mut self, class: &Class) {
    if self.is_legacy {
      let accessors = class.body.iter().filter_map(|member| match member {
        ClassMember::Method(method) if method.kind != MethodKind::Method => Some(Accessor {
          decorator: method.function.decorators.first()?.span,
          is_static: method.is_static,
          key: method.key.clone(),
        }),
        _ => None,
      });
      let accessors: Vec<_> = accessors.collect();
      if accessors.len() > 1 {
        self.accessors.push(DecoratedAccessors {
          accessors,
          namespace: self.namespace,
        });
      }
    }
    class.visit_children_with(self);
  }

  fn visit_auto_accessor(&mut self, accessor: &AutoAccessor) {
    if accessor.key.is_private() {
      self.private(&accessor.decorators);
    }
    if accessor.is_abstract {
      self.erased(&accessor.decorators);
    }
    accessor.visit_children_with(self);
  }

  fn visit_class_prop(&mut self, prop: &ClassProp) {
    if prop.is_abstract || prop.declare {
      self.erased(&prop.decorators);
    }
    prop.visit_children_with(self);
  }

  fn visit_private_method(&mut self, method: &PrivateMethod) {
    self.private(&method.function.decorators);
    method
      .function
      .params
      .iter()
      .for_each(|param| self.private(&param.decorators));
    method.visit_children_with(self);
  }

  fn visit_private_prop(&mut self, prop: &PrivateProp) {
    self.private(&prop.decorators);
    prop.visit_children_with(self);
  }

  fn visit_ts_module_block(&mut self, body: &TsModuleBlock) {
    let parent = self.namespace.replace(body.span);
    body.visit_children_with(self);
    self.namespace = parent;
  }
}

/// Removes the decorators of ambient classes, e.g. of `declare class C { @d x: number }`. No code runs for them.
#[derive(Default)]
pub(crate) struct AmbientDecorators {
  is_ambient: bool,
}

impl AmbientDecorators {
  fn with_ambient(&mut self, is_ambient: bool, visit: impl FnOnce(&mut Self)) {
    let parent = self.is_ambient;
    self.is_ambient |= is_ambient;
    visit(self);
    self.is_ambient = parent;
  }
}

impl VisitMut for AmbientDecorators {
  fn visit_mut_class_decl(&mut self, class: &mut ClassDecl) {
    self.with_ambient(class.declare, |this| class.visit_mut_children_with(this));
  }

  fn visit_mut_decorators(&mut self, decorators: &mut Vec<Decorator>) {
    if self.is_ambient {
      decorators.clear();
    }
    decorators.visit_mut_children_with(self);
  }

  fn visit_mut_ts_module_decl(&mut self, module: &mut TsModuleDecl) {
    let is_ambient = module.declare || module.global || module.id.is_str();
    self.with_ambient(is_ambient, |this| module.visit_mut_children_with(this));
  }
}
