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

use std::collections::{HashMap, HashSet};
use std::mem;

use swc_atoms::Atom;
use swc_common::util::take::Take;
use swc_common::{DUMMY_SP, Span, Spanned, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_parser::error::SyntaxError;
use swc_ecma_utils::{ExprFactory, find_pat_ids};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_type};

use crate::diagnostics::{DiagnosticKind, ParseDiagnostic, ParseDiagnosticsError, span_to_range};
use crate::parse::ParsedSourceInner;
use crate::type_only::{HoistedVars, refers_to_type_only};

/// What an import or a re-export with only types, e.g.
/// `import { type T } from "m"`, becomes: nothing, or a load of the module for
/// its side effects, as in the TypeScript transform.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct EmptiedDeclarations {
  /// Whether to keep imports with only types, as `importsNotUsedAsValues` set
  /// to preserve and `verbatimModuleSyntax` do.
  pub keep_imports: bool,
  /// Whether to keep re-exports with only types, as `verbatimModuleSyntax` does.
  pub keep_exports: bool,
}

/// Erase aliases whose targets have no runtime representation, including
/// chains, before selecting a loader. Leave actual values of merged names.
pub(crate) fn filter_assignments(
  module: &mut Module,
  types: &HashSet<Atom>,
  type_uses: &HashSet<Id>,
  emptied: EmptiedDeclarations,
  source: &ParsedSourceInner,
) -> Result<(), ParseDiagnosticsError> {
  // Check duplicates before the first assignment can disappear as a type.
  if let Some(export) = module
    .body
    .iter()
    .filter_map(|item| match item {
      ModuleItem::ModuleDecl(ModuleDecl::TsExportAssignment(export)) => Some(export),
      _ => None,
    })
    .nth(1)
  {
    return Err(ParseDiagnosticsError(vec![ParseDiagnostic::new(
      DiagnosticKind::DuplicateExportAssignment,
      span_to_range(export.span),
      &source.specifier,
      &source.text,
    )]));
  }
  module.body.retain_mut(|item| match item {
    ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => {
      if import.is_type_only || types.contains(&import.id.sym) {
        return false;
      }
      import.is_export
        || !type_uses.contains(&import.id.to_id())
        || (emptied.keep_imports && matches!(import.module_ref, TsModuleRef::TsExternalModuleRef(_)))
    }
    ModuleItem::ModuleDecl(ModuleDecl::TsExportAssignment(export)) => !refers_to_type_only(&export.expr, types),
    ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultExpr(export)) => !refers_to_type_only(&export.expr, types),
    ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(export)) if export.src.is_none() => {
      export.specifiers.retain(|specifier| !matches!(specifier,
        ExportSpecifier::Named(ExportNamedSpecifier { orig: ModuleExportName::Ident(id), .. }) if types.contains(&id.sym)));
      !export.specifiers.is_empty() || (emptied.keep_exports && !export.type_only)
    }
    _ => true,
  });
  Ok(())
}

/// Lower TypeScript assignments before the TypeScript pass can discard
/// duplicates or change exported aliases to ES exports. Leave ES declarations
/// for that pass to elide. Only generated references reserve wrapper names.
pub(crate) fn lower_assignments(
  module: &mut Module,
  unresolved: SyntaxContext,
  object: &Expr,
) -> HashSet<&'static str> {
  let mut references = HashSet::new();
  let mut export_assignment = None;
  for item in mem::take(&mut module.body) {
    match item {
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => {
        if matches!(import.module_ref, TsModuleRef::TsExternalModuleRef(_)) {
          references.insert("require");
        }
        if import.is_export {
          references.insert("exports");
        }
        push_import_equals(*import, &mut module.body, unresolved, object);
      }
      ModuleItem::ModuleDecl(ModuleDecl::TsExportAssignment(export)) => {
        export_assignment = Some(export);
      }
      item => module.body.push(item),
    }
  }
  if let Some(TsExportAssignment { span, expr }) = export_assignment {
    references.insert("module");
    let target = member(
      ident("module", span.shrink_to_lo(), unresolved),
      "exports".into(),
      span.shrink_to_lo(),
    );
    module.body.push(assign(target, expr, span).into());
  }
  references
}

