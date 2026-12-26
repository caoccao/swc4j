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

//! Reads type annotations as far as they can name a member.
//!
//! The arguments of a generic type belong to a scope around its declaration.
//! Each part of the type is read in this scope when it is needed, so a large
//! object type costs no more than the properties that a program uses.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use swc_atoms::Atom;
use swc_ecma_ast::*;
use swc_ecma_visit::{Visit, VisitWith};

use super::calls::{InferPlace, InferredNames};
use super::candidates::{Candidate, Candidates};
use super::declarations::{
  AliasOrigin, Base, CacheKey, Field, Instance, KeyKind, Kind, MappedKeys, Property, Relation, Shape, Signature,
  TypeName,
};
use super::flow::address;
use super::indexes::Indexes;
use super::lists::{Element, ElementKind, Part};
use super::signatures::SignatureKind;
use super::substitution::WaitingValue;
use super::templates::{StringCase, is_part_of};
use super::types::{Literal, MAX_TYPES, Origin, Type, UniqueSymbol, is_numeric, property_text};
use crate::symbols::{Key, Symbols};
use crate::type_only::entity_root;

/// The generic types of TypeScript that make a new object.
const UTILITIES: &[&str] = &["Omit", "Partial", "Pick", "Readonly", "Record", "Required"];

/// The names of all members of an object.
#[derive(Default)]
pub(super) struct Keys<'a> {
  /// Whether one of its classes has members such as `#a`.
  pub has_private_names: bool,
  /// The names that not all code can use.
  pub hidden: Vec<Atom>,
  pub indexes: Indexes<'a>,
  /// The arrays and tuples that it inherits from. Their members are not in the names.
  pub lists: Vec<usize>,
  pub names: Vec<Atom>,
  /// The names whose keys are no plain strings.
  kinds: BTreeMap<Atom, KeyKind>,
  /// The names as the program declares them, if that is known.
  pub order: Option<Vec<Atom>>,
}

impl Keys<'_> {
  /// The type of the key with a name.
  pub fn ty(&self, name: &Atom) -> Option<Type> {
    if let Some(symbol) = UniqueSymbol::from_name(name) {
      return Some(Type::Unique(symbol));
    }
    let number = || name.parse().ok().map(|value| Type::fixed(Literal::number(value)));
    match self.kinds.get(name) {
      Some(KeyKind::Both) => Type::union([number(), property_text(name).map(Type::string)]),
      Some(KeyKind::Member { owner, is_number }) => {
        let value = if *is_number {
          number()
        } else {
          property_text(name).map(Type::string)
        };
        match value? {
          Type::Literal(value, _) => Some(Type::Literal(
            value,
            Origin::Member {
              owner: *owner,
              fresh: false,
            },
          )),
          _ => None,
        }
      }
      Some(KeyKind::Number) => number(),
      Some(KeyKind::Unclear) => None,
      None => property_text(name).map(Type::string),
    }
  }

  /// Whether a mapped type has the number and the string of a name.
  pub fn has_both(&self, name: &Atom) -> bool {
    self.kinds.get(name) == Some(&KeyKind::Both)
  }

  /// The names that a type such as `Partial<T>` has, too. TypeScript loses the ones that are a number and a string.
  fn mapped_names(&self) -> impl Iterator<Item = &Atom> {
    self.names.iter().filter(|name| !self.has_both(name))
  }
}

impl<'a> Symbols<'a> {
  /// The type of a type annotation.
  pub(super) fn type_of(&mut self, block: usize, ty: &'a TsType) -> Option<Type> {
    match ty {
      TsType::TsKeywordType(keyword) => return self.checked_type(block, keyword_type(keyword.kind)),
      TsType::TsLitType(literal) if !literal.lit.is_tpl() => {
        return self.checked_type(block, literal_type(&literal.lit));
      }
      TsType::TsParenthesizedType(ty) => return self.nested(|symbols| symbols.type_of(block, &ty.type_ann)),
      _ => {}
    }
    let key = (block, address(ty));
    if let Some(ty) = self.inference.annotations.get(&key).cloned() {
      self.recall(&CacheKey::Annotation(key));
      return ty;
    }
    let declaration = address(ty);
    let declared = ty;
    let (ty, origin) = self
      .track(|symbols| symbols.with_whole_targets(|symbols| symbols.nested(|symbols| symbols.nested_type(block, ty))));
    if let Some(Type::Object(scope)) = &ty
      && let Some(shape) = self.inference.shapes.get_mut(scope)
      && shape.is_list()
    {
      shape.declaration.get_or_insert(declaration);
    }
    let ty = match self.checked_type(block, ty) {
      None if self.inference.open.is_active => self.waiting_annotation(block, declared),
      Some(ty) if self.inference.open.is_active => Some(self.implied_type(block, ty)),
      ty => ty,
    };
    self.inference.annotations.insert(key, ty.clone());
    self.unsettle(CacheKey::Annotation(key), origin);
    ty
  }

  /// In the true branch of `T extends U ? X : Y`, TypeScript remembers that a type which is the same as `T` also belongs
  /// to `U`. The result is no literal type then, unless type arguments make it one.
  fn checked_type(&self, mut block: usize, ty: Option<Type>) -> Option<Type> {
    if self.inference.checked.is_empty() {
      return ty;
    }
    let ty = ty?;
    let mut is_checked = false;
    loop {
      if self.inference.type_arguments.contains_key(&block) {
        return Some(ty);
      }
      let checked = self.inference.checked.get(&block);
      is_checked |= checked.is_some_and(|checked| checked.is_same(&ty));
      match self.parent_block(block) {
        Some(parent) => block = parent,
        None => break,
      }
    }
    Some(if is_checked { Type::Opaque(ty.into()) } else { ty })
  }

