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

//! Reads type annotations as far as they can name a member.
//!
//! The arguments of a generic type belong to a scope around its declaration.
//! Each part of the type is read in this scope when it is needed, so a large
//! object type costs no more than the properties that a program uses.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use swc_atoms::Atom;
use swc_ecma_ast::*;

use super::declarations::{Base, CacheKey, Field, IndexKeys, Kind, NumberKey, Property, Shape, TypeName};
use super::flow::address;
use super::types::{Literal, MAX_TYPES, Origin, Type};
use crate::symbols::{Key, Symbols};
use crate::type_only::entity_root;

/// The names of all members of an object.
struct Keys<'a> {
  has_symbols: bool,
  index: Option<Field<'a>>,
  index_keys: IndexKeys<'a>,
  names: Vec<Atom>,
  /// The names that a number declares.
  numbers: BTreeMap<Atom, NumberKey>,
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
    let (ty, origin) = self.track(|symbols| symbols.nested(|symbols| symbols.nested_type(block, ty)));
    let ty = self.checked_type(block, ty);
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
      TsType::TsConditionalType(conditional) => self.conditional_type(block, conditional),
      TsType::TsFnOrConstructorType(TsFnOrConstructorType::TsConstructorType(_)) => Some(Type::Other),
      TsType::TsFnOrConstructorType(TsFnOrConstructorType::TsFnType(function)) => {
        Some(Type::Function(self.function_signature(block, function)))
      }
      TsType::TsIndexedAccessType(access) => {
        let object = self.type_of(block, &access.obj_type)?;
        let index = self.type_of(block, &access.index_type)?;
        let types: Vec<_> = self
          .expand(&index)
          .into_iter()
          .map(|index| match index {
            Type::Literal(value, _) => self.member(&object, &value.name()?),
            Type::Number => self.element(&object),
            Type::String => self.index_type(&object),
            _ => None,
          })
          .collect();
        Type::union(types)
      }
      TsType::TsInferType(infer) => self.type_argument(block, &infer.type_param.name.to_id())?,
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
      TsType::TsTypeLit(literal) => {
        self.inference.spend()?;
        let mut shape = Shape::object();
        shape.add_signatures(block, &literal.members);
        Some(self.shape(shape))
      }
      TsType::TsTypeOperator(operator) => match operator.op {
        TsTypeOperatorOp::KeyOf => {
          let ty = self.type_of(block, &operator.type_ann)?;
          self.keys_type(&ty)
        }
        TsTypeOperatorOp::ReadOnly => self.type_of(block, &operator.type_ann),
        TsTypeOperatorOp::Unique => Some(Type::Symbol),
      },
      TsType::TsTypePredicate(predicate) => Some(if predicate.asserts {
        Type::Other
      } else {
        Type::boolean()
      }),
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
            match self.type_argument(block, &id.to_id()) {
              Some(ty) => ty,
              None => self.utility_type(&id.sym, &args),
            }
          }
          name => self.type_name(block, name, args),
        }
      }
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsIntersectionType(_)) => {
        let mut types = vec![];
        self.intersected_types(block, ty, &mut types);
        self.intersection(types)
      }
      TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)) => {
        let types: Vec<_> = union.types.iter().map(|ty| self.type_of(block, ty)).collect();
        Type::union(types)
      }
      _ => None,
    }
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
        for ty in &intersection.types {
          self.intersected_types(block, ty, types);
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
  pub(super) fn type_alias(&self, block: usize, name: &TsEntityName) -> Option<(usize, &'a TsTypeAliasDecl)> {
    let TsEntityName::Ident(id) = name else { return None };
    let key = id.to_id();
    if self.type_argument(block, &key).is_some() {
      return None;
    }
    let known = match self.inference.type_names.get(&key) {
      Some(known) => Some(known),
      None if self.is_unresolved(id) => {
        let key = self.lookup(block, &id.sym, false);
        let id = self.inference.exported_types.get(&key)?;
        self.inference.type_names.get(id)
      }
      None => None,
    };
    match known? {
      TypeName::Alias(block, alias) => Some((*block, alias)),
      _ => None,
    }
  }

  pub(super) fn is_global_type(&self, block: usize, name: &Atom) -> bool {
    let key = self.lookup(block, name, false);
    !self.is_declared(&key) && !self.inference.exported_types.contains_key(&key) && self.object(&key).is_none()
  }

  /// The argument of a type parameter in a scope or around it. The inner option is an unknown type.
  fn type_argument(&self, mut block: usize, id: &Id) -> Option<Option<Type>> {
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
      let ty = match (args.get(index), &param.default) {
        (Some(ty), _) => ty.clone(),
        (None, Some(default)) => self.type_of(scope, default),
        (None, None) => None,
      };
      self.bind_type(scope, param.name.to_id(), ty);
    }
    scope
  }

  fn bind_type(&mut self, scope: usize, id: Id, ty: Option<Type>) {
    self.inference.type_arguments.entry(scope).or_default().insert(id, ty);
  }

  /// Read a generic type once for the same arguments.
  fn instantiate(
    &mut self,
    id: Id,
    args: Vec<Option<Type>>,
    read: impl FnOnce(&mut Self, &[Option<Type>]) -> Option<Type>,
  ) -> Option<Type> {
    let key = (id, args);
    if let Some(ty) = self.inference.applied.get(&key).cloned() {
      self.recall(&CacheKey::Instance(key));
      return ty;
    }
    self.inference.spend()?;
    // A type that contains itself is only complete afterwards.
    self.inference.applied.insert(key.clone(), None);
    let (ty, origin) = self.track(|symbols| symbols.nested(|symbols| read(symbols, &key.1)));
    self.inference.applied.insert(key.clone(), ty.clone());
    self.unsettle(CacheKey::Instance(key), origin);
    ty
  }

  fn named_type(&mut self, id: &Id, args: Vec<Option<Type>>) -> Option<Type> {
    match self.inference.type_names.get(id)? {
      TypeName::Alias(block, alias) => {
        let (block, alias) = (*block, *alias);
        if let Some(params) = &alias.type_params {
          return self.instantiate(id.clone(), args, |symbols, args| {
            let scope = symbols.apply(block, params, args);
            symbols.type_of(scope, &alias.type_ann)
          });
        }
        let key = CacheKey::Alias(id.clone());
        if let Some(ty) = self.inference.alias_types.get(id).cloned() {
          self.recall(&key);
          return ty;
        }
        self.inference.alias_types.insert(id.clone(), None);
        let (ty, origin) = self.track(|symbols| symbols.declaration(|symbols| symbols.type_of(block, &alias.type_ann)));
        self.inference.alias_types.insert(id.clone(), ty.clone());
        self.unsettle(key, origin);
        ty
      }
      TypeName::Interface(scope) => {
        let scope = *scope;
        let declarations = self.inference.interfaces.get(&scope)?.clone();
        if declarations
          .iter()
          .all(|(_, interface)| interface.type_params.is_none())
        {
          return Some(Type::Object(scope));
        }
        self.instantiate(id.clone(), args, |symbols, args| {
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
            shape.add_signatures(scope, &interface.body.body);
          }
          Some(symbols.shape(shape))
        })
      }
      TypeName::Parameter => Some(Type::Parameter(id.clone())),
    }
  }

  /// The type of the objects that a class creates.
  pub(super) fn class_instance(
    &mut self,
    block: usize,
    class: usize,
    args: Option<&'a TsTypeParamInstantiation>,
  ) -> Option<Type> {
    let args: Vec<_> = args
      .iter()
      .flat_map(|args| &args.params)
      .map(|ty| self.type_of(block, ty))
      .collect();
    self.instance(class, args)
  }

  pub(super) fn instance(&mut self, class: usize, args: Vec<Option<Type>>) -> Option<Type> {
    let instance = *self.inference.instances.get(&class)?;
    let Some(params) = self.inference.class_params.get(&class).copied() else {
      return Some(Type::Object(instance));
    };
    let id = params.params.first()?.name.to_id();
    self.instantiate(id, args, |symbols, args| {
      let mut shape = symbols.inference.shapes.get(&instance)?.clone();
      let mut scopes = HashMap::new();
      let mut scope = |symbols: &mut Self, block| {
        let scope = scopes.entry(block);
        *scope.or_insert_with(|| symbols.apply(block, params, args))
      };
      for field in shape.names.values_mut() {
        match field {
          Field::Class(block, _) | Field::Parameter(block, _) => *block = scope(symbols, *block),
          _ => {}
        }
      }
      for (block, _) in &mut shape.bases {
        *block = scope(symbols, *block);
      }
      Some(symbols.shape(shape))
    })
  }

  /// The type of an interface or a class after `extends`.
  pub(super) fn heritage(&mut self, block: usize, base: &'a TsExprWithTypeArgs) -> Option<Type> {
    let params = base.type_args.iter().flat_map(|args| &args.params);
    let args: Vec<_> = params.map(|ty| self.type_of(block, ty)).collect();
    match &*base.expr {
      Expr::Ident(id) => self.type_reference(block, id, args),
      Expr::Member(MemberExpr {
        obj,
        prop: MemberProp::Ident(name),
        ..
      }) => {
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
    let Type::Object(scope) = self.declaration(|symbols| symbols.namespace_type(block, &qualified.left))? else {
      return None;
    };
    let name = &qualified.right.sym;
    if self.inference.is_enum(scope) {
      return self.property(scope, name).map(Type::fix);
    }
    self.exported_type(&(scope, name.clone()), args)
  }

  /// The namespace or enum before the last name of a type.
  fn namespace_type(&mut self, block: usize, name: &'a TsEntityName) -> Option<Type> {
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
    let mut elements: Vec<Option<Type>> = vec![];
    let mut tail: Option<Option<Type>> = None;
    // Only the last elements before a rest element can be missing, and only the last ones after it cannot.
    let (mut optional, mut trailing) = (0, 0);
    for element in &tuple.elem_types {
      let TupleElement {
        is_optional,
        is_rest,
        ty,
      } = TupleElement::new(element);
      let mut added = usize::from(is_optional);
      let types = if is_rest {
        let ty = self.type_of(block, ty)?;
        match self.tuple_elements(&ty) {
          Some(types) => {
            added = self.optional_elements(&ty);
            types
          }
          None => {
            let ty = self.element(&ty);
            trailing = 0;
            tail = Some(match tail {
              Some(tail) => Type::union([tail, ty]),
              None => ty,
            });
            continue;
          }
        }
      } else {
        let ty = self.type_of(block, ty);
        vec![if is_optional { Type::optional(ty) } else { ty }]
      };
      match &mut tail {
        Some(tail) => {
          trailing = if added > 0 { 0 } else { trailing + types.len() };
          *tail = Type::union(std::iter::once(tail.take()).chain(types));
        }
        None => {
          optional = if added < types.len() { added } else { optional + added };
          elements.extend(types);
        }
      }
    }
    let names = elements.into_iter().enumerate();
    Some(
      self.shape(Shape {
        kind: Kind::Tuple,
        names: names
          .map(|(index, ty)| (index.to_string().into(), Field::Known(ty)))
          .collect(),
        optional,
        tail,
        trailing,
        ..Default::default()
      }),
    )
  }

  /// `T extends U ? X : Y` applies to each member of a union that a type parameter stands for.
  fn conditional_type(&mut self, block: usize, conditional: &'a TsConditionalType) -> Option<Type> {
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
      types.push(self.conditional_branch(scope, conditional, &member));
    }
    Type::union(types)
  }

  fn conditional_branch(&mut self, block: usize, conditional: &'a TsConditionalType, ty: &Type) -> Option<Type> {
    let mut found = HashMap::new();
    let mut names = super::calls::InferredNames::default();
    swc_ecma_visit::VisitWith::visit_with(&conditional.extends_type, &mut names);
    let mut scope = block;
    if !names.0.is_empty() {
      self.infer(block, &conditional.extends_type, Some(ty), &names.0, true, &mut found);
      scope = self.type_scope(block);
      for name in names.0 {
        let ty = match found.remove(&name) {
          Some(candidates) => Type::union(candidates.into_iter().map(|candidate| candidate.ty)),
          None => Some(Type::Unknown),
        };
        self.bind_type(scope, name, ty);
      }
    }
    let expected = self.type_of(scope, &conditional.extends_type)?;
    let (truthy, falsy) = (&conditional.true_type, &conditional.false_type);
    if scope == block {
      let (check, extends) = checked_types(conditional);
      let (checked, expected) = (self.type_of(block, check)?, self.type_of(block, extends)?);
      if is_constraint(&expected) && !expected.is_same(&checked) {
        scope = self.type_scope(block);
        self.inference.checked.insert(scope, checked);
      }
    }
    if ty.is_any() && is_constraint(&expected) && !expected.is_never() {
      let types = [self.type_of(scope, truthy), self.type_of(block, falsy)];
      return Type::union(types);
    }
    match self.is_assignable(ty, &expected) {
      Some(true) => self.type_of(scope, truthy),
      Some(false) => self.type_of(block, falsy),
      None => {
        let (truthy, falsy) = (self.type_of(scope, truthy)?, self.type_of(block, falsy)?);
        truthy.is_same(&falsy).then_some(truthy)
      }
    }
  }

  fn mapped_type(&mut self, block: usize, mapped: &'a TsMappedType) -> Option<Type> {
    self.inference.spend()?;
    let constraint = mapped.type_param.constraint.as_deref()?;
    // The properties of this object tell which ones of the new type are optional.
    let mut original = None;
    if let TsType::TsTypeOperator(TsTypeOperator {
      op: TsTypeOperatorOp::KeyOf,
      type_ann,
      ..
    }) = constraint
    {
      // A primitive value stays, and an array gets other elements.
      match self.type_of(block, type_ann)? {
        Type::Object(scope) => {
          let shape = self.inference.shapes.get(&scope)?;
          if shape.is_list() {
            return None;
          }
          original = Some(scope);
        }
        ty @ (Type::Literal(..) | Type::Number | Type::String) => return Some(ty),
        _ => return None,
      }
    }
    let keys = self.type_of(block, constraint)?;
    let is_optional = matches!(mapped.optional, Some(TruePlusMinus::True | TruePlusMinus::Plus));
    if mapped.optional == Some(TruePlusMinus::Minus) {
      return None;
    }
    let mut shape = Shape::object();
    let members = self.expand(&keys);
    if members.len() > MAX_TYPES {
      return None;
    }
    for key in members {
      let scope = self.type_scope(block);
      self.bind_type(scope, mapped.type_param.name.to_id(), Some(key.clone()));
      let names = match &mapped.name_type {
        Some(ty) => {
          let ty = self.type_of(scope, ty)?;
          self.expand(&ty)
        }
        None => vec![key],
      };
      let field = Field::Mapped(scope, mapped.type_ann.as_deref(), is_optional);
      for name in names {
        match name {
          Type::Literal(value, _) => {
            let name = value.name()?;
            if is_optional || original.is_some_and(|scope| self.is_optional(scope, &name)) {
              shape.optionals.insert(name.clone());
            }
            let is_number = matches!(value, Literal::Number(_));
            shape.declare_key(&name, is_number.then_some(NumberKey::Number));
            shape.names.insert(name, field.clone());
          }
          ty @ (Type::Number | Type::String) => shape.set_index(&ty, field.clone()),
          Type::Symbol => shape.has_symbols = true,
          // TypeScript finds no name in such a type.
          Type::Opaque(_) => {}
          _ => return None,
        }
      }
    }
    Some(self.shape(shape))
  }

  /// The type of a property with any name.
  fn index_type(&mut self, ty: &Type) -> Option<Type> {
    let Type::Object(scope) = ty.plain() else {
      return None;
    };
    let index = self.inference.shapes.get(scope)?.index.clone()?;
    self.declaration(|symbols| symbols.field(index))
  }

  /// Find out which names the index signature of an object covers.
  pub(super) fn read_index_keys(&mut self, scope: usize) -> Option<IndexKeys<'a>> {
    let shape = self.inference.shapes.get(&scope)?;
    let IndexKeys::Annotated(block, annotation) = shape.index_keys else {
      return shape.index.is_some().then_some(shape.index_keys);
    };
    let keys = match self.type_of(block, annotation) {
      Some(ty) if ty.has(&Type::String) => IndexKeys::Strings,
      Some(Type::Number) => IndexKeys::Numbers,
      _ => IndexKeys::SomeStrings,
    };
    let shape = self.inference.shapes.get_mut(&scope)?;
    shape.index_keys = keys;
    Some(keys)
  }

  /// All names of the members of an object, if they are known.
  fn keys(&mut self, scope: usize) -> Option<Keys<'a>> {
    let mut keys = Keys {
      has_symbols: false,
      index: None,
      index_keys: IndexKeys::default(),
      names: vec![],
      numbers: BTreeMap::new(),
    };
    let mut scopes = vec![scope];
    let mut count = 0;
    while let Some(scope) = scopes.pop() {
      count += 1;
      self.read_computed(scope);
      self.read_index_keys(scope);
      let shape = self.inference.shapes.get(&scope)?;
      let is_static = shape.kind == Kind::Class && !shape.is_instance;
      if count > MAX_TYPES || shape.is_open || is_static || shape.is_list() {
        return None;
      }
      keys.has_symbols |= shape.has_symbols;
      if shape.index.is_some() && (keys.index.is_none() || !keys.index_keys.has_strings()) {
        keys.index = shape.index.clone();
        keys.index_keys = shape.index_keys;
      }
      let names: Vec<_> = shape.names.iter().filter(|(_, field)| is_public(field)).collect();
      // The nearest declaration of a name counts.
      for (name, _) in &names {
        if let Some(number) = shape.numbers.get(*name)
          && !keys.names.contains(*name)
        {
          keys.numbers.insert((*name).clone(), *number);
        }
      }
      keys.names.extend(names.iter().map(|(name, _)| (*name).clone()));
      if keys.names.len() > MAX_TYPES {
        return None;
      }
      for index in 0..shape.bases.len() {
        scopes.push(self.base(scope, index)?);
      }
    }
    keys.names.sort();
    keys.names.dedup();
    Some(keys)
  }

  /// `keyof T`.
  fn keys_type(&mut self, ty: &Type) -> Option<Type> {
    let any_key = || Type::union([Some(Type::String), Some(Type::Number), Some(Type::Symbol)]);
    match ty.plain() {
      Type::Any => any_key(),
      Type::NonPrimitive => Some(Type::never()),
      Type::Object(scope) => {
        let shape = self.inference.shapes.get(scope)?;
        if shape.is_list() && !shape.is_open {
          return Type::union([Some(Type::Number), Some(Type::Symbol)]);
        }
        let keys = self.keys(*scope)?;
        let numbers = keys.numbers;
        let names = keys.names.into_iter().map(|name| match numbers.get(&name) {
          Some(NumberKey::Number) => name.parse().ok().map(|value| Type::fixed(Literal::number(value))),
          Some(NumberKey::Unclear) => None,
          None => Some(Type::string(name)),
        });
        let mut types: Vec<_> = names.collect();
        if keys.index.is_some() {
          match keys.index_keys {
            IndexKeys::MappedStrings => types.push(Some(Type::String)),
            IndexKeys::Numbers => types.push(Some(Type::Number)),
            IndexKeys::SomeStrings => return None,
            _ => types.extend([Some(Type::String), Some(Type::Number)]),
          }
        }
        if keys.has_symbols {
          types.push(Some(Type::Symbol));
        }
        Type::union(types)
      }
      Type::Union(types) => {
        // The members of a union have the names that all of them have.
        let mut common: Option<Type> = None;
        for ty in types.iter() {
          let keys = self.keys_type(ty)?;
          common = Some(match common {
            Some(known) => self.intersection([Some(known), Some(keys)])?,
            None => keys,
          });
        }
        common.or_else(any_key)
      }
      _ => None,
    }
  }

  /// The generic types of TypeScript itself.
  fn utility_type(&mut self, name: &str, args: &[Option<Type>]) -> Option<Type> {
    self.inference.spend()?;
    let first = args.first().cloned().flatten();
    match name {
      "Array" | "ReadonlyArray" => Some(self.shape(Shape::array(first))),
      "Awaited" => first.filter(|ty| matches!(ty, Type::Any | Type::Literal(..) | Type::Number | Type::String)),
      "Capitalize" | "Lowercase" | "Uncapitalize" | "Uppercase" => {
        let change = |text: &str| match name {
          "Capitalize" => change_first(text, str::to_uppercase),
          "Lowercase" => text.to_lowercase(),
          "Uncapitalize" => change_first(text, str::to_lowercase),
          _ => text.to_uppercase(),
        };
        let types = self.expand(&first?).into_iter().map(|ty| match ty {
          Type::Literal(Literal::String(text), _) => Some(Type::string(change(&text))),
          Type::Any | Type::String => Some(Type::String),
          _ => None,
        });
        Type::union(types)
      }
      "Exclude" | "Extract" => {
        let expected = args.get(1).cloned().flatten()?;
        let mut types = vec![];
        for ty in self.expand(&first?) {
          // Nothing is left if the condition always holds, or never does.
          let is_always = matches!(expected, Type::Any | Type::Unknown);
          if ty.is_any() && (name == "Exclude" && is_always || name == "Extract" && expected.is_never()) {
            continue;
          }
          // Both results name nothing for a type such as a branded string.
          if matches!(ty, Type::Any | Type::Other) || self.is_assignable(&ty, &expected)? == (name == "Extract") {
            types.push(Some(ty));
          }
        }
        Type::union(types)
      }
      "InstanceType" => match first? {
        Type::Object(scope) => self.instance(scope, vec![]),
        _ => None,
      },
      // This is `T & {}`, which leaves `void`.
      "NonNullable" => {
        let is_removed = |ty: &Type| matches!(ty, Type::Literal(Literal::Null | Literal::Undefined, _));
        Some(first?.without(is_removed).fix())
      }
      "Omit" | "Partial" | "Pick" | "Required" => {
        let scope = match first? {
          Type::Object(scope) => scope,
          // These two apply to each member of a union, and leave primitive types alone.
          Type::Union(types) if matches!(name, "Partial" | "Required") => {
            let types: Vec<_> = types
              .iter()
              .map(|ty| self.utility_type(name, &[Some(ty.clone())]))
              .collect();
            return Type::union(types);
          }
          ty @ (Type::Enum(_) | Type::Literal(..) | Type::Number | Type::String | Type::Symbol)
            if matches!(name, "Partial" | "Required") =>
          {
            return Some(ty);
          }
          _ => return None,
        };
        let keys = self.keys(scope)?;
        let mut names = keys.names;
        if name == "Omit" || name == "Pick" {
          let selected = args.get(1).cloned().flatten()?;
          let selected = self.expand(&selected);
          let selected: Option<Vec<Atom>> = selected
            .iter()
            .map(|ty| match ty {
              Type::Literal(value, _) => value.name(),
              _ => None,
            })
            .collect();
          let selected = selected?;
          names.retain(|key| selected.contains(key) == (name == "Pick"));
        }
        let is_optional = match name {
          "Partial" => Some(true),
          "Required" => Some(false),
          _ => None,
        };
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
        let shape = Shape {
          optionals,
          has_symbols: keys.has_symbols && name != "Pick",
          index: keys.index,
          index_keys: keys.index_keys,
          numbers: keys.numbers,
          names: names.collect(),
          ..Shape::object()
        };
        Some(self.shape(shape))
      }
      "PropertyKey" => Type::union([Some(Type::String), Some(Type::Number), Some(Type::Symbol)]),
      "Readonly" => first,
      "Record" => {
        let value = Field::Known(args.get(1).cloned().flatten());
        let mut shape = Shape::object();
        for key in self.expand(&first?) {
          match key {
            Type::Literal(key, _) => {
              let name = key.name()?;
              let is_number = matches!(key, Literal::Number(_));
              shape.declare_key(&name, is_number.then_some(NumberKey::Number));
              shape.names.insert(name, value.clone());
            }
            Type::Symbol => shape.has_symbols = true,
            ty @ (Type::Any | Type::Number | Type::String) => shape.set_index(&ty, value.clone()),
            _ => return None,
          }
        }
        Some(self.shape(shape))
      }
      "ReturnType" => {
        let function = match first? {
          Type::Function(function) => function,
          Type::Global(name) => return self.global_result(&name),
          Type::Object(scope) => *self.inference.signatures(scope).last()?,
          _ => return None,
        };
        let is_generic = self.inference.functions[function].type_params.is_some();
        if is_generic { None } else { self.return_type(function) }
      }
      "Map" | "ReadonlyMap" => Some(self.map_type(first, args.get(1).cloned().flatten())),
      "ReadonlySet" | "Set" => Some(self.shape(Shape::set(first))),
      _ => None,
    }
  }

  /// A value of an intersection has all of its types.
  pub(super) fn intersection(&mut self, types: impl IntoIterator<Item = Option<Type>>) -> Option<Type> {
    let types = types.into_iter().collect::<Option<Vec<_>>>()?;
    let alternatives = self.alternatives(&types)?;
    let is_checked = |ty: &Type| matches!(ty, Type::Opaque(ty) if ty.is_unit());
    let is_opaque = types.iter().any(is_checked);
    // The literal type of an expression stays if another type limits it.
    let mut parts = types.iter().filter(|ty| !matches!(ty, Type::Unknown));
    let first = parts.next();
    let is_limited = parts.any(|ty| first.is_some_and(|first| !first.is_same(ty)));
    let types: Vec<_> = alternatives.into_iter().map(|parts| self.combine(parts)).collect();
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
      Type::Object(scope) => self.parts(*scope).into_iter().map(Type::Object).collect(),
      Type::Unknown => vec![],
      ty => vec![ty.clone()],
    };
    for ty in types {
      if parts.iter().any(|part| part.is_same(&ty)) {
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
  fn combine(&mut self, mut parts: Vec<Type>) -> Option<Type> {
    // `string & "x"` is `"x"`, and `object & {}` is `{}`.
    let is_primitive = |ty: &Type| matches!(ty, Type::Literal(..) | Type::Number | Type::String | Type::Symbol);
    if parts.iter().any(Type::is_unit) {
      parts.retain(|ty| !matches!(ty, Type::Number | Type::String));
    }
    if parts.len() > 1 {
      parts.retain(|ty| *ty != Type::NonPrimitive);
    }
    let undefined = Type::fixed(Literal::Undefined);
    if parts.iter().any(|ty| ty.is_same(&undefined)) {
      // `void & undefined` is `undefined`.
      parts.retain(|ty| !ty.is_undefined() || ty.is_same(&undefined));
    }
    if parts.len() < 2 {
      return Some(parts.pop().unwrap_or(Type::Unknown));
    }
    if parts
      .iter()
      .any(|ty| matches!(ty, Type::Branded(..) | Type::Enum(_) | Type::Other | Type::Parameter(_)))
    {
      return None;
    }
    let objects: Vec<_> = parts
      .iter()
      .filter_map(|ty| match ty {
        Type::Object(scope) => Some(*scope),
        _ => None,
      })
      .collect();
    if self.has_conflict(&objects)? {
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
          Type::Branded(ty.clone().into(), self.intersected_object(objects))
        }
        // `string & {}` stays next to a literal type in a union.
        Type::Number | Type::String => Type::Opaque(ty.clone().into()),
        ty => ty.clone(),
      });
    }
    if objects.len() < parts.len() {
      return None;
    }
    Some(Type::Object(self.intersected_object(objects)))
  }

  fn intersected_object(&mut self, objects: Vec<usize>) -> usize {
    if let [object] = objects.as_slice() {
      return *object;
    }
    let shape = Shape {
      bases: objects.into_iter().map(|part| (0, Base::Object(part))).collect(),
      kind: Kind::Intersection,
      ..Default::default()
    };
    let scope = self.new_scope();
    self.inference.shapes.insert(scope, shape);
    scope
  }

  /// Whether objects have a property without a common value, so that no object can be all of them. As in TypeScript,
  /// one of its types must be literal, and none can be `never` already.
  fn has_conflict(&mut self, objects: &[usize]) -> Option<bool> {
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
    names.retain(|name, count| *count > 1 || largest.iter().any(|shape| shape.names.contains_key(*name)));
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
      let mut types = vec![];
      let mut is_known = true;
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
    let scopes = self.lineage(scope);
    let mut shapes = scopes.iter().filter_map(|scope| self.inference.shapes.get(scope));
    let shape = shapes.find(|shape| shape.names.contains_key(name));
    shape.is_some_and(|shape| shape.optionals.contains(name))
  }

  /// `{}`, which all values except null and undefined have.
  fn is_empty_object(&self, scope: usize) -> bool {
    self.inference.shapes.get(&scope).is_some_and(|shape| {
      shape.kind == Kind::Object
        && !shape.is_open
        && !shape.has_symbols
        && shape.index.is_none()
        && shape.names.is_empty()
        && shape.computed.is_empty()
        && shape.bases.is_empty()
    })
  }

  /// Whether a value of the first type is one of the second type, if that is known.
  pub(super) fn is_assignable(&mut self, source: &Type, target: &Type) -> Option<bool> {
    self.nested(|symbols| symbols.nested_assignable(source, target))
  }

  fn nested_assignable(&mut self, source: &Type, target: &Type) -> Option<bool> {
    if source.is_same(target) {
      return Some(true);
    }
    match (source, target) {
      (Type::Any | Type::Auto, target) if target.is_never() => return Some(false),
      (_, Type::Any | Type::Auto | Type::Unknown) | (Type::Any | Type::Auto, _) => return Some(true),
      (Type::Unknown, _) => return Some(false),
      (Type::Parameter(_), _) | (_, Type::Parameter(_)) => return None,
      (Type::Opaque(source), target) => return self.is_assignable(source, target),
      (source, Type::Opaque(target)) => return self.is_assignable(source, target),
      (Type::Branded(primitive, scope), target)
        if !matches!(target, Type::Branded(..) | Type::Enum(_) | Type::Union(_)) =>
      {
        let primitive = self.is_assignable(primitive, target);
        return if primitive == Some(true) || !matches!(target, Type::Object(_)) {
          primitive
        } else {
          self
            .is_assignable(&Type::Object(*scope), target)
            .filter(|is_assignable| *is_assignable)
        };
      }
      _ => {}
    }
    if let Type::Union(_) | Type::Enum(_) = source {
      let mut result = Some(true);
      for ty in self.expand(source) {
        if ty == *source {
          return None;
        }
        match self.is_assignable(&ty, target) {
          Some(true) => {}
          Some(false) => return Some(false),
          None => result = None,
        }
      }
      return result;
    }
    if let Type::Union(_) | Type::Enum(_) = target {
      let mut result = Some(false);
      for ty in self.expand(target) {
        if ty == *target {
          return None;
        }
        match self.is_assignable(source, &ty) {
          Some(true) => return Some(true),
          Some(false) => {}
          None => result = None,
        }
      }
      return result;
    }
    match (source, target) {
      (Type::Literal(a, x), Type::Literal(b, y)) => {
        let is_number = matches!(a, Literal::Number(_)) && x.owner().is_none();
        let is_void = *a == Literal::Undefined && *b == Literal::Void;
        Some(is_void || a == b && (y.owner().is_none() || is_number))
      }
      (Type::Literal(Literal::String(_), _), Type::String) | (Type::Literal(Literal::Number(_), _), Type::Number) => {
        Some(true)
      }
      (Type::Literal(value, _), Type::Object(_)) if value.is_nullish() => Some(false),
      (Type::Literal(..) | Type::Number | Type::String, Type::Object(scope)) => {
        if self.is_empty_object(*scope) {
          return Some(true);
        }
        let shape = self.inference.shapes.get(scope)?;
        if shape.is_list() {
          return Some(false);
        }
        // `length` and some methods are the only members that a primitive value can share with an object.
        let keys = self.keys(*scope)?;
        for name in keys.names {
          let is_required = !self.is_optional(*scope, &name);
          if is_required && !super::library::is_primitive_member(&name) {
            return Some(false);
          }
        }
        None
      }
      (Type::Object(scope), Type::Function(_)) => {
        let shape = self.inference.shapes.get(scope)?;
        let is_callable = !self.inference.signatures(*scope).is_empty();
        (shape.kind != Kind::Intersection && !shape.is_open && !is_callable).then_some(false)
      }
      (Type::Function(_), Type::Object(scope)) => {
        if self.is_empty_object(*scope) {
          return Some(true);
        }
        if self.inference.shapes.get(scope)?.is_list() {
          return Some(false);
        }
        // A function type only has the members of all functions.
        let names = self.keys(*scope)?.names;
        for name in names {
          let is_required = !self.is_optional(*scope, &name);
          if is_required && !super::library::is_function_member(&name) {
            return Some(false);
          }
        }
        None
      }
      (Type::Function(source), Type::Function(target)) => {
        // A function without parameters accepts any arguments.
        let has_params = |function: &usize| !self.inference.functions[*function].params.is_empty();
        if has_params(source) {
          return None;
        }
        // Any function can stand for one whose result nobody uses.
        let target = self.return_type(*target)?;
        if target.is_same(&Type::fixed(Literal::Void)) {
          return Some(true);
        }
        let source = self.return_type(*source)?;
        self.is_assignable(&source, &target)
      }
      (Type::Object(source), Type::Object(target)) => {
        // Objects can share their parts, or contain themselves.
        let key = (*source, *target);
        if let Some(known) = self.inference.assignable.get(&key).copied() {
          self.recall(&CacheKey::Assignable(key));
          return known;
        }
        self.inference.assignable.insert(key, Some(true));
        let (is_assignable, origin) = self.track(|symbols| symbols.is_assignable_object(*source, *target));
        self.inference.assignable.insert(key, is_assignable);
        self.unsettle(CacheKey::Assignable(key), origin);
        is_assignable
      }
      (Type::Function(_) | Type::Global(_) | Type::Method(..) | Type::Object(_), Type::NonPrimitive) => Some(true),
      (Type::NonPrimitive, Type::Object(scope)) if self.is_empty_object(*scope) => Some(true),
      (Type::NonPrimitive, Type::Function(_)) => Some(false),
      (Type::NonPrimitive, _) | (_, Type::NonPrimitive) if source.is_disjoint(target) => Some(false),
      (Type::Other, Type::Other) => None,
      (Type::Other, Type::Literal(..) | Type::Number | Type::String) => None,
      (_, Type::Branded(..) | Type::Other) => match source {
        Type::Literal(Literal::Number(_) | Literal::String(_), _) => Some(false),
        _ => None,
      },
      (
        Type::Function(_) | Type::Literal(..) | Type::Number | Type::Object(_) | Type::String,
        Type::Literal(..) | Type::Number | Type::String | Type::Symbol,
      )
      | (Type::Literal(..) | Type::Number | Type::String | Type::Symbol, Type::Function(_))
      | (Type::Symbol, Type::Literal(..) | Type::Number | Type::String) => Some(false),
      _ => None,
    }
  }

  fn is_assignable_object(&mut self, source: usize, target: usize) -> Option<bool> {
    let (from, to) = (self.inference.shapes.get(&source)?, self.inference.shapes.get(&target)?);
    let is_list = |kind: Kind| matches!(kind, Kind::Array | Kind::Tuple);
    let required = |shape: &Shape| shape.names.len() - shape.optional + shape.trailing;
    if is_list(to.kind) {
      if !is_list(from.kind) {
        return if from.is_open { None } else { Some(false) };
      }
      if to.kind == Kind::Tuple {
        // The elements that both have for certain, and the ones that the target can have.
        let is_short = required(from) < required(to);
        let is_long = to.tail.is_none() && (from.tail.is_some() || from.names.len() > to.names.len());
        if from.kind == Kind::Array || is_short || is_long {
          return Some(false);
        }
      }
    }
    if to.kind == Kind::Array {
      let (source, target) = (Type::Object(source), Type::Object(target));
      let (source, target) = (self.element(&source)?, self.element(&target)?);
      return self.is_assignable(&source, &target);
    }
    let (is_tuple, has_trailing) = (to.kind == Kind::Tuple, to.trailing > 0);
    let (known, tail, other_tail) = (to.names.len(), to.tail.clone(), from.tail.clone());
    if is_tuple && let Some(tail) = tail {
      // The elements that only the rest element of the target has.
      let others = from
        .names
        .keys()
        .filter(|name| name.parse().is_ok_and(|index: usize| index >= known));
      let others: Vec<_> = others.cloned().collect();
      let others = others
        .into_iter()
        .map(|name| self.property(source, &name))
        .chain(other_tail);
      if let Some(others) = Type::union(others.collect::<Vec<_>>())
        && self.is_assignable(&others, &tail?) == Some(false)
      {
        return Some(false);
      }
    }
    let to = self.inference.shapes.get(&target)?;
    let names = if is_tuple {
      to.names.keys().cloned().collect()
    } else {
      let keys = self.keys(target)?;
      if keys.index.is_some() || keys.has_symbols {
        return None;
      }
      keys.names
    };
    let mut result = if has_trailing { None } else { Some(true) };
    // If all properties of the target are optional, the source needs one of them, unless it has no property at all.
    let source_shape = self.inference.shapes.get(&source)?;
    let mut needs_common = !is_tuple && !names.is_empty() && (source_shape.is_list() || !source_shape.names.is_empty());
    for name in names {
      let expected = self.property(target, &name);
      // The number of the elements already tells which ones of a tuple can be missing.
      let is_required = !is_tuple && !self.is_optional(target, &name);
      let property = self.find_property(source, &name);
      needs_common &= !is_required && matches!(property, Property::Missing);
      let is_accepted = match (property, expected) {
        (Property::Known(_) | Property::Missing, _) if is_required && self.is_optional(source, &name) => Some(false),
        (Property::Known(ty), Some(expected)) => self.is_assignable(&ty, &expected),
        (Property::Missing, _) => Some(!is_required),
        _ => None,
      };
      match is_accepted {
        Some(true) => {}
        Some(false) => return Some(false),
        None => result = None,
      }
    }
    if needs_common { Some(false) } else { result }
  }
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
/// `T` as `T extends string`.
pub(super) fn checked_types(conditional: &TsConditionalType) -> (&TsType, &TsType) {
  let (mut check, mut extends) = (&*conditional.check_type, &*conditional.extends_type);
  while let (TsType::TsTupleType(first), TsType::TsTupleType(second)) = (check, extends)
    && let ([first], [second]) = (first.elem_types.as_slice(), second.elem_types.as_slice())
    && let (first, second) = (TupleElement::new(first), TupleElement::new(second))
    && first.is_plain()
    && second.is_plain()
  {
    (check, extends) = (first.ty, second.ty);
  }
  (check, extends)
}

