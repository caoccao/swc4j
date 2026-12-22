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

//! The names that a program and its namespaces declare, to tell whether an
//! alias such as `import V = A.x` refers to a value or only to a type.
//!
//! TypeScript merges a class or a function with a namespace. If the namespace
//! only declares a type `x`, a static member or an assigned property `x` still
//! makes the alias a value. `flow` finds those members, and `literal_types`
//! the names of computed ones.

use std::collections::{HashMap, HashSet};

use swc_atoms::Atom;
use swc_common::{Span, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_utils::{find_pat_ids, number::ToJsString};
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use crate::literal_types::{Binding, Field, Inference, Shape, TypeName, Value, Variable};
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
  pub merged_types: HashSet<Span>,
  pub properties: NamespaceProperties,
}

/// Associate each physical block with the shared receiver of its namespace, including dotted declarations.
#[derive(Default)]
pub(crate) struct NamespaceProperties {
  blocks: HashMap<Span, usize>,
  constructors: HashSet<usize>,
  derived: HashSet<usize>,
}

impl NamespaceProperties {
  /// Whether the receiver of a namespace block is also a class or a function.
  pub fn is_constructor(&self, block: Span) -> bool {
    self
      .blocks
      .get(&block)
      .is_some_and(|scope| self.constructors.contains(scope))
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

/// The properties that each function has and that an assignment does not replace.
fn is_function_property(name: &str) -> bool {
  matches!(name, "name" | "length" | "caller" | "arguments")
}

#[derive(Default)]
pub(crate) struct Symbols<'a> {
  unresolved: SyntaxContext,
  types: HashSet<Key>,
  type_imports: HashSet<Key>,
  values: HashSet<Key>,
  aliases: HashMap<Key, (usize, Vec<Atom>, &'a Ident)>,
  namespaces: HashMap<Key, usize>,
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
  pub inference: Inference<'a>,
}

#[derive(Clone, Copy)]
pub(crate) struct ClassKey<'a> {
  pub block: usize,
  pub expr: &'a Expr,
  /// TypeScript reads the name as a part of the method or the initializer, where assignments before the class do not count.
  pub is_isolated: bool,
  pub is_method: bool,
}

impl<'a> Symbols<'a> {
  /// Names that belong to a statement outside of any function, below the level of the program or a namespace.
  fn block_declarations(&mut self, block: usize, stmt: &'a Stmt) {
    if let Stmt::Decl(decl) = stmt {
      return self.block_declaration(block, decl);
    }
    match stmt {
      Stmt::For(ForStmt {
        init: Some(VarDeclOrExpr::VarDecl(var)),
        ..
      }) => self.variables(block, None, &var.decls, var.kind),
      Stmt::ForIn(ForInStmt {
        left: ForHead::VarDecl(var),
        ..
      }) => {
        for decl in &var.decls {
          self.variable(block, None, &decl.name, Value::Key, var.kind == VarDeclKind::Const);
        }
      }
      Stmt::ForOf(ForOfStmt {
        left: ForHead::VarDecl(var),
        right,
        is_await: false,
        ..
      }) => {
        for decl in &var.decls {
          let constant = var.kind == VarDeclKind::Const;
          self.variable(block, None, &decl.name, Value::Element(right), constant);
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
        self.class(block, scope, &class.class);
      }
      Decl::Fn(function) => {
        let scope = match self.inference.bindings.get(&function.ident.to_id()) {
          Some(Binding::Object(scope)) => *scope,
          _ => self.new_scope(),
        };
        self.bind(&function.ident, Binding::Object(scope));
        self.inference.signature(block, scope, &function.function);
      }
      Decl::TsEnum(enumeration) => {
        let scope = match self.inference.bindings.get(&enumeration.id.to_id()) {
          Some(Binding::Object(scope)) => *scope,
          _ => self.new_scope(),
        };
        self.bind(&enumeration.id, Binding::Object(scope));
        self.inference.enumeration(block, scope, enumeration);
      }
      Decl::TsInterface(interface) => self.interface(block, interface),
      Decl::TsTypeAlias(alias) => {
        self
          .inference
          .type_names
          .insert(alias.id.to_id(), TypeName::Alias(block, alias));
      }
      Decl::Var(var) => self.variables(block, None, &var.decls, var.kind),
      Decl::TsModule(_) | Decl::Using(_) => {}
    }
  }

  fn bind(&mut self, id: &Ident, binding: Binding<'a>) {
    self.inference.bindings.entry(id.to_id()).or_insert(binding);
  }

  /// A class and a merged namespace share the same runtime object.
  pub fn class(&mut self, block: usize, scope: usize, class: &'a Class) {
    self.properties.constructors.insert(scope);
    self.statics.insert((scope, "prototype".into()));
    let instance = self.new_scope();
    let mut shapes = [Shape::new(block), Shape::new(block)];
    if let Some(base) = class.super_class.as_deref()
      && !matches!(base.unwrap_parens(), Expr::Lit(Lit::Null(_)))
    {
      self.properties.derived.insert(scope);
      shapes[0].bases.push(Value::Expr(base));
      shapes[1].bases.push(Value::Instance(base));
    }
    for member in &class.body {
      let (key, is_static, is_method) = match member {
        ClassMember::AutoAccessor(accessor) => match &accessor.key {
          swc_ecma_ast::Key::Public(key) => (key, accessor.is_static, false),
          swc_ecma_ast::Key::Private(_) => continue,
        },
        ClassMember::ClassProp(prop) => (&prop.key, prop.is_static && !prop.is_abstract, false),
        ClassMember::Constructor(constructor) => {
          for param in &constructor.params {
            if let ParamOrTsParamProp::TsParamProp(param) = param {
              let id = match &param.param {
                TsParamPropParam::Ident(id) => id,
                TsParamPropParam::Assign(assign) => match &*assign.left {
                  Pat::Ident(id) => id,
                  _ => continue,
                },
              };
              shapes[1]
                .names
                .insert(id.sym.clone(), Field::Parameter(block, id.type_ann.as_deref()));
            }
          }
          continue;
        }
        ClassMember::Method(method) => (&method.key, method.is_static, true),
        _ => continue,
      };
      let shape = &mut shapes[usize::from(!is_static)];
      match member_name(key) {
        MemberName::Known(name) => {
          if is_static {
            self.statics.insert((scope, name.clone()));
          }
          // The setter of an accessor does not hide the type of its getter.
          let is_setter = matches!(member, ClassMember::Method(method) if method.kind == MethodKind::Setter);
          if !(is_setter && shape.names.contains_key(&name)) {
            shape.names.insert(name, Field::Class(block, member));
          }
        }
        MemberName::Entity(expr) => {
          if is_static {
            let keys = self.class_keys.entry(scope).or_default();
            keys.push(ClassKey {
              block,
              expr,
              is_isolated: is_method
                || matches!(member, ClassMember::ClassProp(prop) if prop.value.is_some())
                || matches!(member, ClassMember::AutoAccessor(accessor) if accessor.value.is_some()),
              is_method,
            });
          }
          shape.computed.push((expr, Field::Class(block, member)));
        }
        MemberName::Other => {
          if is_static {
            self.computed_statics.insert(scope);
          }
        }
      }
    }
    let [statics, members] = shapes;
    self.inference.shapes.insert(scope, statics);
    self.inference.shapes.insert(instance, members);
    self.inference.instances.insert(scope, instance);
  }

  fn collect(&mut self, body: &'a [ModuleItem], block: usize, exports: usize, ambient: bool) {
    for item in body {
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
              self.class(block, exports, class);
            }
            DefaultDecl::Fn(FnExpr {
              ident: Some(id),
              function,
            }) => {
              let owner = self.function(scope, id);
              self.inference.signature(block, owner, function);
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
            self.bind(&import.id, Binding::Alias(block, name));
            self.inference.exported.insert(key.clone(), import.id.to_id());
            let mut target = vec![];
            let mut name = name;
            while let TsEntityName::TsQualifiedName(q) = name {
              target.push(q.right.sym.clone());
              name = &q.left;
            }
            target.push(entity_root(name).sym.clone());
            target.reverse();
            self.aliases.insert(key, (block, target, &import.id));
          } else {
            self.values.insert(key);
          }
          continue;
        }
        _ => continue,
      };
      match decl {
        Decl::TsInterface(interface) => {
          self.declare_type(scope, &interface.id);
          self.interface(block, interface);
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
            self.namespace(block, scope, id, namespace.body.as_ref(), ambient || namespace.declare);
          }
        }
        Decl::Class(class) => {
          let exports = self.value_scope(scope, &class.ident);
          self.class(block, exports, &class.class);
        }
        Decl::Fn(function) => {
          let owner = self.function(scope, &function.ident);
          self.inference.signature(block, owner, &function.function);
        }
        Decl::TsEnum(enumeration) => {
          let owner = self.value_scope(scope, &enumeration.id);
          let names = enumeration
            .members
            .iter()
            .map(|member| (owner, enum_member_name(member)));
          self.values.extend(names);
          self.inference.enumeration(block, owner, enumeration);
        }
        Decl::Var(var) => {
          for decl in &var.decls {
            if let (Pat::Ident(id), Some(init)) = (&decl.name, decl.init.as_deref())
              && matches!(init, Expr::Fn(_) | Expr::Arrow(_))
            {
              let owner = self.function(scope, id);
              self.inference.expression_signature(block, owner, init);
            } else {
              self.variables(block, Some(scope), std::slice::from_ref(decl), var.kind);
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

  fn function(&mut self, scope: usize, id: &Ident) -> usize {
    let exports = self.value_scope(scope, id);
    self.functions.insert(exports, scope);
    self.properties.constructors.insert(exports);
    exports
  }

  fn interface(&mut self, block: usize, interface: &'a TsInterfaceDecl) {
    let id = interface.id.to_id();
    let scope = match self.inference.type_names.get(&id) {
      Some(TypeName::Interface(scope)) => *scope,
      _ => self.new_scope(),
    };
    self.inference.type_names.insert(id, TypeName::Interface(scope));
    let shape = self.inference.shapes.entry(scope).or_default();
    shape.block = block;
    // A type parameter would need a substitution.
    shape.open |= interface.type_params.is_some();
    shape
      .bases
      .extend(interface.extends.iter().map(|base| Value::Interface(&base.expr)));
    shape.add_signatures(block, &interface.body.body);
  }

  pub fn is_unresolved(&self, id: &Ident) -> bool {
    id.ctxt == self.unresolved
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
    (0, name.clone())
  }

  fn namespace(&mut self, parent: usize, scope: usize, id: &Ident, body: Option<&'a TsNamespaceBody>, ambient: bool) {
    let name = (scope, id.sym.clone());
    // An ambient namespace emits no initializer, but may describe a real
    // external object. Its members are implicitly exported.
    if body.is_some_and(is_instantiated_namespace_body) {
      self.values.insert(name.clone());
    } else {
      self.types.insert(name.clone());
    }
    // Allocate one export scope per merged namespace and a fresh private
    // scope for each declaration.
    let exports = self.exports(name);
    self.bind(id, Binding::Object(exports));
    let block = self.new_scope();
    self.blocks.insert(block, Block { parent, exports });
    match body {
      Some(TsNamespaceBody::TsModuleBlock(body)) => {
        self.properties.blocks.insert(body.span, exports);
        self.block_scopes.insert(body.span, block);
        self.collect(&body.body, block, exports, ambient);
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

  /// The private scope of a namespace declaration.
  pub fn namespace_block(&self, body: &TsModuleBlock) -> Option<usize> {
    self.block_scopes.get(&body.span).copied()
  }

  pub fn new_scope(&mut self) -> usize {
    self.next_scope += 1;
    self.next_scope
  }

  /// The object of a declared name, such as a nested namespace.
  pub fn object(&self, key: &Key) -> Option<usize> {
    self.namespaces.get(key).copied()
  }

  /// The function whose property an assignment such as `F.x = 1` declares. TypeScript looks for it in the same namespace, or in the program.
  pub fn assigned_function(&self, block: usize, mut object: &Expr) -> Option<usize> {
    let mut path = vec![];
    let root = loop {
      match object {
        Expr::Ident(id) => break id,
        Expr::Member(MemberExpr { obj, prop, .. }) => {
          path.push(match prop {
            MemberProp::Ident(name) => name.sym.clone(),
            MemberProp::Computed(key) => match &*key.expr {
              Expr::Lit(Lit::Str(name)) => name.value.to_atom_lossy().into_owned(),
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
  pub fn class_keys(&self, class: &Ident) -> (usize, Vec<ClassKey<'a>>) {
    match self.inference.bindings.get(&class.to_id()) {
      Some(Binding::Object(scope)) => (*scope, self.class_keys.get(scope).cloned().unwrap_or_default()),
      _ => (0, vec![]),
    }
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

  /// Resolve an alias before following the caller's remaining members. A provisional value breaks cycles. Completed entries retain the namespace for subsequent lookups.
  fn resolve(&self, key: Key, cache: &mut HashMap<Key, Target>) -> Target {
    enum Step {
      Lookup(Key),
      Member(Atom),
      Finish(Key),
    }
    let mut steps = vec![Step::Lookup(key)];
    let mut result = Target::Value;
    while let Some(step) = steps.pop() {
      match step {
        Step::Lookup(key) => {
          result = if self.values.contains(&key) {
            self
              .namespaces
              .get(&key)
              .copied()
              .map_or(Target::Value, Target::Namespace)
          } else if let Some(known) = cache.get(&key) {
            known.clone()
          } else if let Some((block, path, _)) = self.aliases.get(&key) {
            cache.insert(key.clone(), Target::Value);
            steps.push(Step::Finish(key));
            steps.extend(path[1..].iter().rev().cloned().map(Step::Member));
            steps.push(Step::Lookup(self.lookup(*block, &path[0], path.len() > 1)));
            continue;
          } else if self.types.contains(&key) {
            Target::Type(key)
          } else {
            Target::Value
          };
        }
        Step::Member(name) => {
          if let Target::Namespace(exports) = result {
            steps.push(Step::Lookup((exports, name)));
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

  fn variable(&mut self, block: usize, scope: Option<usize>, pat: &'a Pat, value: Value<'a>, constant: bool) {
    let index = self.inference.variables.len();
    self.inference.variables.push(Variable {
      block,
      pat,
      value,
      constant,
    });
    for id in find_pat_ids::<_, Ident>(pat) {
      self.bind(&id, Binding::Variable(index));
      if let Some(scope) = scope {
        let key = (scope, id.sym.clone());
        self.inference.exported.insert(key.clone(), id.to_id());
        self.values.insert(key);
      }
    }
  }

  fn variables(&mut self, block: usize, scope: Option<usize>, decls: &'a [VarDeclarator], kind: VarDeclKind) {
    for decl in decls {
      let value = decl.init.as_deref().map_or(Value::None, Value::Expr);
      self.variable(block, scope, &decl.name, value, kind == VarDeclKind::Const);
    }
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
    PropName::Str(value) => value.value.to_atom_lossy().into_owned(),
  })
}

pub(crate) fn computed_name(expr: &Expr) -> MemberName<'_> {
  MemberName::Known(match expr {
    Expr::Lit(Lit::Num(value)) => value.value.to_js_string().into(),
    Expr::Lit(Lit::Str(value)) => value.value.to_atom_lossy().into_owned(),
    Expr::Tpl(template) if template.exprs.is_empty() => match &template.quasis[0].cooked {
      Some(text) => text.to_atom_lossy().into_owned(),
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
    TsEnumMemberId::Str(s) => s.value.to_atom_lossy().into_owned(),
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
enum Target {
  /// The type itself, after following the aliases.
  Type(Key),
  Value,
  Namespace(usize),
}

/// The names that the program uses as values. An export such as `export = V` also accepts a type.
#[derive(Default)]
struct ValueUses {
  ids: HashSet<Id>,
  members: HashSet<Atom>,
}

impl Visit for ValueUses {
  noop_visit_type!();

  fn visit_binding_ident(&mut self, _: &BindingIdent) {}

  fn visit_export_default_expr(&mut self, export: &ExportDefaultExpr) {
    if !is_entity(&export.expr) {
      export.visit_children_with(self);
    }
  }

  fn visit_export_specifiers(&mut self, _: &[ExportSpecifier]) {}

  fn visit_ident(&mut self, id: &Ident) {
    self.ids.insert(id.to_id());
  }

  fn visit_member_prop(&mut self, prop: &MemberProp) {
    if let MemberProp::Ident(name) = prop {
      self.members.insert(name.sym.clone());
    }
    prop.visit_children_with(self);
  }

  fn visit_ts_export_assignment(&mut self, export: &TsExportAssignment) {
    if !is_entity(&export.expr) {
      export.visit_children_with(self);
    }
  }

  fn visit_ts_import_equals_decl(&mut self, _: &TsImportEqualsDecl) {}
}

/// Top-level type names and the type declarations which overlap runtime members in a merged namespace.
pub(crate) fn resolve_names(body: &[ModuleItem], unresolved: SyntaxContext) -> ResolvedNames {
  let mut symbols = Symbols {
    unresolved,
    ..Default::default()
  };
  symbols.collect(body, 0, 0, false);
  let mut merged = HashSet::new();
  let has_owners = |symbols: &Symbols| {
    let mut types = symbols.member_types.iter();
    types.any(|(key, _)| symbols.properties.constructors.contains(&key.0))
  };
  if !symbols.aliases.is_empty() && has_owners(&symbols) {
    crate::flow::find_members(&mut symbols, body);
    symbols.add_used_types(body);
    for (key, span) in std::mem::take(&mut symbols.member_types) {
      // TypeScript resolves a qualified alias against own declarations. Inherited statics remain accessible through ordinary expressions. An unknown own name can be the one of the type, so keep the alias. It is hardly one that each function has.
      if symbols.statics.contains(&key) || (symbols.unknown_statics.contains(&key.0) && !is_function_property(&key.1)) {
        symbols.values.insert(key);
        merged.insert(span);
      }
    }
  }
  let mut hoisted = HoistedVars(vec![]);
  body.visit_with(&mut hoisted);
  symbols.values.extend(hoisted.0.into_iter().map(|id| (0, id.sym)));
  let mut cache = HashMap::new();
  let types = symbols
    .types
    .iter()
    .chain(symbols.aliases.keys())
    .filter(|key| key.0 == 0 && matches!(symbols.resolve((*key).clone(), &mut cache), Target::Type(_)))
    .map(|key| key.1.clone())
    .collect();
  // Erasing an overlapping namespace also hides its nested types from SWC. Keep aliases of those types erased, even alongside a live alias of the namespace itself.
  if !merged.is_empty() {
    for (key, (_, _, id)) in &symbols.aliases {
      if key.0 != 0 && matches!(symbols.resolve(key.clone(), &mut cache), Target::Type(_)) {
        merged.insert(id.span);
      }
    }
  }
  ResolvedNames {
    types,
    merged_types: merged,
    properties: symbols.properties,
  }
}

impl Symbols<'_> {
  /// A program can only use an alias as a value if its target is one. This settles the names that the inference does not know.
  fn add_used_types(&mut self, body: &[ModuleItem]) {
    if self.computed_statics.is_empty() {
      return;
    }
    let mut uses = ValueUses::default();
    body.visit_with(&mut uses);
    let mut cache = HashMap::new();
    let mut used = vec![];
    for (key, (_, _, id)) in &self.aliases {
      // SWC can leave a reference to an alias unresolved.
      let ids = [id.to_id(), (id.sym.clone(), self.unresolved)];
      if (ids.iter().any(|id| uses.ids.contains(id)) || uses.members.contains(&key.1))
        && let Target::Type(target) = self.resolve(key.clone(), &mut cache)
        && self.computed_statics.contains(&target.0)
      {
        used.push(target);
      }
    }
    self.statics.extend(used);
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
      symbols.aliases.insert(key(n), (0, vec![key(target).1], &id));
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