const WRAPPER_NAMES: &[&str] = &["exports", "module", "require", "__filename", "__dirname"];

/// Finish conversion after type stripping, before JSX chooses its loader.
/// Empty imports and re-exports load only for side effects. Other runtime ES
/// declarations require a module transform that this transpiler does not run.
pub(crate) fn to_commonjs_script(
  module: Module,
  source: &ParsedSourceInner,
  mut references: HashSet<&'static str>,
  directives: usize,
  unresolved: SyntaxContext,
) -> Result<Script, ParseDiagnosticsError> {
  let diagnostic = |kind, span: Span| {
    let error = ParseDiagnostic::new(kind, span_to_range(span), &source.specifier, &source.text);
    if span.is_dummy() {
      error.without_location()
    } else {
      error
    }
  };
  let mut diagnostics = vec![];
  let mut namespace_exports = None;
  let mut reported_exports = HashSet::new();
  let mut body = Vec::with_capacity(module.body.len());
  let mut loads = vec![];
  for item in module.body {
    let (src, span, attributes) = match item {
      ModuleItem::Stmt(statement) => {
        body.push(statement);
        continue;
      }
      ModuleItem::ModuleDecl(ModuleDecl::Import(import)) if import.phase != ImportPhase::Evaluation => {
        let phase = if import.phase == ImportPhase::Defer {
          "Deferred imports"
        } else {
          "Source imports"
        };
        diagnostics.push(diagnostic(DiagnosticKind::ModuleOnly(phase), import.span));
        continue;
      }
      ModuleItem::ModuleDecl(ModuleDecl::Import(import)) if import.specifiers.is_empty() => {
        (import.src, import.span, import.with)
      }
      ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(export)) if export.specifiers.is_empty() => {
        let Some(src) = export.src else { continue };
        (src, export.span, export.with)
      }
      ModuleItem::ModuleDecl(declaration) => {
        let kind = || DiagnosticKind::Syntax(SyntaxError::ImportExportInScript);
        if declaration.span().is_dummy()
          && let ModuleDecl::ExportDecl(ExportDecl {
            decl: Decl::Var(var), ..
          }) = &declaration
        {
          // SWC groups the synthetic variables from multiple namespaces into a single export.
          let spans = namespace_exports.get_or_insert_with(|| namespace_spans(source, true));
          for decl in &var.decls {
            if let Some(id) = decl.name.as_ident()
              && !reported_exports.insert(id.sym.clone())
            {
              continue;
            }
            let span = decl
              .name
              .as_ident()
              .and_then(|id| spans.get(&id.sym))
              .copied()
              .unwrap_or(decl.span);
            diagnostics.push(diagnostic(kind(), span));
          }
        } else {
          diagnostics.push(diagnostic(kind(), declaration.span()));
        }
        continue;
      }
    };
    references.insert("require");
    if let Some(attributes) = attributes {
      diagnostics.push(diagnostic(
        DiagnosticKind::ModuleOnly("Import attributes"),
        attributes.span,
      ));
      continue;
    }
    loads.push(require_statement(*src, span, unresolved));
  }
  for (binding, lexical) in top_level_bindings(&body) {
    if references.contains(binding.sym.as_str()) || (lexical && WRAPPER_NAMES.contains(&binding.sym.as_str())) {
      diagnostics.push(reserved_binding(binding, source));
    }
  }
  let mut check = ModuleExpressions::default();
  body.visit_with(&mut check);
  for (feature, span) in check.errors {
    diagnostics.push(diagnostic(DiagnosticKind::ModuleOnly(feature), span));
  }
  if !diagnostics.is_empty() {
    diagnostics.sort_by_key(|diagnostic| diagnostic.range().start);
    return Err(ParseDiagnosticsError(diagnostics));
  }
  let position = directives.min(body.len());
  body.splice(position..position, loads);
  super::var_decl_imports::guard_directive(body.get_mut(position));
  Ok(Script {
    span: module.span,
    body,
    shebang: module.shebang,
  })
}