  fn nested_type(&mut self, block: usize, ty: &'a TsType) -> Option<Type> {
    match ty {
      TsType::TsArrayType(array) => {
        let element = self.type_of(block, &array.elem_type);
        Some(self.shape(Shape::array(element)))
      }
      TsType::TsConditionalType(conditional) => self.conditional_type(block, ty, conditional),
      TsType::TsFnOrConstructorType(TsFnOrConstructorType::TsConstructorType(constructor)) => {
        let signature = Signature {
          block,
          annotation: Some(&constructor.type_ann.type_ann),
          is_abstract: constructor.is_abstract,
          type_params: constructor.type_params.as_deref(),
          ..Default::default()
        };
        let function = self.inference.add_signature(signature.with_params(&constructor.params));
        Some(self.shape(Shape {
          constructs: vec![function],
          ..Shape::object()
        }))
      }
      TsType::TsFnOrConstructorType(TsFnOrConstructorType::TsFnType(function)) => {
        Some(Type::Function(self.function_signature(block, function)))
      }
      TsType::TsIndexedAccessType(access) => {
        let object = self.type_of(block, &access.obj_type)?;
        let index = self.type_of(block, &access.index_type)?;
        if object.is_deferred() || index.is_deferred() {
          let limits = object.limit().zip(index.limit());
          let ty = limits.and_then(|(object, index)| self.accessed_type(&object, &index));
          // Only the object tells which value the member takes.
          let accepted = ty.clone().filter(|_| !index.is_deferred()).map(|ty| vec![ty]);
          return Some(Type::deferred(ty, accepted));
        }
        // The type argument decides, not the constraint.
        if self.is_open(&object) {
          return None;
        }
        self.accessed_type(&object, &index)
      }
      TsType::TsInferType(infer) => {
        let id = infer.type_param.name.to_id();
        if let Some(constraint) = &infer.type_param.constraint {
          self.inference.constraints.insert(id.clone(), constraint);
        }
        self.type_argument(block, &id)?
      }
      TsType::TsKeywordType(keyword) => keyword_type(keyword.kind),
      TsType::TsLitType(TsLitType {
        lit: TsLit::Tpl(template),
        ..
      }) => {
        let types: Vec<_> = template.types.iter().map(|ty| self.type_of(block, ty)).collect();
        self.template(&template.quasis, types)
      }
      TsType::TsLitType(literal) => literal_type(&literal.lit),
      TsType::TsMappedType(mapped) => self.mapped_type(block, mapped),
      TsType::TsOptionalType(optional) => Type::optional(self.type_of(block, &optional.type_ann)),
      TsType::TsParenthesizedType(ty) => self.type_of(block, &ty.type_ann),
      TsType::TsTupleType(tuple) => self.tuple_type(block, tuple),
      TsType::TsThisType(_) => match self.type_argument(block, &("this".into(), Default::default())) {
        Some(ty) => ty,
        None => self.this_annotation(ty),
      },
      TsType::TsTypeLit(literal) => {
        self.inference.spend()?;
        let mut shape = Shape {
          written: Some(address(literal)),
          ..Shape::object()
        };
        self.inference.add_members(&mut shape, block, None, &literal.members);
        Some(self.shape(shape))
      }
      TsType::TsTypeOperator(operator) => match operator.op {
        TsTypeOperatorOp::KeyOf => {
          // Next to a type parameter, the keys of each part count, also if no object can have all parts.
          if let TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(intersection)) =
            without_parens(&operator.type_ann)
            && intersection.types.iter().any(|ty| self.is_type_argument(block, ty))
          {
            let keys = intersection.types.iter().map(|ty| {
              let ty = self.type_of(block, ty)?;
              self.keys_of(&ty)
            });
            return Type::union(keys.collect::<Vec<_>>());
          }
          let ty = self.type_of(block, &operator.type_ann)?;
          self.keys_of(&ty)
        }
        TsTypeOperatorOp::ReadOnly => {
          let ty = self.type_of(block, &operator.type_ann)?;
          self.with_mutability(ty, false)
        }
        TsTypeOperatorOp::Unique => Some(Type::Unique(UniqueSymbol::Declared(address(operator)))),
      },
      TsType::TsTypePredicate(predicate) => Some(if predicate.asserts {
        Type::fixed(Literal::Void)
      } else {
        Type::boolean()
      }),
      TsType::TsTypeQuery(TsTypeQuery {
        expr_name: TsTypeQueryExpr::TsEntityName(name),
        type_args,
        ..
      }) => {
        let ty = self.entity(block, name).map(Type::fix);
        match type_args {
          Some(args) => {
            let args: Vec<_> = args.params.iter().map(|ty| self.type_of(block, ty)).collect();
            self.instantiated_value(&ty?, &args)
          }
          None => ty,
        }
      }
      TsType::TsTypeRef(reference) => {
        let params = reference.type_params.iter().flat_map(|args| &args.params);
        let args: Vec<_> = params.map(|ty| self.type_of(block, ty)).collect();
        if let Some(ty) = self.omission_of_parts(block, reference, &args) {
          return ty;
        }
        match &reference.type_name {
          TsEntityName::Ident(id) => self.named_or_global_type(block, id, args),
          name => self.type_name(block, name, args),
        }
      }
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(intersection)) => {
        if let Some(name) = self.object_parameter_of(block, &intersection.types) {
          return self.type_argument(block, &name).flatten();
        }
        // TypeScript reduces `T & any` in the declaration, whatever the type argument is.
        let is_any = |ty: &TsType| matches!(without_parens(ty), TsType::TsKeywordType(ty) if ty.kind == TsKeywordTypeKind::TsAnyKeyword);
        let is_parameter =
          |symbols: &Self, ty: &TsType| type_name(ty).is_some_and(|name| symbols.type_argument(block, &name).is_some());
        if intersection.types.iter().any(|ty| is_any(ty)) && intersection.types.iter().any(|ty| is_parameter(self, ty))
        {
          return Some(Type::Any);
        }
        let mut types = vec![];
        for ty in &intersection.types {
          self.intersected_types(block, ty, &mut types);
        }
        self.intersection(types)
      }
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)) => {
        let types: Vec<_> = union.types.iter().map(|ty| self.type_of(block, ty)).collect();
        Type::union(types)
      }
      _ => None,
    }
  }

  /// The type with a single name, which can be one of TypeScript itself.
  fn named_or_global_type(&mut self, block: usize, id: &Ident, args: Vec<Option<Type>>) -> Option<Type> {
    if !Self::is_library_name(id)
      && !self.augments_library(id)
      && !self.extends_library_namespace(block, id)
      && (!self.is_unresolved(id) || !self.is_global_type(block, &id.sym))
    {
      return self.type_reference(block, id, args);
    }
    match self.type_argument(block, &id.to_id()) {
      Some(ty) => ty,
      None => self.utility_with_origin(&id.sym, args),
    }
  }

  /// A generic type of TypeScript, which remembers its arguments if it makes a new object.
  fn utility_with_origin(&mut self, name: &Atom, args: Vec<Option<Type>>) -> Option<Type> {
    let ty = self.utility_type(name, &args)?;
    self.with_utility_origin(name, args, ty)
  }

  fn with_utility_origin(&mut self, name: &Atom, args: Vec<Option<Type>>, ty: Type) -> Option<Type> {
    // Without the names of the members, the type can be the argument itself.
    let is_argument = matches!(ty, Type::Object(_)) && args.contains(&Some(ty.clone()));
    if UTILITIES.contains(&&**name) && !is_argument {
      let origin = AliasOrigin {
        args,
        inner: None,
        is_copy: false,
        is_homomorphic: matches!(name.as_str(), "Partial" | "Readonly" | "Required"),
        is_plain: false,
        name: (name.clone(), Default::default()),
      };
      match &ty {
        Type::Object(scope) => {
          let shape = self.inference.shapes.get_mut(scope);
          if let Some(shape) = shape.filter(|shape| shape.kind == Kind::Object) {
            shape.origin = Some(Rc::new(origin));
          }
        }
        Type::Union(types) => self.add_union_origin(types, origin),
        _ => {}
      }
    }
    Some(ty)
  }

  fn add_union_origin(&mut self, types: &Rc<[Type]>, origin: AliasOrigin) {
    let origins = &mut self.inference.union_origins;
    origins.insert(types.as_ptr() as usize, (types.clone(), Rc::new(origin)));
  }

  /// A scope in which each type parameter stands for itself.
  pub(super) fn parameter_scope(&mut self, block: usize, params: &'a TsTypeParamDecl) -> usize {
    let types = params
      .params
      .iter()
      .map(|param| Some(Type::Parameter(param.name.to_id())));
    self.apply(block, params, &types.collect::<Vec<_>>())
  }

  /// The parts of an intersection, also of the ones in it. Only all parts together tell whether they exclude each other.
  fn intersected_types(&mut self, block: usize, ty: &'a TsType, types: &mut Vec<Option<Type>>) {
    let is_read = self.nested(|symbols| symbols.nested_intersected_types(block, ty, types));
    if is_read.is_none() {
      types.push(None);
    }
  }

  fn nested_intersected_types(&mut self, block: usize, ty: &'a TsType, types: &mut Vec<Option<Type>>) -> Option<()> {
    match ty {
      TsType::TsParenthesizedType(ty) => self.intersected_types(block, &ty.type_ann, types),
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(intersection)) => {
        let mut parts = vec![];
        for ty in &intersection.types {
          self.intersected_types(block, ty, &mut parts);
        }
        // Reduce a grouped primitive or empty object before counting the operands of its parent.
        // Keep object members together until all constraints on a shared property are known.
        let simple = |ty: &Type| match ty {
          Type::BigInt | Type::Branded(..) | Type::Literal(..) | Type::Number | Type::String | Type::Unknown => true,
          Type::Object(scope) => self.is_empty_object(*scope),
          _ => false,
        };
        if parts.iter().flatten().flat_map(Type::members).all(simple) || parts.iter().flatten().any(Type::is_any) {
          types.push(self.intersection(parts));
        } else {
          types.extend(parts);
        }
      }
      TsType::TsTypeRef(reference)
        if let Some((parent, alias)) = self.type_alias(block, &reference.type_name)
          && is_intersection(&alias.type_ann) =>
      {
        self.inference.spend()?;
        let scope = match &alias.type_params {
          Some(params) => {
            let args = reference.type_params.iter().flat_map(|args| &args.params);
            let args: Vec<_> = args.map(|ty| self.type_of(block, ty)).collect();
            self.apply(parent, params, &args)
          }
          None => parent,
        };
        self.intersected_types(scope, &alias.type_ann, types);
      }
      ty => {
        let ty = self.type_of(block, ty);
        types.push(ty);
      }
    }
    Some(())
  }

  /// The alias that a type name refers to, and the scope of its declaration.
  pub(super) fn type_alias(&mut self, block: usize, name: &'a TsEntityName) -> Option<(usize, &'a TsTypeAliasDecl)> {
    let id = match name {
      TsEntityName::Ident(id) => id,
      TsEntityName::TsQualifiedName(qualified) => {
        let namespace = self.declaration(|symbols| symbols.namespace_type(block, &qualified.left))?;
        let Type::Object(scope) = namespace else { return None };
        return self.exported_alias(&(scope, qualified.right.sym.clone()));
      }
    };
    let key = id.to_id();
    if self.type_argument(block, &key).is_some() {
      return None;
    }
    match self.inference.type_names.get(&key) {
      Some(TypeName::Alias(block, alias)) => return Some((*block, alias)),
      Some(_) => return None,
      None => {}
    }
    match self.inference.bindings.get(&key) {
      Some(super::declarations::Binding::Alias(block, name)) => {
        let (block, name) = (*block, *name);
        self.nested(|symbols| symbols.type_alias(block, name))
      }
      None if self.is_unresolved(id) => self.exported_alias(&self.lookup(block, &id.sym, false)),
      _ => None,
    }
  }

  fn exported_alias(&mut self, key: &Key) -> Option<(usize, &'a TsTypeAliasDecl)> {
    if let Some(id) = self.inference.exported_types.get(key) {
      return match self.inference.type_names.get(id)? {
        TypeName::Alias(block, alias) => Some((*block, alias)),
        _ => None,
      };
    }
    match self.inference.bindings.get(self.inference.exported.get(key)?)? {
      super::declarations::Binding::Alias(block, name) => {
        let (block, name) = (*block, *name);
        self.nested(|symbols| symbols.type_alias(block, name))
      }
      _ => None,
    }
  }

  pub(super) fn is_global_type(&self, block: usize, name: &Atom) -> bool {
    let key = self.lookup(block, name, false);
    !self.is_declared(&key) && !self.inference.exported_types.contains_key(&key) && self.object(&key).is_none()
  }

  /// The argument of a type parameter in a scope or around it. The inner option is an unknown type.
  pub(super) fn type_argument(&self, mut block: usize, id: &Id) -> Option<Option<Type>> {
    if self.inference.type_arguments.is_empty() {
      return None;
    }
    loop {
      if let Some(ty) = self.inference.type_arguments.get(&block).and_then(|args| args.get(id)) {
        return Some(ty.clone());
      }
      block = self.parent_block(block)?;
    }
  }

  /// A scope in which the type parameters have these arguments. A default can use the parameters before it.
  pub(super) fn apply(&mut self, block: usize, params: &'a TsTypeParamDecl, args: &[Option<Type>]) -> usize {
    let scope = self.type_scope(block);
    for (index, param) in params.params.iter().enumerate() {
      if let Some(constraint) = &param.constraint {
        self.inference.constraints.insert(param.name.to_id(), constraint);
      }
      let ty = match (args.get(index), &param.default) {
        (Some(ty), _) => ty.clone(),
        (None, Some(default)) => self.type_of(scope, default),
        (None, None) => None,
      };
      self.bind_type(scope, param.name.to_id(), ty);
    }
    scope
  }

  pub(super) fn bind_type(&mut self, scope: usize, id: Id, ty: Option<Type>) {
    self.inference.type_arguments.entry(scope).or_default().insert(id, ty);
  }

  /// Read a generic type once for the same arguments.
  fn instantiate(
    &mut self,
    id: Id,
    args: Vec<Option<Type>>,
    read: impl FnOnce(&mut Self, &[Option<Type>]) -> Option<Type>,
  ) -> Option<Type> {
    // Two arguments of this type can be different.
    let is_known = |ty: &Type| !ty.members().contains(&Type::Other);
    let args = args.into_iter().map(|arg| arg.filter(is_known)).collect();
    let key = (id, args);
    if let Some(ty) = self.inference.applied.get(&key).cloned() {
      self.recall(&CacheKey::Instance(key));
      return ty;
    }
    self.inference.spend()?;
    // A type that contains itself is only complete afterwards.
    self.inference.applied.insert(key.clone(), None);
    let (ty, origin) = self.track(|symbols| symbols.nested(|symbols| read(symbols, &key.1)));
    if key.1.iter().any(Option::is_none) {
      let types = ty.iter().flat_map(Type::members);
      let types = types.filter(|ty| matches!(ty, Type::Branded(..) | Type::Function(_) | Type::Object(_)));
      self.inference.unclear.extend(types.cloned());
    }
    self.inference.applied.insert(key.clone(), ty.clone());
    self.unsettle(CacheKey::Instance(key), origin);
    ty
  }

  pub(super) fn named_type(&mut self, id: &Id, args: Vec<Option<Type>>) -> Option<Type> {
    match self.inference.type_names.get(id)? {
      TypeName::Alias(block, alias) => {
        let (block, alias) = (*block, *alias);
        if let Some(params) = &alias.type_params {
          return self.instantiate(id.clone(), args, |symbols, args| {
            let scope = symbols.apply(block, params, args);
            let ty = symbols.type_of(scope, &alias.type_ann)?;
            Some(symbols.with_origin(ty, block, alias, Some((id.clone(), args.to_vec()))))
          });
        }
        let key = CacheKey::Alias(id.clone());
        if let Some(ty) = self.inference.alias_types.get(id).cloned() {
          self.recall(&key);
          return ty;
        }
        self.inference.alias_types.insert(id.clone(), None);
        let (ty, origin) = self.track(|symbols| {
          symbols.declaration(|symbols| {
            let ty = symbols.type_of(block, &alias.type_ann)?;
            Some(symbols.with_origin(ty, block, alias, None))
          })
        });
        self.inference.alias_types.insert(id.clone(), ty.clone());
        self.unsettle(key, origin);
        ty
      }
      TypeName::Interface(scope) => {
        let scope = *scope;
        if let Some(class) = self.inference.merged_classes.get(&scope) {
          return self.instance(*class, args);
        }
        let declarations = self.inference.interfaces.get(&scope)?.clone();
        if declarations
          .iter()
          .all(|(_, interface)| interface.type_params.is_none())
        {
          return Some(Type::Object(scope));
        }
        let arguments = args.clone();
        let ty = self.instantiate(id.clone(), args, |symbols, args| {
          let mut shape = Shape {
            is_interface: true,
            ..Shape::object()
          };
          for (block, interface) in declarations {
            let scope = match &interface.type_params {
              Some(params) => symbols.apply(block, params, args),
              None => block,
            };
            let bases = interface.extends.iter().map(|base| (scope, Base::Interface(base)));
            shape.bases.extend(bases);
            let (name, members) = (&interface.id, &interface.body.body);
            symbols.inference.add_members(&mut shape, scope, Some(name), members);
          }
          Some(symbols.shape(shape))
        });
        let (block, interface) = *self.inference.interfaces.get(&scope)?.first()?;
        let params = interface.type_params.as_deref();
        self.add_generic_object(&ty, id.clone(), block, params, arguments);
        ty
      }
      TypeName::Parameter(..) => Some(Type::Parameter(id.clone())),
    }
  }

  /// The type of an alias whose declaration describes an object. As in TypeScript, it belongs to this alias then, and no
  /// longer to one that the declaration uses.
  fn with_origin(&mut self, ty: Type, block: usize, decl: &'a TsTypeAliasDecl, alias: Option<Instance>) -> Type {
    let declared = &*decl.type_ann;
    let is_mapped = without_parens(declared).is_ts_mapped_type();
    let makes_other = matches!(
      without_parens(declared),
      TsType::TsArrayType(_) | TsType::TsFnOrConstructorType(_) | TsType::TsTupleType(_)
    );
    if makes_other && let Some((name, args)) = &alias {
      let origin = AliasOrigin {
        args: args.clone(),
        inner: None,
        is_copy: false,
        is_homomorphic: false,
        is_plain: is_plain(declared),
        name: name.clone(),
      };
      self.inference.other_origins.insert(ty.clone(), origin.into());
      return ty;
    }
    let known = match &ty {
      Type::Object(scope) => self.inference.shapes.get(scope).and_then(|shape| shape.origin.clone()),
      Type::Union(types) => {
        let known = self.inference.union_origins.get(&(types.as_ptr() as usize));
        known.map(|(_, origin)| origin.clone())
      }
      Type::Waiting(_) => {
        if let Some((name, args)) = alias {
          let origin = AliasOrigin {
            args,
            inner: None,
            is_copy: is_copy(decl),
            is_homomorphic: homomorphic_param(decl).is_some(),
            is_plain: is_plain(declared),
            name,
          };
          self.inference.other_origins.insert(ty.clone(), origin.into());
        }
        return ty;
      }
      _ => return ty,
    };
    let is_union = matches!(ty, Type::Union(_));
    if !is_mapped && known.is_some_and(|origin| origin.is_homomorphic) && (!is_union || alias.is_some()) {
      return ty;
    }
    if let (Type::Union(types), None) = (&ty, &alias) {
      // Another union with the same members.
      return Type::Union(types.iter().cloned().collect());
    }
    if let (Type::Union(types), Some((name, args))) = (&ty, &alias) {
      let mut types = types.clone();
      let index = homomorphic_param(decl);
      if is_mapped {
        // Each member belongs to the alias with a part of the argument.
        let parts = match index.and_then(|index| args.get(index)) {
          Some(Some(arg)) => self.expand(arg),
          _ => vec![],
        };
        let members = types.iter().enumerate().map(|(position, ty)| {
          let mut args = vec![None; args.len()];
          if let (Some(index), true) = (index, parts.len() == types.len()) {
            args[index] = Some(parts[position].clone());
          }
          self.with_origin(ty.clone(), block, decl, Some((name.clone(), args)))
        });
        types = members.collect();
      }
      let origin = AliasOrigin {
        args: args.clone(),
        inner: None,
        is_copy: is_copy(decl),
        is_homomorphic: index.is_some(),
        is_plain: is_plain(declared),
        name: name.clone(),
      };
      self.add_union_origin(&types, origin);
      return Type::Union(types);
    }
    let Type::Object(scope) = &ty else { return ty };
    let shape = self.inference.shapes.get(scope);
    let Some(shape) = shape.filter(|shape| shape.kind == Kind::Object && !shape.is_interface) else {
      return ty;
    };
    if shape.origin.is_none() && alias.is_none() {
      return ty;
    }
    let inner = shape.origin.clone();
    let shape = Shape {
      origin: alias.map(|(name, args)| {
        Rc::new(AliasOrigin {
          args,
          inner,
          is_copy: is_copy(decl),
          is_homomorphic: homomorphic_param(decl).is_some(),
          is_plain: is_plain(declared),
          name,
        })
      }),
      ..shape.clone()
    };
    if self.makes_object(block, declared) == Some(true) {
      self.shape(shape)
    } else {
      ty
    }
  }

  /// Whether a type is a new object, and not the one of another name.
  fn makes_object(&mut self, block: usize, ty: &'a TsType) -> Option<bool> {
    let name = match without_parens(ty) {
      TsType::TsMappedType(_) | TsType::TsTypeLit(_) => return Some(true),
      TsType::TsTypeRef(reference) => &reference.type_name,
      _ => return Some(false),
    };
    if let Some((parent, alias)) = self.type_alias(block, name) {
      let is_generic = alias.type_params.is_some();
      return self.nested(|symbols| Some(is_generic && symbols.makes_object(parent, &alias.type_ann)?));
    }
    let is_utility = |id: &Ident| self.is_unresolved(id) && UTILITIES.contains(&&*id.sym);
    Some(name.as_ident().is_some_and(is_utility))
  }

  /// The type of the objects that a class creates.
  pub(super) fn class_instance(
    &mut self,
    block: usize,
    class: usize,
    args: Option<&'a TsTypeParamInstantiation>,
  ) -> Option<Type> {
    let args = self.type_list(block, args);
    self.instance(class, args)
  }

  fn type_list(&mut self, block: usize, args: Option<&'a TsTypeParamInstantiation>) -> Vec<Option<Type>> {
    let args = args.iter().flat_map(|args| &args.params);
    args.map(|ty| self.type_of(block, ty)).collect()
  }

  /// The type of the objects of a base class, which can also be a list of JavaScript.
  pub(super) fn base_instance(
    &mut self,
    block: usize,
    base: &'a Expr,
    args: Option<&'a TsTypeParamInstantiation>,
  ) -> Option<Type> {
    match self.expression_type(block, base)? {
      Type::Global(name) => {
        let args = self.type_list(block, args);
        if args.is_empty() {
          return self.constructed_type(&name);
        }
        super::library_types::library_value(&name)?.then(|| self.utility_type(&name, &args))?
      }
      Type::Object(class) => self.class_instance(block, class, args),
      _ => None,
    }
  }

  /// The type parameter in `T & object` if its constraint already says that it is an object. TypeScript forgets the other type
  /// before it knows the type argument.
  fn object_parameter_of(&mut self, block: usize, types: &'a [Box<TsType>]) -> Option<Id> {
    let [first, second] = types else { return None };
    let is_object = |ty: &TsType| matches!(without_parens(ty), TsType::TsKeywordType(ty) if ty.kind == TsKeywordTypeKind::TsObjectKeyword);
    let ty = match (is_object(first), is_object(second)) {
      (false, true) => first,
      (true, false) => second,
      _ => return None,
    };
    let name = type_name(ty)?;
    self.type_argument(block, &name)?;
    let constraint = self.constraint_or_unknown(&name)?;
    // Only `object` itself is simple enough. TypeScript keeps both types next to a constraint such as `{ x: number }`.
    (constraint == Type::NonPrimitive).then_some(name)
  }

  /// Whether each value of a type is an object.
  pub(super) fn has_only_objects(&mut self, ty: &Type) -> bool {
    let mut types = ty.members().iter();
    types.all(|ty| {
      *ty == Type::NonPrimitive || self.is_related(Relation::StrictSubtype, ty, &Type::NonPrimitive) == Some(true)
    })
  }

  /// Whether a type is the name of a type parameter with a type argument.
  fn is_type_argument(&self, block: usize, ty: &TsType) -> bool {
    let name = type_name(without_parens(ty));
    name.is_some_and(|name| self.type_argument(block, &name).is_some())
  }

  pub(super) fn instance(&mut self, class: usize, args: Vec<Option<Type>>) -> Option<Type> {
    let instance = *self.inference.instances.get(&class)?;
    let Some(params) = self.inference.class_params.get(&class).copied() else {
      return Some(Type::Object(instance));
    };
    let id = params.params.first()?.name.to_id();
    // In its own code, `C<T>` is the class without other arguments.
    if self
      .inference
      .generic_objects
      .get(&instance)
      .is_some_and(|(_, own)| *own == args)
    {
      return Some(Type::Object(instance));
    }
    let arguments = args.clone();
    let ty = self.instantiate(id.clone(), args, |symbols, args| {
      let mut shape = symbols.inference.generic_members.get(&instance)?.clone();
      let mut scopes = HashMap::new();
      let mut scope = |block| {
        let scope = scopes.entry(block);
        *scope.or_insert_with(|| symbols.apply(block, params, args))
      };
      let fields = shape.names.values_mut().chain(shape.privates.values_mut());
      fields.for_each(|field| field.move_to(&mut scope));
      for (block, _, field) in &mut shape.computed {
        *block = scope(*block);
        field.move_to(&mut scope);
      }
      for (block, _) in &mut shape.bases {
        *block = scope(*block);
      }
      shape.indexes.move_to(&mut scope);
      symbols.add_merged_interfaces(class, &mut shape, args);
      Some(symbols.shape(shape))
    });
    let block = self.inference.classes.get(&class)?.0;
    self.add_generic_object(&ty, id, block, Some(params), arguments);
    ty
  }

  /// Adds the members of the interfaces with the name of a class, whose type parameters have the same arguments.
  pub(crate) fn add_merged_interfaces(&mut self, class: usize, shape: &mut Shape<'a>, args: &[Option<Type>]) {
    let Some(interface) = self.inference.interface_of_class.get(&class).copied() else {
      return;
    };
    for (block, interface) in self.inference.interfaces.get(&interface).cloned().unwrap_or_default() {
      let scope = match &interface.type_params {
        Some(params) => self.apply(block, params, args),
        None => block,
      };
      let bases = interface.extends.iter().map(|base| (scope, Base::Interface(base)));
      shape.bases.extend(bases);
      let (name, members) = (&interface.id, &interface.body.body);
      self.inference.add_members(shape, scope, Some(name), members);
    }
    shape.sort_overloads();
  }

  /// Remember the arguments of a generic interface or class, also the ones that the program leaves out.
  fn add_generic_object(
    &mut self,
    ty: &Option<Type>,
    id: Id,
    block: usize,
    params: Option<&'a TsTypeParamDecl>,
    mut args: Vec<Option<Type>>,
  ) {
    let (Some(Type::Object(scope)), Some(params)) = (ty, params) else {
      return;
    };
    if self.inference.generic_objects.contains_key(scope) {
      return;
    }
    if args.len() < params.params.len() {
      let arguments = self.apply(block, params, &args);
      let rest = params.params[args.len()..].iter();
      let rest: Vec<_> = rest
        .map(|param| self.type_argument(arguments, &param.name.to_id()).flatten())
        .collect();
      args.extend(rest);
    }
    self.inference.generic_objects.insert(*scope, (id, args));
  }

  /// The type of an interface or a class after `extends`.
  pub(super) fn heritage(&mut self, block: usize, base: &'a TsExprWithTypeArgs) -> Option<Type> {
    let params = base.type_args.iter().flat_map(|args| &args.params);
    let args: Vec<_> = params.map(|ty| self.type_of(block, ty)).collect();
    match &*base.expr {
      Expr::Ident(id) => self.named_or_global_type(block, id, args),
      Expr::Member(MemberExpr {
        obj,
        prop: MemberProp::Ident(name),
        ..
      }) => {
        let mut path = vec![];
        let mut root = &**obj;
        while let Expr::Member(MemberExpr {
          obj,
          prop: MemberProp::Ident(part),
          ..
        }) = root
        {
          path.push(part.sym.clone());
          root = obj;
        }
        if let Expr::Ident(id) = root {
          let (namespace, member) = self.type_member(block, id, path, &name.sym);
          if let Some(ty) = self.qualified_library_type(namespace.as_deref(), &name.sym, &args) {
            return ty;
          }
          if let Some(key) = member {
            return self.exported_type(&key, args);
          }
        }
        let Type::Object(scope) = self.expression_type(block, obj)? else {
          return None;
        };
        self.exported_type(&(scope, name.sym.clone()), args)
      }
      _ => None,
    }
  }

  /// The type that the name of a class or an enum stands for.
  fn object_type(&mut self, scope: usize, args: Vec<Option<Type>>) -> Option<Type> {
    if self.inference.is_enum(scope) {
      return Some(Type::Enum(scope));
    }
    self.instance(scope, args)
  }

  fn type_reference(&mut self, block: usize, id: &Ident, args: Vec<Option<Type>>) -> Option<Type> {
    use super::declarations::Binding;
    let key = id.to_id();
    if let Some(ty) = self.type_argument(block, &key) {
      return ty;
    }
    if self.inference.type_names.contains_key(&key) {
      return self.named_type(&key, args);
    }
    match self.inference.bindings.get(&key) {
      Some(Binding::Alias(block, name)) => {
        let (block, name) = (*block, *name);
        return self.declaration(|symbols| symbols.type_name(block, name, args));
      }
      Some(Binding::Object(scope)) => {
        let scope = *scope;
        return self.object_type(scope, args);
      }
      Some(Binding::Variable(_)) => return None,
      None if !self.is_unresolved(id) => return None,
      None => {}
    }
    let key = self.lookup(block, &id.sym, false);
    self.exported_type(&key, args)
  }

  fn exported_type(&mut self, key: &Key, args: Vec<Option<Type>>) -> Option<Type> {
    use super::declarations::Binding;
    if let Some(id) = self.inference.exported_types.get(key).cloned() {
      return self.named_type(&id, args);
    }
    if let Some(scope) = self.object(key) {
      return self.object_type(scope, args);
    }
    match self.inference.bindings.get(self.inference.exported.get(key)?)? {
      Binding::Alias(block, name) => {
        let (block, name) = (*block, *name);
        self.declaration(|symbols| symbols.type_name(block, name, args))
      }
      _ => None,
    }
  }

  fn type_name(&mut self, block: usize, name: &'a TsEntityName, args: Vec<Option<Type>>) -> Option<Type> {
    let qualified = match name {
      TsEntityName::Ident(id) => return self.type_reference(block, id, args),
      TsEntityName::TsQualifiedName(qualified) => qualified,
    };
    let (namespace, member) = self.qualified_member(block, qualified);
    if let Some(ty) = self.qualified_library_type(namespace.as_deref(), &qualified.right.sym, &args) {
      return ty;
    }
    if let Some(key) = member {
      return self.exported_type(&key, args);
    }
    let Type::Object(scope) = self.declaration(|symbols| symbols.namespace_type(block, &qualified.left))? else {
      return None;
    };
    let name = &qualified.right.sym;
    if self.inference.is_enum(scope) {
      return self.property(scope, name).map(Type::fix);
    }
    self.exported_type(&(scope, name.clone()), args)
  }

  /// The outer option distinguishes a library member of unknown type from a member of a local namespace.
  fn qualified_library_type(
    &mut self,
    namespace: Option<&str>,
    name: &Atom,
    args: &[Option<Type>],
  ) -> Option<Option<Type>> {
    match namespace? {
      "Intl" => {
        let name = format!("Intl.{name}");
        super::library_declarations::is_declared(&name).then(|| self.library_type(&name.into(), args))
      }
      "globalThis" => {
        if let Some(scope) = self.inference.global_scope {
          let key = (scope, name.clone());
          if !self.augments_global_interface(&key)
            && (self.inference.exported_types.contains_key(&key) || self.object(&key).is_some())
          {
            return Some(self.exported_type(&key, args.to_vec()));
          }
        }
        Some(self.utility_with_origin(name, args.to_vec()))
      }
      _ => None,
    }
  }

  /// The namespace or enum before the last name of a type.
  pub(super) fn namespace_type(&mut self, block: usize, name: &'a TsEntityName) -> Option<Type> {
    let root = entity_root(name);
    let key = self.lookup(block, &root.sym, true);
    match name {
      TsEntityName::Ident(_) if self.is_unresolved(root) => match self.object(&key) {
        Some(scope) => Some(Type::Object(scope)),
        None => self.entity(block, name),
      },
      name => self.entity(block, name),
    }
  }

  fn tuple_type(&mut self, block: usize, tuple: &'a TsTupleType) -> Option<Type> {
    let mut parts = vec![];
    for element in &tuple.elem_types {
      let TupleElement {
        is_optional,
        is_rest,
        ty,
      } = TupleElement::new(element);
      let ty = self.type_of(block, ty);
      parts.push(if is_rest {
        Part::Spread(ty?)
      } else if is_optional {
        Part::Element(Element::new(ElementKind::Optional, ty))
      } else {
        Part::Element(Element::new(ElementKind::Required, ty))
      });
    }
    self.tuple(parts, false)
  }

  /// `T extends U ? X : Y` applies to each member of a union that a type parameter stands for.
  fn conditional_type(&mut self, block: usize, node: &'a TsType, conditional: &'a TsConditionalType) -> Option<Type> {
    self.inference.spend()?;
    let parameter = match &*conditional.check_type {
      TsType::TsTypeRef(TsTypeRef {
        type_name: TsEntityName::Ident(id),
        type_params: None,
        ..
      }) => Some(id.to_id()).filter(|id| self.type_argument(block, id).is_some()),
      _ => None,
    };
    let ty = self.type_of(block, &conditional.check_type)?;
    let Some(parameter) = parameter else {
      return self.conditional_branch(block, conditional, &ty);
    };
    let members = self.expand(&ty);
    let mut types = vec![];
    for member in members {
      let scope = self.type_scope(block);
      self.bind_type(scope, parameter.clone(), Some(member.clone()));
      let ty = self.conditional_branch(scope, conditional, &member);
      types.push(match ty {
        None if self.inference.open.is_active && !matches!(member, Type::Parameter(_)) => {
          self.waiting_annotation(scope, node)
        }
        ty => ty,
      });
    }
    Type::union(types)
  }

  fn conditional_branch(&mut self, block: usize, conditional: &'a TsConditionalType, ty: &Type) -> Option<Type> {
    let mut names = InferredNames::default();
    names.visit_ts_type(&conditional.extends_type);
    let mut scope = block;
    let mut is_deferred = ty.is_deferred();
    let has_names = !names.names.is_empty();
    if has_names {
      let has_receiver;
      (scope, has_receiver) = self.inferred_scope(block, conditional, Some(ty), names);
      is_deferred |= has_receiver?;
    }
    let expected = self.type_of(scope, &conditional.extends_type)?;
    if [ty, &expected].contains(&&Type::Wildcard) {
      return Some(Type::Wildcard);
    }
    let (truthy, falsy) = (&conditional.true_type, &conditional.false_type);
    if self.inference.open.is_active {
      return match self.open_condition(scope, conditional, ty, &expected)? {
        true => self.type_of(scope, truthy),
        false if ty.is_any() => Type::union([self.type_of(scope, truthy), self.type_of(block, falsy)]),
        false => self.type_of(block, falsy),
      };
    }
    is_deferred |= expected.is_deferred() || self.has_deferred_elements(scope, conditional);
    if is_deferred {
      let mut branches = [self.type_of(scope, truthy), self.type_of(block, falsy)];
      if branches[0].as_ref().is_some_and(|branch| branch.is_same(ty)) {
        // The checked type also belongs to the other one there.
        branches[0] = self.intersection([Some(ty.clone()), Some(expected.clone())]);
      }
      // A branch with `any` tells nothing.
      let known = branches.iter().filter(|ty| !matches!(ty, Some(Type::Any)));
      let limit = Type::union(known.cloned());
      // A value for the type only has to belong to the branch that the limits select. With `infer`, no value does.
      let [truthy, falsy] = branches;
      let accepted = match self.is_assignable(ty, &expected) {
        _ if has_names => Some(Type::never()),
        Some(true) => truthy,
        Some(false) => falsy,
        None => None,
      };
      return Some(Type::deferred(limit, accepted.map(|ty| vec![ty])));
    }
    if scope == block {
      let (check, extends, is_optional) = checked_types(conditional);
      let (checked, mut expected) = (self.type_of(block, check)?, self.type_of(block, extends)?);
      if is_optional {
        expected = Type::optional(Some(expected))?;
      }
      if is_constraint(&expected) && !expected.is_same(&checked) {
        scope = self.type_scope(block);
        self.inference.checked.insert(scope, checked);
      }
    }
    if ty.is_any() && is_constraint(&expected) && !expected.is_never() {
      let types = [self.type_of(scope, truthy), self.type_of(block, falsy)];
      return Type::union(types);
    }
    // Only the type argument decides which branch belongs to a type parameter, not its constraint.
    let is_generic = |symbols: &mut Self, ty: &Type| !symbols.parameters_of(ty).is_empty();
    let is_open = ty.members().iter().any(|ty| ty.as_parameter().is_some());
    let is_accepted = match self.is_assignable(ty, &expected) {
      _ if is_open => None,
      Some(_) if self.is_generic_code(block) && (is_generic(self, ty) || is_generic(self, &expected)) => None,
      is_accepted => is_accepted,
    };
    match is_accepted {
      Some(true) => self.type_of(scope, truthy),
      Some(false) => self.type_of(block, falsy),
      None => {
        let (truthy, falsy) = (self.type_of(scope, truthy)?, self.type_of(block, falsy)?);
        truthy.is_same(&falsy).then_some(truthy)
      }
    }
  }

  /// Whether a condition holds, if no type parameter can change that.
  fn open_condition(
    &mut self,
    block: usize,
    conditional: &'a TsConditionalType,
    check: &Type,
    expected: &Type,
  ) -> Option<bool> {
    let mut parts = vec![check.clone(), expected.clone()];
    if let (TsType::TsTupleType(first), TsType::TsTupleType(second)) = (
      without_parens(&conditional.check_type),
      without_parens(&conditional.extends_type),
    ) && first.elem_types.len() == second.elem_types.len()
    {
      let elements = first.elem_types.iter().chain(&second.elem_types);
      parts.extend(elements.filter_map(|element| self.type_of(block, &element.ty)));
    }
    if parts.iter().any(|ty| self.is_open(ty)) {
      return None;
    }
    self.decided_condition(check, expected)
  }

  /// Whether each value of a type belongs to another one. The result is none if the type parameters in their parts decide.
  fn decided_condition(&mut self, check: &Type, expected: &Type) -> Option<bool> {
    if matches!(expected, Type::Any | Type::Unknown) {
      return Some(true);
    }
    if check.is_any() {
      return Some(false);
    }
    let loose = [check, expected].map(|ty| self.without_parameters(ty, |_, _| Some(Type::Wildcard)));
    let [Some(source), Some(target)] = loose else {
      return None;
    };
    if !self.is_related(Relation::Assignable, &source, &target)? {
      return Some(false);
    }
    let is_always = self.is_related(Relation::Restrictive, check, expected)?;
    is_always.then_some(true)
  }

  /// TypeScript also looks at the elements of two tuples with the same length.
  fn has_deferred_elements(&mut self, block: usize, conditional: &'a TsConditionalType) -> bool {
    let (TsType::TsTupleType(first), TsType::TsTupleType(second)) = (
      without_parens(&conditional.check_type),
      without_parens(&conditional.extends_type),
    ) else {
      return false;
    };
    let mut elements = first.elem_types.iter().chain(&second.elem_types);
    first.elem_types.len() == second.elem_types.len()
      && elements.clone().all(|element| TupleElement::new(element).is_plain())
      && elements.any(|element| self.type_of(block, &element.ty).is_some_and(|ty| ty.is_deferred()))
  }

  /// A scope in which the names after `infer` have the types that match, or else their limits, and whether one of them depends on `this` in a
  /// constructor, if that is known.
  pub(super) fn inferred_scope(
    &mut self,
    block: usize,
    conditional: &'a TsConditionalType,
    ty: Option<&Type>,
    names: InferredNames,
  ) -> (usize, Option<bool>) {
    let InferredNames { names, places } = names;
    let parameters = self.type_scope(block);
    for name in &names {
      self.bind_type(parameters, name.clone(), Some(Type::Parameter(name.clone())));
    }
    let mut found = Candidates::new(names.clone(), false);
    if ty.is_some() {
      self.infer(parameters, &conditional.extends_type, ty, true, &mut found);
    }
    let scope = self.type_scope(block);
    let mut has_receiver = Some(false);
    for (name, (places, is_constrained)) in names.into_iter().zip(places) {
      let candidates = found.best(&name);
      let is_missing = candidates.is_empty();
      let (arguments, others): (Vec<_>, Vec<_>) = candidates.into_iter().partition(|candidate| candidate.is_argument);
      let types = |candidates: Vec<Candidate>| candidates.into_iter().map(|candidate| candidate.ty);
      let mut ty = if is_missing {
        None
      } else if others.is_empty() {
        self.intersection(types(arguments))
      } else {
        Type::union(types(others))
      };
      let limit = if is_constrained {
        // Nothing has read the part of the type with this name if the constraint is not known.
        let constraint = self.inference.constraints.get(&name).copied();
        Some(constraint.and_then(|constraint| self.type_of(scope, constraint)))
      } else {
        let limits = places.into_iter().filter_map(|place| match place {
          InferPlace::Argument => self.argument_limit(block, &conditional.extends_type, &name),
          InferPlace::List => Some(Some(self.shape(Shape::array(Some(Type::Unknown))))),
          InferPlace::Other => None,
          InferPlace::Text => Some(Some(Type::String)),
        });
        let mut limits: Vec<_> = limits.collect();
        match limits.len() {
          0 | 1 => limits.pop(),
          _ => Some(self.intersection(limits)),
        }
      };
      if is_missing {
        ty = limit.unwrap_or(Some(Type::Unknown));
      } else if let Some(limit) = limit {
        ty = match (&ty, &limit) {
          (Some(found), Some(expected)) => match self.is_assignable(found, expected) {
            Some(true) => ty,
            Some(false) => limit,
            None => None,
          },
          _ => None,
        };
      }
      if let Some(ty) = &ty {
        has_receiver = super::relations::any([has_receiver, self.has_receiver(ty)]);
      }
      self.bind_type(scope, name, ty);
    }
    (scope, has_receiver)
  }

  /// The constraint of the type parameter that a name after `infer` is the argument for. The outer result is none if it has
  /// none, and the inner one if it is not known.
  fn argument_limit(&mut self, block: usize, ty: &'a TsType, name: &Id) -> Option<Option<Type>> {
    /// The generic types with the name as an argument, and its index.
    struct Uses<'n>(&'n Id, Vec<(TsEntityName, usize)>);

    impl Visit for Uses<'_> {
      fn visit_ts_type_ref(&mut self, reference: &TsTypeRef) {
        let args = reference.type_params.iter().flat_map(|args| &args.params);
        for (index, arg) in args.enumerate() {
          if matches!(&**arg, TsType::TsInferType(infer) if infer.type_param.name.to_id() == *self.0) {
            self.1.push((reference.type_name.clone(), index));
          }
        }
        reference.visit_children_with(self);
      }
    }

    let mut uses = Uses(name, vec![]);
    ty.visit_with(&mut uses);
    let limits = uses
      .1
      .iter()
      .map(|(name, index)| self.parameter_limit(block, name, *index));
    let mut limits: Vec<_> = limits.collect::<Vec<_>>().into_iter().flatten().collect();
    match limits.len() {
      0 | 1 => limits.pop(),
      _ => Some(None),
    }
  }

  /// The constraint of a type parameter of a generic type. See `argument_limit`.
  fn parameter_limit(&mut self, block: usize, name: &TsEntityName, index: usize) -> Option<Option<Type>> {
    let id = match name {
      TsEntityName::Ident(id) => {
        if self.is_unresolved(id) && self.is_global_type(block, &id.sym) {
          return self.library_limit(&id.sym, index);
        }
        id.to_id()
      }
      TsEntityName::TsQualifiedName(name) => {
        let (_, member) = self.qualified_member(block, name);
        match member.and_then(|key| self.inference.exported_types.get(&key)) {
          Some(id) => id.clone(),
          None => return Some(None),
        }
      }
    };
    let (block, params) = match self.inference.type_names.get(&id) {
      Some(TypeName::Alias(block, alias)) => (*block, alias.type_params.as_deref()),
      Some(TypeName::Interface(scope)) => {
        let declarations = self.inference.interfaces.get(scope);
        match declarations.and_then(|declarations| declarations.first()) {
          Some((block, interface)) => (*block, interface.type_params.as_deref()),
          None => return Some(None),
        }
      }
      _ => match self.inference.bindings.get(&id) {
        Some(super::declarations::Binding::Object(scope)) => {
          let params = self.inference.class_params.get(scope).copied();
          (self.inference.classes.get(scope).map_or(0, |(block, _)| *block), params)
        }
        _ => return Some(None),
      },
    };
    let Some(param) = params.and_then(|params| params.params.get(index)) else {
      return Some(None);
    };
    let constraint = param.constraint.as_deref()?;
    Some(self.type_of(block, constraint))
  }

  /// The same for a generic type of TypeScript itself.
  fn library_limit(&mut self, name: &str, index: usize) -> Option<Option<Type>> {
    match (name, index) {
      ("Record", 0) | ("Omit", 1) => Some(self.utility_type("PropertyKey", &[])),
      ("Record", _) | ("Awaited" | "Exclude" | "Extract" | "NonNullable" | "Omit" | "Partial", _) => None,
      ("Pick", 0) | ("Readonly" | "Required", _) => None,
      _ => {
        let has_constraint = super::library_declarations::has_constraint(name, index);
        (has_constraint != Some(false)).then_some(None)
      }
    }
  }

  /// `{ [K in Keys as Name]: Value }`. A type with the keys of a type parameter applies to each member of a union.
  fn mapped_type(&mut self, block: usize, mapped: &'a TsMappedType) -> Option<Type> {
    self.inference.spend()?;
    let constraint = mapped.type_param.constraint.as_deref()?;
    let Some(object) = self.key_owner(constraint) else {
      let keys = self.type_of(block, constraint)?;
      if keys == Type::Wildcard {
        return Some(keys);
      }
      let keys = self.expand(&keys);
      return self.mapped_object(block, mapped, Original::None, keys);
    };
    let mut ty = self.type_of(block, object)?;
    if ty == Type::Wildcard {
      return Some(ty);
    }
    if ty.is_deferred() {
      return Some(Type::deferred(Some(Type::NonPrimitive), None));
    }
    if self.collection_type(&ty).is_some() {
      ty = Type::Object(self.object_of(&ty)?);
    }
    let is_direct = key_operand(constraint).is_some();
    let parameter = type_name(object).filter(|id| is_direct && self.type_argument(block, id).is_some());
    let Some(parameter) = parameter else {
      if is_direct {
        return self.mapped_member(block, mapped, &ty, None);
      }
      // `P in K` with `K extends keyof T`. The order of the keys is not the one of the object.
      let keys = self.type_of(block, constraint)?;
      let keys = self.expand(&keys);
      let original = match ty {
        Type::Object(scope) => Original::Modifiers(scope),
        Type::Any | Type::Unknown => Original::None,
        _ => return None,
      };
      return self.mapped_object(block, mapped, original, keys);
    };
    let types: Vec<_> = match &ty {
      Type::Union(members) => {
        let types = members.iter().map(|member| {
          let scope = self.type_scope(block);
          self.bind_type(scope, parameter.clone(), Some(member.clone()));
          self.mapped_member(scope, mapped, member, Some(&parameter))
        });
        types.collect()
      }
      ty => vec![self.mapped_member(block, mapped, ty, Some(&parameter))],
    };
    Type::union(types)
  }

  /// The object `T` whose keys a mapped type has, either as `keyof T` or with a type parameter such as
  /// `K extends keyof T`.
  fn key_owner(&self, constraint: &'a TsType) -> Option<&'a TsType> {
    key_operand(constraint).or_else(|| key_operand(self.inference.constraints.get(&type_name(constraint)?)?))
  }

  /// The mapped type for the keys of a type that is no union. TypeScript keeps a primitive type that a type parameter
  /// stands for.
  fn mapped_member(
    &mut self,
    block: usize,
    mapped: &'a TsMappedType,
    ty: &Type,
    parameter: Option<&Id>,
  ) -> Option<Type> {
    let is_primitive = match ty {
      Type::BigInt
      | Type::Enum(_)
      | Type::Literal(..)
      | Type::Number
      | Type::String
      | Type::Symbol
      | Type::Template(_)
      | Type::Unique(_) => true,
      ty => ty.is_same(&Type::boolean()),
    };
    if parameter.is_some() && (is_primitive || *ty == Type::NonPrimitive || ty.is_never()) {
      return Some(ty.clone());
    }
    match ty {
      Type::Any => self.mapped_object(block, mapped, Original::Any, vec![Type::String]),
      Type::Branded(primitive, scope) => {
        let object = Type::Object(self.branded_object(primitive, *scope)?);
        self.mapped_member(block, mapped, &object, parameter)
      }
      Type::Function(_) | Type::NonPrimitive | Type::Unknown => {
        self.mapped_object(block, mapped, Original::None, vec![])
      }
      ty if ty.is_nullish() => self.mapped_object(block, mapped, Original::None, vec![]),
      Type::Object(scope) if self.inference.shapes.get(scope)?.is_list() => match parameter {
        Some(parameter) if mapped.name_type.is_none() => self.mapped_list(block, mapped, *scope, parameter),
        _ => self.mapped_members(block, mapped),
      },
      Type::BigInt
      | Type::Global(_)
      | Type::Library(_)
      | Type::Literal(..)
      | Type::Number
      | Type::Object(_)
      | Type::String
      | Type::Symbol
      | Type::Template(_)
      | Type::Unique(_) => {
        let scope = self.object_of(ty)?;
        let Some(keys) = self.keys(scope) else {
          return self.mapped_members(block, mapped);
        };
        let names = match &keys.order {
          Some(order) => order.clone(),
          None => keys.names.clone(),
        };
        let names = names
          .iter()
          .filter(|name| !keys.has_both(name))
          .map(|name| match property_text(name) {
            Some(text) if self.has_several_declarations(scope, name) => Some(Type::string(text)),
            _ => keys.ty(name),
          });
        let indexes = keys
          .indexes
          .iter()
          .map(|(keys, _)| Some(keys).filter(|keys| *keys != Type::Other));
        let types = names.chain(indexes).collect::<Option<Vec<_>>>()?;
        let original = match keys.order {
          Some(_) => Original::Keys(scope),
          None => Original::Modifiers(scope),
        };
        self.mapped_object(block, mapped, original, types)
      }
      _ if is_primitive => self.mapped_members(block, mapped),
      ty if ty.is_never() => self.mapped_object(block, mapped, Original::None, vec![]),
      // Without a type parameter, only the keys that all types of a union have count.
      Type::Union(_) if parameter.is_none() => {
        let keys = self.keys_type(ty)?;
        let keys = self.expand(&keys);
        let mut names = keys.iter().filter_map(|key| match key {
          Type::Literal(value, _) => value.name(),
          _ => None,
        });
        let is_optional = names.any(|name| self.has_optional_member(ty, &name));
        (!is_optional).then(|| self.mapped_object(block, mapped, Original::None, keys))?
      }
      _ => None,
    }
  }

  /// Whether several parts of an intersection declare a property. TypeScript then forgets that its name is a number.
  fn has_several_declarations(&mut self, scope: usize, name: &Atom) -> bool {
    if !is_numeric(name) || !self.is_intersection(scope) {
      return false;
    }
    let mut declarations = HashSet::new();
    for part in self.parts(scope) {
      let scopes = self.lineage(part);
      let shapes = &self.inference.shapes;
      let is_declared = |scope: &usize| shapes.get(scope).is_some_and(|shape| shape.names.contains_key(name));
      declarations.extend(scopes.into_iter().find(is_declared));
    }
    declarations.len() > 1
  }

  /// The mapped type for the members that the library declares, e.g. for the methods of a string. Their names only do not
  /// matter if the type gives all of them the same one.
  fn mapped_members(&mut self, block: usize, mapped: &'a TsMappedType) -> Option<Type> {
    let key = mapped.type_param.name.to_id();
    let is_constant = |ty: &TsType| !mentions(ty, &key);
    let Some(name) = mapped.name_type.as_deref().filter(|name| is_constant(name)) else {
      return Some(self.shape(Shape {
        is_open: true,
        ..Shape::object()
      }));
    };
    let is_known = mapped.type_ann.as_deref().is_none_or(is_constant);
    let names = self.type_of(block, name)?;
    let is_optional = matches!(mapped.optional, Some(TruePlusMinus::True | TruePlusMinus::Plus));
    let mut shape = Shape {
      is_partial: is_optional,
      mapped: Some(MappedKeys::Known(renamed_keys(&names)?)),
      ..Shape::object()
    };
    for name in self.expand(&names) {
      let field = if is_known {
        Field::Mapped(block, mapped.type_ann.as_deref(), is_optional.then_some(true))
      } else {
        Field::Known(None)
      };
      if let Some(name) = shape.insert_key(&name, field)?
        && is_optional
      {
        shape.optionals.insert(name);
      }
    }
    Some(self.shape(shape))
  }

  /// The mapped type for some keys. As in TypeScript, several keys can have the same new name. The first one tells whether
  /// the property is optional, and the type of the value belongs to the union of the keys.
  fn mapped_object(
    &mut self,
    block: usize,
    mapped: &'a TsMappedType,
    original: Original,
    members: Vec<Type>,
  ) -> Option<Type> {
    if members.len() > MAX_TYPES || members.contains(&Type::Any) {
      return None;
    }
    let is_optional = mapped.optional.map(|optional| optional != TruePlusMinus::Minus);
    let mut shape = Shape {
      is_partial: is_optional == Some(true),
      ..Shape::object()
    };
    let annotation = mapped.type_ann.as_deref();
    let mut new_keys = vec![];
    let mut sources: BTreeMap<Atom, MappedSource> = BTreeMap::new();
    for key in members {
      let scope = self.type_scope(block);
      self.bind_type(scope, mapped.type_param.name.to_id(), Some(key.clone()));
      let names = match &mapped.name_type {
        Some(ty) => {
          let ty = self.type_of(scope, ty)?;
          new_keys.push(renamed_keys(&ty));
          self.expand(&ty)
        }
        None => {
          new_keys.push(Some(key.clone()));
          vec![key.clone()]
        }
      };
      let name = match &key {
        Type::Literal(value, _) => value.name(),
        Type::Unique(symbol) => Some(symbol.name()),
        _ => None,
      };
      let was_optional = match (original.scope(), name) {
        (Some(scope), Some(name)) => self.is_optional(scope, &name),
        _ => false,
      };
      for name in names {
        // The property of an index signature has no question mark of its own.
        let field = Field::Mapped(scope, annotation, is_optional.filter(|is_optional| *is_optional));
        let Some(name) = shape.insert_key(&name, field)? else {
          continue;
        };
        let source = sources.entry(name).or_insert_with(|| MappedSource {
          keys: vec![],
          scope,
          was_optional,
        });
        if source.was_optional != was_optional && is_optional != Some(true) && !matches!(original, Original::Keys(_)) {
          return None;
        }
        source.keys.push(Some(key.clone()));
      }
    }
    for (name, source) in sources {
      let is_optional = match is_optional {
        Some(false) => source.was_optional.then_some(false),
        None => source.was_optional.then_some(true),
        is_optional => is_optional,
      };
      if is_optional == Some(true) {
        shape.optionals.insert(name.clone());
      }
      let mut scope = source.scope;
      if source.keys.len() > 1 {
        scope = self.type_scope(block);
        self.bind_type(scope, mapped.type_param.name.to_id(), Type::union(source.keys));
      }
      shape.names.insert(name, Field::Mapped(scope, annotation, is_optional));
    }
    shape.mapped = Some(match original {
      // The keys are `keyof any` here.
      Original::Any if mapped.name_type.is_none() => MappedKeys::Known(self.keys_type(&Type::Any)?),
      Original::Keys(scope) if mapped.name_type.is_none() => MappedKeys::Of(scope),
      _ => MappedKeys::Known(Type::union(new_keys)?),
    });
    Some(self.shape(shape))
  }

  /// The mapped type of a type parameter that stands for an array or a tuple, which is one, too.
  fn mapped_list(&mut self, block: usize, mapped: &'a TsMappedType, list: usize, parameter: &Id) -> Option<Type> {
    let is_optional = mapped.optional.map(|optional| optional != TruePlusMinus::Minus);
    let is_readonly = mapped.readonly.map(|readonly| readonly != TruePlusMinus::Minus);
    let is_tuple = self.inference.shapes.get(&list)?.kind == Kind::Tuple;
    self.changed_list(list, is_optional, is_readonly, |symbols, index, ty| {
      let key = index.map_or(Type::Number, |index| Type::string(index.to_string()));
      let scope = symbols.type_scope(block);
      if index.is_none() && is_tuple {
        // No position is known from the rest element on, so TypeScript reads an array of each element there.
        let list = symbols.shape(Shape::array(ty));
        symbols.bind_type(scope, parameter.clone(), Some(list));
      }
      symbols.bind_type(scope, mapped.type_param.name.to_id(), Some(key));
      symbols.type_of(scope, mapped.type_ann.as_deref()?)
    })
  }

  /// The type of `T[K]`.
  pub(super) fn accessed_type(&mut self, object: &Type, index: &Type) -> Option<Type> {
    if [object, index].contains(&&Type::Wildcard) {
      return Some(Type::Wildcard);
    }
    // An empty union can still select an index signature, e.g. the reverse mapping of a numeric enum.
    if index.is_never() {
      return self.never_index(object);
    }
    let mut types = vec![];
    for index in self.expand(index) {
      types.push(match &index {
        Type::Literal(value, _) if let Some(name) = value.name() => {
          let element = self.element_after_tuples(object, &name);
          element.unwrap_or_else(|| {
            let types = object
              .members()
              .iter()
              .map(|object| self.keyed_member(object, &name, &index));
            let types: Vec<_> = types.collect();
            Type::union(types)
          })
        }
        Type::Literal(value, _) if value.is_number() => self.indexed_type(object, &Type::Number),
        Type::Number | Type::String | Type::Symbol | Type::Template(_) => self.indexed_type(object, &index),
        Type::Unique(symbol) => self.member(object, &symbol.name()),
        _ => None,
      });
    }
    Type::union(types)
  }

  /// The type of a member with a literal key. A number is no string for the index signature of a template literal type.
  fn keyed_member(&mut self, object: &Type, name: &Atom, key: &Type) -> Option<Type> {
    if let (Type::Object(scope), Type::Literal(value, _)) = (object.plain(), key)
      && value.is_number()
      && self.indexes(*scope).is_some_and(|indexes| !indexes.others.is_empty())
      && matches!(self.explicit_property(*scope, name), Property::Missing)
    {
      return self.indexed_type(object, key);
    }
    self.member(object, name)
  }

  /// The type of a property with any name of a kind.
  fn indexed_type(&mut self, object: &Type, key: &Type) -> Option<Type> {
    let mut types = vec![];
    for ty in object.members() {
      types.push(match ty.plain() {
        Type::Object(scope) => match self.index_type(*scope, key) {
          Property::Known(ty) => Some(ty),
          _ => None,
        },
        ty if ty.is_any() => Some(Type::Any),
        ty if *key == Type::Number => self.element(ty),
        _ => None,
      });
    }
    Type::union(types)
  }

  /// All names of the members of an object, if they are known. An array has more of them.
  pub(super) fn keys(&mut self, scope: usize) -> Option<Keys<'a>> {
    self.all_keys(scope).filter(|keys| keys.lists.is_empty())
  }

  /// All names of the members of an object, and the lists that it inherits from.
  pub(super) fn all_keys(&mut self, scope: usize) -> Option<Keys<'a>> {
    let mut keys = Keys::default();
    let object = scope;
    let mut scopes = vec![scope];
    let mut known = BTreeSet::new();
    let mut visited = HashSet::new();
    let mut order = Some(vec![]);
    let mut count = 0;
    while let Some(scope) = scopes.pop() {
      if !visited.insert(scope) {
        continue;
      }
      count += 1;
      self.read_enum(scope);
      self.read_computed(scope);
      if count == 1 && self.inference.instances.contains_key(&scope) {
        let prototype: Atom = "prototype".into();
        known.insert(prototype.clone());
        order.iter_mut().for_each(|order| order.push(prototype.clone()));
        keys.names.push(prototype);
      }
      let shape = self.inference.shapes.get(&scope)?;
      let is_static = shape.kind == Kind::Class && !shape.is_instance && !self.has_all_members(scope);
      if shape.is_list() && count > 1 && !shape.is_open {
        keys.lists.push(scope);
        continue;
      }
      if count > MAX_TYPES || shape.is_open || is_static || shape.is_list() {
        return None;
      }
      keys.has_private_names |= shape.has_private_names;
      if shape.order.len() == shape.names.len() {
        let names = shape
          .order
          .iter()
          .filter(|name| !known.contains(*name) && !shape.hidden.contains_key(*name));
        order.iter_mut().for_each(|order| order.extend(names.clone().cloned()));
      } else {
        order = None;
      }
      // The nearest declaration of a name counts.
      for name in shape.names.keys() {
        if !known.insert(name.clone()) {
          continue;
        }
        if shape.hidden.contains_key(name) {
          keys.hidden.push(name.clone());
          continue;
        }
        if let Some(kind) = shape.key_kinds.get(name) {
          keys.kinds.insert(name.clone(), *kind);
        }
        keys.names.push(name.clone());
      }
      if known.len() > MAX_TYPES {
        return None;
      }
      for index in (0..shape.bases.len()).rev() {
        scopes.push(self.base(scope, index)?);
      }
    }
    keys.names.sort();
    keys.order = order;
    keys.indexes = self.indexes(object)?;
    if !keys.lists.is_empty() {
      // Their elements are no members of the object itself.
      keys.indexes.numbers = None;
    }
    Some(keys)
  }

  /// `keyof T`.
  pub(super) fn keys_type(&mut self, ty: &Type) -> Option<Type> {
    let any_key = || Type::union([Some(Type::String), Some(Type::Number), Some(Type::Symbol)]);
    if ty.is_deferred() {
      return Some(Type::deferred(any_key(), None));
    }
    if self.collection_type(ty).is_some() {
      let scope = self.object_of(ty)?;
      return self.keys_type(&Type::Object(scope));
    }
    match ty.plain() {
      Type::Any => any_key(),
      Type::Wildcard => Some(Type::Wildcard),
      Type::Function(_) | Type::Method(..) | Type::NonPrimitive | Type::Unknown => Some(Type::never()),
      ty if ty.is_nullish() => Some(Type::never()),
      Type::Object(scope) => {
        if self.is_intersection(*scope) {
          let parts = self.parts(*scope);
          // A name can be a string in one part and a number in another one.
          let types: Vec<_> = parts
            .into_iter()
            .map(|part| self.keys_type(&Type::Object(part)))
            .collect();
          return Type::union(types);
        }
        self.read_enum(*scope);
        let shape = self.inference.shapes.get(scope)?;
        if shape.is_list() {
          return self.list_keys(*scope);
        }
        match shape.mapped.clone() {
          Some(MappedKeys::Known(keys)) => return Some(keys),
          Some(MappedKeys::Of(scope)) => return self.keys_type(&Type::Object(scope)),
          None => {}
        }
        let mut keys = self.all_keys(*scope)?;
        if self.inference.is_enum(*scope) {
          // The names of its numbers are no keys.
          keys.indexes.numbers = None;
        }
        let mut types: Vec<_> = keys.names.iter().map(|name| keys.ty(name)).collect();
        for scope in self.lineage(*scope) {
          let names = self.recent_members(scope).iter();
          let names = names.filter(|name| !name.starts_with('@'));
          types.extend(names.map(|name| Some(Type::Literal(Literal::String((*name).into()), Origin::Recent))));
        }
        types.extend(keys.indexes.keys());
        for list in keys.lists {
          types.push(self.list_keys(list));
        }
        Type::union(types)
      }
      Type::Union(types) => {
        // The members of a union have the names that all of them have.
        let mut common: Option<Type> = None;
        for ty in types.iter() {
          let keys = self.keys_type(ty)?;
          common = Some(match common {
            Some(known) => self.common_keys(known, keys)?,
            None => keys,
          });
        }
        common.or_else(any_key)
      }
      Type::Branded(primitive, scope) => {
        let types = [self.keys_type(primitive), self.keys_type(&Type::Object(*scope))];
        Type::union(types)
      }
      Type::Enum(_) => {
        let members = Type::from_members(self.expand(ty));
        if members.has(ty) {
          None
        } else {
          self.keys_type(&members)
        }
      }
      ty => {
        let scope = self.object_of(ty)?;
        self.keys_type(&Type::Object(scope))
      }
    }
  }

  /// The keys that two types have.
  fn common_keys(&mut self, first: Type, second: Type) -> Option<Type> {
    if first.members().len() * second.members().len() <= MAX_TYPES {
      return self.intersection([Some(first), Some(second)]);
    }
    let mut types = vec![];
    for (keys, others) in [(&first, &second), (&second, &first)] {
      for key in keys.members() {
        if others.has(key) || !key.is_recent() && self.is_assignable(key, others)? {
          types.push(Some(key.clone()));
        }
      }
    }
    Type::union(types)
  }

  /// `keyof` an array or a tuple, which also has the names of its methods.
  fn list_keys(&mut self, scope: usize) -> Option<Type> {
    let extra = match self.augmented_list(scope) {
      Some(array) => {
        let keys = self.all_keys(array)?;
        keys
          .names
          .iter()
          .map(|name| keys.ty(name))
          .chain(keys.indexes.keys())
          .collect()
      }
      None => vec![],
    };
    let shape = self.inference.shapes.get(&scope).filter(|shape| !shape.is_open)?;
    let methods = super::library::LIST_METHODS.iter().copied();
    let methods = methods.filter(|name| !shape.is_readonly || !super::library::is_mutating(name));
    let elements = shape.names.keys().cloned();
    let names = methods.chain(["length"]).map(Atom::from).chain(elements);
    let symbols = super::lists::SYMBOLS.map(|name| Type::Unique(UniqueSymbol::WellKnown(name.into())));
    let keys = names.map(|name| match super::library::is_recent(&name) {
      true => Type::Literal(Literal::String(name), Origin::Recent),
      false => Type::string(name),
    });
    let keys = keys.chain([Type::Number]).chain(symbols);
    Type::union(keys.map(Some).chain(extra))
  }

  /// The generic types of TypeScript itself.
  pub(super) fn utility_type(&mut self, name: &str, args: &[Option<Type>]) -> Option<Type> {
    self.inference.spend()?;
    if self.inference.open.is_active
      && matches!(
        name,
        "Awaited"
          | "Capitalize"
          | "ConstructorParameters"
          | "Exclude"
          | "Extract"
          | "FlatArray"
          | "InstanceType"
          | "Lowercase"
          | "Omit"
          | "Parameters"
          | "Partial"
          | "Pick"
          | "Readonly"
          | "Record"
          | "Required"
          | "ReturnType"
          | "Uncapitalize"
          | "Uppercase"
      )
      && args.iter().flatten().any(|ty| self.is_open(ty))
    {
      return None;
    }
    let is_wildcard = |index: usize| args.get(index) == Some(&Some(Type::Wildcard));
    let has_wildcard = match name {
      "Array" | "Map" | "ReadonlyArray" | "ReadonlyMap" | "ReadonlySet" | "Set" => false,
      "Exclude" | "Extract" | "Omit" => is_wildcard(0) || is_wildcard(1),
      "Pick" => is_wildcard(1),
      name => is_wildcard(0) && !super::library_declarations::is_declared(name),
    };
    if has_wildcard {
      return Some(Type::Wildcard);
    }
    let first = args.first().cloned().flatten();
    if let Some(ty) = first.as_ref().filter(|ty| ty.is_deferred())
      && !matches!(
        name,
        "Array" | "Map" | "ReadonlyArray" | "ReadonlyMap" | "ReadonlySet" | "Record" | "Set"
      )
      && !super::library_declarations::is_declared(name)
    {
      // `Exclude` can also keep the type itself.
      let limit = ty.limit();
      let mut args = args.to_vec();
      args[0].clone_from(&limit);
      let ty = if name == "Exclude" {
        limit
      } else {
        self.utility_type(name, &args)
      };
      return Some(Type::deferred(ty, None));
    }
    match name {
      "Array" | "ReadonlyArray" => Some(self.shape(Shape {
        is_readonly: name == "ReadonlyArray",
        ..Shape::array(first)
      })),
      "Awaited" => self.awaited_type(&first?),
      "Capitalize" | "Lowercase" | "Uncapitalize" | "Uppercase" => {
        let case = StringCase::new(name)?;
        let types = self.expand(&first?);
        if types.iter().any(|ty| matches!(ty, Type::Parameter(_))) {
          return None;
        }
        Type::union(types.iter().map(|ty| Some(case.apply(ty.plain()))))
      }
      "ConstructorParameters" => self.parameters_type(first, SignatureKind::Construct),
      "Exclude" | "Extract" => {
        let expected = args.get(1).cloned().flatten()?;
        let mut types = vec![];
        for ty in self.expand(&first?) {
          // Only the type argument decides, not the constraint.
          if ty.as_parameter().is_some() {
            return None;
          }
          // Nothing is left if the condition always holds, or never does.
          let is_always = matches!(expected, Type::Any | Type::Unknown);
          if ty.is_any() && (name == "Exclude" && is_always || name == "Extract" && expected.is_never()) {
            continue;
          }
          // Both results name nothing for a type such as a branded string.
          let is_selected = matches!(ty, Type::Any | Type::Other) || {
            let is_accepted = if self.inference.open.is_active {
              self.decided_condition(&ty, &expected)
            } else {
              self.is_assignable(&ty, &expected)
            };
            is_accepted? == (name == "Extract")
          };
          types.extend(is_selected.then_some(Some(ty)));
        }
        Type::union(types)
      }
      "FlatArray" => self.flat_array(&first?, &args.get(1).cloned().flatten()?),
      "InstanceType" => self.result_type(&first?, SignatureKind::Construct),
      "NoInfer" => Some(self.uninferred(first?)),
      // This is `T & {}`, which leaves `void`.
      "NonNullable" => {
        let mut types = vec![];
        for ty in first?.fix().members() {
          let object = Type::Object(self.empty_object());
          types.push(match ty {
            Type::Literal(Literal::Null | Literal::Undefined, _) => continue,
            Type::Literal(Literal::Void, _) => self.intersection([Some(ty.clone()), Some(object)]),
            Type::Unknown => Some(object),
            ty if self.inference.open.is_active && self.is_open(ty) => {
              self.intersection([Some(ty.clone()), Some(object)])
            }
            Type::Parameter(_) => self.non_nullish(ty),
            Type::Branded(primitive, scope) if self.is_empty_object(*scope) && !primitive.is_nullish() => {
              Some((**primitive).clone())
            }
            ty => Some(ty.clone()),
          });
        }
        Type::union(types)
      }
      "Omit" | "Partial" | "Pick" | "Readonly" | "Required" => {
        let mut object = first?;
        if let Some(WaitingValue::Uninferred(ty)) = self.waited_value(&object)
          && ty.as_parameter().is_none()
        {
          // The keys of `NoInfer<T[]>` are known, so that `Readonly<NoInfer<T[]>>` is the same as `Readonly<T[]>`.
          object = ty;
        }
        if matches!(object, Type::Global(_) | Type::Library(_)) || self.collection_type(&object).is_some() {
          object = Type::Object(self.object_of(&object)?);
        }
        let is_homomorphic = matches!(name, "Partial" | "Readonly" | "Required");
        if name == "Omit" || name == "Pick" {
          let selected = args.get(1).cloned().flatten();
          let selected = selected.filter(|ty| name == "Omit" || !ty.is_any())?;
          return self.picked_type(&object, &selected, name == "Pick");
        }
        let scope = match object.clone() {
          Type::Object(scope) => scope,
          // A function has no properties of its own.
          Type::Function(_) | Type::Method(..) => self.empty_object(),
          Type::Any if is_homomorphic => {
            let keys = self.keys_type(&Type::Any)?;
            return Some(self.shape(Shape {
              indexes: Indexes::of_strings(Field::Known(Some(Type::Any))),
              is_partial: name == "Partial",
              mapped: Some(MappedKeys::Known(keys)),
              ..Shape::object()
            }));
          }
          Type::Unknown if is_homomorphic => {
            return Some(self.shape(Shape {
              is_partial: name == "Partial",
              mapped: Some(MappedKeys::Known(Type::never())),
              ..Shape::object()
            }));
          }
          // These two apply to each member of a union, and leave primitive types alone.
          Type::Union(types) if is_homomorphic => {
            let types: Vec<_> = types
              .iter()
              .map(|ty| self.utility_with_origin(&name.into(), vec![Some(ty.clone())]))
              .collect();
            return Type::union(types);
          }
          ty @ (Type::BigInt
          | Type::Enum(_)
          | Type::Literal(..)
          | Type::NonPrimitive
          | Type::Number
          | Type::String
          | Type::Symbol
          | Type::Template(_)
          | Type::Unique(_))
            if is_homomorphic =>
          {
            return Some(ty);
          }
          Type::Branded(primitive, scope) => self.branded_object(&primitive, scope)?,
          ty => self.object_of(&ty)?,
        };
        let is_optional = match name {
          "Partial" => Some(true),
          "Required" => Some(false),
          _ => None,
        };
        let shape = self.inference.shapes.get(&scope)?;
        if shape.is_list() && shape.is_open {
          let shape = Shape {
            is_readonly: shape.is_readonly || name == "Readonly",
            ..shape.clone()
          };
          return Some(self.shape(shape));
        }
        if shape.is_list() {
          let is_readonly = (name == "Readonly").then_some(true);
          return self.changed_list(scope, is_optional, is_readonly, |_, _, ty| ty);
        }
        let Some(keys) = self.keys(scope) else {
          let is_same = name == "Readonly" && !self.has_unmapped_members(&object);
          return is_same.then_some(object);
        };
        let names: Vec<_> = keys.mapped_names().cloned().collect();
        let mut optionals = BTreeSet::new();
        for name in &names {
          if is_optional.unwrap_or_else(|| self.is_optional(scope, name)) {
            optionals.insert(name.clone());
          }
        }
        let names = names.into_iter().map(|key| {
          let field = Field::Property(scope, key.clone(), is_optional);
          (key, field)
        });
        let mut indexes = keys.indexes;
        if name == "Partial" {
          indexes = indexes.map(|index| Field::Known(Type::optional(self.declaration(|symbols| symbols.field(index)))));
        }
        let shape = Shape {
          optionals,
          indexes,
          is_partial: name == "Partial",
          mapped: Some(MappedKeys::Of(scope)),
          key_kinds: keys.kinds,
          names: names.collect(),
          order: keys.order.unwrap_or_default(),
          ..Shape::object()
        };
        Some(self.shape(shape))
      }
      "Parameters" => self.parameters_type(first, SignatureKind::Call),
      "PropertyKey" => Type::union([Some(Type::String), Some(Type::Number), Some(Type::Symbol)]),
      "Record" => {
        let value = args.get(1).cloned().flatten();
        let keys = first?;
        let mut shape = Shape {
          mapped: Some(MappedKeys::Known(keys.clone())),
          ..Shape::object()
        };
        for key in self.expand(&keys) {
          shape.insert_key(&key, Field::Known(value.clone()))?;
        }
        Some(self.shape(shape))
      }
      "ReturnType" => self.result_type(&first?, SignatureKind::Call),
      "Map" | "ReadonlyMap" => {
        let map = self.map_type(first, args.get(1).cloned().flatten());
        self.with_readonly(map, name == "ReadonlyMap")
      }
      "ReadonlySet" | "Set" => {
        let set = self.shape(Shape::set(first));
        self.with_readonly(set, name == "ReadonlySet")
      }
      name => self.library_type(&name.into(), args),
    }
  }

  /// The type of a value after `await`. Only an object with a method `then` changes it.
  pub(super) fn awaited_type(&mut self, ty: &Type) -> Option<Type> {
    let mut types = vec![];
    for ty in ty.members() {
      types.push(match ty {
        Type::Library(library) if matches!(&*library.name, "Promise" | "PromiseLike") => {
          let result = library.args.first()?.as_ref()?;
          self.nested(|symbols| symbols.awaited_type(result))
        }
        // After a guard, a type parameter can be `T & {}`.
        Type::Branded(plain, _) if plain.as_parameter().is_some() => {
          Some(self.waiting_value(WaitingValue::Awaited(ty.clone())))
        }
        Type::Branded(..) | Type::Function(_) | Type::Global(_) | Type::Library(_) | Type::Object(_) => {
          let scope = match ty {
            Type::Branded(_, scope) => *scope,
            ty => self.object_of(ty)?,
          };
          let then: Atom = "then".into();
          match self.find_property(scope, &then) {
            Property::Known(then) if then.is_never() => Some(then),
            // This does not surely have the method.
            Property::Known(_) if self.is_optional(scope, &then) => Some(ty.clone()),
            Property::Known(then) if then.is_any() => Some(Type::never()),
            Property::Known(then) => match self.signatures_of(&then, SignatureKind::Call)?.last() {
              Some(function) if self.has_empty_alternative(*function)? => Some(ty.clone()),
              Some(function) => self.result_of_then(*function),
              None => Some(ty.clone()),
            },
            Property::Missing => Some(ty.clone()),
            Property::Unknown => None,
          }
        }
        Type::Parameter(_) | Type::Limited(..) => Some(self.waiting_value(WaitingValue::Awaited(ty.clone()))),
        ty if let Some(WaitingValue::Awaited(_)) = self.waited_value(ty) => Some(ty.clone()),
        Type::Waiting(_) => Some(self.waiting_value(WaitingValue::Awaited(ty.clone()))),
        Type::Opaque(_) | Type::Other => None,
        ty => Some(ty.clone()),
      });
    }
    Type::union(types)
  }

  /// The type of the promise that an async function returns. TypeScript leaves a type parameter there as it is.
  pub(super) fn awaited_result(&mut self, ty: &Type) -> Option<Type> {
    let types: Vec<_> = ty
      .members()
      .iter()
      .map(|ty| match ty {
        ty if ty.as_parameter().is_some() => Some(ty.clone()),
        // The value of `await v` with a type parameter for `v` has the type of `v` again.
        ty if let Some(WaitingValue::Awaited(ty)) = self.waited_value(ty) => Some(ty),
        Type::Library(library) if matches!(library.name.as_str(), "Promise" | "PromiseLike") => {
          let result = library.args.first()?.as_ref()?;
          self.nested(|symbols| symbols.awaited_result(result))
        }
        ty => self.awaited_type(ty),
      })
      .collect();
    Type::union(types)
  }

  /// The type of the value that a method `then` gives to its first argument. A part of its type that is no function adds
  /// nothing.
  fn result_of_then(&mut self, function: usize) -> Option<Type> {
    let Some(callbacks) = self.first_argument(function)? else {
      return Some(Type::never());
    };
    let mut types = vec![];
    for callback in self.expand(&callbacks) {
      if callback == Type::Unknown {
        continue;
      }
      let Some(function) = self.signatures_of(&callback, SignatureKind::Call)?.last().copied() else {
        continue;
      };
      types.push(match self.first_argument(function)? {
        Some(result) => self.nested(|symbols| symbols.awaited_type(&result)),
        None => Some(Type::Unknown),
      });
    }
    Type::union(types)
  }

  /// The type `Pick<T, K>` for an object, or `Omit<T, K>`.
  fn picked_type(&mut self, object: &Type, selected: &Type, is_picked: bool) -> Option<Type> {
    let scope = match object {
      Type::Branded(..) if is_picked => None,
      Type::Any | Type::Unknown | Type::Union(_) | Type::Wildcard => None,
      // No object can have all of these types, so this is `never`.
      Type::Object(scope)
        if let parts = self.parts(*scope)
          && self.has_conflict(&parts) == Some(true) =>
      {
        return self.picked_type(&Type::never(), selected, is_picked);
      }
      Type::Branded(primitive, scope) if !is_picked => Some(self.branded_object(primitive, *scope)?),
      Type::Object(scope) => Some(*scope),
      // A function has no properties of its own.
      Type::Function(_) | Type::Method(..) => Some(self.empty_object()),
      object => Some(self.object_of(object)?),
    };
    let object = scope.map_or_else(|| object.clone(), Type::Object);
    let keys = if is_picked {
      self.expand(selected)
    } else {
      let all = self.keys_type(&object)?;
      self.keys_without(&all, selected)?
    };
    if keys.len() > MAX_TYPES {
      return None;
    }
    let mut shape = Shape {
      mapped: Some(MappedKeys::Known(Type::from_members(keys.clone()))),
      ..Shape::object()
    };
    for key in keys {
      let name = match &key {
        Type::Literal(value, _) => Some(value.name()?),
        Type::Number | Type::String | Type::Symbol | Type::Template(_) => None,
        Type::Unique(symbol) => Some(symbol.name()),
        _ => return None,
      };
      let field = match (scope, name) {
        (Some(scope), Some(name)) => Field::Property(scope, name, None),
        (Some(_), None) => Field::Known(self.indexed_type(&object, &key)),
        (None, _) => Field::Known(self.accessed_type(&object, &key)),
      };
      if let Some(name) = shape.insert_key(&key, field)?
        && self.has_optional_member(&object, &name)
      {
        shape.optionals.insert(name);
      }
    }
    Some(self.shape(shape))
  }

  /// The keys that are not excluded.
  fn keys_without(&mut self, all: &Type, excluded: &Type) -> Option<Vec<Type>> {
    let mut keys = vec![];
    for key in self.expand(all) {
      if key.is_any() && !excluded.is_any() {
        keys.push(Type::String);
      } else if key.is_recent() {
        keys.extend((!excluded.has(&key)).then_some(key));
      } else if !self.is_assignable(&key, excluded)? {
        keys.push(key);
      }
    }
    Some(keys)
  }

  /// `Omit<T & { a: 1 }, "a">` for a type argument that excludes the other type. TypeScript already has `keyof T | "a"` for the
  /// keys before it knows `T`. So these are the keys of both types, although no value has the object. The inner result is the
  /// type, and there is no outer one if this is not such a type.
  #[allow(clippy::option_option)]
  fn omission_of_parts(
    &mut self,
    block: usize,
    reference: &'a TsTypeRef,
    args: &[Option<Type>],
  ) -> Option<Option<Type>> {
    let id = reference.type_name.as_ident()?;
    let object = reference.type_params.as_ref()?.params.first()?;
    let TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(parts)) =
      without_parens(object)
    else {
      return None;
    };
    let [Some(object), Some(excluded)] = args else {
      return None;
    };
    let has_conflict = match object {
      Type::Object(scope) => {
        let scopes = self.parts(*scope);
        self.has_conflict(&scopes) == Some(true)
      }
      object => object.is_never(),
    };
    if id.sym != "Omit"
      || !has_conflict
      || !self.is_unresolved(id)
      || !self.is_global_type(block, &id.sym)
      || self.argument_types_in(block, parts).is_empty()
    {
      return None;
    }
    let mut keys = vec![];
    for part in &parts.types {
      let keys_of_part = self.type_of(block, part).and_then(|ty| self.keys_type(&ty));
      let Some(all) = keys_of_part else { return Some(None) };
      let Some(others) = self.keys_without(&all, excluded) else {
        return Some(None);
      };
      keys.extend(others.into_iter().map(Some));
    }
    let Some(keys) = Type::union(keys) else {
      return Some(None);
    };
    let ty = self.picked_type(&Type::never(), &keys, true);
    Some(ty.and_then(|ty| self.with_utility_origin(&id.sym, args.to_vec(), ty)))
  }

  /// The object with the members of a primitive type and the ones that it has in addition, e.g. for `string & { a: 1 }`.
  fn branded_object(&mut self, primitive: &Type, scope: usize) -> Option<usize> {
    if primitive.as_parameter().is_some() || primitive.is_nullish() {
      return None;
    }
    let primitive = Type::Object(self.object_of(primitive)?);
    match self.intersection([Some(primitive), Some(Type::Object(scope))])? {
      Type::Object(scope) => Some(scope),
      _ => None,
    }
  }

  /// Whether a member of an object is optional. The one of a union is optional if any of its types has it like that.
  fn has_optional_member(&mut self, object: &Type, name: &Atom) -> bool {
    object.members().iter().any(|ty| {
      let scope = self.object_of(ty);
      scope.is_some_and(|scope| self.is_optional(scope, name))
    })
  }

  /// Whether an object has something that a mapped type leaves out: signatures and members that not all code can use. The
  /// new type also has no parts any more, unless one of them is an array.
  fn has_unmapped_members(&mut self, ty: &Type) -> bool {
    ty.members().iter().any(|ty| {
      let Type::Object(scope) = ty.plain() else {
        return false;
      };
      if self.is_intersection(*scope) && self.lists_of(*scope).is_empty() {
        return true;
      }
      self.lineage(*scope).into_iter().any(|scope| {
        let shape = self.inference.shapes.get(&scope);
        let has_hidden = |shape: &Shape| shape.has_private_names || !shape.hidden.is_empty();
        self.inference.is_callable(scope) || shape.is_some_and(has_hidden)
      })
    })
  }

  /// A value of an intersection has all of its types.
  pub(super) fn intersection(&mut self, types: impl IntoIterator<Item = Option<Type>>) -> Option<Type> {
    let types = types.into_iter().collect::<Option<Vec<_>>>()?;
    if self.inference.open.is_active && types.iter().any(|ty| self.is_open(ty)) {
      return self.open_intersection(types);
    }
    if types.iter().any(Type::is_deferred) {
      let limits: Vec<_> = types.iter().map(Type::limit).collect();
      let limit = self.intersection(limits);
      return Some(Type::deferred(limit, None));
    }
    let alternatives = self.alternatives(&types)?;
    let is_checked = |ty: &Type| matches!(ty, Type::Opaque(ty) if ty.is_unit());
    let is_opaque = types.iter().any(is_checked);
    // The literal type of an expression stays if another type limits it.
    let mut parts = types.iter().filter(|ty| !matches!(ty, Type::Unknown));
    let first = parts.next();
    let is_limited = parts.any(|ty| first.is_some_and(|first| !first.is_same(ty)));
    // Only a direct intersection such as string & {} keeps the empty object alongside the primitive. Distribution reduces it in each alternative.
    let preserve_empty = types.len() == 2 && types.iter().all(|ty| !matches!(ty, Type::Union(_) | Type::Branded(..)));
    let types: Vec<_> = alternatives
      .into_iter()
      .map(|parts| self.combine(parts, preserve_empty))
      .collect();
    Type::union(types).map(|ty| {
      let ty = if is_limited { ty.fix() } else { ty };
      if is_opaque && ty.is_unit() {
        Type::Opaque(ty.into())
      } else {
        ty
      }
    })
  }

  /// An intersection of unions is a union of intersections. The result has the different parts of each of them. It is
  /// empty if the types exclude each other, no matter what the properties of objects say.
  fn alternatives(&mut self, types: &[Type]) -> Option<Vec<Vec<Type>>> {
    if types.iter().any(Type::is_never) {
      return Some(vec![]);
    }
    if types.iter().any(Type::is_any) {
      // Other single types that exclude each other come first, but not the ones in a union.
      let mut parts = vec![];
      for ty in types.iter().filter(|ty| !ty.is_any() && ty.members().len() == 1) {
        if !self.add_part(&mut parts, ty)? {
          return Some(vec![]);
        }
      }
      // The union `boolean` counts as one type here.
      let values = [true, false].map(|value| Type::fixed(Literal::Boolean(value)));
      let is_other = |part: &Type| values.iter().all(|value| part.is_disjoint(value));
      if types.iter().any(|ty| ty.is_same(&Type::boolean())) && parts.iter().any(is_other) {
        return Some(vec![]);
      }
      return Some(vec![vec![Type::Any]]);
    }
    let mut alternatives = vec![vec![]];
    for ty in types {
      let members = self.expand(ty);
      if alternatives.len() * members.len() > MAX_TYPES {
        return None;
      }
      let mut combined = vec![];
      for parts in alternatives {
        for member in &members {
          let mut parts = parts.clone();
          if self.add_part(&mut parts, member)? {
            combined.push(parts);
          }
        }
      }
      alternatives = combined;
    }
    Some(alternatives)
  }

  /// Add a type to the parts of an intersection. Without a common value, the result is false.
  fn add_part(&mut self, parts: &mut Vec<Type>, ty: &Type) -> Option<bool> {
    let types = match ty.plain() {
      Type::Branded(primitive, scope) => {
        let objects = self.parts(*scope).into_iter().map(Type::Object);
        std::iter::once((**primitive).clone()).chain(objects).collect()
      }
      Type::Object(scope) => {
        let is_nonprimitive = |shape: &Shape| shape.is_nonprimitive;
        let object = self.inference.shapes.get(scope).is_some_and(is_nonprimitive);
        let object = object.then_some(Type::NonPrimitive).into_iter();
        object.chain(self.parts(*scope).into_iter().map(Type::Object)).collect()
      }
      Type::Unknown => vec![],
      ty => vec![ty.clone()],
    };
    for ty in types {
      if let Some(part) = parts.iter_mut().find(|part| part.is_same(&ty)) {
        if ty.is_recent() {
          *part = ty;
        }
        continue;
      }
      if parts.iter().any(|part| part.is_disjoint(&ty)) {
        return Some(false);
      }
      if !parts.is_empty() {
        self.inference.spend()?;
      }
      parts.push(ty);
    }
    Some(true)
  }

  /// The type of all values that have several different types.
  fn combine(&mut self, mut parts: Vec<Type>, preserve_empty: bool) -> Option<Type> {
    // `string & "x"` is `"x"`, and `object & {}` is `{}`.
    let is_primitive = |ty: &Type| {
      matches!(
        ty,
        Type::BigInt
          | Type::Literal(..)
          | Type::Number
          | Type::String
          | Type::Symbol
          | Type::Template(_)
          | Type::Unique(_)
      )
    };
    if let [first, second] = parts.as_slice()
      && let Some(known) = self.limited_parameter(first, second)
    {
      return known;
    }
    let has_number = parts.contains(&Type::Number);
    if let Some(Type::Literal(Literal::String(text), _)) = parts.iter().find(|ty| ty.is_unit()) {
      // `"a" & `${string}`` is `"a"`, and the other strings have no common value with the template.
      let text = (vec![text.clone()], vec![]);
      let results = parts.iter().filter_map(|ty| match ty {
        Type::Template(template) => Some(is_part_of(&text, template)),
        _ => None,
      });
      match super::relations::all(results.collect::<Vec<_>>()) {
        Some(true) => parts.retain(|ty| !matches!(ty, Type::Template(_))),
        Some(false) => return Some(Type::never()),
        None => return None,
      }
    }
    if parts.iter().any(Type::is_unit) {
      parts.retain(|ty| !matches!(ty, Type::BigInt | Type::Number | Type::String | Type::Symbol));
    }
    if parts.iter().any(|ty| matches!(ty, Type::Template(_))) {
      parts.retain(|ty| *ty != Type::String);
    }
    // `{ a: 1 } & {}` is `{ a: 1 }`, and `object & {}` is `object`.
    // An empty interface has a name, so it stays.
    let is_anonymous = |scope: &usize| {
      let shape = self.inference.shapes.get(scope);
      shape.is_some_and(|shape| !shape.is_instance && !shape.is_interface)
    };
    let is_removable =
      |ty: &Type| matches!(ty, Type::Object(scope) if self.is_empty_object(*scope) && is_anonymous(scope));
    let is_object = |ty: &Type| {
      matches!(
        ty,
        Type::Function(_)
          | Type::Global(_)
          | Type::Library(_)
          | Type::Method(..)
          | Type::NonPrimitive
          | Type::Object(_)
      )
    };
    if parts.iter().any(|ty| is_object(ty) && !is_removable(ty)) {
      parts.retain(|ty| !is_removable(ty));
    }
    let is_nonprimitive = parts.len() > 1 && parts.contains(&Type::NonPrimitive);
    if is_nonprimitive {
      parts.retain(|ty| *ty != Type::NonPrimitive);
    }
    let undefined = Type::fixed(Literal::Undefined);
    if parts.iter().any(|ty| ty.is_same(&undefined)) {
      // `void & undefined` is `undefined`.
      parts.retain(|ty| !ty.is_undefined() || ty.is_same(&undefined));
    }
    if parts.len() < 2 && !is_nonprimitive {
      return Some(parts.pop().unwrap_or(Type::Unknown));
    }
    let is_number = |ty: &Type| matches!(ty, Type::Literal(Literal::Computed(_), _));
    if has_number && parts.iter().any(is_number) {
      // TypeScript keeps both types, so that the result is any member of an enum.
      return None;
    }
    if let Some(position) = parts.iter().position(|ty| matches!(ty, Type::Parameter(_)))
      && parts.iter().filter(|ty| is_removable(ty)).count() + 1 == parts.len()
    {
      // `T & {}` is each argument for the type parameter without `null` and `undefined`.
      let parameter = parts.remove(position);
      return Some(Type::Branded(parameter.into(), self.empty_object()));
    }
    if parts.iter().any(|ty| {
      matches!(
        ty,
        Type::Branded(..) | Type::Enum(_) | Type::Other | Type::Parameter(_) | Type::Waiting(_)
      )
    }) {
      return None;
    }
    // A function is an object with a signature, and the library declares the members of its types.
    for ty in &mut parts {
      let is_declared = matches!(
        ty,
        Type::Function(_) | Type::Global(_) | Type::Library(_) | Type::Method(..)
      );
      if is_declared || self.collection_type(ty).is_some() {
        *ty = Type::Object(self.object_of(ty)?);
      }
    }
    let objects: Vec<_> = parts
      .iter()
      .filter_map(|ty| match ty {
        Type::Object(scope) => Some(*scope),
        _ => None,
      })
      .collect();
    // A primitive value has the members of its interface, e.g. the ones of `String`.
    let mut compared = objects.clone();
    if objects.iter().any(|scope| !self.is_empty_object(*scope)) {
      let mut primitives = parts.iter().filter(|ty| is_primitive(ty) && !ty.is_nullish());
      if let Some(ty) = primitives.next() {
        compared.push(self.object_of(ty)?);
      }
    }
    if self.has_conflict(&compared)? {
      return Some(Type::never());
    }
    if let Some(ty) = parts.iter().find(|ty| is_primitive(ty)) {
      return Some(match ty {
        // The members of a function are not all known.
        _ if objects.len() + 1 < parts.len() => {
          let shape = Shape {
            is_open: true,
            ..Default::default()
          };
          let scope = self.new_scope();
          self.inference.shapes.insert(scope, shape);
          Type::Branded(ty.clone().into(), scope)
        }
        _ if !objects.iter().all(|scope| self.is_empty_object(*scope)) => {
          Type::Branded(ty.clone().into(), self.intersected_object(objects, false))
        }
        // Not even `{}` has the value of `void`.
        Type::Literal(Literal::Void, _) => Type::Branded(ty.clone().into(), self.empty_object()),
        // `string & {}` stays next to a literal type in a union.
        Type::BigInt | Type::Number | Type::String if preserve_empty => {
          Type::Branded(ty.clone().into(), self.empty_object())
        }
        ty => ty.clone(),
      });
    }
    if objects.len() < parts.len() {
      return None;
    }
    if !is_nonprimitive && objects.iter().all(|scope| self.is_empty_object(*scope)) {
      return Some(Type::Object(self.empty_object()));
    }
    Some(Type::Object(self.intersected_object(objects, is_nonprimitive)))
  }

  /// A type parameter together with `{}`, `object` or a primitive type is the type parameter itself if its constraint already
  /// says so, e.g. `T & {}` for `T extends object`. The outer option is none for other types.
  fn limited_parameter(&mut self, first: &Type, second: &Type) -> Option<Option<Type>> {
    let (parameter, limit) = match (first, second) {
      (Type::Parameter(_), limit) => (first, limit),
      (limit, Type::Parameter(_)) => (second, limit),
      _ => return None,
    };
    let is_simple = |symbols: &Self, ty: &Type| match ty {
      Type::BigInt
      | Type::Enum(_)
      | Type::Literal(..)
      | Type::NonPrimitive
      | Type::Number
      | Type::String
      | Type::Symbol
      | Type::Unique(_) => true,
      Type::Object(scope) => {
        let shape = symbols.inference.shapes.get(scope);
        symbols.is_empty_object(*scope) && shape.is_some_and(|shape| !shape.is_instance && !shape.is_interface)
      }
      _ => false,
    };
    if !is_simple(self, limit) {
      return None;
    }
    let constraint = self.constraint_or_unknown(parameter.as_parameter()?)?;
    if !constraint.members().iter().all(|ty| is_simple(self, ty)) {
      return None;
    }
    match self.is_related(Relation::StrictSubtype, &constraint, limit) {
      Some(true) => return Some(Some(parameter.clone())),
      Some(false) => {}
      None => return Some(None),
    }
    for ty in constraint.members() {
      if self.is_related(Relation::StrictSubtype, ty, limit) != Some(false) {
        return None;
      }
    }
    match self.is_related(Relation::StrictSubtype, limit, &constraint) {
      Some(false) => Some(Some(Type::never())),
      _ => None,
    }
  }

  fn intersected_object(&mut self, objects: Vec<usize>, is_nonprimitive: bool) -> usize {
    if let [object] = objects.as_slice()
      && !is_nonprimitive
    {
      return *object;
    }
    let shape = Shape {
      bases: objects.into_iter().map(|part| (0, Base::Object(part))).collect(),
      is_nonprimitive,
      kind: Kind::Intersection,
      ..Default::default()
    };
    let scope = self.new_scope();
    self.inference.shapes.insert(scope, shape);
    scope
  }

  /// Whether objects have a property without a common value, so that no object can be all of them. As in TypeScript,
  /// one of its types must be literal, and none can be `never` already.
  pub(super) fn has_conflict(&mut self, objects: &[usize]) -> Option<bool> {
    let lineages: Vec<_> = objects.iter().map(|scope| self.lineage(*scope)).collect();
    let shapes = &self.inference.shapes;
    let shapes_of = |scopes: &Vec<usize>| scopes.iter().filter_map(|scope| shapes.get(scope)).collect();
    let mut groups: Vec<Vec<&Shape>> = lineages.iter().map(shapes_of).collect();
    // The names of the largest object are only looked up.
    let count = |shapes: &Vec<&Shape>| shapes.iter().map(|shape| shape.names.len()).sum::<usize>();
    groups.sort_by_key(count);
    let Some(largest) = groups.pop() else {
      return Some(false);
    };
    let mut work = groups.iter().map(count).sum::<usize>();
    if work > MAX_TYPES * MAX_TYPES {
      return None;
    }
    let mut names: BTreeMap<&Atom, usize> = BTreeMap::new();
    for shapes in &groups {
      let own_names: BTreeSet<_> = shapes.iter().flat_map(|shape| shape.names.keys()).collect();
      own_names
        .into_iter()
        .for_each(|name| *names.entry(name).or_default() += 1);
    }
    // An array also has the names of its methods.
    let has_list = groups.iter().flatten().chain(&largest).any(|shape| shape.is_list());
    let symbols = super::lists::SYMBOLS.map(|name| UniqueSymbol::WellKnown(name.into()).name());
    let is_built_in = |name: &Atom| {
      has_list && (name == "length" || super::library::is_method(Kind::Array, name) || symbols.contains(name))
    };
    names.retain(|name, count| {
      *count > 1 || largest.iter().any(|shape| shape.names.contains_key(*name)) || is_built_in(name)
    });
    for name in largest.iter().flat_map(|shape| shape.names.keys()) {
      if is_built_in(name) {
        names.insert(name, 1);
      }
    }
    work += names.len() * objects.len();
    let mut names: Vec<Atom> = names.into_keys().cloned().collect();
    // Tuples can also differ in their lengths, which are no names of their own.
    let mut shapes = groups.iter().flatten().chain(&largest);
    if shapes.any(|shape| shape.kind == Kind::Tuple) {
      names.push("length".into());
    }
    for _ in 0..work / MAX_TYPES {
      self.inference.spend()?;
    }
    for name in names {
      if self.has_private_conflict(objects, &name) {
        return Some(true);
      }
      let mut types = vec![];
      // Only newer libraries have some of the methods.
      let mut is_known = !(is_built_in(&name) && super::library::is_recent(&name));
      for object in objects {
        match self.explicit_property(*object, &name) {
          Property::Known(ty) => types.push(ty),
          Property::Missing => {}
          Property::Unknown => is_known = false,
        }
      }
      let is_generic = |ty: &Type| ty.members().iter().any(|ty| matches!(ty, Type::Parameter(_)));
      if types.iter().any(|ty| ty.is_never() || is_generic(ty)) || !types.iter().any(Type::is_literal) {
        continue;
      }
      if !is_known {
        return None;
      }
      if self.alternatives(&types)?.is_empty() {
        return Some(true);
      }
    }
    Some(false)
  }

  /// An object and everything that it inherits from, as far as it is known.
  pub(super) fn lineage(&mut self, object: usize) -> Vec<usize> {
    let mut scopes = vec![object];
    let mut next = 0;
    while let Some(scope) = scopes.get(next).copied() {
      next += 1;
      self.read_computed(scope);
      let count = self.inference.shapes.get(&scope).map_or(0, |shape| shape.bases.len());
      for index in 0..count.min(MAX_TYPES - scopes.len().min(MAX_TYPES)) {
        if let Some(base) = self.base(scope, index)
          && !scopes.contains(&base)
        {
          scopes.push(base);
        }
      }
    }
    scopes
  }

  /// Whether an object can have no property with this name, although its type does.
  pub(super) fn is_optional(&mut self, scope: usize, name: &Atom) -> bool {
    let mut is_optional = false;
    for part in self.parts(scope) {
      let scopes = self.lineage(part);
      let mut shapes = scopes.iter().filter_map(|scope| self.inference.shapes.get(scope));
      if let Some(shape) = shapes.find(|shape| shape.names.contains_key(name)) {
        if !shape.is_optional(name) {
          return false;
        }
        is_optional = true;
      }
    }
    is_optional
  }

  /// The type `{}`.
  pub(super) fn empty_object(&mut self) -> usize {
    if let Some(scope) = self.inference.empty_object {
      return scope;
    }
    let scope = self.new_scope();
    self.inference.shapes.insert(scope, Shape::object());
    self.inference.empty_object = Some(scope);
    scope
  }

  /// `{}`, which all values except null and undefined have.
  pub(super) fn is_empty_object(&self, scope: usize) -> bool {
    self.inference.shapes.get(&scope).is_some_and(|shape| {
      shape.kind == Kind::Object
        && self.inference.signatures(scope).is_empty()
        && !shape.is_open
        && shape.mapped.is_none()
        && shape.calls.is_empty()
        && shape.constructs.is_empty()
        && shape.indexes.is_empty()
        && shape.names.is_empty()
        && shape.computed.is_empty()
        && shape.bases.is_empty()
    })
  }
}

