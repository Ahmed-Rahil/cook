use crate::ast::{
    AssignOp, BinaryOp, BindingPattern, ExportKind, Expr, ExprKind, ImportKind, InterpPart,
    ListItem, MapEntry, MatchArm, MatchBody, MatchPattern, MethodDef, Param, Program, Stmt,
    StmtKind, UnaryOp,
};
use crate::span::{SourceFile, Span};
use crate::token::TokenKind;

const INDENT: &str = "    ";
const MAX_LINE_LEN: usize = 80;
const MAX_INLINE_ITEMS: usize = 4;

/// Format a parsed `cook` program into canonical, idempotent `.cook` source code.
///
/// Note: because the AST does not retain comments, use [`format_source`] when the
/// original [`SourceFile`] is available to preserve line and block comments.
pub fn format_program(program: &Program) -> String {
    let mut formatter = Formatter::without_comments();
    formatter.format_program_inner(program)
}

/// Format a parsed `cook` program while preserving comments from `source`.
pub fn format_source(source: &SourceFile, program: &Program) -> String {
    let mut formatter = Formatter::with_source(source);
    formatter.format_program_inner(program)
}

#[derive(Debug, Clone)]
struct Comment {
    text: String,
    start: usize,
    #[allow(dead_code)]
    end: usize,
    line: usize,
    end_line: usize,
    standalone: bool,
    blank_before: bool,
}

#[derive(Debug, Clone, Copy)]
struct BlockBounds {
    open_pos: usize,
    open_line: usize,
    close_pos: usize,
    close_line: usize,
}

struct Formatter<'a> {
    source: Option<&'a SourceFile>,
    comments: Vec<Comment>,
    next_comment: usize,
}

impl<'a> Formatter<'a> {
    fn without_comments() -> Self {
        Self {
            source: None,
            comments: Vec::new(),
            next_comment: 0,
        }
    }

    fn with_source(source: &'a SourceFile) -> Self {
        let comments = extract_comments(&source.src);
        Self {
            source: Some(source),
            comments,
            next_comment: 0,
        }
    }

    fn format_program_inner(&mut self, program: &Program) -> String {
        if program.stmts.is_empty() {
            if self.comments.is_empty() {
                return String::new();
            }
            let mut out = String::new();
            self.drain_all_remaining(0, &mut out);
            if !out.ends_with('\n') {
                out.push('\n');
            }
            return out;
        }

        let mut out = String::new();
        for (i, stmt) in program.stmts.iter().enumerate() {
            let drained_end_line = self.drain_comments_before(stmt.span.start, 0, &mut out);
            if i > 0 {
                if let Some(end_line) = drained_end_line {
                    if stmt.span.line > end_line + 1 {
                        ensure_blank_line(&mut out);
                    }
                } else if needs_blank_line(&program.stmts[i - 1], stmt) {
                    ensure_blank_line(&mut out);
                }
            } else if let Some(end_line) = drained_end_line {
                if stmt.span.line > end_line + 1 {
                    ensure_blank_line(&mut out);
                }
            }

            let stmt_str = self.format_stmt(stmt, 0);
            out.push_str(&stmt_str);
            if let Some(end_line) = self.stmt_end_line(stmt) {
                self.drain_inline_comments_on_line(end_line, &mut out);
            }
            out.push('\n');
        }

        self.drain_all_remaining(0, &mut out);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out
    }

    fn line_of(&self, offset: usize) -> Option<usize> {
        self.source.map(|sf| sf.line_of(offset))
    }

    fn stmt_end_line(&self, stmt: &Stmt) -> Option<usize> {
        self.line_of(stmt.span.end.saturating_sub(1))
    }

    fn has_comments_in_range(&self, start: usize, end: usize) -> bool {
        if self.next_comment >= self.comments.len() || start >= end {
            return false;
        }
        for c in &self.comments[self.next_comment..] {
            if c.start >= end {
                break;
            }
            if c.start >= start {
                return true;
            }
        }
        false
    }

