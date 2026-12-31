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

//! Places the calls of legacy decorators, which `legacy_decorators` made. See there.

use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Spanned};
use swc_ecma_ast::*;
use swc_ecma_utils::{ExprFactory, IdentRenamer};
use swc_ecma_visit::VisitMutWith;

use super::class::{ClassValue, method, private_ident};
use super::expressions::{assign, call, computed, declare, literal_key, sequence, static_block, this, without_name};
use super::legacy_scopes::{OuterNames, can_move, function, member_decorators, param_decorators, use_name};
use super::scan::{OuterCode, PrivateReferences, declared_private_names, depends_on_strict_mode, mentions};
use super::suspended::constant_object;
use super::transform::Classes;

/// The calls of the decorators of a class.
pub(super) struct LegacyCalls {
  class: Option<Expr>,
  /// The variables that the keys of the class assign.
  keys: Vec<Ident>,
  members: Vec<Expr>,
  /// The variables of the function around the class for the decorators that run in the class.
  outer: OuterNames,
}

impl LegacyCalls {
  /// A decorator that needs the outer function can still capture the original class. Create its thunk outside the
  /// class and call it in place, so even a sibling that suspends cannot change its order or its lexical environment.
  fn defer_decorators(&mut self, name: &Ident, class: &Ident, exprs: &mut Vec<Expr>) {
    let members = self.members.iter_mut().flat_map(member_decorators);
    let params = self.class.iter_mut().flat_map(param_decorators);
    for decorator in members.chain(params) {
      if !mentions(decorator, name) {
        continue;
      }
      let code = OuterCode::of(decorator);
      if code.awaits || code.yields {
        continue;
      }
      let variable = private_ident("_decorator");
      let value = std::mem::replace(decorator, call(variable.clone(), []));
      let stmts = vec![
        super::function::use_strict(),
        declare(VarDeclKind::Const, [(name.clone(), Some(class.clone().into()))]),
        value.into_return_stmt().into(),
      ];
      let thunk = ArrowExpr {
        body: Box::new(ArrowFunctionBody::FunctionBody(FunctionBody { span: DUMMY_SP, stmts })),
        ..Default::default()
      };
      exprs.push(assign(variable.clone(), thunk.into()));
      self.keys.push(variable);
    }
  }

  /// Decorators that remain outside the class still have its strict semantics. Keep the surrounding lexical bindings and evaluation order.
  fn preserve_strict_mode(&mut self) {
    let members = self.members.iter_mut().flat_map(member_decorators);
    let params = self.class.iter_mut().flat_map(param_decorators);
    for decorator in members.chain(params) {
      if depends_on_strict_mode(decorator) {
        let code = OuterCode::of(decorator);
        if !code.awaits && !code.yields {
          *decorator = super::function::Around {
            arg: None,
            is_strict: true,
            stmts: vec![decorator.take().into_return_stmt().into()],
          }
          .into_call();
        }
      }
    }
  }

  /// Runs the decorators of the members in the class, after all of its other code.
  fn move_members(&mut self, class: &mut Class) {
    for call in &mut self.members {
      if let Expr::Call(call) = call {
        // The target is `this` of the static block.
        let args = call.args.iter_mut().enumerate().filter(|(index, _)| *index != 1);
        args.for_each(|(_, arg)| arg.visit_mut_with(&mut self.outer));
      }
    }
    let stmts = std::mem::take(&mut self.members).into_iter().map(Expr::into_stmt);
    class.body.push(static_block(stmts.collect()));
  }

  /// Gives the decorators of a class expression its name. The ones of the parameters run later, together with the ones of
  /// the class, so the class only provides functions that evaluate them. Returns the variables for these functions.
  pub fn move_into(&mut self, class: &mut Class, id: &Ident) {
    let is_used = self.members.iter().any(|call| use_name(call, id));
    if is_used && self.members.iter().all(can_move) {
      self.move_members(class);
    }
    let mut stmts = vec![];
    for decorator in self.class.iter_mut().flat_map(param_decorators) {
      if mentions(decorator, id) && can_move(decorator) {
        decorator.visit_mut_with(&mut self.outer);
        let variable = private_ident("_decorator");
        let value = std::mem::replace(decorator, call(variable.clone(), []));
        stmts.push(assign(variable.clone(), function(value)).into_stmt());
        self.keys.push(variable);
      }
    }
    if !stmts.is_empty() {
      class.body.push(static_block(stmts));
    }
  }

  fn mention(&self, id: &Ident) -> bool {
    let mut calls = self.members.iter().chain(&self.class);
    calls.any(|call| mentions(call, id))
  }