/// TypeScript emits synthetic `var` bindings for namespaces. Recover the
/// original export or name from the immutable, pre-transform program.
fn namespace_spans(source: &ParsedSourceInner, exported: bool) -> HashMap<Atom, Span> {
  let mut spans = HashMap::new();
  let mut record = |namespace: &TsModuleDecl, export: Option<Span>| {
    if let Some(id) = namespace.id.as_ident()
      && crate::type_only::is_instantiated_namespace(namespace)
    {
      spans.entry(id.sym.clone()).or_insert(export.unwrap_or(id.span));
    }
  };
  match &*source.program {
    Program::Module(module) => {
      for item in &module.body {
        match item {
          ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(ExportDecl {
            decl: Decl::TsModule(namespace),
            span,
          })) => record(namespace, exported.then_some(*span)),
          ModuleItem::Stmt(Stmt::Decl(Decl::TsModule(namespace))) if !exported => record(namespace, None),
          _ => {}
        }
      }
    }
    Program::Script(script) if !exported => {
      for stmt in &script.body {
        if let Stmt::Decl(Decl::TsModule(namespace)) = stmt {
          record(namespace, None);
        }
      }
    }
    _ => {}
  }
  spans
}

/// An async script host can execute await but has no module metadata.
pub(crate) fn check_script_import_meta(
  module: &Module,
  source: &ParsedSourceInner,
) -> Result<(), ParseDiagnosticsError> {
  let mut check = ModuleExpressions::default();
  module.visit_with(&mut check);
  if let Some((_, span)) = check.errors.into_iter().find(|(feature, _)| *feature == "import.meta") {
    return Err(ParseDiagnosticsError(vec![ParseDiagnostic::new(
      DiagnosticKind::ImportMetaInScript,
      span_to_range(span),
      &source.specifier,
      &source.text,
    )]));
  }
  Ok(())
}

#[derive(Default)]
struct ModuleExpressions {
  in_function: bool,
  errors: Vec<(&'static str, Span)>,
}

impl Visit for ModuleExpressions {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    let old = mem::replace(&mut self.in_function, true);
    arrow.visit_children_with(self);
    self.in_function = old;
  }

  fn visit_await_expr(&mut self, expr: &AwaitExpr) {
    if !self.in_function {
      self.errors.push(("Top-level await", expr.span));
    }
    expr.visit_children_with(self);
  }

  fn visit_for_of_stmt(&mut self, stmt: &ForOfStmt) {
    if stmt.is_await && !self.in_function {
      self.errors.push(("Top-level for await", stmt.span));
    }
    stmt.visit_children_with(self);
  }

  fn visit_function(&mut self, function: &Function) {
    // Method and parameter decorators run at class definition time, including on async methods.
    function.decorators.visit_with(self);
    for param in &function.params {
      param.decorators.visit_with(self);
    }
    let old = mem::replace(&mut self.in_function, true);
    for param in &function.params {
      param.pat.visit_with(self);
    }
    function.body.visit_with(self);
    self.in_function = old;
  }

  fn visit_meta_prop_expr(&mut self, expr: &MetaPropExpr) {
    if expr.kind == MetaPropKind::ImportMeta {
      self.errors.push(("import.meta", expr.span));
    }
  }

  fn visit_using_decl(&mut self, decl: &UsingDecl) {
    if decl.is_await && !self.in_function {
      self.errors.push(("Top-level await using", decl.span));
    }
    decl.visit_children_with(self);
  }
}

/// A precompiled fragment can become null. Reserve the loader only after the precompiler has selected its runtime modules.
pub(super) fn check_runtime_require(script: &Script, source: &ParsedSourceInner) -> Result<(), ParseDiagnosticsError> {
  if let Some((binding, _)) = top_level_bindings(&script.body)
    .into_iter()
    .find(|(id, _)| id.sym == "require")
  {
    return Err(ParseDiagnosticsError(vec![reserved_binding(binding, source)]));
  }
  Ok(())
}

