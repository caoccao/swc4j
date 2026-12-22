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

use swc_atoms::Atom;
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Span, Spanned};
use swc_ecma_ast::*;
use swc_ecma_utils::ExprFactory;
use swc_ecma_visit::VisitWith;

use super::class::{Group, Lowering, Pending, StaticPart, empty_list, method, private_ident, private_method};
use super::expressions::{assign, call, computed, gets_name, literal_key, sequence, this, to_property_key, with_name};
use super::helpers::Helper;
use super::scan::{StaticCode, is_decorated};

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
  /// The variable of a method that another one could replace before the decorators run, or that a private member uses.
  hidden: Option<Ident>,
  name: Expr,
}

/// A field, or the storage of an accessor.
struct Field {
  is_static: bool,
  key: FieldKey,
  /// The variables with the initializers from the decorators.
  lists: Option<(Ident, Ident)>,
  /// The name of an anonymous function in the value.
  name: Option<Expr>,
  span: Span,
  value: Option<Box<Expr>>,
}

enum FieldKey {
  Private(PrivateName),
  Public(PropName),
}

/// `[void 0, first, object, object.second]`, which holds the receiver of each decorator before it.
pub(super) fn decorator_list(decorators: Vec<Decorator>) -> Expr {
  let elems = decorators.into_iter().flat_map(|decorator| match *decorator.expr {
    expr if expr.unwrap_parens().is_super_prop() => vec![this().as_arg(), expr.as_arg()],
    expr => match with_receiver(expr.unwrap_parens()) {
      Some(pair) => pair,
      None => vec![Expr::undefined(DUMMY_SP).as_arg(), expr.as_arg()],
    },
  });
  ArrayLit {
    span: DUMMY_SP,
    elems: elems.map(Some).collect(),
  }
  .into()
}

/// The receiver and the function of a decorator such as `@object.method`. Both evaluate the object once.
fn with_receiver(expr: &Expr) -> Option<Vec<ExprOrSpread>> {
  let (member, is_optional) = match expr {
    Expr::Member(member) => (member, false),
    Expr::OptChain(OptChainExpr { base, .. }) => (base.as_member()?, true),
    _ => return None,
  };
  let is_simple_prop = !member.prop.is_computed();
  if !is_optional && is_simple_prop && matches!(&*member.obj, Expr::Ident(_) | Expr::This(_)) {
    return Some(vec![(*member.obj).clone().as_arg(), expr.clone().as_arg()]);
  }
  let object = private_ident("_object");
  let mut params = vec![object.clone()];
  let mut args = vec![(*member.obj).clone()];
  let prop = match &member.prop {
    MemberProp::Computed(key) => {
      let id = private_ident("_property");
      params.push(id.clone());
      args.push((*key.expr).clone());
      MemberProp::Computed(ComputedPropName {
        span: key.span,
        expr: Box::new(id.into()),
      })
    }
    prop => prop.clone(),
  };
  let member = MemberExpr {
    span: member.span,
    obj: Box::new(object.clone().into()),
    prop,
  };
  let value: Expr = if is_optional {
    OptChainExpr {
      span: expr.span(),
      optional: true,
      base: Box::new(OptChainBase::Member(member)),
    }
    .into()
  } else {
    member.into()
  };
  let pair = ArrayLit {
    span: DUMMY_SP,
    elems: vec![Some(Expr::from(object).as_arg()), Some(value.as_arg())],
  };
  let function = ArrowExpr {
    params: params.into_iter().map(Pat::from).collect(),
    body: Box::new(ArrowFunctionBody::Expr(Box::new(pair.into()))),
    ..Default::default()
  };
  Some(vec![ExprOrSpread {
    spread: Some(DUMMY_SP),
    expr: Box::new(call(function, args)),
  }])
}

/// What two methods with the same key do to each other.
#[derive(Clone, Copy, PartialEq)]
enum MethodPart {
  All,
  Getter,
  Setter,
}

/// The key of a method, as far as it is known.
#[derive(PartialEq)]
enum KnownKey {
  Text(Str),
  /// `Symbol.iterator`
  Symbol(Atom),
  Unknown,
}

fn known_key(key: &PropName) -> KnownKey {
  if let Some(text) = literal_key(key) {
    return KnownKey::Text(text);
  }
  if let PropName::Computed(key) = key
    && let Expr::Member(MemberExpr {
      obj,
      prop: MemberProp::Ident(prop),
      ..
    }) = &*key.expr
    && obj.as_ident().is_some_and(|id| id.sym == "Symbol")
  {
    return KnownKey::Symbol(prop.sym.clone());
  }
  KnownKey::Unknown
}

