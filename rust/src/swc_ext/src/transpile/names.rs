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
use swc_common::{DUMMY_SP, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_transforms_base::helpers::HELPERS;
use swc_ecma_transforms_base::hygiene::Config;
use swc_ecma_transforms_base::rename::{Renamer, renamer};
use swc_ecma_utils::{ExprFactory, IdentRenamer, find_pat_ids};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type};

use super::jsx::has_use_strict;
use crate::type_only::{HoistedVars, value_expr};

pub(super) fn reserve(names: &mut HashSet<Atom>, name: &str) -> Atom {
  reserve_from(names, name, &mut 0)
}

/// `next` is the number after the last reserved name, so that many names do not search from the start each time.
pub(super) fn reserve_from(names: &mut HashSet<Atom>, name: &str, next: &mut usize) -> Atom {
  loop {
    let candidate = if *next == 0 {
      Atom::from(name)
    } else {
      format!("{name}{next}").into()
    };
    *next += 1;
    if names.insert(candidate.clone()) {
      return candidate;
    }
  }
}

/// Introducing an unresolved global anywhere can make hygiene rename a local even in an unrelated function.
#[derive(Default)]
pub(super) struct HostNames {
  pub names: HashSet<Atom>,
  /// The names of the classes that decorators changed.
  classes: HashSet<Atom>,
  /// The names in the strings of a file with a direct `eval()`, which can use them. With a `with` statement, these are
  /// also the names of all properties.
  evaluated: HashSet<Atom>,
  has_direct_eval: bool,
  has_with: bool,
  /// The names with a number at the end, such as `C1`. Hygiene would also use them for a second `C`.
  numbered: HashSet<Atom>,
  /// The names of properties.
  properties: HashSet<Atom>,
  original: HashSet<Id>,
  helper_globals: HashMap<Atom, Atom>,
  unresolved: SyntaxContext,
}

impl Visit for HostNames {
  fn visit_call_expr(&mut self, call: &CallExpr) {
    self.has_direct_eval |= is_direct_eval(call);
    call.visit_children_with(self);
  }

  fn visit_ident(&mut self, id: &Ident) {
    if is_numbered(&id.sym) {
      self.numbered.insert(id.sym.clone());
    }
    if id.sym.starts_with('_') {
      self.original.insert(id.to_id());
      self.names.insert(id.sym.clone());
    } else if id.ctxt != self.unresolved
      && matches!(
        id.sym.as_str(),
        "Object"
          | "String"
          | "Number"
          | "BigInt"
          | "Boolean"
          | "Function"
          | "globalThis"
          | "Promise"
          | "Proxy"
          | "Reflect"
          | "SyntaxError"
          | "Symbol"
          | "Array"
          | "Map"
          | "TypeError"
          | "Error"
          | "WeakMap"
      )
    {
      self.names.insert(id.sym.clone());
    }
  }

  fn visit_ident_name(&mut self, name: &IdentName) {
    if name.sym.starts_with('_') {
      self.properties.insert(name.sym.clone());
    }
  }

  fn visit_str(&mut self, value: &Str) {
    self.read_text(&value.value.to_string_lossy());
  }

  fn visit_tpl_element(&mut self, element: &TplElement) {
    self.read_text(&element.raw);
  }

  fn visit_with_stmt(&mut self, stmt: &WithStmt) {
    self.has_with = true;
    stmt.visit_children_with(self);
  }
}

/// Whether a name ends with a number that hygiene can add to another name.
fn is_numbered(name: &str) -> bool {
  name.ends_with(|c: char| c.is_ascii_digit())
}

/// The pass of SWC that gives each variable its own name, but without the names that the source uses for something else.
struct Hygiene<'a>(&'a HashSet<Atom>);

impl Renamer for Hygiene<'_> {
  type Target = Atom;

  const MANGLE: bool = false;
  const RESET_N: bool = true;

  fn new_name_for(&self, id: &Id, n: &mut usize) -> Atom {
    loop {
      let number = *n;
      *n += 1;
      if number == 0 {
        return id.0.clone();
      }
      let name = Atom::from(format!("{}{number}", id.0));
      if !self.0.contains(&name) {
        return name;
      }
    }
  }
}

/// Names are different now, so that nothing needs their contexts.
struct WithoutContexts;