fn reserved_binding(binding: Ident, source: &ParsedSourceInner) -> ParseDiagnostic {
  let span = if binding.span.is_dummy() {
    namespace_spans(source, false)
      .get(&binding.sym)
      .copied()
      .unwrap_or(binding.span)
  } else {
    binding.span
  };
  let diagnostic = ParseDiagnostic::new(
    DiagnosticKind::ReservedCommonJsName(binding.sym),
    span_to_range(span),
    &source.specifier,
    &source.text,
  );
  if span.is_dummy() {
    diagnostic.without_location()
  } else {
    diagnostic
  }
}

/// Collect surviving top-level bindings after type stripping. Block-scoped
/// declarations only conflict at the top level, while var also crosses blocks.
fn top_level_bindings(body: &[Stmt]) -> Vec<(Ident, bool)> {
  let mut bindings = vec![];
  let mut vars = HoistedVars(vec![]);
  body.visit_with(&mut vars);
  bindings.extend(vars.0.into_iter().map(|id| (id, false)));
  for item in body {
    let Stmt::Decl(decl) = item else {
      continue;
    };
    let declarators = match decl {
      Decl::Class(class) => {
        bindings.push((class.ident.clone(), true));
        continue;
      }
      Decl::Fn(function) => {
        bindings.push((function.ident.clone(), false));
        continue;
      }
      Decl::Var(var) if var.kind != VarDeclKind::Var => &var.decls,
      Decl::Using(using) => &using.decls,
      _ => continue,
    };
    for declarator in declarators {
      bindings.extend(
        find_pat_ids::<_, Ident>(&declarator.name)
          .into_iter()
          .map(|id| (id, true)),
      );
    }
  }
  bindings
}

/// `require("m");`
fn require_statement(src: Str, span: Span, unresolved: SyntaxContext) -> Stmt {
  Stmt::Expr(ExprStmt {
    span,
    expr: Box::new(require_call(src, span, unresolved)),
  })
}

fn require_call(src: Str, span: Span, unresolved: SyntaxContext) -> Expr {
  // Map the loader start without taking the enclosing statement's trailing comments.
  let span = span.shrink_to_lo();
  Expr::Call(CallExpr {
    span,
    ctxt: SyntaxContext::empty(),
    callee: Callee::Expr(Box::new(ident("require", span, unresolved))),
    args: vec![ExprOrSpread {
      spread: None,
      expr: Box::new(Expr::Lit(Lit::Str(Str {
        span: src.span,
        value: src.value,
        raw: None,
      }))),
    }],
    type_args: None,
  })
}

fn push_import_equals(
  import: TsImportEqualsDecl,
  body: &mut Vec<ModuleItem>,
  unresolved: SyntaxContext,
  object: &Expr,
) {
  let id = import.id;
  let init = match import.module_ref {
    TsModuleRef::TsEntityName(name) => entity_name_to_expr(name),
    TsModuleRef::TsExternalModuleRef(module_ref) => require_call(module_ref.expr, module_ref.span, unresolved),
  };
  body.push(
    Stmt::Decl(Decl::Var(Box::new(VarDecl {
      span: import.span,
      ctxt: id.ctxt,
      kind: VarDeclKind::Const,
      declare: false,
      decls: vec![VarDeclarator {
        // Only the outer declaration owns a trailing comment.
        span: id.span,
        name: Pat::Ident(BindingIdent {
          id: id.clone(),
          type_ann: None,
        }),
        init: Some(Box::new(init)),
        definite: false,
      }],
    })))
    .into(),
  );
  if import.is_export {
    let start = import.span.shrink_to_lo();
    let receiver = ident("exports", start, unresolved);
    let stmt = if id.sym == "__proto__" {
      define_proto_export(receiver, start, id, object)
    } else {
      let exports = member(receiver, id.sym.clone(), id.span);
      assign(exports, Box::new(Expr::Ident(id)), start)
    };
    body.push(stmt.into());
  }
}