/// Whether a method could replace another one before the decorators of one of them run.
fn has_replaced_method(members: &[ClassMember], is_static: bool) -> bool {
  let methods = members.iter().filter_map(|member| match member {
    ClassMember::AutoAccessor(AutoAccessor {
      key: Key::Public(key),
      is_static: member_static,
      ..
    }) if *member_static == is_static => Some((known_key(key), MethodPart::All, is_decorated(member))),
    ClassMember::Method(method) if method.is_static == is_static => {
      let part = match method.kind {
        MethodKind::Getter => MethodPart::Getter,
        MethodKind::Method => MethodPart::All,
        MethodKind::Setter => MethodPart::Setter,
      };
      Some((known_key(&method.key), part, is_decorated(member)))
    }
    _ => None,
  });
  let methods: Vec<_> = methods.collect();
  if !methods.iter().any(|(_, _, is_decorated)| *is_decorated) {
    return false;
  }
  let mut known: Vec<&(KnownKey, MethodPart, bool)> = vec![];
  for method in &methods {
    let (key, part, is_decorated) = method;
    let is_replaced = known.iter().any(|(other, other_part, other_decorated)| {
      let is_pair = *part != MethodPart::All && *other_part != MethodPart::All && part != other_part;
      let is_same = key == other || *key == KnownKey::Unknown || *other == KnownKey::Unknown;
      is_same && !is_pair && (*is_decorated || *other_decorated)
    });
    if is_replaced {
      return true;
    }
    known.push(method);
  }
  false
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

fn private_text(name: &PrivateName) -> Expr {
  Str::from(format!("#{}", name.name)).into()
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
  pub fn members(&mut self, members: Vec<ClassMember>, has_decorators: bool, is_hoisted: impl Fn(usize) -> bool) {
    let hides_methods = [false, true].map(|is_static| has_decorators && has_replaced_method(&members, is_static));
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
    for (index, member) in members.into_iter().enumerate() {
      let is_hoisted = is_hoisted(index);
      let saved_key = self.saved_keys.remove(&index);
      match member {
        ClassMember::AutoAccessor(accessor) => {
          let is_hidden = hides_methods[usize::from(accessor.is_static)];
          self.accessor(accessor, saved_key, is_hidden, is_hoisted);
        }
        ClassMember::ClassProp(mut prop) => {
          let decorators = self.decorators(std::mem::take(&mut prop.decorators), is_hoisted);
          let is_late = prop.is_static && self.late.is_some();
          let is_named = prop.value.as_deref().is_some_and(gets_name) && has_decorators;
          let name = if let Some(name) = literal_key(&prop.key) {
            Some(name.into())
          } else if is_late || is_named || decorators.is_some() || saved_key.is_some() {
            let id = self.key(&mut prop.key, saved_key, is_hoisted);
            if !is_late && !is_hoisted {
              // The field evaluates its own key.
              self.take_key(&mut prop.key);
            }
            Some(id.into())
          } else {
            self.plain_key(&mut prop.key, is_hoisted);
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
          let decorators = self.decorators(std::mem::take(&mut method.function.decorators), is_hoisted);
          let is_hidden = hides_methods[usize::from(method.is_static)];
          if decorators.is_none() && !is_hidden {
            self.plain_key(&mut method.key, is_hoisted);
            self.body.push(ClassMember::Method(method));
            continue;
          }
          let key = self.method_key(&mut method.key, None, is_hidden, is_hoisted);
          self.decorate_method(decorators, key, method.kind, method.is_static);
          self.body.push(ClassMember::Method(method));
        }
        ClassMember::PrivateMethod(method)
          if !method.function.decorators.is_empty() || method.is_static && self.late.is_some() =>
        {
          self.private_method(method, is_hoisted);
        }
        ClassMember::PrivateProp(mut prop) => {
          let decorators = self.decorators(std::mem::take(&mut prop.decorators), is_hoisted);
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
        ClassMember::StaticBlock(block) if self.late.is_some() => self.static_block(block),
        member => self.body.push(member),
      }
    }
  }

  /// Evaluates the decorators of a member before its key.
  fn decorators(&mut self, decorators: Vec<Decorator>, is_hoisted: bool) -> Option<Ident> {
    if decorators.is_empty() {
      return None;
    }
    let id = private_ident("_decorators");
    let value = decorator_list(decorators);
    self.evaluate(id.clone(), value, true, is_hoisted);
    Some(id)
  }

  fn evaluate(&mut self, id: Ident, value: Expr, is_local: bool, is_hoisted: bool) {
    if is_hoisted {
      self.hoisted.push((id, value));
    } else {
      self.pending.push(Pending { id, is_local, value });
    }
  }

  /// Moves the evaluation of a computed key to a variable, which replaces the key.
  fn key(&mut self, key: &mut PropName, saved: Option<Ident>, is_hoisted: bool) -> Ident {
    let id = saved.unwrap_or_else(|| private_ident("_key"));
    if let PropName::Computed(key) = key {
      let value = to_property_key(*key.expr.take());
      *key.expr = id.clone().into();
      self.evaluate(id.clone(), value, false, is_hoisted);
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
  fn plain_key(&mut self, key: &mut PropName, is_hoisted: bool) {
    if literal_key(key).is_some() {
      return;
    }
    if is_hoisted {
      self.key(key, None, true);
    } else if let PropName::Computed(key) = key {
      *key.expr = self.flush(*key.expr.take());
    }
  }

  /// The key of a method that needs its name. A hidden method has another key until its decorators ran.
  fn method_key(&mut self, key: &mut PropName, saved: Option<Ident>, is_hidden: bool, is_hoisted: bool) -> MemberKey {
    let name = match literal_key(key) {
      Some(name) => name.into(),
      None => {
        let id = self.key(key, saved, is_hoisted);
        if !is_hidden && !is_hoisted {
          self.take_key(key);
        }
        id.into()
      }
    };
    let hidden = is_hidden.then(|| {
      let (id, hidden) = self.hidden_key(key.span());
      *key = hidden;
      id
    });
    MemberKey { hidden, name }
  }

  /// `[_method = _hiddenKey()]`
  fn hidden_key(&mut self, span: Span) -> (Ident, PropName) {
    let id = self.variable("_method", None);
    let value = self.helper(Helper::HiddenKey, []);
    let value = self.flush(assign(id.clone(), value));
    (id, computed(span, value))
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
      key: MemberKey { hidden, name },
      kind,
    } = application;
    let descriptor = hidden.map(|hidden| {
      let args = [Self::target(is_static), hidden.into(), name.clone()];
      self.helper(Helper::TakeMethod, args)
    });
    let mut args = vec![
      Self::target(is_static),
      name,
      Str::from(kind).into(),
      decorators.into(),
      self.metadata.clone().into(),
      extra.into(),
    ];
    let mut optional = vec![initializers.map(Expr::from), access, descriptor];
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
    let name = &application.key.name;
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
  fn define_method(&mut self, MemberKey { hidden, name }: MemberKey, is_static: bool) -> Expr {
    let args = [
      Some(Self::target(is_static)),
      hidden.map(Expr::from),
      Some(name.clone()),
    ];
    let descriptor = self.helper(Helper::TakeMethod, args.into_iter().flatten());
    self.helper(Helper::DefineMethod, [Self::target(is_static), name, descriptor])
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
    if is_static && self.late.is_some() {
      let method = private_method(key, kind, false, params, vec![stmt]);
      self.private_methods.push(method);
    } else {
      let method = private_method(key, kind, is_static, params, vec![stmt]);
      self.body.push(method);
    }
  }

  /// A private method cannot change, so its name becomes a getter of the final function. The original one stays a method
  /// with its class, for `super`.
  fn private_method(&mut self, mut method: PrivateMethod, is_hoisted: bool) {
    let PrivateMethod { is_static, kind, .. } = method;
    let decorators = self.decorators(std::mem::take(&mut method.function.decorators), is_hoisted);
    let name = private_text(&method.key);
    let (hidden, key) = self.hidden_key(DUMMY_SP);
    let prefix = match kind {
      MethodKind::Getter => "_get",
      MethodKind::Method => "",
      MethodKind::Setter => "_set",
    };
    let result = self.variable(&variable_name(prefix, &name), None);
    let call_result = |args: Vec<Expr>| call(Expr::from(result.clone()).make_member("call".into()), args);
    let (params, stmt) = match kind {
      MethodKind::Getter => (vec![], call_result(vec![this()]).into_return_stmt().into()),
      MethodKind::Method => (vec![], Expr::from(result.clone()).into_return_stmt().into()),
      MethodKind::Setter => {
        let value = private_ident("_value");
        let stmt = call_result(vec![this(), value.clone().into()]).into_stmt();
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
      let args = [Self::target(is_static), hidden.into(), name];
      let descriptor = self.helper(Helper::TakeMethod, args);
      let value = assign(result, descriptor.make_member(part.into()).into());
      // The decorators of other members can already use it.
      self.applications[group].insert(0, value.into_stmt());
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
  fn accessor(&mut self, mut accessor: AutoAccessor, saved_key: Option<Ident>, is_hidden: bool, is_hoisted: bool) {
    let is_static = accessor.is_static;
    let decorators = self.decorators(std::mem::take(&mut accessor.decorators), is_hoisted);
    let storage = |lowering: &mut Self, name: &Expr| {
      let name = variable_name("", name);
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
        let (hidden, hidden_key) = self.hidden_key(DUMMY_SP);
        let result = self.variable(&variable_name("", &name), None);
        let access = private_access(&key, true, true);
        let forward = |part: &str, args: Vec<Expr>| {
          call(
            Expr::from(result.clone())
              .make_member(part.into())
              .make_member("call".into()),
            args,
          )
        };
        let methods = [
          ClassMember::Method(method(
            hidden_key,
            MethodKind::Getter,
            is_static,
            vec![],
            vec![getter(&storage)],
          )),
          ClassMember::Method(method(
            computed(DUMMY_SP, hidden.clone().into()),
            MethodKind::Setter,
            is_static,
            vec![value.clone()],
            vec![setter(&storage)],
          )),
        ];
        let get = forward("get", vec![this()]).into_return_stmt().into();
        let set = forward("set", vec![this(), value.clone().into()]).into_stmt();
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
        let (name, hidden, setter_key) =
          if decorators.is_none() && !is_hidden && !has_name && saved_key.is_none() && literal_key(&key).is_none() {
            // Nothing needs the key after the setter.
            let setter_key = if is_hoisted {
              self.plain_key(&mut key, true);
              key.clone()
            } else {
              let id = self.classes.next_key();
              if let PropName::Computed(key) = &mut key {
                *key.expr = self.flush(assign(id.clone(), to_property_key(*key.expr.take())));
              }
              computed(key.span(), id.into())
            };
            (Str::from("").into(), None, setter_key)
          } else {
            let MemberKey { hidden, name } = self.method_key(&mut key, saved_key, is_hidden, is_hoisted);
            let setter_key = match (&hidden, &name) {
              (Some(hidden), _) => computed(key.span(), hidden.clone().into()),
              (None, Expr::Ident(id)) => computed(key.span(), id.clone().into()),
              _ => key.clone(),
            };
            (name, hidden, setter_key)
          };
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
        let key = MemberKey {
          hidden,
          name: name.clone(),
        };
        let lists = match decorators {
          Some(decorators) => {
            let application = Application {
              access: None,
              decorators,
              is_static,
              key,
              kind: "accessor",
            };
            Some(self.decorate_field(application, None))
          }
          None => {
            if key.hidden.is_some() {
              let define = self.define_method(key, is_static);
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
    if is_late {
      value.visit_with(&mut StaticCode);
    }
    let pending = if is_static {
      vec![]
    } else {
      std::mem::take(&mut self.instance.pending)
    };
    // The storage of an accessor has another name than the accessor.
    let is_moved = is_late
      || lists.is_some()
      || !pending.is_empty()
      || matches!((&key, &name), (FieldKey::Private(key), Some(Expr::Lit(Lit::Str(name))))
        if name.value.as_str().and_then(|name| name.strip_prefix('#')) != Some(&*key.name))
      || matches!((&key, &name), (FieldKey::Private(_), Some(Expr::Ident(_))));
    let mut value = value.map(|value| match name.clone().filter(|_| is_moved && gets_name(&value)) {
      Some(name) => Box::new(with_name(*value, name)),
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
    let after = extra.map(|extra| self.run(this(), extra, None));
    if is_late {
      let value = value.map_or_else(|| *Expr::undefined(DUMMY_SP), |value| *value);
      let stmt = match key {
        FieldKey::Private(key) => {
          if let Some(parts) = &mut self.late {
            if let Some(part) = parts.last_mut() {
              part.field = Some((key, value));
            }
            parts.push(StaticPart::default());
          }
          None
        }
        FieldKey::Public(_) => {
          let name = name.unwrap_or_else(|| Str::from("").into());
          Some(self.helper(Helper::DefineField, [this(), name, value]))
        }
      };
      if let Some(part) = self.late.as_mut().and_then(|parts| parts.last_mut()) {
        part
          .stmts
          .extend(stmt.into_iter().chain(after).map(ExprFactory::into_stmt));
      }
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
    match after {
      Some(after) if is_static => {
        let block = StaticBlock {
          span: DUMMY_SP,
          body: BlockStmt {
            stmts: vec![after.into_stmt()],
            ..Default::default()
          },
        };
        self.body.push(block.into());
      }
      Some(after) => self.instance.pending.push(after),
      None => {}
    }
  }
}
