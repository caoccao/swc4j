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
//! The functions and the variables that the output needs for the constant enums of objects without a known type.
//!
//! A module has them at its top. All names of a script are global variables, so scripts use one object instead, which is a
//! property of `globalThis` with a name that no variable can have:
//!
//! ```js
//! _enumOf(o, "E", "A").A; // in a module
//! globalThis["swc4j.constants"]._enumOf(o, "E", "A").A; // in a script
//! ```

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use swc_atoms::Atom;
use swc_common::sync::Lrc;
use swc_common::{DUMMY_SP, FileName, SourceMap, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_parser::parse_file_as_script;
use swc_ecma_utils::{DropSpan, ExprFactory};
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::names::{reserve, reserve_from};

/// The name of the object that scripts share.
const SHARED: &str = "swc4j.constants";

/// The variables and functions of the file `enum_constants.js`.
const NAMES: [&str; 6] = ["_addEnums", "_constants", "_enumOf", "_keepEnums", "_link", "_methodOf"];

static CODE: LazyLock<Vec<Stmt>> = LazyLock::new(|| {
  let source_map = Lrc::new(SourceMap::default());
  let name = FileName::Custom("enum_constants.js".into()).into();
  let file = source_map.new_source_file(name, include_str!("enum_constants.js"));
  let script = parse_file_as_script(&file, Default::default(), EsVersion::latest(), None, &mut vec![]);
  let mut stmts = script.map(|script| script.body).unwrap_or_default();
  stmts.visit_mut_with(&mut DropSpan);
  stmts
});

/// The names of the functions in one file, and the ones that its code uses.
pub(super) struct ConstantHelpers {
  names: HashMap<&'static str, Atom>,
  /// The object with the functions in a script, and the name of the values that only this script uses.
  shared: Option<(Expr, Atom)>,
  used: HashSet<&'static str>,
}

fn ident(name: &Atom) -> Ident {
  Ident::new_no_ctxt(name.clone(), DUMMY_SP)
}

/// A number for the text of a script.
fn hash(text: &str) -> u64 {
  let add = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
  text.bytes().fold(0xcbf2_9ce4_8422_2325, add)
}

/// A global value, also if the program has something else with its name.
fn global_value(name: &str, names: &HashSet<Atom>, unresolved: SyntaxContext) -> Expr {
  let is_free = |name: &str| !names.contains(&Atom::from(name));
  let global = |name: &str| Ident::new(name.into(), DUMMY_SP, unresolved);
  if !is_free(name) && is_free("globalThis") {
    global("globalThis").make_member(name.into()).into()
  } else {
    global(name).into()
  }
}

impl ConstantHelpers {
  pub fn new(names: &mut HashSet<Atom>, unresolved: SyntaxContext, script: Option<&str>) -> Self {
    let shared = script.map(|text| {
      let object = Ident::new("globalThis".into(), DUMMY_SP, unresolved);
      let object = object.computed_member(Str::from(SHARED));
      (object.into(), format!("{:x}", hash(text)).into())
    });
    Self {
      names: NAMES.iter().map(|name| (*name, reserve(names, name))).collect(),
      shared,
      used: HashSet::new(),
    }
  }

  fn value(&mut self, name: &'static str) -> Expr {
    self.used.insert(name);
    match &self.shared {
      Some((object, _)) => object.clone().make_member(name.into()).into(),
      None => ident(&self.names[name]).into(),
    }
  }

  /// The call of a function.
  pub fn call(&mut self, name: &'static str, args: impl IntoIterator<Item = Expr>) -> Expr {
    let args = args.into_iter().map(ExprFactory::as_arg).collect();
    self.value(name).as_call(DUMMY_SP, args)
  }

  /// The variable for a value that the code uses several times, but only right after the assignment.
  pub fn link(&mut self) -> Expr {
    self.value("_link")
  }

  pub fn set_link(&mut self, value: Expr) -> Expr {
    let target = match self.link() {
      Expr::Member(member) => member.into(),
      Expr::Ident(id) => id.into(),
      _ => return value,
    };
    value.make_assign_to(AssignOp::Assign, target)
  }

  /// The expressions for the values that several places use, and the declarations of these values.
  pub fn share(&mut self, values: Vec<Expr>, names: &mut HashSet<Atom>) -> (Vec<Expr>, Vec<ModuleItem>) {
    if values.is_empty() {
      return (values, vec![]);
    }
    let count = values.len();
    let Some((object, script)) = &self.shared else {
      let mut next = 0;
      let mut declarations = vec![];
      let names = values.into_iter().map(|value| {
        let name = ident(&reserve_from(names, "_enum", &mut next));
        let decl = value.into_var_decl(VarDeclKind::Var, name.clone().into());
        declarations.push(Stmt::Decl(decl.into()).into());
        name.into()
      });
      return (names.collect(), declarations);
    };
    let list = object.clone().make_member("enums".into());
    let list = list.computed_member(Str::from(script.clone()));
    let elems = values.into_iter().map(|value| Some(value.as_arg())).collect();
    let array = ArrayLit { span: DUMMY_SP, elems };
    // A declaration in a block has no global name, and it does not change the value of the script.
    let decl = array
      .make_assign_to(AssignOp::Assign, list.clone().into())
      .into_var_decl(VarDeclKind::Const, ident(&reserve(names, "_enum")).into());
    let block = BlockStmt {
      stmts: vec![Stmt::Decl(decl.into())],
      ..Default::default()
    };
    let index = |index: usize| list.clone().computed_member(Number::from(index)).into();
    ((0..count).map(index).collect(), vec![Stmt::Block(block).into()])
  }

  /// The code of the functions, which comes before all other statements.
  pub fn declarations(&self, names: &HashSet<Atom>, unresolved: SyntaxContext) -> Vec<ModuleItem> {
    let is_script = self.shared.is_some();
    let mut functions = vec![];
    let mut wrapper = None;
    for stmt in CODE.iter() {
      match stmt {
        Stmt::Block(_) => wrapper = is_script.then(|| stmt.clone()),
        Stmt::Decl(Decl::Fn(function)) if !is_script && !self.is_needed(&function.ident.sym) => {}
        _ => functions.push(stmt.clone()),
      }
    }
    if !is_script && self.used.contains("_link") {
      let declarator = VarDeclarator {
        span: DUMMY_SP,
        name: Ident::new_no_ctxt("_link".into(), DUMMY_SP).into(),
        init: None,
        definite: false,
      };
      let variable = VarDecl {
        decls: vec![declarator],
        ..Default::default()
      };
      functions.insert(1, Stmt::Decl(variable.into()));
    }
    let mut stmts = match wrapper {
      Some(mut wrapper) => {
        wrapper.visit_mut_with(&mut Functions(functions));
        vec![wrapper]
      }
      None => functions,
    };
    let helpers = self;
    stmts.visit_mut_with(&mut FileNames {
      helpers,
      names,
      unresolved,
    });
    stmts.into_iter().map(ModuleItem::from).collect()
  }

  fn is_needed(&self, name: &str) -> bool {
    self.used.contains(name) || (name == "_addEnums" && self.used.contains("_keepEnums"))
  }
}

/// Puts the functions into the code around them.
struct Functions(Vec<Stmt>);

impl VisitMut for Functions {
  noop_visit_mut_type!();

  fn visit_mut_stmts(&mut self, stmts: &mut Vec<Stmt>) {
    let is_place = |stmt: &Stmt| matches!(stmt, Stmt::Expr(stmt) if stmt.expr.is_lit());
    if let Some(index) = stmts.iter().position(is_place) {
      stmts.splice(index..=index, self.0.drain(..));
    } else {
      stmts.visit_mut_children_with(self);
    }
  }
}

/// Uses the names of a file in the functions.
struct FileNames<'a> {
  helpers: &'a ConstantHelpers,
  names: &'a HashSet<Atom>,
  unresolved: SyntaxContext,
}

impl VisitMut for FileNames<'_> {
  noop_visit_mut_type!();

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    match expr {
      Expr::Ident(id) if matches!(&*id.sym, "Object" | "Reflect" | "WeakMap" | "globalThis") => {
        *expr = global_value(&id.sym, self.names, self.unresolved);
      }
      _ => expr.visit_mut_children_with(self),
    }
  }

  fn visit_mut_ident(&mut self, id: &mut Ident) {
    if let Some(name) = self.helpers.names.get(&*id.sym) {
      id.sym = name.clone();
    }
  }
}
