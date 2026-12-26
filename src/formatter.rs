use crate::ast::{
    AssignOp, BinaryOp, BindingPattern, ExportKind, Expr, ExprKind, ImportKind, InterpPart,
    ListItem, MapEntry, MatchArm, MatchBody, MatchPattern, MethodDef, Param, Program, Stmt,
    StmtKind, UnaryOp,
};
use crate::token::TokenKind;

const INDENT: &str = "    ";
const MAX_LINE_LEN: usize = 80;
const MAX_INLINE_ITEMS: usize = 4;

/// Format a parsed `cook` program into canonical, idempotent `.cook` source code.
pub fn format_program(program: &Program) -> String {
    if program.stmts.is_empty() {
        return String::new();
    }

    let formatter = Formatter;
    let mut out = String::new();

    for (i, stmt) in program.stmts.iter().enumerate() {
        if i > 0 {
            if needs_blank_line(&program.stmts[i - 1], stmt) {
                out.push('\n');
            }
            out.push('\n');
        }
        out.push_str(&formatter.format_stmt(stmt, 0));
    }

    out.push('\n');
    out
}

struct Formatter;

impl Formatter {
    fn format_stmt(&self, stmt: &Stmt, indent: usize) -> String {
        match &stmt.kind {
            StmtKind::VarDecl {
                pattern,
                is_const,
                type_ann,
                init,
            } => {
                let kw = if *is_const { "deadass" } else { "lowkey" };
                let pat = self.format_binding_pattern(pattern);
                let ty = type_ann
                    .as_deref()
                    .map(|t| format!(": {t}"))
                    .unwrap_or_default();
                let val = self.format_expr(init, indent);
                format!("{kw} {pat}{ty} = {val}")
            }
            StmtKind::FnDecl {
                name,
                params,
                return_type,
                is_async,
                body,
            } => {
                let prefix = if *is_async { "chill cook " } else { "cook " };
                let params_str = self.format_params(params, indent);
                let ret_str = return_type
                    .as_deref()
                    .map(|t| format!(" -> {t}"))
                    .unwrap_or_default();
                let body_str = self.format_block(body, indent);
                format!("{prefix}{name}({params_str}){ret_str} {body_str}")
            }
            StmtKind::BlueprintDecl {
                name,
                fields,
                parent,
                methods,
            } => {
                let mut header = format!("blueprint {name}");
                if !fields.is_empty() {
                    header.push('(');
                    header.push_str(&self.format_params(fields, indent));
                    header.push(')');
                }
                if let Some(p) = parent {
                    header.push_str(" : ");
                    header.push_str(p);
                }
                if methods.is_empty() {
                    format!("{header} {{}}")
                } else {
                    let inner_indent = indent_str(indent + 1);
                    let close_indent = indent_str(indent);
                    let mut out = format!("{header} {{\n");
                    for (i, method) in methods.iter().enumerate() {
                        if i > 0 {
                            out.push('\n');
                        }
                        out.push_str(&inner_indent);
                        out.push_str(&self.format_method(method, indent + 1));
                        out.push('\n');
                    }
                    out.push_str(&close_indent);
                    out.push('}');
                    out
                }
            }
            StmtKind::If {
                cond,
                then_body,
                else_ifs,
                else_body,
            } => {
                let mut out = format!(
                    "fr ({}) {}",
                    self.format_expr(cond, indent),
                    self.format_block(then_body, indent)
                );
                for (elif_cond, elif_body) in else_ifs {
                    out.push_str(&format!(
                        " nah fr ({}) {}",
                        self.format_expr(elif_cond, indent),
                        self.format_block(elif_body, indent)
                    ));
                }
                if let Some(eb) = else_body {
                    out.push_str(&format!(" nah {}", self.format_block(eb, indent)));
                }
                out
            }
            StmtKind::ForIn {
                index_var,
                item_var,
                iterable,
                body,
            } => {
                let vars = match index_var {
                    Some(idx) => format!("{idx}, {item_var}"),
                    None => item_var.clone(),
                };
                format!(
                    "spin {vars} in {} {}",
                    self.format_expr(iterable, indent),
                    self.format_block(body, indent)
                )
            }
            StmtKind::While { cond, body } => {
                format!(
                    "grind ({}) {}",
                    self.format_expr(cond, indent),
                    self.format_block(body, indent)
                )
            }
            StmtKind::Return(expr) => match expr {
                Some(e) => format!("yeet {}", self.format_expr(e, indent)),
                None => "yeet".to_string(),
            },
            StmtKind::Break => "dip".to_string(),
            StmtKind::Continue => "skip".to_string(),
            StmtKind::Throw(expr) => format!("crashout {}", self.format_expr(expr, indent)),
            StmtKind::TryCatch {
                try_body,
                catch_var,
                catch_body,
                finally_body,
            } => {
                let mut out = format!("risk {}", self.format_block(try_body, indent));
                if let Some(cb) = catch_body {
                    match catch_var {
                        Some(var) => {
                            out.push_str(&format!(
                                " flop ({var}) {}",
                                self.format_block(cb, indent)
                            ));
                        }
                        None => {
                            out.push_str(&format!(" flop {}", self.format_block(cb, indent)));
                        }
                    }
                }
                if let Some(fb) = finally_body {
                    out.push_str(&format!(" periodt {}", self.format_block(fb, indent)));
                }
                out
            }
            StmtKind::Import { source, kind } => self.format_import(source, kind),
            StmtKind::Export(kind) => self.format_export(kind, indent),
            StmtKind::Block(stmts) => self.format_block(stmts, indent),
            StmtKind::Expr(expr) => {
                let formatted = self.format_expr(expr, indent);
                match expr.kind {
                    // Wrap bare map literals so they aren't re-parsed as blocks.
                    ExprKind::Map(_) => format!("({formatted})"),
                    // Wrap anonymous `cook`/`chill cook` expressions at statement start
                    // so they aren't re-parsed as function declarations expecting a name.
                    ExprKind::Fn { .. }
                        if formatted.starts_with("cook") || formatted.starts_with("chill") =>
                    {
                        format!("({formatted})")
                    }
                    _ => formatted,
                }
            }
        }
    }

