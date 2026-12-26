use crate::ast::{
    AssignOp, BinaryOp, BindingPattern, ExportKind, Expr, ExprKind, ImportKind, InterpPart,
    ListItem, MapEntry, MatchBody, MatchPattern, MethodDef, Param, Program, Stmt, StmtKind,
    UnaryOp,
};
use crate::diagnostic::{suggest_similar, Diagnostic};
use crate::span::{SourceFile, Span};
use std::collections::{HashMap, HashSet};

/// Static analysis and gradual type-checking results.
pub struct CheckResult {
    pub errors: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug, Clone)]
struct VarInfo {
    name: String,
    is_const: bool,
    type_ann: Option<String>,
    inferred_type: Option<&'static str>,
    used: bool,
    is_exported: bool,
    span: Span,
}

#[derive(Debug)]
struct Scope {
    vars: Vec<VarInfo>,
    index: HashMap<String, usize>,
    is_global: bool,
}

impl Scope {
    fn new(is_global: bool) -> Self {
        Self {
            vars: Vec::new(),
            index: HashMap::new(),
            is_global,
        }
    }

    fn contains(&self, name: &str) -> bool {
        self.index.contains_key(name)
    }

    fn get(&self, name: &str) -> Option<&VarInfo> {
        self.index.get(name).and_then(|&i| self.vars.get(i))
    }

    fn get_mut(&mut self, name: &str) -> Option<&mut VarInfo> {
        self.index.get(name).and_then(|&i| self.vars.get_mut(i))
    }

    fn insert(&mut self, info: VarInfo) {
        let idx = self.vars.len();
        self.index.insert(info.name.clone(), idx);
        self.vars.push(info);
    }
}

struct Checker<'a> {
    source: &'a SourceFile,
    scopes: Vec<Scope>,
    hoisted_decls: HashSet<(usize, usize, String)>,
    fn_depth: usize,
    loop_depth: usize,
    inside_blueprint: bool,
    return_types: Vec<Option<String>>,
    errors: Vec<Diagnostic>,
    warnings: Vec<Diagnostic>,
}

/// Run static analysis and gradual type checking on a parsed program.
pub fn check_program(source: &SourceFile, program: &Program, builtins: &[&str]) -> CheckResult {
    let mut checker = Checker {
        source,
        scopes: Vec::new(),
        hoisted_decls: HashSet::new(),
        fn_depth: 0,
        loop_depth: 0,
        inside_blueprint: false,
        return_types: Vec::new(),
        errors: Vec::new(),
        warnings: Vec::new(),
    };

    // Scope 0: built-in globals (always marked used; allow shadowing at module top level).
    checker.push_scope(true);
    for &name in builtins {
        if let Some(scope) = checker.scopes.last_mut() {
            if !scope.contains(name) {
                scope.insert(VarInfo {
                    name: name.to_string(),
                    is_const: false,
                    type_ann: None,
                    inferred_type: None,
                    used: true,
                    is_exported: false,
                    span: Span::dummy(),
                });
            }
        }
    }

    // Scope 1: top-level module scope.
    checker.push_scope(true);

    // Hoist top-level functions and blueprints so mutual recursion and forward calls work.
    checker.hoist_top_level(&program.stmts);

    // Check top-level statements.
    checker.check_block_stmts(&program.stmts);

    checker.pop_scope(); // module scope
    checker.pop_scope(); // builtin scope

    CheckResult {
        errors: checker.errors,
        warnings: checker.warnings,
    }
}

impl<'a> Checker<'a> {
    fn emit_error(&mut self, code: &'static str, message: impl Into<String>, span: Span) {
        self.errors
            .push(Diagnostic::error(code, message, span, &self.source.name));
    }

    fn emit_error_hint(
        &mut self,
        code: &'static str,
        message: impl Into<String>,
        span: Span,
        hint: impl Into<String>,
    ) {
        self.errors.push(
            Diagnostic::error(code, message, span, &self.source.name).with_hint(hint),
        );
    }