pub(crate) fn object_constructor(names: &HashSet<Atom>, unresolved: SyntaxContext) -> Expr {
  if !names.contains(&Atom::from("Object")) {
    ident("Object", DUMMY_SP, unresolved)
  } else if !names.contains(&Atom::from("globalThis")) {
    ident("globalThis", DUMMY_SP, unresolved)
      .make_member("Object".into())
      .into()
  } else {
    ObjectLit::default().make_member("constructor".into()).into()
  }
}

/// The exports of a namespace block that a plain assignment sets, in source order.
pub(crate) struct NamespaceSlots {
  directives: usize,
  names: Vec<Atom>,
  seen: HashSet<Atom>,
}

impl NamespaceSlots {
  pub fn new(directives: usize) -> Self {
    Self {
      directives,
      names: vec![],
      seen: HashSet::new(),
    }
  }

  pub fn insert(&mut self, name: Atom) {
    if self.seen.insert(name.clone()) {
      self.names.push(name);
    }
  }
}

/// SWC preserves declaration spans on generated statements and the child name on namespace initializers.
pub(crate) struct NamespaceExports<'a> {
  pub spans: &'a HashMap<Span, HashSet<Atom>>,
  pub slots: &'a HashMap<Span, NamespaceSlots>,
  pub children: &'a HashSet<Span>,
  pub patterns: &'a HashSet<Span>,
  pub object: &'a Expr,
}

impl VisitMut for NamespaceExports<'_> {
  fn visit_mut_bin_expr(&mut self, bin: &mut BinExpr) {
    bin.visit_mut_children_with(self);
    // A nested namespace or enum may merge with an own member, never an inherited object.
    if bin.op == BinaryOp::LogicalOr
      && bin.span.is_dummy()
      && let Expr::Member(member) = &*bin.left
      && let MemberProp::Ident(name) = &member.prop
      && self.children.contains(&name.span)
      && bin.right.is_assign()
    {
      let span = name.span;
      let own = self
        .object
        .clone()
        .with_span(span)
        .make_member("getOwnPropertyDescriptor".into())
        .as_call(
          span,
          vec![member.obj.clone().as_arg(), Str::from(name.sym.clone()).as_arg()],
        );
      let define = define_property(
        *member.obj.clone(),
        name.sym.clone(),
        ObjectLit::default().into(),
        self.object,
        span,
      );
      *bin.right = define.make_member(name.clone()).into();
      // Read the own member once. Object(v) === v holds only for objects and functions, so configurable primitive slots such as a function's name and length are replaced.
      let value = Ident::new_private("value".into(), DUMMY_SP);
      let reusable = self
        .object
        .clone()
        .with_span(span)
        .as_call(span, vec![value.clone().as_arg()])
        .make_eq(value.clone())
        .make_bin(BinaryOp::LogicalAnd, value.clone());
      let check = ArrowExpr {
        params: vec![value.into()],
        body: Box::new(ArrowFunctionBody::Expr(Box::new(reusable))),
        ..Default::default()
      };
      *bin.left = check.as_call(
        span,
        vec![own.make_bin(BinaryOp::LogicalAnd, *bin.left.take()).as_arg()],
      );
    }
  }

  fn visit_mut_expr_stmt(&mut self, stmt: &mut ExprStmt) {
    stmt.visit_mut_children_with(self);
    if self.spans.contains_key(&stmt.span) {
      if let Expr::Seq(seq) = &mut *stmt.expr {
        for expr in &mut seq.exprs {
          self.define_export(expr, false, stmt.span);
        }
      } else {
        self.define_export(&mut stmt.expr, false, stmt.span);
      }
    }
  }

  fn visit_mut_function(&mut self, function: &mut Function) {
    function.visit_mut_children_with(self);
    // SWC keeps the original module block span on the namespace wrapper.
    if let Some(body) = &mut function.body
      && let Some(slots) = self.slots.get(&body.span)
      && let [param] = function.params.as_slice()
      && let Pat::Ident(receiver) = &param.pat
    {
      let index = slots.directives.min(body.stmts.len());
      body
        .stmts
        .insert(index, reserve_slots(&receiver.id, &slots.names, self.object));
    }
  }

  fn visit_mut_member_expr(&mut self, member: &mut MemberExpr) {
    member.visit_mut_children_with(self);
    // A destructuring target must remain assignable. Create the own slot when the target is evaluated.
    if let MemberProp::Ident(name) = &member.prop
      && self.patterns.contains(&name.span)
    {
      *member.obj = define_property(
        *member.obj.take(),
        name.sym.clone(),
        *Expr::undefined(DUMMY_SP),
        self.object,
        name.span,
      );
    }
  }
}

