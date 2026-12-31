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

//! The names that a program and its namespaces declare, to tell whether an
//! alias such as `import V = A.x` refers to a value or only to a type.
//!
//! TypeScript merges a class or a function with a namespace. If the namespace
//! only declares a type `x`, a static member or an assigned property `x` still
//! makes the alias a value. `inference` finds those members and the names of
//! computed ones.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::{DUMMY_SP, Span, Spanned, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::{find_pat_ids, number::ToJsString};
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use crate::inference::{
  Base, Binding, Field, FlowTypes, FunctionBody, Graph, Inference, KeyKind, Names, Parameter, Shape, SignatureOrigin,
  Type, TypeName, Value, Variable, VariableKind, WrittenTypes, address, parameter_name, pattern_annotation,
  pattern_ids, private_name, string_name, variable_names,
};
use crate::local_declarations::{LocalDeclaration, LocalDeclarations};
use crate::possible_enums::{HiddenEnums, UnknownReads};
use crate::type_only::{HoistedVars, entity_root, is_instantiated_namespace, is_instantiated_namespace_body};

/// A name and the scope that declares it. Scope zero is the program.
pub(crate) type Key = (usize, Atom);

/// A namespace shares its exported members across declarations. Each block
/// also has private bindings and its own enclosing lexical scope.
struct Block {
  parent: usize,
  exports: usize,
}

#[derive(Default)]
pub(crate) struct ResolvedNames {
  pub types: HashSet<Atom>,
  pub type_exports: HashSet<Span>,
  pub constants: EnumConstants,
  pub merged_types: HashSet<Span>,
  pub properties: NamespaceProperties,
  /// The aliases such as `import V = A.x`, for which it is not known whether `x` has a value, by the positions of their
  /// last names.
  pub possible_aliases: HashMap<Span, PossibleAlias>,
  /// The positions of the top-level ones.
  pub possible_names: HashMap<Atom, Span>,
  /// The top-level aliases of a script that surely have a value. Other scripts can use them, too.
  pub script_values: HashSet<Atom>,
}

/// An alias that might be only a type.
pub(crate) struct PossibleAlias {
  /// The alias that reads the member, which is another one for `W` in `import V = A.x; import W = V`.
  pub source: Span,
  pub in_namespace: bool,
  /// Whether the object is only declared, so that it might not exist.
  pub is_ambient: bool,
  /// The value of a member that a function has at first, although the program does not declare it.
  pub built_in: Option<Lit>,
}

/// Associate each physical block with the shared receiver of its namespace, including dotted declarations.
#[derive(Default)]
pub(crate) struct NamespaceProperties {
  blocks: HashMap<Span, usize>,
  constructors: HashMap<usize, Constructor>,
  derived: HashSet<usize>,
}

/// A class or a function that a namespace can add properties to.
#[derive(Default)]
struct Constructor {
  name: Atom,
  /// The position of the name in the declaration.
  span: Span,
  /// The number of the arguments that it expects.
  length: usize,
  is_ambient: bool,
  is_class: bool,
}

impl NamespaceProperties {
  /// The first value of a property that an export replaces, because the receiver of a namespace block has it as a
  /// function. A class and a function in strict mode have no own `caller` and `arguments`, and the ones of other
  /// functions cannot change, so an existing property with such a name receives an ordinary assignment.
  pub fn replaced_built_in(&self, block: Span, name: &Atom) -> Option<Lit> {
    let is_replaced = matches!(name.as_str(), "name" | "length");
    is_replaced.then(|| self.built_in_of(*self.blocks.get(&block)?, name))?
  }

  /// The first value of a property that a function has. Its name has the position of the declaration, because SWC can
  /// still rename it.
  fn built_in_of(&self, scope: usize, name: &Atom) -> Option<Lit> {
    let constructor = self.constructors.get(&scope)?;
    match name.as_str() {
      "name" => {
        let name = Str::from(constructor.name.clone());
        let span = constructor.span;
        Some(Str { span, ..name }.into())
      }
      "length" => Some(Number::from(constructor.length as f64).into()),
      name if is_function_property(name) && !constructor.is_class => Some(Null { span: DUMMY_SP }.into()),
      _ => None,
    }
  }

  /// Whether the receiver of a namespace block is also a class or a function.
  pub fn is_constructor(&self, block: Span) -> bool {
    self
      .blocks
      .get(&block)
      .is_some_and(|scope| self.constructors.contains_key(scope))
  }

  /// Whether an assignment might not create an own property. A base class can
  /// have a setter or a read-only property, also one installed at runtime.
  pub fn needs_own_property(&self, block: Span, name: &Atom) -> bool {
    name == "__proto__"
      || (is_function_property(name) && self.is_constructor(block))
      || self
        .blocks
        .get(&block)
        .is_some_and(|scope| self.derived.contains(scope))
  }
}

/// The number of parameters before the first one that is optional at runtime.
fn expected_arguments<'a>(params: impl IntoIterator<Item = &'a Pat>) -> usize {
  let params = params.into_iter();
  let params = params.filter(|pat| !matches!(pat, Pat::Ident(id) if id.sym == "this"));
  params.take_while(|pat| !pat.is_assign() && !pat.is_rest()).count()
}

fn class_length(class: &Class) -> usize {
  let constructor = class.body.iter().find_map(|member| match member {
    ClassMember::Constructor(constructor) if constructor.body.is_some() => Some(constructor),
    _ => None,
  });
  let params = constructor.iter().flat_map(|constructor| &constructor.params);
  let is_expected = |param: &&ParamOrTsParamProp| match param {
    ParamOrTsParamProp::Param(param) => !param.pat.is_assign() && !param.pat.is_rest(),
    ParamOrTsParamProp::TsParamProp(param) => param.param.is_ident(),
  };
  params.take_while(is_expected).count()
}

/// The properties that each function has and that an assignment does not replace.
pub(crate) fn is_function_property(name: &str) -> bool {
  matches!(name, "name" | "length" | "caller" | "arguments")
}

#[derive(Default)]
pub(crate) struct Symbols<'a> {
  unresolved: SyntaxContext,
  types: HashSet<Key>,
  const_enums: HashSet<usize>,
  type_imports: HashSet<Key>,
  values: HashSet<Key>,
  aliases: HashMap<Key, Alias<'a>>,
  namespaces: HashMap<Key, usize>,
  /// Explicit namespaces and whether they contribute a value to type queries, including an erased constant enum.
  namespace_declarations: HashMap<Key, bool>,
  /// The export tables of actual namespaces, distinct from the static members of a class or function.
  namespace_scopes: HashSet<usize>,
  blocks: HashMap<usize, Block>,
  block_scopes: HashMap<Span, usize>,
  member_types: Vec<(Key, Span)>,
  properties: NamespaceProperties,
  next_scope: usize,
  /// The functions, and the scope that declares each of them.
  functions: HashMap<usize, usize>,
  /// The computed names of static members.
  class_keys: HashMap<usize, Vec<ClassKey<'a>>>,
  statics: HashSet<Key>,
  /// The classes and functions with a computed member.
  computed_statics: HashSet<usize>,
  /// Those with a member whose name has an unknown type.
  unknown_statics: HashSet<usize>,
  /// The names of members that may exist, depending on a type that is not known.
  possible_statics: HashSet<Key>,
  /// The types whose names may also belong to a member.
  possible_values: HashSet<Key>,
  /// The aliases of such types that run before the object exists, so that they cannot have a value.
  unreachable: HashMap<Key, Key>,
  pub flow: Graph<'a>,
  pub flow_types: FlowTypes,
  pub inference: Inference<'a>,
}

struct Alias<'a> {
  block: usize,
  id: &'a Ident,
  /// The position of the last name.
  member: Span,
  path: Vec<Atom>,
}

#[derive(Clone, Copy)]
pub(crate) struct ClassKey<'a> {
  pub block: usize,
  pub expr: &'a Expr,
  /// Whether it is the property of an assignment such as `F[k] = 1`.
  pub is_assigned: bool,
}

/// The scope of the original TypeScript program, before lowering or erasing any declarations.
#[derive(Clone, Copy)]
pub(crate) struct ProgramScope {
  pub global: bool,
  pub unresolved: SyntaxContext,
}

impl<'a> Symbols<'a> {
  /// The declarations of a program, without the ones in functions.
  pub fn new(body: &'a [ModuleItem], scope: ProgramScope, written_types: &'a WrittenTypes) -> Self {
    let mut symbols = Self {
      unresolved: scope.unresolved,
      ..Default::default()
    };
    symbols.inference.global_scope = scope.global.then_some(0);
    symbols.inference.written_types = Some(written_types);
    symbols.collect(body, 0, 0, false, scope.global);
    symbols.namespace_members();
    symbols
  }

  /// The declarations of a program, and the ones in functions that some names depend on.
  pub fn with_local_declarations(
    body: &'a [ModuleItem],
    scope: ProgramScope,
    declarations: &'a LocalDeclarations,
    written_types: &'a WrittenTypes,
  ) -> Self {
    let mut symbols = Self::new(body, scope, written_types);
    crate::inference::read_program(&mut symbols, body, None);
    for (namespace, declaration) in declarations {
      symbols.local_declaration(*namespace, declaration);
    }
    symbols
  }

  /// Names that belong to a statement outside of any function, below the level of the program or a namespace.
  fn block_declarations(&mut self, block: usize, stmt: &'a Stmt) {
    if let Stmt::Decl(decl) = stmt {
      return self.block_declaration(block, decl);
    }
    match stmt {
      Stmt::For(ForStmt {
        init: Some(VarDeclOrExpr::VarDecl(var)),
        ..
      }) => self.variables(block, None, var, false),
      Stmt::ForIn(ForInStmt {
        left: ForHead::VarDecl(var),
        ..
      }) => {
        for decl in &var.decls {
          self.variable(block, None, &decl.name, Value::Key, variable_kind(var.kind, false));
        }
      }
      Stmt::ForOf(ForOfStmt {
        left: ForHead::VarDecl(var),
        right,
        is_await,
        ..
      }) => {
        for decl in &var.decls {
          let kind = variable_kind(var.kind, false);
          self.variable(block, None, &decl.name, Value::Element(right, *is_await), kind);
        }
      }
      _ => {}
    }
    for_each_child(stmt, &mut |stmt| self.block_declarations(block, stmt));
  }

  fn block_declaration(&mut self, block: usize, decl: &'a Decl) {
    match decl {
      Decl::Class(class) => {
        let scope = self.new_scope();
        self.bind(&class.ident, Binding::Object(scope));
        self.class(block, scope, Some(&class.ident), &class.class);
        self.merge_class(&class.ident);
      }
      Decl::Fn(function) => {
        let scope = match self.inference.bindings.get(&function.ident.to_id()) {
          Some(Binding::Object(scope)) => *scope,
          _ => self.new_scope(),
        };
        self.bind(&function.ident, Binding::Object(scope));
        self.inference.signature(
          block,
          scope,
          &function.ident,
          FunctionBody::Function(&function.function),
        );
      }
      Decl::TsEnum(enumeration) => {
        let scope = match self.inference.bindings.get(&enumeration.id.to_id()) {
          Some(Binding::Object(scope)) => *scope,
          _ => self.new_scope(),
        };
        self.bind(&enumeration.id, Binding::Object(scope));
        if enumeration.is_const {
          self.const_enums.insert(scope);
        }
        self.inference.enumeration(block, scope, enumeration, false);
      }
      Decl::TsInterface(interface) => self.interface(block, interface),
      Decl::TsTypeAlias(alias) => {
        self
          .inference
          .type_names
          .insert(alias.id.to_id(), TypeName::Alias(block, alias));
      }
      Decl::Var(var) => self.variables(block, None, var, false),
      Decl::TsModule(_) | Decl::Using(_) => {}
    }
  }