impl VisitMut for WithoutContexts {
  noop_visit_mut_type!();

  fn visit_mut_ident(&mut self, id: &mut Ident) {
    id.ctxt = SyntaxContext::empty();
  }
}

/// Adds the names in a string that generated names can have, too. An escape sequence can be a part of a name, or of a
/// string in the code of an `eval()`.
pub(super) fn read_names(text: &str, names: &mut HashSet<Atom>) {
  let mut add = |text: &str| {
    let words = text.split(|c| !Ident::is_valid_continue(c));
    names.extend(words.filter(|word| word.starts_with('_')).map(Atom::from));
  };
  add(text);
  if text.contains('\\') {
    add(&unescaped(text));
  }
}

/// Reads the number at the end of a reversed text.
fn take_digits(rest: &mut Vec<char>, radix: u32, count: usize) -> Option<u32> {
  let mut code = None;
  for _ in 0..count {
    let Some(digit) = rest.last().and_then(|c| c.to_digit(radix)) else {
      break;
    };
    rest.pop();
    // This is larger than any character.
    code = Some((code.unwrap_or(0) * radix + digit).min(0x11_0000));
  }
  code
}

/// The text without its escape sequences, and also without the ones that they make.
fn unescaped(text: &str) -> String {
  let mut rest: Vec<char> = text.chars().rev().collect();
  let mut result = String::with_capacity(text.len());
  while let Some(c) = rest.pop() {
    if c != '\\' {
      result.push(c);
      continue;
    }
    let Some(c) = rest.pop() else { break };
    let code = match c {
      '0'..='7' => {
        rest.push(c);
        take_digits(&mut rest, 8, 3)
      }
      'u' if rest.last() == Some(&'{') => {
        rest.pop();
        let code = take_digits(&mut rest, 16, usize::MAX);
        rest.pop_if(|c| *c == '}');
        code
      }
      'u' => take_digits(&mut rest, 16, 4),
      'x' => take_digits(&mut rest, 16, 2),
      'b' | 'f' | 'n' | 'r' | 't' | 'v' => None,
      '\n' | '\r' | '\u{2028}' | '\u{2029}' => {
        rest.pop_if(|next| c == '\r' && *next == '\n');
        continue;
      }
      c => Some(c.into()),
    };
    // Anything else ends a name. The result can start the next escape sequence.
    rest.push(code.and_then(char::from_u32).unwrap_or(' '));
  }
  result
}

/// Names, by the part before the digits at their end.
struct NumberedNames<'a>(Vec<(&'a str, &'a str)>);

impl<'a> NumberedNames<'a> {
  fn new(names: impl Iterator<Item = &'a Atom>) -> Self {
    let mut names: Vec<_> = names.map(|name| Self::split(name)).collect();
    names.sort_unstable();
    Self(names)
  }

  fn split(name: &str) -> (&str, &str) {
    name.split_at(name.trim_end_matches(|c: char| c.is_ascii_digit()).len())
  }

  /// Whether one of the names is this one, maybe with more digits after it.
  fn has_prefix(&self, name: &str) -> bool {
    let (start, digits) = Self::split(name);
    let index = self.0.partition_point(|known| *known < (start, digits));
    let next = self.0.get(index);
    next.is_some_and(|(known, more)| *known == start && more.starts_with(digits))
  }
}

/// `eval("code")` can use everything that the code around it can use. TypeScript removes the types in `eval!("code")` and
/// `(eval as any)("code")`, so that these are the same call.
pub(super) fn is_direct_eval(call: &CallExpr) -> bool {
  let callee = call.callee.as_expr();
  callee.is_some_and(|callee| value_expr(callee).is_ident_ref_to("eval"))
}

impl HostNames {
  /// Finds the names of a module. Generated variables cannot have them.
  pub fn read(&mut self, module: &Module) {
    module.visit_with(self);
    let properties = std::mem::take(&mut self.properties);
    if self.has_with {
      self.evaluated.extend(properties);
    } else if !self.has_direct_eval {
      self.evaluated.clear();
    }
    self.names.extend(self.evaluated.iter().cloned());
  }

  fn read_text(&mut self, text: &str) {
    read_names(text, &mut self.evaluated);
    let words = text.split(|c| !Ident::is_valid_continue(c));
    let numbered = words.filter(|word| is_numbered(word) && Ident::verify_symbol(word).is_ok());
    self.numbered.extend(numbered.map(Atom::from));
  }

