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

//! Infers types as far as they can name a member.
//!
//! In TypeScript, `F[k] = 1` declares a property `x` of the function `F` if
//! the type of `k` is the literal type `"x"`. The value of `k` does not
//! count, e.g. `let k = "x"` has the type `string`. This follows the rules of
//! TypeScript for declarations, literals, type annotations and assignments.
//! `None` stands for a type that it does not know, such as the one of an
//! import. Declarations are only read when a name needs them, and once.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use swc_atoms::Atom;
use swc_common::BytePos;
use swc_ecma_ast::*;
use swc_ecma_utils::find_pat_ids;
use swc_ecma_utils::number::{JsNumber, ToJsString};

use crate::symbols::{Key, MemberName, Symbols, computed_name, enum_member_name, for_each_child, member_name};
use crate::type_only::entity_root;

/// Longer text cannot be the name of a type, and repeated concatenation grows exponentially.
const MAX_KEY_LENGTH: usize = 1000;
/// The size of a union, of a chain of base classes and of a copied object. A larger one is unknown, so that the work stays linear.
const MAX_TYPES: usize = 100;
/// References to later declarations nest. Earlier ones are already known.
const MAX_DEPTH: usize = 20;
/// An expression that nests deeper has an unknown type, so that the stack does not overflow.
const MAX_NESTING: usize = 100;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Literal {
  BigInt(Atom),
  Boolean(bool),
  Null,
  Number(f64),
  String(Atom),
  Undefined,
}

impl Literal {
  pub fn is_nullish(&self) -> bool {
    matches!(self, Self::Null | Self::Undefined)
  }

  pub fn is_truthy(&self) -> bool {
    match self {
      Self::BigInt(value) => value != "0",
      Self::Boolean(value) => *value,
      Self::Null | Self::Undefined => false,
      Self::Number(value) => *value != 0.0 && !value.is_nan(),
      Self::String(value) => !value.is_empty(),
    }
  }

  /// The text of a template or a property name.
  fn text(&self) -> Option<Atom> {
    match self {
      Self::Number(value) => Some(value.to_js_string().into()),
      Self::String(value) => Some(value.clone()),
      _ => None,
    }
  }
}

/// What a mutable variable or property makes of a literal type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Widening {
  /// The enum of a member.
  Enum(usize),
  /// The type stays, e.g. after `as const` or from an annotation.
  None,
  /// `string` or `number`.
  Primitive,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Type {
  /// A variable without a type. Its type follows from the assignments.
  Auto,
  /// All members of an enum.
  Enum(usize),
  /// An index of a signature.
  Function(usize),
  /// A global object or function that affects the types of keys.
  Global(Atom),
  Literal(Literal, Widening),
  Number,
  /// The scope of a namespace, a class, a function, an interface or an object literal.
  Object(usize),
  /// Any other type. No value of it names a member.
  Other,
  String,
  Union(Rc<[Type]>),
}

impl Type {
  fn boolean() -> Self {
    Self::Union([true, false].map(|value| Self::fixed(Literal::Boolean(value))).into())
  }

  fn fixed(value: Literal) -> Self {
    Self::Literal(value, Widening::None)
  }

  /// Keep the type in a mutable variable.
  fn fix(self) -> Self {
    match self {
      Self::Literal(value, _) => Self::fixed(value),
      Self::Union(types) => Self::Union(types.iter().cloned().map(Self::fix).collect()),
      ty => ty,
    }
  }

  pub fn members(&self) -> &[Type] {
    match self {
      Self::Union(types) => types,
      ty => std::slice::from_ref(ty),
    }
  }

  /// The type `never`, an empty union, has no value.
  pub fn never() -> Self {
    Self::Union(Rc::new([]))
  }

  pub fn union(types: impl IntoIterator<Item = Option<Type>>) -> Option<Type> {
    let mut union: Vec<Type> = vec![];
    for ty in types {
      for ty in ty?.members() {
        let known = union.iter_mut().find(|known| match (&**known, ty) {
          (Self::Literal(a, _), Self::Literal(b, _)) => a == b,
          (Self::String, Self::Literal(Literal::String(_), _))
          | (Self::Number, Self::Literal(Literal::Number(_), _)) => true,
          (known, ty) => known == ty,
        });
        match (known, ty) {
          (Some(known @ Self::Literal(_, Widening::Primitive)), Self::Literal(..)) => *known = ty.clone(),
          (Some(_), _) => {}
          (None, _) => {
            match ty {
              Self::String => union.retain(|known| !matches!(known, Self::Literal(Literal::String(_), _))),
              Self::Number => union.retain(|known| !matches!(known, Self::Literal(Literal::Number(_), _))),
              _ => {}
            }
            union.push(ty.clone());
          }
        }
        if union.len() > MAX_TYPES {
          return None;
        }
      }
    }
    Some(if union.len() == 1 {
      union.remove(0)
    } else {
      Self::Union(union.into())
    })
  }

  /// Whether a value of another type can be assigned to this member of a union.
  fn accepts(&self, value: &Type) -> bool {
    match (self, value) {
      (Self::Other, _) | (_, Self::Other) => true,
      (Self::Literal(a, _), Self::Literal(b, _)) => a == b,
      (Self::String, Self::Literal(Literal::String(_), _)) | (Self::Number, Self::Literal(Literal::Number(_), _)) => {
        true
      }
      (Self::Enum(a), Self::Literal(_, Widening::Enum(b))) => a == b,
      (Self::Object(_) | Self::Function(_), Self::Object(_) | Self::Function(_)) => true,
      (a, b) => a == b,
    }
  }

  fn is_truthy(&self) -> Option<bool> {
    match self {
      Self::Function(_) | Self::Global(_) | Self::Object(_) => Some(true),
      Self::Literal(value, _) => Some(value.is_truthy()),
      _ => None,
    }
  }

  /// The part of the type with only truthy or only falsy values.
  pub fn with_truthiness(&self, truthy: bool) -> Type {
    let members = self.members().iter();
    let members = members.filter(|ty| ty.is_truthy() != Some(!truthy)).map(|ty| match ty {
      Self::Number if !truthy => Self::fixed(Literal::Number(0.0)),
      Self::String if !truthy => Self::fixed(Literal::String("".into())),
      ty => ty.clone(),
    });
    Self::from_members(members.collect())
  }

  /// A union whose members are different, such as a part of another union.
  pub fn from_members(mut members: Vec<Type>) -> Type {
    if members.len() == 1 {
      members.remove(0)
    } else {
      Self::Union(members.into())
    }
  }

  /// Leaves out the literals that a function selects.
  pub fn without(&self, matches: impl Fn(&Literal) -> bool) -> Type {
    let members = self.members().iter();
    let members = members.filter(|ty| !matches!(ty, Self::Literal(value, _) if matches(value)));
    Self::from_members(members.cloned().collect())
  }

  pub fn is_never(&self) -> bool {
    self.members().is_empty()
  }

  pub fn is_nullish(&self) -> bool {
    matches!(self, Self::Literal(value, _) if value.is_nullish())
  }
}

/// A declared name.
pub(crate) enum Binding<'a> {
  Alias(usize, &'a TsEntityName),
  /// The scope of a namespace, a class, an enum or a function.
  Object(usize),
  Variable(usize),
}

pub(crate) enum TypeName<'a> {
  Alias(usize, &'a TsTypeAliasDecl),
  Interface(usize),
}