    fn emit_warning_hint(
        &mut self,
        code: &'static str,
        message: impl Into<String>,
        span: Span,
        hint: impl Into<String>,
    ) {
        self.warnings.push(
            Diagnostic::warning(code, message, span, &self.source.name).with_hint(hint),
        );
    }

    fn push_scope(&mut self, is_global: bool) {
        self.scopes.push(Scope::new(is_global));
    }

    fn pop_scope(&mut self) {
        let Some(scope) = self.scopes.pop() else {
            return;
        };
        if !scope.is_global {
            for var in scope.vars {
                if !var.used && !var.is_exported && !var.name.starts_with('_') {
                    self.emit_warning_hint(
                        "W201",
                        format!("unused variable '{}'", var.name),
                        var.span,
                        format!("prefix with '_{}' if this is intentionally unused", var.name),
                    );
                }
            }
        }
    }

    fn hoist_top_level(&mut self, stmts: &[Stmt]) {
        for stmt in stmts {
            match &stmt.kind {
                StmtKind::FnDecl { name, .. } => {
                    self.hoist_decl(name, stmt.span, Some("fn"), false);
                }
                StmtKind::BlueprintDecl { name, .. } => {
                    self.hoist_decl(name, stmt.span, None, false);
                }
                StmtKind::Export(ExportKind::Stmt(inner)) => match &inner.kind {
                    StmtKind::FnDecl { name, .. } => {
                        self.hoist_decl(name, inner.span, Some("fn"), true);
                    }
                    StmtKind::BlueprintDecl { name, .. } => {
                        self.hoist_decl(name, inner.span, None, true);
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    fn hoist_decl(
        &mut self,
        name: &str,
        span: Span,
        inferred_type: Option<&'static str>,
        is_exported: bool,
    ) {
        self.hoisted_decls.insert((span.start, span.end, name.to_string()));
        if self.declare_var(name, false, None, inferred_type, true, span) {
            if is_exported {
                self.mark_exported_current(name);
            }
        }
    }

    fn mark_exported_current(&mut self, name: &str) {
        if let Some(scope) = self.scopes.last_mut() {
            if let Some(info) = scope.get_mut(name) {
                info.is_exported = true;
                info.used = true;
            }
        }
    }

    /// Declare a variable in the current (innermost) scope.
    /// Returns `true` if inserted, `false` if duplicate (`E208`).
    fn declare_var(
        &mut self,
        name: &str,
        is_const: bool,
        type_ann: Option<String>,
        inferred_type: Option<&'static str>,
        used: bool,
        span: Span,
    ) -> bool {
        if let Some(scope) = self.scopes.last() {
            if name != "_" && scope.contains(name) {
                self.emit_error_hint(
                    "E208",
                    format!("duplicate declaration of '{}' in the same scope", name),
                    span,
                    "use a different name, reassign without 'lowkey'/'deadass', or shadow in a nested block",
                );
                return false;
            }
        }
        if let Some(scope) = self.scopes.last_mut() {
            if name == "_" && scope.contains("_") {
                return true;
            }
            scope.insert(VarInfo {
                name: name.to_string(),
                is_const,
                type_ann,
                inferred_type,
                used,
                is_exported: false,
                span,
            });
            return true;
        }
        false
    }

    fn lookup_var(&self, name: &str) -> Option<&VarInfo> {
        for scope in self.scopes.iter().rev() {
            if let Some(info) = scope.get(name) {
                return Some(info);
            }
        }
        None
    }

    fn lookup_var_mut(&mut self, name: &str) -> Option<&mut VarInfo> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(info) = scope.get_mut(name) {
                return Some(info);
            }
        }
        None
    }

    fn emit_undefined_var(&mut self, name: &str, span: Span) {
        let mut candidates: Vec<&str> = Vec::new();
        for scope in self.scopes.iter().rev() {
            for var in &scope.vars {
                candidates.push(var.name.as_str());
            }
        }
        if let Some(suggestion) = suggest_similar(name, candidates) {
            let suggestion = suggestion.to_string();
            self.emit_error_hint(
                "E201",
                format!("undefined variable '{}'", name),
                span,
                format!("did you mean '{}'?", suggestion),
            );
        } else {
            self.emit_error("E201", format!("undefined variable '{}'", name), span);
        }
    }

    fn use_var(&mut self, name: &str, span: Span) {
        if let Some(info) = self.lookup_var_mut(name) {
            info.used = true;
        } else {
            self.emit_undefined_var(name, span);
        }
    }

    fn check_type_compat(&mut self, expected: &str, actual: &str, span: Span, context: &str) {
        if !is_known_type(expected) {
            return;
        }
        if !types_compatible(expected, actual) {
            self.emit_error(
                "E207",
                format!(
                    "type mismatch in {}: expected '{}', got '{}'",
                    context, expected, actual
                ),
                span,
            );
        }
    }

    fn check_block_stmts(&mut self, stmts: &[Stmt]) {
        let mut terminator: Option<&'static str> = None;
        let mut warned_unreachable = false;

        for stmt in stmts {
            if let Some(term) = terminator {
                if !warned_unreachable {
                    self.emit_warning_hint(
                        "W202",
                        format!("unreachable statement after '{}'", term),
                        stmt.span,
                        "remove this dead code or move it before the control-flow exit",
                    );
                    warned_unreachable = true;
                }
            }

            self.check_stmt(stmt);

            if terminator.is_none() {
                terminator = match stmt.kind {
                    StmtKind::Return(_) => Some("yeet"),
                    StmtKind::Break => Some("dip"),
                    StmtKind::Continue => Some("skip"),
                    StmtKind::Throw(_) => Some("crashout"),
                    _ => None,
                };
            }
        }
    }

    fn check_scoped_block(&mut self, stmts: &[Stmt]) {
        self.push_scope(false);
        self.check_block_stmts(stmts);
        self.pop_scope();
    }

    fn check_params(&mut self, params: &[Param], mark_used: bool) {
        let mut seen: HashSet<&str> = HashSet::new();
        for param in params {
            if param.name != "_" && !seen.insert(param.name.as_str()) {
                self.emit_error(
                    "E206",
                    format!("duplicate parameter name '{}'", param.name),
                    param.span,
                );
                continue;
            }
            let default_type = if let Some(default_expr) = &param.default {
                self.check_expr(default_expr);
                let inferred = self.infer_expr_type(default_expr);
                if let (Some(ann), Some(actual)) = (param.type_ann.as_deref(), inferred) {
                    self.check_type_compat(
                        ann,
                        actual,
                        default_expr.span,
                        &format!("default value for parameter '{}'", param.name),
                    );
                }
                inferred
            } else {
                None
            };
            if param.name == "_" {
                self.declare_var(
                    "_",
                    false,
                    param.type_ann.clone(),
                    default_type,
                    true,
                    param.span,
                );
            } else if let Some(scope) = self.scopes.last_mut() {
                if !scope.contains(&param.name) {
                    scope.insert(VarInfo {
                        name: param.name.clone(),
                        is_const: false,
                        type_ann: param.type_ann.clone(),
                        inferred_type: if param.type_ann.is_some() {
                            None
                        } else {
                            default_type
                        },
                        used: mark_used,
                        is_exported: false,
                        span: param.span,
                    });
                }
            }
        }
    }

    fn check_fn_body(
        &mut self,
        params: &[Param],
        return_type: &Option<String>,
        body: &[Stmt],
        inside_blueprint: bool,
    ) {
        self.push_scope(false);
        self.fn_depth += 1;
        let saved_loop_depth = self.loop_depth;
        self.loop_depth = 0;
        let saved_blueprint = self.inside_blueprint;
        self.inside_blueprint = inside_blueprint;
        self.return_types.push(return_type.clone());

        self.check_params(params, true);
        self.check_block_stmts(body);

        self.return_types.pop();
        self.inside_blueprint = saved_blueprint;
        self.loop_depth = saved_loop_depth;
        self.fn_depth -= 1;
        self.pop_scope();
    }

    fn check_method(&mut self, method: &MethodDef) {
        let inside_bp = !method.is_static;
        self.check_fn_body(&method.params, &method.return_type, &method.body, inside_bp);
    }

    fn check_stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::VarDecl {
                pattern,
                is_const,
                type_ann,
                init,
            } => {
                self.check_expr(init);
                let inferred = self.infer_expr_type(init);
                let is_global = self.scopes.last().map_or(false, |s| s.is_global);

                match pattern {
                    BindingPattern::Ident(name) => {
                        if let (Some(ann), Some(actual)) = (type_ann.as_deref(), inferred) {
                            self.check_type_compat(
                                ann,
                                actual,
                                init.span,
                                &format!("declaration of '{}'", name),
                            );
                        }
                        self.declare_var(
                            name,
                            *is_const,
                            type_ann.clone(),
                            inferred,
                            is_global,
                            stmt.span,
                        );
                    }
                    BindingPattern::List(names) => {
                        if let (Some(ann), Some(actual)) = (type_ann.as_deref(), inferred) {
                            self.check_type_compat(ann, actual, init.span, "list destructuring");
                        }
                        for name in names {
                            self.declare_var(name, *is_const, None, None, is_global, stmt.span);
                        }
                    }
                    BindingPattern::Map(pairs) => {
                        if let (Some(ann), Some(actual)) = (type_ann.as_deref(), inferred) {
                            self.check_type_compat(ann, actual, init.span, "map destructuring");
                        }
                        for (_key, local) in pairs {
                            self.declare_var(local, *is_const, None, None, is_global, stmt.span);
                        }
                    }
                }
            }
            StmtKind::FnDecl {
                name,
                params,
                return_type,
                is_async: _,
                body,
            } => {
                let was_hoisted = self.scopes.len() == 2
                    && self
                        .hoisted_decls
                        .contains(&(stmt.span.start, stmt.span.end, name.clone()));
                if !was_hoisted {
                    let is_global = self.scopes.last().map_or(false, |s| s.is_global);
                    self.declare_var(name, false, None, Some("fn"), is_global, stmt.span);
                }
                let inside_bp = self.inside_blueprint;
                self.check_fn_body(params, return_type, body, inside_bp);
            }
            StmtKind::BlueprintDecl {
                name,
                fields,
                parent,
                methods,
            } => {
                let was_hoisted = self.scopes.len() == 2
                    && self
                        .hoisted_decls
                        .contains(&(stmt.span.start, stmt.span.end, name.clone()));
                if !was_hoisted {
                    let is_global = self.scopes.last().map_or(false, |s| s.is_global);
                    self.declare_var(name, false, None, None, is_global, stmt.span);
                }
                if let Some(parent_name) = parent {
                    self.use_var(parent_name, stmt.span);
                }
                // Check blueprint constructor fields for duplicates and valid default expressions.
                self.push_scope(false);
                self.check_params(fields, true);
                self.pop_scope();

                for method in methods {
                    self.check_method(method);
                }
            }
            StmtKind::If {
                cond,
                then_body,
                else_ifs,
                else_body,
            } => {
                self.check_expr(cond);
                self.check_scoped_block(then_body);
                for (econd, ebody) in else_ifs {
                    self.check_expr(econd);
                    self.check_scoped_block(ebody);
                }
                if let Some(ebody) = else_body {
                    self.check_scoped_block(ebody);
                }
            }
            StmtKind::ForIn {
                index_var,
                item_var,
                iterable,
                body,
            } => {
                self.check_expr(iterable);
                self.push_scope(false);
                if let Some(idx) = index_var {
                    self.declare_var(idx, false, None, None, true, stmt.span);
                }
                self.declare_var(item_var, false, None, None, true, stmt.span);
                self.loop_depth += 1;
                self.check_block_stmts(body);
                self.loop_depth -= 1;
                self.pop_scope();
            }
            StmtKind::While { cond, body } => {
                self.check_expr(cond);
                self.loop_depth += 1;
                self.check_scoped_block(body);
                self.loop_depth -= 1;
            }
            StmtKind::Return(expr_opt) => {
                if self.fn_depth == 0 {
                    self.emit_error_hint(
                        "E204",
                        "'yeet' can only be used inside a function ('cook' or method)",
                        stmt.span,
                        "wrap this code in a 'cook' function or remove 'yeet'",
                    );
                }
                if let Some(expr) = expr_opt {
                    self.check_expr(expr);
                    if self.fn_depth > 0 {
                        if let Some(Some(ret_ann)) = self.return_types.last().cloned() {
                            if let Some(actual) = self.infer_expr_type(expr) {
                                self.check_type_compat(
                                    &ret_ann,
                                    actual,
                                    expr.span,
                                    "return value",
                                );
                            }
                        }
                    }
                } else if self.fn_depth > 0 {
                    if let Some(Some(ret_ann)) = self.return_types.last().cloned() {
                        self.check_type_compat(&ret_ann, "ghost", stmt.span, "return value");
                    }
                }
            }
            StmtKind::Break => {
                if self.loop_depth == 0 {
                    self.emit_error_hint(
                        "E203",
                        "'dip' can only be used inside a loop ('spin' or 'grind')",
                        stmt.span,
                        "move 'dip' inside a 'spin' or 'grind' loop",
                    );
                }
            }
            StmtKind::Continue => {
                if self.loop_depth == 0 {
                    self.emit_error_hint(
                        "E203",
                        "'skip' can only be used inside a loop ('spin' or 'grind')",
                        stmt.span,
                        "move 'skip' inside a 'spin' or 'grind' loop",
                    );
                }
            }
            StmtKind::Throw(expr) => {
                self.check_expr(expr);
            }
            StmtKind::TryCatch {
                try_body,
                catch_var,
                catch_body,
                finally_body,
            } => {
                self.check_scoped_block(try_body);
                if let Some(cbody) = catch_body {
                    self.push_scope(false);
                    if let Some(cv) = catch_var {
                        self.declare_var(cv, false, None, None, true, stmt.span);
                    }
                    self.check_block_stmts(cbody);
                    self.pop_scope();
                }
                if let Some(fbody) = finally_body {
                    self.check_scoped_block(fbody);
                }
            }
            StmtKind::Import { source, kind } => {
                let is_global = self.scopes.last().map_or(false, |s| s.is_global);
                match kind {
                    ImportKind::Default { alias } => {
                        let binding = alias
                            .clone()
                            .unwrap_or_else(|| module_stem(source));
                        if !binding.is_empty() {
                            self.declare_var(&binding, false, None, None, is_global, stmt.span);
                        }
                    }
                    ImportKind::Named { items } => {
                        for (orig, alias) in items {
                            let binding = alias.as_deref().unwrap_or(orig);
                            self.declare_var(binding, false, None, None, is_global, stmt.span);
                        }
                    }
                }
            }
            StmtKind::Export(kind) => match kind {
                ExportKind::Stmt(inner) => {
                    self.check_stmt(inner);
                    match &inner.kind {
                        StmtKind::VarDecl { pattern, .. } => match pattern {
                            BindingPattern::Ident(name) => self.mark_exported_current(name),
                            BindingPattern::List(names) => {
                                for name in names {
                                    self.mark_exported_current(name);
                                }
                            }
                            BindingPattern::Map(pairs) => {
                                for (_k, local) in pairs {
                                    self.mark_exported_current(local);
                                }
                            }
                        },
                        StmtKind::FnDecl { name, .. }
                        | StmtKind::BlueprintDecl { name, .. } => {
                            self.mark_exported_current(name);
                        }
                        _ => {}
                    }
                }
                ExportKind::Names(names) => {
                    for name in names {
                        if let Some(info) = self.lookup_var_mut(name) {
                            info.used = true;
                            info.is_exported = true;
                        } else {
                            self.emit_undefined_var(name, stmt.span);
                        }
                    }
                }
            },
            StmtKind::Block(stmts) => {
                self.check_scoped_block(stmts);
            }
            StmtKind::Expr(expr) => {
                self.check_expr(expr);
            }
        }
    }

    fn check_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Int(_)
            | ExprKind::Float(_)
            | ExprKind::Bool(_)
            | ExprKind::Ghost
            | ExprKind::Str(_) => {}
            ExprKind::InterpStr(parts) => {
                for part in parts {
                    if let InterpPart::Expr(e) = part {
                        self.check_expr(e);
                    }
                }
            }
            ExprKind::Ident(name) => {
                self.use_var(name, expr.span);
            }
            ExprKind::Me => {
                if !self.inside_blueprint {
                    self.emit_error_hint(
                        "E205",
                        "'me' can only be used inside a blueprint method",
                        expr.span,
                        "use 'me' inside a non-static method of a 'blueprint'",
                    );
                }
            }
            ExprKind::List(items) => {
                for item in items {
                    match item {
                        ListItem::Expr(e) | ListItem::Spread(e) => self.check_expr(e),
                    }
                }
            }
            ExprKind::Map(entries) => {
                for entry in entries {
                    match entry {
                        MapEntry::Pair { value, .. } | MapEntry::Spread(value) => {
                            self.check_expr(value)
                        }
                    }
                }
            }
            ExprKind::Range { start, end, .. } => {
                self.check_expr(start);
                self.check_expr(end);
            }
            ExprKind::Unary { expr: inner, .. } => {
                self.check_expr(inner);
            }
            ExprKind::Binary { left, right, .. } => {
                self.check_expr(left);
                self.check_expr(right);
            }
            ExprKind::Ternary {
                cond,
                then_expr,
                else_expr,
            } => {
                self.check_expr(cond);
                self.check_expr(then_expr);
                self.check_expr(else_expr);
            }
            ExprKind::Assign { target, op, value } => {
                self.check_expr(value);
                match &target.kind {
                    ExprKind::Ident(name) => {
                        let found = self
                            .lookup_var(name)
                            .map(|info| (info.is_const, info.type_ann.clone()));
                        match found {
                            Some((is_const, type_ann)) => {
                                if *op != AssignOp::Set {
                                    if let Some(info) = self.lookup_var_mut(name) {
                                        info.used = true;
                                    }
                                }
                                if is_const {
                                    self.emit_error_hint(
                                        "E202",
                                        format!("cannot reassign deadass constant '{}'", name),
                                        target.span,
                                        "declare it with 'lowkey' instead of 'deadass' if it needs to change",
                                    );
                                } else if *op == AssignOp::Set {
                                    if let (Some(ann), Some(actual)) =
                                        (type_ann.as_deref(), self.infer_expr_type(value))
                                    {
                                        self.check_type_compat(
                                            ann,
                                            actual,
                                            value.span,
                                            &format!("assignment to '{}'", name),
                                        );
                                    }
                                }
                            }
                            None => {
                                self.emit_undefined_var(name, target.span);
                            }
                        }
                    }
                    ExprKind::Member { object, .. } => {
                        self.check_expr(object);
                    }
                    ExprKind::Index { object, index, .. } => {
                        self.check_expr(object);
                        self.check_expr(index);
                    }
                    _ => {
                        self.check_expr(target);
                    }
                }
            }
            ExprKind::Call { callee, args } => {
                self.check_expr(callee);
                for arg in args {
                    match arg {
                        ListItem::Expr(e) | ListItem::Spread(e) => self.check_expr(e),
                    }
                }
            }
            ExprKind::Member { object, .. } => {
                self.check_expr(object);
            }
            ExprKind::Index { object, index, .. } => {
                self.check_expr(object);
                self.check_expr(index);
            }
            ExprKind::Fn {
                params,
                return_type,
                is_async: _,
                body,
            } => {
                let inside_bp = self.inside_blueprint;
                self.check_fn_body(params, return_type, body, inside_bp);
            }
            ExprKind::Match { subject, arms } => {
                self.check_expr(subject);
                for arm in arms {
                    self.push_scope(false);
                    for pat in &arm.patterns {
                        match pat {
                            MatchPattern::Wildcard => {}
                            MatchPattern::Literal(e) => self.check_expr(e),
                            MatchPattern::Range { start, end, .. } => {
                                self.check_expr(start);
                                self.check_expr(end);
                            }
                            MatchPattern::Bind(name) => {
                                // Allow repeated names across OR patterns in the same arm.
                                if let Some(scope) = self.scopes.last_mut() {
                                    if !scope.contains(name) {
                                        scope.insert(VarInfo {
                                            name: name.clone(),
                                            is_const: false,
                                            type_ann: None,
                                            inferred_type: None,
                                            used: true,
                                            is_exported: false,
                                            span: arm.span,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    if let Some(guard) = &arm.guard {
                        self.check_expr(guard);
                    }
                    match &arm.body {
                        MatchBody::Expr(e) => self.check_expr(e),
                        MatchBody::Block(stmts) => self.check_scoped_block(stmts),
                    }
                    self.pop_scope();
                }
            }
        }
    }

    fn infer_expr_type(&self, expr: &Expr) -> Option<&'static str> {
        match &expr.kind {
            ExprKind::Int(_) => Some("int"),
            ExprKind::Float(_) => Some("float"),
            ExprKind::Bool(_) => Some("bool"),
            ExprKind::Ghost => Some("ghost"),
            ExprKind::Str(_) | ExprKind::InterpStr(_) => Some("str"),
            ExprKind::List(_) => Some("list"),
            ExprKind::Map(_) => Some("map"),
            ExprKind::Fn { .. } => Some("fn"),
            ExprKind::Unary { op, expr: inner } => match op {
                UnaryOp::Neg => match self.infer_expr_type(inner) {
                    Some("int") => Some("int"),
                    Some("float") => Some("float"),
                    _ => None,
                },
                UnaryOp::Not => Some("bool"),
                UnaryOp::Await => None,
            },
            ExprKind::Binary { op, left, right } => match op {
                BinaryOp::Eq
                | BinaryOp::Neq
                | BinaryOp::Lt
                | BinaryOp::Lte
                | BinaryOp::Gt
                | BinaryOp::Gte
                | BinaryOp::And
                | BinaryOp::Or
                | BinaryOp::In => Some("bool"),
                BinaryOp::Add => match (self.infer_expr_type(left), self.infer_expr_type(right)) {
                    (Some("int"), Some("int")) => Some("int"),
                    (Some("float"), Some("float"))
                    | (Some("int"), Some("float"))
                    | (Some("float"), Some("int")) => Some("float"),
                    (Some("str"), Some("str")) => Some("str"),
                    _ => None,
                },
                BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Mod => {
                    match (self.infer_expr_type(left), self.infer_expr_type(right)) {
                        (Some("int"), Some("int")) => Some("int"),
                        (Some("float"), Some("float"))
                        | (Some("int"), Some("float"))
                        | (Some("float"), Some("int")) => Some("float"),
                        _ => None,
                    }
                }
                BinaryOp::Div | BinaryOp::Nullish | BinaryOp::Pipe => None,
            },
            ExprKind::Ternary {
                then_expr,
                else_expr,
                ..
            } => {
                let t = self.infer_expr_type(then_expr)?;
                let e = self.infer_expr_type(else_expr)?;
                if t == e {
                    Some(t)
                } else {
                    None
                }
            }
            ExprKind::Ident(name) => {
                let info = self.lookup_var(name)?;
                if let Some(ref ann) = info.type_ann {
                    match ann.as_str() {
                        "int" => Some("int"),
                        "float" => Some("float"),
                        "str" => Some("str"),
                        "bool" => Some("bool"),
                        "list" => Some("list"),
                        "map" => Some("map"),
                        "ghost" => Some("ghost"),
                        "fn" => Some("fn"),
                        "num" => Some("num"),
                        _ => None,
                    }
                } else if info.is_const {
                    info.inferred_type
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

fn is_known_type(ty: &str) -> bool {
    matches!(
        ty,
        "int" | "float" | "str" | "bool" | "list" | "map" | "ghost" | "fn" | "any" | "num"
    )
}

fn types_compatible(expected: &str, actual: &str) -> bool {
    if expected == "any" || actual == "any" || expected == actual {
        return true;
    }
    match expected {
        "num" => matches!(actual, "int" | "float" | "num"),
        "float" => matches!(actual, "int" | "num"),
        _ => false,
    }
}

fn module_stem(source: &str) -> String {
    let last = source
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(source);
    let stem = last.strip_suffix(".cook").unwrap_or(last);
    stem.to_string()
}