/// The object whose properties tell which ones of a mapped type are optional.
#[derive(Clone, Copy)]
enum Original {
  /// The type is `any`.
  Any,
  /// The keys are the ones of the object, in their order.
  Keys(usize),
  /// The keys have no known order.
  Modifiers(usize),
  None,
}

/// The keys that get the same name in a mapped type.
struct MappedSource {
  keys: Vec<Option<Type>>,
  /// The scope with the first key.
  scope: usize,
  /// Whether the property with the first key is optional.
  was_optional: bool,
}

impl Original {
  fn scope(self) -> Option<usize> {
    match self {
      Self::Keys(scope) | Self::Modifiers(scope) => Some(scope),
      Self::Any | Self::None => None,
    }
  }
}

/// The keys of a mapped type for the new names of a key. `keyof` an index signature for strings also has the numbers.
fn renamed_keys(names: &Type) -> Option<Type> {
  if *names == Type::String {
    return Type::union([Some(Type::String), Some(Type::Number)]);
  }
  Some(names.clone())
}

pub(super) fn without_parens(mut ty: &TsType) -> &TsType {
  while let TsType::TsParenthesizedType(inner) = ty {
    ty = &inner.type_ann;
  }
  ty
}

/// The type `T` of `keyof T`.
pub(super) fn key_operand(ty: &TsType) -> Option<&TsType> {
  match without_parens(ty) {
    TsType::TsTypeOperator(TsTypeOperator {
      op: TsTypeOperatorOp::KeyOf,
      type_ann,
      ..
    }) => Some(type_ann),
    _ => None,
  }
}