    fn format_block(&self, stmts: &[Stmt], indent: usize) -> String {
        if stmts.is_empty() {
            return "{}".to_string();
        }
        let inner_indent = indent_str(indent + 1);
        let close_indent = indent_str(indent);
        let mut out = String::from("{\n");
        for stmt in stmts {
            out.push_str(&inner_indent);
            out.push_str(&self.format_stmt(stmt, indent + 1));
            out.push('\n');
        }
        out.push_str(&close_indent);
        out.push('}');
        out
    }

    fn format_binding_pattern(&self, pattern: &BindingPattern) -> String {
        match pattern {
            BindingPattern::Ident(name) => name.clone(),
            BindingPattern::List(names) => format!("[{}]", names.join(", ")),
            BindingPattern::Map(entries) => {
                if entries.is_empty() {
                    return "{}".to_string();
                }
                let parts: Vec<String> = entries
                    .iter()
                    .map(|(key, local)| {
                        if key == local && is_bare_ident(key) {
                            key.clone()
                        } else if is_bare_ident(key) {
                            format!("{key}: {local}")
                        } else {
                            format!("\"{}\": {local}", escape_double_quoted(key))
                        }
                    })
                    .collect();
                format!("{{ {} }}", parts.join(", "))
            }
        }
    }

    fn format_params(&self, params: &[Param], indent: usize) -> String {
        params
            .iter()
            .map(|p| self.format_param(p, indent))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn format_param(&self, param: &Param, indent: usize) -> String {
        let mut out = String::new();
        if param.rest {
            out.push_str("...");
        }
        out.push_str(&param.name);
        if let Some(ty) = &param.type_ann {
            out.push_str(": ");
            out.push_str(ty);
        }
        if let Some(default) = &param.default {
            out.push_str(" = ");
            out.push_str(&self.format_expr(default, indent));
        }
        out
    }

    fn format_method(&self, method: &MethodDef, indent: usize) -> String {
        let mut prefix = String::new();
        if method.is_static {
            prefix.push_str("static ");
        }
        if method.is_async {
            prefix.push_str("chill ");
        }
        prefix.push_str("cook ");
        let params_str = self.format_params(&method.params, indent);
        let ret_str = method
            .return_type
            .as_deref()
            .map(|t| format!(" -> {t}"))
            .unwrap_or_default();
        let body_str = self.format_block(&method.body, indent);
        format!("{prefix}{}({params_str}){ret_str} {body_str}", method.name)
    }

    fn format_import(&self, source: &str, kind: &ImportKind) -> String {
        let src = escape_double_quoted(source);
        match kind {
            ImportKind::Default { alias: None } => format!("yoink \"{src}\""),
            ImportKind::Default { alias: Some(alias) } => format!("yoink \"{src}\" as {alias}"),
            ImportKind::Named { items } => {
                if items.is_empty() {
                    return format!("yoink {{}} from \"{src}\"");
                }
                let parts: Vec<String> = items
                    .iter()
                    .map(|(name, alias)| match alias {
                        Some(a) if a != name => format!("{name} as {a}"),
                        _ => name.clone(),
                    })
                    .collect();
                format!("yoink {{ {} }} from \"{src}\"", parts.join(", "))
            }
        }
    }

    fn format_export(&self, kind: &ExportKind, indent: usize) -> String {
        match kind {
            ExportKind::Stmt(stmt) => format!("drop {}", self.format_stmt(stmt, indent)),
            ExportKind::Names(names) => {
                if names.is_empty() {
                    "drop {}".to_string()
                } else {
                    format!("drop {{ {} }}", names.join(", "))
                }
            }
        }
    }

    fn format_expr(&self, expr: &Expr, indent: usize) -> String {
        match &expr.kind {
            ExprKind::Int(v) => v.to_string(),
            ExprKind::Float(v) => format_float(*v),
            ExprKind::Bool(true) => "nocap".to_string(),
            ExprKind::Bool(false) => "cap".to_string(),
            ExprKind::Ghost => "ghost".to_string(),
            ExprKind::Str(s) => format!("\"{}\"", escape_double_quoted(s)),
            ExprKind::InterpStr(parts) => self.format_interp_str(parts, indent),
            ExprKind::Ident(name) => name.clone(),
            ExprKind::Me => "me".to_string(),
            ExprKind::List(items) => self.format_list(items, indent),
            ExprKind::Map(entries) => self.format_map(entries, indent),
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => {
                let op = if *inclusive { "..=" } else { ".." };
                let left = self.format_expr_child(start, 9, true, indent);
                let right = self.format_expr_child(end, 9, true, indent);
                format!("{left}{op}{right}")
            }
            ExprKind::Unary { op, expr: inner } => {
                let needs_parens = expr_prec(inner) < 12
                    || (*op == UnaryOp::Neg
                        && (matches!(inner.kind, ExprKind::Unary { op: UnaryOp::Neg, .. })
                            || matches!(inner.kind, ExprKind::Int(n) if n < 0)
                            || matches!(inner.kind, ExprKind::Float(f) if f < 0.0)));
                let inner_str = self.format_expr(inner, indent);
                let operand = if needs_parens {
                    format!("({inner_str})")
                } else {
                    inner_str
                };
                match op {
                    UnaryOp::Neg => format!("-{operand}"),
                    UnaryOp::Not => format!("!{operand}"),
                    UnaryOp::Await => format!("holup {operand}"),
                }
            }
            ExprKind::Binary { op, left, right } => {
                let prec = binary_prec(*op);
                let left_str = self.format_expr_child(left, prec, false, indent);
                let right_str = self.format_expr_child(right, prec, true, indent);
                format!("{left_str} {} {right_str}", binary_op_str(*op))
            }
            ExprKind::Ternary {
                cond,
                then_expr,
                else_expr,
            } => {
                let cond_str = self.format_expr_child(cond, 3, true, indent);
                let then_str = self.format_expr_child(then_expr, 3, true, indent);
                let else_str = self.format_expr_child(else_expr, 3, false, indent);
                format!("{cond_str} ? {then_str} : {else_str}")
            }
            ExprKind::Assign { target, op, value } => {
                let target_str = self.format_expr(target, indent);
                let value_str = self.format_expr(value, indent);
                format!("{target_str} {} {value_str}", assign_op_str(*op))
            }
            ExprKind::Call { callee, args } => self.format_call(callee, args, indent),
            ExprKind::Member {
                object,
                name,
                optional,
            } => {
                let obj_str = self.format_postfix_base(object, indent);
                let op = if *optional { "?." } else { "." };
                format!("{obj_str}{op}{name}")
            }
            ExprKind::Index {
                object,
                index,
                optional,
            } => {
                let obj_str = self.format_postfix_base(object, indent);
                let idx_str = self.format_expr(index, indent);
                let op = if *optional { "?.[" } else { "[" };
                format!("{obj_str}{op}{idx_str}]")
            }
            ExprKind::Fn {
                params,
                return_type,
                is_async,
                body,
            } => self.format_fn_expr(params, return_type.as_deref(), *is_async, body, indent),
            ExprKind::Match { subject, arms } => self.format_match(subject, arms, indent),
        }
    }

    fn format_expr_child(
        &self,
        expr: &Expr,
        parent_prec: u8,
        wrap_equal: bool,
        indent: usize,
    ) -> String {
        let prec = expr_prec(expr);
        let inner = self.format_expr(expr, indent);
        let needs_parens = if wrap_equal {
            prec <= parent_prec
        } else {
            prec < parent_prec
        };
        if needs_parens {
            format!("({inner})")
        } else {
            inner
        }
    }

    fn format_postfix_base(&self, object: &Expr, indent: usize) -> String {
        let inner = self.format_expr(object, indent);
        if expr_prec(object) < 13
            || matches!(object.kind, ExprKind::Int(n) if n < 0)
            || matches!(object.kind, ExprKind::Float(f) if f < 0.0)
        {
            format!("({inner})")
        } else {
            inner
        }
    }

    fn format_interp_str(&self, parts: &[InterpPart], indent: usize) -> String {
        let mut out = String::from("\"");
        for part in parts {
            match part {
                InterpPart::Literal(s) => push_escaped_double_quoted(s, &mut out),
                InterpPart::Expr(expr) => {
                    out.push_str("${");
                    out.push_str(&self.format_expr(expr, indent));
                    out.push('}');
                }
            }
        }
        out.push('"');
        out
    }

    fn format_list_item(&self, item: &ListItem, indent: usize) -> String {
        match item {
            ListItem::Expr(expr) => self.format_expr(expr, indent),
            ListItem::Spread(expr) => format!("...{}", self.format_expr_child(expr, 12, false, indent)),
        }
    }

    fn format_list(&self, items: &[ListItem], indent: usize) -> String {
        if items.is_empty() {
            return "[]".to_string();
        }
        let inline_items: Vec<String> = items
            .iter()
            .map(|item| self.format_list_item(item, indent))
            .collect();
        let any_multiline = inline_items.iter().any(|s| s.contains('\n'));
        let single = format!("[{}]", inline_items.join(", "));
        if items.len() <= MAX_INLINE_ITEMS
            && !any_multiline
            && indent * INDENT.len() + single.len() <= MAX_LINE_LEN
        {
            return single;
        }
        let inner_indent = indent_str(indent + 1);
        let close_indent = indent_str(indent);
        let mut out = String::from("[\n");
        for (i, item) in items.iter().enumerate() {
            out.push_str(&inner_indent);
            out.push_str(&self.format_list_item(item, indent + 1));
            if i + 1 < items.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str(&close_indent);
        out.push(']');
        out
    }

    fn format_map_entry(&self, entry: &MapEntry, indent: usize) -> String {
        match entry {
            MapEntry::Pair { key, value } => {
                let k = if is_bare_ident(key) {
                    key.clone()
                } else {
                    format!("\"{}\"", escape_double_quoted(key))
                };
                format!("{k}: {}", self.format_expr(value, indent))
            }
            MapEntry::Spread(expr) => format!("...{}", self.format_expr_child(expr, 12, false, indent)),
        }
    }

    fn format_map(&self, entries: &[MapEntry], indent: usize) -> String {
        if entries.is_empty() {
            return "{}".to_string();
        }
        let inline_entries: Vec<String> = entries
            .iter()
            .map(|entry| self.format_map_entry(entry, indent))
            .collect();
        let any_multiline = inline_entries.iter().any(|s| s.contains('\n'));
        let single = format!("{{ {} }}", inline_entries.join(", "));
        if entries.len() <= MAX_INLINE_ITEMS
            && !any_multiline
            && indent * INDENT.len() + single.len() <= MAX_LINE_LEN
        {
            return single;
        }
        let inner_indent = indent_str(indent + 1);
        let close_indent = indent_str(indent);
        let mut out = String::from("{\n");
        for (i, entry) in entries.iter().enumerate() {
            out.push_str(&inner_indent);
            out.push_str(&self.format_map_entry(entry, indent + 1));
            if i + 1 < entries.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str(&close_indent);
        out.push('}');
        out
    }

    fn format_call(&self, callee: &Expr, args: &[ListItem], indent: usize) -> String {
        let callee_str = self.format_postfix_base(callee, indent);
        if args.is_empty() {
            return format!("{callee_str}()");
        }
        let inline_args: Vec<String> = args
            .iter()
            .map(|arg| self.format_list_item(arg, indent))
            .collect();
        let has_multiline = inline_args.iter().any(|s| s.contains('\n'));
        let single = format!("{callee_str}({})", inline_args.join(", "));
        let has_trailing_block = args.last().is_some_and(|item| match item {
            ListItem::Expr(e) => matches!(
                e.kind,
                ExprKind::Fn { .. } | ExprKind::Map(_) | ExprKind::List(_) | ExprKind::Match { .. }
            ),
            ListItem::Spread(_) => false,
        });
        if has_multiline && has_trailing_block {
            return single;
        }
        if !has_multiline && indent * INDENT.len() + single.len() <= MAX_LINE_LEN {
            return single;
        }
        if args.len() > 1 && (has_multiline || indent * INDENT.len() + single.len() > MAX_LINE_LEN) {
            let inner_indent = indent_str(indent + 1);
            let close_indent = indent_str(indent);
            let mut out = format!("{callee_str}(\n");
            for (i, arg) in args.iter().enumerate() {
                out.push_str(&inner_indent);
                out.push_str(&self.format_list_item(arg, indent + 1));
                if i + 1 < args.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&close_indent);
            out.push(')');
            return out;
        }
        single
    }

    fn format_fn_expr(
        &self,
        params: &[Param],
        return_type: Option<&str>,
        is_async: bool,
        body: &[Stmt],
        indent: usize,
    ) -> String {
        let params_str = self.format_params(params, indent);
        let simple_params = params
            .iter()
            .all(|p| !p.rest && p.type_ann.is_none() && p.default.is_none());

        if !is_async && return_type.is_none() && simple_params && body.len() == 1 {
            if let StmtKind::Expr(expr) = &body[0].kind {
                if !matches!(expr.kind, ExprKind::Match { .. }) {
                    let body_str = self.format_expr(expr, indent);
                    return match expr.kind {
                        // Wrap bare map literals so `{ ... }` is not parsed as an arrow block.
                        ExprKind::Map(_) => format!("({params_str}) => ({body_str})"),
                        _ => format!("({params_str}) => {body_str}"),
                    };
                }
            }
        }

        let prefix = if is_async { "chill cook" } else { "cook" };
        let ret_str = return_type
            .map(|t| format!(" -> {t}"))
            .unwrap_or_default();
        let body_str = self.format_block(body, indent);
        format!("{prefix}({params_str}){ret_str} {body_str}")
    }

    fn format_match(&self, subject: &Expr, arms: &[MatchArm], indent: usize) -> String {
        let subject_str = self.format_expr(subject, indent);
        if arms.is_empty() {
            return format!("clock {subject_str} {{}}");
        }
        let inner_indent = indent_str(indent + 1);
        let close_indent = indent_str(indent);
        let mut out = format!("clock {subject_str} {{\n");
        for (i, arm) in arms.iter().enumerate() {
            out.push_str(&inner_indent);
            out.push_str(&self.format_match_arm(arm, indent + 1));
            if i + 1 < arms.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str(&close_indent);
        out.push('}');
        out
    }

    fn format_match_arm(&self, arm: &MatchArm, indent: usize) -> String {
        let pattern_str = if arm.patterns.len() == 1
            && matches!(arm.patterns[0], MatchPattern::Wildcard)
        {
            "whatever".to_string()
        } else {
            let parts: Vec<String> = arm
                .patterns
                .iter()
                .map(|p| self.format_match_pattern(p, indent))
                .collect();
            format!("era {}", parts.join(" | "))
        };
        let guard_str = arm
            .guard
            .as_ref()
            .map(|g| format!(" fr {}", self.format_expr(g, indent)))
            .unwrap_or_default();
        let body_str = match &arm.body {
            MatchBody::Expr(expr) => {
                let formatted = self.format_expr(expr, indent);
                match expr.kind {
                    // Wrap bare map literals so `{ ... }` is not parsed as a match block.
                    ExprKind::Map(_) => format!("({formatted})"),
                    _ => formatted,
                }
            }
            MatchBody::Block(stmts) => self.format_block(stmts, indent),
        };
        format!("{pattern_str}{guard_str} => {body_str}")
    }

    fn format_match_pattern(&self, pattern: &MatchPattern, indent: usize) -> String {
        match pattern {
            MatchPattern::Wildcard => "whatever".to_string(),
            MatchPattern::Literal(expr) => self.format_expr(expr, indent),
            MatchPattern::Range {
                start,
                end,
                inclusive,
            } => {
                let op = if *inclusive { "..=" } else { ".." };
                let left = self.format_expr_child(start, 9, true, indent);
                let right = self.format_expr_child(end, 9, true, indent);
                format!("{left}{op}{right}")
            }
            MatchPattern::Bind(name) => name.clone(),
        }
    }
}

fn indent_str(level: usize) -> String {
    INDENT.repeat(level)
}

fn needs_blank_line(prev: &Stmt, curr: &Stmt) -> bool {
    let prev_import = matches!(prev.kind, StmtKind::Import { .. });
    let curr_import = matches!(curr.kind, StmtKind::Import { .. });
    if prev_import && curr_import {
        return false;
    }
    if prev_import || curr_import {
        return true;
    }
    is_major_decl(prev) || is_major_decl(curr)
}

fn is_major_decl(stmt: &Stmt) -> bool {
    match &stmt.kind {
        StmtKind::FnDecl { .. } | StmtKind::BlueprintDecl { .. } => true,
        StmtKind::Export(ExportKind::Stmt(inner)) => is_major_decl(inner),
        _ => false,
    }
}

fn is_bare_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    TokenKind::lookup_keyword(s).is_none()
}

fn escape_double_quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    push_escaped_double_quoted(s, &mut out);
    out
}

fn push_escaped_double_quoted(s: &str, out: &mut String) {
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '$' if chars.peek() == Some(&'{') => out.push_str("\\$"),
            _ => out.push(c),
        }
    }
}