  fn bind(&mut self, id: &Ident, binding: Binding<'a>) {
    self.inference.bindings.entry(id.to_id()).or_insert(binding);
  }

  /// A class and a merged namespace share the same runtime object.
  pub fn class(&mut self, block: usize, scope: usize, name: Option<&Ident>, class: &'a Class) {
    self.inference.class_scopes.insert(address(class), scope);
    self.inference.classes.insert(scope, (block, class));
    self.statics.insert((scope, "prototype".into()));
    let instance = self.new_scope();
    self.add_this_types(crate::inference::this_types_of_class(class), instance);
    if let Some(params) = &class.type_params {
      self.inference.class_params.insert(scope, params);
      self.type_parameters(block, params);
      if let Some(param) = params.params.first() {
        self.inference.class_of_parameter.insert(param.name.to_id(), scope);
      }
      let mut constructors = class.body.iter().filter_map(|member| match member {
        ClassMember::Constructor(constructor) => Some(constructor),
        _ => None,
      });
      let constructor = match (constructors.next(), constructors.next()) {
        (Some(constructor), None) => Some(constructor.params.iter().map(Parameter::of_constructor).collect()),
        (None, _) if class.super_class.is_none() => Some(vec![]),
        _ => None,
      };
      let constructor = constructor.map(|params| (block, params));
      self.inference.constructors.insert(scope, constructor);
    }
    let mut shapes = [Shape::default(), Shape::default()];
    let mut has_private_names = false;
    if let Some(base) = class.super_class.as_deref()
      && !matches!(base.unwrap_parens(), Expr::Lit(Lit::Null(_)))
    {
      self.properties.derived.insert(scope);
      shapes[0].bases.push((block, Base::Class(base)));
      let args = class.super_type_params.as_deref();
      shapes[1].bases.push((block, Base::Instance(base, args)));
    }
    for member in &class.body {
      let (key, is_static) = match member {
        ClassMember::AutoAccessor(accessor) => match &accessor.key {
          swc_ecma_ast::Key::Public(key) => (key, accessor.is_static),
          swc_ecma_ast::Key::Private(name) => {
            has_private_names |= !accessor.is_static;
            let shape = &mut shapes[usize::from(!accessor.is_static)];
            shape.declare_private(private_name(name), Field::Class(block, member));
            continue;
          }
        },
        ClassMember::ClassProp(prop) => (&prop.key, prop.is_static && !prop.is_abstract),
        ClassMember::Constructor(constructor) => {
          for param in &constructor.params {
            if let ParamOrTsParamProp::TsParamProp(param) = param {
              let Some(id) = parameter_name(param) else { continue };
              shapes[1].declare(id.sym.clone(), Field::Parameter(block, param));
            }
          }
          continue;
        }
        ClassMember::Method(method) => {
          let declaration = SignatureOrigin::new(class.body.as_ptr() as usize, name);
          let declarations = &mut self.inference.method_declarations;
          declarations.insert(address(&*method.function), declaration);
          (&method.key, method.is_static)
        }
        ClassMember::TsIndexSignature(signature) => {
          shapes[usize::from(!signature.is_static)]
            .indexes
            .add_signature(block, signature);
          continue;
        }
        ClassMember::PrivateMethod(method) => {
          has_private_names |= !method.is_static;
          let shape = &mut shapes[usize::from(!method.is_static)];
          shape.declare_private(private_name(&method.key), Field::Class(block, member));
          continue;
        }
        ClassMember::PrivateProp(prop) => {
          has_private_names |= !prop.is_static;
          let name = private_name(&prop.key);
          if prop.type_ann.is_none() && prop.value.is_none() {
            let owner = if prop.is_static { scope } else { instance };
            self.inference.assigned_fields.insert((owner, name.clone()), scope);
          }
          let shape = &mut shapes[usize::from(!prop.is_static)];
          shape.declare_private(name, Field::Class(block, member));
          continue;
        }
        _ => continue,
      };
      let shape = &mut shapes[usize::from(!is_static)];
      match member_name(key) {
        MemberName::Known(name) => {
          if is_static {
            self.statics.insert((scope, name.clone()));
          }
          if is_number_name(key) {
            shape.key_kinds.insert(name.clone(), KeyKind::Number);
          }
          if let ClassMember::ClassProp(prop) = member
            && prop.type_ann.is_none()
            && prop.value.is_none()
            && !prop.declare
            && !prop.is_abstract
          {
            let owner = if is_static { scope } else { instance };
            self.inference.assigned_fields.insert((owner, name.clone()), scope);
          }
          shape.declare(name, Field::Class(block, member));
        }
        MemberName::Entity(expr) => {
          if is_static {
            let keys = self.class_keys.entry(scope).or_default();
            keys.push(ClassKey {
              block,
              expr,
              is_assigned: false,
            });
          }
          shape.computed.push((block, expr, Field::Class(block, member)));
        }
        MemberName::Other => {
          if is_static {
            self.computed_statics.insert(scope);
          }
        }
      }
    }
    let [mut statics, mut members] = shapes;
    statics.class = Some(scope);
    members.is_instance = true;
    members.class = Some(instance);
    members.has_private_names = has_private_names;
    self.inference.shapes.insert(scope, statics);
    if class.type_params.is_some() {
      self.inference.generic_members.insert(instance, members.clone());
    }
    self.inference.shapes.insert(instance, members);
    self.inference.instances.insert(scope, instance);
    if let Some(params) = &class.type_params
      && let Some(first) = params.params.first()
    {
      let args = params
        .params
        .iter()
        .map(|param| Some(Type::Parameter(param.name.to_id())));
      let object = (first.name.to_id(), args.collect());
      self.inference.generic_objects.insert(instance, object);
    }
  }

