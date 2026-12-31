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

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Span};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;

use super::class::{Group, Lowering, Pending, TemporaryKeys, empty_list, method, private_ident, private_method};
use super::expressions::{Name, assign, computed, gets_name, literal_key, sequence, static_block, this};
use super::helpers::Helper;
use super::scan::{OuterCode, is_decorated};
use super::statics::needs_home_object;

/// The code that runs for each new object.
#[derive(Default)]
pub(super) struct InstanceCode {
  /// The initializers of the methods.
  pub extra: Option<Ident>,
  /// What the next field evaluates before its value.
  pub pending: Vec<Expr>,
}

/// The decorators of a member.
struct Application {
  /// How to reach a private member.
  access: Option<Expr>,
  decorators: Ident,
  is_static: bool,
  key: MemberKey,
  kind: &'static str,
}

impl Application {
  fn group(&self) -> Group {
    match (self.kind == "field", self.is_static) {
      (false, false) => Group::Methods,
      (false, true) => Group::StaticMethods,
      (true, false) => Group::Fields,
      (true, true) => Group::StaticFields,
    }
  }
}

struct MemberKey {
  hidden: Option<HiddenMethod>,
  name: Name,
}

/// A method with a temporary key, because another one could replace it before the decorators run, or because a private
/// member uses it. The first static block takes it from the class.
struct HiddenMethod {
  id: Ident,
  /// The key without the expressions that wait for one.
  key: PropName,
}

/// The text of a key whose evaluation does nothing. The one of `static ["prototype"]` fails.
fn known_key(key: &PropName, is_static: bool) -> Option<Str> {
  literal_key(key).filter(|name| !is_static || !key.is_computed() || name.value != "prototype")
}

/// A field, or the storage of an accessor.
struct Field {
  is_static: bool,
  key: FieldKey,
  /// The variables with the initializers from the decorators.
  lists: Option<(Ident, Ident)>,
  /// The name of an anonymous function in the value.
  name: Option<Name>,
  span: Span,
  value: Option<Box<Expr>>,
}

enum FieldKey {
  Private(PrivateName),
  Public(PropName),
}

/// What a method is for the other ones with the same key.
#[derive(Clone, Copy, PartialEq)]
enum MethodPart {
  All,
  Getter,
  Setter,
}

/// The methods with the same key.
#[derive(Clone, Copy, Default)]
struct SameKey {
  /// Whether there is a method of each part, and whether one of them has a decorator.
  parts: [Option<bool>; 3],
}

impl SameKey {
  fn add(&mut self, part: MethodPart, is_decorated: bool) {
    let known = &mut self.parts[part as usize];
    *known = Some(is_decorated || known.unwrap_or_default());
  }

  /// Whether a method replaces another one, and one of them has a decorator. Only a getter and a setter can share a key.
  fn has_conflict(&self, part: MethodPart, is_decorated: bool) -> bool {
    use MethodPart::{All, Getter, Setter};
    [All, Getter, Setter].into_iter().any(|other| {
      let is_pair = part != other && part != All && other != All;
      !is_pair && self.parts[other as usize].is_some_and(|other_decorated| is_decorated || other_decorated)
    })
  }
}

/// Whether a method has a key that could be any other one.
fn has_unknown_method(members: &[ClassMember], is_static: bool) -> bool {
  members.iter().any(|member| match member {
    ClassMember::AutoAccessor(AutoAccessor {
      key: Key::Public(key),
      is_static: member_static,
      ..
    }) => *member_static == is_static && literal_key(key).is_none(),
    ClassMember::Method(method) => method.is_static == is_static && literal_key(&method.key).is_none(),
    _ => false,
  })
}

/// The known keys of the members.
fn member_keys(members: &[ClassMember]) -> HashSet<Atom> {
  let key = |member: &ClassMember| match member {
    ClassMember::AutoAccessor(AutoAccessor {
      key: Key::Public(key), ..
    }) => literal_key(key),
    ClassMember::ClassProp(prop) => literal_key(&prop.key),
    ClassMember::Method(method) => literal_key(&method.key),
    _ => None,
  };
  let keys = members.iter().filter_map(key);
  keys.map(|key| key.value.to_atom_lossy().into_owned()).collect()
}