/// The name of a type without arguments, which can be the one of a type parameter.
pub(super) fn type_name(ty: &TsType) -> Option<Id> {
  match without_parens(ty) {
    TsType::TsTypeRef(TsTypeRef {
      type_name: TsEntityName::Ident(id),
      type_params: None,
      ..
    }) => Some(id.to_id()),
    _ => None,
  }
}

/// Whether a type uses the name of a type parameter.
fn mentions(ty: &TsType, id: &Id) -> bool {
  struct Mentions<'a> {
    found: bool,
    id: &'a Id,
  }

  impl Visit for Mentions<'_> {
    fn visit_ident(&mut self, id: &Ident) {
      self.found |= id.to_id() == *self.id;
    }
  }

  let mut mentions = Mentions { found: false, id };
  ty.visit_with(&mut mentions);
  mentions.found
}

/// The index of the type parameter `T` in an alias of a mapped type for `keyof T`.
fn homomorphic_param(decl: &TsTypeAliasDecl) -> Option<usize> {
  let TsType::TsMappedType(mapped) = without_parens(&decl.type_ann) else {
    return None;
  };
  let name = type_name(key_operand(mapped.type_param.constraint.as_deref()?)?)?;
  let mut params = decl.type_params.iter().flat_map(|params| &params.params);
  params.position(|param| param.name.to_id() == name)
}