  /// Gives each variable its own name.
  pub fn separate(&self, program: &mut Program) {
    program.mutate(renamer(Config::hygiene_default(), Hygiene(&self.numbered)));
    program.visit_mut_with(&mut WithoutContexts);
  }

  /// The names in strings that code of the file can use.
  pub fn evaluated(&self) -> &HashSet<Atom> {
    &self.evaluated
  }

  /// Another name for a global until hygiene has finished. See `restore_globals`.
  fn alias(&mut self, name: &Atom) -> Atom {
    let alias = self.helper_globals.entry(name.clone());
    alias
      .or_insert_with(|| reserve(&mut self.names, &format!("_host{name}")))
      .clone()
  }

  // Hygiene reserves the spelling of an unresolved reference in every scope. Keep helper-only globals separate until it has finished renaming locals.
  fn helper_global(&mut self, name: Atom) -> Ident {
    let name = if self.names.contains(&name) {
      self.alias(&name)
    } else {
      name
    };
    Ident::new(name, DUMMY_SP, self.unresolved)
  }

  pub fn new(unresolved: SyntaxContext) -> Self {
    Self {
      unresolved,
      ..Default::default()
    }
  }

  /// Variables with the names of classes, which have to keep them.
  pub fn keep(&mut self, ids: Vec<Id>) {
    self.classes.extend(ids.iter().map(|(name, _)| name.clone()));
    self.original.extend(ids);
  }

  /// Hygiene would rename a declaration if the file also uses a global with its name, even in other code.
  pub fn hide_globals(&mut self, program: &mut Program) {
    let classes = std::mem::take(&mut self.classes).into_iter();
    let mut globals: HashSet<_> = classes.map(|name| (name, self.unresolved)).collect();
    globals.extend(super::local_names::shared_globals(program));
    let mut renames = vec![];
    for id in globals {
      let alias = self.alias(&id.0);
      let ctxt = id.1;
      renames.push((id, (alias, ctxt)));
    }
    if !renames.is_empty() {
      program.visit_mut_with(&mut IdentRenamer::new(&renames.into_iter().collect()));
    }
  }

  /// Use the original IDs to distinguish private decorator variables from source variables, including those declared inside functions.
  pub fn protect_decorators(&mut self, program: &mut Program) {
    let mut vars = PrivateVariables::default();
    if !self.original.is_empty() || !self.evaluated.is_empty() {
      program.visit_with(&mut vars);
    }
    // Several variables with the same name would get numbers, which could also lead to such a name.
    let evaluated = NumberedNames::new(self.evaluated.iter());
    let mut renames = Vec::new();
    let mut suffixes = HashMap::new();
    for id in vars.0 {
      if (self.names.contains(&id.0) || evaluated.has_prefix(&id.0)) && !self.original.contains(&id) {
        let name = reserve_from(&mut self.names, &id.0, suffixes.entry(id.0.clone()).or_default());
        let ctxt = id.1;
        renames.push((id, (name, ctxt)));
      }
    }
    if !renames.is_empty() {
      program.visit_mut_with(&mut IdentRenamer::new(&renames.into_iter().collect()));
    }
  }