/// Whether a method could replace another one before the decorators of one of them run.
fn has_replaced_method(members: &[ClassMember], is_static: bool) -> bool {
  let mut all = SameKey::default();
  let mut unknown = SameKey::default();
  let mut known: HashMap<Str, SameKey> = HashMap::new();
  members.iter().any(|member| {
    let (key, part) = match member {
      ClassMember::AutoAccessor(AutoAccessor {
        key: Key::Public(key),
        is_static: member_static,
        ..
      }) if *member_static == is_static => (key, MethodPart::All),
      ClassMember::Method(method) if method.is_static == is_static => {
        let part = match method.kind {
          MethodKind::Getter => MethodPart::Getter,
          MethodKind::Method => MethodPart::All,
          MethodKind::Setter => MethodPart::Setter,
        };
        (&method.key, part)
      }
      _ => return false,
    };
    let is_decorated = is_decorated(member);
    let (same, has_conflict) = match literal_key(key) {
      Some(key) => {
        let same = known.entry(key).or_default();
        let has_conflict = same.has_conflict(part, is_decorated) || unknown.has_conflict(part, is_decorated);
        (same, has_conflict)
      }
      // It can be any of the other ones, even `Symbol.iterator` if a program replaces `Symbol`.
      None => (&mut unknown, all.has_conflict(part, is_decorated)),
    };
    same.add(part, is_decorated);
    all.add(part, is_decorated);
    has_conflict
  })
}

fn kind_name(kind: MethodKind) -> &'static str {
  match kind {
    MethodKind::Getter => "getter",
    MethodKind::Method => "method",
    MethodKind::Setter => "setter",
  }
}

/// `prefix` and the name of a member, if that is a valid name for a variable.
fn variable_name(prefix: &str, name: &Expr) -> String {
  if let Expr::Lit(Lit::Str(name)) = name
    && let Some(text) = name.value.as_str()
  {
    let text = text.trim_start_matches('#');
    if !text.is_empty() && text.len() < 40 && text.chars().all(Ident::is_valid_continue) {
      return format!("{prefix}_{text}");
    }
  }
  if prefix.is_empty() {
    // The name of a member without a known text.
    "_member".into()
  } else {
    prefix.into()
  }
}

pub(super) fn private_text(name: &PrivateName) -> Name {
  Name::new(Str::from(format!("#{}", name.name)), false)
}

fn private_member(object: Expr, name: &PrivateName) -> MemberExpr {
  MemberExpr {
    span: DUMMY_SP,
    obj: Box::new(object),
    prop: MemberProp::PrivateName(PrivateName {
      span: DUMMY_SP,
      name: name.name.clone(),
    }),
  }
}

/// The functions that reach a private member from outside of the class.
fn private_access(name: &PrivateName, has_get: bool, has_set: bool) -> Expr {
  let object = private_ident("_object");
  let value = private_ident("_value");
  let mut props = vec![];
  let mut add = |key: &str, params: Vec<Ident>, body: ArrowFunctionBody| {
    props.push(PropOrSpread::Prop(Box::new(Prop::KeyValue(KeyValueProp {
      key: PropName::Ident(key.into()),
      value: Box::new(
        ArrowExpr {
          params: params.into_iter().map(Pat::from).collect(),
          body: Box::new(body),
          ..Default::default()
        }
        .into(),
      ),
    }))));
  };
  if has_get {
    let member: Expr = private_member(object.clone().into(), name).into();
    add("get", vec![object.clone()], ArrowFunctionBody::Expr(Box::new(member)));
  }
  if has_set {
    let member = private_member(object.clone().into(), name);
    let stmt = Expr::from(value.clone())
      .make_assign_to(AssignOp::Assign, member.into())
      .into_stmt();
    let body = FunctionBody {
      span: DUMMY_SP,
      stmts: vec![stmt],
    };
    add(
      "set",
      vec![object.clone(), value],
      ArrowFunctionBody::FunctionBody(body),
    );
  }
  let test = BinExpr {
    span: DUMMY_SP,
    op: BinaryOp::In,
    left: Box::new(Expr::PrivateName(PrivateName {
      span: DUMMY_SP,
      name: name.name.clone(),
    })),
    right: Box::new(object.clone().into()),
  };
  add("has", vec![object], ArrowFunctionBody::Expr(Box::new(test.into())));
  ObjectLit { span: DUMMY_SP, props }.into()
}