  fn collect(&mut self, body: &'a [ModuleItem], block: usize, exports: usize, ambient: bool, global: bool) {
    for item in body {
      self.inference.declaring = body.as_ptr() as usize;
      let scope = match item {
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(_)) => exports,
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) if import.is_export => exports,
        _ if ambient => exports,
        _ => block,
      };
      let decl = match item {
        ModuleItem::Stmt(Stmt::Decl(decl)) => decl,
        ModuleItem::Stmt(stmt) => {
          self.block_declarations(block, stmt);
          if global {
            let mut vars = HoistedVars(vec![]);
            stmt.visit_with(&mut vars);
            for id in vars.0 {
              let key = (exports, id.sym.clone());
              self.inference.global_properties.insert(id.sym.clone());
              self.inference.exported.insert(key.clone(), id.to_id());
              self.values.insert(key);
            }
          }
          continue;
        }
        ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => &export.decl,
        ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultDecl(export)) => {
          match &export.decl {
            DefaultDecl::TsInterfaceDecl(interface) => {
              self.types.insert((scope, interface.id.sym.clone()));
              self.interface(block, interface);
            }
            DefaultDecl::Class(ClassExpr { ident: Some(id), class }) => {
              let exports = self.value_scope(scope, id);
              self.constructor(exports, id, class_length(class), ambient, true);
              self.class(block, exports, Some(id), class);
              self.merge_class(id);
            }
            DefaultDecl::Fn(FnExpr {
              ident: Some(id),
              function,
            }) => {
              self.function(block, scope, id, FunctionBody::Function(function), ambient);
            }
            _ => {}
          }
          continue;
        }
        ModuleItem::ModuleDecl(ModuleDecl::Import(import)) => {
          for specifier in &import.specifiers {
            let type_only =
              import.type_only || matches!(specifier, ImportSpecifier::Named(named) if named.is_type_only);
            let key = (scope, specifier.local().sym.clone());
            if type_only {
              self.type_imports.insert(key.clone());
              self.types.insert(key);
            } else {
              self.values.insert(key);
            }
          }
          continue;
        }
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => {
          let key = (scope, import.id.sym.clone());
          if import.is_type_only {
            self.type_imports.insert(key.clone());
            self.types.insert(key);
          } else if let TsModuleRef::TsEntityName(name) = &import.module_ref {
            if global {
              self.inference.global_properties.insert(import.id.sym.clone());
            }
            self.bind(&import.id, Binding::Alias(block, name));
            self.inference.exported.insert(key.clone(), import.id.to_id());
            let mut target = vec![];
            let mut name = name;
            let member = match name {
              TsEntityName::Ident(id) => id.span,
              TsEntityName::TsQualifiedName(qualified) => qualified.right.span,
            };
            while let TsEntityName::TsQualifiedName(q) = name {
              target.push(q.right.sym.clone());
              name = &q.left;
            }
            target.push(entity_root(name).sym.clone());
            target.reverse();
            let alias = Alias {
              block,
              id: &import.id,
              member,
              path: target,
            };
            self.aliases.insert(key, alias);
          } else {
            self.values.insert(key);
          }
          continue;
        }
        _ => continue,
      };
      if global {
        let properties = &mut self.inference.global_properties;
        match decl {
          Decl::Fn(function) => {
            properties.insert(function.ident.sym.clone());
          }
          Decl::Var(var) if var.kind == VarDeclKind::Var => {
            properties.extend(find_pat_ids::<_, Ident>(&**var).into_iter().map(|id| id.sym));
          }
          _ => {}
        }
      }
      match decl {
        Decl::TsInterface(interface) => {
          let augmented = if global {
            Some(interface.id.sym.clone())
          } else if self
            .inference
            .global_scope
            .and_then(|scope| self.object(&(scope, "Intl".into())))
            == Some(scope)
          {
            Some(format!("Intl.{}", interface.id.sym).into())
          } else {
            None
          };
          if let Some(name) = augmented {
            self
              .inference
              .augmentations
              .entry(name)
              .or_default()
              .push((block, interface));
          }
          let key = (scope, interface.id.sym.clone());
          // All declarations of a namespace share an exported interface.
          let known = self.inference.exported_types.get(&key);
          if let Some(TypeName::Interface(known)) = known.and_then(|known| self.inference.type_names.get(known)) {
            let known = TypeName::Interface(*known);
            self.inference.type_names.insert(interface.id.to_id(), known);
          }
          self.declare_type(scope, &interface.id);
          self.interface(block, interface);
          if let Some(class) = self.object(&key) {
            self.merge_interface(class, &interface.id.to_id());
          }
        }
        Decl::TsTypeAlias(alias) => {
          self.declare_type(scope, &alias.id);
          self
            .inference
            .type_names
            .insert(alias.id.to_id(), TypeName::Alias(block, alias));
        }
        Decl::TsModule(namespace) => {
          if let TsModuleName::Ident(id) = &namespace.id {
            if scope != 0 && !namespace.declare && !is_instantiated_namespace(namespace) {
              self.member_types.push(((scope, id.sym.clone()), id.span));
            }
            if namespace.global {
              let exports = self.inference.global_scope.unwrap_or_else(|| self.new_scope());
              self.inference.global_scope = Some(exports);
              self.namespace_body(block, exports, namespace.body.as_ref(), true);
              continue;
            }
            self.namespace(block, scope, id, namespace.body.as_ref(), ambient || namespace.declare);
          }
        }
        Decl::Class(class) => {
          let exports = self.value_scope(scope, &class.ident);
          let is_ambient = ambient || class.declare;
          self.constructor(exports, &class.ident, class_length(&class.class), is_ambient, true);
          self.class(block, exports, Some(&class.ident), &class.class);
          self.merge_class(&class.ident);
          let interface = self.inference.exported_types.get(&(scope, class.ident.sym.clone()));
          if let Some(interface) = interface.cloned() {
            self.merge_interface(exports, &interface);
          }
        }
        Decl::Fn(function) => {
          self.function(
            block,
            scope,
            &function.ident,
            FunctionBody::Function(&function.function),
            ambient || function.declare,
          );
        }
        Decl::TsEnum(enumeration) => {
          let owner = self.value_scope(scope, &enumeration.id);
          self.namespace_scopes.insert(owner);
          if enumeration.is_const {
            self.const_enums.insert(owner);
          }
          let names = enumeration
            .members
            .iter()
            .map(|member| (owner, enum_member_name(member)));
          self.values.extend(names);
          self.inference.enumeration(block, owner, enumeration, ambient);
        }
        Decl::Var(var) => {
          let is_exported = scope != block;
          for decl in &var.decls {
            let function = match decl.init.as_deref() {
              Some(Expr::Arrow(arrow)) => Some(FunctionBody::Arrow(arrow)),
              Some(Expr::Fn(function)) => Some(FunctionBody::Function(&function.function)),
              _ => None,
            };
            if let (Pat::Ident(id), Some(function)) = (&decl.name, function)
              && id.type_ann.is_none()
            {
              self.function(block, scope, id, function, false);
            } else {
              if matches!(item, ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(_))) || ambient || var.declare {
                // The type of such a variable does not depend on the code after it.
                let index = self.inference.variables.len();
                self.inference.exported_variables.insert(index);
              }
              self.declarator(block, Some(scope), decl, variable_kind(var.kind, is_exported));
            }
          }
        }
        Decl::Using(using) => {
          let ids = using.decls.iter().flat_map(|decl| find_pat_ids::<_, Ident>(&decl.name));
          self.values.extend(ids.map(|id| (scope, id.sym)));
        }
      }
    }
  }

  fn declare_type(&mut self, scope: usize, id: &Ident) {
    let key = (scope, id.sym.clone());
    if scope != 0 {
      self.member_types.push((key.clone(), id.span));
    }
    self.inference.exported_types.insert(key.clone(), id.to_id());
    self.types.insert(key);
  }

  /// The object that a name of the program or of a namespace shares with a merged namespace.
  fn exports(&mut self, name: Key) -> usize {
    if let Some(&scope) = self.namespaces.get(&name) {
      return scope;
    }
    let scope = self.new_scope();
    self.namespaces.insert(name, scope);
    scope
  }

  fn constructor(&mut self, scope: usize, id: &Ident, length: usize, is_ambient: bool, is_class: bool) {
    let constructor = Constructor {
      name: id.sym.clone(),
      span: id.span,
      length,
      is_ambient,
      is_class,
    };
    self.properties.constructors.insert(scope, constructor);
  }

  /// The last declaration of an overloaded function is the one with a body.
  fn function(&mut self, block: usize, scope: usize, id: &Ident, function: FunctionBody<'a>, is_ambient: bool) {
    let exports = self.value_scope(scope, id);
    self.functions.insert(exports, scope);
    self.constructor(exports, id, expected_arguments(function.params()), is_ambient, false);
    self.inference.signature(block, exports, id, function);
  }

  fn interface(&mut self, block: usize, interface: &'a TsInterfaceDecl) {
    let id = interface.id.to_id();
    let scope = match self.inference.type_names.get(&id) {
      Some(TypeName::Interface(scope)) => *scope,
      _ => self.new_scope(),
    };
    self.inference.type_names.insert(id, TypeName::Interface(scope));
    self
      .inference
      .interfaces
      .entry(scope)
      .or_default()
      .push((block, interface));
    let mut shape = self.inference.shapes.remove(&scope).unwrap_or_default();
    shape.is_interface = true;
    self.add_this_types(crate::inference::this_types_of_interface(interface), scope);
    let bases = interface.extends.iter().map(|base| (block, Base::Interface(base)));
    shape.bases.extend(bases);
    self
      .inference
      .add_members(&mut shape, block, Some(&interface.id), &interface.body.body);
    self.inference.shapes.insert(scope, shape);
    self.merge_class(&interface.id);
  }

  /// An interface adds members to the objects of a class with the same name.
  fn merge_class(&mut self, id: &Ident) {
    let id = id.to_id();
    if let Some(Binding::Object(class)) = self.inference.bindings.get(&id) {
      self.merge_interface(*class, &id);
    }
  }

  fn merge_interface(&mut self, class: usize, interface: &Id) {
    let inference = &mut self.inference;
    let (Some(TypeName::Interface(interface)), Some(instance)) =
      (inference.type_names.get(interface), inference.instances.get(&class))
    else {
      return;
    };
    let (interface, instance) = (interface, instance);
    inference.merged_classes.insert(*interface, class);
    inference.interface_of_class.insert(class, *interface);
    if let Some(params) = inference.class_params.get(&class) {
      // The members of the interface depend on its own type parameters.
      let args = params.params.iter();
      let args: Vec<_> = args.map(|param| Some(Type::Parameter(param.name.to_id()))).collect();
      let instance = *instance;
      if let Some(mut shape) = inference.generic_members.get(&instance).cloned() {
        self.add_merged_interfaces(class, &mut shape, &args);
        self.inference.shapes.insert(instance, shape);
      }
    } else if let Some(shape) = inference.shapes.get_mut(instance) {
      let is_known = |(_, base): &(usize, Base)| matches!(base, Base::Object(object) if object == interface);
      if !shape.bases.iter().any(is_known) {
        shape.bases.push((0, Base::Object(*interface)));
      }
      // Both can declare the same method, whose signatures belong together.
      if let [Some(own), Some(other)] = inference.shapes.get_disjoint_mut([instance, interface]) {
        own.merge_methods(other);
      }
    }
  }

  pub fn is_unresolved(&self, id: &Ident) -> bool {
    id.ctxt == self.unresolved
  }

  /// Whether a name belongs to no code of the program, and no other script can declare it.
  pub fn is_foreign(&self, block: usize, id: &Ident) -> bool {
    let is_known = crate::inference::library_has_value(&id.sym) || !self.is_script();
    is_known && self.is_unresolved(id) && !self.is_declared(&self.lookup(block, &id.sym, true))
  }

  /// Whether the program declares a name in this block or around it.
  pub fn is_declared(&self, key: &Key) -> bool {
    self.values.contains(key) || self.aliases.contains_key(key) || self.type_imports.contains(key)
  }

  /// Only the first name of an alias is a lexical lookup. Subsequent
  /// segments must be exports of the resolved namespace.
  pub fn lookup(&self, mut block: usize, name: &Atom, qualified: bool) -> Key {
    while let Some(scope) = self.blocks.get(&block) {
      for id in [block, scope.exports] {
        let key = (id, name.clone());
        // Interfaces and type aliases do not shadow the namespace in A.x.
        if self.values.contains(&key)
          || self.aliases.contains_key(&key)
          || self.namespaces.contains_key(&key)
          || self.type_imports.contains(&key)
          || (!qualified && self.types.contains(&key))
        {
          return key;
        }
      }
      block = scope.parent;
    }
    let root = (0, name.clone());
    if let Some(global) = self.inference.global_scope
      && global != 0
      && !self.is_declared(&root)
      && !self.namespaces.contains_key(&root)
      && (qualified || !self.types.contains(&root))
    {
      let key = (global, name.clone());
      if self.is_declared(&key) || self.types.contains(&key) || self.namespaces.contains_key(&key) {
        return key;
      }
    }
    root
  }

  fn namespace(&mut self, parent: usize, scope: usize, id: &Ident, body: Option<&'a TsNamespaceBody>, ambient: bool) {
    let name = (scope, id.sym.clone());
    let instantiated = body.is_some_and(is_instantiated_namespace_body);
    let has_value = instantiated || body.is_some_and(|body| crate::type_only::namespace_has_value(body, true));
    *self.namespace_declarations.entry(name.clone()).or_default() |= has_value;
    if has_value && Some(scope) == self.inference.global_scope {
      self.inference.global_properties.insert(id.sym.clone());
    }
    // An ambient namespace emits no initializer, but may describe a real
    // external object. Its members are implicitly exported.
    if instantiated {
      self.values.insert(name.clone());
    } else {
      self.types.insert(name.clone());
    }
    // Allocate one export scope per merged namespace and a fresh private
    // scope for each declaration.
    let exports = self.exports(name);
    self.namespace_scopes.insert(exports);
    self.bind(id, Binding::Object(exports));
    self.namespace_body(parent, exports, body, ambient);
  }

  fn namespace_body(&mut self, parent: usize, exports: usize, body: Option<&'a TsNamespaceBody>, ambient: bool) {
    let block = self.new_scope();
    self.blocks.insert(block, Block { parent, exports });
    match body {
      Some(TsNamespaceBody::TsModuleBlock(body)) => {
        self.properties.blocks.insert(body.span, exports);
        self.block_scopes.insert(body.span, block);
        self.collect(
          &body.body,
          block,
          exports,
          ambient,
          Some(exports) == self.inference.global_scope,
        );
      }
      Some(TsNamespaceBody::TsNamespaceDecl(child)) => {
        if !child.declare && !is_instantiated_namespace_body(&child.body) {
          self.member_types.push(((exports, child.id.sym.clone()), child.id.span));
        }
        self.properties.blocks.insert(child.span, exports);
        self.namespace(block, exports, &child.id, Some(&child.body), ambient || child.declare);
      }
      None => {}
    }
  }

  /// Populate the value side after all merged declarations have been collected. Types and private names have no entry.
  fn namespace_members(&mut self) {
    let mut scopes: HashSet<_> = self.blocks.values().map(|block| block.exports).collect();
    scopes.extend(self.inference.global_scope);
    if scopes.is_empty() {
      return;
    }
    for &scope in &scopes {
      self.inference.shapes.entry(scope).or_insert_with(Shape::object);
    }
    let mut cache = HashMap::new();
    let aliases: Vec<_> = self
      .aliases
      .keys()
      .filter(|key| scopes.contains(&key.0) && !matches!(self.resolve((*key).clone(), &mut cache), Target::Type(_)))
      .cloned()
      .collect();
    let erased_namespaces = self
      .namespace_declarations
      .iter()
      .filter_map(|(key, has_value)| (*has_value && !self.values.contains(key)).then_some(key));
    for key in self.values.iter().chain(&aliases).chain(erased_namespaces) {
      if !scopes.contains(&key.0)
        || (Some(key.0) == self.inference.global_scope && !self.inference.global_properties.contains(&key.1))
      {
        continue;
      }
      let field = match (self.inference.exported.get(key), self.object(key)) {
        (Some(id), _) => Field::Binding(id.clone()),
        (_, Some(object)) => Field::Known(Some(Type::Object(object))),
        _ => Field::Known(None),
      };
      if let Some(shape) = self.inference.shapes.get_mut(&key.0) {
        shape.names.entry(key.1.clone()).or_insert(field);
      }
    }
  }

  /// The private scope of a namespace declaration.
  pub fn namespace_block(&self, body: Span) -> Option<usize> {
    self.block_scopes.get(&body).copied()
  }

  pub fn new_scope(&mut self) -> usize {
    self.next_scope += 1;
    self.next_scope
  }

  /// The object of a declared name, such as a nested namespace.
  pub fn object(&self, key: &Key) -> Option<usize> {
    self.namespaces.get(key).copied()
  }

  /// The constant enums that the namespaces of the program export, also as aliases, by their keys.
  pub fn constant_enums_of_namespaces(&self, cache: &mut HashMap<Key, Target>) -> Vec<(Key, usize)> {
    let mut enums = vec![];
    for (key, scope) in &self.namespaces {
      if self.namespace_scopes.contains(&key.0) && self.const_enums.contains(scope) {
        enums.push((key.clone(), *scope));
      }
    }
    for key in self.aliases.keys() {
      if self.namespace_scopes.contains(&key.0)
        && let Target::Namespace(scope) = self.resolve(key.clone(), cache)
        && self.const_enums.contains(&scope)
      {
        enums.push((key.clone(), scope));
      }
    }
    enums
  }

  /// Whether a name of a namespace belongs to a constant enum of the program.
  pub fn is_constant_enum(&self, key: &Key) -> bool {
    self.object(key).is_some_and(|scope| self.const_enums.contains(&scope))
  }

  /// The namespaces in each namespace.
  pub fn child_namespaces(&self) -> HashMap<usize, Vec<usize>> {
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    for (key, scope) in &self.namespaces {
      children.entry(key.0).or_default().push(*scope);
    }
    children
  }

  /// Whether other scripts share the names of the program.
  pub fn is_script(&self) -> bool {
    self.inference.global_scope == Some(0)
  }

  /// The function whose property an assignment such as `F.x = 1` declares. TypeScript looks for it in the same namespace, or in the program.
  pub fn assigned_function(&self, block: usize, lexical: Option<Span>, mut object: &Expr) -> Option<usize> {
    let mut path = vec![];
    let root = loop {
      match object {
        Expr::Ident(id) => break id,
        Expr::Member(MemberExpr { obj, prop, .. }) => {
          path.push(match prop {
            MemberProp::Ident(name) => name.sym.clone(),
            MemberProp::Computed(key) => match &*key.expr {
              Expr::Lit(Lit::Str(name)) => string_name(&name.value),
              _ => return None,
            },
            MemberProp::PrivateName(_) => return None,
          });
          object = obj;
        }
        _ => return None,
      }
    };
    let key = self.lookup(block, &root.sym, true);
    let mut scope = self.object(&key)?;
    let exports = self.blocks.get(&block).map(|scope| scope.exports);
    let is_shadowed = match self.inference.bindings.get(&root.to_id()) {
      Some(Binding::Object(object)) => *object != scope,
      // The TypeScript binder checks the immediate block and then the declaring container. A separate loop head between them is skipped.
      Some(Binding::Variable(index)) => {
        lexical.is_none_or(|span| span.contains(self.inference.variables[*index].pat.span()))
      }
      Some(_) => true,
      None => !self.is_unresolved(root),
    };
    if is_shadowed || (key.0 != block && Some(key.0) != exports) || self.aliases.contains_key(&key) {
      return None;
    }
    for name in path.into_iter().rev() {
      scope = self.object(&(scope, name))?;
    }
    self.functions.contains_key(&scope).then_some(scope)
  }

  /// The computed names of the static members of a class.
  pub fn class_keys(&self, scope: usize) -> Vec<ClassKey<'a>> {
    self.class_keys.get(&scope).cloned().unwrap_or_default()
  }

  /// The object of a class, an enum or a function.
  pub fn declared_object(&self, id: &Ident) -> Option<usize> {
    match self.inference.bindings.get(&id.to_id())? {
      Binding::Object(scope) => Some(*scope),
      _ => None,
    }
  }

  /// In the code of a generic function or class, its type parameters stand for themselves.
  pub(crate) fn type_parameters(&mut self, block: usize, params: &'a TsTypeParamDecl) {
    let params = params.params.iter();
    let params = params.map(|param| (param.name.to_id(), param.constraint.as_deref()));
    self.inference.add_type_params(block, params);
  }

  /// Declare the parameters and the variables of a function whose body is read.
  pub fn function_locals(&mut self, block: usize, function: FunctionBody<'a>, args: Option<&'a [ExprOrSpread]>) {
    if let Some(params) = function.type_params() {
      self.type_parameters(block, params);
    }
    for (index, pat) in function.params().into_iter().enumerate() {
      let arg = args.and_then(|args| args.get(index));
      let value = match arg {
        Some(ExprOrSpread { spread: None, expr }) if pattern_annotation(pat).is_none() && pat.is_ident() => {
          Value::Expr(expr)
        }
        _ => Value::Parameter {
          is_contextual: args.is_some() || self.flow.positions.contains_key(&function.address()),
          place: args.is_none().then(|| (function.address(), index)),
        },
      };
      self.variable(block, None, pat, value, VariableKind::Local);
    }
    match function {
      FunctionBody::Arrow(arrow) => {
        if let ArrowFunctionBody::FunctionBody(body) = &*arrow.body {
          self.block_locals(block, &body.stmts);
        }
      }
      FunctionBody::Constructor(constructor) => {
        if let Some(body) = &constructor.body {
          self.block_locals(block, &body.stmts);
        }
      }
      FunctionBody::Function(function) => {
        if let Some(body) = &function.body {
          self.block_locals(block, &body.stmts);
        }
      }
    }
  }

  /// Declare a part of a function in the namespace around it. Nothing calls the function here.
  fn local_declaration(&mut self, namespace: Option<Span>, declaration: &'a LocalDeclaration) {
    let block = namespace
      .and_then(|body| self.namespace_block(body))
      .unwrap_or_default();
    match declaration {
      LocalDeclaration::Param(pat) => {
        let value = Value::Parameter {
          is_contextual: false,
          place: None,
        };
        self.variable(block, None, pat, value, VariableKind::Local);
      }
      LocalDeclaration::Stmt(stmt) => self.block_locals(block, std::slice::from_ref(stmt)),
    }
  }

  pub fn block_locals(&mut self, block: usize, stmts: &'a [Stmt]) {
    stmts.iter().for_each(|stmt| self.block_declarations(block, stmt));
  }

  /// Whether a class or a function is only declared, so that it might not exist at runtime.
  pub fn is_ambient(&self, scope: usize) -> bool {
    let constructor = self.properties.constructors.get(&scope);
    constructor.is_some_and(|constructor| constructor.is_ambient)
  }

  /// Whether a name comes from an import of types.
  pub fn is_type_import(&self, block: usize, id: &Ident) -> bool {
    let block = if self.is_unresolved(id) { block } else { 0 };
    self.type_imports.contains(&self.lookup(block, &id.sym, false))
  }

  /// The scope around a namespace block or around the arguments of a generic type.
  pub fn parent_block(&self, block: usize) -> Option<usize> {
    self.blocks.get(&block).map(|scope| scope.parent)
  }

  /// A scope for the code of a function or a class field, in which `this` has a type.
  pub fn receiver_scope(&mut self, parent: usize, receiver: Option<Type>) -> usize {
    let scope = self.type_scope(parent);
    self
      .inference
      .initializer_receivers
      .extend(receiver.map(|ty| (scope, ty)));
    scope
  }

  /// A scope for the arguments of a generic type.
  pub fn type_scope(&mut self, parent: usize) -> usize {
    let scope = self.new_scope();
    self.blocks.insert(scope, Block { parent, exports: scope });
    scope
  }

  pub fn add_possible_static(&mut self, scope: usize, name: Atom) {
    self.possible_statics.insert((scope, name));
  }

  pub fn add_static(&mut self, scope: usize, name: Atom) {
    self.statics.insert((scope, name));
  }

  pub fn add_computed_static(&mut self, scope: usize) {
    self.computed_statics.insert(scope);
  }

  pub fn add_unknown_static(&mut self, scope: usize) {
    self.unknown_statics.insert(scope);
  }

  fn has_global_value(&self, name: &Atom) -> bool {
    crate::inference::library_has_value(name)
      || self.inference.global_scope.is_some_and(|scope| {
        let key = (scope, name.clone());
        self.is_declared(&key) || self.inference.global_properties.contains(name)
      })
  }

  /// A type-only namespace has no receiver for a value query. A script namespace extends the library object.
  pub fn uses_library_value(&self, block: usize, id: &Ident) -> bool {
    if !crate::inference::is_library_namespace(&id.sym) {
      return false;
    }
    let key = self.lookup(block, &id.sym, true);
    self.namespace_declarations.contains_key(&key)
      && (self.is_unresolved(id) || self.declared_object(id) == self.object(&key))
      && (Some(key.0) == self.inference.global_scope || !self.is_declared(&key))
  }

  /// A type can come from the standard library, an export of the file, or both.
  pub fn qualified_member(&self, block: usize, name: &TsQualifiedName) -> (Option<Atom>, Option<Key>) {
    let mut path = vec![];
    let mut root = &name.left;
    while let TsEntityName::TsQualifiedName(part) = root {
      path.push(part.right.sym.clone());
      root = &part.left;
    }
    self.type_member(block, entity_root(root), path, &name.right.sym)
  }

  /// Follow the qualifier from its lexical root, then look up the last member in the type space.
  pub fn type_member(&self, block: usize, id: &Ident, path: Vec<Atom>, name: &Atom) -> (Option<Atom>, Option<Key>) {
    // Declarations in the library table have no syntax context. A local namespace cannot shadow their references.
    if id.ctxt == SyntaxContext::empty() {
      return (
        crate::inference::is_library_namespace(&id.sym).then(|| id.sym.clone()),
        None,
      );
    }
    let key = self.lookup(block, &id.sym, true);
    if !self.is_unresolved(id)
      && !self.is_library_root(&key)
      && self.aliases.get(&key).map(|alias| alias.id.to_id()) != Some(id.to_id())
      && self.declared_object(id) != self.object(&key)
    {
      return (None, None);
    }
    let target = self.resolve_path(key, Some(path), &mut HashMap::new());
    let member = self
      .member_key(&target, name)
      .filter(|key| self.inference.exported_types.contains_key(key));
    let namespace = match target {
      Target::Library(root) => Some(root),
      _ => None,
    };
    (namespace, member)
  }

  fn is_library_root(&self, key: &Key) -> bool {
    crate::inference::is_library_namespace(&key.1)
      && !self.aliases.contains_key(key)
      && !self.type_imports.contains(key)
      && (!self.values.contains(key) || self.inference.exported.contains_key(key) || self.object(key).is_some())
      && (!self.namespace_declarations.contains_key(key)
        || key.1 != "globalThis" && Some(key.0) == self.inference.global_scope)
  }

  /// A qualified alias needs a namespace. A variable, class or type alone cannot hide a library namespace.
  fn qualifier(&self, name: &Atom, target: Target) -> Target {
    if crate::inference::is_library_namespace(name) {
      let scope = match &target {
        Target::Library(_) => return target,
        Target::Namespace(scope) => Some(*scope),
        Target::Type(key) => self.object(key),
        _ => None,
      };
      if !scope.is_some_and(|scope| self.namespace_scopes.contains(&scope)) {
        return Target::Library(name.clone());
      }
    }
    target
  }

  /// A file can add members to a library namespace and values to library types.
  fn library_member(&self, root: &Atom, name: &Atom) -> Option<Key> {
    let global = self.inference.global_scope?;
    let scope = if root == "globalThis" {
      global
    } else {
      self.object(&(global, root.clone()))?
    };
    let key = (scope, name.clone());
    (self.is_declared(&key) || self.types.contains(&key) || self.namespaces.contains_key(&key)).then_some(key)
  }

  /// Keep the export scope even when a namespace itself has no runtime value.
  fn member_key(&self, target: &Target, name: &Atom) -> Option<Key> {
    let scope = match target {
      Target::Namespace(scope) => *scope,
      Target::Type(key) => self.object(key)?,
      Target::Library(root) => return self.library_member(root, name),
      _ => return None,
    };
    // The global object refers to itself. An explicit namespace on it supplies the nested declarations.
    if name == "globalThis"
      && let Some(global) = self.inference.global_scope
    {
      let key = (global, name.clone());
      if self.object(&key) == Some(scope) {
        return Some(key);
      }
    }
    Some((scope, name.clone()))
  }

  /// Resolve an alias before following the caller's remaining members. A provisional value breaks cycles. Completed entries retain the namespace for subsequent lookups.
  fn resolve(&self, key: Key, cache: &mut HashMap<Key, Target>) -> Target {
    self.resolve_path(key, None, cache)
  }

  /// A path is stored from the last member back to its root. Even an empty path can qualify a type.
  fn resolve_path(&self, key: Key, path: Option<Vec<Atom>>, cache: &mut HashMap<Key, Target>) -> Target {
    enum Step {
      Root(Key),
      Lookup(Key),
      Member(Atom),
      Qualify(Atom),
      Finish(Key),
    }
    let mut steps = match path {
      Some(path) => path.into_iter().map(Step::Member).chain([Step::Root(key)]).collect(),
      None => vec![Step::Lookup(key)],
    };
    let mut result = Target::Value;
    while let Some(step) = steps.pop() {
      match step {
        Step::Root(key) => {
          if self.is_library_root(&key) {
            result = Target::Library(key.1);
          } else {
            if self.aliases.contains_key(&key) && crate::inference::is_library_namespace(&key.1) {
              steps.push(Step::Qualify(key.1.clone()));
            }
            steps.push(Step::Lookup(key));
          }
        }
        Step::Lookup(key) => {
          let global = Some(key.0) == self.inference.global_scope;
          result = if global && self.is_library_root(&key) && self.namespaces.contains_key(&key) {
            Target::Library(key.1)
          } else if self.values.contains(&key) {
            self
              .namespaces
              .get(&key)
              .copied()
              .map_or(Target::Value, Target::Namespace)
          } else if let Some(target) = self.unreachable.get(&key) {
            Target::Type(target.clone())
          } else if let Some(known) = cache.get(&key) {
            known.clone()
          } else if let Some(Alias { block, path, .. }) = self.aliases.get(&key) {
            cache.insert(key.clone(), Target::Value);
            steps.push(Step::Finish(key));
            steps.extend(path[1..].iter().rev().cloned().map(Step::Member));
            let key = self.lookup(*block, &path[0], path.len() > 1);
            steps.push(if path.len() > 1 {
              Step::Root(key)
            } else {
              Step::Lookup(key)
            });
            continue;
          } else if self.possible_values.contains(&key) {
            Target::Possible(key)
          } else if (key.0 == 0 || global)
            && crate::inference::is_library_namespace(&key.1)
            && !self.types.contains(&key)
            && !self.namespaces.contains_key(&key)
          {
            Target::Library(key.1)
          } else if global && crate::inference::library_has_value(&key.1) {
            self.object(&key).map_or(Target::Value, Target::Namespace)
          } else if self.types.contains(&key)
            || ((key.0 == 0 || global) && crate::inference::library_type_only("globalThis", &key.1))
          {
            Target::Type(key)
          } else {
            Target::Value
          };
        }
        Step::Qualify(name) => result = self.qualifier(&name, result),
        Step::Member(name) => {
          if let Some(key) = self.member_key(&result, &name) {
            if let Target::Library(root) = &result
              && crate::inference::library_has_member(root, &name)
              && !self.is_declared(&key)
            {
              result = self.object(&key).map_or(Target::Value, Target::Namespace);
            } else {
              steps.push(Step::Lookup(key));
            }
          } else if let Target::Library(root) = result {
            result = if crate::inference::library_type_only(&root, &name) {
              Target::Type((0, name))
            } else if root == "globalThis" && crate::inference::is_library_namespace(&name) {
              Target::Library(name)
            } else {
              Target::Value
            };
          } else if let Target::Possible(key) = result {
            result = Target::Type(key);
          }
        }
        Step::Finish(key) => {
          cache.insert(key, result.clone());
        }
      }
    }
    result
  }

  fn value_scope(&mut self, scope: usize, id: &Ident) -> usize {
    let name = (scope, id.sym.clone());
    self.values.insert(name.clone());
    let exports = self.exports(name);
    self.bind(id, Binding::Object(exports));
    exports
  }

  fn variable(&mut self, block: usize, scope: Option<usize>, pat: &'a Pat, value: Value<'a>, kind: VariableKind) {
    let index = self.inference.variables.len();
    self.inference.variables.push(Variable {
      block,
      pat,
      value,
      kind,
    });
    if let Value::Parameter {
      place: Some((function, _)),
      ..
    } = value
    {
      let variables = &mut self.inference.parameter_variables;
      variables.entry(function).or_default().push(index);
    }
    let mut names = variable_names(pat);
    for id in names.iter() {
      let binding = Binding::Variable(index);
      self.inference.bindings.entry(id.clone()).or_insert(binding);
      if let Some(scope) = scope {
        let key = (scope, id.0.clone());
        self.inference.exported.insert(key.clone(), id.clone());
        self.values.insert(key);
      }
    }
    // The patterns have types, too, see `PatternPart`.
    names.extend(pattern_ids(pat));
    self.inference.variable_names.push(names.into());
  }

  fn declarator(&mut self, block: usize, scope: Option<usize>, decl: &'a VarDeclarator, kind: VariableKind) {
    let value = decl.init.as_deref().map_or(Value::None, Value::Expr);
    self.variable(block, scope, &decl.name, value, kind);
  }

  fn variables(&mut self, block: usize, scope: Option<usize>, var: &'a VarDecl, is_exported: bool) {
    let kind = variable_kind(var.kind, is_exported);
    var
      .decls
      .iter()
      .for_each(|decl| self.declarator(block, scope, decl, kind));
  }
}

