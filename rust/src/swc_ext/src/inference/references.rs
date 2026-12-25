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

//! The places in a program whose types depend on the path through the code: variables, `this`, `super`, and their members.
//!
//! The variables of one pattern such as `{ kind, value }` belong together. A test of one of them also tells something about
//! the others, so the pattern itself is a place, too.

use std::rc::Rc;

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::builder::is_logical_assignment;
use super::contexts::Destination;
use super::declarations::{Property, Signature, Value, Variable, VariableKind, pattern_annotation};
use super::flow::{Reference, address, reference_expr};
use super::signatures::SignatureKind;
use super::types::{MAX_TYPES, Type};
use crate::symbols::{MemberName, Symbols, computed_name, member_name};

/// What to find out about a place.
pub(super) struct Query {
  /// The address of the expression that reads the place.
  pub address: usize,
  pub reference: Reference,
  /// The index of the reference.
  pub index: usize,
  pub declared: Option<Type>,
  /// The type before the first statement.
  pub initial: Option<Type>,
  /// The outermost function to follow the variable to.
  pub container: usize,
}

/// A property of a tested object, and how the program reads it.
pub(super) struct TestedProperty {
  /// Whether it stands after `?.`, so that a missing object has the value `undefined`.
  pub is_optional: bool,
  /// Whether `!` after the object tells that it is not missing.
  pub is_present: bool,
  pub name: Atom,
}

/// A variable that takes a part of a value out of it, and the pattern that also declares other ones.
#[derive(Clone, Debug)]
pub(crate) struct PatternPart {
  pub name: Atom,
  pub pattern: Id,
}

/// The name of a pattern, which no variable has.
pub(crate) fn pattern_id(address: usize) -> Id {
  (format!("\0pattern {address}").into(), Default::default())
}

fn is_pattern_id(id: &Id) -> bool {
  id.0.starts_with("\0pattern ")
}

/// The names of the patterns in a declaration that have several parts.
pub(crate) fn pattern_ids(pat: &Pat) -> Vec<Id> {
  let mut ids = vec![];
  let mut patterns = vec![pat];
  while let Some(pat) = patterns.pop() {
    match pat {
      Pat::Array(array) => {
        ids.push(pattern_id(address(array)));
        patterns.extend(array.elems.iter().flatten());
      }
      Pat::Assign(assign) => patterns.push(&assign.left),
      Pat::Object(object) => {
        ids.push(pattern_id(address(object)));
        patterns.extend(object.props.iter().filter_map(|prop| match prop {
          ObjectPatProp::Assign(_) => None,
          ObjectPatProp::KeyValue(pair) => Some(&*pair.value),
          ObjectPatProp::Rest(rest) => Some(&*rest.arg),
        }));
      }
      Pat::Rest(rest) => patterns.push(&rest.arg),
      Pat::Expr(_) | Pat::Ident(_) | Pat::Invalid(_) => {}
    }
  }
  ids
}

/// The pattern directly around a variable, and the property that the variable takes. There is none for a variable with a
/// default value or after `...`.
fn part_of_pattern(pat: &Pat, id: &Id) -> Option<PatternPart> {
  let is_name = |pat: &Pat| matches!(pat, Pat::Ident(name) if name.to_id() == *id);
  let mut patterns = vec![pat];
  while let Some(pat) = patterns.pop() {
    match pat {
      Pat::Array(array) => {
        if let Some(index) = array.elems.iter().position(|pat| pat.as_ref().is_some_and(is_name)) {
          return (array.elems.len() > 1).then(|| PatternPart {
            name: index.to_string().into(),
            pattern: pattern_id(address(array)),
          });
        }
        patterns.extend(array.elems.iter().flatten());
      }
      Pat::Assign(assign) => patterns.push(&assign.left),
      Pat::Object(object) => {
        for prop in &object.props {
          let name = match prop {
            ObjectPatProp::Assign(assign) if assign.key.to_id() == *id => {
              assign.value.is_none().then(|| assign.key.sym.clone())?
            }
            ObjectPatProp::KeyValue(pair) if is_name(&pair.value) => match member_name(&pair.key) {
              MemberName::Known(name) => name,
              _ => return None,
            },
            ObjectPatProp::Assign(_) => continue,
            ObjectPatProp::KeyValue(pair) => {
              patterns.push(&pair.value);
              continue;
            }
            ObjectPatProp::Rest(rest) => {
              patterns.push(&rest.arg);
              continue;
            }
          };
          return (object.props.len() > 1).then(|| PatternPart {
            name,
            pattern: pattern_id(address(object)),
          });
        }
      }
      Pat::Rest(rest) => patterns.push(&rest.arg),
      Pat::Expr(_) | Pat::Ident(_) | Pat::Invalid(_) => {}
    }
  }
  None
}