/// Whether an alias has one type parameter and stands for an object with the same properties, e.g.
/// `{ readonly [K in keyof T]?: T[K] }`. Its argument is enough to compare two of them.
fn is_copy(decl: &TsTypeAliasDecl) -> bool {
  let params = decl.type_params.as_deref().map(|params| params.params.as_slice());
  let (Some([param]), TsType::TsMappedType(mapped)) = (params, without_parens(&decl.type_ann)) else {
    return false;
  };
  let is_param = |ty: &TsType, param: &Ident| type_name(ty) == Some(param.to_id());
  let has_values = match mapped.type_ann.as_deref().map(without_parens) {
    Some(TsType::TsIndexedAccessType(access)) => {
      is_param(&access.obj_type, &param.name) && is_param(&access.index_type, &mapped.type_param.name)
    }
    _ => false,
  };
  has_values
    && mapped.name_type.is_none()
    && mapped.optional != Some(TruePlusMinus::Minus)
    && homomorphic_param(decl).is_some()
}

/// Whether a type has no part that depends on more than the types in it, such as a condition or the names of an object.
fn is_plain(ty: &TsType) -> bool {
  struct Dependencies(bool);

  impl Visit for Dependencies {
    fn visit_ts_conditional_type(&mut self, _: &TsConditionalType) {
      self.0 = true;
    }

    fn visit_ts_mapped_type(&mut self, _: &TsMappedType) {
      self.0 = true;
    }

    fn visit_ts_type_operator(&mut self, operator: &TsTypeOperator) {
      self.0 |= operator.op == TsTypeOperatorOp::KeyOf;
      operator.visit_children_with(self);
    }

    fn visit_ts_type_ref(&mut self, reference: &TsTypeRef) {
      self.0 |= reference.type_params.is_some();
    }
  }

  let mut dependencies = Dependencies(false);
  ty.visit_with(&mut dependencies);
  !dependencies.0
}