  /// Runs after type erasure, so that only the bindings that exist at runtime can shadow a global. The injected helper definitions see the top-level ones. Metadata arguments also see those around the decorated class.
  pub fn protect_intrinsics(&mut self, program: &mut Program, is_module: bool) {
    if self.names.iter().all(|name| name.starts_with('_')) {
      return;
    }
    let helper = HELPERS.with(|helpers| SyntaxContext::empty().apply_mark(helpers.mark()));
    let mut globals = HelperGlobals {
      helper,
      host: self,
      visible: HashMap::new(),
      is_legacy: false,
      metadata: false,
      strict: is_module || has_use_strict(top_level_stmts(program)),
      conflicts: HashSet::new(),
    };
    let mut names = globals.body_names(top_level_stmts(program));
    if let Program::Module(module) = program {
      for item in &module.body {
        match item {
          ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(export)) => names.extend(declared_names(&export.decl)),
          ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultDecl(export)) => match &export.decl {
            DefaultDecl::Class(ClassExpr { ident: Some(id), .. }) | DefaultDecl::Fn(FnExpr { ident: Some(id), .. }) => {
              names.push(id.to_id());
            }
            _ => {}
          },
          ModuleItem::ModuleDecl(ModuleDecl::Import(import)) => {
            names.extend(import.specifiers.iter().map(|specifier| specifier.local().to_id()));
          }
          _ => {}
        }
      }
    }
    globals.with_scope(names, |globals| program.visit_mut_with(globals));
  }

  /// Preserve the spelling of user bindings, including names observed by direct eval or a later REPL input.
  pub fn rename_helpers(&mut self, program: &mut Program) {
    let helper = HELPERS.with(|helpers| SyntaxContext::empty().apply_mark(helpers.mark()));
    let mut renames = Vec::new();
    let mut rename = |id: &Ident| {
      if id.ctxt != SyntaxContext::empty() && self.names.contains(&id.sym) {
        let name = reserve(&mut self.names, &id.sym);
        renames.push((id.to_id(), (name, id.ctxt)));
      }
    };
    match program {
      Program::Module(module) => {
        for item in &module.body {
          match item {
            ModuleItem::Stmt(Stmt::Decl(Decl::Fn(f))) if f.ident.ctxt == helper => rename(&f.ident),
            ModuleItem::ModuleDecl(ModuleDecl::Import(import)) if import.span.is_dummy() => {
              for specifier in &import.specifiers {
                rename(specifier.local());
              }
            }
            _ => {}
          }
        }
      }
      Program::Script(script) => {
        for stmt in &script.body {
          match stmt {
            Stmt::Decl(Decl::Fn(f)) if f.ident.ctxt == helper => rename(&f.ident),
            // Automatic JSX loads its runtime with a destructured require in scripts.
            Stmt::Decl(Decl::Var(var)) if var.span.is_dummy() => {
              for decl in &var.decls {
                if let Pat::Object(pattern) = &decl.name
                  && let Some(Expr::Call(call)) = decl.init.as_deref()
                  && let Callee::Expr(callee) = &call.callee
                  && matches!(&**callee, Expr::Ident(id) if id.sym == "require" && id.ctxt == self.unresolved)
                {
                  for id in find_pat_ids::<_, Ident>(pattern) {
                    rename(&id);
                  }
                }
              }
            }
            _ => {}
          }
        }
      }
    }
    if !renames.is_empty() {
      let renames = renames.into_iter().collect();
      program.visit_mut_with(&mut IdentRenamer::new(&renames));
    }
  }

  pub fn restore_globals(&self, program: &mut Program) {
    if !self.helper_globals.is_empty() {
      let empty = SyntaxContext::empty();
      let renames = self
        .helper_globals
        .iter()
        .map(|(name, alias)| ((alias.clone(), empty), (name.clone(), empty)))
        .collect();
      program.visit_mut_with(&mut IdentRenamer::new(&renames));
    }
  }
}

#[derive(Default)]
struct PrivateVariables(Vec<Id>);

impl PrivateVariables {
  fn add(&mut self, id: &Ident) {
    if id.sym.starts_with('_') && id.ctxt != SyntaxContext::empty() {
      self.0.push(id.to_id());
    }
  }
}

impl Visit for PrivateVariables {
  fn visit_binding_ident(&mut self, id: &BindingIdent) {
    self.add(id);
  }

  fn visit_class_expr(&mut self, class: &ClassExpr) {
    class.ident.iter().for_each(|id| self.add(id));
    class.visit_children_with(self);
  }
}

struct HelperGlobals<'a> {
  helper: SyntaxContext,
  host: &'a mut HostNames,
  /// The number of scopes around the current node that declare a name.
  visible: HashMap<Atom, usize>,
  /// Whether the helper is one of the legacy decorators, which can work without `Reflect`.
  is_legacy: bool,
  metadata: bool,
  strict: bool,
  conflicts: HashSet<Atom>,
}

