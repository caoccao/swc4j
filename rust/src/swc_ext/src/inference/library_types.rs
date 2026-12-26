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

//! The types that TypeScript's ECMAScript library declares for ES2022. See `library_table`.

use std::rc::Rc;

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::declarations::{Base, Field, Kind, Property, Shape};
use super::library::returns_list;
use super::library_declarations::{
  Declaration, declaration, global_values, is_declared, is_global_name, is_namespace, later_overloads, recent_members,
  type_of_value, value_of_type,
};
use super::metadata::RuntimeType;
use super::relations::{all, any};
use super::signatures::SignatureKind;
use super::types::{Literal, Origin, Type, UniqueSymbol};
use crate::symbols::Symbols;

/// An object of the library with the arguments of its type, e.g. `Promise<number>`. The same name and the same arguments
/// always have the same scope, so that nothing has to compare nested types again.
#[derive(Debug)]
pub(crate) struct LibraryType {
  pub args: Vec<Option<Type>>,
  /// Whether nothing in its arguments is unknown. Two arguments that are not known can be different.
  is_known: bool,
  pub name: Atom,
  /// The scope of the object with its members.
  pub scope: usize,
}

impl Eq for LibraryType {}

impl std::hash::Hash for LibraryType {
  fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
    self.scope.hash(state);
  }
}

impl PartialEq for LibraryType {
  fn eq(&self, other: &Self) -> bool {
    self.scope == other.scope
  }
}

impl LibraryType {
  /// Whether both are the same type for sure.
  pub fn is_same(&self, other: &Self) -> bool {
    self.is_known && self == other
  }
}

/// Whether the library declares a type with `type`, and not as an interface.
pub(crate) fn is_library_alias(name: &str) -> bool {
  matches!(
    name,
    "ArrayBufferLike"
      | "Awaited"
      | "BuiltinIteratorReturn"
      | "Capitalize"
      | "ClassDecorator"
      | "ClassMemberDecoratorContext"
      | "ConstructorParameters"
      | "DecoratorContext"
      | "DecoratorMetadata"
      | "DecoratorMetadataObject"
      | "Exclude"
      | "Extract"
      | "FlatArray"
      | "InstanceType"
      | "IteratorResult"
      | "Lowercase"
      | "MethodDecorator"
      | "NoInfer"
      | "NonNullable"
      | "Omit"
      | "OmitThisParameter"
      | "ParameterDecorator"
      | "Parameters"
      | "Partial"
      | "Pick"
      | "PromiseConstructorLike"
      | "PromiseSettledResult"
      | "PropertyDecorator"
      | "PropertyKey"
      | "Readonly"
      | "Record"
      | "Required"
      | "ReturnType"
      | "ThisParameterType"
      | "Uncapitalize"
      | "Uppercase"
      | "WeakKey"
  )
}

/// A global interface declaration merges with the library value of the same name.
pub(crate) fn library_has_value(name: &str) -> bool {
  type_of_value(name).is_some() || is_global_name(name)
}

/// Names that the ES2022 library declares only in the type space.
pub(crate) fn library_type_only(namespace: &str, name: &str) -> bool {
  match namespace {
    "globalThis" => (is_declared(name) || is_library_alias(name)) && type_of_value(name).is_none(),
    "Intl" => is_declared(&format!("Intl.{name}")) && !is_declared(&format!("Intl.{name}Constructor")),
    _ => false,
  }
}

/// Whether the declaration of a type has a signature of a kind.
fn has_signature(name: &str, kind: SignatureKind) -> bool {
  match declaration(name) {
    Some(Declaration::Alias(alias)) => match &*alias.type_ann {
      TsType::TsFnOrConstructorType(ty) => ty.is_ts_fn_type() == (kind == SignatureKind::Call),
      _ => false,
    },
    Some(Declaration::Interface(interface)) => {
      let has_own = interface.body.body.iter().any(|member| match kind {
        SignatureKind::Call => member.is_ts_call_signature_decl(),
        SignatureKind::Construct => member.is_ts_construct_signature_decl(),
      });
      let mut bases = interface.extends.iter().filter_map(|base| base.expr.as_ident());
      has_own || bases.any(|base| has_signature(&base.sym, kind))
    }
    None => false,
  }
}