/// The name of `this`, which is the same for all functions, because no path leads from one to another.
pub(crate) fn this_id() -> Id {
  ("\0this".into(), Default::default())
}

/// The name of `super`.
pub(crate) fn super_id() -> Id {
  ("\0super".into(), Default::default())
}

/// The name of a member such as `#a`. A string cannot have it, see `property_name`.
pub(crate) fn private_name(name: &PrivateName) -> Atom {
  format!("\0.{}", name.name).into()
}

/// The name of a member whose key is the value of a variable that does not change.
fn variable_name(id: &Id) -> Atom {
  format!("\0={} {}", id.1.as_u32(), id.0).into()
}

impl<'a> Symbols<'a> {
  /// The part of a pattern that a variable stands for. TypeScript only connects the variables of constants and of parameters
  /// that nothing assigns.
  pub(super) fn pattern_part(&mut self, id: &Id) -> Option<PatternPart> {
    if let Some(known) = self.inference.pattern_parts.get(id) {
      return known.clone();
    }
    let part = self.find_pattern_part(id);
    self.inference.pattern_parts.insert(id.clone(), part.clone());
    part
  }

  fn find_pattern_part(&self, id: &Id) -> Option<PatternPart> {
    let variable = self.variable_of(id)?;
    match variable.kind {
      VariableKind::Const => {}
      VariableKind::Local if matches!(variable.value, Value::Parameter { .. }) => {
        let index = self.variable_index(id)?;
        let mut names = self.inference.variable_names[index].iter();
        if names.any(|name| self.inference.last_assignments.contains_key(name)) {
          return None;
        }
      }
      _ => return None,
    }
    part_of_pattern(variable.pat, id)
  }

  /// The patterns that a test of a variable can tell something about.
  pub(super) fn patterns_of(&mut self, id: &Id) -> Vec<Id> {
    let part = self.pattern_part(id).map(|part| part.pattern);
    let function = match self.variable_of(id) {
      Some(Variable {
        pat: Pat::Ident(BindingIdent { type_ann: None, .. }),
        value: Value::Parameter {
          place: Some((function, _)),
          ..
        },
        ..
      }) => Some(pattern_id(*function)),
      _ => None,
    };
    part.into_iter().chain(function).collect()
  }

  /// The parameter of a callback that stands for a part of a list, e.g. in `on((kind, value) => ..)` for a function with
  /// `(...args: ["a", 1] | ["b", 2]) => void`.
  fn parameter_part(&mut self, id: &Id) -> Option<PatternPart> {
    let variable = *self.variable_of(id)?;
    let Value::Parameter {
      place: Some((function, index)),
      ..
    } = variable.value
    else {
      return None;
    };
    let Pat::Ident(BindingIdent { type_ann: None, .. }) = variable.pat else {
      return None;
    };
    let pattern = pattern_id(function);
    if !self.inference.types.contains_key(&pattern) {
      let ty = self.parameter_union(function);
      self.inference.types.insert(pattern.clone(), ty);
    }
    self.inference.types.get(&pattern)?.as_ref()?;
    Some(PatternPart {
      name: index.to_string().into(),
      pattern,
    })
  }

  /// The union of tuples that the parameters of a function without types stand for.
  fn parameter_union(&mut self, function: usize) -> Option<Type> {
    let variables = self.inference.parameter_variables.get(&function)?.clone();
    if variables.len() < 2 {
      return None;
    }
    let (block, place) = self.flow.function_places.get(&function)?.clone();
    let signature = self.contextual_signature(block, &place, function)?;
    let [param] = signature.params.as_slice() else {
      return None;
    };
    let ty = param.annotation.filter(|_| param.is_rest)?;
    let ty = self.type_of(signature.block, ty)?;
    let is_list = |ty: &Type| matches!(ty.plain(), Type::Object(_));
    let mut names = variables
      .iter()
      .flat_map(|index| self.inference.variable_names[*index].iter());
    let is_assigned = names.any(|name| self.inference.last_assignments.contains_key(name));
    (ty.members().len() > 1 && ty.members().iter().all(is_list) && !is_assigned).then_some(ty)
  }