impl NamespaceExports<'_> {
  fn define_export(&self, expr: &mut Expr, reverse: bool, span: Span) {
    let Expr::Assign(assign) = expr else { return };
    let AssignTarget::Simple(SimpleAssignTarget::Member(target)) = &mut assign.left else {
      return;
    };
    let name = if let MemberProp::Computed(key) = &mut target.prop {
      // Numeric enum members use the result of the inner assignment for the reverse mapping.
      if key.expr.is_assign() {
        self.define_export(&mut key.expr, true, span);
        return;
      }
      if !matches!(&*key.expr, Expr::Lit(Lit::Str(s)) if s.value == "__proto__") {
        return;
      }
      "__proto__".into()
    } else if let MemberProp::Ident(id) = &target.prop
      && self.spans.get(&span).is_some_and(|names| names.contains(&id.sym))
    {
      id.sym.clone()
    } else {
      return;
    };
    let define = define_property(
      *target.obj.take(),
      name,
      *assign.right.take(),
      self.object,
      if target.prop.span().is_dummy() {
        span
      } else {
        target.prop.span()
      },
    );
    *expr = if reverse {
      define.make_member("__proto__".into()).into()
    } else {
      define
    };
  }
}

fn define_proto_export(receiver: Expr, span: Span, id: Ident, object: &Expr) -> Stmt {
  let name = Str {
    span: id.span,
    value: id.sym.clone().into(),
    raw: None,
  };
  Stmt::Expr(ExprStmt {
    span,
    expr: Box::new(define_property(receiver, name, Expr::Ident(id), object, span)),
  })
}

fn define_property(receiver: Expr, name: impl Into<Expr>, value: Expr, object: &Expr, span: Span) -> Expr {
  // A descriptor's "value" key must not give an anonymous member assignment a new inferred name.
  let value = if matches!(
    value.unwrap_parens(),
    Expr::Arrow(_) | Expr::Class(ClassExpr { ident: None, .. }) | Expr::Fn(FnExpr { ident: None, .. })
  ) {
    Expr::Seq(SeqExpr {
      span: value.span(),
      exprs: vec![Box::new(0.into()), Box::new(value)],
    })
  } else {
    value
  };
  let property = |name: &str, value: Expr| {
    PropOrSpread::Prop(Box::new(Prop::KeyValue(KeyValueProp {
      key: PropName::Ident(IdentName::new(name.into(), DUMMY_SP)),
      value: Box::new(value),
    })))
  };
  let descriptor = ObjectLit {
    span: DUMMY_SP,
    props: vec![
      property("value", value),
      property("enumerable", true.into()),
      property("writable", true.into()),
      property("configurable", true.into()),
    ],
  };
  let define = object.clone().with_span(span).make_member("defineProperty".into());
  define.as_call(span, vec![receiver.as_arg(), name.into().as_arg(), descriptor.as_arg()])
}