fn variable_kind(kind: VarDeclKind, is_exported: bool) -> VariableKind {
  match kind {
    VarDeclKind::Const => VariableKind::Const,
    VarDeclKind::Let if !is_exported => VariableKind::Local,
    _ => VariableKind::Other,
  }
}

pub(crate) enum MemberName<'a> {
  Known(Atom),
  /// Its type can name the member.
  Entity(&'a Expr),
  /// TypeScript does not look at the value of another expression.
  Other,
}

pub(crate) fn member_name(key: &PropName) -> MemberName<'_> {
  MemberName::Known(match key {
    PropName::BigInt(value) => value.value.to_string().into(),
    PropName::Computed(computed) => return computed_name(&computed.expr),
    PropName::Ident(id) => id.sym.clone(),
    PropName::Num(value) => value.value.to_js_string().into(),
    PropName::Str(value) => string_name(&value.value),
  })
}

fn is_number_name(key: &PropName) -> bool {
  match key {
    PropName::Computed(key) => matches!(&*key.expr, Expr::Lit(Lit::Num(_))),
    key => key.is_num(),
  }
}

pub(crate) fn computed_name(expr: &Expr) -> MemberName<'_> {
  MemberName::Known(match expr {
    Expr::Lit(Lit::Num(value)) => value.value.to_js_string().into(),
    Expr::Lit(Lit::Str(value)) => string_name(&value.value),
    Expr::Tpl(template) if template.exprs.is_empty() => match &template.quasis[0].cooked {
      Some(text) => string_name(text),
      None => return MemberName::Other,
    },
    expr if is_entity(expr) => return MemberName::Entity(expr),
    _ => return MemberName::Other,
  })
}