/// Where a variable or a base class gets its type from.
#[derive(Clone, Copy)]
pub(crate) enum Value<'a> {
  /// The elements of an array in `for...of`.
  Element(&'a Expr),
  Expr(&'a Expr),
  /// The objects that a base class creates.
  Instance(&'a Expr),
  Interface(&'a Expr),
  /// The keys of an object in `for...in`.
  Key,
  None,
  /// The scope of a base class or an interface.
  Object(usize),
}

#[derive(Clone, Copy)]
pub(crate) struct Variable<'a> {
  pub block: usize,
  pub pat: &'a Pat,
  pub value: Value<'a>,
  pub constant: bool,
}

/// A member of an object. Its type is inferred when it is needed.
#[derive(Clone)]
pub(crate) enum Field<'a> {
  Class(usize, &'a ClassMember),
  Known(Option<Type>),
  Parameter(usize, Option<&'a TsTypeAnn>),
  Signature(usize, &'a TsTypeElement),
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Kind {
  Array,
  #[default]
  Class,
  /// An object literal, its type, or an interface.
  Object,
  Tuple,
}

#[derive(Clone, Default)]
pub(crate) struct Shape<'a> {
  pub block: usize,
  pub bases: Vec<Value<'a>>,
  pub computed: Vec<(&'a Expr, Field<'a>)>,
  /// The union of all elements of an array or a tuple.
  element: Option<Option<Type>>,
  kind: Kind,
  pub names: HashMap<Atom, Field<'a>>,
  /// It can have members that are not known.
  pub open: bool,
  /// The elements of a tuple after the ones with a known position.
  tail: Option<Option<Type>>,
}

impl<'a> Shape<'a> {
  pub fn new(block: usize) -> Self {
    Self {
      block,
      ..Default::default()
    }
  }

  pub fn add_signatures(&mut self, block: usize, members: &'a [TsTypeElement]) {
    self.kind = Kind::Object;
    for member in members {
      let (key, computed) = match member {
        TsTypeElement::TsGetterSignature(getter) => (&getter.key, getter.computed),
        TsTypeElement::TsMethodSignature(method) => (&method.key, method.computed),
        TsTypeElement::TsPropertySignature(prop) => (&prop.key, prop.computed),
        TsTypeElement::TsIndexSignature(_) => {
          self.open = true;
          continue;
        }
        _ => continue,
      };
      let field = Field::Signature(block, member);
      let name = match &**key {
        Expr::Ident(id) if !computed => MemberName::Known(id.sym.clone()),
        key => computed_name(key),
      };
      match name {
        MemberName::Known(name) => {
          self.names.insert(name, field);
        }
        MemberName::Entity(key) => self.computed.push((key, field)),
        MemberName::Other => {}
      }
    }
  }

  /// A name or a spread that is not known can replace each earlier member.
  fn invalidate(&mut self) {
    self.names.clear();
    self.open = true;
  }
}

#[derive(Clone, Copy)]
enum Body<'a> {
  Expr(&'a Expr),
  None,
  Stmts(&'a [Stmt]),
}

struct Signature<'a> {
  block: usize,
  annotation: Option<&'a TsType>,
  body: Body<'a>,
  /// An async function or a generator returns an object.
  deferred: bool,
  /// What was known about the variables where the function was created.
  narrowed: HashMap<Reference, Type>,
  result: Option<Option<Type>>,
}

/// A variable or a member of one, such as `k` or `K.key`.
pub(crate) type Reference = (Id, Vec<Atom>);

#[derive(Default)]
pub(crate) struct Inference<'a> {
  pub bindings: HashMap<Id, Binding<'a>>,
  pub exported: HashMap<Key, Id>,
  pub exported_types: HashMap<Key, Id>,
  pub instances: HashMap<usize, usize>,
  pub shapes: HashMap<usize, Shape<'a>>,
  pub type_names: HashMap<Id, TypeName<'a>>,
  pub variables: Vec<Variable<'a>>,
  /// The types of variables whose first value has a narrower type than they do.
  pub initial: HashMap<Id, Type>,
  /// What the assignments and conditions before the current expression tell about its variables.
  pub narrowed: HashMap<Reference, Type>,
  alias_types: HashMap<Id, Option<Type>>,
  depth: usize,
  enum_members: HashMap<usize, Vec<Type>>,
  enums: HashMap<usize, Vec<(usize, &'a TsEnumDecl)>>,
  /// The enum whose initializers are being read.
  enumeration: Option<usize>,
  folded: HashMap<Id, Option<Literal>>,
  functions: Vec<Signature<'a>>,
  /// The number of generic types that were read.
  instances_read: usize,
  nesting: usize,
  /// The position of the last assignment to each variable.
  pub last_assignments: HashMap<Id, BytePos>,
  signatures: HashMap<usize, Vec<usize>>,
  /// The arguments of the generic type that is being read.
  type_arguments: HashMap<Id, Option<Type>>,
  types: HashMap<Id, Option<Type>>,
}

impl<'a> Inference<'a> {
  fn add_function(&mut self, signature: Signature<'a>) -> usize {
    self.functions.push(signature);
    self.functions.len() - 1
  }

  fn add_function_body(&mut self, block: usize, function: &'a Function) -> usize {
    self.add_function(Signature {
      block,
      annotation: function.return_type.as_ref().map(|annotation| &*annotation.type_ann),
      body: function
        .body
        .as_ref()
        .map_or(Body::None, |body| Body::Stmts(&body.stmts)),
      deferred: function.is_async || function.is_generator,
      narrowed: HashMap::new(),
      result: None,
    })
  }

  /// A function expression keeps what is known about a variable, but not about its members, if no assignment follows. A declaration does not, because it can be called earlier.
  fn add_closure(&mut self, block: usize, function: &'a Function) -> usize {
    let index = self.add_function_body(block, function);
    self.functions[index].narrowed = self.captured(function.span.lo);
    index
  }

  /// The function that a variable refers to exists from here on.
  pub fn capture(&mut self, scope: usize, position: BytePos) {
    if let Some([function]) = self.signatures.get(&scope).map(Vec::as_slice) {
      let function = *function;
      self.functions[function].narrowed = self.captured(position);
    }
  }

  fn captured(&self, position: BytePos) -> HashMap<Reference, Type> {
    let narrowed = self.narrowed.iter();
    narrowed
      .filter(|((id, path), _)| path.is_empty() && self.last_assignments.get(id).is_none_or(|last| *last < position))
      .map(|(reference, ty)| (reference.clone(), ty.clone()))
      .collect()
  }

  fn add_function_expression(&mut self, block: usize, expr: &'a Expr) -> Option<usize> {
    match expr {
      Expr::Arrow(arrow) => Some(self.add_function(Signature {
        block,
        annotation: arrow.return_type.as_ref().map(|annotation| &*annotation.type_ann),
        body: match &*arrow.body {
          ArrowFunctionBody::Expr(expr) => Body::Expr(expr),
          ArrowFunctionBody::FunctionBody(body) => Body::Stmts(&body.stmts),
        },
        deferred: arrow.is_async,
        narrowed: self.captured(arrow.span.lo),
        result: None,
      })),
      Expr::Fn(function) => Some(self.add_closure(block, &function.function)),
      _ => None,
    }
  }

  pub fn enumeration(&mut self, block: usize, scope: usize, enumeration: &'a TsEnumDecl) {
    self.enums.entry(scope).or_default().push((block, enumeration));
  }

  pub fn expression_signature(&mut self, block: usize, scope: usize, expr: &'a Expr) {
    if let Some(function) = self.add_function_expression(block, expr) {
      self.signatures.entry(scope).or_default().push(function);
    }
  }

  pub fn signature(&mut self, block: usize, scope: usize, function: &'a Function) {
    let function = self.add_function_body(block, function);
    self.signatures.entry(scope).or_default().push(function);
  }
}

/// What the surrounding expression asks of a literal.
#[derive(Clone, Default)]
struct Context {
  /// Inside of `as const`.
  constant: bool,
  /// The type of `satisfies`, which can be unknown.
  expected: Option<Option<Type>>,
  /// `Object.freeze()` keeps the literal types of the properties.
  frozen: bool,
  /// An array has a type per element, because a pattern takes it apart.
  tuple: bool,
}

/// The members that a computed name declares.
pub(crate) enum Names {
  Known(Atom),
  None,
  /// One of them, depending on a condition that is not known.
  OneOf(Vec<Atom>),
  Unknown,
}

impl<'a> Symbols<'a> {
  fn array(&mut self, block: usize, array: &'a ArrayLit, context: &Context) -> Option<Type> {
    let mut elements = vec![];
    let mut tail: Option<Option<Type>> = None;
    for element in &array.elems {
      let mut spread = false;
      let types = match element {
        Some(element) if element.spread.is_some() => {
          let source = self.expression(block, &element.expr, context);
          match self.tuple_elements(&source) {
            Some(types) => types,
            None => {
              spread = true;
              vec![source.and_then(|ty| self.element(&ty))]
            }
          }
        }
        Some(element) => {
          let index = if tail.is_some() { 0 } else { elements.len() };
          let member = self.member_context(context, &index.to_string().into());
          vec![self.mutable(block, &element.expr, &member)]
        }
        None => vec![Some(Type::fixed(Literal::Undefined))],
      };
      if spread || tail.is_some() {
        tail = Some(Type::union(tail.into_iter().chain(types)));
      } else {
        elements.extend(types);
      }
    }
    let shape = if context.constant || context.tuple {
      let fields = elements.into_iter().enumerate();
      Shape {
        kind: Kind::Tuple,
        names: fields
          .map(|(index, ty)| (index.to_string().into(), Field::Known(ty)))
          .collect(),
        tail,
        ..Default::default()
      }
    } else {
      Shape {
        element: Some(Type::union(elements.into_iter().chain(tail))),
        kind: Kind::Array,
        ..Default::default()
      }
    };
    Some(self.shape(shape))
  }

  /// The types of all elements of a tuple, if it has a fixed length.
  fn tuple_elements(&mut self, ty: &Option<Type>) -> Option<Vec<Option<Type>>> {
    let Some(Type::Object(scope)) = ty else { return None };
    let shape = self.inference.shapes.get(scope)?;
    if shape.kind != Kind::Tuple || shape.open || shape.tail.is_some() || shape.names.len() > MAX_TYPES {
      return None;
    }
    let names = (0..shape.names.len()).map(|index| Atom::from(index.to_string()));
    Some(
      names
        .collect::<Vec<_>>()
        .iter()
        .map(|name| self.property(*scope, name))
        .collect(),
    )
  }

  /// Whether a value can be assigned to this member of a union. The literal properties of an object select the member.
  fn accepts(&mut self, member: &Type, value: &Type) -> bool {
    let (Type::Object(object), Type::Object(_)) = (member, value) else {
      return member.accepts(value);
    };
    let Some(shape) = self.inference.shapes.get(object) else {
      return true;
    };
    if shape.names.len() > MAX_TYPES {
      return true;
    }
    let names: Vec<_> = shape.names.keys().cloned().collect();
    names
      .iter()
      .all(|name| match (self.member(member, name), self.member(value, name)) {
        (Some(expected), Some(value)) => {
          let is_accepted = |value| expected.members().iter().any(|expected| expected.accepts(value));
          value.members().iter().all(is_accepted)
        }
        _ => true,
      })
  }

  /// The type that a variable has after an assignment.
  pub fn assigned(&mut self, declared: &Type, value: &Type) -> Option<Type> {
    match declared {
      Type::Auto => return self.widen(value.clone()),
      Type::Enum(_) | Type::Union(_) => {}
      // Only a union can get narrower.
      _ => return Some(declared.clone()),
    }
    let values = self.expand(value);
    let mut accepted = vec![];
    for member in self.expand(declared) {
      if values.iter().any(|value| self.accepts(&member, value)) {
        accepted.push(Some(member.fix()));
      }
    }
    if accepted.is_empty() {
      Some(declared.clone())
    } else {
      Type::union(accepted)
    }
  }

  /// Give each name of a pattern the type of its part of the value.
  fn bind_pattern(&mut self, block: usize, pat: &'a Pat, source: Source, constant: bool) {
    let source = match pattern_annotation(pat) {
      Some(annotation) => Source {
        annotated: Some(self.type_of(block, &annotation.type_ann)),
        ..source
      },
      None => source,
    };
    match pat {
      Pat::Array(array) => {
        for (index, pat) in array.elems.iter().enumerate() {
          let Some(pat) = pat else { continue };
          let source = if let Pat::Rest(rest) = pat {
            let source = source.map(|ty| self.rest(ty, index));
            self.bind_pattern(block, &rest.arg, source, constant);
            continue;
          } else {
            source.map(|ty| self.member(ty, &index.to_string().into()))
          };
          self.bind_pattern(block, pat, source, constant);
        }
      }
      Pat::Assign(assign) => {
        let source = self.with_default(block, source, &assign.right);
        self.bind_pattern(block, &assign.left, source, constant);
      }
      Pat::Ident(id) => self.bind_name(id, source, constant),
      Pat::Object(object) => {
        let mut names = HashSet::new();
        for prop in &object.props {
          match prop {
            ObjectPatProp::Assign(assign) => {
              let name = &assign.key.sym;
              names.insert(name.clone());
              let mut source = source.map(|ty| self.member(ty, name));
              if let Some(default) = assign.value.as_deref() {
                source = self.with_default(block, source, default);
              }
              self.bind_name(&assign.key, source, constant);
            }
            ObjectPatProp::KeyValue(pair) => {
              let source = match self.object_key(block, &pair.key) {
                Names::Known(name) => {
                  let source = source.map(|ty| self.member(ty, &name));
                  names.insert(name);
                  source
                }
                _ => source.map(|_| None),
              };
              self.bind_pattern(block, &pair.value, source, constant);
            }
            ObjectPatProp::Rest(rest) => {
              let source = source.map(|ty| self.copy_object(ty, |name| !names.contains(name)));
              self.bind_pattern(block, &rest.arg, source, constant);
            }
          }
        }
      }
      Pat::Expr(_) | Pat::Invalid(_) | Pat::Rest(_) => {}
    }
  }

  fn bind_name(&mut self, id: &Ident, source: Source, constant: bool) {
    let declared = match (&source.annotated, &source.value) {
      (Some(annotated), _) => annotated.clone(),
      (None, Some(Some(ty))) if !constant && ty.is_nullish() => Some(Type::Auto),
      (None, Some(ty)) if constant => ty.clone(),
      (None, Some(ty)) => ty.clone().and_then(|ty| self.widen(ty)),
      (None, None) if constant => Some(Type::Other),
      (None, None) => Some(Type::Auto),
    };
    if let (Some(declared), Some(Some(value))) = (&declared, &source.value)
      && *declared != Type::Auto
      && let Some(ty) = self.assigned(declared, value)
      && ty != *declared
    {
      self.inference.initial.insert(id.to_id(), ty);
    }
    self.inference.types.insert(id.to_id(), declared);
  }

  fn call(&mut self, block: usize, call: &'a CallExpr, context: &Context) -> Option<Type> {
    let Callee::Expr(callee) = &call.callee else {
      return None;
    };
    match self.expression(block, callee, &Context::default())? {
      Type::Function(function) => self.return_type(function),
      Type::Global(name) if name == "freeze" => {
        let [ExprOrSpread { spread: None, expr }] = call.args.as_slice() else {
          return None;
        };
        let context = Context {
          frozen: true,
          ..context.clone()
        };
        self.expression(block, expr, &context)
      }
      Type::Object(scope) => {
        let signatures = self.inference.signatures.get(&scope)?;
        // The implementation of an overloaded function is not visible.
        let is_overload = |function: &&usize| matches!(self.inference.functions[**function].body, Body::None);
        let mut overloads = signatures.iter().filter(is_overload);
        let function = match (overloads.next(), overloads.next(), signatures.as_slice()) {
          (Some(function), None, _) | (None, None, [function]) => *function,
          _ => return None,
        };
        self.return_type(function)
      }
      // The methods of primitive values and `any`.
      Type::Global(_) | Type::Literal(..) | Type::Number | Type::Other | Type::String => Some(Type::Other),
      Type::Auto | Type::Enum(_) | Type::Union(_) => None,
    }
  }

  /// An object whose members a spread or a rest element can copy.
  fn copyable_shape(&mut self, scope: usize) -> Option<&Shape<'a>> {
    self.read_computed(scope);
    let shape = self.inference.shapes.get(&scope)?;
    (shape.kind == Kind::Object && shape.bases.is_empty() && shape.names.len() <= MAX_TYPES).then_some(shape)
  }

  fn copy_object(&mut self, ty: &Type, includes: impl Fn(&Atom) -> bool) -> Option<Type> {
    let Type::Object(scope) = ty else { return None };
    let shape = self.copyable_shape(*scope)?;
    let names = shape.names.iter().filter(|(name, _)| includes(name));
    let shape = Shape {
      kind: Kind::Object,
      names: names.map(|(name, field)| (name.clone(), field.clone())).collect(),
      open: shape.open,
      ..Shape::new(shape.block)
    };
    Some(self.shape(shape))
  }

  /// The type of a declared name, without the effect of assignments.
  pub fn declared(&mut self, id: &Id) -> Option<Type> {
    if let Some(ty) = self.inference.types.get(id) {
      return ty.clone();
    }
    match self.inference.bindings.get(id)? {
      Binding::Alias(block, name) => {
        let (block, name) = (*block, *name);
        self.inference.types.insert(id.clone(), None);
        let ty = self.elsewhere(|symbols| symbols.entity(block, name));
        self.inference.types.insert(id.clone(), ty.clone());
        ty
      }
      Binding::Object(scope) => Some(Type::Object(*scope)),
      Binding::Variable(index) => {
        let index = *index;
        self.elsewhere(|symbols| {
          symbols.read_variable(index);
          Some(())
        });
        self.inference.types.get(id).cloned().flatten()
      }
    }
  }

  /// The type of each value that `for...of` reads.
  fn element(&mut self, ty: &Type) -> Option<Type> {
    let scope = match ty {
      Type::Literal(Literal::String(_), _) | Type::String => return Some(Type::String),
      Type::Object(scope) => *scope,
      Type::Other => return Some(Type::Other),
      _ => return None,
    };
    let shape = self.inference.shapes.get(&scope)?;
    if let Some(element) = &shape.element {
      return element.clone();
    }
    if shape.kind != Kind::Tuple || shape.open {
      return None;
    }
    let tail = shape.tail.clone();
    let names = (0..shape.names.len()).map(|index| Atom::from(index.to_string()));
    let mut element = tail.unwrap_or_else(|| Some(Type::never()));
    for name in names.collect::<Vec<_>>() {
      if element.is_none() {
        break;
      }
      let ty = self.property(scope, &name);
      element = Type::union([element, ty]);
    }
    self.inference.shapes.get_mut(&scope)?.element = Some(element.clone());
    element
  }

  /// Read a declaration that the current position does not affect.
  fn elsewhere<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
    if self.inference.depth == MAX_DEPTH {
      return None;
    }
    self.inference.depth += 1;
    let narrowed = std::mem::take(&mut self.inference.narrowed);
    let enumeration = self.inference.enumeration.take();
    let value = read(self);
    self.inference.enumeration = enumeration;
    self.inference.narrowed = narrowed;
    self.inference.depth -= 1;
    value
  }

  fn entity(&mut self, block: usize, mut name: &TsEntityName) -> Option<Type> {
    let root = entity_root(name);
    let mut path = vec![];
    while let TsEntityName::TsQualifiedName(qualified) = name {
      path.push(qualified.right.sym.clone());
      name = &qualified.left;
    }
    let mut ty = self.identifier(block, root)?;
    let binding = self.binding(block, root);
    let mut reference = binding.map(|id| (id, vec![]));
    for name in path.into_iter().rev() {
      ty = self.member(&ty, &name)?;
      ty = self.narrowed_member(&mut reference, name, ty);
    }
    Some(ty)
  }

  /// The single members of a type.
  pub fn expand(&mut self, ty: &Type) -> Vec<Type> {
    let mut members = vec![];
    for ty in ty.members() {
      match ty {
        Type::Enum(scope) => {
          self.read_enum(*scope);
          match self.inference.enum_members.get(scope) {
            Some(values) if values.len() <= MAX_TYPES => members.extend(values.iter().cloned()),
            _ => members.push(ty.clone()),
          }
        }
        ty => members.push(ty.clone()),
      }
    }
    members
  }

  pub fn expression_type(&mut self, block: usize, expr: &'a Expr) -> Option<Type> {
    self.expression(block, expr, &Context::default())
  }

  /// The type of a value that is assigned to a variable or a member of this type.
  pub fn assigned_value(&mut self, block: usize, expr: &'a Expr, declared: Option<Type>) -> Option<Type> {
    let context = Context {
      expected: Some(declared),
      ..Default::default()
    };
    self.expression(block, expr, &context)
  }

  /// The type of a value that a pattern takes apart.
  pub fn destructured_type(&mut self, block: usize, expr: &'a Expr) -> Option<Type> {
    let context = Context {
      constant: true,
      tuple: true,
      ..Default::default()
    };
    self.expression(block, expr, &context)
  }

  pub fn element_type(&mut self, block: usize, expr: &'a Expr) -> Option<Type> {
    let ty = self.expression(block, expr, &Context::default())?;
    self.element(&ty)
  }

  fn expression(&mut self, block: usize, expr: &'a Expr, context: &Context) -> Option<Type> {
    self.nested(|symbols| symbols.nested_expression(block, expr, context))
  }

  /// Read a part of an expression or a type, unless it is too deep.
  pub fn nested<T>(&mut self, read: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
    if self.inference.nesting == MAX_NESTING {
      return None;
    }
    self.inference.nesting += 1;
    let value = read(self);
    self.inference.nesting -= 1;
    value
  }

  fn nested_expression(&mut self, block: usize, expr: &'a Expr, context: &Context) -> Option<Type> {
    let literal = |value| {
      let widening = if context.constant {
        Widening::None
      } else {
        Widening::Primitive
      };
      Some(Type::Literal(value, widening))
    };
    match expr {
      Expr::Array(array) => self.array(block, array, context),
      Expr::Arrow(_) | Expr::Fn(_) => {
        let function = self.inference.add_function_expression(block, expr)?;
        Some(Type::Function(function))
      }
      Expr::Assign(AssignExpr {
        op: AssignOp::Assign,
        right,
        ..
      }) => self.expression(block, right, context),
      Expr::Bin(bin) => self.logical(block, bin, context),
      Expr::Call(call) => self.call(block, call, context),
      Expr::Class(class) => {
        let scope = self.new_scope();
        self.class(block, scope, &class.class);
        Some(Type::Object(scope))
      }
      Expr::Cond(cond) => {
        let mut cond = cond;
        let narrowed = self.inference.narrowed.clone();
        let mut types = vec![];
        loop {
          let (truthy, falsy) = self.conditions(block, &cond.test);
          self.inference.narrowed = truthy.types;
          types.push(self.expression(block, &cond.cons, context));
          self.inference.narrowed = falsy.types;
          match &*cond.alt {
            Expr::Cond(alternate) => cond = alternate,
            alternate => {
              types.push(self.expression(block, alternate, context));
              break;
            }
          }
        }
        self.inference.narrowed = narrowed;
        Type::union(types)
      }
      Expr::Ident(id) => self.identifier(block, id),
      Expr::Lit(Lit::BigInt(value)) => literal(Literal::BigInt(value.value.to_string().into())),
      Expr::Lit(Lit::Bool(value)) => literal(Literal::Boolean(value.value)),
      Expr::Lit(Lit::Null(_)) => literal(Literal::Null),
      Expr::Lit(Lit::Num(value)) => literal(Literal::Number(value.value)),
      Expr::Lit(Lit::Str(value)) => literal(Literal::String(value.value.to_atom_lossy().into_owned())),
      Expr::Lit(_) => Some(Type::Other),
      Expr::Member(_) | Expr::OptChain(_) => self.member_expression(block, expr),
      Expr::New(new) => match self.expression(block, &new.callee, &Context::default())? {
        Type::Object(scope) => self.inference.instances.get(&scope).map(|scope| Type::Object(*scope)),
        _ => None,
      },
      Expr::Object(object) => self.object_literal(block, object, context),
      Expr::Paren(e) => self.expression(block, &e.expr, context),
      Expr::Seq(seq) => self.expression(block, seq.exprs.last()?, context),
      Expr::Tpl(template) => {
        if let Some(value) = self.fold(block, expr) {
          return literal(value);
        }
        if !context.constant {
          return Some(Type::String);
        }
        let types: Vec<_> = template
          .exprs
          .iter()
          .map(|expr| self.expression(block, expr, context))
          .collect();
        self.template(&template.quasis, types)
      }
      Expr::TsAs(TsAsExpr { type_ann, .. }) | Expr::TsTypeAssertion(TsTypeAssertion { type_ann, .. }) => {
        self.type_of(block, type_ann)
      }
      Expr::TsConstAssertion(e) => {
        let context = Context {
          constant: true,
          ..Default::default()
        };
        self.expression(block, &e.expr, &context).map(Type::fix)
      }
      Expr::TsInstantiation(e) => self.expression(block, &e.expr, context),
      Expr::TsNonNull(e) => Some(self.expression(block, &e.expr, context)?.without(Literal::is_nullish)),
      Expr::TsSatisfies(e) => {
        let context = Context {
          expected: Some(self.type_of(block, &e.type_ann)),
          ..context.clone()
        };
        self.expression(block, &e.expr, &context)
      }
      Expr::Unary(unary) => match (unary.op, unary.arg.unwrap_parens()) {
        (UnaryOp::Minus, Expr::Lit(Lit::Num(value))) => literal(Literal::Number(-value.value)),
        (UnaryOp::Plus, Expr::Lit(Lit::Num(value))) => literal(Literal::Number(value.value)),
        (UnaryOp::Void, _) => literal(Literal::Undefined),
        (UnaryOp::Minus | UnaryOp::Plus | UnaryOp::Tilde, _) => Some(Type::Number),
        (UnaryOp::TypeOf, _) => Some(Type::String),
        _ => Some(Type::Other),
      },
      Expr::Update(_) => Some(Type::Number),
      _ => None,
    }
  }

  fn field(&mut self, field: Field<'a>) -> Option<Type> {
    let optional = |ty: Option<Type>, optional: bool| {
      if optional {
        Type::union([ty, Some(Type::fixed(Literal::Undefined))])
      } else {
        ty
      }
    };
    match field {
      Field::Class(block, member) => {
        let (annotation, value, readonly) = match member {
          ClassMember::AutoAccessor(accessor) => (&accessor.type_ann, accessor.value.as_deref(), false),
          ClassMember::ClassProp(prop) => {
            if let Some(annotation) = &prop.type_ann {
              let ty = self.type_of(block, &annotation.type_ann);
              return optional(ty, prop.is_optional);
            }
            (&prop.type_ann, prop.value.as_deref(), prop.readonly)
          }
          ClassMember::Method(method) => {
            let function = self.inference.add_function_body(block, &method.function);
            return match method.kind {
              MethodKind::Getter => self.return_type(function),
              MethodKind::Method => Some(Type::Function(function)),
              MethodKind::Setter => None,
            };
          }
          _ => return None,
        };
        if let Some(annotation) = annotation {
          return self.type_of(block, &annotation.type_ann);
        }
        let ty = self.expression(block, value?, &Context::default())?;
        if readonly { Some(ty) } else { self.widen(ty) }
      }
      Field::Known(ty) => ty,
      Field::Parameter(block, annotation) => self.type_of(block, &annotation?.type_ann),
      Field::Signature(block, member) => match member {
        TsTypeElement::TsGetterSignature(getter) => self.type_of(block, &getter.type_ann.as_ref()?.type_ann),
        TsTypeElement::TsMethodSignature(method) => {
          let function = self.inference.add_function(Signature {
            block,
            annotation: method.type_ann.as_ref().map(|annotation| &*annotation.type_ann),
            body: Body::None,
            deferred: false,
            narrowed: HashMap::new(),
            result: None,
          });
          Some(Type::Function(function))
        }
        TsTypeElement::TsPropertySignature(prop) => {
          let ty = self.type_of(block, &prop.type_ann.as_ref()?.type_ann);
          optional(ty, prop.optional)
        }
        _ => None,
      },
    }
  }

  /// The type of `a + b`, which is no literal.
  fn sum(&mut self, block: usize, mut bin: &'a BinExpr) -> Type {
    let mut is_number = true;
    loop {
      let left = bin.left.unwrap_parens();
      for operand in [Some(&*bin.right), (!matches!(left, Expr::Bin(_))).then_some(left)] {
        let Some(operand) = operand else { continue };
        let ty = self.expression(block, operand, &Context::default());
        match ty.and_then(|ty| self.widen(ty)) {
          Some(Type::String) => return Type::String,
          ty => is_number &= ty == Some(Type::Number),
        }
      }
      match left {
        Expr::Bin(left) if left.op == BinaryOp::Add => bin = left,
        Expr::Bin(_) => break,
        _ => return if is_number { Type::Number } else { Type::Other },
      }
    }
    if is_number { Type::Number } else { Type::Other }
  }

  /// The value of a constant expression in an enum or a template.
  fn fold(&mut self, block: usize, mut expr: &'a Expr) -> Option<Literal> {
    // A long concatenation nests on the left.
    let mut operands = vec![];
    while let Expr::Bin(BinExpr { op, left, right, .. }) = expr.unwrap_parens() {
      operands.push((*op, right));
      expr = left;
    }
    let mut value = match expr.unwrap_parens() {
      Expr::Ident(id) => self.fold_name(block, id)?,
      Expr::Lit(Lit::Num(value)) => Literal::Number(value.value),
      Expr::Lit(Lit::Str(value)) => Literal::String(value.value.to_atom_lossy().into_owned()),
      expr @ Expr::Member(_) => match self.member_expression(block, expr)? {
        Type::Literal(value, Widening::Enum(_)) => value,
        _ => return None,
      },
      Expr::Tpl(template) => {
        let mut parts = vec![];
        for (index, quasi) in template.quasis.iter().enumerate() {
          parts.push(quasi.cooked.as_ref()?.to_atom_lossy().into_owned());
          if let Some(expr) = template.exprs.get(index) {
            parts.push(self.nested(|symbols| symbols.fold(block, expr))?.text()?);
          }
        }
        concatenate(parts)?
      }
      Expr::Unary(unary) => match (unary.op, self.nested(|symbols| symbols.fold(block, &unary.arg))?) {
        (UnaryOp::Minus, Literal::Number(value)) => Literal::Number(-value),
        (UnaryOp::Plus, value @ Literal::Number(_)) => value,
        (UnaryOp::Tilde, Literal::Number(value)) => Literal::Number(*!JsNumber::from(value)),
        _ => return None,
      },
      _ => return None,
    };
    for (op, operand) in operands.into_iter().rev() {
      value = binary(op, value, self.nested(|symbols| symbols.fold(block, operand))?)?;
    }
    Some(value)
  }

  fn fold_name(&mut self, block: usize, id: &Ident) -> Option<Literal> {
    if let Some(scope) = self.inference.enumeration
      && let Some(Field::Known(ty)) = self.inference.shapes.get(&scope)?.names.get(&id.sym)
    {
      return match ty {
        Some(Type::Literal(value, _)) => Some(value.clone()),
        _ => None,
      };
    }
    let Some(id) = self.binding(block, id) else {
      return match id.sym.as_str() {
        "Infinity" => Some(Literal::Number(f64::INFINITY)),
        "NaN" => Some(Literal::Number(f64::NAN)),
        _ => None,
      }
      .filter(|_| self.is_unresolved(id));
    };
    if let Some(value) = self.inference.folded.get(&id) {
      return value.clone();
    }
    let Binding::Variable(index) = self.inference.bindings.get(&id)? else {
      return None;
    };
    let Variable {
      block,
      pat: Pat::Ident(BindingIdent { type_ann: None, .. }),
      value: Value::Expr(init),
      constant: true,
    } = self.inference.variables[*index]
    else {
      return None;
    };
    self.inference.folded.insert(id.clone(), None);
    let value = self.elsewhere(|symbols| symbols.fold(block, init));
    self.inference.folded.insert(id, value.clone());
    value
  }

  /// The declaration of a name. A name in a namespace can refer to an export
  /// of its other declarations, which SWC does not resolve.
  pub fn binding(&self, block: usize, id: &Ident) -> Option<Id> {
    let key = id.to_id();
    if self.inference.bindings.contains_key(&key) {
      return Some(key);
    }
    if !self.is_unresolved(id) {
      return None;
    }
    self.inference.exported.get(&self.lookup(block, &id.sym, true)).cloned()
  }

  fn identifier(&mut self, block: usize, id: &Ident) -> Option<Type> {
    if let Some(binding) = self.binding(block, id) {
      let reference = (binding, vec![]);
      return match self.inference.narrowed.get(&reference) {
        Some(ty) => Some(ty.clone()),
        None => self.declared(&reference.0),
      };
    }
    if !self.is_unresolved(id) {
      return None;
    }
    let key = self.lookup(block, &id.sym, true);
    if let Some(scope) = self.object(&key) {
      return Some(Type::Object(scope));
    }
    if self.is_declared(&key) {
      return None;
    }
    match id.sym.as_str() {
      "BigInt" | "Boolean" | "Number" | "Object" | "String" | "Symbol" | "globalThis" => {
        Some(Type::Global(id.sym.clone()))
      }
      "Infinity" | "NaN" => Some(Type::Number),
      "undefined" => Some(Type::Literal(Literal::Undefined, Widening::Primitive)),
      _ => None,
    }
  }

  /// `a && b`, `a || b` and `a ?? b` have the type of an operand. Other operators have no literal type.
  fn logical(&mut self, block: usize, bin: &'a BinExpr, context: &Context) -> Option<Type> {
    let is_logical = |op| {
      matches!(
        op,
        BinaryOp::LogicalAnd | BinaryOp::LogicalOr | BinaryOp::NullishCoalescing
      )
    };
    let mut operands = vec![];
    let mut bin = bin;
    let first = loop {
      if !is_logical(bin.op) {
        let ty = match bin.op {
          BinaryOp::Add => self.sum(block, bin),
          BinaryOp::BitAnd
          | BinaryOp::BitOr
          | BinaryOp::BitXor
          | BinaryOp::Div
          | BinaryOp::Exp
          | BinaryOp::LShift
          | BinaryOp::Mod
          | BinaryOp::Mul
          | BinaryOp::RShift
          | BinaryOp::Sub
          | BinaryOp::ZeroFillRShift => Type::Number,
          _ => Type::boolean(),
        };
        return self.logical_operands(block, Some(ty), operands, context);
      }
      operands.push((bin.op, &*bin.right));
      match bin.left.unwrap_parens() {
        Expr::Bin(left) => bin = left,
        left => break left,
      }
    };
    let ty = self.expression(block, first, context);
    self.logical_operands(block, ty, operands, context)
  }

  fn logical_operands(
    &mut self,
    block: usize,
    mut ty: Option<Type>,
    operands: Vec<(BinaryOp, &'a Expr)>,
    context: &Context,
  ) -> Option<Type> {
    for (op, operand) in operands.into_iter().rev() {
      let left = ty?;
      let is_nullish = |ty: &Type| ty.is_nullish() || *ty == Type::Other;
      let rest = match op {
        BinaryOp::LogicalAnd if !left.with_truthiness(true).is_never() => left.with_truthiness(false),
        BinaryOp::LogicalOr if !left.with_truthiness(false).is_never() => left.with_truthiness(true),
        BinaryOp::NullishCoalescing if left.members().iter().any(is_nullish) => left.without(Literal::is_nullish),
        _ => {
          ty = Some(left);
          continue;
        }
      };
      let right = self.expression(block, operand, context);
      ty = Type::union([Some(rest), right]);
    }
    ty
  }

  /// The type of a member, which can come from a base class or an interface.
  pub fn member(&mut self, ty: &Type, name: &Atom) -> Option<Type> {
    match ty {
      Type::Function(_) => None,
      Type::Global(global) => match (global.as_str(), name.as_str()) {
        ("Object", "freeze") => Some(Type::Global("freeze".into())),
        ("Symbol", _) => Some(Type::Other),
        ("globalThis", "Object" | "Symbol" | "globalThis") => Some(Type::Global(name.clone())),
        _ => None,
      },
      Type::Object(scope) => self.property(*scope, name),
      Type::Union(types) => {
        let types: Vec<_> = types.iter().map(|ty| self.member(ty, name)).collect();
        Type::union(types)
      }
      ty if ty.is_nullish() => None,
      Type::Auto | Type::Enum(_) | Type::Literal(..) | Type::Number | Type::Other | Type::String => Some(Type::Other),
    }
  }

  fn member_context(&mut self, context: &Context, name: &Atom) -> Context {
    let expected = match &context.expected {
      Some(Some(ty)) => {
        let ty = ty.clone();
        Some(self.member(&ty, name))
      }
      expected => expected.clone(),
    };
    Context {
      expected,
      frozen: false,
      ..context.clone()
    }
  }

  fn member_expression(&mut self, block: usize, mut expr: &'a Expr) -> Option<Type> {
    let mut path = vec![];
    loop {
      let member = match expr {
        Expr::Member(member) => member,
        Expr::OptChain(chain) => match &*chain.base {
          OptChainBase::Member(member) => member,
          OptChainBase::Call(_) => return None,
        },
        Expr::Paren(e) => {
          expr = &e.expr;
          continue;
        }
        _ => break,
      };
      path.push(&member.prop);
      expr = &member.obj;
    }
    let mut ty = self.expression(block, expr, &Context::default())?;
    let mut reference = match expr {
      Expr::Ident(id) => self.binding(block, id).map(|id| (id, vec![])),
      _ => None,
    };
    for prop in path.into_iter().rev() {
      let name = match prop {
        MemberProp::Computed(key) => match self.expression(block, &key.expr, &Context::default())? {
          Type::Literal(value, _) => value.text()?,
          Type::Number => {
            ty = self.element(&ty)?;
            reference = None;
            continue;
          }
          _ => return None,
        },
        MemberProp::Ident(name) => name.sym.clone(),
        MemberProp::PrivateName(_) => return None,
      };
      ty = self.member(&ty, &name)?;
      ty = self.narrowed_member(&mut reference, name, ty);
    }
    Some(ty)
  }

  /// The type of a property or an element. A mutable one gets a wider type, unless the context expects a literal.
  fn mutable(&mut self, block: usize, expr: &'a Expr, context: &Context) -> Option<Type> {
    let ty = self.expression(block, expr, context)?;
    if context.constant {
      return Some(ty.fix());
    }
    match &context.expected {
      Some(None) if matches!(ty, Type::Literal(_, Widening::Primitive)) => None,
      Some(Some(expected)) if is_literal_of(&ty, expected) => Some(ty.fix()),
      _ => self.widen(ty),
    }
  }

  /// The members that a computed name declares.
  pub fn names(&mut self, block: usize, expr: &'a Expr) -> Names {
    let Some(ty) = self.expression(block, expr, &Context::default()) else {
      return Names::Unknown;
    };
    let members = self.expand(&ty);
    let name = |ty: &Type| match ty {
      Type::Literal(value, _) => value.text(),
      _ => None,
    };
    match members.as_slice() {
      [ty] => name(ty).map_or(Names::None, Names::Known),
      members => {
        let names: Vec<_> = members.iter().filter_map(name).collect();
        if names.is_empty() {
          Names::None
        } else {
          Names::OneOf(names)
        }
      }
    }
  }

  fn narrowed_member(&self, reference: &mut Option<Reference>, name: Atom, ty: Type) -> Type {
    if self.inference.narrowed.is_empty() {
      return ty;
    }
    let Some(reference) = reference else { return ty };
    reference.1.push(name);
    self.inference.narrowed.get(reference).cloned().unwrap_or(ty)
  }

  /// The name of a property in an object literal, whose key can be any expression.
  fn object_key(&mut self, block: usize, key: &'a PropName) -> Names {
    match (member_name(key), key) {
      (MemberName::Known(name), _) => Names::Known(name),
      (_, PropName::Computed(computed)) => self.names(block, &computed.expr),
      _ => Names::None,
    }
  }

  /// Read the properties in order, because a later one replaces an earlier one.
  fn object_literal(&mut self, block: usize, object: &'a ObjectLit, context: &Context) -> Option<Type> {
    let mut shape = Shape {
      kind: Kind::Object,
      ..Default::default()
    };
    for prop in &object.props {
      let prop = match prop {
        PropOrSpread::Prop(prop) => &**prop,
        PropOrSpread::Spread(spread) => {
          self.spread(block, &spread.expr, &mut shape);
          continue;
        }
      };
      let name = match prop {
        Prop::Assign(_) => return None,
        Prop::Getter(GetterProp { key, .. })
        | Prop::KeyValue(KeyValueProp { key, .. })
        | Prop::Method(MethodProp { key, .. })
        | Prop::Setter(SetterProp { key, .. }) => {
          // This sets the prototype.
          if matches!(prop, Prop::KeyValue(_)) && is_proto_name(key) {
            continue;
          }
          match self.object_key(block, key) {
            Names::Known(name) => name,
            // This adds an index signature.
            Names::None => {
              shape.open = true;
              continue;
            }
            Names::OneOf(_) | Names::Unknown => {
              shape.invalidate();
              continue;
            }
          }
        }
        Prop::Shorthand(id) => id.sym.clone(),
      };
      let member = self.member_context(context, &name);
      let ty = match prop {
        Prop::Assign(_) => None,
        Prop::Getter(getter) => {
          let function = self.inference.add_closure(block, &getter.function);
          self.return_type(function)
        }
        Prop::KeyValue(pair) if context.frozen => self.expression(block, &pair.value, &member).map(Type::fix),
        Prop::KeyValue(pair) => self.mutable(block, &pair.value, &member),
        Prop::Method(method) => Some(Type::Function(self.inference.add_closure(block, &method.function))),
        Prop::Setter(_) => {
          shape.names.entry(name).or_insert(Field::Known(None));
          continue;
        }
        Prop::Shorthand(id) => match self.identifier(block, id) {
          Some(ty) if member.constant || context.frozen => Some(ty.fix()),
          Some(ty) => self.widen(ty),
          None => None,
        },
      };
      shape.names.insert(name, Field::Known(ty));
    }
    Some(self.shape(shape))
  }

  fn own_property(&mut self, scope: usize, name: &Atom) -> Option<Option<Type>> {
    self.read_enum(scope);
    self.read_computed(scope);
    if let Some(shape) = self.inference.shapes.get_mut(&scope) {
      if let Some(field) = shape.names.get_mut(name) {
        if let Field::Known(ty) = field {
          return Some(ty.clone());
        }
        // A cycle has no type.
        let field = std::mem::replace(field, Field::Known(None));
        let ty = self.elsewhere(|symbols| symbols.field(field));
        let shape = self.inference.shapes.get_mut(&scope)?;
        shape.names.insert(name.clone(), Field::Known(ty.clone()));
        return Some(ty);
      }
      match shape.kind {
        Kind::Array if name.parse::<usize>().is_ok() => return shape.element.clone(),
        Kind::Tuple if shape.tail.is_some() && name.parse::<usize>().is_ok() => return shape.tail.clone(),
        Kind::Array | Kind::Tuple if name == "length" => return Some(Some(Type::Number)),
        _ => {}
      }
    }
    let key = (scope, name.clone());
    if let Some(id) = self.inference.exported.get(&key).cloned() {
      return Some(self.declared(&id));
    }
    if let Some(scope) = self.object(&key) {
      return Some(Some(Type::Object(scope)));
    }
    self.is_declared(&key).then_some(None)
  }

  /// The scope of a base class or an interface.
  fn base(&mut self, scope: usize, index: usize) -> Option<usize> {
    let shape = self.inference.shapes.get_mut(&scope)?;
    let block = shape.block;
    // A cycle has no type.
    let base = std::mem::replace(&mut shape.bases[index], Value::None);
    let object = match base {
      Value::Object(object) => Some(object),
      base => self.elsewhere(|symbols| {
        let ty = match base {
          Value::Expr(base) | Value::Instance(base) => symbols.expression(block, base, &Context::default())?,
          Value::Interface(Expr::Ident(id)) => symbols.type_reference(block, id, vec![])?,
          _ => return None,
        };
        let Type::Object(object) = ty else { return None };
        if matches!(base, Value::Instance(_)) {
          symbols.inference.instances.get(&object).copied()
        } else {
          Some(object)
        }
      }),
    };
    if let Some(object) = object
      && let Some(shape) = self.inference.shapes.get_mut(&scope)
    {
      shape.bases[index] = Value::Object(object);
    }
    object
  }

  fn property(&mut self, scope: usize, name: &Atom) -> Option<Type> {
    let mut scopes = vec![scope];
    let mut visited = HashSet::new();
    let mut is_closed = true;
    while let Some(scope) = scopes.pop() {
      if visited.len() == MAX_TYPES {
        return None;
      }
      if !visited.insert(scope) {
        continue;
      }
      if let Some(ty) = self.own_property(scope, name) {
        return ty;
      }
      let shape = self.inference.shapes.get(&scope)?;
      if shape.open {
        return None;
      }
      is_closed &= !matches!(shape.kind, Kind::Array | Kind::Class);
      for index in (0..shape.bases.len()).rev() {
        scopes.push(self.base(scope, index)?);
      }
    }
    is_closed.then(|| Type::fixed(Literal::Undefined))
  }

  /// Find out which members the computed names of an object declare.
  fn read_computed(&mut self, scope: usize) {
    let Some(shape) = self.inference.shapes.get_mut(&scope) else {
      return;
    };
    let block = shape.block;
    for (expr, field) in std::mem::take(&mut shape.computed) {
      let names = self.elsewhere(|symbols| Some(symbols.names(block, expr)));
      let Some(shape) = self.inference.shapes.get_mut(&scope) else {
        return;
      };
      match names {
        Some(Names::Known(name)) => {
          shape.names.insert(name, field);
        }
        Some(Names::None) => {}
        _ => shape.open = true,
      }
    }
  }

  fn read_enum(&mut self, scope: usize) {
    let Some(enums) = self.inference.enums.remove(&scope) else {
      return;
    };
    self.inference.shapes.entry(scope).or_default();
    let parent = self.inference.enumeration.replace(scope);
    let mut members = vec![];
    let mut values = HashSet::new();
    for (block, enumeration) in enums {
      let mut next = Some(0.0);
      for member in &enumeration.members {
        let value = match member.init.as_deref() {
          Some(init) => self.fold(block, init),
          None => next.map(Literal::Number),
        };
        next = match value {
          Some(Literal::Number(value)) => Some(value + 1.0),
          _ => None,
        };
        // Members with the same value have the same type.
        let is_new = values.insert(
          value
            .as_ref()
            .map(|value| (value.text(), matches!(value, Literal::String(_)))),
        );
        let ty = value.map_or(Type::Number, |value| Type::Literal(value, Widening::Enum(scope)));
        if is_new {
          members.push(ty.clone());
        }
        if let Some(shape) = self.inference.shapes.get_mut(&scope) {
          shape.names.insert(enum_member_name(member), Field::Known(Some(ty)));
        }
      }
    }
    self.inference.enumeration = parent;
    self.inference.enum_members.insert(scope, members);
  }

  /// Infer the types of all names of a declaration.
  pub fn read_variable(&mut self, index: usize) {
    let variable = self.inference.variables[index];
    let ids = find_pat_ids::<_, Id>(variable.pat);
    if ids.first().is_none_or(|id| self.inference.types.contains_key(id)) {
      return;
    }
    // A cycle has no type.
    self.inference.types.extend(ids.into_iter().map(|id| (id, None)));
    let block = variable.block;
    let value = match variable.value {
      Value::Element(expr) => Some(self.element_type(block, expr)),
      Value::Expr(expr) => {
        let annotation = pattern_annotation(variable.pat);
        let context = Context {
          expected: annotation.map(|annotation| self.type_of(block, &annotation.type_ann)),
          tuple: !variable.pat.is_ident(),
          ..Default::default()
        };
        Some(self.expression(block, expr, &context))
      }
      Value::Key => Some(Some(Type::String)),
      Value::Instance(_) | Value::Interface(_) | Value::None | Value::Object(_) => None,
    };
    let source = Source { annotated: None, value };
    self.bind_pattern(block, variable.pat, source, variable.constant);
  }

  /// The elements of an array after the first ones.
  fn rest(&mut self, ty: &Type, start: usize) -> Option<Type> {
    let Type::Object(scope) = ty else { return None };
    let shape = self.inference.shapes.get(scope)?;
    match shape.kind {
      Kind::Array => Some(ty.clone()),
      Kind::Tuple if shape.names.len() <= MAX_TYPES => {
        let names = (start..shape.names.len()).filter_map(|index| {
          let field = shape.names.get(&Atom::from(index.to_string()))?;
          Some(((index - start).to_string().into(), field.clone()))
        });
        let shape = Shape {
          kind: Kind::Tuple,
          names: names.collect(),
          open: shape.open,
          tail: shape.tail.clone(),
          ..Default::default()
        };
        Some(self.shape(shape))
      }
      _ => None,
    }
  }

  fn return_type(&mut self, function: usize) -> Option<Type> {
    let signature = &mut self.inference.functions[function];
    if let Some(result) = &signature.result {
      return result.clone();
    }
    // A recursive function has no type here.
    signature.result = Some(None);
    let (block, annotation, body) = (signature.block, signature.annotation, signature.body);
    let narrowed = std::mem::take(&mut signature.narrowed);
    let result = if signature.deferred {
      Some(Type::Other)
    } else {
      self.elsewhere(|symbols| {
        if let Some(annotation) = annotation {
          return symbols.type_of(block, annotation);
        }
        symbols.inference.narrowed = narrowed;
        let ty = match body {
          Body::Expr(expr) => symbols.expression(block, expr, &Context::default()),
          Body::None => None,
          Body::Stmts(stmts) => {
            let mut values = vec![];
            if !matches!(stmts.last()?, Stmt::Return(_)) || !stmts.iter().all(|stmt| returned_values(stmt, &mut values))
            {
              return None;
            }
            let types: Vec<_> = values
              .into_iter()
              .map(|value| symbols.expression(block, value, &Context::default()))
              .collect();
            Type::union(types)
          }
        }?;
        if matches!(ty, Type::Literal(..)) {
          symbols.widen(ty)
        } else {
          Some(ty.fix())
        }
      })
    };
    self.inference.functions[function].result = Some(result.clone());
    result
  }

  fn shape(&mut self, shape: Shape<'a>) -> Type {
    let scope = self.new_scope();
    self.inference.shapes.insert(scope, shape);
    Type::Object(scope)
  }

  fn spread(&mut self, block: usize, expr: &'a Expr, shape: &mut Shape<'a>) {
    let source = match self.expression(block, expr, &Context::default()) {
      Some(Type::Object(scope)) => self.copyable_shape(scope),
      _ => None,
    };
    let Some(source) = source else {
      return shape.invalidate();
    };
    let open = source.open;
    let fields: Vec<_> = source
      .names
      .iter()
      .map(|(name, field)| (name.clone(), field.clone()))
      .collect();
    if open {
      shape.invalidate();
    }
    for (name, field) in fields {
      let ty = match field {
        Field::Known(ty) => ty,
        field => self.elsewhere(|symbols| symbols.field(field)),
      };
      // An optional property can leave the earlier one.
      let ty = match (&ty, shape.names.get(&name)) {
        (Some(ty), Some(Field::Known(known))) if ty.members().contains(&Type::fixed(Literal::Undefined)) => {
          let is_undefined = |value: &Literal| *value == Literal::Undefined;
          Type::union([Some(ty.without(is_undefined)), known.clone()])
        }
        _ => ty,
      };
      shape.names.insert(name, Field::Known(ty.and_then(|ty| self.widen(ty))));
    }
  }

  /// A template literal type with exactly one value has the type of its text.
  fn template(&mut self, quasis: &[TplElement], types: Vec<Option<Type>>) -> Option<Type> {
    let mut parts = vec![];
    let mut types = types.into_iter();
    for quasi in quasis {
      parts.push(quasi.cooked.as_ref()?.to_atom_lossy().into_owned());
      if let Some(ty) = types.next() {
        match self.expand(&ty?).as_slice() {
          [Type::Literal(value, _)] => parts.push(value.text()?),
          [_] => return Some(Type::Other),
          _ => return None,
        }
      }
    }
    concatenate(parts).map(Type::fixed)
  }

  fn generic_type(
    &mut self,
    block: usize,
    alias: &'a TsTypeAliasDecl,
    params: &'a TsTypeParamDecl,
    args: Vec<Option<Type>>,
  ) -> Option<Type> {
    // Generic types can use each other several times.
    if self.inference.instances_read == MAX_TYPES {
      return None;
    }
    self.inference.instances_read += 1;
    self.elsewhere(|symbols| {
      let mut args = args.into_iter();
      let mut types = HashMap::new();
      for param in &params.params {
        let ty = match (args.next(), &param.default) {
          (Some(ty), _) => ty,
          (None, Some(default)) => symbols.type_of(block, default),
          (None, None) => None,
        };
        types.insert(param.name.to_id(), ty);
      }
      let parent = std::mem::replace(&mut symbols.inference.type_arguments, types);
      let ty = symbols.type_of(block, &alias.type_ann);
      symbols.inference.type_arguments = parent;
      ty
    })
  }

  fn named_type(&mut self, id: &Id, args: Vec<Option<Type>>) -> Option<Type> {
    match self.inference.type_names.get(id)? {
      TypeName::Alias(block, alias) => {
        let (block, alias) = (*block, *alias);
        if let Some(params) = &alias.type_params {
          return self.generic_type(block, alias, params, args);
        }
        if let Some(ty) = self.inference.alias_types.get(id) {
          return ty.clone();
        }
        self.inference.alias_types.insert(id.clone(), None);
        let parent = std::mem::take(&mut self.inference.type_arguments);
        let ty = self.elsewhere(|symbols| symbols.type_of(block, &alias.type_ann));
        self.inference.type_arguments = parent;
        self.inference.alias_types.insert(id.clone(), ty.clone());
        ty
      }
      TypeName::Interface(scope) => Some(Type::Object(*scope)),
    }
  }

  /// The type that the name of a class or an enum stands for.
  fn object_type(&self, scope: usize) -> Option<Type> {
    if self.inference.enums.contains_key(&scope) || self.inference.enum_members.contains_key(&scope) {
      return Some(Type::Enum(scope));
    }
    self.inference.instances.get(&scope).map(|scope| Type::Object(*scope))
  }

  fn type_reference(&mut self, block: usize, id: &Ident, args: Vec<Option<Type>>) -> Option<Type> {
    let key = id.to_id();
    if let Some(ty) = self.inference.type_arguments.get(&key) {
      return ty.clone();
    }
    if self.inference.type_names.contains_key(&key) {
      return self.named_type(&key, args);
    }
    match self.inference.bindings.get(&key) {
      Some(Binding::Alias(block, name)) => {
        let (block, name) = (*block, *name);
        return self.elsewhere(|symbols| symbols.type_name(block, name, args));
      }
      Some(Binding::Object(scope)) => return self.object_type(*scope),
      Some(Binding::Variable(_)) => return None,
      None if !self.is_unresolved(id) => return None,
      None => {}
    }
    let key = self.lookup(block, &id.sym, false);
    self.exported_type(&key, args)
  }

  fn exported_type(&mut self, key: &Key, args: Vec<Option<Type>>) -> Option<Type> {
    if let Some(id) = self.inference.exported_types.get(key).cloned() {
      return self.named_type(&id, args);
    }
    if let Some(scope) = self.object(key) {
      return self.object_type(scope);
    }
    match self.inference.bindings.get(self.inference.exported.get(key)?)? {
      Binding::Alias(block, name) => {
        let (block, name) = (*block, *name);
        self.elsewhere(|symbols| symbols.type_name(block, name, args))
      }
      _ => None,
    }
  }

  fn type_name(&mut self, block: usize, name: &TsEntityName, args: Vec<Option<Type>>) -> Option<Type> {
    let qualified = match name {
      TsEntityName::Ident(id) => return self.type_reference(block, id, args),
      TsEntityName::TsQualifiedName(qualified) => qualified,
    };
    let Type::Object(scope) = self.elsewhere(|symbols| symbols.entity(block, &qualified.left))? else {
      return None;
    };
    let name = &qualified.right.sym;
    if matches!(self.object_type(scope), Some(Type::Enum(_))) {
      return self.property(scope, name).map(Type::fix);
    }
    self.exported_type(&(scope, name.clone()), args)
  }

  /// The type of a type annotation.
  fn type_of(&mut self, block: usize, ty: &'a TsType) -> Option<Type> {
    self.nested(|symbols| symbols.nested_type(block, ty))
  }

  fn nested_type(&mut self, block: usize, ty: &'a TsType) -> Option<Type> {
    match ty {
      TsType::TsArrayType(array) => {
        let element = self.type_of(block, &array.elem_type);
        Some(self.shape(Shape {
          element: Some(element),
          kind: Kind::Array,
          ..Default::default()
        }))
      }
      TsType::TsFnOrConstructorType(TsFnOrConstructorType::TsFnType(function)) => {
        let function = self.inference.add_function(Signature {
          block,
          annotation: Some(&function.type_ann.type_ann),
          body: Body::None,
          deferred: false,
          narrowed: HashMap::new(),
          result: None,
        });
        Some(Type::Function(function))
      }
      TsType::TsIndexedAccessType(access) => {
        let object = self.type_of(block, &access.obj_type)?;
        match self.type_of(block, &access.index_type)? {
          Type::Literal(value, _) => {
            let name = value.text()?;
            self.member(&object, &name)
          }
          Type::Number => self.element(&object),
          _ => None,
        }
      }
      TsType::TsKeywordType(keyword) => match keyword.kind {
        TsKeywordTypeKind::TsBooleanKeyword => Some(Type::boolean()),
        TsKeywordTypeKind::TsNullKeyword => Some(Type::fixed(Literal::Null)),
        TsKeywordTypeKind::TsNumberKeyword => Some(Type::Number),
        TsKeywordTypeKind::TsStringKeyword => Some(Type::String),
        TsKeywordTypeKind::TsUndefinedKeyword => Some(Type::fixed(Literal::Undefined)),
        // A comparison can give it a literal type.
        TsKeywordTypeKind::TsUnknownKeyword => None,
        _ => Some(Type::Other),
      },
      TsType::TsLitType(literal) => match &literal.lit {
        TsLit::BigInt(value) => Some(Type::fixed(Literal::BigInt(value.value.to_string().into()))),
        TsLit::Bool(value) => Some(Type::fixed(Literal::Boolean(value.value))),
        TsLit::Number(value) => Some(Type::fixed(Literal::Number(value.value))),
        TsLit::Str(value) => Some(Type::fixed(Literal::String(value.value.to_atom_lossy().into_owned()))),
        TsLit::Tpl(template) => {
          let types: Vec<_> = template.types.iter().map(|ty| self.type_of(block, ty)).collect();
          self.template(&template.quasis, types)
        }
      },
      TsType::TsOptionalType(optional) => Type::union([
        self.type_of(block, &optional.type_ann),
        Some(Type::fixed(Literal::Undefined)),
      ]),
      TsType::TsParenthesizedType(ty) => self.type_of(block, &ty.type_ann),
      TsType::TsTupleType(tuple) => {
        let mut shape = Shape {
          kind: Kind::Tuple,
          ..Default::default()
        };
        for (index, element) in tuple.elem_types.iter().enumerate() {
          if element.ty.is_ts_rest_type() {
            shape.open = true;
            break;
          }
          let ty = self.type_of(block, &element.ty);
          shape.names.insert(index.to_string().into(), Field::Known(ty));
        }
        Some(self.shape(shape))
      }
      TsType::TsTypeLit(literal) => {
        let mut shape = Shape::new(block);
        shape.add_signatures(block, &literal.members);
        if !self.inference.type_arguments.is_empty() {
          for field in shape.names.values_mut() {
            *field = Field::Known(self.field(field.clone()));
          }
        }
        Some(self.shape(shape))
      }
      TsType::TsTypeOperator(operator) => match operator.op {
        TsTypeOperatorOp::KeyOf => {
          let Type::Object(scope) = self.type_of(block, &operator.type_ann)? else {
            return None;
          };
          self.read_computed(scope);
          let shape = self.inference.shapes.get(&scope)?;
          let is_known = shape.kind == Kind::Object && !shape.open && shape.bases.is_empty();
          if !is_known || shape.names.len() > MAX_TYPES {
            return None;
          }
          let names = shape.names.keys().cloned();
          Type::union(names.map(|name| Some(Type::fixed(Literal::String(name)))))
        }
        TsTypeOperatorOp::ReadOnly => self.type_of(block, &operator.type_ann),
        TsTypeOperatorOp::Unique => Some(Type::Other),
      },
      TsType::TsTypePredicate(_) => Some(Type::Other),
      TsType::TsTypeQuery(TsTypeQuery {
        expr_name: TsTypeQueryExpr::TsEntityName(name),
        type_args: None,
        ..
      }) => self.entity(block, name).map(Type::fix),
      TsType::TsTypeRef(reference) => {
        let params = reference.type_params.iter().flat_map(|args| &args.params);
        let args: Vec<_> = params.map(|ty| self.type_of(block, ty)).collect();
        match &reference.type_name {
          TsEntityName::Ident(id) if self.is_unresolved(id) && self.is_global_type(block, &id.sym) => {
            let [ty] = args.as_slice() else { return None };
            match id.sym.as_str() {
              "Array" | "ReadonlyArray" => Some(self.shape(Shape {
                element: Some(ty.clone()),
                kind: Kind::Array,
                ..Default::default()
              })),
              "NonNullable" => Some(ty.as_ref()?.without(Literal::is_nullish)),
              "Readonly" => ty.clone(),
              _ => None,
            }
          }
          name => self.type_name(block, name, args),
        }
      }
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)) => {
        let types: Vec<_> = union.types.iter().map(|ty| self.type_of(block, ty)).collect();
        Type::union(types)
      }
      _ => None,
    }
  }

  fn is_global_type(&self, block: usize, name: &Atom) -> bool {
    let key = self.lookup(block, name, false);
    !self.is_declared(&key) && !self.inference.exported_types.contains_key(&key) && self.object(&key).is_none()
  }

  /// The type of a mutable variable with this value.
  fn widen(&mut self, ty: Type) -> Option<Type> {
    Some(match ty {
      Type::Literal(value, Widening::Primitive) => match value {
        Literal::BigInt(_) => Type::Other,
        Literal::Boolean(_) => Type::boolean(),
        Literal::Null | Literal::Undefined => Type::fixed(value),
        Literal::Number(_) => Type::Number,
        Literal::String(_) => Type::String,
      },
      Type::Literal(_, Widening::Enum(scope)) => Type::Enum(scope),
      Type::Union(types) => {
        let types: Vec<_> = types.iter().map(|ty| self.widen(ty.clone())).collect();
        return Type::union(types);
      }
      ty => ty,
    })
  }

  /// The type of a part of a pattern with a default value.
  fn with_default(&mut self, block: usize, source: Source, default: &'a Expr) -> Source {
    let is_undefined = |value: &Literal| *value == Literal::Undefined;
    let default = self.expression(block, default, &Context::default());
    Source {
      annotated: source.annotated.map(|ty| ty.map(|ty| ty.without(is_undefined))),
      value: Some(match source.value {
        Some(Some(ty)) => Type::union([Some(ty.without(is_undefined)), default]),
        Some(None) => None,
        None => default,
      }),
    }
  }
}

/// The declared type and the first value of a variable or a part of a pattern. The inner option is an unknown type.
struct Source {
  annotated: Option<Option<Type>>,
  value: Option<Option<Type>>,
}

impl Source {
  fn map(&self, mut map: impl FnMut(&Type) -> Option<Type>) -> Self {
    let mut map = |ty: &Option<Option<Type>>| ty.as_ref().map(|ty| ty.as_ref().and_then(&mut map));
    Self {
      annotated: map(&self.annotated),
      value: map(&self.value),
    }
  }
}

fn pattern_annotation(pat: &Pat) -> Option<&TsTypeAnn> {
  match pat {
    Pat::Array(pat) => pat.type_ann.as_deref(),
    Pat::Ident(pat) => pat.type_ann.as_deref(),
    Pat::Object(pat) => pat.type_ann.as_deref(),
    _ => None,
  }
}

/// Whether a context keeps the literal types of a value.
fn is_literal_of(ty: &Type, expected: &Type) -> bool {
  ty.members().iter().all(|ty| {
    expected.members().iter().any(|expected| match (ty, expected) {
      (Type::Literal(a, _), Type::Literal(b, _)) => std::mem::discriminant(a) == std::mem::discriminant(b),
      (Type::Literal(_, Widening::Enum(a)), Type::Enum(b)) => a == b,
      _ => false,
    })
  })
}

fn is_proto_name(key: &PropName) -> bool {
  match key {
    PropName::Ident(id) => id.sym == "__proto__",
    PropName::Str(value) => value.value == "__proto__",
    _ => false,
  }
}

/// Collects the values of the `return` statements. Fails for one without a value.
fn returned_values<'a>(stmt: &'a Stmt, values: &mut Vec<&'a Expr>) -> bool {
  if let Stmt::Return(stmt) = stmt {
    values.extend(stmt.arg.as_deref());
    return stmt.arg.is_some();
  }
  let mut valid = true;
  for_each_child(stmt, &mut |stmt| valid &= returned_values(stmt, values));
  valid
}