  /// The signature that the place of a function asks for.
  pub(super) fn contextual_signature(
    &mut self,
    block: usize,
    place: &Rc<Destination<'a>>,
    function: usize,
  ) -> Option<Signature<'a>> {
    let ty = self.function_context(block, place, function)?.without_nullish();
    match self.signatures_of(&ty, SignatureKind::Call)?.as_slice() {
      [function] => Some(self.inference.functions[*function].clone()),
      functions => {
        let index = *self.inference.function_indices.get(&function)?;
        let body = self.inference.functions[index].body?;
        self.combined_signature(functions, body)
      }
    }
  }

  /// The type of a variable after the tests of the other variables in its pattern. The outer option is none if they tell
  /// nothing.
  pub(super) fn related_type(&mut self, id: &Id, name: &'a Ident) -> Option<Option<Type>> {
    let part = match self.pattern_part(id) {
      Some(part) => part,
      None => self.parameter_part(id)?,
    };
    let source = self.inference.types.get(&part.pattern)?.clone()?;
    if self.expand(&source).len() < 2 {
      return None;
    }
    let reference = (part.pattern, vec![]);
    let narrowed = self.narrowed(&reference, Some(source.clone()), address(name), Some(name));
    match narrowed {
      Some(ty) if ty == source => None,
      Some(ty) if ty.is_never() => Some(Some(ty)),
      Some(ty) => {
        let types: Vec<_> = ty
          .members()
          .iter()
          .map(|ty| self.named_member(ty, &part.name))
          .collect();
        Some(Type::union(types))
      }
      None => Some(None),
    }
  }

  /// Whether nothing assigns a variable after its declaration.
  pub(super) fn is_constant(&self, id: &Id) -> bool {
    if is_pattern_id(id) || *id == this_id() || *id == super_id() {
      return true;
    }
    match self.variable_of(id).map(|variable| variable.kind) {
      Some(VariableKind::Const) => true,
      Some(VariableKind::Local) => !self.inference.last_assignments.contains_key(id),
      _ => false,
    }
  }

  /// Whether a condition in a constant can still tell something about a place, because nothing can change its members.
  pub(super) fn is_constant_place(&mut self, query: &Query) -> Option<bool> {
    let (id, path) = &query.reference;
    if !self.is_constant(id) {
      return Some(false);
    }
    if path.is_empty() {
      return Some(true);
    }
    if *id == super_id() || is_pattern_id(id) {
      return None;
    }
    let mut ty = if *id == this_id() {
      let receiver = self.flow.receivers.get(&query.address)?.clone();
      self.receiver_type(&receiver)?
    } else {
      self.declared(id)?.without_nullish()
    };
    for name in path {
      let mut is_readonly = !ty.is_never();
      for member in self.expand(&ty) {
        is_readonly &= self.is_readonly_member(&member, name)?;
      }
      if !is_readonly {
        return Some(false);
      }
      let member = if name.starts_with("\0.") {
        self.private_member(&ty, name, None)
      } else {
        self.member(&ty, name)
      };
      ty = member?.without_nullish();
    }
    Some(true)
  }

  pub(super) fn is_readonly_member(&mut self, ty: &Type, name: &Atom) -> Option<bool> {
    if name.starts_with("\0=") {
      return Some(false);
    }
    let scope = self.object_of(ty)?;
    for scope in self.lineage(scope) {
      let shape = self.inference.shapes.get(&scope)?;
      if shape.is_list() {
        return Some(shape.is_readonly && shape.names.contains_key(name));
      }
      if shape.names.contains_key(name) || shape.privates.contains_key(name) {
        let is_known = shape.mapped.is_none() && shape.origin.is_none();
        return is_known.then_some(shape.readonly.contains(name));
      }
      if shape.is_open || self.is_intersection(scope) {
        return None;
      }
    }
    Some(false)
  }

  /// What kind of variable a place starts with. A pattern counts as a constant.
  pub(super) fn reference_kind(&self, id: &Id) -> Option<VariableKind> {
    if is_pattern_id(id) {
      return Some(VariableKind::Const);
    }
    self.variable_of(id).map(|variable| variable.kind)
  }

  /// The variable or its member that an expression reads or writes.
  pub(super) fn reference(&mut self, block: usize, expr: &'a Expr) -> Option<Reference> {
    let mut path = vec![];
    let mut expr = reference_expr(expr);
    let root = loop {
      let member = match expr {
        Expr::Ident(id) => break self.binding(block, id)?,
        Expr::Member(member) => member,
        Expr::OptChain(chain) => chain.base.as_member()?,
        Expr::SuperProp(member) => {
          let SuperProp::Ident(name) = &member.prop else {
            return None;
          };
          path.push(name.sym.clone());
          break super_id();
        }
        Expr::This(_) => break this_id(),
        _ => return None,
      };
      path.push(self.accessed_name(block, member)?);
      expr = reference_expr(&member.obj);
    };
    path.reverse();
    Some((root, path))
  }

  pub(super) fn member_reference(&mut self, block: usize, member: &'a MemberExpr) -> Option<Reference> {
    let (root, mut path) = self.reference(block, &member.obj)?;
    path.push(self.accessed_name(block, member)?);
    Some((root, path))
  }

  /// The name of a member if it is the same for each access: a literal, a constant, the member of an enum, or a variable that
  /// does not change.
  pub(super) fn accessed_name(&mut self, block: usize, member: &'a MemberExpr) -> Option<Atom> {
    match &member.prop {
      MemberProp::Computed(key) => match computed_name(&key.expr) {
        MemberName::Known(name) => Some(name),
        MemberName::Entity(expr) => {
          let variable = match expr {
            Expr::Ident(id) => Some(self.binding(block, id)?),
            _ => None,
          };
          let kind = variable
            .as_ref()
            .and_then(|id| self.variable_of(id))
            .map(|variable| variable.kind);
          if variable.is_none() || kind == Some(VariableKind::Const) {
            match self.expression_type(block, expr) {
              Some(Type::Literal(value, _)) if let Some(name) = value.name() => return Some(name),
              Some(Type::Unique(symbol)) => return Some(symbol.name()),
              _ => {}
            }
          }
          variable.filter(|id| self.is_constant(id)).map(|id| variable_name(&id))
        }
        MemberName::Other => None,
      },
      MemberProp::Ident(name) => Some(name.sym.clone()),
      MemberProp::PrivateName(name) => Some(private_name(name)),
    }
  }

  pub(super) fn target_reference(&mut self, block: usize, target: &'a SimpleAssignTarget) -> Option<Reference> {
    match target {
      SimpleAssignTarget::Ident(id) => Some((self.binding(block, id)?, vec![])),
      SimpleAssignTarget::Member(member) => self.member_reference(block, member),
      SimpleAssignTarget::Paren(e) => self.reference(block, &e.expr),
      SimpleAssignTarget::SuperProp(member) => match &member.prop {
        SuperProp::Ident(name) => Some((super_id(), vec![name.sym.clone()])),
        SuperProp::Computed(_) => None,
      },
      SimpleAssignTarget::TsNonNull(e) => self.reference(block, &e.expr),
      _ => None,
    }
  }

  /// Whether an expression has the value of the place, also as an assignment or the end of a sequence.
  pub(super) fn matches(&mut self, query: &Query, block: usize, mut expr: &'a Expr) -> bool {
    let reference = loop {
      expr = match reference_expr(expr) {
        Expr::Assign(assign) => match &assign.left {
          AssignTarget::Simple(target) if assign.op == AssignOp::Assign || is_logical_assignment(assign.op) => {
            break self.target_reference(block, target);
          }
          _ => break None,
        },
        Expr::Seq(seq) => match seq.exprs.last() {
          Some(expr) => expr,
          None => break None,
        },
        expr => break self.reference(block, expr),
      };
    };
    reference.is_some_and(|reference| reference == query.reference)
  }

  /// Whether an optional chain such as `a?.b` can only have a value if the place is not nullish.
  pub(super) fn is_in_chain(&mut self, query: &Query, block: usize, expr: &'a Expr) -> bool {
    let mut expr = reference_expr(expr);
    while let Some(object) = chain_object(expr) {
      expr = reference_expr(object);
      if self.matches(query, block, expr) {
        return true;
      }
    }
    false
  }

  /// The property that a condition tests and that can tell the members of a union apart.
  pub(super) fn tested_property(
    &mut self,
    query: &Query,
    ty: &Option<Type>,
    block: usize,
    expr: &'a Expr,
  ) -> Option<TestedProperty> {
    let has_members = |ty: &Option<Type>| ty.as_ref().is_some_and(|ty| ty.members().len() > 1);
    if !has_members(ty) && !has_members(&query.declared) {
      return None;
    }
    let property = self.possible_property(query, block, expr)?;
    let ty = ty.as_ref()?;
    // The declared type tells whether the property is different in its members, also if only one of them is left.
    let declared = query.declared.clone().filter(|declared| {
      let members = self.expand(declared);
      members.len() > 1
        && self
          .expand(ty)
          .iter()
          .all(|ty| members.iter().any(|member| member.is_same(ty)))
    });
    // If that is not known, nothing tells which members are left.
    let is_discriminant = self.is_discriminant(declared.as_ref().unwrap_or(ty), &property.name);
    is_discriminant.unwrap_or(true).then_some(property)
  }

  fn possible_property(&mut self, query: &Query, block: usize, expr: &'a Expr) -> Option<TestedProperty> {
    let expr = reference_expr(expr);
    let plain = |name| TestedProperty {
      is_optional: false,
      is_present: false,
      name,
    };
    if is_pattern_id(&query.reference.0) {
      let Expr::Ident(id) = expr else { return None };
      let id = self.binding(block, id)?;
      let part = match self.pattern_part(&id) {
        Some(part) => part,
        None => self.parameter_part(&id)?,
      };
      return (part.pattern == query.reference.0).then(|| plain(part.name));
    }
    let property = |symbols: &mut Self, block, expr: &'a Expr| {
      let (member, is_optional) = match expr {
        Expr::Member(member) => (member, false),
        Expr::OptChain(chain) => (chain.base.as_member()?, true),
        _ => return None,
      };
      if !symbols.matches(query, block, &member.obj) {
        return None;
      }
      Some(TestedProperty {
        is_optional,
        is_present: member.obj.unwrap_parens().is_ts_non_null(),
        name: symbols.accessed_name(block, member)?,
      })
    };
    let Expr::Ident(id) = expr else {
      return property(self, block, expr);
    };
    // A constant can hold the property.
    let id = self.binding(block, id)?;
    let variable = *self.variable_of(&id)?;
    let (VariableKind::Const, Value::Expr(init), None) =
      (variable.kind, variable.value, pattern_annotation(variable.pat))
    else {
      return None;
    };
    match variable.pat {
      Pat::Ident(_) => property(self, variable.block, reference_expr(init)),
      pat if self.matches(query, variable.block, init) => direct_name(pat, &id).map(plain),
      _ => None,
    }
  }

  /// Whether a property has different types in the members of a union, and one of them is a literal type.
  pub(super) fn is_discriminant(&mut self, ty: &Type, name: &Atom) -> Option<bool> {
    let members = self.expand(ty);
    if members.len() < 2 || members.len() > MAX_TYPES {
      return Some(false);
    }
    let mut first: Option<Type> = None;
    let (mut differs, mut has_literal, mut is_known) = (false, false, true);
    for member in members {
      if member.is_nullish() {
        continue;
      }
      let Some(scope) = self.object_of(&member) else {
        return Some(false);
      };
      let ty = match self.explicit_property(scope, name) {
        Property::Known(ty) => ty,
        Property::Missing => continue,
        Property::Unknown => {
          is_known = false;
          continue;
        }
      };
      has_literal |= ty.is_literal() || !ty.is_never() && ty.members().iter().all(|ty| matches!(ty, Type::Template(_)));
      match &first {
        Some(first) => differs |= !first.is_same(&ty),
        None => first = Some(ty),
      }
    }
    (is_known || differs && has_literal).then_some(differs && has_literal)
  }
}

/// The name of the property that a variable takes directly out of a value.
fn direct_name(pat: &Pat, id: &Id) -> Option<Atom> {
  let is_name = |pat: &Pat| matches!(pat, Pat::Ident(name) if name.to_id() == *id);
  match pat {
    Pat::Array(array) => {
      let index = array.elems.iter().position(|pat| pat.as_ref().is_some_and(is_name))?;
      Some(index.to_string().into())
    }
    Pat::Object(object) => object.props.iter().find_map(|prop| match prop {
      ObjectPatProp::Assign(assign) if assign.value.is_none() && assign.key.to_id() == *id => {
        Some(assign.key.sym.clone())
      }
      ObjectPatProp::KeyValue(pair) if is_name(&pair.value) => match member_name(&pair.key) {
        MemberName::Known(name) => Some(name),
        _ => None,
      },
      _ => None,
    }),
    _ => None,
  }
}

/// The object in front of the last part of an optional chain.
fn chain_object(expr: &Expr) -> Option<&Expr> {
  match expr {
    Expr::OptChain(chain) => Some(match &*chain.base {
      OptChainBase::Call(call) => &call.callee,
      OptChainBase::Member(member) => &member.obj,
    }),
    _ => None,
  }
}
