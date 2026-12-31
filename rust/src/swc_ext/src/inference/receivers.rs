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

//! What `this` and `super` stand for, the members of a class with names such as `#a`, and the fields without a type that a
//! constructor assigns.

use std::rc::Rc;

use swc_atoms::Atom;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith};

use super::contexts::Destination;
use super::declarations::{CacheKey, Field, FunctionBody, Shape, Signature, Unread};
use super::flow::{Node, address};
use super::references::{private_name, super_id, this_id};
use super::signatures::has_this_type;
use super::types::Type;
use crate::symbols::Symbols;

/// An object literal with methods.
pub(crate) struct LiteralReceiver<'a> {
  pub block: usize,
  /// Where the object goes. The type of this place is also the one of `this`.
  pub destination: Option<Rc<Destination<'a>>>,
  pub object: &'a ObjectLit,
}

/// What `this` stands for in a function, in a field or in a static block.
#[derive(Clone)]
pub(crate) enum Receiver<'a> {
  /// The type of the parameter `this`.
  Annotation(usize, &'a TsType),
  /// An object of the class with this address, or the class itself.
  Class {
    class: usize,
    is_static: bool,
  },
  Object(Rc<LiteralReceiver<'a>>),
}

/// Finds the type `this` in the types of a class or an interface, but not in the classes in it.
#[derive(Default)]
struct ThisTypes(Vec<usize>);

impl Visit for ThisTypes {
  fn visit_class(&mut self, _: &Class) {}

  fn visit_ts_interface_decl(&mut self, _: &TsInterfaceDecl) {}

  fn visit_ts_type(&mut self, ty: &TsType) {
    if ty.is_ts_this_type() {
      self.0.push(address(ty));
    } else {
      ty.visit_children_with(self);
    }
  }
}

/// Whether a type has the type `this` in it.
pub(super) fn annotation_mentions_receiver(ty: &TsType) -> bool {
  let mut types = ThisTypes::default();
  types.visit_ts_type(ty);
  !types.0.is_empty()
}

/// The addresses of the types `this` in a class.
pub(crate) fn this_types_of_class(class: &Class) -> Vec<usize> {
  let mut types = ThisTypes::default();
  class.visit_children_with(&mut types);
  types.0
}

/// The same for an interface.
pub(crate) fn this_types_of_interface(interface: &TsInterfaceDecl) -> Vec<usize> {
  let mut types = ThisTypes::default();
  interface.visit_children_with(&mut types);
  types.0
}

impl<'a> Symbols<'a> {
  /// Remember which objects the type `this` stands for in the declaration of a class or an interface.
  pub(crate) fn add_this_types(&mut self, types: Vec<usize>, instance: usize) {
    self.inference.has_receivers |= !types.is_empty();
    self
      .inference
      .this_types
      .extend(types.into_iter().map(|ty| (ty, instance)));
  }

  /// The type `this` in an annotation.
  pub(super) fn this_annotation(&mut self, ty: &'a TsType) -> Option<Type> {
    let scope = *self.inference.this_types.get(&address(ty))?;
    Some(Type::This(scope))
  }

  /// The type of a member of an object, in which `this` stands for the object.
  pub(super) fn received(&mut self, ty: Type, object: &Type) -> Option<Type> {
    if ty == *object {
      return Some(ty);
    }
    match &ty {
      Type::Function(function) => return Some(Type::Function(self.function_of_object(*function, object))),
      Type::Object(scope) if let Some(ty) = self.overloads_of_object(*scope, object) => return Some(ty),
      Type::Union(types) if types.iter().any(|ty| self.is_method_with_receiver(ty)) => {
        // An optional method also remembers its object.
        let types: Vec<_> = types.iter().map(|ty| self.received(ty.clone(), object)).collect();
        return Type::union(types);
      }
      _ => {}
    }
    if !self.inference.has_receivers {
      return Some(ty);
    }
    match self.mentions_receiver_type(&ty) {
      Some(true) => self.with_receiver(&ty, object),
      _ => Some(ty),
    }
  }

  /// Whether the type of a function has `this`, and no object for it yet.
  fn is_method_with_receiver(&self, ty: &Type) -> bool {
    let is_open = |function: &usize| {
      let signature = &self.inference.functions[*function];
      signature.object.is_none() && has_this_type(signature)
    };
    match ty {
      Type::Function(function) => is_open(function),
      Type::Object(scope) => {
        let shape = self.inference.shapes.get(scope);
        shape.is_some_and(|shape| shape.calls.len() > 1 && shape.names.is_empty() && shape.calls.iter().any(is_open))
      }
      _ => false,
    }
  }

  /// A method that remembers its object, if its type can have `this`.
  pub(super) fn function_of_object(&mut self, function: usize, object: &Type) -> usize {
    let signature = &self.inference.functions[function];
    if signature.object.is_some() || !has_this_type(signature) {
      return function;
    }
    let key = (function, object.clone());
    if let Some(known) = self.inference.object_functions.get(&key) {
      return *known;
    }
    let signature = Signature {
      object: Some(object.clone()),
      result: None,
      ..signature.clone()
    };
    let bound = self.inference.add_signature(signature);
    self.inference.object_functions.insert(key, bound);
    bound
  }

  fn overloads_of_object(&mut self, scope: usize, object: &Type) -> Option<Type> {
    let shape = self.inference.shapes.get(&scope)?;
    if shape.calls.len() < 2 || !shape.names.is_empty() || shape.is_interface || shape.is_instance {
      return None;
    }
    let calls = shape.calls.clone();
    if !calls
      .iter()
      .any(|function| has_this_type(&self.inference.functions[*function]))
    {
      return None;
    }
    let key = (scope, object.clone());
    if let Some(known) = self.inference.object_overloads.get(&key) {
      return Some(known.clone());
    }
    let calls = calls
      .into_iter()
      .map(|function| self.function_of_object(function, object));
    let calls = calls.collect();
    let shape = self.inference.shapes.get(&scope)?.clone();
    let ty = self.shape(Shape { calls, ..shape });
    self.inference.object_overloads.insert(key, ty.clone());
    Some(ty)
  }

  /// A type in the signature of a method, in which `this` stands for the object that the method remembers.
  pub(super) fn type_for_object(&mut self, ty: Type, function: usize) -> Option<Type> {
    let Some(object) = self.inference.functions[function].object.clone() else {
      return Some(ty);
    };
    if !self.inference.has_receivers || !self.mentions_receiver_type(&ty)? {
      return Some(ty);
    }
    self.with_receiver(&ty, &object)
  }

  /// The type of `this` at a position.
  pub(super) fn this_type(&mut self, block: usize, this: &'a ThisExpr) -> Option<Type> {
    let ty = match self.inference.initializer_receivers.get(&block) {
      Some(ty) => Some(ty.clone()),
      None => {
        let receiver = self.flow.receivers.get(&address(this))?.clone();
        self.receiver_type(&receiver)
      }
    };
    let reference = (this_id(), vec![]);
    self.narrowed(&reference, Some(ty?), address(this), None)
  }

  pub(super) fn receiver_type(&mut self, receiver: &Receiver<'a>) -> Option<Type> {
    match receiver {
      Receiver::Annotation(block, annotation) => self.type_of(*block, annotation),
      Receiver::Class { class, is_static } => {
        let scope = *self.inference.class_scopes.get(class)?;
        if *is_static {
          return Some(Type::Object(scope));
        }
        // An object of a derived class can also be the receiver.
        self.inference.instances.get(&scope).copied().map(Type::This)
      }
      Receiver::Object(receiver) => {
        let key = address(receiver.object);
        if let Some(known) = self.inference.literal_receivers.get(&key) {
          return known.clone();
        }
        // An object whose own members need `this` has no type here.
        self.inference.literal_receivers.insert(key, None);
        let receiver = receiver.clone();
        let ty = self.declaration(|symbols| symbols.literal_receiver(&receiver));
        self.inference.literal_receivers.insert(key, ty.clone());
        self.inference.unsettle(CacheKey::Receiver(key), Unread::None);
        ty
      }
    }
  }

  /// `this` in a method of an object literal has the type of the place for the object, or else the one of the object itself.
  fn literal_receiver(&mut self, receiver: &LiteralReceiver<'a>) -> Option<Type> {
    let expected = receiver.destination.as_ref();
    if let Some(expected) = expected.and_then(|place| self.destination_type(receiver.block, place)) {
      let ty = expected?.without_nullish();
      let is_marker = |ty: &Type| matches!(ty, Type::Library(library) if library.name == "ThisType");
      let has_marker = ty.members().iter().any(|ty| match ty {
        Type::Object(scope) => self.parts(*scope).into_iter().any(|part| {
          let library = self.inference.library_objects.get(&part);
          library.is_some_and(|library| library.name == "ThisType")
        }),
        ty => is_marker(ty),
      });
      return (!has_marker && !ty.members().iter().any(|ty| matches!(ty, Type::Parameter(_)))).then_some(ty);
    }
    let ty = self.object_literal(receiver.block, receiver.object, &Default::default())?;
    let ty = ty.widen();
    Some(self.normalized(ty))
  }

  /// The object that `super` stands for.
  pub(super) fn base_of(&mut self, member: &'a SuperPropExpr) -> Option<Type> {
    let Receiver::Class { class, is_static } = self.flow.receivers.get(&address(member))?.clone() else {
      return None;
    };
    let scope = *self.inference.class_scopes.get(&class)?;
    let scope = if is_static {
      scope
    } else {
      *self.inference.instances.get(&scope)?
    };
    self.inference.shapes.get(&scope)?.bases.first()?;
    self.base(scope, 0).map(Type::Object)
  }

  /// The type of `super.name`, which is a member of the base class.
  pub(super) fn super_member(&mut self, block: usize, member: &'a SuperPropExpr) -> Option<Type> {
    let base = self.base_of(member)?;
    match &member.prop {
      SuperProp::Computed(key) => {
        let key = self.expression_type(block, &key.expr)?;
        self.accessed_type(&base, &key)
      }
      SuperProp::Ident(name) => {
        let ty = self.named_member(&base, &name.sym);
        self.narrowed(&(super_id(), vec![name.sym.clone()]), ty, address(member), None)
      }
    }
  }

  /// The type of a member such as `#a`. Only the code of its class can use it. Without this class, nothing tells which one
  /// it is if several classes of the same object have one.
  pub(super) fn private_member(&mut self, ty: &Type, name: &Atom, class: Option<usize>) -> Option<Type> {
    let scope = match ty.plain() {
      Type::Any => return Some(Type::Any),
      Type::Object(scope) | Type::This(scope) => *scope,
      Type::Union(types) => {
        let types: Vec<_> = types.iter().map(|ty| self.private_member(ty, name, class)).collect();
        return Type::union(types);
      }
      _ => return None,
    };
    let mut scopes = self.lineage(scope);
    scopes.retain(|scope| {
      let shape = self.inference.shapes.get(scope);
      shape.is_some_and(|shape| shape.privates.contains_key(name))
    });
    if scopes.len() > 1 {
      let class = class?;
      let instance = self.inference.instances.get(&class).copied();
      scopes.retain(|scope| {
        let declared = self.inference.shapes.get(scope).and_then(|shape| shape.class);
        declared.is_some() && (declared == Some(class) || declared == instance)
      });
    }
    let [scope] = scopes.as_slice() else { return None };
    self.private_property(*scope, name)
  }

  /// The class around the use of a private name, if it declares the name.
  pub(super) fn private_class(&self, name: &PrivateName) -> Option<usize> {
    let Receiver::Class { class, .. } = self.flow.receivers.get(&address(name))? else {
      return None;
    };
    self.inference.class_scopes.get(class).copied()
  }

  pub(super) fn private_property(&mut self, scope: usize, name: &Atom) -> Option<Type> {
    let field = self.inference.shapes.get_mut(&scope)?.privates.get_mut(name)?;
    let key = CacheKey::Private(scope, name.clone());
    if let Field::Known(ty) = field {
      let ty = ty.clone();
      self.recall(&key);
      return ty;
    }
    // A cycle has no type.
    let field = std::mem::replace(field, Field::Known(None));
    let ty = self.declaration(|symbols| symbols.field_of(scope, name, field.clone()));
    let privates = &mut self.inference.shapes.get_mut(&scope)?.privates;
    privates.insert(name.clone(), Field::Known(ty.clone()));
    self.inference.unsettle(key, Unread::Field(field));
    ty
  }

  /// The type of the objects of the class around an expression that declares a private name.
  pub(super) fn class_with(&mut self, name: &'a PrivateName) -> Option<Type> {
    let Receiver::Class { class, .. } = self.flow.receivers.get(&address(name))?.clone() else {
      return None;
    };
    let scope = *self.inference.class_scopes.get(&class)?;
    if self.inference.class_params.contains_key(&scope) {
      return None;
    }
    let instance = *self.inference.instances.get(&scope)?;
    let name = private_name(name);
    for (scope, ty) in [(instance, instance), (scope, scope)] {
      if self.inference.shapes.get(&scope)?.privates.contains_key(&name) {
        return Some(Type::Object(ty));
      }
    }
    None
  }

  /// Whether the type of a member of `this` follows from the assignments before this position. This only holds in the
  /// constructor or in a static block of its class, for a field without a type and a value.
  pub(super) fn is_assigned_field(&self, this: &'a ThisExpr, name: &Atom) -> bool {
    let Some(Receiver::Class { class, is_static }) = self.flow.receivers.get(&address(this)) else {
      return false;
    };
    let Some(scope) = self.inference.class_scopes.get(class) else {
      return false;
    };
    let scope = if *is_static {
      Some(scope)
    } else {
      self.inference.instances.get(scope)
    };
    let has_field = scope.is_some_and(|scope| self.inference.assigned_fields.contains_key(&(*scope, name.clone())));
    has_field && self.flow.constructing.contains(&address(this))
  }

  /// The type of a field without a type and a value, which is the one that the constructor or a static block leaves.
  pub(super) fn assigned_field(&mut self, scope: usize, name: &Atom, is_static: bool) -> Option<Type> {
    let (block, class) = *self.inference.classes.get(&scope)?;
    let mut ends: Vec<Node> = vec![];
    for member in &class.body {
      match member {
        ClassMember::Constructor(constructor) if !is_static && constructor.body.is_some() => {
          let body = FunctionBody::Constructor(constructor);
          self.read_function(block, body);
          ends.push(self.flow.functions.get(&body.address())?.exit);
        }
        ClassMember::StaticBlock(block) if is_static => ends.push(*self.flow.positions.get(&address(block))?),
        _ => {}
      }
    }
    for end in ends {
      let reference = (this_id(), vec![name.clone()]);
      let ty = self.type_after(&reference, Some(Type::Auto), end)?;
      if !ty.members().iter().all(Type::is_nullish) {
        return Some(if ty.is_any() { Type::Any } else { ty });
      }
    }
    // TypeScript reports an implicit `any`.
    Some(Type::Any)
  }

  /// The type of a function result that does not depend on the receiver of the call.
  pub(super) fn without_receiver(&mut self, ty: Option<Type>) -> Option<Type> {
    let ty = ty?;
    if !self.inference.has_receivers {
      return Some(ty);
    }
    match self.mentions_receiver_type(&ty)? {
      true => None,
      false => Some(ty),
    }
  }
}