fn binary(op: BinaryOp, left: Literal, right: Literal) -> Option<Literal> {
  let (Literal::Number(left), Literal::Number(right)) = (&left, &right) else {
    return if op == BinaryOp::Add {
      concatenate([left.text()?, right.text()?])
    } else {
      None
    };
  };
  let (left, right) = (JsNumber::from(*left), JsNumber::from(*right));
  let value = match op {
    BinaryOp::Add => left + right,
    BinaryOp::BitAnd => left & right,
    BinaryOp::BitOr => left | right,
    BinaryOp::BitXor => left ^ right,
    BinaryOp::Div => left / right,
    BinaryOp::Exp => left.pow(right),
    BinaryOp::LShift => left << right,
    BinaryOp::Mod => left % right,
    BinaryOp::Mul => left * right,
    BinaryOp::RShift => left >> right,
    BinaryOp::Sub => left - right,
    BinaryOp::ZeroFillRShift => left.unsigned_shr(right),
    _ => return None,
  };
  Some(Literal::Number(*value))
}

fn concatenate(parts: impl IntoIterator<Item = Atom>) -> Option<Literal> {
  let mut text = String::new();
  for part in parts {
    text.push_str(&part);
    if text.len() > MAX_KEY_LENGTH {
      return None;
    }
  }
  Some(Literal::String(text.into()))
}