impl HelperGlobals<'_> {
  fn is_visible(&self, name: &Atom) -> bool {
    self.visible.get(name).is_some_and(|count| *count > 0)
  }

  /// The default value of a parameter cannot see the declarations of the body.
  fn function<P>(&mut self, params: &mut P, body: &mut Vec<Stmt>)
  where
    P: VisitMutWith<Self> + VisitWith<swc_ecma_utils::DestructuringFinder<Id>>,
  {
    let parent = self.strict;
    self.strict |= has_use_strict(&*body);
    self.with_scope(find_pat_ids(&*params), |this| {
      params.visit_mut_with(this);
      let names = this.body_names(&*body);
      this.with_scope(names, |this| body.visit_mut_with(this));
    });
    self.strict = parent;
  }

  /// The names that a function declares, including `var` in its nested blocks.
  fn body_names<'a>(&self, stmts: impl IntoIterator<Item = &'a Stmt> + Clone) -> Vec<Id> {
    let mut names = block_names(stmts.clone());
    let mut vars = HoistedVars(vec![]);
    for stmt in stmts.clone() {
      stmt.visit_with(&mut vars);
    }
    names.extend(vars.0.iter().map(Ident::to_id));
    if !self.strict {
      names.extend(super::block_functions::hoisted(stmts));
    }
    names
  }

  fn with_scope(&mut self, mut names: Vec<Id>, visit: impl FnOnce(&mut Self)) {
    names.retain(|(name, _)| !name.starts_with('_') && self.host.names.contains(name));
    for (name, _) in &names {
      *self.visible.entry(name.clone()).or_default() += 1;
    }
    visit(self);
    for (name, _) in &names {
      if let Some(count) = self.visible.get_mut(name) {
        *count -= 1;
      }
    }
  }
}

fn top_level_stmts(program: &Program) -> impl Iterator<Item = &Stmt> + Clone {
  let (items, stmts) = match program {
    Program::Module(module) => (&module.body[..], &[][..]),
    Program::Script(script) => (&[][..], &script.body[..]),
  };
  items.iter().filter_map(ModuleItem::as_stmt).chain(stmts)
}

fn declared_names(decl: &Decl) -> Vec<Id> {
  match decl {
    Decl::Class(class) => vec![class.ident.to_id()],
    Decl::Fn(function) => vec![function.ident.to_id()],
    Decl::Using(using) => find_pat_ids(&using.decls),
    Decl::Var(var) => find_pat_ids(&var.decls),
    _ => vec![],
  }
}

/// The names that the statements of a block declare for all of it.
fn block_names<'a>(stmts: impl IntoIterator<Item = &'a Stmt>) -> Vec<Id> {
  let decls = stmts.into_iter().filter_map(|stmt| match stmt {
    Stmt::Decl(decl) => Some(decl),
    _ => None,
  });
  decls.flat_map(declared_names).collect()
}

fn head_names(head: &ForHead) -> Vec<Id> {
  match head {
    ForHead::UsingDecl(using) => find_pat_ids(&using.decls),
    ForHead::VarDecl(var) => find_pat_ids(&var.decls),
    ForHead::Pat(_) => vec![],
  }
}

/// `{ apply: (() => {}).call.bind((() => {}).apply) }`, which is what the helpers need of `Reflect`.
fn reflect_literal() -> Expr {
  let method = |name: &str| {
    let function = ArrowExpr {
      body: Box::new(ArrowFunctionBody::FunctionBody(Default::default())),
      ..Default::default()
    };
    Expr::from(function).make_member(name.into())
  };
  let bind = method("call").make_member("bind".into());
  let apply = KeyValueProp {
    key: PropName::Ident("apply".into()),
    value: Box::new(bind.as_call(DUMMY_SP, vec![method("apply").as_arg()])),
  };
  ObjectLit {
    span: DUMMY_SP,
    props: vec![PropOrSpread::Prop(Box::new(Prop::KeyValue(apply)))],
  }
  .into()
}

