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
use swc_common::{DUMMY_SP, Span, Spanned, SyntaxContext};
use swc_ecma_ast::*;
use swc_ecma_parser::error::SyntaxError;
use swc_ecma_utils::{ExprFactory, find_pat_ids};
use swc_ecma_visit::{Visit, VisitMut, VisitMutWith, VisitWith, noop_visit_mut_type, noop_visit_type};

use super::namespaces::define_property;
use super::output_syntax::{check_import, check_module_source, check_named_export};
use crate::diagnostics::{DiagnosticKind, ParseDiagnostic, ParseDiagnosticsError, span_to_range};
use crate::parse::ParsedSourceInner;
use crate::type_only::HoistedVars;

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

/// Substitute constant enum members before removing the aliases that qualify them.
pub(crate) fn inline_constants(
  module: &mut Module,
  constants: &crate::symbols::EnumConstants,
  source: &ParsedSourceInner,
) -> Result<(), ParseDiagnosticsError> {
  struct Constants<'a>(&'a crate::symbols::EnumConstants);
  impl VisitMut for Constants<'_> {
    noop_visit_mut_type!();

    fn visit_mut_expr(&mut self, expr: &mut Expr) {
      let member = match expr {
        Expr::Member(member) => Some(&*member),
        Expr::OptChain(chain) => chain.base.as_member(),
        _ => None,
      };
      if let Some(value) = member.and_then(|member| self.0.literals.get(&member.span)) {
        *expr = value.clone();
      } else {
        expr.visit_mut_children_with(self);
      }
    }

    fn visit_mut_stmt(&mut self, stmt: &mut Stmt) {
      // A synthesized string must end the directive prologue even before TypeScript stripping.
      let was_member = matches!(stmt, Stmt::Expr(stmt) if matches!(&*stmt.expr, Expr::Member(_) | Expr::OptChain(_)));
      stmt.visit_mut_children_with(self);
      if was_member {
        super::var_decl_imports::guard_directive(Some(stmt));
      }
    }

    fn visit_mut_ts_module_block(&mut self, body: &mut TsModuleBlock) {
      body.body.retain_mut(|item| match item {
        ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(alias)) => {
          if let Some(value) = self.0.literals.get(&alias.id.span) {
            let decl = Decl::Var(Box::new(
              value.clone().into_var_decl(VarDeclKind::Const, alias.id.clone().into()),
            ));
            *item = if alias.is_export {
              ModuleDecl::ExportDecl(ExportDecl { span: alias.span, decl }).into()
            } else {
              Stmt::Decl(decl).into()
            };
          }
          true
        }
        ModuleItem::Stmt(Stmt::Decl(Decl::TsEnum(decl)))
        | ModuleItem::ModuleDecl(ModuleDecl::ExportDecl(ExportDecl {
          decl: Decl::TsEnum(decl),
          ..
        })) => !self.0.erased.contains(&decl.id.span),
        _ => true,
      });
      body.visit_mut_children_with(self);
    }
  }
  if let Some(span) = constants.unresolved {
    return Err(ParseDiagnosticsError(vec![ParseDiagnostic::new(
      DiagnosticKind::Invalid("Cannot resolve const enum member".into()),
      span_to_range(span),
      &source.specifier,
      &source.text,
    )]));
  }
  if !constants.literals.is_empty() || !constants.erased.is_empty() {
    module.visit_mut_with(&mut Constants(constants));
  }
  Ok(())
}

