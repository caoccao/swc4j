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

//! Infers the types of expressions as far as they can name a member.
//!
//! In TypeScript, `F[k] = 1` declares a property `x` of the function `F` if
//! the type of `k` is the literal type `"x"`. The value of `k` does not
//! count, e.g. `let k = "x"` has the type `string`. This follows the rules of
//! TypeScript for declarations, literals, type annotations and assignments.
//! `None` stands for a type that it does not know, such as the one of an
//! import.

use std::rc::Rc;

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::builder::is_logical_assignment;
use super::declarations::{Field, FunctionBody, MAX_KEY_LENGTH, Names, NumberKey, Shape};
use super::flow::address;
use super::lists::{Element, ElementKind, Part};
use super::signatures::SignatureKind;
use super::types::{Literal, MAX_TYPES, Origin, Type};
use crate::symbols::Symbols;
use crate::type_only::entity_root;

/// What the surrounding expression asks of a literal.
#[derive(Clone, Default)]
pub(super) struct Context {
  /// Inside of `as const`.
  pub is_constant: bool,
  /// The variables that receive the parts of the value decide whether a literal type stays.
  pub is_destructured: bool,
  /// The type of the place for the value, which can be unknown.
  pub expected: Option<Option<Type>>,
  /// `Object.freeze()` keeps the literal types of the properties.
  pub is_frozen: bool,
}

impl<'a> Symbols<'a> {
  pub fn expression_type(&mut self, block: usize, expr: &'a Expr) -> Option<Type> {
    self.expression(block, expr, &Context::default())
  }

  /// The type of a value for a variable or a member of this type.
  pub(super) fn initializer(&mut self, block: usize, expr: &'a Expr, expected: Option<Option<Type>>) -> Option<Type> {
    let context = Context {
      expected,
      ..Default::default()
    };
    self.expression(block, expr, &context)
  }

  /// The type of a value that an assignment takes apart, for targets of a type.
  pub(super) fn destructured_type(&mut self, block: usize, expr: &'a Expr, expected: Option<Type>) -> Option<Type> {
    let context = Context {
      expected: Some(expected),
      is_destructured: true,
      ..Default::default()
    };
    self.expression(block, expr, &context)
  }

  /// The type of each value that a loop reads from an expression.
  pub(super) fn element_type(&mut self, block: usize, expr: &'a Expr, is_await: bool) -> Option<Type> {
    let ty = self.expression_type(block, expr)?;
    if is_await {
      self.iteration(&ty, true)?.yielded
    } else {
      self.element(&ty)
    }
  }

  pub(super) fn expression(&mut self, block: usize, expr: &'a Expr, context: &Context) -> Option<Type> {
    self.nested(|symbols| symbols.nested_expression(block, expr, context))
  }