/// The constructor of a type of the library that has a name of its own only as a type.
pub(crate) fn library_type(name: &str) -> Option<RuntimeType> {
  match name {
    "Array" | "ReadonlyArray" => Some(RuntimeType::Array),
    // The result of these conditional types is `any` or a type parameter, which can be anything.
    "BuiltinIteratorReturn" | "InstanceType" | "ReturnType" => Some(RuntimeType::Void),
    name => has_signature(name, SignatureKind::Call).then_some(RuntimeType::Function),
  }
}

/// Whether the name of a type of the library is also the name of its constructor, which the running program has. The result is
/// none for other names, and for the ones that depend on the version of JavaScript or on the settings of a server.
pub(crate) fn library_value(name: &str) -> Option<bool> {
  if !is_declared(name) || matches!(name, "Iterator" | "SharedArrayBuffer") {
    return None;
  }
  let constructor = type_of_value(name);
  Some(constructor.is_some_and(|constructor| has_signature(&constructor, SignatureKind::Construct)))
}

/// A global name that no declaration shadows.
pub(super) fn global(name: &str) -> Option<Type> {
  match name {
    "Infinity" | "NaN" => Some(Type::Number),
    "undefined" => Some(Type::Literal(Literal::Undefined, Origin::Fresh)),
    // The type of this function belongs to the library for browsers.
    "structuredClone" => Some(Type::Global(name.into())),
    name => library_has_value(name).then(|| Type::Global(name.into())),
  }
}

impl<'a> Symbols<'a> {
  /// A script can add to a standard interface. An interface with the same name in a module stays local.
  pub(super) fn augments_library(&self, id: &Ident) -> bool {
    is_declared(&id.sym)
      && self
        .inference
        .augmentations
        .get(&id.sym)
        .is_some_and(|items| self.is_unresolved(id) || items.iter().any(|(_, item)| item.id.ctxt == id.ctxt))
  }

  /// A namespace can add members without declaring a replacement for the type itself.
  pub(super) fn extends_library_namespace(&self, block: usize, id: &Ident) -> bool {
    let key = self.lookup(block, &id.sym, false);
    (is_declared(&key.1) || is_library_alias(&key.1))
      && !self.inference.exported_types.contains_key(&key)
      && self.object(&key).is_some_and(|scope| {
        (self.is_unresolved(id) || self.declared_object(id) == Some(scope))
          && !self.inference.instances.contains_key(&scope)
          && !self.inference.is_enum(scope)
      })
  }

  /// A qualified reference uses the whole library interface, including its additions.
  pub(super) fn augments_global_interface(&self, key: &crate::symbols::Key) -> bool {
    is_declared(&key.1)
      && (self.inference.augmentations.contains_key(&key.1) || self.object(key).is_some())
      && !self
        .object(key)
        .is_some_and(|scope| self.inference.instances.contains_key(&scope) || self.inference.is_enum(scope))
  }

  /// The scope around the declarations of the library.
  fn library_block(&mut self) -> usize {
    match self.inference.library_block {
      Some(block) => block,
      None => {
        let block = self.new_scope();
        *self.inference.library_block.insert(block)
      }
    }
  }

  /// Whether a declaration of the library is around a scope.
  pub(super) fn is_library_block(&self, block: usize) -> bool {
    let mut scope = Some(block);
    while let Some(block) = scope {
      if self.inference.library_block == Some(block) {
        return true;
      }
      scope = self.parent_block(block);
    }
    false
  }

  /// Whether a name belongs to a declaration of the library.
  pub(super) fn is_library_name(id: &Ident) -> bool {
    id.ctxt == Default::default()
  }

  /// The type with a name of the library, unless something else describes it.
  pub(super) fn library_type(&mut self, name: &Atom, args: &[Option<Type>]) -> Option<Type> {
    if let Some(value) = value_of_type(name) {
      return Some(Type::Global(value.into()));
    }
    if !is_declared(name) {
      return None;
    }
    match declaration(name)? {
      Declaration::Alias(alias) => {
        let mut scope = self.library_block();
        if let Some(params) = &alias.type_params {
          scope = self.apply(scope, params, args);
        }
        self.type_of(scope, &alias.type_ann)
      }
      Declaration::Interface(_) => Some(Type::Library(self.library_interface(name, args)?)),
    }
  }