impl Lowering<'_> {
  /// Lowers the members in the order of their evaluation.
  pub fn members(&mut self, members: Vec<ClassMember>, has_decorators: bool, outer: &OuterCode) {
    self.temporary_keys = TemporaryKeys::new(member_keys(&members));
    let hides_methods = [false, true].map(|is_static| {
      // No other method can have a temporary key.
      let has_host = is_static && (has_decorators || self.late.is_some()) && !outer.is_movable();
      let has_temporary_keys = has_host
        || members.iter().any(|member| match member {
          ClassMember::AutoAccessor(accessor) => {
            accessor.is_static == is_static && accessor.key.is_private() && is_decorated(member)
          }
          ClassMember::PrivateMethod(method) => {
            method.is_static == is_static && (is_decorated(member) || is_static && self.is_replaceable)
          }
          _ => false,
        });
      has_decorators && has_replaced_method(&members, is_static)
        || has_temporary_keys && has_unknown_method(&members, is_static)
    });
    let has_method_decorators = members.iter().any(|member| match member {
      ClassMember::Method(method) => !method.is_static && is_decorated(member),
      ClassMember::PrivateMethod(method) => !method.is_static && is_decorated(member),
      _ => false,
    });
    if has_method_decorators {
      let extra = self.variable("_extra", Some(empty_list()));
      let run = self.run(this(), extra.clone(), None);
      self.instance.pending.push(run);
      self.instance.extra = Some(extra);
    }
    for (index, mut member) in members.into_iter().enumerate() {
      let saved_key = self.saved_keys.remove(&index);
      let is_decorated = is_decorated(&member);
      match &mut member {
        ClassMember::AutoAccessor(AutoAccessor {
          key: Key::Public(key), ..
        }) => self.classes.unify_annotation(key),
        ClassMember::ClassProp(prop) if is_decorated => self.classes.unify_annotation(&mut prop.key),
        ClassMember::Method(method) if is_decorated || hides_methods[usize::from(method.is_static)] => {
          self.classes.unify_annotation(&mut method.key);
        }
        _ => {}
      }
      match member {
        ClassMember::AutoAccessor(accessor) => {
          let is_hidden = hides_methods[usize::from(accessor.is_static)];
          self.accessor(accessor, saved_key, is_hidden);
        }
        ClassMember::ClassProp(mut prop) => {
          let decorators = self.decorators(std::mem::take(&mut prop.decorators));
          let is_late = prop.is_static && self.late.is_some();
          let is_named = prop.value.as_deref().is_some_and(gets_name) && has_decorators;
          let is_annotated = self.classes.annotations.applies_to(&prop.key);
          let name = if let Some(name) = known_key(&prop.key, prop.is_static) {
            Some(Name::new(name, is_annotated))
          } else if is_late || is_named || decorators.is_some() || saved_key.is_some() {
            let id = self.key(&mut prop.key, saved_key, is_late);
            if !is_late {
              // The field evaluates its own key.
              self.take_key(&mut prop.key);
            }
            Some(Name::new(id, false))
          } else {
            self.plain_key(&mut prop.key, prop.is_static);
            None
          };
          let lists = decorators.zip(name.clone()).map(|(decorators, name)| {
            let application = Application {
              access: None,
              decorators,
              is_static: prop.is_static,
              key: MemberKey { hidden: None, name },
              kind: "field",
            };
            self.decorate_field(application, None)
          });
          self.field(Field {
            is_static: prop.is_static,
            key: FieldKey::Public(prop.key),
            lists,
            name,
            span: prop.span,
            value: prop.value,
          });
        }
        ClassMember::Method(mut method) => {
          let decorators = self.decorators(std::mem::take(&mut method.function.decorators));
          let is_hidden = hides_methods[usize::from(method.is_static)];
          if decorators.is_none() && !is_hidden {
            self.plain_key(&mut method.key, method.is_static);
            self.body.push(ClassMember::Method(method));
            continue;
          }
          let key = self.method_key(&mut method.key, None, method.is_static, is_hidden);
          self.decorate_method(decorators, key, method.kind, method.is_static);
          self.body.push(ClassMember::Method(method));
        }
        ClassMember::PrivateMethod(method)
          if !method.function.decorators.is_empty() || method.is_static && self.is_replaceable =>
        {
          self.private_method(method);
        }
        ClassMember::PrivateProp(mut prop) => {
          let decorators = self.decorators(std::mem::take(&mut prop.decorators));
          let name = private_text(&prop.key);
          let lists = decorators.map(|decorators| {
            let application = Application {
              access: Some(private_access(&prop.key, true, true)),
              decorators,
              is_static: prop.is_static,
              key: MemberKey {
                hidden: None,
                name: name.clone(),
              },
              kind: "field",
            };
            self.decorate_field(application, None)
          });
          self.field(Field {
            is_static: prop.is_static,
            key: FieldKey::Private(prop.key),
            lists,
            name: Some(name),
            span: prop.span,
            value: prop.value,
          });
        }
        ClassMember::StaticBlock(block) => match &mut self.late {
          Some(late) => late.add_block(block),
          None => self.body.push(block.into()),
        },
        member => self.body.push(member),
      }
    }
  }

  /// Evaluates the decorators of a member before its key.
  fn decorators(&mut self, decorators: Vec<Decorator>) -> Option<Ident> {
    if decorators.is_empty() {
      return None;
    }
    let id = private_ident("_decorators");
    let value = self.decorator_list(decorators);
    self.pending.push(id.clone(), true, value);
    Some(id)
  }

  /// Moves the evaluation of a computed key to a variable, which replaces the key. `is_moved_static` tells that the class
  /// does not see the key of a static member any more.
  fn key(&mut self, key: &mut PropName, saved: Option<Ident>, is_moved_static: bool) -> Ident {
    let id = saved.unwrap_or_else(|| private_ident("_key"));
    if let PropName::Computed(key) = key {
      let value = self.classes.convert_key(*key.expr.take(), is_moved_static);
      *key.expr = id.clone().into();
      self.pending.push(id.clone(), false, value);
    }
    id
  }

  /// Lets a key evaluate its own variable, after everything that waits for it.
  fn take_key(&mut self, key: &mut PropName) {
    if let (PropName::Computed(key), Some(Pending { id, value, .. })) = (key, self.pending.pop()) {
      self.variables.push((id.clone(), None));
      *key.expr = self.flush(assign(id, value));
    }
  }

  /// A key without a variable. Only the ones that can do something have to wait for the expressions before them.
  fn plain_key(&mut self, key: &mut PropName, is_static: bool) {
    if known_key(key, is_static).is_none()
      && let PropName::Computed(key) = key
    {
      *key.expr = self.flush(*key.expr.take());
    }
  }

  /// The key of a method that needs its name. A hidden method has another key until its decorators ran.
  fn method_key(&mut self, key: &mut PropName, saved: Option<Ident>, is_static: bool, is_hidden: bool) -> MemberKey {
    let is_annotated = self.classes.annotations.applies_to(key);
    let name = match known_key(key, is_static) {
      Some(name) => Name::new(name, is_annotated),
      None => {
        let id = self.key(key, saved, is_static && is_hidden);
        if !is_hidden {
          self.take_key(key);
        }
        Name::new(id, false)
      }
    };
    let hidden = is_hidden.then(|| {
      let (hidden, hidden_key) = self.hidden_method(&name, is_static);
      *key = hidden_key;
      hidden
    });
    MemberKey { hidden, name }
  }

  /// Another key for a method with this name. `const _method = _takeMethod(this, _methodKey, "name");` gets the method.
  fn hidden_method(&mut self, name: &Name, is_static: bool) -> (HiddenMethod, PropName) {
    let text = self.temporary_keys.method();
    let text = self.classes.key_variable(text);
    let id = private_ident("_method");
    let args = [Self::target(is_static), text.clone().into(), name.arg(self.classes)];
    let method = self.helper(Helper::TakeMethod, args);
    self.taken_methods.push((id.clone(), Some(method)));
    let key = computed(DUMMY_SP, text.clone().into());
    let first_key = if self.pending.is_movable() {
      key.clone()
    } else {
      computed(DUMMY_SP, self.flush(text.into()))
    };
    (HiddenMethod { id, key }, first_key)
  }

  fn target(is_static: bool) -> Expr {
    if is_static {
      this()
    } else {
      this().make_member("prototype".into()).into()
    }
  }

  /// `_applyDecorators(this.prototype, "x", "field", _decorators, _metadata, _extra_x, _init_x)`
  fn apply(&mut self, application: Application, extra: Ident, initializers: Option<Ident>) -> Expr {
    let Application {
      access,
      decorators,
      is_static,
      key,
      kind,
    } = application;
    let name = key.name.arg(self.classes);
    let mut args = vec![
      Self::target(is_static),
      name,
      Str::from(kind).into(),
      decorators.into(),
      self.metadata.clone().into(),
      extra.into(),
    ];
    let mut optional = vec![
      initializers.map(Expr::from),
      access,
      key.hidden.map(|method| method.id.into()),
    ];
    while optional.last().is_some_and(Option::is_none) {
      optional.pop();
    }
    let undefined = || *Expr::undefined(DUMMY_SP);
    args.extend(optional.into_iter().map(|arg| arg.unwrap_or_else(undefined)));
    self.helper(Helper::ApplyDecorators, args)
  }

  /// Applies the decorators of a field or an accessor. Returns the variables with the initializers of the value, and with
  /// the ones that run after it.
  fn decorate_field(&mut self, application: Application, result: Option<Ident>) -> (Ident, Ident) {
    let name = &application.key.name.value;
    let (init, extra) = (variable_name("_init", name), variable_name("_extra", name));
    let initializers = self.variable(&init, Some(empty_list()));
    let extra = self.variable(&extra, Some(empty_list()));
    let group = application.group();
    let value = self.apply(application, extra.clone(), Some(initializers.clone()));
    let value = match result {
      Some(result) => assign(result, value),
      None => value,
    };
    self.applications[group as usize].push(value.into_stmt());
    (initializers, extra)
  }

  /// The variable for the initializers of the methods.
  fn method_extra(&mut self, is_static: bool) -> Ident {
    let extra = if is_static {
      &mut self.static_extra
    } else {
      &mut self.instance.extra
    };
    extra.get_or_insert_with(|| private_ident("_staticExtra")).clone()
  }

  fn decorate_method(&mut self, decorators: Option<Ident>, key: MemberKey, kind: MethodKind, is_static: bool) {
    let value = match decorators {
      Some(decorators) => {
        let extra = self.method_extra(is_static);
        let application = Application {
          access: None,
          decorators,
          is_static,
          key,
          kind: kind_name(kind),
        };
        self.apply(application, extra, None)
      }
      None => self.define_method(key, is_static),
    };
    self.applications[Self::method_group(is_static) as usize].push(value.into_stmt());
  }

  /// A method without decorators keeps its place between the others.
  fn define_method(&mut self, key: MemberKey, is_static: bool) -> Expr {
    let args = [Self::target(is_static), key.name.arg(self.classes)];
    let args = args.into_iter().chain(key.hidden.map(|method| method.id.into()));
    self.helper(Helper::DefineMethod, args)
  }

  fn method_group(is_static: bool) -> Group {
    if is_static {
      Group::StaticMethods
    } else {
      Group::Methods
    }
  }

  /// Adds a private method, which has to work for the final class.
  fn add_private(&mut self, key: PrivateName, kind: MethodKind, is_static: bool, params: Vec<Ident>, stmt: Stmt) {
    if is_static && self.is_replaceable {
      let method = private_method(key, kind, false, params, vec![stmt]);
      self.private_methods.push(method);
    } else {
      let method = private_method(key, kind, is_static, params, vec![stmt]);
      self.body.push(method);
    }
  }

  /// A private method cannot change, so its name becomes a getter of the final function. The original one stays a method
  /// with its class, for `super`.
  fn private_method(&mut self, mut method: PrivateMethod) {
    let PrivateMethod { is_static, kind, .. } = method;
    let decorators = self.decorators(std::mem::take(&mut method.function.decorators));
    let name = private_text(&method.key);
    let (hidden, key) = self.hidden_method(&name, is_static);
    let prefix = match kind {
      MethodKind::Getter => "_get",
      MethodKind::Method => "",
      MethodKind::Setter => "_set",
    };
    let result = self.variable(&variable_name(prefix, &name.value), None);
    let (params, stmt) = match kind {
      MethodKind::Getter => {
        let call = self.helper(Helper::Call, [result.clone().into(), this()]);
        (vec![], call.into_return_stmt().into())
      }
      MethodKind::Method => (vec![], Expr::from(result.clone()).into_return_stmt().into()),
      MethodKind::Setter => {
        let value = private_ident("_value");
        let args = [result.clone().into(), this(), value.clone().into()];
        let stmt = self.helper(Helper::Call, args).into_stmt();
        (vec![value], stmt)
      }
    };
    let forwarding_kind = if kind == MethodKind::Setter {
      MethodKind::Setter
    } else {
      MethodKind::Getter
    };
    let access = private_access(&method.key, kind != MethodKind::Setter, kind == MethodKind::Setter);
    self.body.push(ClassMember::Method(ClassMethod {
      span: method.span,
      key,
      function: method.function,
      kind,
      is_static,
      ..Default::default()
    }));
    self.add_private(method.key, forwarding_kind, is_static, params, stmt);
    let group = Self::method_group(is_static) as usize;
    let Some(decorators) = decorators else {
      let part = match kind {
        MethodKind::Getter => "get",
        MethodKind::Method => "value",
        MethodKind::Setter => "set",
      };
      let value = assign(result, hidden.id.make_member(part.into()).into());
      self.ready_methods.push(value.into_stmt());
      return;
    };
    let extra = self.method_extra(is_static);
    let application = Application {
      access: Some(access),
      decorators,
      is_static,
      key: MemberKey {
        hidden: Some(hidden),
        name,
      },
      kind: kind_name(kind),
    };
    let value = self.apply(application, extra, None);
    self.applications[group].push(assign(result, value).into_stmt());
  }

  /// A getter, a setter and a private field. The key runs once, in the getter.
  fn accessor(&mut self, mut accessor: AutoAccessor, saved_key: Option<Ident>, is_hidden: bool) {
    let is_static = accessor.is_static;
    let decorators = self.decorators(std::mem::take(&mut accessor.decorators));
    let storage = |lowering: &mut Self, name: &Name| {
      let name = variable_name("", &name.value);
      lowering
        .classes
        .private_name(if name == "_member" { "_accessor" } else { &name })
    };
    let value = private_ident("_value");
    let getter = |storage: &PrivateName| -> Stmt {
      let member = private_member(this(), storage);
      Expr::from(member).into_return_stmt().into()
    };
    let setter = |storage: &PrivateName| {
      let member = private_member(this(), storage);
      Expr::from(value.clone())
        .make_assign_to(AssignOp::Assign, member.into())
        .into_stmt()
    };
    let (name, storage, lists) = match accessor.key {
      Key::Private(key) => {
        let name = private_text(&key);
        let storage = storage(self, &name);
        let Some(decorators) = decorators else {
          self.add_private(key.clone(), MethodKind::Getter, is_static, vec![], getter(&storage));
          self.add_private(
            key,
            MethodKind::Setter,
            is_static,
            vec![value.clone()],
            setter(&storage),
          );
          return self.field(Field {
            is_static,
            key: FieldKey::Private(storage),
            lists: None,
            name: Some(name),
            span: accessor.span,
            value: accessor.value,
          });
        };
        let (hidden, first_key) = self.hidden_method(&name, is_static);
        let result = self.variable(&variable_name("", &name.value), None);
        let access = private_access(&key, true, true);
        let methods = [
          ClassMember::Method(method(
            first_key,
            MethodKind::Getter,
            is_static,
            vec![],
            vec![getter(&storage)],
          )),
          ClassMember::Method(method(
            hidden.key.clone(),
            MethodKind::Setter,
            is_static,
            vec![value.clone()],
            vec![setter(&storage)],
          )),
        ];
        let part = |part: &str| Expr::from(result.clone().make_member(part.into()));
        let get = self.helper(Helper::Call, [part("get"), this()]);
        let get = get.into_return_stmt().into();
        let set = self.helper(Helper::Call, [part("set"), this(), value.clone().into()]);
        let set = set.into_stmt();
        self.body.extend(methods);
        self.add_private(key.clone(), MethodKind::Getter, is_static, vec![], get);
        self.add_private(key, MethodKind::Setter, is_static, vec![value.clone()], set);
        let application = Application {
          access: Some(access),
          decorators,
          is_static,
          key: MemberKey {
            hidden: Some(hidden),
            name: name.clone(),
          },
          kind: "accessor",
        };
        let lists = self.decorate_field(application, Some(result));
        (name, storage, Some(lists))
      }
      Key::Public(mut key) => {
        let has_name = accessor.value.as_deref().is_some_and(gets_name);
        let (member_key, setter_key) = if decorators.is_none()
          && !is_hidden
          && !has_name
          && saved_key.is_none()
          && known_key(&key, is_static).is_none()
        {
          // Nothing needs the key after the setter.
          let id = self.classes.shared_key();
          if let PropName::Computed(key) = &mut key {
            let value = self.classes.convert_key(*key.expr.take(), false);
            *key.expr = self.flush(assign(id.clone(), value));
          }
          let key = MemberKey {
            hidden: None,
            name: Name::new(Str::from(""), false),
          };
          (key, computed(DUMMY_SP, id.into()))
        } else {
          let member_key = self.method_key(&mut key, saved_key, is_static, is_hidden);
          let setter_key = match (&member_key.hidden, &member_key.name.value) {
            (Some(hidden), _) => hidden.key.clone(),
            (None, Expr::Ident(id)) => computed(DUMMY_SP, id.clone().into()),
            _ => self.classes.copied_key(&key),
          };
          (member_key, setter_key)
        };
        let name = member_key.name.clone();
        let storage = storage(self, &name);
        let mut get = method(key, MethodKind::Getter, is_static, vec![], vec![getter(&storage)]);
        get.span = accessor.span;
        self.body.extend([
          ClassMember::Method(get),
          ClassMember::Method(method(
            setter_key,
            MethodKind::Setter,
            is_static,
            vec![value.clone()],
            vec![setter(&storage)],
          )),
        ]);
        let lists = match decorators {
          Some(decorators) => {
            let application = Application {
              access: None,
              decorators,
              is_static,
              key: member_key,
              kind: "accessor",
            };
            Some(self.decorate_field(application, None))
          }
          None => {
            if member_key.hidden.is_some() {
              let define = self.define_method(member_key, is_static);
              self.applications[Self::method_group(is_static) as usize].push(define.into_stmt());
            }
            None
          }
        };
        (name, storage, lists)
      }
    };
    self.field(Field {
      is_static,
      key: FieldKey::Private(storage),
      lists,
      name: Some(name),
      span: accessor.span,
      value: accessor.value,
    });
  }

  /// Adds a field after its decorators.
  fn field(&mut self, field: Field) {
    let Field {
      is_static,
      key,
      lists,
      name,
      span,
      value,
    } = field;
    let is_late = is_static && self.late.is_some();
    let is_private = matches!(key, FieldKey::Private(_));
    let mut pending = vec![];
    if !is_static {
      pending = std::mem::take(&mut self.instance.pending);
    } else if !is_private {
      let extra = self.late.as_mut().and_then(|late| late.take_initializers());
      pending.extend(extra.map(|extra| self.run(this(), extra, None)));
    }
    // The storage of an accessor has another name than the accessor.
    let is_storage = match (&key, name.as_ref().map(|name| &name.value)) {
      (FieldKey::Private(key), Some(Expr::Lit(Lit::Str(name)))) => {
        name.value.as_str().and_then(|name| name.strip_prefix('#')) != Some(&*key.name)
      }
      (FieldKey::Private(_), Some(_)) => true,
      _ => false,
    };
    let is_method = is_late && value.as_deref().is_some_and(needs_home_object);
    let is_moved = is_late && is_private || is_method || lists.is_some() || !pending.is_empty() || is_storage;
    let mut value = value.map(|value| match name.filter(|_| is_moved && gets_name(&value)) {
      Some(name) => Box::new(self.classes.with_name(*value, &name)),
      None => value,
    });
    let extra = lists.map(|(initializers, extra)| {
      let initial = value.take().unwrap_or_else(|| Expr::undefined(DUMMY_SP));
      value = Some(Box::new(self.run(this(), initializers, Some(*initial))));
      extra
    });
    if !pending.is_empty() {
      let last = value.take().unwrap_or_else(|| Expr::undefined(DUMMY_SP));
      value = Some(Box::new(sequence(pending, *last)));
    }
    if let Some(late) = self.late.as_mut().filter(|_| is_late) {
      match key {
        FieldKey::Private(key) => late.add_private(key, value.map(|value| *value)),
        FieldKey::Public(key) => late.add_field(ClassProp {
          span,
          key,
          value,
          ..Default::default()
        }),
      }
      extra.into_iter().for_each(|extra| late.add_initializers(extra));
      return;
    }
    self.body.push(match key {
      FieldKey::Private(key) => ClassMember::PrivateProp(PrivateProp {
        span,
        key,
        value,
        is_static,
        ..Default::default()
      }),
      FieldKey::Public(key) => ClassMember::ClassProp(ClassProp {
        span,
        key,
        value,
        is_static,
        ..Default::default()
      }),
    });
    let Some(extra) = extra else { return };
    let run = self.run(this(), extra, None);
    if is_static {
      self.body.push(static_block(vec![run.into_stmt()]));
    } else {
      self.instance.pending.push(run);
    }
  }
}
