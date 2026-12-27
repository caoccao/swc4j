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
//! A module has them at its top. All names of a script are global variables, so a script has one variable for all of them,
//! whose name depends on its text:
//!
//! ```js
//! _enumOf(o, "E", "A").A; // in a module
//! _constants_1a2b3c._enumOf(o, "E", "A").A; // in a script
//! ```

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use swc_atoms::Atom;
use swc_common::sync::Lrc;
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, FileName, SourceMap};
use swc_ecma_ast::*;
use swc_ecma_parser::parse_file_as_script;
use swc_ecma_utils::{DropSpan, ExprFactory};
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use super::names::{reserve, reserve_from};
use super::optional_chains::CallVariable;

/// The variables and functions of the file `enum_constants.js`.
const NAMES: [&str; 18] = [
  "_addEnums",
  "_constants",
  "_enumOf",
  "_enumOfKey",
  "_extend",
  "_fieldKey",
  "_hold",
  "_inheritEnums",
  "_isMissing",
  "_isMissingCall",
  "_isMissingMethod",
  "_isSkipped",
  "_keepEnums",
  "_link",
  "_methodOf",
  "_none",
  "_start",
  "_take",
];

/// The functions and what they need, except for `_constants`.
const NEEDED: [(&str, &str); 9] = [
  ("_enumOf", "_enumOfKey"),
  ("_extend", "_link"),
  ("_hold", "_link"),
  ("_inheritEnums", "_addEnums"),
  ("_isMissingMethod", "_isMissingCall"),
  ("_keepEnums", "_addEnums"),
  ("_keepEnums", "_inheritEnums"),
  ("_start", "_link"),
  ("_take", "_link"),
];

/// The variable of a script.
const SCRIPT: &str = "_script";

/// The variable of all scripts for the table, in the code of the functions and in the output. Another version of the table
/// needs another name.
const SHARED: (&str, &str) = ("_shared", "_constants_shared_3");

/// The property for the values that several places of a script use.
const VALUES: &str = "values";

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
  /// The name of the function or of the variable that tells whether an optional call runs.
  pub call: Atom,
  /// The place for the variable in the current code.
  pub call_variable: CallVariable,
  /// Whether the body of the current function needs the variable.
  pub has_function_call: bool,
  /// Whether code outside of functions needs it.
  has_global_call: bool,
  /// The name of the parameter for the key of an optional call.
  pub key: Atom,
  pub eval_name: Option<u64>,
  names: HashMap<&'static str, Atom>,
  /// The variable of a script.
  pub script: Option<Atom>,
  /// The name of the parameter for the object of an optional call.
  pub target: Atom,
  used: HashSet<&'static str>,
  /// The values that several places of a script use.
  values: Vec<Expr>,
}

fn ident(name: &Atom) -> Ident {
  Ident::new_no_ctxt(name.clone(), DUMMY_SP)
}

/// A number for the text of a script.
pub(super) fn hash(text: &str) -> u64 {
  let add = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
  text.bytes().fold(0xcbf2_9ce4_8422_2325, add)
}

/// Keep temporary names visible to dynamic eval inside the reserved 16-digit range.
pub(super) fn reserve_helper(names: &mut HashSet<Atom>, next: &mut u64) -> Atom {
  loop {
    let name = Atom::from(format!("_constants_{next:016x}"));
    *next = next.wrapping_add(1);
    if names.insert(name.clone()) {
      return name;
    }
  }
}

impl ConstantHelpers {
  pub fn new(names: &mut HashSet<Atom>, script: Option<&str>, mut eval_name: Option<u64>) -> Self {
    let script = script.map(|text| reserve_helper(names, &mut hash(text)));
    let mut allocate = |name: &str| match &mut eval_name {
      Some(next) => reserve_helper(names, next),
      None => reserve(names, name),
    };
    let own_names = match &script {
      // The code of the functions is in a function of its own.
      Some(name) => HashMap::from([(SCRIPT, name.clone()), (SHARED.0, SHARED.1.into())]),
      None => NAMES.iter().map(|name| (*name, allocate(name))).collect(),
    };
    Self {
      call: allocate("_call"),
      call_variable: CallVariable::Global,
      has_function_call: false,
      has_global_call: false,
      key: allocate("_key"),
      names: own_names,
      script,
      target: allocate("_target"),
      eval_name,
      used: HashSet::new(),
      values: vec![],
    }
  }

  /// The call of a function.
  pub fn call(&mut self, name: &'static str, args: impl IntoIterator<Item = Expr>) -> Expr {
    let args = args.into_iter().map(ExprFactory::as_arg).collect();
    self.value(name).as_call(DUMMY_SP, args)
  }