/// An element of a tuple type. `[T?]` and `[a?: T]` are optional, `[...T[]]` and `[...a: T[]]` stand for any number of them.
pub(super) struct TupleElement<'a> {
  pub is_optional: bool,
  pub is_rest: bool,
  pub ty: &'a TsType,
}

impl<'a> TupleElement<'a> {
  fn is_plain(&self) -> bool {
    !self.is_optional && !self.is_rest
  }

  pub fn new(element: &'a TsTupleElement) -> Self {
    let (is_optional, is_rest) = match &element.label {
      Some(Pat::Ident(label)) => (label.optional, false),
      label => (false, matches!(label, Some(Pat::Rest(_)))),
    };
    match &*element.ty {
      TsType::TsOptionalType(ty) => Self {
        is_optional: true,
        is_rest,
        ty: &ty.type_ann,
      },
      TsType::TsRestType(ty) => Self {
        is_optional,
        is_rest: true,
        ty: &ty.type_ann,
      },
      ty => Self {
        is_optional,
        is_rest,
        ty,
      },
    }
  }
}

/// The type that a conditional type checks, and the one that it compares with. `[T] extends [string]` tells the same about
/// `T` as `T extends string`. In `[T] extends [string?]`, the second type also has `undefined`.
pub(super) fn checked_types(conditional: &TsConditionalType) -> (&TsType, &TsType, bool) {
  let (mut check, mut extends) = (&*conditional.check_type, &*conditional.extends_type);
  while let (TsType::TsTupleType(first), TsType::TsTupleType(second)) = (check, extends)
    && let ([first], [second]) = (first.elem_types.as_slice(), second.elem_types.as_slice())
    && let (first, second) = (TupleElement::new(first), TupleElement::new(second))
    && first.is_plain()
    && !second.is_rest
  {
    (check, extends) = (first.ty, second.ty);
    if second.is_optional {
      return (check, extends, true);
    }
  }
  (check, extends, false)
}

