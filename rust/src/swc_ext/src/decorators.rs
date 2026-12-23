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

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::{BytePos, Span, Spanned, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith};

use crate::skipped_lines::skip_space;
use crate::symbols::{LocalDeclaration, MemberName, Symbols, member_name};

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

/// The names of the accessors with a computed key that stands for one name, by the positions of the keys.
pub(crate) type AccessorNames = HashMap<BytePos, Atom>;

/// What the decorators of a module need to know before the types are gone.
pub(crate) struct DecoratorChecks {
  pub accessor_names: AccessorNames,
  /// The decorators that the selected kind of decorators does not allow, and why.
  pub errors: Vec<(Span, &'static str)>,
}

impl DecoratorChecks {
  pub fn new(module: &Module, is_legacy: bool, unresolved: SyntaxContext) -> Self {
    let mut unsupported = UnsupportedDecorators {
      accessors: vec![],
      errors: vec![],
      is_legacy,
      namespace: None,
    };
    module.visit_with(&mut unsupported);
    let accessor_names = accessor_names(module, &unsupported.accessors, unresolved);
    let mut errors = unsupported.errors;
    errors.extend(repeated_accessors(&unsupported.accessors, &accessor_names));
    Self { accessor_names, errors }
  }
}

/// Finds out which names the computed keys of accessors stand for, such as the one of a constant or a symbol.
fn accessor_names(module: &Module, classes: &[DecoratedAccessors], unresolved: SyntaxContext) -> AccessorNames {
  let has_entity = |class: &DecoratedAccessors| {
    let is_entity = |accessor: &Accessor| matches!(member_name(&accessor.key), MemberName::Entity(_));
    class.accessors.iter().any(is_entity)
  };
  if !classes.iter().any(has_entity) {
    return Default::default();
  }
  let mut declarations = Declarations::default();
  module.visit_with(&mut declarations);
  let mut symbols = Symbols::new(&module.body, unresolved);
  for (namespace, declaration) in &declarations.found {
    symbols.local_declaration(*namespace, declaration);
  }
  let mut names = HashMap::new();
  for class in classes {
    let block = class.namespace.and_then(|body| symbols.namespace_block(body));
    for accessor in &class.accessors {
      if let MemberName::Entity(key) = member_name(&accessor.key)
        && let Some(name) = symbols.key_name(block.unwrap_or_default(), key)
      {
        names.insert(accessor.key.span_lo(), name);
      }
    }
  }
  names
}

/// The name of a member, if it is known.
pub(crate) fn accessor_name(key: &PropName, names: &AccessorNames) -> Option<Atom> {
  match member_name(key) {
    MemberName::Known(name) => Some(name),
    _ => names.get(&key.span_lo()).cloned(),
  }
}

/// A getter and a setter with the same name share one descriptor, so only one of them can have legacy decorators.
fn repeated_accessors(classes: &[DecoratedAccessors], names: &AccessorNames) -> Vec<(Span, &'static str)> {
  let mut errors = vec![];
  for class in classes {
    let mut known = HashSet::new();
    for accessor in &class.accessors {
      let Some(decorator) = accessor.decorator else { continue };
      let name = accessor_name(&accessor.key, names);
      if name.is_some_and(|name| !known.insert((accessor.is_static, name))) {
        let message = "Decorators cannot be applied to multiple get/set accessors of the same name";
        errors.push((decorator, message));
      }
    }
  }
  errors
}

struct Accessor {
  decorator: Option<Span>,
  is_static: bool,
  key: PropName,
}

/// The accessors of a class of which one has decorators, and the namespace around it.
struct DecoratedAccessors {
  accessors: Vec<Accessor>,
  namespace: Option<Span>,
}

/// The declarations in functions that a key can use, and the namespaces around them.
#[derive(Default)]
struct Declarations {
  found: Vec<(Option<Span>, LocalDeclaration)>,
  in_function: bool,
  namespace: Option<Span>,
}

impl Declarations {
  fn with_function(&mut self, visit: impl FnOnce(&mut Self)) {
    let parent = std::mem::replace(&mut self.in_function, true);
    visit(self);
    self.in_function = parent;
  }

  fn add_param(&mut self, pat: &Pat) {
    self.found.push((self.namespace, LocalDeclaration::Param(pat.clone())));
  }
}

impl Visit for Declarations {
  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    arrow.params.iter().for_each(|pat| self.add_param(pat));
    self.with_function(|this| arrow.visit_children_with(this));
  }

  fn visit_constructor(&mut self, constructor: &Constructor) {
    let params = constructor.params.iter().map(LocalDeclaration::of_param);
    self.found.extend(params.map(|param| (self.namespace, param)));
    self.with_function(|this| constructor.visit_children_with(this));
  }

  fn visit_function(&mut self, function: &Function) {
    function.params.iter().for_each(|param| self.add_param(&param.pat));
    self.with_function(|this| function.visit_children_with(this));
  }

  fn visit_static_block(&mut self, block: &StaticBlock) {
    self.with_function(|this| block.visit_children_with(this));
  }

  fn visit_stmt(&mut self, stmt: &Stmt) {
    if self.in_function
      && let Stmt::Decl(decl) = stmt
    {
      let declaration = match decl {
        Decl::Class(class) => Some(static_members(class).into()),
        Decl::TsEnum(_) | Decl::TsInterface(_) | Decl::TsTypeAlias(_) | Decl::Var(_) => Some(stmt.clone()),
        _ => None,
      };
      let declaration = declaration.map(|stmt| (self.namespace, LocalDeclaration::Stmt(stmt)));
      self.found.extend(declaration);
    }
    stmt.visit_children_with(self);
  }

  fn visit_ts_module_block(&mut self, body: &TsModuleBlock) {
    let parent = self.namespace.replace(body.span);
    body.visit_children_with(self);
    self.namespace = parent;
  }
}

/// A class with only the static fields, which are the members that can be the key of another class.
fn static_members(class: &ClassDecl) -> Decl {
  let is_static = |member: &&ClassMember| matches!(member, ClassMember::ClassProp(prop) if prop.is_static);
  let body = class.class.body.iter().filter(is_static).cloned();
  Decl::Class(ClassDecl {
    class: Box::new(Class {
      body: body.collect(),
      super_class: class.class.super_class.clone(),
      ..Default::default()
    }),
    declare: class.declare,
    ident: class.ident.clone(),
  })
}

struct UnsupportedDecorators {
  /// The classes with accessors, if one of them has a legacy decorator.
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
        ClassMember::Method(method) if method.kind != MethodKind::Method && method.function.body.is_some() => {
          Some((method, method.function.decorators.first()))
        }
        _ => None,
      });
      let accessors: Vec<_> = accessors.collect();
      let is_decorated = |(method, decorator): &(&ClassMethod, Option<&Decorator>)| {
        let mut params = method.function.params.iter();
        decorator.is_some() || params.any(|param| !param.decorators.is_empty())
      };
      if accessors.len() > 1 && accessors.iter().any(is_decorated) {
        let accessors = accessors.into_iter().map(|(method, decorator)| Accessor {
          decorator: decorator.map(|decorator| decorator.span),
          is_static: method.is_static,
          key: method.key.clone(),
        });
        let accessors = accessors.collect();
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