  fn rename(&mut self, id: &Ident, new: &Ident) {
    let renames = [(id.to_id(), new.to_id())].into_iter().collect();
    let mut renamer = IdentRenamer::new(&renames);
    let calls = self.members.iter_mut().chain(&mut self.class);
    calls.for_each(|call| call.visit_mut_with(&mut renamer));
  }
}

/// The statements around the one with a class.
#[derive(Default)]
pub(super) struct Around {
  pub after: Vec<Stmt>,
  pub before: Vec<Stmt>,
}

/// Replaces `this` in `_ts_decorate([...], this.prototype, ...)`.
fn set_target(call: &mut Expr, class: &Ident) {
  let Expr::Call(CallExpr { args, .. }) = call else {
    return;
  };
  let Some(target) = args.get_mut(1) else { return };
  match &mut *target.expr {
    Expr::Member(member) => *member.obj = class.clone().into(),
    target => *target = class.clone().into(),
  }
}

impl Classes {
  /// Takes the calls out of a class.
  pub fn legacy_calls(&mut self, class: &mut Class) -> Option<LegacyCalls> {
    let keys = self.legacy_keys.take()?;
    if class.decorators.is_empty() {
      self.legacy_keys = Some(keys);
      return None;
    }
    let mut variables = vec![];
    for member in &mut class.body {
      let key = match member {
        ClassMember::AutoAccessor(AutoAccessor {
          key: Key::Public(key), ..
        }) => key,
        ClassMember::ClassProp(prop) => &mut prop.key,
        ClassMember::Method(method) => &mut method.key,
        _ => continue,
      };
      match key {
        PropName::Computed(key) if let Some(id) = keys.get(&key.span.lo) => {
          *key.expr = assign(id.clone(), *key.expr.take());
          variables.push(id.clone());
        }
        key => self.unify_annotation(key),
      }
    }
    self.legacy_keys = Some(keys);
    class.decorators.visit_mut_with(self);
    let mut members: Vec<_> = class.decorators.drain(..).map(|decorator| *decorator.expr).collect();
    // Only the call for the class itself has no key.
    let is_class = |call: &mut Expr| matches!(call, Expr::Call(call) if call.args.len() == 2);
    let mut calls = LegacyCalls {
      class: members.pop_if(is_class),
      keys: variables,
      members,
      outer: OuterNames::default(),
    };
    let names = declared_private_names(class);
    if !names.is_empty() {
      // Keep the fast path for decorators that can all run in one static block.
      if calls.members.iter().all(can_move) && calls.members.iter().any(|call| PrivateReferences::uses(call, &names)) {
        calls.move_members(class);
      }
      let mut captures = vec![];
      let members = calls.members.iter_mut().flat_map(member_decorators);
      let params = calls.class.iter_mut().flat_map(param_decorators);
      for decorator in members.chain(params) {
        if !PrivateReferences::uses(decorator, &names) {
          continue;
        }
        let code = OuterCode::of(decorator);
        if code.awaits || code.yields {
          swc_common::errors::HANDLER.with(|handler| {
            handler
              .struct_span_err(
                decorator.span(),
                "A legacy decorator that needs the class's private environment cannot suspend",
              )
              .emit();
          });
          continue;
        }
        let variable = private_ident("_decorator");
        let value = std::mem::replace(decorator, call(variable.clone(), []));
        captures.push(assign(variable.clone(), function(value)));
        calls.keys.push(variable);
      }
      if !captures.is_empty() {
        self.capture_decorators(class, captures);
      }
    }
    Some(calls)
  }

  /// A computed key has both the private environment and the surrounding function's lexical bindings.
  /// Only create the arrows here. Their calls stay in the original decorator lists, after static initialization.
  fn capture_decorators(&mut self, class: &mut Class, captures: Vec<Expr>) {
    for member in &mut class.body {
      let key = match member {
        ClassMember::ClassProp(prop) => &mut prop.key,
        ClassMember::Method(method) => &mut method.key,
        ClassMember::AutoAccessor(AutoAccessor {
          key: Key::Public(key), ..
        }) => key,
        _ => continue,
      };
      let value = match key {
        PropName::Computed(key) => *key.expr.take(),
        ref key => match literal_key(key) {
          Some(value) => value.into(),
          None => continue,
        },
      };
      *key = computed(DUMMY_SP, sequence(captures, value));
      return;
    }
    // A decorated constructor parameter can be the only public part of the class.
    let host = self.key_variable("_host".into());
    let key = computed(DUMMY_SP, sequence(captures, host.clone().into()));
    let delete = UnaryExpr {
      span: DUMMY_SP,
      op: UnaryOp::Delete,
      arg: Box::new(this().computed_member(host).into()),
    };
    class.body.insert(0, static_block(vec![delete.into_stmt()]));
    class.body.push(ClassMember::Method(method(
      key,
      MethodKind::Method,
      true,
      vec![],
      vec![],
    )));
  }