  /// An interface with these arguments, or with the defaults of its type parameters.
  pub(super) fn library_interface(&mut self, name: &str, args: &[Option<Type>]) -> Option<Rc<LibraryType>> {
    let Declaration::Interface(interface) = declaration(name)? else {
      return None;
    };
    let block = self.library_block();
    let args = match &interface.type_params {
      Some(params) => {
        let scope = self.apply(block, params, args);
        let names = params.params.iter().map(|param| param.name.to_id());
        let args = names.map(|name| self.inference.type_arguments.get(&scope)?.get(&name)?.clone());
        args.collect()
      }
      None => vec![],
    };
    let key = (Atom::from(name), args);
    if let Some(known) = self.inference.library_types.get(&key) {
      return Some(known.clone());
    }
    let library = Rc::new(LibraryType {
      is_known: key.1.iter().all(|arg| arg.as_ref().is_some_and(|arg| arg.is_same(arg))),
      args: key.1.clone(),
      name: key.0.clone(),
      scope: self.new_scope(),
    });
    self.inference.library_names.insert(library.scope, library.name.clone());
    self.inference.library_types.insert(key, library.clone());
    Some(library)
  }

  /// The object with the members of a type.
  pub(super) fn library_object(&mut self, library: &Rc<LibraryType>) -> Option<usize> {
    if self.inference.shapes.contains_key(&library.scope) {
      return Some(library.scope);
    }
    let this = match &*library.name {
      "Array" => self.shape(Shape::array(library.args[0].clone())),
      _ => Type::Library(library.clone()),
    };
    self.declare_object(library, library.scope, Some(this))
  }

  /// The object with the members of an array whose methods return another list instead of `this`: a tuple, or an intersection
  /// with the array.
  fn list_object(&mut self, library: &Rc<LibraryType>, this: &Type) -> Option<usize> {
    let key = (library.scope, this.clone());
    if let Some(scope) = self.inference.list_objects.get(&key) {
      return Some(*scope);
    }
    let scope = self.new_scope();
    let scope = self.declare_object(library, scope, Some(this.clone()))?;
    self.inference.list_objects.insert(key, scope);
    Some(scope)
  }

  /// The object with the members of a type that another one extends. Its methods return the other one instead of `this`.
  pub(super) fn library_base(&mut self, ty: &Type) -> Option<usize> {
    let library = match ty {
      Type::Global(name) => match self.declared_global(name)? {
        Type::Library(library) => library,
        _ => return None,
      },
      Type::Library(library) => library.clone(),
      ty => self.collection_type(ty)?,
    };
    let scope = self.new_scope();
    self.declare_object(&library, scope, None)
  }

  fn declare_object(&mut self, library: &Rc<LibraryType>, scope: usize, this: Option<Type>) -> Option<usize> {
    let Declaration::Interface(interface) = declaration(&library.name)? else {
      return None;
    };
    let block = self.library_block();
    let block = match &interface.type_params {
      Some(params) => self.apply(block, params, &library.args),
      None => self.type_scope(block),
    };
    self.bind_type(block, ("this".into(), Default::default()), this);
    let bases = interface.extends.iter().map(|base| (block, Base::Interface(base)));
    let mut shape = Shape {
      bases: bases.collect(),
      is_interface: !is_namespace(&library.name),
      ..Shape::object()
    };
    self
      .inference
      .add_members(&mut shape, block, Some(&interface.id), &interface.body.body);
    for index in later_overloads(&library.name) {
      if let Some(TsTypeElement::TsMethodSignature(method)) = interface.body.body.get(*index) {
        self.inference.add_later_overload(method);
      }
    }
    if is_namespace(&library.name)
      && library.name != "globalThis"
      && let Some(global) = self.inference.global_scope
      && let Some(namespace) = self.object(&(global, library.name.clone()))
      && let Some(extra) = self.inference.shapes.get(&namespace)
    {
      shape.names.extend(extra.names.clone());
    }
    if library.name == "globalThis" {
      for name in global_values() {
        shape.names.insert(name.into(), Field::Known(global(name)));
      }
      if let Some(global) = self
        .inference
        .global_scope
        .and_then(|scope| self.inference.shapes.get(&scope))
      {
        shape.names.extend(global.names.clone());
      }
    }
    if let Some(augmentations) = self.inference.augmentations.get(&library.name).cloned() {
      for (parent, interface) in augmentations {
        let block = match &interface.type_params {
          Some(params) => self.apply(parent, params, &library.args),
          None => parent,
        };
        shape
          .bases
          .extend(interface.extends.iter().map(|base| (block, Base::Interface(base))));
        self
          .inference
          .add_members(&mut shape, block, Some(&interface.id), &interface.body.body);
      }
    }
    self.inference.shapes.insert(scope, shape);
    self.inference.library_objects.insert(scope, library.clone());
    Some(scope)
  }