/// Whether `T extends U` says something about `T`.
pub(super) fn is_constraint(expected: &Type) -> bool {
  !matches!(expected, Type::Any | Type::Unknown)
}

fn is_intersection(mut ty: &TsType) -> bool {
  while let TsType::TsParenthesizedType(inner) = ty {
    ty = &inner.type_ann;
  }
  matches!(ty, TsType::TsUnionOrIntersectionType(ty) if ty.is_ts_intersection_type())
}

/// Whether other code can use a member of a class.
fn is_public(field: &Field) -> bool {
  let accessibility = match field {
    Field::Class(_, ClassMember::AutoAccessor(accessor)) => accessor.accessibility,
    Field::Class(_, ClassMember::ClassProp(prop)) => prop.accessibility,
    Field::Class(_, ClassMember::Method(method)) => method.accessibility,
    _ => None,
  };
  matches!(accessibility, None | Some(Accessibility::Public))
}

fn change_first(text: &str, change: impl Fn(&str) -> String) -> String {
  let end = text.chars().next().map_or(0, char::len_utf8);
  change(&text[..end]) + &text[end..]
}

fn keyword_type(kind: TsKeywordTypeKind) -> Option<Type> {
  Some(match kind {
    TsKeywordTypeKind::TsAnyKeyword => Type::Any,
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
    TsLit::Str(value) => Literal::String(value.value.to_atom_lossy().into_owned()),
    TsLit::Tpl(_) => return None,
  };
  Some(Type::Literal(value, Origin::Fixed))
}