  fn nested_expression(&mut self, block: usize, expr: &'a Expr, context: &Context) -> Option<Type> {
    // A literal for `const T` is read like one with `as const`. The type of a name stays the same.
    let is_literal = matches!(
      expr,
      Expr::Array(_) | Expr::Lit(_) | Expr::Object(_) | Expr::Tpl(_) | Expr::Unary(_)
    );
    if is_literal
      && !context.is_constant
      && let Some(Some(expected)) = &context.expected
      && let Some(is_mutable) = expected.members().iter().find_map(|ty| match ty {
        Type::Parameter(id) => self.inference.const_params.get(id).copied(),
        _ => None,
      })
    {
      let context = Context {
        is_constant: true,
        ..Default::default()
      };
      let ty = self.nested_expression(block, expr, &context)?.fix();
      return self.with_mutability(ty, is_mutable);
    }
    let literal = |value| {
      let origin = if context.is_constant {
        Origin::Fixed
      } else {
        Origin::Fresh
      };
      Some(Type::Literal(value, origin))
    };
    match expr {
      Expr::Array(array) => self.array(block, array, context),
      Expr::This(_) => self.inference.initializer_receivers.get(&block).cloned(),
      Expr::Arrow(arrow) => Some(self.function_type(block, FunctionBody::Arrow(arrow))),
      Expr::Assign(assign) => self.assignment_type(block, assign, context),
      Expr::Await(e) => {
        let ty = self.expression(block, &e.arg, context)?;
        self.awaited_type(&ty)
      }
      Expr::Bin(bin) => self.binary(block, bin, context),
      Expr::Call(call) => self.call(block, call, context),
      Expr::Class(class) => {
        let scope = self.new_scope();
        self.class(block, scope, &class.class);
        Some(Type::Object(scope))
      }
      Expr::Cond(cond) => {
        let mut cond = cond;
        let mut types = vec![];
        loop {
          types.push(self.expression(block, &cond.cons, context));
          match &*cond.alt {
            Expr::Cond(alternate) => cond = alternate,
            alternate => {
              types.push(self.expression(block, alternate, context));
              return Type::union_of_results(types);
            }
          }
        }
      }
      Expr::Fn(function) => Some(self.function_type(block, FunctionBody::Function(&function.function))),
      Expr::Ident(id) => self.identifier(block, id),
      Expr::Lit(Lit::BigInt(value)) => literal(Literal::BigInt(value.value.to_string().into())),
      Expr::Lit(Lit::Bool(value)) => literal(Literal::Boolean(value.value)),
      Expr::Lit(Lit::Null(_)) => literal(Literal::Null),
      Expr::Lit(Lit::Num(value)) => literal(Literal::number(value.value)),
      Expr::Lit(Lit::Regex(_)) => self.library_type(&"RegExp".into(), &[]),
      Expr::Lit(Lit::Str(value)) => literal(Literal::String(value.value.as_str()?.into())),
      Expr::Lit(_) => Some(Type::Other),
      Expr::OptChain(chain) if let OptChainBase::Call(call) = &*chain.base => {
        let (receiver, method) = self.member_expression(block, &call.callee)?;
        let bound = self.bound_type(block, &receiver, &method.without_nullish(), &call.args)?;
        if chain.optional && method.members().iter().any(Type::is_nullish) {
          Type::optional(Some(bound))
        } else {
          Some(bound)
        }
      }
      Expr::Member(_) | Expr::OptChain(_) => self.member_expression(block, expr).map(|(_, ty)| ty),
      Expr::New(new) => self.new_expression(block, new),
      Expr::Object(object) => self.object_literal(block, object, context),
      Expr::Paren(e) => self.expression(block, &e.expr, context),
      Expr::Seq(seq) => self.expression(block, seq.exprs.last()?, context),
      Expr::TaggedTpl(template) => match self.expression_type(block, &template.tag)? {
        Type::Global(name) if name == "String.raw" => Some(Type::String),
        Type::Function(function) if self.inference.functions[function].type_params.is_none() => {
          self.return_type(function)
        }
        _ => None,
      },
      Expr::Tpl(template) => {
        if let Some(value) = self.fold(block, expr) {
          return literal(value);
        }
        // A place for literal types keeps the ones in the template.
        let is_string = |ty: &Type| matches!(ty, Type::Literal(Literal::String(_), _) | Type::Template(_));
        let expected = context.expected.as_ref().and_then(Option::as_ref);
        if !context.is_constant && !expected.is_some_and(|ty| ty.members().iter().any(is_string)) {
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
          expected: context.expected.clone(),
          is_constant: true,
          ..Default::default()
        };
        self.expression(block, &e.expr, &context).map(Type::fix)
      }
      Expr::TsInstantiation(e) => self.expression(block, &e.expr, context),
      Expr::TsNonNull(e) => Some(self.expression(block, &e.expr, context)?.without_nullish()),
      Expr::TsSatisfies(e) => {
        // The code around it only sees the resulting type.
        let context = Context {
          expected: Some(self.type_of(block, &e.type_ann)),
          ..Default::default()
        };
        let ty = self.expression(block, &e.expr, &context)?;
        // An unknown type does not tell whether an array is a tuple.
        let is_unclear = context.expected == Some(None) && ty.members().iter().any(|ty| matches!(ty, Type::Object(_)));
        (!is_unclear).then_some(ty)
      }
      Expr::Unary(unary) => match (unary.op, unary.arg.unwrap_parens()) {
        (UnaryOp::Minus, Expr::Lit(Lit::Num(value))) => literal(Literal::number(-value.value)),
        (UnaryOp::Plus, Expr::Lit(Lit::Num(value))) => literal(Literal::number(value.value)),
        (UnaryOp::Void, _) => literal(Literal::Undefined),
        (UnaryOp::Minus | UnaryOp::Tilde, arg) => Some(self.arithmetic_type(block, arg)),
        (UnaryOp::Plus, _) => Some(Type::Number),
        (UnaryOp::TypeOf, _) => Some(Type::String),
        (UnaryOp::Bang | UnaryOp::Delete, _) => Some(Type::boolean()),
      },
      Expr::Update(update) => Some(self.arithmetic_type(block, &update.arg)),
      Expr::Yield(value) => self.yield_type(block, value),
      _ => None,
    }
  }