  /// Decorates a declared class in the statements after it.
  pub fn decorate_declaration(&mut self, class: &mut Class, id: &Ident, mut calls: LegacyCalls) {
    if !self.is_module {
      calls.preserve_strict_mode();
    }
    let id = Ident {
      span: DUMMY_SP,
      ..id.clone()
    };
    let mut variables = calls.keys;
    let mut decorated = calls.class;
    let outer = calls.outer.variables().into_iter().map(|(id, value)| (id, Some(value)));
    let outer: Vec<_> = outer.collect();
    if !outer.is_empty() {
      self.around.before.push(declare(VarDeclKind::Let, outer));
    }
    // The class uses the result of its decorators, too, but its own name is a constant with the original class.
    if let Some(call) = &mut decorated
      && mentions(&class.body, &id)
    {
      let alias = private_ident(&format!("_{}", id.sym));
      let renames = [(id.to_id(), alias.to_id())].into_iter().collect();
      class.body.visit_mut_with(&mut IdentRenamer::new(&renames));
      class
        .body
        .insert(0, static_block(vec![assign(alias.clone(), this()).into_stmt()]));
      *call = assign(alias.clone(), call.take());
      variables.push(alias);
    }
    if !variables.is_empty() {
      let variables = variables.into_iter().map(|id| (id, None));
      self.around.before.push(declare(VarDeclKind::Let, variables));
    }
    for mut call in calls.members {
      set_target(&mut call, &id);
      self.around.after.push(call.into_stmt());
    }
    if let Some(mut call) = decorated {
      match &mut call {
        Expr::Assign(assign) => set_target(&mut assign.right, &id),
        call => set_target(call, &id),
      }
      self.around.after.push(assign(id, call).into_stmt());
    }
  }

  /// Decorates a class that is a part of an expression: `(_class = class {}, _ts_decorate([...], _class), _class)`.
  pub fn decorate_expression(&mut self, class: Expr, value: ClassValue, mut calls: LegacyCalls) -> Expr {
    let id = private_ident("_class");
    let mut variables = vec![];
    let mut exprs = vec![];
    for (id, value) in std::mem::take(&mut calls.outer).variables() {
      exprs.push(assign(id.clone(), value));
      variables.push(id);
    }
    if let Some(name) = &value.ident {
      calls.defer_decorators(name, &id, &mut exprs);
    }
    if !self.is_module {
      calls.preserve_strict_mode();
    }
    // Only the code in the class can use its name, which stands for the original class.
    let original = value.ident.filter(|name| calls.mention(name)).map(|name| {
      let mut decorators = calls.members.iter().chain(&calls.class);
      let is_constant = decorators.any(|call| use_name(call, &name));
      let original = if calls.class.is_some() {
        private_ident(&format!("_{}", name.sym))
      } else {
        id.clone()
      };
      if is_constant {
        // A write has to fail.
        let object = private_ident("_constant");
        exprs.push(assign(object.clone(), constant_object(&name, &original)));
        let calls = calls.members.iter_mut().chain(&mut calls.class);
        calls.for_each(|call| self.replace_constant(call, &name, &object));
        variables.push(object);
      } else {
        calls.rename(&name, &original);
      }
      original
    });
    let class = match (&class, value.name) {
      (Expr::Class(ClassExpr { ident: None, .. }), Some(name)) => {
        if let Some((name, shared_name)) = value.shared_name {
          exprs.push(assign(name.clone(), shared_name.into()));
          variables.push(name);
        }
        self.with_name(class, &name)
      }
      _ => without_name(class),
    };
    exprs.push(match original {
      Some(original) if original.to_id() != id.to_id() => {
        variables.push(original.clone());
        assign(id.clone(), assign(original, class))
      }
      _ => assign(id.clone(), class),
    });
    for mut call in calls.members {
      set_target(&mut call, &id);
      exprs.push(call);
    }
    if let Some(mut call) = calls.class {
      set_target(&mut call, &id);
      exprs.push(assign(id.clone(), call));
    }
    variables.extend(calls.keys.into_iter().chain([id.clone()]));
    if !self.is_reentrant {
      self.temporaries.extend(variables);
      return sequence(exprs, id.into());
    }
    let variables = variables.into_iter().map(|id| (id, None));
    let mut stmts = vec![declare(VarDeclKind::Let, variables)];
    stmts.extend(exprs.into_iter().map(Expr::into_stmt));
    stmts.push(Expr::from(id).into_return_stmt().into());
    let function = ArrowExpr {
      body: Box::new(ArrowFunctionBody::FunctionBody(FunctionBody { span: DUMMY_SP, stmts })),
      ..Default::default()
    };
    call(function, [])
  }
}