/// `k`, `K.b` or `K?.b`.
fn is_entity(mut expr: &Expr) -> bool {
  loop {
    let member = match expr {
      Expr::Ident(_) => return true,
      Expr::Member(member) => member,
      Expr::OptChain(OptChainExpr { base, .. }) => match &**base {
        OptChainBase::Member(member) => member,
        OptChainBase::Call(_) => return false,
      },
      _ => return false,
    };
    if !member.prop.is_ident() {
      return false;
    }
    expr = &member.obj;
  }
}

pub(crate) fn enum_member_name(member: &TsEnumMember) -> Atom {
  match &member.id {
    TsEnumMemberId::Ident(id) => id.sym.clone(),
    TsEnumMemberId::Str(s) => string_name(&s.value),
  }
}

/// Calls a function for each statement that is directly inside another one.
pub(crate) fn for_each_child<'a>(stmt: &'a Stmt, visit: &mut impl FnMut(&'a Stmt)) {
  match stmt {
    Stmt::Block(block) => block.stmts.iter().for_each(visit),
    Stmt::DoWhile(stmt) => visit(&stmt.body),
    Stmt::For(stmt) => visit(&stmt.body),
    Stmt::ForIn(stmt) => visit(&stmt.body),
    Stmt::ForOf(stmt) => visit(&stmt.body),
    Stmt::If(stmt) => {
      visit(&stmt.cons);
      stmt.alt.as_deref().into_iter().for_each(visit);
    }
    Stmt::Labeled(stmt) => visit(&stmt.body),
    Stmt::Switch(stmt) => stmt.cases.iter().flat_map(|case| &case.cons).for_each(visit),
    Stmt::Try(stmt) => {
      let handler = stmt.handler.iter().flat_map(|handler| &handler.body.stmts);
      let finalizer = stmt.finalizer.iter().flat_map(|block| &block.stmts);
      stmt.block.stmts.iter().chain(handler).chain(finalizer).for_each(visit);
    }
    Stmt::While(stmt) => visit(&stmt.body),
    Stmt::With(stmt) => visit(&stmt.body),
    _ => {}
  }
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Target {
  Library(Atom),
  Namespace(usize),
  /// A type with the name of a member that may exist.
  Possible(Key),
  /// The type itself, after following the aliases.
  Type(Key),
  Value,
}

/// The aliases that the program uses as values. An export such as `export = V` also accepts a type.
struct ValueUses<'s, 'a> {
  symbols: &'s Symbols<'a>,
  /// The aliases by the names of their declarations.
  aliases: HashMap<Id, Key>,
  block: usize,
  cache: HashMap<Key, Target>,
  used: HashSet<Key>,
}

impl<'s, 'a> ValueUses<'s, 'a> {
  fn new(symbols: &'s Symbols<'a>) -> Self {
    let aliases = symbols.aliases.iter();
    Self {
      symbols,
      aliases: aliases.map(|(key, alias)| (alias.id.to_id(), key.clone())).collect(),
      block: 0,
      cache: HashMap::new(),
      used: HashSet::new(),
    }
  }

  /// The alias that a name refers to. SWC can leave the reference unresolved.
  fn alias(&self, id: &Ident) -> Option<Key> {
    if let Some(key) = self.aliases.get(&id.to_id()) {
      return Some(key.clone());
    }
    if !self.symbols.is_unresolved(id) {
      return None;
    }
    let key = self.symbols.lookup(self.block, &id.sym, true);
    self.symbols.aliases.contains_key(&key).then_some(key)
  }

  /// The namespace that a name refers to.
  fn namespace(&mut self, id: &Ident) -> Option<usize> {
    if let Some(Binding::Object(scope)) = self.symbols.inference.bindings.get(&id.to_id()) {
      return Some(*scope);
    }
    let key = match self.alias(id) {
      Some(key) => key,
      None if self.symbols.is_unresolved(id) => self.symbols.lookup(self.block, &id.sym, true),
      None => return None,
    };
    self.exports(key)
  }

  fn exports(&mut self, key: Key) -> Option<usize> {
    match self.symbols.resolve(key, &mut self.cache) {
      Target::Namespace(scope) => Some(scope),
      _ => None,
    }
  }

  /// Follow a chain such as `A.B.V` from its root, and visit the rest of the expression.
  fn chain(&mut self, mut expr: &Expr) {
    let mut names = vec![];
    let root = loop {
      let member = match expr {
        Expr::Member(member) => member,
        Expr::OptChain(OptChainExpr { base, .. }) if base.is_member() => match &**base {
          OptChainBase::Member(member) => member,
          OptChainBase::Call(_) => break expr,
        },
        Expr::Paren(e) => {
          expr = &e.expr;
          continue;
        }
        _ => break expr,
      };
      names.push(match &member.prop {
        MemberProp::Computed(key) => {
          key.visit_with(self);
          match computed_name(&key.expr) {
            MemberName::Known(name) => Some(name),
            _ => None,
          }
        }
        MemberProp::Ident(name) => Some(name.sym.clone()),
        MemberProp::PrivateName(_) => None,
      });
      expr = &member.obj;
    };
    let Expr::Ident(id) = root else {
      return root.visit_with(self);
    };
    id.visit_with(self);
    let mut scope = self.namespace(id);
    for name in names.into_iter().rev() {
      let (Some(exports), Some(name)) = (scope, name) else {
        return;
      };
      scope = self.member((exports, name));
    }
  }

  /// The use of a member of a namespace. Returns the namespace that it is.
  fn member(&mut self, key: Key) -> Option<usize> {
    if self.symbols.aliases.contains_key(&key) {
      self.used.insert(key.clone());
    }
    self.exports(key)
  }

  /// `{ V } = N` reads members of a namespace.
  fn pattern(&mut self, props: &[ObjectPatProp], value: &Expr) {
    let Expr::Ident(id) = value.unwrap_parens() else {
      return;
    };
    let Some(exports) = self.namespace(id) else { return };
    for prop in props {
      let name = match prop {
        ObjectPatProp::Assign(assign) => assign.key.sym.clone(),
        ObjectPatProp::KeyValue(pair) => match member_name(&pair.key) {
          MemberName::Known(name) => name,
          _ => continue,
        },
        ObjectPatProp::Rest(_) => continue,
      };
      self.member((exports, name));
    }
  }

  /// Whether an exported expression can be a type: a name, or a member of a namespace. An interface has no members, so `V.length` needs a value.
  fn is_type_name(&mut self, mut expr: &Expr) -> bool {
    let mut names = vec![];
    while let Expr::Member(MemberExpr {
      obj,
      prop: MemberProp::Ident(name),
      ..
    }) = expr
    {
      names.push(&name.sym);
      expr = obj;
    }
    let Expr::Ident(id) = expr else { return false };
    let Some(root) = self.alias(id) else {
      let scope = if names.is_empty() { None } else { self.namespace(id) };
      return scope.is_none_or(|scope| self.is_type_path(Target::Namespace(scope), names));
    };
    let target = self.symbols.resolve(root, &mut self.cache);
    self.is_type_path(target, names)
  }

  /// Whether each of the names, from the last one on, is a member of a namespace.
  fn is_type_path(&mut self, mut target: Target, names: Vec<&Atom>) -> bool {
    for name in names.into_iter().rev() {
      target = match target {
        Target::Namespace(scope) => self.symbols.resolve((scope, name.clone()), &mut self.cache),
        Target::Possible(key) | Target::Type(key) => match self.symbols.object(&key) {
          Some(scope) => self.symbols.resolve((scope, name.clone()), &mut self.cache),
          None => return false,
        },
        Target::Library(_) | Target::Value => return true,
      };
    }
    true
  }
}

impl Visit for ValueUses<'_, '_> {
  noop_visit_type!();

  fn visit_assign_expr(&mut self, assign: &AssignExpr) {
    if let AssignTarget::Pat(AssignTargetPat::Object(pat)) = &assign.left {
      self.pattern(&pat.props, &assign.right);
    }
    assign.visit_children_with(self);
  }

  fn visit_binding_ident(&mut self, _: &BindingIdent) {}

  fn visit_export_default_expr(&mut self, export: &ExportDefaultExpr) {
    if !self.is_type_name(&export.expr) {
      export.visit_children_with(self);
    }
  }

  fn visit_export_specifiers(&mut self, _: &[ExportSpecifier]) {}

  fn visit_expr(&mut self, expr: &Expr) {
    match expr {
      Expr::Member(_) => self.chain(expr),
      Expr::OptChain(chain) if chain.base.is_member() => self.chain(expr),
      _ => expr.visit_children_with(self),
    }
  }

  fn visit_ident(&mut self, id: &Ident) {
    self.used.extend(self.alias(id));
  }

  fn visit_ts_export_assignment(&mut self, export: &TsExportAssignment) {
    if !self.is_type_name(&export.expr) {
      export.visit_children_with(self);
    }
  }

  fn visit_ts_import_equals_decl(&mut self, _: &TsImportEqualsDecl) {}

  fn visit_ts_module_block(&mut self, body: &TsModuleBlock) {
    let block = self.symbols.namespace_block(body.span).unwrap_or(self.block);
    let parent = std::mem::replace(&mut self.block, block);
    body.visit_children_with(self);
    self.block = parent;
  }

  fn visit_var_declarator(&mut self, decl: &VarDeclarator) {
    if let (Pat::Object(pat), Some(init)) = (&decl.name, &decl.init) {
      self.pattern(&pat.props, init);
    }
    decl.visit_children_with(self);
  }
}

/// A constant enum has no runtime object. Only the values of its members survive.
#[derive(Default)]
pub(crate) struct EnumConstants {
  pub erased: HashSet<Span>,
  pub literals: HashMap<Span, Expr>,
  /// The enums that a namespace keeps for the objects without a known type.
  pub hidden: HiddenEnums,
  pub unresolved: Option<Span>,
}

impl EnumConstants {
  fn record(&mut self, span: Span, value: Option<Expr>) {
    if let Some(value) = value {
      self.literals.insert(span, value);
    } else if self.unresolved.is_none_or(|old| span.lo < old.lo) {
      self.unresolved = Some(span);
    }
  }
}

/// The names of a member such as `A.b["c"][d]`, and the variable at its start. Parentheses and assertions that keep the type
/// are no part of it. The names are none if the start is another expression.
fn member_path(mut expr: &Expr) -> Option<(&Ident, Vec<(&MemberProp, Span)>)> {
  let mut path = vec![];
  loop {
    let member = match expr {
      Expr::Ident(id) => {
        path.reverse();
        return Some((id, path));
      }
      Expr::Member(member) => member,
      Expr::OptChain(chain) => chain.base.as_member()?,
      Expr::Paren(e) => {
        expr = &e.expr;
        continue;
      }
      Expr::TsNonNull(e) => {
        expr = &e.expr;
        continue;
      }
      Expr::TsSatisfies(e) => {
        expr = &e.expr;
        continue;
      }
      _ => return None,
    };
    if member.prop.is_private_name() {
      // Only the type of the object tells something about such a member.
      return None;
    }
    path.push((&member.prop, member.span));
    expr = &member.obj;
  }
}

/// The member that names the enum of an access, also after `?.` and in parentheses or assertions that keep its type.
fn accessed_member(mut expr: &Expr) -> Option<&MemberExpr> {
  loop {
    expr = match expr {
      Expr::Member(member) => return Some(member),
      Expr::OptChain(chain) => return chain.base.as_member(),
      Expr::Paren(e) => &e.expr,
      Expr::TsNonNull(e) => &e.expr,
      Expr::TsSatisfies(e) => &e.expr,
      _ => return None,
    };
  }
}

/// The name of a member, if the code has it.
pub(crate) fn written_name(prop: &MemberProp) -> Option<Atom> {
  match prop {
    MemberProp::Computed(key) => match computed_name(key.expr.unwrap_parens()) {
      MemberName::Known(name) => Some(name),
      _ => None,
    },
    MemberProp::Ident(id) => Some(id.sym.clone()),
    MemberProp::PrivateName(_) => None,
  }
}

/// What the variable at the start of a member stands for.
enum Receiver {
  Enum(usize),
  /// A namespace or an alias, whose members have names in the program.
  Key(Key),
  /// Only its type tells something.
  Other,
}

/// The constant enums of a file.
#[derive(Default)]
struct ConstantEnums {
  ids: HashSet<Id>,
  /// The names of all of their members.
  members: HashSet<Atom>,
}

impl Visit for ConstantEnums {
  noop_visit_type!();

  fn visit_ts_enum_decl(&mut self, decl: &TsEnumDecl) {
    if decl.is_const {
      self.ids.insert(decl.id.to_id());
      self.members.extend(decl.members.iter().map(enum_member_name));
    }
  }
}

/// Finds the members of constant enums that only types can tell, e.g. `N[key].A` or `variable.E.A`, and the functions around
/// them.
struct TypedUses<'s, 'a> {
  block: usize,
  cache: HashMap<Key, Target>,
  enums: &'s ConstantEnums,
  /// The addresses of the functions around such a member.
  found: Option<HashSet<usize>>,
  /// The functions around the current position.
  functions: Vec<usize>,
  /// The names that the types can depend on.
  names: Vec<Id>,
  symbols: &'s Symbols<'a>,
}

impl TypedUses<'_, '_> {
  fn in_function(&mut self, function: usize, visit: impl FnOnce(&mut Self)) {
    self.functions.push(function);
    visit(self);
    self.functions.pop();
  }

  fn needs_types(&mut self, member: &MemberExpr) -> bool {
    let name = written_name(&member.prop);
    let is_possible = name.as_ref().is_some_and(|name| self.enums.members.contains(name));
    let Some((id, path)) = member_path(&member.obj) else {
      return is_possible;
    };
    match self.symbols.receiver_of(self.block, id, path.is_empty()) {
      Receiver::Enum(_) => name.is_none(),
      Receiver::Key(key) => {
        let names = path.iter().rev().map(|(prop, _)| written_name(prop));
        let Some(names) = names.collect::<Option<Vec<_>>>() else {
          return is_possible;
        };
        let is_declared = self.symbols.is_declared(&key);
        match self.symbols.resolve_path(key, Some(names), &mut self.cache) {
          Target::Namespace(scope) => name.is_none() && self.symbols.const_enums.contains(&scope),
          Target::Value => is_possible && is_declared,
          _ => false,
        }
      }
      Receiver::Other => is_possible && !self.symbols.is_unresolved(id) && !self.enums.ids.contains(&id.to_id()),
    }
  }
}

impl Visit for TypedUses<'_, '_> {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    self.in_function(address(arrow), |this| arrow.visit_children_with(this));
  }

  fn visit_constructor(&mut self, constructor: &swc_ecma_ast::Constructor) {
    self.in_function(address(constructor), |this| constructor.visit_children_with(this));
  }

  fn visit_function(&mut self, function: &Function) {
    self.in_function(address(function), |this| function.visit_children_with(this));
  }

  fn visit_member_expr(&mut self, member: &MemberExpr) {
    member.visit_children_with(self);
    if self.needs_types(member) {
      self.names.extend(find_ids(&member.obj));
      self.found.get_or_insert_default().extend(&self.functions);
    }
  }

  fn visit_ts_module_block(&mut self, body: &TsModuleBlock) {
    let parent = self.block;
    self.block = self.symbols.namespace_block(body.span).unwrap_or(parent);
    body.visit_children_with(self);
    self.block = parent;
  }
}