  fn function_type(&mut self, block: usize, function: FunctionBody<'a>) -> Type {
    // Ordinary functions capture the parameters but have their own receiver. Arrows retain both.
    let block = if let FunctionBody::Function(body) = function
      && self.inference.initializer_receivers.contains_key(&block)
    {
      let scope = self.type_scope(block);
      if let Some(annotation) = body.this_param.as_ref().and_then(|param| param.type_ann.as_ref())
        && let Some(receiver) = self.type_of(block, &annotation.type_ann)
      {
        self.inference.initializer_receivers.insert(scope, receiver);
      }
      scope
    } else {
      block
    };
    Type::Function(self.inference.add_function(block, function))
  }

  fn assignment_type(&mut self, block: usize, assign: &'a AssignExpr, context: &Context) -> Option<Type> {
    if assign.op == AssignOp::Assign {
      let context = Context {
        expected: self.assigned_context(block, &assign.left),
        ..context.clone()
      };
      return self.expression(block, &assign.right, &context);
    }
    if !is_logical_assignment(assign.op) {
      return if assign.op == AssignOp::AddAssign {
        Some(Type::Other)
      } else {
        Some(Type::Number)
      };
    }
    let AssignTarget::Simple(target) = &assign.left else {
      return None;
    };
    let left = match target {
      SimpleAssignTarget::Ident(id) => {
        let id = self.binding(block, id)?;
        self.declared(&id)
      }
      _ => None,
    };
    let op = match assign.op {
      AssignOp::AndAssign => BinaryOp::LogicalAnd,
      AssignOp::OrAssign => BinaryOp::LogicalOr,
      _ => BinaryOp::NullishCoalescing,
    };
    self.logical_operands(block, left, vec![(op, &assign.right)], context)
  }

  fn array(&mut self, block: usize, array: &'a ArrayLit, context: &Context) -> Option<Type> {
    let expected = context.expected.as_ref().and_then(Option::as_ref);
    let is_tuple = context.is_constant || expected.is_some_and(|ty| self.is_tuple_like(ty));
    let mut parts = vec![];
    let mut elements = vec![];
    // The number of the elements before the first spread one, whose positions are known.
    let mut index = Some(0);
    for element in &array.elems {
      let ty = match element {
        Some(element) if element.spread.is_some() => {
          index = None;
          let source = self.expression(block, &element.expr, context);
          if is_tuple {
            parts.push(match source {
              Some(source) => Part::Spread(source),
              None => Part::Element(Element::new(ElementKind::Rest, None)),
            });
          } else {
            elements.push(source.and_then(|ty| self.element(&ty)));
          }
          continue;
        }
        Some(element) => {
          let name = index.unwrap_or_default().to_string().into();
          let member = self.member_context(context, &name);
          self.mutable(block, &element.expr, &member)
        }
        None => Some(Type::fixed(Literal::Undefined)),
      };
      index = index.map(|index| index + 1);
      if is_tuple {
        parts.push(Part::Element(Element::new(ElementKind::Required, ty)));
      } else {
        elements.push(ty);
      }
    }
    if is_tuple {
      // A place for a list that can change also takes one with `as const`.
      let is_mutable = expected.is_some_and(|ty| ty.members().iter().any(|ty| self.is_mutable_list(ty)));
      return self.tuple(parts, context.is_constant && !is_mutable);
    }
    Some(self.shape(Shape::array(Type::union_of_results(elements))))
  }

