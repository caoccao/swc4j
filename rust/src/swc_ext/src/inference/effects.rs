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

//! The calls that never return or that assert something. As in TypeScript, each name in front of such a call needs a type
//! that the program writes, so that the path through the code does not depend on inferred types.

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::contexts::Call;
use super::declarations::{Binding, Signature, Value, VariableKind, pattern_annotation};
use super::flow::{Event, address};
use super::references::private_name;
use super::signatures::SignatureKind;
use super::types::Type;
use crate::symbols::Symbols;

impl<'a> Symbols<'a> {
  /// Whether the names of a function start with one that can have a written type, so that the call can matter.
  pub(super) fn has_explicit_root(&self, block: usize, callee: &'a Expr) -> bool {
    let mut expr = callee.unwrap_parens();
    let mut is_member = false;
    loop {
      match expr {
        Expr::Ident(id) => {
          let Some(id) = self.binding(block, id) else {
            return false;
          };
          return match self.variable_of(&id) {
            Some(variable) => {
              pattern_annotation(variable.pat).is_some() || matches!(variable.value, Value::Element(..))
            }
            None => is_member || matches!(self.inference.bindings.get(&id), Some(Binding::Object(_))),
          };
        }
        Expr::Member(member) if !member.prop.is_computed() => {
          is_member = true;
          expr = member.obj.unwrap_parens();
        }
        Expr::OptChain(chain) if let OptChainBase::Member(member) = &*chain.base => {
          if member.prop.is_computed() {
            return false;
          }
          is_member = true;
          expr = member.obj.unwrap_parens();
        }
        Expr::This(_) => return is_member,
        Expr::SuperProp(member) => return member.prop.is_ident(),
        _ => return false,
      }
    }
  }

  /// Look up the functions of the calls in a container that can end a path or assert something.
  pub(super) fn resolve_calls(&mut self, container: usize) {
    if self.flow.pending.is_empty() {
      return;
    }
    let Some(calls) = self.flow.pending.remove(&container) else {
      return;
    };
    let mut unresolved = vec![];
    for node in calls {
      let block = self.flow.steps[node].block;
      let Event::Call(call, _) = self.flow.steps[node].event else {
        continue;
      };
      let mut is_complete = false;
      let function = self.declaration(|symbols| {
        let function = symbols.effect(block, call);
        is_complete = !symbols.inference.has_limits();
        function
      });
      if !is_complete {
        // Another request can go deeper.
        unresolved.push(node);
        continue;
      }
      let Some(function) = function else { continue };
      match self.inference.annotation(function) {
        Some(TsType::TsTypePredicate(_)) => self.flow.steps[node].event = Event::Call(call, Some(function)),
        _ => self.flow.end_path(node),
      }
    }
    if !unresolved.is_empty() {
      self.flow.pending.insert(container, unresolved);
    }
  }

  /// The function of a call if it never returns or if it asserts something.
  fn effect(&mut self, block: usize, call: Call<'a>) -> Option<usize> {
    let callee = call.callee;
    let functions = match self.declared_function(block, callee) {
      Some(function) => vec![function],
      None => {
        let ty = self.written_type_of(block, callee)?;
        self.signatures_of(&ty, SignatureKind::Call)?
      }
    };
    let site = self.call_site(block, call);
    let function = match functions.as_slice() {
      [function] => *function,
      functions => {
        let mut has_effect = false;
        for function in functions {
          has_effect |= self.has_effect(*function);
        }
        if !has_effect {
          return None;
        }
        self.selected_signature(&site, functions)?.function
      }
    };
    if !self.has_effect(function) {
      return None;
    }
    let signature = self.inference.functions[function].clone();
    if signature.type_params.is_none() {
      return Some(function);
    }
    let selection = self.selected_signature(&site, &[function])?;
    Some(self.inference.add_signature(Signature {
      block: selection.scope,
      type_params: None,
      ..signature
    }))
  }

  fn has_effect(&mut self, function: usize) -> bool {
    let signature = &self.inference.functions[function];
    let block = signature.block;
    match signature.annotation {
      Some(TsType::TsTypePredicate(predicate)) => predicate.asserts,
      Some(annotation) => self.type_of(block, annotation).is_some_and(|ty| ty.is_never()),
      None => false,
    }
  }