/// Creates an own property for each name that an assignment could not create,
/// because the nearest property of that name has a setter or is read-only. A
/// property is not created otherwise, because it could be enumerated before
/// the namespace assigns it.
///
/// ```js
/// for (const name of ["x"]) {
///   let owner = N, slot;
///   while (owner && !(slot = Object.getOwnPropertyDescriptor(owner, name))) owner = Object.getPrototypeOf(owner);
///   if (slot && !slot.writable) Object.defineProperty(N, name, { ... });
/// }
/// ```
fn reserve_slots(receiver: &Ident, names: &[Atom], object: &Expr) -> Stmt {
  let [name, owner, slot] = ["name", "owner", "slot"].map(|name| Ident::new_private(name.into(), DUMMY_SP));
  let assign = |id: &Ident, value: Expr| -> Expr { value.make_assign_to(AssignOp::Assign, id.clone().into()) };
  let call = |method: &str, args| object.clone().make_member(method.into()).as_call(DUMMY_SP, args);
  let descriptor = call(
    "getOwnPropertyDescriptor",
    vec![owner.clone().as_arg(), name.clone().as_arg()],
  );
  let missing = Expr::Unary(UnaryExpr {
    span: DUMMY_SP,
    op: UnaryOp::Bang,
    arg: Box::new(assign(&slot, descriptor)),
  });
  let readonly = Expr::Unary(UnaryExpr {
    span: DUMMY_SP,
    op: UnaryOp::Bang,
    arg: slot.clone().make_member("writable".into()).into(),
  });
  let define = define_property(
    receiver.clone().into(),
    name.clone(),
    *Expr::undefined(DUMMY_SP),
    object,
    DUMMY_SP,
  );
  let declarator = |id: &Ident, init: Option<Expr>| VarDeclarator {
    span: DUMMY_SP,
    name: id.clone().into(),
    init: init.map(Box::new),
    definite: false,
  };
  let declare = |kind, decls| VarDecl {
    kind,
    decls,
    ..Default::default()
  };
  let next = call("getPrototypeOf", vec![owner.clone().as_arg()]);
  let stmts = vec![
    declare(
      VarDeclKind::Let,
      vec![
        declarator(&owner, Some(receiver.clone().into())),
        declarator(&slot, None),
      ],
    )
    .into(),
    Stmt::While(WhileStmt {
      span: DUMMY_SP,
      test: Box::new(owner.clone().make_bin(BinaryOp::LogicalAnd, missing)),
      body: Box::new(assign(&owner, next).into_stmt()),
    }),
    Stmt::If(IfStmt {
      span: DUMMY_SP,
      test: Box::new(slot.make_bin(BinaryOp::LogicalAnd, readonly)),
      cons: Box::new(define.into_stmt()),
      alt: None,
    }),
  ];
  let names = names
    .iter()
    .map(|name| Some(Str::from(name.clone()).as_arg()))
    .collect();
  Stmt::ForOf(ForOfStmt {
    left: ForHead::VarDecl(Box::new(declare(VarDeclKind::Const, vec![declarator(&name, None)]))),
    right: Box::new(Expr::Array(ArrayLit {
      span: DUMMY_SP,
      elems: names,
    })),
    body: Box::new(Stmt::Block(BlockStmt {
      stmts,
      ..Default::default()
    })),
    ..Default::default()
  })
}

/// `A.B.C` as an expression.
pub(super) fn entity_name_to_expr(name: TsEntityName) -> Expr {
  match name {
    TsEntityName::Ident(ident) => Expr::Ident(ident),
    TsEntityName::TsQualifiedName(qualified) => {
      let TsQualifiedName { left, right, .. } = *qualified;
      Expr::Member(MemberExpr {
        span: DUMMY_SP,
        obj: Box::new(entity_name_to_expr(left)),
        prop: MemberProp::Ident(IdentName::new(right.sym, right.span)),
      })
    }
  }
}

fn ident(name: &str, span: Span, ctxt: SyntaxContext) -> Expr {
  Expr::Ident(Ident::new(name.into(), span, ctxt))
}

fn member(object: Expr, property: Atom, span: Span) -> MemberExpr {
  MemberExpr {
    span: object.span(),
    obj: Box::new(object),
    prop: MemberProp::Ident(IdentName::new(property, span)),
  }
}

/// `target = value;`
fn assign(target: MemberExpr, value: Box<Expr>, span: Span) -> Stmt {
  Stmt::Expr(ExprStmt {
    span,
    expr: Box::new(Expr::Assign(AssignExpr {
      span: span.shrink_to_lo(),
      op: AssignOp::Assign,
      left: AssignTarget::Simple(SimpleAssignTarget::Member(target)),
      right: value,
    })),
  })
}