  /// The declared type of a global value or of one of its members, e.g. of `Date` or of `Date.now`.
  pub(super) fn declared_global(&mut self, name: &str) -> Option<Type> {
    // A callable constructor can itself have methods, as in Intl.Collator.supportedLocalesOf.
    let mut path = name.split('.');
    let root = path.next()?;
    let (object, members) = if is_global_name(root) {
      ("globalThis", name.split('.'))
    } else {
      (root, path)
    };
    let mut ty = Type::Library(self.library_interface(&type_of_value(object)?, &[])?);
    for member in members {
      ty = self.member(&ty, &member.into())?;
    }
    Some(ty)
  }

  /// Lists use a compact shape. Consult the merged interface when a program extends it.
  pub(super) fn augmented_list(&mut self, scope: usize) -> Option<usize> {
    let shape = self.inference.shapes.get(&scope)?;
    if !shape.is_list() {
      return None;
    }
    let name = if shape.is_readonly { "ReadonlyArray" } else { "Array" };
    self.inference.augmentations.get(&Atom::from(name))?;
    let element = self.element(&Type::Object(scope));
    let library = self.library_interface(name, &[element])?;
    self.library_object(&library)
  }

  /// The type of the library that describes a map or a set.
  pub(super) fn collection_type(&mut self, ty: &Type) -> Option<Rc<LibraryType>> {
    let Type::Object(scope) = ty.plain() else { return None };
    let shape = self.inference.shapes.get(scope)?;
    let (kind, is_readonly) = (shape.kind, shape.is_readonly);
    let element = match kind {
      Kind::Map | Kind::Set => shape.element.clone()?,
      _ => return None,
    };
    let args = match (kind, element) {
      (Kind::Map, Some(entry)) => ["0", "1"].map(|index| self.member(&entry, &index.into())).to_vec(),
      (Kind::Map, None) => vec![None; 2],
      (_, element) => vec![element],
    };
    let name = match (kind, is_readonly) {
      (Kind::Map, false) => "Map",
      (Kind::Map, true) => "ReadonlyMap",
      (_, false) => "Set",
      (_, true) => "ReadonlySet",
    };
    self.library_interface(name, &args)
  }

  /// The object with the members of a value, if the program declares it or if the library does.
  pub(super) fn object_of(&mut self, ty: &Type) -> Option<usize> {
    let name = match ty.plain() {
      Type::BigInt => "BigInt",
      Type::Function(function) => {
        let shape = Shape {
          calls: vec![*function],
          ..Shape::object()
        };
        return match self.shape(shape) {
          Type::Object(scope) => Some(scope),
          _ => None,
        };
      }
      Type::Global(name) => {
        let ty = self.declared_global(name)?;
        return self.object_of(&ty);
      }
      Type::Library(library) => return self.library_object(library),
      Type::Method(..) => {
        let ty = self.method_type(ty)?;
        return self.object_of(&ty);
      }
      Type::NonPrimitive => return Some(self.empty_object()),
      Type::This(scope) => return Some(*scope),
      Type::Object(scope) => {
        return match self.collection_type(ty) {
          Some(library) => self.library_object(&library),
          None => Some(*scope),
        };
      }
      Type::Literal(value, _) => match value {
        Literal::BigInt(_) => "BigInt",
        Literal::Boolean(_) => "Boolean",
        Literal::Computed(_) | Literal::Number(_) => "Number",
        Literal::Null | Literal::Undefined | Literal::Void => return None,
        Literal::String(_) | Literal::Surrogate(_) => "String",
      },
      Type::Number => "Number",
      Type::String | Type::Template(_) => "String",
      Type::Symbol | Type::Unique(_) => "Symbol",
      ty if ty.is_same(&Type::boolean()) => "Boolean",
      _ => return None,
    };
    let library = self.library_interface(name, &[])?;
    self.library_object(&library)
  }