    /// Drain all unconsumed comments starting strictly before `limit_pos`.
    /// Returns the `end_line` of the last drained comment, if any.
    fn drain_comments_before(
        &mut self,
        limit_pos: usize,
        indent: usize,
        out: &mut String,
    ) -> Option<usize> {
        let mut last_end_line = None;
        let ind = indent_str(indent);
        while let Some(c) = self.comments.get(self.next_comment) {
            if c.start >= limit_pos {
                break;
            }
            let blank_before = c.blank_before;
            let text = c.text.clone();
            let end_line = c.end_line;
            self.next_comment += 1;

            if !out.is_empty() && blank_before {
                ensure_blank_line(out);
            } else if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&ind);
            out.push_str(&text);
            out.push('\n');
            last_end_line = Some(end_line);
        }
        last_end_line
    }

    /// Append any inline (non-standalone) comments whose start line equals `line`.
    fn drain_inline_comments_on_line(&mut self, line: usize, out: &mut String) {
        while let Some(c) = self.comments.get(self.next_comment) {
            if c.standalone || c.line != line {
                break;
            }
            let text = c.text.clone();
            self.next_comment += 1;
            out.push(' ');
            out.push_str(&text);
        }
    }

    fn drain_all_remaining(&mut self, indent: usize, out: &mut String) {
        let ind = indent_str(indent);
        while let Some(c) = self.comments.get(self.next_comment) {
            let blank_before = c.blank_before;
            let text = c.text.clone();
            self.next_comment += 1;
            if !out.is_empty() && blank_before {
                ensure_blank_line(out);
            } else if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&ind);
            out.push_str(&text);
            out.push('\n');
        }
    }

    fn find_block_bounds(&self, search_from: usize) -> Option<BlockBounds> {
        self.find_delim_bounds(search_from, '{', '}')
    }

    fn find_delim_bounds(&self, search_from: usize, open: char, close: char) -> Option<BlockBounds> {
        let sf = self.source?;
        let (open_pos, close_pos) = find_matching_delims(&sf.src, search_from, open, close)?;
        Some(BlockBounds {
            open_pos,
            open_line: sf.line_of(open_pos),
            close_pos,
            close_line: sf.line_of(close_pos),
        })
    }

    /// Find the body `{ ... }` bounds of a `cook` / `chill cook` / `blueprint` header,
    /// skipping any parameter list `(...)` (which may contain default map literals `{}`).
    fn find_header_body_bounds(&self, start: usize, end_limit: usize) -> Option<BlockBounds> {
        let sf = self.source?;
        let src = &sf.src;
        let limit = end_limit.min(src.len());
        let mut cursor = start.min(limit);
        while cursor < limit {
            let next = next_code_byte(src, cursor, limit)?;
            let ch = src[next..].chars().next()?;
            match ch {
                '(' => {
                    let (_, rparen) = find_matching_delims(src, next, '(', ')')?;
                    cursor = rparen + 1;
                }
                '{' => {
                    return self.find_block_bounds(next);
                }
                '=' if src[next..].starts_with("=>") => {
                    let after_arrow = next_code_byte(src, next + 2, limit)?;
                    let after_ch = src[after_arrow..].chars().next()?;
                    if after_ch == '{' {
                        return self.find_block_bounds(after_arrow);
                    }
                    return None;
                }
                _ => {
                    cursor = next + ch.len_utf8();
                }
            }
        }
        None
    }

    fn format_stmt(&mut self, stmt: &Stmt, indent: usize) -> String {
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
                let bounds = self.find_header_body_bounds(stmt.span.start, stmt.span.end);
                let body_str = self.format_block(body, indent, bounds);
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
                let bounds = self.find_header_body_bounds(stmt.span.start, stmt.span.end);
                let has_body_comments = bounds
                    .is_some_and(|b| self.has_comments_in_range(b.open_pos + 1, b.close_pos));
                if methods.is_empty() && !has_body_comments {
                    format!("{header} {{}}")
                } else {
                    let inner_indent = indent_str(indent + 1);
                    let close_indent = indent_str(indent);
                    let mut out = format!("{header} {{");
                    if let Some(b) = bounds {
                        if b.open_line != b.close_line || has_body_comments {
                            self.drain_inline_comments_on_line(b.open_line, &mut out);
                        }
                    }
                    out.push('\n');
                    for (i, method) in methods.iter().enumerate() {
                        let drained_end =
                            self.drain_comments_before(method.span.start, indent + 1, &mut out);
                        if i > 0 {
                            if let Some(end_line) = drained_end {
                                if method.span.line > end_line + 1 {
                                    ensure_blank_line(&mut out);
                                }
                            } else {
                                ensure_blank_line(&mut out);
                            }
                        }
                        out.push_str(&inner_indent);
                        out.push_str(&self.format_method(method, indent + 1));
                        if let Some(end_line) = self.line_of(method.span.end.saturating_sub(1)) {
                            self.drain_inline_comments_on_line(end_line, &mut out);
                        }
                        out.push('\n');
                    }
                    if let Some(b) = bounds {
                        self.drain_comments_before(b.close_pos, indent + 1, &mut out);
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
                let cond_str = self.format_expr(cond, indent);
                let then_bounds = self.find_block_bounds(cond.span.end);
                let then_str = self.format_block(then_body, indent, then_bounds);
                let mut prev_close = then_bounds.map(|b| b.close_pos + 1);
                let mut out = format!("fr ({cond_str}) {then_str}");
                for (elif_cond, elif_body) in else_ifs {
                    let elif_cond_str = self.format_expr(elif_cond, indent);
                    let elif_bounds = self.find_block_bounds(elif_cond.span.end);
                    let elif_str = self.format_block(elif_body, indent, elif_bounds);
                    prev_close = elif_bounds.map(|b| b.close_pos + 1);
                    out.push_str(&format!(" nah fr ({elif_cond_str}) {elif_str}"));
                }
                if let Some(eb) = else_body {
                    let else_bounds = prev_close.and_then(|pos| self.find_block_bounds(pos));
                    let else_str = self.format_block(eb, indent, else_bounds);
                    out.push_str(&format!(" nah {else_str}"));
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
                let iter_str = self.format_expr(iterable, indent);
                let bounds = self.find_block_bounds(iterable.span.end);
                let body_str = self.format_block(body, indent, bounds);
                format!("spin {vars} in {iter_str} {body_str}")
            }
            StmtKind::While { cond, body } => {
                let cond_str = self.format_expr(cond, indent);
                let bounds = self.find_block_bounds(cond.span.end);
                let body_str = self.format_block(body, indent, bounds);
                format!("grind ({cond_str}) {body_str}")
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
                let try_bounds = self.find_block_bounds(stmt.span.start);
                let try_str = self.format_block(try_body, indent, try_bounds);
                let mut next_search = try_bounds.map(|b| b.close_pos + 1);
                let mut out = format!("risk {try_str}");
                if let Some(cb) = catch_body {
                    let catch_bounds = next_search.and_then(|pos| self.find_block_bounds(pos));
                    let catch_str = self.format_block(cb, indent, catch_bounds);
                    next_search = catch_bounds.map(|b| b.close_pos + 1);
                    match catch_var {
                        Some(var) => {
                            out.push_str(&format!(" flop ({var}) {catch_str}"));
                        }
                        None => {
                            out.push_str(&format!(" flop {catch_str}"));
                        }
                    }
                }
                if let Some(fb) = finally_body {
                    let finally_bounds = next_search.and_then(|pos| self.find_block_bounds(pos));
                    let finally_str = self.format_block(fb, indent, finally_bounds);
                    out.push_str(&format!(" periodt {finally_str}"));
                }
                out
            }
            StmtKind::Import { source, kind } => self.format_import(source, kind),
            StmtKind::Export(kind) => self.format_export(kind, indent),
            StmtKind::Block(stmts) => {
                let bounds = self.find_block_bounds(stmt.span.start);
                self.format_block(stmts, indent, bounds)
            }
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

    fn format_block(
        &mut self,
        stmts: &[Stmt],
        indent: usize,
        bounds: Option<BlockBounds>,
    ) -> String {
        let has_body_comments =
            bounds.is_some_and(|b| self.has_comments_in_range(b.open_pos + 1, b.close_pos));
        if stmts.is_empty() && !has_body_comments {
            return "{}".to_string();
        }
        let inner_indent = indent_str(indent + 1);
        let close_indent = indent_str(indent);
        let mut out = String::from("{");
        if let Some(b) = bounds {
            if b.open_line != b.close_line || has_body_comments {
                self.drain_inline_comments_on_line(b.open_line, &mut out);
            }
        }
        out.push('\n');
        for stmt in stmts {
            self.drain_comments_before(stmt.span.start, indent + 1, &mut out);
            out.push_str(&inner_indent);
            out.push_str(&self.format_stmt(stmt, indent + 1));
            if let Some(end_line) = self.stmt_end_line(stmt) {
                self.drain_inline_comments_on_line(end_line, &mut out);
            }
            out.push('\n');
        }
        if let Some(b) = bounds {
            self.drain_comments_before(b.close_pos, indent + 1, &mut out);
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

    fn format_params(&mut self, params: &[Param], indent: usize) -> String {
        params
            .iter()
            .map(|p| self.format_param(p, indent))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn format_param(&mut self, param: &Param, indent: usize) -> String {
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

    fn format_method(&mut self, method: &MethodDef, indent: usize) -> String {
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
        let bounds = self.find_header_body_bounds(method.span.start, method.span.end);
        let body_str = self.format_block(&method.body, indent, bounds);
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

    fn format_export(&mut self, kind: &ExportKind, indent: usize) -> String {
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

    fn format_expr(&mut self, expr: &Expr, indent: usize) -> String {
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
            ExprKind::List(items) => self.format_list(items, expr.span, indent),
            ExprKind::Map(entries) => self.format_map(entries, expr.span, indent),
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
            } => self.format_fn_expr(
                params,
                return_type.as_deref(),
                *is_async,
                body,
                expr.span,
                indent,
            ),
            ExprKind::Match { subject, arms } => self.format_match(subject, arms, indent),
        }
    }

    fn format_expr_child(
        &mut self,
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

    fn format_postfix_base(&mut self, object: &Expr, indent: usize) -> String {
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

    fn format_interp_str(&mut self, parts: &[InterpPart], indent: usize) -> String {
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

    fn format_list_item(&mut self, item: &ListItem, indent: usize) -> String {
        match item {
            ListItem::Expr(expr) => self.format_expr(expr, indent),
            ListItem::Spread(expr) => {
                format!("...{}", self.format_expr_child(expr, 12, false, indent))
            }
        }
    }

    fn format_list(&mut self, items: &[ListItem], span: Span, indent: usize) -> String {
        let bounds = self.find_delim_bounds(span.start, '[', ']');
        let has_comments =
            bounds.is_some_and(|b| self.has_comments_in_range(b.open_pos + 1, b.close_pos));
        if items.is_empty() && !has_comments {
            return "[]".to_string();
        }
        if !has_comments {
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
        }
        let inner_indent = indent_str(indent + 1);
        let close_indent = indent_str(indent);
        let mut out = String::from("[");
        if let Some(b) = bounds {
            if b.open_line != b.close_line || has_comments {
                self.drain_inline_comments_on_line(b.open_line, &mut out);
            }
        }
        out.push('\n');
        for (i, item) in items.iter().enumerate() {
            let item_span = list_item_span(item);
            self.drain_comments_before(item_span.start, indent + 1, &mut out);
            out.push_str(&inner_indent);
            out.push_str(&self.format_list_item(item, indent + 1));
            if i + 1 < items.len() {
                out.push(',');
            }
            if let Some(end_line) = self.line_of(item_span.end.saturating_sub(1)) {
                self.drain_inline_comments_on_line(end_line, &mut out);
            }
            out.push('\n');
        }
        if let Some(b) = bounds {
            self.drain_comments_before(b.close_pos, indent + 1, &mut out);
        }
        out.push_str(&close_indent);
        out.push(']');
        out
    }

    fn format_map_entry(&mut self, entry: &MapEntry, indent: usize) -> String {
        match entry {
            MapEntry::Pair { key, value } => {
                let k = if is_bare_ident(key) {
                    key.clone()
                } else {
                    format!("\"{}\"", escape_double_quoted(key))
                };
                format!("{k}: {}", self.format_expr(value, indent))
            }
            MapEntry::Spread(expr) => {
                format!("...{}", self.format_expr_child(expr, 12, false, indent))
            }
        }
    }

    fn format_map(&mut self, entries: &[MapEntry], span: Span, indent: usize) -> String {
        let bounds = self.find_delim_bounds(span.start, '{', '}');
        let has_comments =
            bounds.is_some_and(|b| self.has_comments_in_range(b.open_pos + 1, b.close_pos));
        if entries.is_empty() && !has_comments {
            return "{}".to_string();
        }
        if !has_comments {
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
        }
        let inner_indent = indent_str(indent + 1);
        let close_indent = indent_str(indent);
        let mut out = String::from("{");
        if let Some(b) = bounds {
            if b.open_line != b.close_line || has_comments {
                self.drain_inline_comments_on_line(b.open_line, &mut out);
            }
        }
        out.push('\n');
        for (i, entry) in entries.iter().enumerate() {
            let entry_span = map_entry_span(entry);
            self.drain_comments_before(entry_span.start, indent + 1, &mut out);
            out.push_str(&inner_indent);
            out.push_str(&self.format_map_entry(entry, indent + 1));
            if i + 1 < entries.len() {
                out.push(',');
            }
            if let Some(end_line) = self.line_of(entry_span.end.saturating_sub(1)) {
                self.drain_inline_comments_on_line(end_line, &mut out);
            }
            out.push('\n');
        }
        if let Some(b) = bounds {
            self.drain_comments_before(b.close_pos, indent + 1, &mut out);
        }
        out.push_str(&close_indent);
        out.push('}');
        out
    }

    fn format_call(&mut self, callee: &Expr, args: &[ListItem], indent: usize) -> String {
        let callee_str = self.format_postfix_base(callee, indent);
        let bounds = self.find_delim_bounds(callee.span.end, '(', ')');
        let has_comments =
            bounds.is_some_and(|b| self.has_comments_in_range(b.open_pos + 1, b.close_pos));
        if args.is_empty() && !has_comments {
            return format!("{callee_str}()");
        }
        if !has_comments {
            let inline_args: Vec<String> = args
                .iter()
                .map(|arg| self.format_list_item(arg, indent))
                .collect();
            let has_multiline = inline_args.iter().any(|s| s.contains('\n'));
            let single = format!("{callee_str}({})", inline_args.join(", "));
            let has_trailing_block = args.last().is_some_and(|item| match item {
                ListItem::Expr(e) => matches!(
                    e.kind,
                    ExprKind::Fn { .. }
                        | ExprKind::Map(_)
                        | ExprKind::List(_)
                        | ExprKind::Match { .. }
                ),
                ListItem::Spread(_) => false,
            });
            if has_multiline && has_trailing_block {
                return single;
            }
            if !has_multiline && indent * INDENT.len() + single.len() <= MAX_LINE_LEN {
                return single;
            }
            if args.len() > 1
                && (has_multiline || indent * INDENT.len() + single.len() > MAX_LINE_LEN)
            {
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
            return single;
        }

        // Comment-preserving multiline call arguments.
        let inner_indent = indent_str(indent + 1);
        let close_indent = indent_str(indent);
        let mut out = format!("{callee_str}(");
        if let Some(b) = bounds {
            if b.open_line != b.close_line || has_comments {
                self.drain_inline_comments_on_line(b.open_line, &mut out);
            }
        }
        out.push('\n');
        for (i, arg) in args.iter().enumerate() {
            let arg_span = list_item_span(arg);
            self.drain_comments_before(arg_span.start, indent + 1, &mut out);
            out.push_str(&inner_indent);
            out.push_str(&self.format_list_item(arg, indent + 1));
            if i + 1 < args.len() {
                out.push(',');
            }
            if let Some(end_line) = self.line_of(arg_span.end.saturating_sub(1)) {
                self.drain_inline_comments_on_line(end_line, &mut out);
            }
            out.push('\n');
        }
        if let Some(b) = bounds {
            self.drain_comments_before(b.close_pos, indent + 1, &mut out);
        }
        out.push_str(&close_indent);
        out.push(')');
        out
    }

    fn format_fn_expr(
        &mut self,
        params: &[Param],
        return_type: Option<&str>,
        is_async: bool,
        body: &[Stmt],
        span: Span,
        indent: usize,
    ) -> String {
        let params_str = self.format_params(params, indent);
        let simple_params = params
            .iter()
            .all(|p| !p.rest && p.type_ann.is_none() && p.default.is_none());
        let has_comments = self.has_comments_in_range(span.start, span.end);

        // Arrow functions `() => expr` parse as `[StmtKind::Return(Some(expr))]`.
        // Never collapse `[StmtKind::Expr(expr)]` into an arrow function, because that
        // silently adds an implicit return (mutating callback semantics and causing
        // `cook fmt` to rewrite `() => f()` into `cook() { yeet f() }` on the next pass).
        if !is_async
            && return_type.is_none()
            && simple_params
            && body.len() == 1
            && !has_comments
        {
            if let StmtKind::Return(Some(expr)) = &body[0].kind {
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
        let bounds = self.find_header_body_bounds(span.start, span.end);
        let body_str = self.format_block(body, indent, bounds);
        format!("{prefix}({params_str}){ret_str} {body_str}")
    }

    fn format_match(&mut self, subject: &Expr, arms: &[MatchArm], indent: usize) -> String {
        let subject_str = self.format_expr(subject, indent);
        let bounds = self.find_block_bounds(subject.span.end);
        let has_comments =
            bounds.is_some_and(|b| self.has_comments_in_range(b.open_pos + 1, b.close_pos));
        if arms.is_empty() && !has_comments {
            return format!("clock {subject_str} {{}}");
        }
        let inner_indent = indent_str(indent + 1);
        let close_indent = indent_str(indent);
        let mut out = format!("clock {subject_str} {{");
        if let Some(b) = bounds {
            if b.open_line != b.close_line || has_comments {
                self.drain_inline_comments_on_line(b.open_line, &mut out);
            }
        }
        out.push('\n');
        for (i, arm) in arms.iter().enumerate() {
            self.drain_comments_before(arm.span.start, indent + 1, &mut out);
            out.push_str(&inner_indent);
            out.push_str(&self.format_match_arm(arm, indent + 1));
            if i + 1 < arms.len() {
                out.push(',');
            }
            if let Some(end_line) = self.line_of(arm.span.end.saturating_sub(1)) {
                self.drain_inline_comments_on_line(end_line, &mut out);
            }
            out.push('\n');
        }
        if let Some(b) = bounds {
            self.drain_comments_before(b.close_pos, indent + 1, &mut out);
        }
        out.push_str(&close_indent);
        out.push('}');
        out
    }

    fn format_match_arm(&mut self, arm: &MatchArm, indent: usize) -> String {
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
            MatchBody::Block(stmts) => {
                let bounds = self.find_header_body_bounds(arm.span.start, arm.span.end);
                self.format_block(stmts, indent, bounds)
            }
        };
        format!("{pattern_str}{guard_str} => {body_str}")
    }

    fn format_match_pattern(&mut self, pattern: &MatchPattern, indent: usize) -> String {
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

fn ensure_blank_line(out: &mut String) {
    if out.is_empty() {
        return;
    }
    if out.ends_with("\n\n") {
        return;
    }
    if out.ends_with('\n') {
        out.push('\n');
    } else {
        out.push_str("\n\n");
    }
}

fn list_item_span(item: &ListItem) -> Span {
    match item {
        ListItem::Expr(e) | ListItem::Spread(e) => e.span,
    }
}

fn map_entry_span(entry: &MapEntry) -> Span {
    match entry {
        MapEntry::Pair { value, .. } => value.span,
        MapEntry::Spread(e) => e.span,
    }
}

/// Extract all line (`// ...`) and nested block (`/* ... */`) comments from `src`,
/// respecting single-quoted, double-quoted, triple-quoted, and interpolated strings.
fn extract_comments(src: &str) -> Vec<Comment> {
    let mut comments = Vec::new();
    let mut pos = 0usize;
    let mut line = 1usize;
    let mut only_ws_on_line = true;
    let mut prev_line_blank = false;
    let mut current_line_has_non_ws = false;
    let mut interp_stack: Vec<(bool /* triple */, usize /* brace_depth */)> = Vec::new();
    let mut in_string: Option<(char /* quote */, bool /* triple */)> = None;

    while pos < src.len() {
        let rest = &src[pos..];
        let Some(ch) = rest.chars().next() else {
            break;
        };

        if let Some((quote, triple)) = in_string {
            if ch == '\\' {
                pos += 1;
                if let Some(esc) = src[pos..].chars().next() {
                    if esc == '\n' {
                        line += 1;
                        prev_line_blank = !current_line_has_non_ws;
                        current_line_has_non_ws = false;
                        only_ws_on_line = true;
                    }
                    pos += esc.len_utf8();
                }
                continue;
            }
            if quote == '"' && rest.starts_with("${") {
                interp_stack.push((triple, 0));
                in_string = None;
                pos += 2;
                current_line_has_non_ws = true;
                only_ws_on_line = false;
                continue;
            }
            if quote == '\'' && ch == '\'' {
                in_string = None;
                pos += 1;
                continue;
            }
            if quote == '"' {
                if triple && rest.starts_with("\"\"\"") {
                    in_string = None;
                    pos += 3;
                    continue;
                } else if !triple && ch == '"' {
                    in_string = None;
                    pos += 1;
                    continue;
                }
            }
            if ch == '\n' {
                line += 1;
                prev_line_blank = false;
                current_line_has_non_ws = false;
                only_ws_on_line = true;
            }
            pos += ch.len_utf8();
            continue;
        }

        // Normal code mode
        if ch == '\n' {
            prev_line_blank = !current_line_has_non_ws;
            current_line_has_non_ws = false;
            only_ws_on_line = true;
            line += 1;
            pos += 1;
            continue;
        }
        if ch == ' ' || ch == '\t' || ch == '\r' {
            pos += 1;
            continue;
        }

        if rest.starts_with("//") {
            let start = pos;
            let start_line = line;
            let standalone = only_ws_on_line;
            let blank_before = standalone && prev_line_blank;
            while pos < src.len() && !src[pos..].starts_with('\n') {
                pos += src[pos..].chars().next().unwrap().len_utf8();
            }
            let text = src[start..pos].trim_end_matches('\r').to_string();
            comments.push(Comment {
                text,
                start,
                end: pos,
                line: start_line,
                end_line: start_line,
                standalone,
                blank_before,
            });
            current_line_has_non_ws = true;
            only_ws_on_line = false;
            continue;
        }

        if rest.starts_with("/*") {
            let start = pos;
            let start_line = line;
            let standalone = only_ws_on_line;
            let blank_before = standalone && prev_line_blank;
            pos += 2;
            let mut depth = 1usize;
            while pos < src.len() && depth > 0 {
                let r = &src[pos..];
                if r.starts_with("/*") {
                    depth += 1;
                    pos += 2;
                } else if r.starts_with("*/") {
                    depth -= 1;
                    pos += 2;
                } else {
                    let c = r.chars().next().unwrap();
                    if c == '\n' {
                        line += 1;
                    }
                    pos += c.len_utf8();
                }
            }
            let text = src[start..pos].to_string();
            comments.push(Comment {
                text,
                start,
                end: pos,
                line: start_line,
                end_line: line,
                standalone,
                blank_before,
            });
            current_line_has_non_ws = true;
            only_ws_on_line = false;
            continue;
        }

        current_line_has_non_ws = true;
        only_ws_on_line = false;

        if ch == '\'' {
            in_string = Some(('\'', false));
            pos += 1;
            continue;
        }
        if ch == '"' {
            let triple = rest.starts_with("\"\"\"");
            in_string = Some(('"', triple));
            pos += if triple { 3 } else { 1 };
            continue;
        }
        if ch == '{' {
            if let Some(state) = interp_stack.last_mut() {
                state.1 += 1;
            }
            pos += 1;
            continue;
        }
        if ch == '}' {
            if let Some(state) = interp_stack.last_mut() {
                if state.1 > 0 {
                    state.1 -= 1;
                } else {
                    let triple = state.0;
                    interp_stack.pop();
                    in_string = Some(('"', triple));
                }
            }
            pos += 1;
            continue;
        }
        pos += ch.len_utf8();
    }

    comments
}

/// Skip whitespace and comments starting at `pos` (up to `limit`) and return the next code byte.
fn next_code_byte(src: &str, mut pos: usize, limit: usize) -> Option<usize> {
    let limit = limit.min(src.len());
    while pos < limit {
        let rest = &src[pos..limit];
        if rest.starts_with("//") {
            while pos < limit && !src[pos..limit].starts_with('\n') {
                pos += src[pos..limit].chars().next()?.len_utf8();
            }
            continue;
        }
        if rest.starts_with("/*") {
            pos += 2;
            let mut depth = 1usize;
            while pos < limit && depth > 0 {
                let r = &src[pos..limit];
                if r.starts_with("/*") {
                    depth += 1;
                    pos += 2;
                } else if r.starts_with("*/") {
                    depth -= 1;
                    pos += 2;
                } else {
                    pos += r.chars().next()?.len_utf8();
                }
            }
            continue;
        }
        let ch = rest.chars().next()?;
        if ch.is_whitespace() {
            pos += ch.len_utf8();
            continue;
        }
        return Some(pos);
    }
    None
}

/// Find the byte offsets of the first `open` delimiter at or after `search_from`
/// and its matching `close` delimiter, respecting strings, interpolations, and comments.
fn find_matching_delims(
    src: &str,
    search_from: usize,
    open: char,
    close: char,
) -> Option<(usize, usize)> {
    let mut pos = search_from.min(src.len());
    let mut interp_stack: Vec<(bool /* triple */, usize /* brace_depth */)> = Vec::new();
    let mut in_string: Option<(char /* quote */, bool /* triple */)> = None;
    let mut open_pos: Option<usize> = None;
    let mut depth = 0usize;

    while pos < src.len() {
        let rest = &src[pos..];
        let ch = rest.chars().next()?;

        if let Some((quote, triple)) = in_string {
            if ch == '\\' {
                pos += 1;
                if let Some(esc) = src[pos..].chars().next() {
                    pos += esc.len_utf8();
                }
                continue;
            }
            if quote == '"' && rest.starts_with("${") {
                interp_stack.push((triple, 0));
                in_string = None;
                pos += 2;
                continue;
            }
            if quote == '\'' && ch == '\'' {
                in_string = None;
                pos += 1;
                continue;
            }
            if quote == '"' {
                if triple && rest.starts_with("\"\"\"") {
                    in_string = None;
                    pos += 3;
                    continue;
                } else if !triple && ch == '"' {
                    in_string = None;
                    pos += 1;
                    continue;
                }
            }
            pos += ch.len_utf8();
            continue;
        }

        if rest.starts_with("//") {
            while pos < src.len() && !src[pos..].starts_with('\n') {
                pos += src[pos..].chars().next()?.len_utf8();
            }
            continue;
        }
        if rest.starts_with("/*") {
            pos += 2;
            let mut cdepth = 1usize;
            while pos < src.len() && cdepth > 0 {
                let r = &src[pos..];
                if r.starts_with("/*") {
                    cdepth += 1;
                    pos += 2;
                } else if r.starts_with("*/") {
                    cdepth -= 1;
                    pos += 2;
                } else {
                    pos += r.chars().next()?.len_utf8();
                }
            }
            continue;
        }

        if ch == '\'' {
            in_string = Some(('\'', false));
            pos += 1;
            continue;
        }
        if ch == '"' {
            let triple = rest.starts_with("\"\"\"");
            in_string = Some(('"', triple));
            pos += if triple { 3 } else { 1 };
            continue;
        }

        if !interp_stack.is_empty() {
            if ch == '{' {
                if let Some(state) = interp_stack.last_mut() {
                    state.1 += 1;
                }
                pos += 1;
                continue;
            }
            if ch == '}' {
                if let Some(state) = interp_stack.last_mut() {
                    if state.1 > 0 {
                        state.1 -= 1;
                    } else {
                        let triple = state.0;
                        interp_stack.pop();
                        in_string = Some(('"', triple));
                    }
                }
                pos += 1;
                continue;
            }
        }

        if ch == open {
            if open_pos.is_none() {
                open_pos = Some(pos);
            }
            depth += 1;
        } else if ch == close && open_pos.is_some() {
            depth -= 1;
            if depth == 0 {
                return Some((open_pos?, pos));
            }
        }
        pos += ch.len_utf8();
    }
    None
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;
    use crate::parser::parse;

    fn fmt_src(src: &str) -> String {
        let sf = SourceFile::new("test.cook", src);
        let toks = tokenize(&sf).expect("lex failed");
        let prog = parse(&sf, toks).expect("parse failed");
        format_source(&sf, &prog)
    }

    fn fmt_prog(src: &str) -> String {
        let sf = SourceFile::new("test.cook", src);
        let toks = tokenize(&sf).expect("lex failed");
        let prog = parse(&sf, toks).expect("parse failed");
        format_program(&prog)
    }

    fn assert_idempotent_source(src: &str) -> String {
        let pass1 = fmt_src(src);
        let pass2 = fmt_src(&pass1);
        assert_eq!(
            pass1, pass2,
            "format_source is not idempotent!\n--- input ---\n{src}\n--- pass1 ---\n{pass1}\n--- pass2 ---\n{pass2}"
        );
        pass1
    }

    fn assert_idempotent_program(src: &str) -> String {
        let pass1 = fmt_prog(src);
        let pass2 = fmt_prog(&pass1);
        assert_eq!(
            pass1, pass2,
            "format_program is not idempotent!\n--- input ---\n{src}\n--- pass1 ---\n{pass1}\n--- pass2 ---\n{pass2}"
        );
        pass1
    }

    #[test]
    fn init_project_files_are_exact_and_idempotent() {
        let main_cook = "// my-app — cooked up with cook v1.0\n\ncook greet(who = \"chat\") {\n    yeet \"yo ${who}, let him cook\"\n}\n\nyap(greet())\nbet(2 + 2 == 4, \"math ain't mathing\")\n";
        assert_eq!(assert_idempotent_source(main_cook), main_cook);

        let test_cook = "yoink { describe, test, expect } from \"testing\"\n\ndescribe(\"my-app\", cook() {\n    test(\"basic vibe check\", cook() {\n        expect(2 + 2).to_be(4)\n        expect(\"cook\").to_contain(\"oo\")\n    })\n})\n";
        assert_eq!(assert_idempotent_source(test_cook), test_cook);
        assert_eq!(assert_idempotent_program(test_cook), test_cook);
    }

    #[test]
    fn arrow_and_block_callback_semantics_preserved() {
        // Block body without `yeet` must stay a block body (never gain implicit return).
        let block_cb = "describe(\"my-app\", cook() {\n    test(\"hi\", cook() {\n        expect(1).to_be(1)\n    })\n})\n";
        let out = assert_idempotent_program(block_cb);
        assert!(!out.contains("yeet"));
        assert!(!out.contains("=>"));

        // Arrow expression body stays an arrow expression body (never rewritten to `cook() { yeet ... }`).
        let arrow_cb = "describe(\"my-app\", () => test(\"hi\", cook() {\n    expect(1).to_be(1)\n}))\n";
        let out2 = assert_idempotent_source(arrow_cb);
        assert_eq!(out2, arrow_cb);
        assert_eq!(assert_idempotent_program(arrow_cb), arrow_cb);

        // Simple arrow functions remain arrows and are strictly idempotent.
        assert_eq!(assert_idempotent_program("lowkey inc = x => x + 1\n"), "lowkey inc = (x) => x + 1\n");
        assert_eq!(
            assert_idempotent_program("lowkey mk = () => ({ a: 1 })\n"),
            "lowkey mk = () => ({ a: 1 })\n"
        );
        // `cook() { yeet x }` has identical AST semantics to `() => x`.
        assert_eq!(
            assert_idempotent_program("lowkey f = cook() { yeet 42 }\n"),
            "lowkey f = () => 42\n"
        );
    }

    #[test]
    fn preserves_comments_everywhere_without_corrupting_strings() {
        let src = r#"// file header
// second header line

yoink { a } from "mod" // inline import

// top-level comment
cook example(x) { // open brace comment
    // inside comment
    lowkey url = "https://example.com /* not comment */" // inline url
    lowkey s = "hi ${"nested // not comment"}"
    /* outer /* nested */ block comment */
    lowkey items = [
        1, // first
        // before second
        2 // second
    ]
    // trailing in fn
} // after fn

cook empty() {
    // todo
}

// eof comment
"#;
        let out = assert_idempotent_source(src);
        assert!(out.contains("// file header"));
        assert!(out.contains("// second header line"));
        assert!(out.contains("// inline import"));
        assert!(out.contains("// top-level comment"));
        assert!(out.contains("// open brace comment"));
        assert!(out.contains("// inside comment"));
        assert!(out.contains("\"https://example.com /* not comment */\""));
        assert!(out.contains("\"hi ${\"nested // not comment\"}\""));
        assert!(out.contains("/* outer /* nested */ block comment */"));
        assert!(out.contains("// first"));
        assert!(out.contains("// before second"));
        assert!(out.contains("// second"));
        assert!(out.contains("// trailing in fn"));
        assert!(out.contains("// after fn"));
        assert!(out.contains("// todo"));
        assert!(out.contains("// eof comment"));
    }

    #[test]
    fn comment_only_file_preserved() {
        let src = "// line 1\n\n// line 3\n";
        assert_eq!(assert_idempotent_source(src), src);
    }

    #[test]
    fn i64_min_formats_and_roundtrips() {
        assert_eq!(
            assert_idempotent_source("lowkey x = -9223372036854775808\n"),
            "lowkey x = -9223372036854775808\n"
        );
        assert_eq!(
            assert_idempotent_source("lowkey x = -(-9223372036854775808)\n"),
            "lowkey x = -(-9223372036854775808)\n"
        );
        assert_eq!(
            assert_idempotent_source("lowkey x = (-9223372036854775808).abs()\n"),
            "lowkey x = (-9223372036854775808).abs()\n"
        );
    }

    #[test]
    fn comments_in_fn_expr_blueprints_and_match() {
        let src = r#"lowkey f = cook() {
    // keep block form because of comment
    yeet 42
}

blueprint Box(val) {
    // method doc
    cook get() {
        yeet me.val // return val
    }
}

lowkey res = clock x {
    // match arm comment
    era 1 => "one", // inline arm
    whatever => "other"
    // end match
}
"#;
        let out = assert_idempotent_source(src);
        assert!(out.contains("// keep block form because of comment"));
        assert!(out.contains("// method doc"));
        assert!(out.contains("// return val"));
        assert!(out.contains("// match arm comment"));
        assert!(out.contains("// inline arm"));
        assert!(out.contains("// end match"));
    }

    #[test]
    fn comments_in_maps_calls_and_if_branches() {
        let src = r#"lowkey cfg = {
    // host setting
    host: "localhost", // default host
    port: 8080
    // end cfg
}

fr (nocap) {
    lowkey a = 1
    // end then
} nah fr (cap) {
    lowkey b = 2
    // end elif
} nah {
    lowkey c = 3
    // end else
}

yap(
    "hello", // first arg
    "world" // second arg
)
"#;
        let out = assert_idempotent_source(src);
        for needle in [
            "// host setting",
            "// default host",
            "// end cfg",
            "// end then",
            "// end elif",
            "// end else",
            "// first arg",
            "// second arg",
        ] {
            assert!(out.contains(needle), "missing `{needle}` in:\n{out}");
        }
    }
}