impl VisitMut for HelperGlobals<'_> {
  fn visit_mut_arrow_expr(&mut self, arrow: &mut ArrowExpr) {
    match &mut *arrow.body {
      ArrowFunctionBody::Expr(expr) => {
        self.with_scope(find_pat_ids(&arrow.params), |this| {
          arrow.params.visit_mut_with(this);
          expr.visit_mut_with(this);
        });
      }
      ArrowFunctionBody::FunctionBody(body) => self.function(&mut arrow.params, &mut body.stmts),
    }
  }

  fn visit_mut_block_stmt(&mut self, block: &mut BlockStmt) {
    self.with_scope(block_names(&block.stmts), |this| block.visit_mut_children_with(this));
  }

  fn visit_mut_call_expr(&mut self, call: &mut CallExpr) {
    let parent = self.metadata;
    if matches!(&call.callee, Callee::Expr(expr) if matches!(&**expr, Expr::Ident(id) if id.ctxt == self.helper && id.sym == "_ts_metadata"))
    {
      self.metadata = true;
    }
    call.visit_mut_children_with(self);
    self.metadata = parent;
  }

  fn visit_mut_catch_clause(&mut self, clause: &mut CatchClause) {
    let names = clause.param.as_ref().map(find_pat_ids).unwrap_or_default();
    self.with_scope(names, |this| clause.visit_mut_children_with(this));
  }

  fn visit_mut_class_expr(&mut self, class: &mut ClassExpr) {
    let names = class.ident.iter().map(Ident::to_id).collect();
    self.with_scope(names, |this| class.visit_mut_children_with(this));
  }

  fn visit_mut_class(&mut self, class: &mut Class) {
    class.decorators.visit_mut_with(self);
    let parent = std::mem::replace(&mut self.strict, true);
    class.super_class.visit_mut_with(self);
    class.body.visit_mut_with(self);
    self.strict = parent;
  }

  fn visit_mut_constructor(&mut self, constructor: &mut Constructor) {
    let mut stmts = vec![];
    let body = constructor.body.as_mut().map_or(&mut stmts, |body| &mut body.stmts);
    self.function(&mut constructor.params, body);
  }

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    let Expr::Ident(id) = expr else {
      return expr.visit_mut_children_with(self);
    };
    // SWC creates intrinsic metadata with empty contexts. Named types retain their resolved identity, even when the name is also a built-in.
    let metadata = self.metadata && id.span.is_dummy() && id.ctxt == SyntaxContext::empty();
    if !(metadata || id.ctxt == self.helper) || id.sym.starts_with('_') || !self.host.names.contains(&id.sym) {
      return;
    }
    if !self.is_visible(&id.sym) {
      *id = self.host.helper_global(id.sym.clone());
      return;
    }
    if !self.is_visible(&"globalThis".into()) {
      *expr = self
        .host
        .helper_global("globalThis".into())
        .make_member(id.sym.clone().into())
        .into();
      return;
    }
    // Literal constructors are reachable even when both the constructor and globalThis are shadowed.
    let literal: Expr = match id.sym.as_str() {
      "Object" => ObjectLit::default().into(),
      "Array" => ArrayLit::default().into(),
      "String" => Str::from("").into(),
      "Number" => 0.into(),
      "Boolean" => true.into(),
      "Function" => ObjectLit::default().make_member("constructor".into()).into(),
      "Promise" => {
        let function = ArrowExpr {
          is_async: true,
          body: Box::new(ArrowFunctionBody::FunctionBody(Default::default())),
          ..Default::default()
        };
        Expr::from(function).as_call(DUMMY_SP, vec![])
      }
      "Reflect" => {
        *expr = if self.is_legacy {
          // Reflection is optional. Fall back to the helper's own decorator loop.
          *Expr::undefined(DUMMY_SP)
        } else {
          reflect_literal()
        };
        return;
      }
      // A module may hide the global object itself. Keep the missing-name fallback without reading the local binding.
      "globalThis" => {
        *expr = *Expr::undefined(DUMMY_SP);
        return;
      }
      "Map" | "Symbol" | "Error" | "TypeError" | "BigInt" | "Proxy" => {
        if self.conflicts.insert(id.sym.clone()) {
          swc_common::errors::HANDLER.with(|handler| {
            handler
              .struct_err(&format!(
                "Decorator transform cannot access '{}' because both '{}' and 'globalThis' are shadowed",
                id.sym, id.sym
              ))
              .emit()
          });
        }
        return;
      }
      _ => return,
    };
    *expr = literal.make_member("constructor".into()).into();
  }

  fn visit_mut_fn_decl(&mut self, decl: &mut FnDecl) {
    let parent = self.is_legacy;
    self.is_legacy = decl.ident.ctxt == self.helper && decl.ident.sym.starts_with("_ts_");
    decl.visit_mut_children_with(self);
    self.is_legacy = parent;
  }

  fn visit_mut_fn_expr(&mut self, function: &mut FnExpr) {
    let names = function.ident.iter().map(Ident::to_id).collect();
    self.with_scope(names, |this| function.visit_mut_children_with(this));
  }

  fn visit_mut_for_in_stmt(&mut self, stmt: &mut ForInStmt) {
    self.with_scope(head_names(&stmt.left), |this| stmt.visit_mut_children_with(this));
  }

  fn visit_mut_for_of_stmt(&mut self, stmt: &mut ForOfStmt) {
    self.with_scope(head_names(&stmt.left), |this| stmt.visit_mut_children_with(this));
  }

  fn visit_mut_for_stmt(&mut self, stmt: &mut ForStmt) {
    let names = match &stmt.init {
      Some(VarDeclOrExpr::VarDecl(var)) => find_pat_ids(&var.decls),
      _ => vec![],
    };
    self.with_scope(names, |this| stmt.visit_mut_children_with(this));
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    function.decorators.visit_mut_with(self);
    let mut stmts = vec![];
    let body = function.body.as_mut().map_or(&mut stmts, |body| &mut body.stmts);
    self.function(&mut function.params, body);
  }

  fn visit_mut_static_block(&mut self, block: &mut StaticBlock) {
    let names = self.body_names(&block.body.stmts);
    self.with_scope(names, |this| block.body.stmts.visit_mut_with(this));
  }

  fn visit_mut_switch_stmt(&mut self, stmt: &mut SwitchStmt) {
    stmt.discriminant.visit_mut_with(self);
    let names = block_names(stmt.cases.iter().flat_map(|case| &case.cons));
    self.with_scope(names, |this| stmt.cases.visit_mut_with(this));
  }
}