/// All names in an expression, but not the ones in its functions, which are read together with the expression.
fn find_ids(expr: &Expr) -> Vec<Id> {
  struct Ids(Vec<Id>);
  impl Visit for Ids {
    noop_visit_type!();

    fn visit_arrow_expr(&mut self, _: &ArrowExpr) {}

    fn visit_function(&mut self, _: &Function) {}

    fn visit_ident(&mut self, id: &Ident) {
      self.0.push(id.to_id());
    }
  }
  let mut ids = Ids(vec![]);
  expr.visit_with(&mut ids);
  ids.0
}

/// The object that a member of a constant enum could belong to.
enum Owner {
  Enum(usize),
  /// Something else, or `any`, which TypeScript reads at runtime, too.
  Other,
  /// The type of the object is not known.
  Unknown,
}

/// Resolve member expressions while the original bindings and the namespace graph are still available.
struct EnumUses<'s, 'a> {
  symbols: &'s mut Symbols<'a>,
  cache: &'s mut HashMap<Key, Target>,
  constants: EnumConstants,
  enums: &'s ConstantEnums,
  block: usize,
  unknown: UnknownReads,
}

impl<'a> EnumUses<'_, 'a> {
  /// The scope and the original of an expression whose type can matter.
  fn operand(&self, expr: &Expr) -> Option<(usize, &'a Expr)> {
    let operands = self.symbols.flow.operands.as_ref()?;
    operands.expressions.get(&address(expr)).copied()
  }

  /// Like TypeScript, only look at the type of a key. An assertion can name another member than the value.
  fn member_name(&mut self, prop: &MemberProp) -> Option<Atom> {
    match self.names_of(prop) {
      Names::Known(name) => Some(name),
      _ => None,
    }
  }

  fn names_of(&mut self, prop: &MemberProp) -> Names {
    if let (None, MemberProp::Computed(key)) = (written_name(prop), prop) {
      return match self.operand(&key.expr) {
        Some((block, key)) => self.symbols.key_name(block, key),
        None => Names::Unknown,
      };
    }
    written_name(prop).map_or(Names::Unknown, Names::Known)
  }

  /// The enum that the object of a member stands for.
  fn owner(&mut self, member: &MemberExpr) -> Owner {
    if let Some((id, path)) = member_path(&member.obj) {
      match self.symbols.receiver_of(self.block, id, path.is_empty()) {
        Receiver::Enum(scope) => return Owner::Enum(scope),
        Receiver::Key(key) => {
          if let Some(target) = self.follow(key, path) {
            return match target {
              Target::Namespace(scope) if self.symbols.const_enums.contains(&scope) => Owner::Enum(scope),
              // One of the keys can have several names, which can all lead to the same enum.
              Target::Value => self.owner_by_type(member),
              _ => Owner::Other,
            };
          }
        }
        Receiver::Other if self.symbols.is_imported(self.block, id) => return Owner::Other,
        Receiver::Other => {}
      }
    }
    self.owner_by_type(member)
  }

  fn owner_by_type(&mut self, member: &MemberExpr) -> Owner {
    if !written_name(&member.prop).is_some_and(|name| self.enums.members.contains(&name)) {
      return Owner::Other;
    }
    let Some((block, object)) = self.operand(&member.obj) else {
      return Owner::Other;
    };
    match self.symbols.type_of_object(block, object) {
      Some(Type::Object(scope)) if self.symbols.const_enums.contains(&scope) => Owner::Enum(scope),
      Some(_) => Owner::Other,
      None => Owner::Unknown,
    }
  }

  /// Remember the names of a member whose object has no known type.
  fn unknown_read(&mut self, member: &MemberExpr) {
    if let Some(name) = written_name(&member.prop)
      && let Some(owner) = accessed_member(&member.obj)
      // A namespace has no private names.
      && !owner.prop.is_private_name()
    {
      let enums = match self.names_of(&owner.prop) {
        Names::Known(enumeration) => vec![enumeration],
        Names::None => return,
        Names::OneOf(names) => names,
        Names::Unknown => vec![],
      };
      self.unknown.add(enums, owner, name);
    }
  }

  /// Follow the names from a namespace or an alias. The result is none if they lead to a value, of which only the type tells
  /// more.
  fn follow(&mut self, key: Key, path: Vec<(&MemberProp, Span)>) -> Option<Target> {
    let mut names = vec![];
    let mut unknown = None;
    for (prop, span) in path {
      match self.member_name(prop) {
        Some(name) => names.push(name),
        None => {
          unknown = Some(span);
          break;
        }
      }
    }
    names.reverse();
    let target = self.symbols.resolve_path(key, Some(names), self.cache);
    let Some(span) = unknown else {
      return (target != Target::Value).then_some(target);
    };
    // A namespace with only constant enums has no receiver for a dynamic property read.
    if let Target::Type(key) = &target
      && self.symbols.namespace_declarations.get(key) == Some(&true)
      && !self.symbols.values.contains(key)
    {
      self.constants.record(span, None);
    }
    Some(Target::Value)
  }
}