/// Erase aliases whose targets have no runtime representation, including
/// chains, before selecting a loader. Leave actual values of merged names.
pub(crate) fn filter_assignments(
  module: &mut Module,
  types: &HashSet<Atom>,
  type_exports: &HashSet<Span>,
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
    ModuleItem::ModuleDecl(ModuleDecl::TsExportAssignment(export)) => !type_exports.contains(&export.span),
    ModuleItem::ModuleDecl(ModuleDecl::ExportDefaultExpr(export)) => !type_exports.contains(&export.span),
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
/// `owns` has the variables that tell whether an alias has a value. An alias
/// of a script is a property of the global object, so it needs `var`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lower_assignments(
  module: &mut Module,
  unresolved: SyntaxContext,
  object: &Expr,
  owns: &HashMap<Atom, Ident>,
  constants: &crate::symbols::EnumConstants,
  is_global: bool,
  text: &str,
) -> HashSet<&'static str> {
  let kind = if is_global {
    VarDeclKind::Var
  } else {
    VarDeclKind::Const
  };
  let mut references = HashSet::new();
  let mut export_assignment = None;
  for item in mem::take(&mut module.body) {
    match item {
      ModuleItem::ModuleDecl(ModuleDecl::TsImportEquals(import)) => {
        if let TsModuleRef::TsExternalModuleRef(module) = &import.module_ref {
          check_module_source(&module.expr, text);
          references.insert("require");
        }
        if import.is_export {
          references.insert("exports");
        }
        let own = owns.get(&import.id.sym);
        let literal = constants.literals.get(&import.id.span);
        push_import_equals(*import, kind, &mut module.body, unresolved, object, own, literal);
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
    let own = expr.as_ident().and_then(|id| owns.get(&id.sym));
    let stmt = export_if(own, assign(target, expr, span), span);
    module.body.push(stmt.into());
  }
  references
}

/// Nothing is exported if the alias turns out to be only a type.
fn export_if(own: Option<&Ident>, export: Stmt, span: Span) -> Stmt {
  match own {
    Some(own) => Stmt::If(IfStmt {
      span,
      test: Box::new(own.clone().into()),
      cons: Box::new(export),
      alt: None,
    }),
    None => export,
  }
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
  elements: &HashMap<SyntaxContext, (Span, bool)>,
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
        check_import(&import, &source.text);
        (import.src, import.span, import.with)
      }
      ModuleItem::ModuleDecl(ModuleDecl::ExportNamed(export)) if export.specifiers.is_empty() => {
        check_named_export(&export, &source.text);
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
  let mut check = ModuleExpressions::new(elements);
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
  elements: &HashMap<SyntaxContext, (Span, bool)>,
) -> Result<(), ParseDiagnosticsError> {
  let mut check = ModuleExpressions::new(elements);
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

struct ModuleExpressions<'a> {
  /// The calls of the JSX elements with a factory that only some positions allow.
  elements: &'a HashMap<SyntaxContext, (Span, bool)>,
  /// The element whose factory is being visited. The factory has no position of its own.
  element: Option<Span>,
  in_function: bool,
  errors: Vec<(&'static str, Span)>,
}

impl<'a> ModuleExpressions<'a> {
  fn new(elements: &'a HashMap<SyntaxContext, (Span, bool)>) -> Self {
    Self {
      elements,
      element: None,
      in_function: false,
      errors: vec![],
    }
  }

  fn add(&mut self, feature: &'static str, span: Span) {
    let span = self.element.unwrap_or(span);
    // Each element has the same factory, so the first one is enough.
    if self.element.is_none() || !self.errors.iter().any(|(known, _)| *known == feature) {
      self.errors.push((feature, span));
    }
  }
}

impl Visit for ModuleExpressions<'_> {
  noop_visit_type!();

  fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
    let old = mem::replace(&mut self.in_function, true);
    arrow.visit_children_with(self);
    self.in_function = old;
  }

  fn visit_await_expr(&mut self, expr: &AwaitExpr) {
    if !self.in_function {
      self.add("Top-level await", expr.span);
    }
    expr.visit_children_with(self);
  }

  fn visit_call_expr(&mut self, call: &CallExpr) {
    let Some(&(element, is_fragment)) = self.elements.get(&call.ctxt) else {
      return call.visit_children_with(self);
    };
    let count = usize::from(is_fragment).min(call.args.len());
    let parent = self.element.replace(element);
    call.callee.visit_with(self);
    call.args[..count].visit_with(self);
    self.element = parent;
    call.args[count..].visit_with(self);
  }

  fn visit_for_of_stmt(&mut self, stmt: &ForOfStmt) {
    if stmt.is_await && !self.in_function {
      self.add("Top-level for await", stmt.span);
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
      self.add("import.meta", expr.span);
    }
  }

  fn visit_using_decl(&mut self, decl: &UsingDecl) {
    if decl.is_await && !self.in_function {
      self.add("Top-level await using", decl.span);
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
  kind: VarDeclKind,
  body: &mut Vec<ModuleItem>,
  unresolved: SyntaxContext,
  object: &Expr,
  own: Option<&Ident>,
  literal: Option<&Expr>,
) {
  let id = import.id;
  let init = match import.module_ref {
    TsModuleRef::TsEntityName(_) if let Some(value) = literal => value.clone(),
    TsModuleRef::TsEntityName(name) => entity_name_to_expr(name),
    TsModuleRef::TsExternalModuleRef(module_ref) => require_call(module_ref.expr, module_ref.span, unresolved),
  };
  body.push(
    Stmt::Decl(Decl::Var(Box::new(VarDecl {
      span: import.span,
      ctxt: id.ctxt,
      kind,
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
    body.push(export_if(own, stmt, start).into());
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