  /// A function or a variable.
  pub fn value(&mut self, name: &'static str) -> Expr {
    self.used.insert(name);
    match &self.script {
      Some(script) => ident(script).make_member(name.into()).into(),
      None => ident(&self.names[name]).into(),
    }
  }

  /// The variable for optional calls in code that is in no function.
  pub fn global_call(&mut self) -> Expr {
    match &self.script {
      Some(script) => ident(script)
        .make_member(IdentName::new(self.call.clone(), DUMMY_SP))
        .into(),
      None => {
        self.has_global_call = true;
        ident(&self.call).into()
      }
    }
  }

  /// The expressions for the values that several places use, and the declarations of these values.
  pub fn share(&mut self, values: Vec<Expr>, names: &mut HashSet<Atom>) -> (Vec<Expr>, Vec<ModuleItem>) {
    if let Some(script) = &self.script {
      let list = ident(script).make_member(VALUES.into());
      let index = |index: usize| list.clone().computed_member(Number::from(index)).into();
      let shared = (0..values.len()).map(index).collect();
      self.values = values;
      return (shared, vec![]);
    }
    let mut next = 0;
    let mut declarations = vec![];
    let names = values.into_iter().map(|value| {
      let name = ident(&match &mut self.eval_name {
        Some(next) => reserve_helper(names, next),
        None => reserve_from(names, "_enum", &mut next),
      });
      let decl = value.into_var_decl(VarDeclKind::Var, name.clone().into());
      declarations.push(Stmt::Decl(decl.into()).into());
      name.into()
    });
    (names.collect(), declarations)
  }

  /// The code of the functions, which comes before all other statements.
  pub fn declarations(&mut self) -> Vec<ModuleItem> {
    let is_script = self.script.is_some();
    let mut functions = vec![];
    if self.has_global_call {
      functions.push(temporary(&self.call));
    }
    let mut wrapper = vec![];
    for stmt in CODE.iter() {
      match stmt {
        Stmt::Block(block) if is_script => wrapper = block.stmts.clone(),
        Stmt::Block(_) => {}
        _ if is_script || declared_name(stmt).is_none_or(|name| self.is_needed(name)) => functions.push(stmt.clone()),
        _ => {}
      }
    }
    let mut stmts = if is_script {
      wrapper.visit_mut_with(&mut Functions(functions));
      wrapper
    } else {
      functions
    };
    stmts.visit_mut_with(&mut FileNames(self));
    stmts.into_iter().map(ModuleItem::from).collect()
  }

  fn is_needed(&self, name: &str) -> bool {
    let is_part = |(function, part): &(&str, &str)| *part == name && self.is_needed(function);
    name == "_constants" || self.used.contains(name) || NEEDED.iter().any(is_part)
  }
}

/// A temporary for an optional call or the enum table of a base class.
pub(super) fn temporary(name: &Atom) -> Stmt {
  let variable = VarDeclarator {
    span: DUMMY_SP,
    name: ident(name).into(),
    init: None,
    definite: false,
  };
  let decl = VarDecl {
    decls: vec![variable],
    ..Default::default()
  };
  Stmt::Decl(decl.into())
}

/// The name of a function or of a variable.
fn declared_name(stmt: &Stmt) -> Option<&str> {
  match stmt {
    Stmt::Decl(Decl::Fn(function)) => Some(&*function.ident.sym),
    Stmt::Decl(Decl::Var(variable)) => Some(&*variable.decls.first()?.name.as_ident()?.sym),
    _ => None,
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

/// Uses the names and the values of a file in the functions.
struct FileNames<'a>(&'a mut ConstantHelpers);

impl VisitMut for FileNames<'_> {
  noop_visit_mut_type!();

  fn visit_mut_expr(&mut self, expr: &mut Expr) {
    match expr {
      Expr::Lit(Lit::Str(text)) if text.value == SCRIPT => {
        if let Some(name) = &self.0.script {
          *expr = Str::from(name.clone()).into();
        }
      }
      Expr::Lit(Lit::Str(text)) if text.value == VALUES => {
        let values = self.0.values.take().into_iter();
        *expr = ArrayLit {
          span: DUMMY_SP,
          elems: values.map(|value| Some(value.as_arg())).collect(),
        }
        .into();
      }
      _ => expr.visit_mut_children_with(self),
    }
  }

  fn visit_mut_ident(&mut self, id: &mut Ident) {
    if let Some(name) = self.0.names.get(&*id.sym) {
      id.sym = name.clone();
    }
  }
}