impl Visit for EnumUses<'_, '_> {
  noop_visit_type!();
  fn visit_member_expr(&mut self, member: &MemberExpr) {
    member.visit_children_with(self);
    match self.owner(member) {
      Owner::Enum(scope) => {
        let name = self.member_name(&member.prop);
        let value = name.and_then(|name| self.symbols.enum_literal(scope, &name));
        self.constants.record(member.span, value);
      }
      Owner::Other => {}
      Owner::Unknown => self.unknown_read(member),
    }
  }

  fn visit_ts_enum_decl(&mut self, decl: &TsEnumDecl) {
    if decl.is_const
      && self.block != 0
      && self
        .symbols
        .declared_object(&decl.id)
        .is_some_and(|scope| self.symbols.const_enums.contains(&scope))
    {
      self.constants.erased.insert(decl.id.span);
    } else {
      decl.visit_children_with(self);
    }
  }

  fn visit_ts_module_block(&mut self, body: &TsModuleBlock) {
    let parent = self.block;
    self.block = self.symbols.namespace_block(body.span).unwrap_or(parent);
    body.visit_children_with(self);
    self.block = parent;
  }
}

/// Top-level type names and the type declarations which overlap runtime members in a merged namespace.
pub(crate) fn resolve_names(module: &Module, scope: ProgramScope, required: bool) -> ResolvedNames {
  let mut enums = ConstantEnums::default();
  module.visit_with(&mut enums);
  if !required && enums.ids.is_empty() {
    return ResolvedNames::default();
  }
  let body = &module.body;
  let written_types = WrittenTypes::default();
  let mut symbols = Symbols::new(body, scope, &written_types);
  let (functions, names) = if enums.ids.is_empty() {
    (None, vec![])
  } else {
    let mut uses = TypedUses {
      block: 0,
      cache: HashMap::new(),
      enums: &enums,
      found: None,
      functions: vec![],
      names: vec![],
      symbols: &symbols,
    };
    module.visit_with(&mut uses);
    (uses.found, uses.names)
  };
  let mut merged = HashSet::new();
  let has_owners = !symbols.aliases.is_empty() && {
    let mut types = symbols.member_types.iter();
    types.any(|(key, _)| symbols.properties.constructors.contains_key(&key.0))
  };
  let is_typed = functions.is_some();
  let declarations = if has_owners || is_typed {
    crate::inference::read_program(&mut symbols, body, functions.as_ref())
  } else {
    vec![]
  };
  // The bodies of the other functions can still have constant enums.
  let missing: Vec<_> = enums
    .ids
    .iter()
    .cloned()
    .chain(names)
    .filter(|id| id.1 != scope.unresolved && !symbols.inference.bindings.contains_key(id))
    .collect();
  let locals = crate::local_declarations::local_declarations(module, missing);
  for (namespace, decl) in &locals {
    symbols.local_declaration(*namespace, decl);
  }
  crate::inference::find_members(&mut symbols, &declarations, is_typed);
  if has_owners {
    symbols.add_used_types(body);
    for (key, span) in std::mem::take(&mut symbols.member_types) {
      // TypeScript resolves a qualified alias against own declarations. Inherited statics remain accessible through ordinary expressions.
      if symbols.statics.contains(&key) {
        symbols.values.insert(key);
        merged.insert(span);
      } else if symbols.unknown_statics.contains(&key.0) || symbols.possible_statics.contains(&key) {
        // The alias stays, and the generated code looks for the member.
        symbols.possible_values.insert(key);
        merged.insert(span);
      }
    }
  }
  let mut hoisted = HoistedVars(vec![]);
  body.visit_with(&mut hoisted);
  symbols.values.extend(hoisted.0.into_iter().map(|id| (0, id.sym)));
  if !symbols.possible_values.is_empty() {
    symbols.unreachable = symbols.find_unreachable();
  }
  let mut cache = HashMap::new();
  let mut types: HashSet<_> = symbols
    .types
    .iter()
    .chain(symbols.aliases.keys())
    .chain(symbols.namespaces.keys().filter(|key| {
      symbols
        .object(key)
        .is_some_and(|scope| symbols.const_enums.contains(&scope))
    }))
    .filter(|key| key.0 == 0 || Some(key.0) == symbols.inference.global_scope)
    .filter(
      |key| match symbols.resolve(symbols.lookup(0, &key.1, false), &mut cache) {
        Target::Type(_) => true,
        Target::Namespace(scope) => symbols.const_enums.contains(&scope),
        _ => false,
      },
    )
    .map(|key| key.1.clone())
    .collect();
  for item in body {
    if let ModuleItem::ModuleDecl(ModuleDecl::TsExportAssignment(export)) = item
      && let Expr::Ident(id) = &*export.expr
      && matches!(
        symbols.resolve(symbols.lookup(0, &id.sym, false), &mut cache),
        Target::Type(_)
      )
    {
      types.insert(id.sym.clone());
    }
  }
  // Erasing an overlapping namespace also hides its nested types from SWC. Keep aliases of those types erased, even alongside a live alias of the namespace itself.
  let (mut possible_aliases, mut possible_names) = (HashMap::new(), HashMap::new());
  if !merged.is_empty() {
    let mut sources = HashMap::new();
    for (key, alias) in &symbols.aliases {
      match symbols.resolve(key.clone(), &mut cache) {
        Target::Type(_) if key.0 != 0 => {
          merged.insert(alias.id.span);
        }
        Target::Possible(member) => {
          if key.0 == 0 {
            possible_names.insert(key.1.clone(), alias.member);
          }
          // An exported alias of a namespace also exists only if its target does.
          let (scope, name) = symbols.member_of(alias, &mut cache).unwrap_or(member);
          let possible = PossibleAlias {
            source: symbols.source(key, &mut sources),
            in_namespace: key.0 != 0,
            is_ambient: symbols
              .properties
              .constructors
              .get(&scope)
              .is_some_and(|constructor| constructor.is_ambient),
            built_in: symbols.properties.built_in_of(scope, &name),
          };
          possible_aliases.insert(alias.member, possible);
        }
        _ => {}
      }
    }
  }
  let mut constants = EnumConstants::default();
  if !symbols.const_enums.is_empty() {
    // An alias of the enum disappears. An alias of a member instead has the member's literal value.
    let aliases: Vec<_> = symbols
      .aliases
      .iter()
      .map(|(key, alias)| (key.clone(), alias.id.span, symbols.member_of(alias, &mut cache)))
      .collect();
    for (key, span, member) in aliases {
      if let Target::Namespace(scope) = symbols.resolve(key.clone(), &mut cache)
        && symbols.const_enums.contains(&scope)
      {
        // The normal type erasure pass preserves a public alias's namespace initializer.
        if key.0 != 0 {
          merged.insert(span);
        }
      } else if let Some((scope, name)) = member
        && symbols.const_enums.contains(&scope)
      {
        let value = symbols.enum_literal(scope, &name);
        constants.record(span, value);
      }
    }
    let mut uses = EnumUses {
      symbols: &mut symbols,
      cache: &mut cache,
      enums: &enums,
      constants,
      block: 0,
      unknown: UnknownReads::default(),
    };
    body.visit_with(&mut uses);
    let unknown = uses.unknown;
    constants = uses.constants;
    constants.hidden = unknown.hidden_enums(&mut symbols, &mut cache, body);
  }
  // A bare assignment may export a type. In a dotted expression the receiver can instead be a global value of the same name.
  let mut type_exports = HashSet::new();
  for item in body {
    let (span, expr) = match item {
      ModuleItem::ModuleDecl(ModuleDecl::TsExportAssignment(export)) => (export.span, &*export.expr),
      ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultExpr(export)) => (export.span, &*export.expr),
      _ => continue,
    };
    let mut root = expr;
    while let Expr::Member(MemberExpr {
      obj,
      prop: MemberProp::Ident(_),
      ..
    }) = root
    {
      if constants.literals.contains_key(&root.span()) {
        break;
      }
      root = obj;
    }
    if let Expr::Ident(id) = root
      && types.contains(&id.sym)
      && (expr.is_ident() || !symbols.has_global_value(&id.sym))
    {
      type_exports.insert(span);
    }
  }
  let script_values = if scope.global {
    let aliases = symbols
      .aliases
      .keys()
      .filter(|key| key.0 == 0 && !types.contains(&key.1));
    let aliases = aliases.filter(|key| !possible_names.contains_key(&key.1) && symbols.has_known_root(key));
    aliases.map(|key| key.1.clone()).collect()
  } else {
    Default::default()
  };
  ResolvedNames {
    constants,
    types,
    type_exports,
    merged_types: merged,
    properties: symbols.properties,
    possible_aliases,
    possible_names,
    script_values,
  }
}