  /// The type of a function or an object if each of its names has a written type.
  fn written_type_of(&mut self, block: usize, expr: &'a Expr) -> Option<Type> {
    let expr = match expr.unwrap_parens() {
      Expr::OptChain(chain) => match &*chain.base {
        OptChainBase::Member(member) => return self.written_type_of_member(block, member),
        OptChainBase::Call(_) => return None,
      },
      expr => expr,
    };
    match expr {
      Expr::Ident(id) => {
        let Some(id) = self.binding(block, id) else {
          return self.expression_type(block, expr);
        };
        self.written_binding(&id)
      }
      Expr::Member(member) => self.written_type_of_member(block, member),
      Expr::SuperProp(member) => {
        let SuperProp::Ident(name) = &member.prop else {
          return None;
        };
        let base = self.base_of(member)?;
        self.written_member(&base, &name.sym, None)
      }
      Expr::This(this) => {
        if let Some(ty) = self.inference.initializer_receivers.get(&block) {
          return Some(ty.clone());
        }
        let receiver = self.flow.receivers.get(&address(this))?.clone();
        self.receiver_type(&receiver)
      }
      _ => None,
    }
  }

  fn written_type_of_member(&mut self, block: usize, member: &'a MemberExpr) -> Option<Type> {
    let name = match &member.prop {
      MemberProp::Computed(_) => return None,
      MemberProp::Ident(name) => name.sym.clone(),
      MemberProp::PrivateName(name) => private_name(name),
    };
    let class = match &member.prop {
      MemberProp::PrivateName(name) => self.private_class(name),
      _ => None,
    };
    let object = self.written_type_of(block, &member.obj)?;
    self.written_member(&object, &name, class)
  }

  fn written_binding(&mut self, id: &Id) -> Option<Type> {
    match self.inference.bindings.get(id)? {
      Binding::Alias(..) => match self.declared(id)? {
        // An alias of a variable has no type of its own.
        ty @ Type::Object(scope) if self.inference.classes.contains_key(&scope) => Some(ty),
        Type::Object(scope) if !self.inference.signatures(scope).is_empty() => Some(Type::Object(scope)),
        _ => None,
      },
      Binding::Object(scope) => Some(Type::Object(*scope)),
      Binding::Variable(index) => {
        let variable = self.inference.variables[*index];
        if pattern_annotation(variable.pat).is_some() {
          return variable.pat.as_ident().and_then(|_| self.declared(id));
        }
        match variable.value {
          Value::Element(expr, is_await) if variable.kind != VariableKind::Other || variable.pat.is_ident() => {
            let ty = self.written_type_of(variable.block, expr)?;
            if is_await {
              self.iteration(&ty, true)?.yielded
            } else {
              self.element(&ty)
            }
          }
          _ => None,
        }
      }
    }
  }

  /// The type of a member that a class, an interface or a namespace declares with a type.
  fn written_member(&mut self, object: &Type, name: &Atom, class: Option<usize>) -> Option<Type> {
    if let Type::Object(scope) = object {
      let key = (*scope, name.clone());
      if let Some(id) = self.inference.exported.get(&key).cloned() {
        return self.written_binding(&id);
      }
    }
    if name.starts_with("\0.") {
      let is_inferred = self.is_inferred_member(object, name)?;
      return if is_inferred {
        None
      } else {
        self.private_member(object, name, class)
      };
    }
    if self.is_inferred_member(object, name)? {
      return None;
    }
    self.named_member(object, name)
  }

  /// Whether the type of a member follows from its value.
  fn is_inferred_member(&mut self, object: &Type, name: &Atom) -> Option<bool> {
    let scope = self.object_of(object)?;
    for scope in self.lineage(scope) {
      let shape = self.inference.shapes.get(&scope)?;
      if shape.inferred.contains(name) {
        return Some(true);
      }
      if shape.names.contains_key(name) || shape.privates.contains_key(name) {
        return Some(false);
      }
    }
    Some(false)
  }
}
