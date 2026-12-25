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
//! The signatures of a value with one of several types. TypeScript makes each of them of one function per type: an argument
//! belongs to all of these functions, and the result is the one of any of them.

use swc_ecma_ast::*;

use super::declarations::{Names, Parameter, Relation, Shape, Signature};
use super::overloads::{CallSite, Selection, skip_assertions};
use super::signatures::SignatureKind;
use super::types::{MAX_TYPES, Type};
use crate::symbols::Symbols;

/// The type that a function has for a parameter.
#[derive(Clone)]
struct Part {
  /// The position of the function in its group.
  function: usize,
  /// The position of the parameter.
  index: usize,
  ty: Option<Type>,
}

/// The parameters of a group of functions.
struct Parameters {
  list: Vec<Vec<Part>>,
  /// The number of arguments that a call needs.
  required: usize,
  /// The parameters that can be missing.
  optionals: Vec<bool>,
  /// The types of all further arguments.
  rest: Option<Vec<Part>>,
}

impl Parameters {
  fn at(&self, index: usize) -> Vec<Part> {
    self.list.get(index).or(self.rest.as_ref()).cloned().unwrap_or_default()
  }

  fn count(&self) -> usize {
    self.list.len() + usize::from(self.rest.is_some())
  }

  /// The parameters of both groups together, with the same quirk as in TypeScript: next to a list of parameters, the last
  /// position belongs to the list.
  fn combined(&self, other: &Self) -> Self {
    let (longest, shorter) = if self.count() >= other.count() {
      (self, other)
    } else {
      (other, self)
    };
    let has_rest = self.rest.is_some() || other.rest.is_some();
    let mut list = vec![];
    let mut optionals = vec![];
    for index in 0..longest.count() {
      // The order of the functions does not matter for an intersection, but the first one tells the type parameter.
      list.push([self.at(index), other.at(index)].concat());
      optionals.push(index >= self.required && index >= other.required);
    }
    let rest = match (has_rest, &longest.rest) {
      (false, _) => None,
      (true, Some(_)) => {
        optionals.pop();
        list.pop()
      }
      (true, None) => Some(shorter.at(longest.count())),
    };
    Self {
      list,
      required: self.required.max(other.required),
      optionals,
      rest,
    }
  }
}

impl<'a> Symbols<'a> {
  /// The signatures that TypeScript finds for a value with one of several types.
  pub(super) fn union_signatures(&mut self, types: &[Type]) -> Option<Vec<usize>> {
    let mut lists = vec![];
    for ty in types {
      let functions = self.signatures_of(ty, SignatureKind::Call)?;
      if functions.len() > MAX_TYPES {
        return None;
      }
      lists.push(functions);
    }
    if lists.iter().any(Vec::is_empty) {
      return Some(vec![]);
    }
    let signatures = self.signatures_of_lists(&lists);
    if signatures.is_none() && lists.iter().all(|list| list.len() == 1) {
      // However they belong together, the result is the one of all functions.
      return Some(vec![self.combined_function(&lists.concat())?]);
    }
    signatures
  }