  /// The type of a method that an array or a tuple has.
  pub(super) fn method_type(&mut self, ty: &Type) -> Option<Type> {
    let Type::Method(list, name) = ty else { return None };
    self.method_of_list(*list, name, &Type::Object(*list))
  }

  /// The type of a method that an array or a tuple has. `this` is the type of the whole value.
  pub(super) fn method_of_list(&mut self, list: usize, name: &Atom, this: &Type) -> Option<Type> {
    let is_array = this.is_same(&Type::Object(list))
      && self
        .inference
        .shapes
        .get(&list)
        .is_some_and(|shape| shape.kind == Kind::Array);
    let list = Type::Object(list);
    let library = match self.collection_type(&list) {
      Some(library) => library,
      None => {
        let is_readonly = !self.is_mutable_list(&list);
        let element = self.element(&list);
        self.library_interface(if is_readonly { "ReadonlyArray" } else { "Array" }, &[element])?
      }
    };
    let scope = if is_array || !returns_list(name) {
      self.library_object(&library)?
    } else {
      self.list_object(&library, this)?
    };
    match self.find_property(scope, name) {
      Property::Known(ty) => Some(ty),
      _ => None,
    }
  }

  /// The members that only later versions of the library declare in an object, so that they might exist.
  pub(super) fn recent_members(&self, scope: usize) -> &'static [&'static str] {
    match self.inference.library_objects.get(&scope) {
      Some(library) => recent_members(&library.name),
      None => &[],
    }
  }

  /// Whether one of these objects might have a member.
  pub(super) fn is_recent_member(&self, scopes: impl IntoIterator<Item = usize>, name: &Atom) -> bool {
    let name = match UniqueSymbol::from_name(name) {
      Some(UniqueSymbol::WellKnown(name)) => format!("@{name}"),
      _ => name.to_string(),
    };
    scopes
      .into_iter()
      .any(|scope| self.recent_members(scope).contains(&name.as_str()))
  }

  /// Compares the arguments of two types with the same name, in the direction that TypeScript finds in the declaration.
  pub(super) fn has_arguments(&mut self, source: &Rc<LibraryType>, target: &Rc<LibraryType>) -> Option<bool> {
    let Declaration::Interface(interface) = declaration(&source.name)? else {
      return None;
    };
    let comparison = self.object_comparison(source.scope, target.scope);
    self.compared(comparison, |symbols| {
      #[cfg(test)]
      {
        symbols.inference.compared_types += 1;
      }
      let params = interface.type_params.iter().flat_map(|params| &params.params);
      let args = source.args.iter().zip(&target.args);
      let results = params.zip(args).map(|(param, (source, target))| {
        let (source, target) = (source.as_ref()?, target.as_ref()?);
        let forward = symbols.is_assignable(source, target);
        match (param.is_in, param.is_out) {
          (false, _) => forward,
          (true, false) => any([forward, symbols.is_assignable(target, source)]),
          (true, true) => all([forward, symbols.is_assignable(target, source)]),
        }
      });
      all(results.collect::<Vec<_>>())
    })
  }
}

/// Nested types with the same parts are only compared once.
#[test]
fn test_shared_arguments() {
  let compared = |levels: usize, leaves: [&str; 2]| {
    let mut code = format!("type S0 = {}; type T0 = {}; ", leaves[0], leaves[1]);
    for level in 1..=levels {
      for name in ["S", "T"] {
        let last = format!("{name}{}", level - 1);
        code += &format!("type {name}{level} = Iterator<{last}, {last}, {last}>; ");
      }
    }
    code += &format!(
      "const k: S{levels} extends T{levels} ? 'x' : 'x' = 'x'; class F {{ static [k]() {{}} }} namespace F {{ export interface x {{}} }} import V = F.x; export = V;"
    );
    crate::symbols::read_members(&code, |symbols| symbols.inference.compared_types)
  };
  for leaves in [["{ a: 1 }", "{ a: 1 }"], ["{ a: 1 }", "{ a: 2 }"], ["1", "number"]] {
    let growth = compared(8, leaves) - compared(4, leaves);
    assert_eq!(growth, compared(12, leaves) - compared(8, leaves), "{leaves:?}");
  }
}