#[test]
fn test_names_in_strings() {
  let read = |text: &str| {
    let mut names = HashSet::new();
    read_names(text, &mut names);
    let mut names: Vec<_> = names.iter().map(ToString::to_string).collect();
    names.sort();
    names.join(" ")
  };
  for (text, expected) in [
    ("typeof _a, b._c1 + d_", "_a _c1"),
    (r"\x5finit_x.push()", "_init_x"),
    (r"\u005finit_x", "_init_x"),
    (r"\u{5F}init_x", "_init_x"),
    (r"\137init_x", "_init_x"),
    (r"eval('\\u005finit' + '\\\\x5fa')", "_a _init"),
    (r"\x5cx5fa", "_a"),
    (r"_a\n_b\u_c", "_a _b _c"),
    (r"_a\u{110000}b\u{ffffffffffffffffffff}\ud83d\", "_a"),
  ] {
    assert_eq!(read(text), expected, "{text}");
  }
}

/// Names that end with many digits need no more memory than their text.
#[test]
fn test_numbered_names() {
  let has = |known: &[&str], name: &str| {
    let known: Vec<_> = known.iter().map(|name| Atom::from(*name)).collect();
    NumberedNames::new(known.iter()).has_prefix(name)
  };
  for (known, name, expected) in [
    (&["_init_x1"][..], "_init_x", true),
    (&["_init_x1"], "_init_x1", true),
    (&["_init_x1"], "_init_x12", false),
    (&["_init_x12", "_init_x2"], "_init_x1", true),
    (&["_init_x12", "_init_x2"], "_init_x3", false),
    (&["_init_x1a"], "_init_x", false),
    (&["_init_x"], "_init_x", true),
    (&["_init_x"], "_init", false),
    (&["_"], "_", true),
    (&["_0123"], "_01", true),
    (&[], "_", false),
  ] {
    assert_eq!(has(known, name), expected, "{known:?} {name}");
  }
  for count in [1000, 2000] {
    let name = Atom::from(format!("_{}", "0".repeat(count)));
    let names = NumberedNames::new([&name].into_iter());
    assert_eq!(names.0, [("_", &name[1..])]);
    assert!(names.has_prefix("_000") && names.has_prefix("_") && !names.has_prefix("_1"));
  }
}

#[test]
fn test_reserve_suffixes() {
  let mut names = HashSet::from([Atom::from("_initClass"), Atom::from("_initClass2")]);
  let mut next = 0;
  for i in 1..=4000 {
    let expected = if i == 1 { i } else { i + 1 };
    assert_eq!(
      reserve_from(&mut names, "_initClass", &mut next),
      format!("_initClass{expected}")
    );
  }
  assert_eq!(next, 4002);
}