impl Symbols<'_> {
  /// What a variable stands for at the start of a member. `is_enum` tells that the name after it is the one of a value in an
  /// enum.
  fn receiver_of(&self, block: usize, id: &Ident, is_enum: bool) -> Receiver {
    let key = self.lookup(block, &id.sym, true);
    if !self.is_unresolved(id) && self.inference.exported_types.get(&(0, id.sym.clone())) != Some(&id.to_id()) {
      match self.inference.bindings.get(&id.to_id()) {
        Some(Binding::Object(scope)) if is_enum && self.const_enums.contains(scope) => return Receiver::Enum(*scope),
        Some(Binding::Object(scope)) if self.object(&key) == Some(*scope) => {}
        Some(Binding::Alias(..))
          if self
            .aliases
            .get(&key)
            .is_some_and(|alias| alias.id.to_id() == id.to_id()) => {}
        _ => return Receiver::Other,
      }
    }
    // A type-only namespace has no receiver. An ambient global of the same name can supply it.
    if !self.is_declared(&key)
      && self.namespace_declarations.get(&key) != Some(&true)
      && let Some(global) = self.inference.global_scope
      && self.inference.global_properties.contains(&id.sym)
    {
      return Receiver::Key((global, id.sym.clone()));
    }
    Receiver::Key(key)
  }

  /// The namespace that an expression such as `A.B` stands for, but not one of its members.
  pub fn namespace_of(&self, block: usize, expr: &Expr, cache: &mut HashMap<Key, Target>) -> Option<usize> {
    let (id, path) = member_path(expr)?;
    let names = path.iter().rev().map(|(prop, _)| written_name(prop));
    let Receiver::Key(key) = self.receiver_of(block, id, path.is_empty()) else {
      return None;
    };
    self.namespace_at(key, names.collect::<Option<_>>()?, cache)
  }

  /// The same for the name in `import V = A.B`.
  pub fn namespace_of_name(
    &self,
    block: usize,
    name: &TsEntityName,
    cache: &mut HashMap<Key, Target>,
  ) -> Option<usize> {
    let mut names = vec![];
    let mut name = name;
    while let TsEntityName::TsQualifiedName(qualified) = name {
      names.push(qualified.right.sym.clone());
      name = &qualified.left;
    }
    let root = crate::type_only::entity_root(name);
    self.namespace_at(self.lookup(block, &root.sym, true), names, cache)
  }

  fn namespace_at(&self, key: Key, names: Vec<Atom>, cache: &mut HashMap<Key, Target>) -> Option<usize> {
    match self.resolve_path(key, Some(names), cache) {
      Target::Namespace(scope) if !self.const_enums.contains(&scope) => Some(scope),
      _ => None,
    }
  }

  /// Whether an alias leads to a declaration of the file or the library. The one of another script can be only a type.
  fn has_known_root(&self, key: &Key) -> bool {
    let mut key = key.clone();
    let mut visited = HashSet::new();
    while let Some(Alias { block, path, .. }) = self.aliases.get(&key) {
      if !visited.insert(key.clone()) {
        return false;
      }
      key = self.lookup(*block, &path[0], true);
    }
    self.is_declared(&key) || self.namespaces.contains_key(&key) || self.has_global_value(&key.1)
  }

  /// The position of the alias at the start of a chain such as `import V = A.x; import W = V`. Each link is read once.
  fn source(&self, key: &Key, sources: &mut HashMap<Key, Span>) -> Span {
    let mut links = vec![];
    let mut key = key.clone();
    let source = loop {
      if let Some(source) = sources.get(&key) {
        break *source;
      }
      let Some(Alias {
        block, member, path, ..
      }) = self.aliases.get(&key)
      else {
        break links.last().map_or(DUMMY_SP, |(_, member)| *member);
      };
      // The alias itself ends a chain that is a circle.
      sources.insert(key.clone(), *member);
      links.push((key, *member));
      let [name] = path.as_slice() else { break *member };
      key = self.lookup(*block, name, false);
    };
    sources.extend(links.into_iter().map(|(key, _)| (key, source)));
    source
  }

  /// The aliases that might read a member of a class, but before the class exists. The read would always fail, so the
  /// program can only mean the type. Function declarations exist earlier than their position.
  fn find_unreachable(&self) -> HashMap<Key, Key> {
    let mut cache = HashMap::new();
    let aliases = self.aliases.iter().filter_map(|(key, alias)| {
      let member = self.member_of(alias, &mut cache)?;
      let owner = self.properties.constructors.get(&member.0)?;
      let is_hoisted = !owner.is_class && alias.path.len() == 2;
      let is_early = !owner.is_ambient && !is_hoisted && alias.member.lo < owner.span.lo;
      (is_early && self.possible_values.contains(&member)).then(|| (key.clone(), member))
    });
    aliases.collect()
  }

  /// The member of a namespace, class or function that an alias names directly.
  fn member_of(&self, alias: &Alias, cache: &mut HashMap<Key, Target>) -> Option<Key> {
    let [root, path @ .., name] = alias.path.as_slice() else {
      return None;
    };
    let mut target = self.resolve(self.lookup(alias.block, root, true), cache);
    for name in path {
      target = self.resolve(self.member_key(&target, name)?, cache);
    }
    self.member_key(&target, name)
  }

  /// A program can only use an alias as a value if its target is one. This settles the names that the inference does not know.
  fn add_used_types(&mut self, body: &[ModuleItem]) {
    if self.computed_statics.is_empty() && self.unknown_statics.is_empty() && self.possible_statics.is_empty() {
      return;
    }
    let mut uses = ValueUses::new(self);
    body.visit_with(&mut uses);
    let ValueUses { mut cache, used, .. } = uses;
    let mut types = vec![];
    for key in used {
      if let Target::Type(target) = self.resolve(key, &mut cache)
        && (self.computed_statics.contains(&target.0)
          || self.unknown_statics.contains(&target.0)
          || self.possible_statics.contains(&target))
      {
        types.push(target);
      }
    }
    self.statics.extend(types);
  }
}

#[test]
fn test_alias_cache() {
  let key = |n: usize| (0, Atom::from(format!("T{n}")));
  let id = Ident::new("T".into(), swc_common::DUMMY_SP, SyntaxContext::empty());
  for chained in [false, true] {
    let mut symbols = Symbols::default();
    symbols.types.insert(key(0));
    for n in 1..=4000 {
      let target = if chained { n - 1 } else { 0 };
      let alias = Alias {
        block: 0,
        id: &id,
        member: id.span,
        path: vec![key(target).1],
      };
      symbols.aliases.insert(key(n), alias);
    }
    let mut cache = HashMap::new();
    for n in (1..=4000).rev() {
      assert!(symbols.resolve(key(n), &mut cache) == Target::Type(key(0)));
      if n == 4000 {
        assert_eq!(cache.len(), if chained { 4000 } else { 1 });
        // A completed target must be reusable without walking the chain again.
        if chained {
          symbols.aliases.clear();
        }
      }
    }
    assert_eq!(cache.len(), 4000);
  }
}

/// The first alias of a chain is found once for all of its links, also if the chain is a circle.
#[test]
fn test_alias_sources() {
  let id = Ident::new("V".into(), DUMMY_SP, SyntaxContext::empty());
  let span = |n: u32| Span::new(swc_common::BytePos(n + 1), swc_common::BytePos(n + 2));
  let count = 4000;
  for is_circle in [false, true] {
    let mut symbols = Symbols::default();
    for n in 0..count {
      let path = match n {
        0 if is_circle => vec![format!("V{}", count - 1)],
        0 => vec!["F".into(), "x".into()],
        n => vec![format!("V{}", n - 1)],
      };
      let alias = Alias {
        block: 0,
        id: &id,
        member: span(n),
        path: path.into_iter().map(Atom::from).collect(),
      };
      symbols.aliases.insert((0, format!("V{n}").into()), alias);
    }
    let mut sources = HashMap::new();
    let last = (0, Atom::from(format!("V{}", count - 1)));
    let first = symbols.source(&last, &mut sources);
    assert_eq!(first, span(if is_circle { count - 1 } else { 0 }));
    assert_eq!(sources.len(), count as usize);
    symbols.aliases.clear();
    for n in 0..count {
      let source = symbols.source(&(0, format!("V{n}").into()), &mut sources);
      assert_eq!(source, first);
    }
  }
}

/// Reads the members of a program that has a static member with the name `x`.
#[cfg(test)]
pub(crate) fn read_members<T>(code: &str, read: impl FnOnce(&Symbols) -> T) -> T {
  read_module(code, |symbols, body| {
    let declarations = crate::inference::read_program(symbols, body, None);
    crate::inference::find_members(symbols, &declarations, false);
    assert!(symbols.statics.iter().any(|(_, name)| name == "x"));
    read(symbols)
  })
}

#[cfg(test)]
fn read_module<T>(code: &str, read: impl for<'a> FnOnce(&mut Symbols<'a>, &'a [ModuleItem]) -> T) -> T {
  let params = crate::ParseParams::new(
    crate::ModuleSpecifier::parse("file:///a.ts").unwrap(),
    code.into(),
    crate::MediaType::TypeScript,
  );
  let params = crate::ParseParams {
    scope_analysis: true,
    ..params
  };
  let parsed = crate::parse(params, crate::ParseMode::Program, |program, _| program).unwrap();
  let program = parsed.program();
  let module = program.as_module().unwrap();
  let unresolved = parsed
    .0
    .with_marks(|marks| SyntaxContext::empty().apply_mark(marks.unresolved));
  let scope = ProgramScope {
    global: false,
    unresolved,
  };
  read(
    &mut Symbols::new(&module.body, scope, &WrittenTypes::default()),
    &module.body,
  )
}

/// Repeated uses of constants do not multiply the work for the conditions.
#[test]
fn test_conditions_with_constants() {
  let condition_mentions = |code: &str| read_members(code, |symbols| symbols.flow.mentions());
  let class =
    "const k = 'x'; class F {static [k]() {}} namespace F {export interface x {}} import V = F.x; export = V;";
  // Each constant uses the one before it many times.
  let nested = |count: usize| {
    let mut code = "function f(...args: boolean[]) {return args[0]} const a0 = true;".to_owned();
    for level in 1..=10 {
      let args = vec![format!("a{}", level - 1); count];
      code += &format!("const a{level} = f({});", args.join(","));
    }
    condition_mentions(&format!("{code} if (a10) {{}} {class}"))
  };
  assert_eq!(nested(2), nested(40));
  // Many conditions use a constant with a long value.
  let repeated = |count: usize| {
    let value = vec!["a"; count].join(" || ");
    condition_mentions(&format!(
      "const a = true; const b = {value}; {} {class}",
      "if (b) {}".repeat(count)
    ))
  };
  assert!(repeated(400) < repeated(200) * 2 + 10);
}

/// The keys for constant enums are references to the code, so each one in another key counts once.
#[test]
fn test_keys_in_keys() {
  let operands = |depth: usize| {
    let code = format!(
      "const a = [0]; export const b = {}0{};",
      "a[".repeat(depth),
      "]".repeat(depth)
    );
    read_module(&code, |symbols, body| {
      crate::inference::read_program(symbols, body, Some(&HashSet::new()));
      symbols.flow.operands.as_ref().unwrap().expressions.len()
    })
  };
  assert!(operands(8) >= 8);
  assert_eq!(operands(16) - operands(8), operands(8) - operands(0));
}