  /// The type of a name at its position.
  pub(super) fn identifier(&mut self, block: usize, id: &'a Ident) -> Option<Type> {
    if !self.inference.initializer_parameters.is_empty() {
      let mut scope = Some(block);
      while let Some(parent) = scope {
        if let Some(ty) = self
          .inference
          .initializer_parameters
          .get(&parent)
          .and_then(|params| params.get(&id.to_id()))
        {
          return ty.clone();
        }
        scope = self.parent_block(parent);
      }
    }
    if self.uses_library_value(block, id) {
      return super::library_types::global(&id.sym);
    }
    if let Some(binding) = self.binding(block, id) {
      let declared = self.declared(&binding);
      let reference = (binding, vec![]);
      return self.narrowed(&reference, declared, address(id), Some(id));
    }
    if Self::is_library_name(id) {
      return super::library_types::global(&id.sym);
    }
    if !self.is_unresolved(id) {
      return None;
    }
    let key = self.lookup(block, &id.sym, true);
    if Some(key.0) == self.inference.global_scope
      && super::library_declarations::is_namespace(&id.sym)
      && self.object(&key).is_some()
    {
      return super::library_types::global(&id.sym);
    }
    if let Some(scope) = self.object(&key) {
      return Some(Type::Object(scope));
    }
    if self.is_declared(&key) {
      return None;
    }
    super::library_types::global(&id.sym)
  }

  /// The type of the name in a type query or an alias.
  pub(super) fn entity(&mut self, block: usize, mut name: &'a TsEntityName) -> Option<Type> {
    let root = entity_root(name);
    let mut path = vec![];
    while let TsEntityName::TsQualifiedName(qualified) = name {
      path.push(qualified.right.sym.clone());
      name = &qualified.left;
    }
    let mut ty = self.identifier(block, root)?;
    let mut reference = self.binding(block, root).map(|id| (id, vec![]));
    for name in path.into_iter().rev() {
      ty = self.member(&ty, &name)?;
      if let Some(reference) = &mut reference {
        reference.1.push(name);
        ty = self.narrowed(reference, Some(ty), address(root), None)?;
      }
    }
    Some(ty)
  }