  fn signatures_of_lists(&mut self, lists: &[Vec<usize>]) -> Option<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = vec![];
    for (index, list) in lists.iter().enumerate() {
      for function in list {
        let mut is_known = false;
        for group in &groups {
          is_known = is_known || self.has_identical_parameters(group[0], *function)?;
        }
        if !is_known && let Some(group) = self.matching_signatures(lists, *function, index)? {
          groups.push(group);
        }
      }
    }
    if !groups.is_empty() {
      return Some(groups.into_iter().map(|group| self.matched_function(group)).collect());
    }
    // Without a common signature, only one of the types can have several of them.
    let mut overloaded = lists.iter().filter(|list| list.len() > 1);
    let main = match (overloaded.next(), overloaded.next()) {
      (_, Some(_)) => return Some(vec![]),
      (main, None) => main.unwrap_or(&lists[0]),
    };
    let others = lists.iter().filter(|list| !std::ptr::eq(*list, main));
    let others: Vec<_> = others.map(|list| list[0]).collect();
    let mut combined = vec![];
    for function in main {
      let group = [&[*function], others.as_slice()].concat();
      let is_generic = |function: &usize| self.inference.functions[*function].type_params.is_some();
      let generic: Vec<_> = group.iter().copied().filter(is_generic).collect();
      for other in generic.iter().skip(1) {
        if !self.has_identical_type_params(generic[0], *other)? {
          return Some(vec![]);
        }
      }
      combined.push(self.combined_function(&group)?);
    }
    Some(combined)
  }

  /// A signature and the ones that go with it in the other lists. The inner option is none if one of the lists has none.
  fn matching_signatures(&mut self, lists: &[Vec<usize>], function: usize, index: usize) -> Option<Option<Vec<usize>>> {
    if self.inference.functions[function].type_params.is_some() {
      // A generic signature only goes with the same ones, and its result is the one of all of them.
      if index > 0 {
        return Some(None);
      }
      for others in &lists[1..] {
        let mut is_matched = false;
        for other in others {
          is_matched = is_matched || self.has_identical_signature(function, *other)?;
        }
        if !is_matched {
          return Some(None);
        }
      }
      return Some(Some(vec![function]));
    }
    let mut group = vec![function];
    for (position, others) in lists.iter().enumerate() {
      if position != index {
        match self.matching_signature(function, others)? {
          Some(other) if group.contains(&other) => {}
          Some(other) => group.push(other),
          None => return Some(None),
        }
      }
    }
    Some(Some(group))
  }

  /// The signature that has the same parameters as another one, or else one that also accepts all of its arguments.
  fn matching_signature(&mut self, function: usize, others: &[usize]) -> Option<Option<usize>> {
    let is_generic = |symbols: &Self, other: usize| symbols.inference.functions[other].type_params.is_some();
    let others: Vec<_> = others
      .iter()
      .copied()
      .filter(|other| !is_generic(self, *other))
      .collect();
    for other in &others {
      if self.has_identical_parameters(function, *other)? {
        return Some(Some(*other));
      }
    }
    let known = self.inference.functions[function].clone();
    let params = self.arguments(&known)?;
    for other in others {
      let signature = self.inference.functions[other].clone();
      let accepted = self.arguments(&signature)?;
      let mut is_matched = accepted.required() <= params.required();
      if is_matched && let (Some(own), Some(receiver)) = (self.receiver(&known), self.receiver(&signature)) {
        is_matched = self.is_related(Relation::Subtype, &own?, &receiver?)?;
      }
      for index in 0..params.count() {
        if !is_matched {
          break;
        }
        is_matched = match (params.at(index), accepted.at(index)) {
          (Some(ty), Some(accepted)) => self.is_related(Relation::Subtype, &ty?, &accepted?)?,
          // TypeScript reads a missing parameter as `any`.
          _ => true,
        };
      }
      if is_matched {
        return Some(Some(other));
      }
    }
    Some(None)
  }

  /// The signature of functions with the parameters of the first one.
  fn matched_function(&mut self, group: Vec<usize>) -> usize {
    if let [function] = group.as_slice() {
      return *function;
    }
    if let Some(Some(known)) = self.inference.combined_functions.get(&group) {
      return *known;
    }
    let signature = Signature {
      parts: group.clone(),
      ..self.inference.functions[group[0]].clone()
    };
    let function = self.inference.add_signature(signature);
    self.inference.combined_functions.insert(group, Some(function));
    function
  }

  /// The signature that needs an argument for all of these functions. All generic functions have the same type parameters.
  fn combined_function(&mut self, group: &[usize]) -> Option<usize> {
    if let Some(known) = self.inference.combined_functions.get(group) {
      return *known;
    }
    let signature = self.combined_functions(group);
    let function = signature.map(|signature| self.inference.add_signature(signature));
    self.inference.combined_functions.insert(group.to_vec(), function);
    function
  }

  fn combined_functions(&mut self, group: &[usize]) -> Option<Signature<'a>> {
    self.inference.spend()?;
    let signatures: Vec<_> = group
      .iter()
      .map(|function| self.inference.functions[*function].clone())
      .collect();
    // The type parameters come from a function whose parameters use them.
    let generic = signatures.iter().enumerate();
    let generic = generic.filter_map(|(position, signature)| Some((position, signature.type_params?)));
    let generic: Vec<_> = generic.collect();
    if generic.is_empty() {
      return self.combined_with(group, &signatures, None);
    }
    let mut bases = generic.into_iter();
    bases.find_map(|base| self.combined_with(group, &signatures, Some(base)))
  }

  /// The combined signature with the type parameters of one of the functions.
  fn combined_with(
    &mut self,
    group: &[usize],
    signatures: &[Signature<'a>],
    base: Option<(usize, &'a TsTypeParamDecl)>,
  ) -> Option<Signature<'a>> {
    let mut combined: Option<Parameters> = None;
    for (position, function) in group.iter().enumerate() {
      let function = match base {
        Some((_, params)) if signatures[position].type_params.is_some() => self.renamed_signature(*function, params)?,
        _ => *function,
      };
      let signature = self.inference.functions[function].clone();
      if self.rest_list(&signature).is_some() {
        return None;
      }
      let arguments = self.arguments(&signature)?;
      let part = |index: usize, ty: Option<Type>| {
        let function = position;
        vec![Part { function, index, ty }]
      };
      let count = arguments.count() - usize::from(arguments.rest.is_some());
      let required = arguments.required();
      let list = (0..count).map(|index| part(index, arguments.at(index).flatten()));
      let parameters = Parameters {
        list: list.collect(),
        required,
        optionals: (0..count).map(|index| index >= required).collect(),
        rest: arguments.rest.clone().map(|ty| part(count, ty)),
      };
      combined = Some(match combined {
        Some(known) => known.combined(&parameters),
        None => parameters,
      });
    }
    let Parameters {
      list, optionals, rest, ..
    } = combined?;
    let owner = base.map(|(position, _)| position);
    let mut params = vec![];
    for (parts, is_optional) in list.into_iter().zip(optionals) {
      params.push(self.combined_parameter(signatures, owner, parts, is_optional, false)?);
    }
    if let Some(parts) = rest {
      params.push(self.combined_parameter(signatures, owner, parts, false, true)?);
    }
    let own = &signatures[owner.unwrap_or(0)];
    // Only the scope of this function tells what the type of `this` is.
    let has_receiver = |signature: &Signature| signature.receiver.is_some();
    let is_foreign = |(index, signature): (usize, &Signature)| index != owner.unwrap_or(0) && has_receiver(signature);
    if signatures.iter().enumerate().any(is_foreign) {
      return None;
    }
    Some(Signature {
      annotation: own.annotation,
      block: own.block,
      declaration: signatures[0].declaration.clone(),
      params,
      parts: group.to_vec(),
      receiver: own.receiver,
      type_params: base.map(|(_, params)| params),
      ..Default::default()
    })
  }

  /// A parameter that accepts what all of these types have in common.
  fn combined_parameter(
    &mut self,
    signatures: &[Signature<'a>],
    owner: Option<usize>,
    parts: Vec<Part>,
    is_optional: bool,
    is_rest: bool,
  ) -> Option<Parameter<'a>> {
    let known = |symbols: &mut Self, ty: Type| {
      let ty = if is_rest {
        symbols.shape(Shape::array(Some(ty)))
      } else {
        ty
      };
      Parameter {
        is_rest,
        ..Parameter::with_type(ty, is_optional)
      }
    };
    let is_any = |part: &Part| part.ty.as_ref().is_some_and(Type::is_any);
    if parts.iter().any(is_any) {
      // Together with `any`, no type parameter is left.
      return Some(known(self, Type::Any));
    }
    if owner.is_none() && parts.iter().any(|part| part.ty.is_none()) {
      // Without type parameters, the result can still be known.
      return Some(known(self, Type::Other));
    }
    let mut generic: Vec<(Part, Type)> = vec![];
    let mut others = vec![];
    // The type of a parameter such as `Partial<T>` waits for the type argument.
    let mut waiting = None;
    for part in parts {
      let Some(ty) = part.ty.clone() else {
        if waiting.is_some() || Some(part.function) != owner {
          return None;
        }
        waiting = Some(part);
        continue;
      };
      if ty == Type::Unknown {
        continue;
      }
      if self.parameters_of(&ty).is_empty() || signatures[part.function].type_params.is_none() {
        others.push(Some(ty));
        continue;
      }
      let mut is_known = false;
      for (known, other) in &mut generic {
        if known.ty == part.ty || self.is_identical(other, &ty)? {
          is_known = true;
          if Some(part.function) == owner {
            *known = part.clone();
          }
          break;
        }
      }
      if !is_known {
        generic.push((part, ty));
      }
    }
    // Two places of a type parameter in an intersection tell nothing.
    let is_naked = |ty: &Type| ty.members().iter().any(|ty| ty.as_parameter().is_some());
    if generic.iter().filter(|(_, ty)| is_naked(ty)).count() > 1 {
      return None;
    }
    let position = generic.iter().position(|(part, _)| Some(part.function) == owner);
    if (position.is_none() || waiting.is_some()) && !generic.is_empty() {
      return None;
    }
    let own = waiting.or_else(|| position.map(|position| generic.remove(position).0));
    others.extend(generic.into_iter().map(|(_, ty)| Some(ty)));
    let limit = if others.is_empty() {
      None
    } else {
      Some(self.intersection(others)?)
    };
    let Some(own) = own else {
      return Some(known(self, limit.unwrap_or(Type::Unknown)));
    };
    let owner = own.function;
    let declared = &signatures[owner].params;
    let param = declared.get(own.index).or(declared.last())?.clone();
    let annotation = param.annotation?;
    let annotation = match (param.is_rest, is_rest) {
      (true, false) => self.element_annotation(signatures[owner].block, annotation)?,
      (false, true) => return None,
      _ => annotation,
    };
    Some(Parameter {
      annotation: Some(annotation),
      is_optional,
      is_rest,
      limit,
      ..param
    })
  }

  /// The type arguments of a combined signature for one of its functions.
  fn arguments_of_part(&mut self, combined: &Signature<'a>, function: usize, scope: usize) -> Option<Selection> {
    let part = &self.inference.functions[function];
    let (block, type_params) = (part.block, part.type_params);
    let scope = match (type_params, combined.type_params) {
      (Some(own), Some(params)) => {
        let args = params.params.iter();
        let args: Vec<_> = args
          .map(|param| self.type_argument(scope, &param.name.to_id()).flatten())
          .collect();
        self.apply(block, own, &args)
      }
      _ => block,
    };
    Some(Selection { function, scope })
  }

  /// The result of any of the functions that make a signature.
  pub(super) fn result_of_parts(&mut self, site: &CallSite<'a>, selection: Selection) -> Option<Type> {
    let combined = self.inference.functions[selection.function].clone();
    let mut results = vec![];
    for function in &combined.parts {
      let part = self.arguments_of_part(&combined, *function, selection.scope)?;
      results.push(self.selected_result(site, part));
    }
    self.union_of_results(results)
  }

  /// The method of `(string | number)[]` that a program calls for a value of the type `string[] | number[]`. TypeScript only
  /// looks at it if the methods of the arrays have no signature in common.
  pub(super) fn shared_array_method(&mut self, block: usize, callee: &'a Expr) -> Option<Type> {
    let member = match skip_assertions(callee) {
      Expr::Member(member) => member,
      Expr::OptChain(chain) => chain.base.as_member()?,
      _ => return None,
    };
    let name = match &member.prop {
      MemberProp::Ident(name) => name.sym.clone(),
      MemberProp::Computed(key) => match self.names(block, &key.expr) {
        Names::Known(name) => name,
        _ => return None,
      },
      MemberProp::PrivateName(_) => return None,
    };
    let ty = self.expression_type(block, &member.obj)?.without_nullish();
    let mut elements = vec![];
    let mut is_readonly = false;
    for ty in ty.members() {
      let Type::Object(scope) = ty.plain() else { return None };
      if !self.inference.shapes.get(scope)?.is_list() {
        return None;
      }
      is_readonly |= !self.is_mutable_list(ty);
      elements.push(self.element(ty));
    }
    let shape = Shape {
      is_readonly,
      ..Shape::array(Type::union(elements))
    };
    let list = self.shape(shape);
    self.member(&list, &name)
  }
}