fn format_float(v: f64) -> String {
    let s = v.to_string();
    if v.is_finite() && !s.contains('.') && !s.contains('e') && !s.contains('E') {
        format!("{s}.0")
    } else {
        s
    }
}

fn expr_prec(expr: &Expr) -> u8 {
    match &expr.kind {
        ExprKind::Fn { .. } => 0,
        ExprKind::Assign { .. } => 1,
        ExprKind::Ternary { .. } => 3,
        ExprKind::Binary { op, .. } => binary_prec(*op),
        ExprKind::Range { .. } => 9,
        ExprKind::Unary { .. } => 12,
        ExprKind::Call { .. } | ExprKind::Member { .. } | ExprKind::Index { .. } => 13,
        ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Bool(_)
        | ExprKind::Ghost
        | ExprKind::Str(_)
        | ExprKind::InterpStr(_)
        | ExprKind::Ident(_)
        | ExprKind::Me
        | ExprKind::List(_)
        | ExprKind::Map(_)
        | ExprKind::Match { .. } => 14,
    }
}

fn binary_prec(op: BinaryOp) -> u8 {
    match op {
        BinaryOp::Pipe => 2,
        BinaryOp::Nullish => 4,
        BinaryOp::Or => 5,
        BinaryOp::And => 6,
        BinaryOp::Eq | BinaryOp::Neq => 7,
        BinaryOp::Lt | BinaryOp::Lte | BinaryOp::Gt | BinaryOp::Gte | BinaryOp::In => 8,
        BinaryOp::Add | BinaryOp::Sub => 10,
        BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => 11,
    }
}

fn binary_op_str(op: BinaryOp) -> &'static str {
    match op {
        BinaryOp::Add => "+",
        BinaryOp::Sub => "-",
        BinaryOp::Mul => "*",
        BinaryOp::Div => "/",
        BinaryOp::Mod => "%",
        BinaryOp::Eq => "==",
        BinaryOp::Neq => "!=",
        BinaryOp::Lt => "<",
        BinaryOp::Lte => "<=",
        BinaryOp::Gt => ">",
        BinaryOp::Gte => ">=",
        BinaryOp::And => "&&",
        BinaryOp::Or => "||",
        BinaryOp::In => "in",
        BinaryOp::Nullish => "??",
        BinaryOp::Pipe => "|>",
    }
}

fn assign_op_str(op: AssignOp) -> &'static str {
    match op {
        AssignOp::Set => "=",
        AssignOp::AddSet => "+=",
        AssignOp::SubSet => "-=",
        AssignOp::MulSet => "*=",
        AssignOp::DivSet => "/=",
        AssignOp::ModSet => "%=",
    }
}