  /// Return the receiver and its member together so a method call never has to infer the receiver twice.
  pub(super) fn member_expression(&mut self, block: usize, mut expr: &'a Expr) -> Option<(Type, Type)> {
    let mut path = vec![];
    let mut is_optional = false;
    loop {
      let member = match expr {
        Expr::Member(member) => member,
        Expr::OptChain(chain) => {
          is_optional |= chain.optional;
          match &*chain.base {
            OptChainBase::Member(member) => member,
            OptChainBase::Call(_) => return None,
          }
        }
        Expr::Paren(e) => {
          expr = &e.expr;
          continue;
        }
        _ => break,
      };
      path.push(member);
      expr = &member.obj;
    }
    let mut ty = self.expression_type(block, expr)?;
    let mut reference = match expr {
      Expr::Ident(id) => self.binding(block, id).map(|id| (id, vec![])),
      _ => None,
    };
    let mut receiver = None;
    let mut is_missing = false;
    for member in path.into_iter().rev() {
      if is_optional {
        is_missing |= ty.members().iter().any(Type::is_nullish);
        ty = ty.without_nullish();
      }
      let owner: &Type = receiver.insert(ty);
      let name = match &member.prop {
        MemberProp::Computed(key) => {
          let key = self.expression_type(block, &key.expr)?;
          match self.expand(&key).as_slice() {
            [Type::Literal(value, _)] => value.name()?,
            [key @ (Type::Number | Type::String | Type::Symbol | Type::Unique(_))] => {
              ty = self.accessed_type(owner, key)?;
              reference = None;
              continue;
            }
            [Type::Other | Type::Any] => return Some((receiver?, Type::Any)),
            keys => {
              // Several names, e.g. the possible lengths of a tuple.
              let mut types = vec![];
              for key in keys {
                let Type::Literal(value, _) = key else { return None };
                types.push(self.member(owner, &value.name()?));
              }
              ty = Type::union(types)?;
              reference = None;
              continue;
            }
          }
        }
        MemberProp::Ident(name) => name.sym.clone(),
        MemberProp::PrivateName(_) => return None,
      };
      ty = match &member.prop {
        MemberProp::Ident(_) => self.named_member(owner, &name)?,
        _ => self.member(owner, &name)?,
      };
      if let Some(reference) = &mut reference {
        reference.1.push(name);
        // No condition changes the member of an enum.
        if !matches!(owner, Type::Object(scope) if self.inference.is_enum(*scope)) {
          ty = self.narrowed(reference, Some(ty), address(member), None)?;
        }
      }
    }
    if is_missing {
      ty = Type::optional(Some(ty))?;
    }
    Some((receiver?, ty))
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
      is_frozen: false,
      ..context.clone()
    }
  }

  /// The type of a property or an element. A mutable one gets a wider type, unless the context expects a literal.
  fn mutable(&mut self, block: usize, expr: &'a Expr, context: &Context) -> Option<Type> {
    let ty = self.expression(block, expr, context)?;
    if context.is_constant {
      return Some(ty.fix());
    }
    if context.is_destructured {
      return Some(ty);
    }
    match &context.expected {
      Some(None) if matches!(ty, Type::Literal(_, Origin::Fresh)) => None,
      Some(Some(expected)) if is_literal_of(&ty, expected) => Some(ty.fix()),
      _ => Some(ty.widen()),
    }
  }

  fn new_expression(&mut self, block: usize, new: &'a NewExpr) -> Option<Type> {
    match self.expression_type(block, &new.callee)? {
      Type::Global(name) => {
        let args = new.args.as_deref().unwrap_or_default();
        self.new_global(block, &name, args, new.type_args.as_deref())
      }
      Type::Library(library) if new.type_args.is_none() => {
        let signatures = self.signatures_of(&Type::Library(library), SignatureKind::Construct)?;
        let [function] = signatures.as_slice() else { return None };
        self.return_type(*function)
      }
      Type::Object(scope) => {
        if new.type_args.is_none()
          && let Some(Some((parent, params))) = self.inference.constructors.get(&scope).cloned()
          && let Some(type_params) = self.inference.class_params.get(&scope).copied()
        {
          let args = self.constructor_arguments(block, new.args.as_deref(), parent, params, type_params)?;
          return self.instance(scope, args);
        }
        if self.inference.instances.contains_key(&scope) {
          return self.class_instance(block, scope, new.type_args.as_deref());
        }
        let signatures = self.signatures_of(&Type::Object(scope), SignatureKind::Construct);
        if let Some([function]) = signatures.as_deref() {
          let is_generic = self.inference.functions[*function].type_params.is_some();
          return if is_generic { None } else { self.return_type(*function) };
        }
        self.class_instance(block, scope, new.type_args.as_deref())
      }
      _ => None,
    }
  }

  /// Read the properties in order, because a later one replaces an earlier one.
  fn object_literal(&mut self, block: usize, object: &'a ObjectLit, context: &Context) -> Option<Type> {
    let mut shape = Shape::object();
    for prop in &object.props {
      let prop = match prop {
        PropOrSpread::Prop(prop) => &**prop,
        PropOrSpread::Spread(spread) => {
          let source = self.expression_type(block, &spread.expr);
          if source.as_ref().is_some_and(Type::is_any) {
            return Some(Type::Any);
          }
          self.spread(source, &mut shape, context.is_constant);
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
            Names::Known(name) => {
              let is_number = self.is_number_key(block, key);
              shape.declare_key(&name, is_number.then_some(NumberKey::Number));
              name
            }
            Names::None => match key {
              PropName::Computed(key) if let Some(Type::Unique(symbol)) = self.expression_type(block, &key.expr) => {
                symbol.name()
              }
              // This adds an index signature.
              _ => {
                shape.is_open = true;
                continue;
              }
            },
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
          let function = self
            .inference
            .add_function(block, FunctionBody::Function(&getter.function));
          self.return_type(function)
        }
        Prop::KeyValue(pair) if context.is_frozen => {
          let member = Context {
            expected: Some(Some(Type::string(""))),
            ..member
          };
          self.expression(block, &pair.value, &member).map(Type::fix)
        }
        Prop::KeyValue(pair) => self.mutable(block, &pair.value, &member),
        Prop::Method(method) => Some(self.function_type(block, FunctionBody::Function(&method.function))),
        Prop::Setter(_) => {
          shape.names.entry(name).or_insert(Field::Known(None));
          continue;
        }
        Prop::Shorthand(id) => {
          let ty = self.identifier(block, id);
          match &member.expected {
            _ if member.is_constant || context.is_frozen => ty.map(Type::fix),
            _ if member.is_destructured => ty,
            Some(None) => None,
            Some(Some(expected)) if ty.as_ref().is_some_and(|ty| is_literal_of(ty, expected)) => ty.map(Type::fix),
            _ => ty.map(Type::widen),
          }
        }
      };
      shape.names.insert(name, Field::Known(ty));
    }
    Some(self.shape(shape))
  }

  /// `a && b`, `a || b` and `a ?? b` have the type of an operand. Other operators have no literal type.
  fn binary(&mut self, block: usize, bin: &'a BinExpr, context: &Context) -> Option<Type> {
    let mut operands = vec![];
    let mut bin = bin;
    let first = loop {
      if !bin.op.may_short_circuit() {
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
          | BinaryOp::ZeroFillRShift => self.arithmetic_type(block, &bin.right),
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

  /// The operands are in reverse order.
  fn logical_operands(
    &mut self,
    block: usize,
    mut ty: Option<Type>,
    operands: Vec<(BinaryOp, &'a Expr)>,
    context: &Context,
  ) -> Option<Type> {
    for (op, operand) in operands.into_iter().rev() {
      let mut left = ty?;
      if left.is_any() || left == Type::Unknown {
        ty = Some(left);
        continue;
      }
      if op != BinaryOp::NullishCoalescing && left.members().iter().any(|ty| matches!(ty, Type::Enum(_))) {
        // Each member of an enum has its own value.
        left = Type::from_members(self.expand(&left));
      }
      let is_nullish = |ty: &Type| ty.is_nullish() || *ty == Type::Other;
      let rest = match op {
        BinaryOp::LogicalAnd if !left.with_truthiness(true).is_never() => left.falsy_values(),
        BinaryOp::LogicalOr if !left.with_truthiness(false).is_never() => left.with_truthiness(true),
        BinaryOp::NullishCoalescing if left.members().iter().any(is_nullish) => left.without_nullish(),
        _ => {
          ty = Some(left);
          continue;
        }
      };
      let right = self.expression(block, operand, context);
      ty = if op == BinaryOp::LogicalAnd {
        Type::union([Some(rest), right])
      } else {
        Type::union_of_results([Some(rest), right])
      };
    }
    ty
  }

  /// The type of a calculation with an operand. All operands have the same one.
  fn arithmetic_type(&mut self, block: usize, operand: &'a Expr) -> Type {
    match self.expression_type(block, operand).map(|ty| ty.base()) {
      Some(Type::BigInt) => Type::BigInt,
      _ => Type::Number,
    }
  }

  /// The type of `a + b`, which is no literal.
  fn sum(&mut self, block: usize, mut bin: &'a BinExpr) -> Type {
    let mut kind = None;
    let mut is_uniform = true;
    loop {
      let left = bin.left.unwrap_parens();
      for operand in [Some(&*bin.right), (!matches!(left, Expr::Bin(_))).then_some(left)] {
        let Some(operand) = operand else { continue };
        let ty = self.expression_type(block, operand);
        match ty.map(|ty| ty.base()) {
          Some(Type::String) => return Type::String,
          Some(ty @ (Type::BigInt | Type::Number)) => is_uniform &= *kind.get_or_insert_with(|| ty.clone()) == ty,
          _ => is_uniform = false,
        }
      }
      match left {
        Expr::Bin(left) if left.op == BinaryOp::Add => bin = left,
        _ => break,
      }
    }
    kind.filter(|_| is_uniform).unwrap_or(Type::Other)
  }

  /// A template literal type names each combination of the types in it.
  pub(super) fn template(&mut self, quasis: &[TplElement], types: Vec<Option<Type>>) -> Option<Type> {
    /// The texts so far, and the types between them that have many values.
    type Parts = (Vec<Atom>, Vec<Type>);
    if types.iter().flatten().any(Type::is_deferred) {
      let limits = types.into_iter().map(|ty| ty?.limit()).collect();
      let limit = self.template(quasis, limits).unwrap_or(Type::String);
      return Some(Type::deferred(Some(limit), None));
    }
    let mut alternatives: Vec<Parts> = vec![(vec![Default::default()], vec![])];
    let append = |(texts, _): &mut Parts, text: Atom| {
      if let Some(last) = texts.last_mut() {
        *last = format!("{last}{text}").into();
      }
      texts.iter().map(|text| text.len()).sum::<usize>() <= MAX_KEY_LENGTH
    };
    let mut types = types.into_iter();
    for quasi in quasis {
      let text: Atom = quasi.cooked.as_ref()?.as_str()?.into();
      if !alternatives.iter_mut().all(|parts| append(parts, text.clone())) {
        return None;
      }
      let Some(ty) = types.next() else { continue };
      let mut next = vec![];
      for ty in self.expand(&ty?) {
        for mut parts in alternatives.iter().cloned() {
          match &ty {
            Type::Literal(value, _) if let Some(text) = value.text() => {
              if !append(&mut parts, text) {
                return None;
              }
            }
            Type::Template(template) => {
              let (texts, types) = &**template;
              if !append(&mut parts, texts[0].clone()) {
                return None;
              }
              parts.0.extend(texts[1..].iter().cloned());
              parts.1.extend(types.iter().cloned());
            }
            // TypeScript finds nothing in the number of an enum that it does not know.
            Type::Literal(Literal::Computed(_), _) => return Some(Type::String),
            Type::Any | Type::BigInt | Type::Number | Type::Parameter(_) | Type::String => {
              parts.0.push(Default::default());
              parts.1.push(ty.clone().fix());
            }
            _ => return None,
          }
          next.push(parts);
        }
        if next.len() > MAX_TYPES {
          return None;
        }
      }
      alternatives = next;
    }
    let types = alternatives.into_iter().map(|(mut texts, types)| {
      Some(match types.as_slice() {
        [] => Type::string(texts.remove(0)),
        // `${string}` is `string`, also several times.
        types if texts.iter().all(|text| text.is_empty()) && types.iter().all(|ty| *ty == Type::String) => Type::String,
        _ => Type::Template(Rc::new((texts, types))),
      })
    });
    Type::union(types)
  }
}

/// Whether a context keeps the literal types of a value.
fn is_literal_of(ty: &Type, expected: &Type) -> bool {
  ty.members().iter().all(|ty| {
    expected.members().iter().any(|expected| match (ty, expected.plain()) {
      (Type::Literal(a, _), Type::Literal(b, _)) => std::mem::discriminant(a) == std::mem::discriminant(b),
      (Type::Literal(_, origin), Type::Enum(owner)) => origin.owner() == Some(*owner),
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