/// Whether `T extends U` says something about `T`.
pub(super) fn is_constraint(expected: &Type) -> bool {
  !matches!(expected, Type::Any | Type::Unknown)
}

pub(super) fn is_intersection(ty: &TsType) -> bool {
  matches!(without_parens(ty), TsType::TsUnionOrIntersectionType(ty) if ty.is_ts_intersection_type())
}

fn keyword_type(kind: TsKeywordTypeKind) -> Option<Type> {
  Some(match kind {
    TsKeywordTypeKind::TsAnyKeyword => Type::Any,
    TsKeywordTypeKind::TsBigIntKeyword => Type::BigInt,
    TsKeywordTypeKind::TsBooleanKeyword => Type::boolean(),
    TsKeywordTypeKind::TsNeverKeyword => Type::never(),
    TsKeywordTypeKind::TsNullKeyword => Type::fixed(Literal::Null),
    TsKeywordTypeKind::TsNumberKeyword => Type::Number,
    TsKeywordTypeKind::TsObjectKeyword => Type::NonPrimitive,
    TsKeywordTypeKind::TsStringKeyword => Type::String,
    TsKeywordTypeKind::TsSymbolKeyword => Type::Symbol,
    TsKeywordTypeKind::TsUndefinedKeyword => Type::fixed(Literal::Undefined),
    TsKeywordTypeKind::TsUnknownKeyword => Type::Unknown,
    TsKeywordTypeKind::TsVoidKeyword => Type::fixed(Literal::Void),
    _ => Type::Other,
  })
}

fn literal_type(literal: &TsLit) -> Option<Type> {
  let value = match literal {
    TsLit::BigInt(value) => Literal::BigInt(value.value.to_string().into()),
    TsLit::Bool(value) => Literal::Boolean(value.value),
    TsLit::Number(value) => Literal::number(value.value),
    TsLit::Str(value) => Literal::String(value.value.as_str()?.into()),
    TsLit::Tpl(_) => return None,
  };
  Some(Type::Literal(value, Origin::Fixed))
}
