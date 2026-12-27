use crate::ast::{
    AssignOp, BinaryOp, BindingPattern, ExportKind, Expr, ExprKind, ImportKind, InterpPart,
    ListItem, MapEntry, MatchArm, MatchBody, MatchPattern, MethodDef, Param, Program, Stmt,
    StmtKind, UnaryOp,
};
use crate::diagnostic::Diagnostic;
use crate::span::{SourceFile, Span};
use crate::token::{Token, TokenKind};

/// Parse a token stream into a `Program` AST.
pub fn parse(source: &SourceFile, tokens: Vec<Token>) -> Result<Program, Diagnostic> {
    let mut parser = Parser::new(source, tokens);
    parser.parse_program()
}

const MAX_PARSE_DEPTH: usize = 128;

struct Parser<'a> {
    source: &'a SourceFile,
    tokens: Vec<Token>,
    pos: usize,
    eof: Token,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(source: &'a SourceFile, tokens: Vec<Token>) -> Self {
        let last_span = tokens.last().map(|t| t.span).unwrap_or_else(Span::dummy);
        Self {
            source,
            tokens,
            pos: 0,
            eof: Token::new(TokenKind::Eof, last_span),
            depth: 0,
        }
    }

    #[inline(always)]
    fn with_depth<T>(
        &mut self,
        what: &str,
        f: impl FnOnce(&mut Self) -> Result<T, Diagnostic>,
    ) -> Result<T, Diagnostic> {
        if self.depth >= MAX_PARSE_DEPTH {
            return Err(self
                .err_here(
                    "E128",
                    format!("{what} nesting too deep (max {MAX_PARSE_DEPTH} levels)"),
                )
                .with_hint("simplify deeply nested expressions or blocks"));
        }
        self.depth += 1;
        let res = f(self);
        self.depth -= 1;
        res
    }

    // ------------------------------------------------------------------
    // Cursor & utility helpers
    // ------------------------------------------------------------------

    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or(&self.eof)
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    fn peek_at(&self, offset: usize) -> &Token {
        self.tokens.get(self.pos + offset).unwrap_or(&self.eof)
    }

    fn peek_non_nl(&self) -> &Token {
        let mut idx = self.pos;
        while let Some(tok) = self.tokens.get(idx) {
            if tok.kind == TokenKind::Newline {
                idx += 1;
            } else {
                return tok;
            }
        }
        &self.eof
    }

    fn prev_span(&self) -> Span {
        if self.pos > 0 {
            self.tokens
                .get(self.pos - 1)
                .map(|t| t.span)
                .unwrap_or(self.eof.span)
        } else {
            self.peek().span
        }
    }

    fn prev_was_rbrace(&self) -> bool {
        self.pos > 0
            && self
                .tokens
                .get(self.pos - 1)
                .map_or(false, |t| t.kind == TokenKind::RBrace)
    }

    fn advance(&mut self) -> Token {
        if self.pos < self.tokens.len() {
            let tok = self.tokens[self.pos].clone();
            self.pos += 1;
            tok
        } else {
            self.eof.clone()
        }
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        if self.peek_kind() == kind {
            self.advance();
            true
        } else {
            false
        }
    }

    fn skip_newlines(&mut self) {
        while self.peek_kind() == &TokenKind::Newline {
            self.advance();
        }
    }

    fn skip_separators(&mut self) {
        while matches!(self.peek_kind(), TokenKind::Newline | TokenKind::Semicolon) {
            self.advance();
        }
    }

    fn is_stmt_end(&self) -> bool {
        matches!(
            self.peek_kind(),
            TokenKind::Newline | TokenKind::Semicolon | TokenKind::RBrace | TokenKind::Eof
        )
    }

    fn is_at_end(&self) -> bool {
        self.peek_kind() == &TokenKind::Eof
    }

    fn err(&self, code: &'static str, msg: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic::error(code, msg, span, &self.source.name)
    }

    fn err_here(&self, code: &'static str, msg: impl Into<String>) -> Diagnostic {
        self.err(code, msg, self.peek().span)
    }

    fn expect(
        &mut self,
        kind: &TokenKind,
        code: &'static str,
        hint: Option<&str>,
    ) -> Result<Token, Diagnostic> {
        if self.peek_kind() == kind {
            Ok(self.advance())
        } else {
            let mut diag = self.err_here(
                code,
                format!(
                    "expected {}, got {}",
                    kind.human_name(),
                    self.peek_kind().human_name()
                ),
            );
            if let Some(h) = hint {
                diag = diag.with_hint(h);
            }
            Err(diag)
        }
    }

    fn expect_ident(
        &mut self,
        code: &'static str,
        ctx: &str,
    ) -> Result<(String, Span), Diagnostic> {
        match self.peek_kind().clone() {
            TokenKind::Ident(name) => {
                let tok = self.advance();
                Ok((name, tok.span))
            }
            other => Err(self.err_here(
                code,
                format!("expected identifier for {ctx}, got {}", other.human_name()),
            )),
        }
    }

    fn expect_stmt_terminator(&mut self) -> Result<(), Diagnostic> {
        if self.is_stmt_end() || self.prev_was_rbrace() {
            self.skip_separators();
            Ok(())
        } else {
            Err(self
                .err_here(
                    "E102",
                    format!(
                        "unexpected {} after statement",
                        self.peek_kind().human_name()
                    ),
                )
                .with_hint("put a newline or `;` between statements"))
        }
    }

    fn keyword_str(kind: &TokenKind) -> Option<&'static str> {
        match kind {
            TokenKind::Lowkey => Some("lowkey"),
            TokenKind::Deadass => Some("deadass"),
            TokenKind::Nocap => Some("nocap"),
            TokenKind::Cap => Some("cap"),
            TokenKind::Ghost => Some("ghost"),
            TokenKind::Cook => Some("cook"),
            TokenKind::Yeet => Some("yeet"),
            TokenKind::Fr => Some("fr"),
            TokenKind::Nah => Some("nah"),
            TokenKind::Clock => Some("clock"),
            TokenKind::Era => Some("era"),
            TokenKind::Whatever => Some("whatever"),
            TokenKind::Spin => Some("spin"),
            TokenKind::In => Some("in"),
            TokenKind::Grind => Some("grind"),
            TokenKind::Dip => Some("dip"),
            TokenKind::Skip => Some("skip"),
            TokenKind::Risk => Some("risk"),
            TokenKind::Flop => Some("flop"),
            TokenKind::Periodt => Some("periodt"),
            TokenKind::Crashout => Some("crashout"),
            TokenKind::Blueprint => Some("blueprint"),
            TokenKind::Me => Some("me"),
            TokenKind::Yoink => Some("yoink"),
            TokenKind::From => Some("from"),
            TokenKind::As => Some("as"),
            TokenKind::Drop => Some("drop"),
            TokenKind::Chill => Some("chill"),
            TokenKind::Holup => Some("holup"),
            TokenKind::Aint => Some("aint"),
            TokenKind::And => Some("and"),
            TokenKind::Or => Some("or"),
            TokenKind::Is => Some("is"),
            TokenKind::Isnt => Some("isnt"),
            _ => None,
        }
    }

    fn parse_member_name(&mut self, ctx: &str) -> Result<(String, Span), Diagnostic> {
        let kind = self.peek_kind().clone();
        if let TokenKind::Ident(name) = kind {
            let tok = self.advance();
            Ok((name, tok.span))
        } else if let Some(kw) = Self::keyword_str(&kind) {
            let tok = self.advance();
            Ok((kw.to_string(), tok.span))
        } else {
            Err(self
                .err_here(
                    "E122",
                    format!("expected {ctx}, got {}", kind.human_name()),
                )
                .with_hint("use a valid identifier name after `.`"))
        }
    }

    // ------------------------------------------------------------------
    // Program & statements
    // ------------------------------------------------------------------

    fn parse_program(&mut self) -> Result<Program, Diagnostic> {
        let mut stmts = Vec::new();
        self.skip_separators();
        while !self.is_at_end() {
            let stmt = self.parse_stmt()?;
            stmts.push(stmt);
            self.expect_stmt_terminator()?;
        }
        Ok(Program { stmts })
    }

    fn parse_block(&mut self, ctx: &str) -> Result<Vec<Stmt>, Diagnostic> {
        self.with_depth("block", |p| {
            p.skip_newlines();
            p.expect(
                &TokenKind::LBrace,
                "E104",
                Some(&format!("wrap the {ctx} body in `{{ ... }}` — cook ain't Python fr")),
            )?;
            p.skip_separators();
            let mut stmts = Vec::new();
            while !matches!(p.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
                let stmt = p.parse_stmt()?;
                stmts.push(stmt);
                p.expect_stmt_terminator()?;
            }
            p.expect(
                &TokenKind::RBrace,
                "E103",
                Some(&format!("missing closing `}}` for {ctx} block")),
            )?;
            Ok(stmts)
        })
    }

    fn parse_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        match self.peek_kind() {
            TokenKind::Lowkey => self.parse_var_decl(false),
            TokenKind::Deadass => self.parse_var_decl(true),
            TokenKind::Cook => {
                if self.peek_at(1).kind == TokenKind::LParen {
                    let expr = self.parse_expr()?;
                    let span = expr.span;
                    Ok(Stmt::new(StmtKind::Expr(expr), span))
                } else {
                    self.parse_fn_decl(false)
                }
            }
            TokenKind::Chill => {
                if self.peek_at(1).kind == TokenKind::Cook
                    && self.peek_at(2).kind == TokenKind::LParen
                {
                    let expr = self.parse_expr()?;
                    let span = expr.span;
                    Ok(Stmt::new(StmtKind::Expr(expr), span))
                } else {
                    self.parse_fn_decl(true)
                }
            }
            TokenKind::Blueprint => self.parse_blueprint_decl(),
            TokenKind::Fr => self.parse_if_stmt(),
            TokenKind::Spin => self.parse_for_in_stmt(),
            TokenKind::Grind => self.parse_while_stmt(),
            TokenKind::Yeet => self.parse_return_stmt(),
            TokenKind::Dip => {
                let tok = self.advance();
                Ok(Stmt::new(StmtKind::Break, tok.span))
            }
            TokenKind::Skip => {
                let tok = self.advance();
                Ok(Stmt::new(StmtKind::Continue, tok.span))
            }
            TokenKind::Crashout => self.parse_throw_stmt(),
            TokenKind::Risk => self.parse_try_catch_stmt(),
            TokenKind::Yoink => self.parse_import_stmt(),
            TokenKind::Drop => self.parse_export_stmt(),
            TokenKind::LBrace => {
                if self.looks_like_map_literal() {
                    let expr = self.parse_expr()?;
                    let span = expr.span;
                    Ok(Stmt::new(StmtKind::Expr(expr), span))
                } else {
                    let start = self.peek().span;
                    let body = self.parse_block("block")?;
                    let span = start.merge(self.prev_span());
                    Ok(Stmt::new(StmtKind::Block(body), span))
                }
            }
            _ => {
                let expr = self.parse_expr()?;
                let span = expr.span;
                Ok(Stmt::new(StmtKind::Expr(expr), span))
            }
        }
    }

    fn looks_like_map_literal(&self) -> bool {
        let mut idx = self.pos + 1; // skip '{'
        while matches!(self.tokens.get(idx).map(|t| &t.kind), Some(TokenKind::Newline)) {
            idx += 1;
        }
        let first = match self.tokens.get(idx) {
            Some(t) => &t.kind,
            None => return false,
        };
        match first {
            TokenKind::DotDotDot => true,
            TokenKind::Str(_) | TokenKind::Ident(_) => {
                idx += 1;
                while matches!(self.tokens.get(idx).map(|t| &t.kind), Some(TokenKind::Newline)) {
                    idx += 1;
                }
                matches!(self.tokens.get(idx).map(|t| &t.kind), Some(TokenKind::Colon))
            }
            k if Self::keyword_str(k).is_some() => {
                idx += 1;
                while matches!(self.tokens.get(idx).map(|t| &t.kind), Some(TokenKind::Newline)) {
                    idx += 1;
                }
                matches!(self.tokens.get(idx).map(|t| &t.kind), Some(TokenKind::Colon))
            }
            _ => false,
        }
    }

    fn parse_var_decl(&mut self, is_const: bool) -> Result<Stmt, Diagnostic> {
        let start = self.advance().span; // consume `lowkey` or `deadass`
        let pattern = match self.peek_kind() {
            TokenKind::LBracket => self.parse_list_pattern()?,
            TokenKind::LBrace => self.parse_map_pattern()?,
            _ => {
                let (name, _) = self.expect_ident("E105", "variable name")?;
                BindingPattern::Ident(name)
            }
        };

        let type_ann = if self.eat(&TokenKind::Colon) {
            self.skip_newlines();
            Some(self.parse_type_ann()?)
        } else {
            None
        };

        let init = if self.eat(&TokenKind::Eq) {
            self.skip_newlines();
            self.parse_expr()?
        } else if is_const {
            return Err(self
                .err_here(
                    "E105",
                    "`deadass` constants must be initialized with `= value`",
                )
                .with_hint("give it a value right away, or use `lowkey` to start as `ghost`"));
        } else {
            Expr::new(ExprKind::Ghost, start)
        };

        let span = start.merge(self.prev_span());
        Ok(Stmt::new(
            StmtKind::VarDecl {
                pattern,
                is_const,
                type_ann,
                init,
            },
            span,
        ))
    }

    fn parse_list_pattern(&mut self) -> Result<BindingPattern, Diagnostic> {
        self.expect(&TokenKind::LBracket, "E105", None)?;
        self.skip_newlines();
        let mut names = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
            let (name, _) = self.expect_ident("E105", "list destructuring binding")?;
            names.push(name);
            self.skip_newlines();
            if self.eat(&TokenKind::Comma) {
                self.skip_newlines();
            } else {
                break;
            }
        }
        self.expect(
            &TokenKind::RBracket,
            "E103",
            Some("close the list destructuring pattern with `]`"),
        )?;
        Ok(BindingPattern::List(names))
    }

    fn parse_map_pattern(&mut self) -> Result<BindingPattern, Diagnostic> {
        self.expect(&TokenKind::LBrace, "E105", None)?;
        self.skip_newlines();
        let mut entries = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            let (key, is_str_key) = match self.peek_kind().clone() {
                TokenKind::Str(s) => {
                    self.advance();
                    (s, true)
                }
                _ => {
                    let (name, _) = self.parse_member_name("map destructuring key")?;
                    (name, false)
                }
            };
            self.skip_newlines();
            let local = if self.eat(&TokenKind::Colon) {
                self.skip_newlines();
                let (binding, _) = self.expect_ident("E105", "map destructuring binding")?;
                binding
            } else if is_str_key {
                return Err(self
                    .err_here(
                        "E105",
                        format!("string key `\"{key}\"` in destructuring needs `: local_name`"),
                    )
                    .with_hint("example: `lowkey { \"content-type\": ct } = headers`"));
            } else {
                key.clone()
            };
            entries.push((key, local));
            self.skip_newlines();
            if self.eat(&TokenKind::Comma) {
                self.skip_newlines();
            } else {
                break;
            }
        }
        self.expect(
            &TokenKind::RBrace,
            "E103",
            Some("close the map destructuring pattern with `}`"),
        )?;
        Ok(BindingPattern::Map(entries))
    }

    fn parse_type_ann(&mut self) -> Result<String, Diagnostic> {
        let mut ty = self.parse_single_type_ann()?;
        while self.eat(&TokenKind::Pipe) {
            self.skip_newlines();
            let next = self.parse_single_type_ann()?;
            ty.push_str(" | ");
            ty.push_str(&next);
        }
        Ok(ty)
    }

    fn parse_single_type_ann(&mut self) -> Result<String, Diagnostic> {
        let base = match self.peek_kind().clone() {
            TokenKind::Ident(name) => {
                self.advance();
                name
            }
            TokenKind::Ghost => {
                self.advance();
                "ghost".to_string()
            }
            other => {
                return Err(self
                    .err_here(
                        "E106",
                        format!("expected type name, got {}", other.human_name()),
                    )
                    .with_hint("example types: `Int`, `Float`, `Str`, `Bool`, `List`, `Map`, `ghost`"));
            }
        };

        let mut out = base;
        if self.eat(&TokenKind::Lt) {
            self.skip_newlines();
            out.push('<');
            let mut first = true;
            while !matches!(self.peek_kind(), TokenKind::Gt | TokenKind::Eof) {
                if !first {
                    self.expect(&TokenKind::Comma, "E106", None)?;
                    self.skip_newlines();
                    out.push_str(", ");
                }
                first = false;
                let inner = self.with_depth("type annotation", |p| p.parse_type_ann())?;
                out.push_str(&inner);
                self.skip_newlines();
            }
            self.expect(&TokenKind::Gt, "E106", Some("close generic type with `>`"))?;
            out.push('>');
        }

        if self.eat(&TokenKind::Question) {
            out.push('?');
        }
        Ok(out)
    }

    fn parse_params(&mut self) -> Result<Vec<Param>, Diagnostic> {
        self.expect(
            &TokenKind::LParen,
            "E107",
            Some("parameters must be wrapped in `(...)`"),
        )?;
        self.skip_newlines();
        let mut params = Vec::new();
        let mut seen_rest = false;

        while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
            let p_start = self.peek().span;
            if seen_rest {
                return Err(self
                    .err_here("E107", "rest parameter `...name` must be the last parameter")
                    .with_hint("move the rest parameter to the end of the parameter list"));
            }

            let rest = self.eat(&TokenKind::DotDotDot);
            if rest {
                seen_rest = true;
                self.skip_newlines();
            }
            let (name, _) = self.expect_ident("E107", "parameter name")?;
            let type_ann = if self.eat(&TokenKind::Colon) {
                self.skip_newlines();
                Some(self.parse_type_ann()?)
            } else {
                None
            };
            let default = if self.eat(&TokenKind::Eq) {
                if rest {
                    return Err(self.err_here(
                        "E107",
                        "rest parameter cannot have a default value",
                    ));
                }
                self.skip_newlines();
                Some(self.parse_expr()?)
            } else {
                None
            };
            let p_span = p_start.merge(self.prev_span());
            params.push(Param {
                name,
                type_ann,
                default,
                rest,
                span: p_span,
            });
            self.skip_newlines();
            if self.eat(&TokenKind::Comma) {
                self.skip_newlines();
            } else {
                break;
            }
        }

        self.expect(
            &TokenKind::RParen,
            "E107",
            Some("missing closing `)` for parameter list"),
        )?;
        Ok(params)
    }

    fn parse_return_type(&mut self) -> Result<Option<String>, Diagnostic> {
        if self.eat(&TokenKind::ThinArrow) {
            self.skip_newlines();
            Ok(Some(self.parse_type_ann()?))
        } else {
            Ok(None)
        }
    }

    fn parse_fn_decl(&mut self, is_async: bool) -> Result<Stmt, Diagnostic> {
        let start = self.advance().span; // `chill` or `cook`
        if is_async {
            self.skip_newlines();
            self.expect(
                &TokenKind::Cook,
                "E106",
                Some("write `chill cook name(...) { ... }` for async functions"),
            )?;
        }
        let (name, _) = self.expect_ident("E106", "function name")?;
        let params = self.parse_params()?;
        let return_type = self.parse_return_type()?;
        let body = self.parse_block("function")?;
        let span = start.merge(self.prev_span());
        Ok(Stmt::new(
            StmtKind::FnDecl {
                name,
                params,
                return_type,
                is_async,
                body,
            },
            span,
        ))
    }

    fn parse_blueprint_decl(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.advance().span; // `blueprint`
        let (name, _) = self.expect_ident("E113", "blueprint name")?;
        let fields = if self.peek_kind() == &TokenKind::LParen {
            self.parse_params()?
        } else {
            Vec::new()
        };
        let parent = if self.eat(&TokenKind::Colon) {
            self.skip_newlines();
            let (parent_name, _) = self.expect_ident("E113", "parent blueprint name")?;
            Some(parent_name)
        } else {
            None
        };

        self.skip_newlines();
        self.expect(
            &TokenKind::LBrace,
            "E104",
            Some("open the blueprint body with `{`"),
        )?;
        self.skip_separators();

        let mut methods = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            let m_start = self.peek().span;
            let mut is_static = false;
            if let TokenKind::Ident(ref s) = self.peek_kind() {
                if s == "static" {
                    let next_non_nl = {
                        let mut idx = self.pos + 1;
                        while matches!(
                            self.tokens.get(idx).map(|t| &t.kind),
                            Some(TokenKind::Newline)
                        ) {
                            idx += 1;
                        }
                        self.tokens.get(idx).map(|t| &t.kind)
                    };
                    if matches!(next_non_nl, Some(TokenKind::Cook | TokenKind::Chill)) {
                        self.advance();
                        self.skip_newlines();
                        is_static = true;
                    }
                }
            }
            let is_async = self.eat(&TokenKind::Chill);
            if is_async {
                self.skip_newlines();
            }
            self.expect(
                &TokenKind::Cook,
                "E113",
                Some("blueprint methods must start with `cook` (or `chill cook` / `static cook`)"),
            )?;
            let (method_name, _) = self.parse_member_name("method name")?;
            let params = self.parse_params()?;
            let return_type = self.parse_return_type()?;
            let body = self.parse_block("method")?;
            let m_span = m_start.merge(self.prev_span());
            methods.push(MethodDef {
                name: method_name,
                params,
                return_type,
                is_async,
                is_static,
                body,
                span: m_span,
            });
            self.skip_separators();
        }

        self.expect(
            &TokenKind::RBrace,
            "E103",
            Some("missing closing `}` for blueprint body"),
        )?;
        let span = start.merge(self.prev_span());
        Ok(Stmt::new(
            StmtKind::BlueprintDecl {
                name,
                fields,
                parent,
                methods,
            },
            span,
        ))
    }

    fn parse_if_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.advance().span; // `fr`
        let cond = self.parse_expr()?;
        let then_body = self.parse_block("`fr`")?;

        let mut else_ifs = Vec::new();
        let mut else_body = None;

        while self.peek_non_nl().kind == TokenKind::Nah {
            self.skip_newlines();
            self.advance(); // consume `nah`
            self.skip_newlines();
            if self.eat(&TokenKind::Fr) {
                let ei_cond = self.parse_expr()?;
                let ei_body = self.parse_block("`nah fr`")?;
                else_ifs.push((ei_cond, ei_body));
            } else {
                else_body = Some(self.parse_block("`nah`")?);
                break;
            }
        }

        let span = start.merge(self.prev_span());
        Ok(Stmt::new(
            StmtKind::If {
                cond,
                then_body,
                else_ifs,
                else_body,
            },
            span,
        ))
    }

    fn parse_for_in_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.advance().span; // `spin`
        let has_paren = self.eat(&TokenKind::LParen);
        if has_paren {
            self.skip_newlines();
        }

        let (first, _) = self.expect_ident("E109", "loop variable")?;
        let (index_var, item_var) = if self.eat(&TokenKind::Comma) {
            self.skip_newlines();
            let (second, _) = self.expect_ident("E109", "loop item variable")?;
            (Some(first), second)
        } else {
            (None, first)
        };

        self.expect(
            &TokenKind::In,
            "E109",
            Some("syntax is `spin item in iterable { ... }` or `spin i, item in iterable { ... }`"),
        )?;
        self.skip_newlines();
        let iterable = self.parse_expr()?;
        if has_paren {
            self.skip_newlines();
            self.expect(
                &TokenKind::RParen,
                "E109",
                Some("close the `spin (...)` header with `)`"),
            )?;
        }
        let body = self.parse_block("`spin`")?;
        let span = start.merge(self.prev_span());
        Ok(Stmt::new(
            StmtKind::ForIn {
                index_var,
                item_var,
                iterable,
                body,
            },
            span,
        ))
    }

    fn parse_while_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.advance().span; // `grind`
        let cond = self.parse_expr()?;
        let body = self.parse_block("`grind`")?;
        let span = start.merge(self.prev_span());
        Ok(Stmt::new(StmtKind::While { cond, body }, span))
    }

    fn parse_return_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.advance().span; // `yeet`
        let val = if self.is_stmt_end() {
            None
        } else {
            Some(self.parse_expr()?)
        };
        let span = start.merge(self.prev_span());
        Ok(Stmt::new(StmtKind::Return(val), span))
    }

    fn parse_throw_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.advance().span; // `crashout`
        if self.is_stmt_end() {
            return Err(self
                .err("E110", "`crashout` needs an error value to throw", start)
                .with_hint("example: `crashout \"we're cooked\"`"));
        }
        let expr = self.parse_expr()?;
        let span = start.merge(expr.span);
        Ok(Stmt::new(StmtKind::Throw(expr), span))
    }

    fn parse_try_catch_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.advance().span; // `risk`
        let try_body = self.parse_block("`risk`")?;

        let mut catch_var = None;
        let mut catch_body = None;
        if self.peek_non_nl().kind == TokenKind::Flop {
            self.skip_newlines();
            self.advance(); // consume `flop`
            self.skip_newlines();
            if self.eat(&TokenKind::LParen) {
                self.skip_newlines();
                let (name, _) = self.expect_ident("E111", "error variable name")?;
                catch_var = Some(name);
                self.skip_newlines();
                self.expect(
                    &TokenKind::RParen,
                    "E111",
                    Some("close `flop (err)` with `)`"),
                )?;
            } else if matches!(self.peek_kind(), TokenKind::Ident(_)) {
                let (name, _) = self.expect_ident("E111", "error variable name")?;
                catch_var = Some(name);
            }
            catch_body = Some(self.parse_block("`flop`")?);
        }

        let finally_body = if self.peek_non_nl().kind == TokenKind::Periodt {
            self.skip_newlines();
            self.advance(); // consume `periodt`
            Some(self.parse_block("`periodt`")?)
        } else {
            None
        };

        if catch_body.is_none() && finally_body.is_none() {
            return Err(self
                .err("E111", "`risk` block needs a `flop` or `periodt` block", start)
                .with_hint(
                    "add `flop (err) { ... }` to handle errors or `periodt { ... }` for cleanup",
                ));
        }

        let span = start.merge(self.prev_span());
        Ok(Stmt::new(
            StmtKind::TryCatch {
                try_body,
                catch_var,
                catch_body,
                finally_body,
            },
            span,
        ))
    }

    fn parse_import_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.advance().span; // `yoink`
        if self.eat(&TokenKind::LBrace) {
            self.skip_newlines();
            let mut items = Vec::new();
            while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
                let (name, _) = self.expect_ident("E112", "import item name")?;
                let alias = if self.eat(&TokenKind::As) {
                    let (a, _) = self.expect_ident("E112", "import alias")?;
                    Some(a)
                } else {
                    None
                };
                items.push((name, alias));
                self.skip_newlines();
                if self.eat(&TokenKind::Comma) {
                    self.skip_newlines();
                } else {
                    break;
                }
            }
            self.expect(
                &TokenKind::RBrace,
                "E112",
                Some("close the destructured import with `}`"),
            )?;
            self.expect(
                &TokenKind::From,
                "E112",
                Some("example: `yoink { read, write } from \"fs\"`"),
            )?;
            let source = self.expect_string("E112", "module path")?;
            let span = start.merge(self.prev_span());
            Ok(Stmt::new(
                StmtKind::Import {
                    source,
                    kind: ImportKind::Named { items },
                },
                span,
            ))
        } else {
            let source = self.expect_string("E112", "module path")?;
            let alias = if self.eat(&TokenKind::As) {
                let (a, _) = self.expect_ident("E112", "module alias")?;
                Some(a)
            } else {
                None
            };
            let span = start.merge(self.prev_span());
            Ok(Stmt::new(
                StmtKind::Import {
                    source,
                    kind: ImportKind::Default { alias },
                },
                span,
            ))
        }
    }

    fn expect_string(&mut self, code: &'static str, ctx: &str) -> Result<String, Diagnostic> {
        match self.peek_kind().clone() {
            TokenKind::Str(s) => {
                self.advance();
                Ok(s)
            }
            other => Err(self
                .err(
                    code,
                    format!("expected string literal for {ctx}, got {}", other.human_name()),
                    self.peek().span,
                )
                .with_hint("wrap module paths in quotes like `\"http\"` or `\"./mod.cook\"`")),
        }
    }

    fn parse_export_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.advance().span; // `drop`
        if self.eat(&TokenKind::LBrace) {
            self.skip_newlines();
            let mut names = Vec::new();
            while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
                let (name, _) = self.expect_ident("E114", "export name")?;
                names.push(name);
                self.skip_newlines();
                if self.eat(&TokenKind::Comma) {
                    self.skip_newlines();
                } else {
                    break;
                }
            }
            self.expect(
                &TokenKind::RBrace,
                "E114",
                Some("close the export list with `}`"),
            )?;
            let span = start.merge(self.prev_span());
            Ok(Stmt::new(StmtKind::Export(ExportKind::Names(names)), span))
        } else {
            let decl = match self.peek_kind() {
                TokenKind::Lowkey => self.parse_var_decl(false)?,
                TokenKind::Deadass => self.parse_var_decl(true)?,
                TokenKind::Cook => self.parse_fn_decl(false)?,
                TokenKind::Chill => self.parse_fn_decl(true)?,
                TokenKind::Blueprint => self.parse_blueprint_decl()?,
                other => {
                    return Err(self
                        .err_here(
                            "E114",
                            format!("cannot export {}", other.human_name()),
                        )
                        .with_hint(
                            "after `drop`, use `lowkey`, `deadass`, `cook`, `chill cook`, `blueprint`, or `{ a, b }`",
                        ));
                }
            };
            let span = start.merge(decl.span);
            Ok(Stmt::new(
                StmtKind::Export(ExportKind::Stmt(Box::new(decl))),
                span,
            ))
        }
    }

    // ------------------------------------------------------------------
    // Expressions (SPEC.md §4 precedence, lowest to highest)
    // ------------------------------------------------------------------

    fn parse_expr(&mut self) -> Result<Expr, Diagnostic> {
        self.with_depth("expression", |p| p.parse_assignment())
    }

    fn match_assign_op(&mut self) -> Option<AssignOp> {
        let op = match self.peek_kind() {
            TokenKind::Eq => AssignOp::Set,
            TokenKind::PlusEq => AssignOp::AddSet,
            TokenKind::MinusEq => AssignOp::SubSet,
            TokenKind::StarEq => AssignOp::MulSet,
            TokenKind::SlashEq => AssignOp::DivSet,
            TokenKind::PercentEq => AssignOp::ModSet,
            _ => return None,
        };
        self.advance();
        Some(op)
    }

    fn parse_assignment(&mut self) -> Result<Expr, Diagnostic> {
        let left = self.parse_expr_prec(2)?;
        if let Some(op) = self.match_assign_op() {
            match left.kind {
                ExprKind::Ident(_)
                | ExprKind::Member { optional: false, .. }
                | ExprKind::Index { optional: false, .. } => {}
                ExprKind::Member { optional: true, .. }
                | ExprKind::Index { optional: true, .. } => {
                    return Err(self
                        .err("E120", "cannot assign through optional chaining `?.`", left.span)
                        .with_hint("check that the object isn't `ghost` before assigning"));
                }
                _ => {
                    return Err(self
                        .err("E120", "invalid assignment target", left.span)
                        .with_hint(
                            "you can only assign to variables, properties (`a.b`), or indexes (`a[i]`)",
                        ));
                }
            }
            self.skip_newlines();
            let value = self.with_depth("assignment", |p| p.parse_assignment())?;
            let span = left.span.merge(value.span);
            return Ok(Expr::new(
                ExprKind::Assign {
                    target: Box::new(left),
                    op,
                    value: Box::new(value),
                },
                span,
            ));
        }
        Ok(left)
    }

    fn peek_binary_op(&self, min_prec: u8) -> Option<(BinaryOp, u8)> {
        let (op, prec) = match self.peek_kind() {
            TokenKind::QuestionQuestion => (BinaryOp::Nullish, 4),
            TokenKind::PipePipe | TokenKind::Or => (BinaryOp::Or, 5),
            TokenKind::AmpAmp | TokenKind::And => (BinaryOp::And, 6),
            TokenKind::EqEq | TokenKind::Is => (BinaryOp::Eq, 7),
            TokenKind::BangEq | TokenKind::Isnt => (BinaryOp::Neq, 7),
            TokenKind::Lt => (BinaryOp::Lt, 8),
            TokenKind::LtEq => (BinaryOp::Lte, 8),
            TokenKind::Gt => (BinaryOp::Gt, 8),
            TokenKind::GtEq => (BinaryOp::Gte, 8),
            TokenKind::In => (BinaryOp::In, 8),
            TokenKind::Plus => (BinaryOp::Add, 10),
            TokenKind::Minus => (BinaryOp::Sub, 10),
            TokenKind::Star => (BinaryOp::Mul, 11),
            TokenKind::Slash => (BinaryOp::Div, 11),
            TokenKind::Percent => (BinaryOp::Mod, 11),
            _ => return None,
        };
        if prec >= min_prec {
            Some((op, prec))
        } else {
            None
        }
    }

    /// Iterative precedence-climbing expression parser (SPEC.md §4).
    /// Replaces 10 recursive precedence functions to keep per-nesting stack frames small.
    fn parse_expr_prec(&mut self, min_prec: u8) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_unary()?;
        loop {
            if let Some((op, prec)) = self.peek_binary_op(min_prec) {
                self.advance();
                self.skip_newlines();
                let right = self.parse_expr_prec(prec + 1)?;
                let span = left.span.merge(right.span);
                left = Expr::new(
                    ExprKind::Binary {
                        op,
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                    span,
                );
                continue;
            }

            // Range (prec 9, non-chaining): `..` / `..=`
            if min_prec <= 9 && matches!(self.peek_kind(), TokenKind::DotDot | TokenKind::DotDotEq)
            {
                let inclusive = self.peek_kind() == &TokenKind::DotDotEq;
                self.advance();
                self.skip_newlines();
                let end = self.parse_expr_prec(10)?;
                if matches!(self.peek_kind(), TokenKind::DotDot | TokenKind::DotDotEq) {
                    return Err(self
                        .err_here("E121", "range expressions cannot be chained")
                        .with_hint("wrap sub-expressions in parentheses if needed"));
                }
                let span = left.span.merge(end.span);
                left = Expr::new(
                    ExprKind::Range {
                        start: Box::new(left),
                        end: Box::new(end),
                        inclusive,
                    },
                    span,
                );
                continue;
            }

            // Ternary (prec 3, right-assoc): `cond ? then_expr : else_expr`
            if min_prec <= 3 && self.eat(&TokenKind::Question) {
                self.skip_newlines();
                let then_expr = self.with_depth("ternary", |p| p.parse_expr_prec(3))?;
                self.skip_newlines();
                self.expect(
                    &TokenKind::Colon,
                    "E123",
                    Some("ternary expressions need `cond ? when_true : when_false`"),
                )?;
                self.skip_newlines();
                let else_expr = self.with_depth("ternary", |p| p.parse_expr_prec(3))?;
                let span = left.span.merge(else_expr.span);
                left = Expr::new(
                    ExprKind::Ternary {
                        cond: Box::new(left),
                        then_expr: Box::new(then_expr),
                        else_expr: Box::new(else_expr),
                    },
                    span,
                );
                continue;
            }

            // Pipe (prec 2, left-assoc, multiline-friendly): `|>`
            if min_prec <= 2 && self.peek_non_nl().kind == TokenKind::PipeGt {
                self.skip_newlines();
                self.advance(); // consume `|>`
                self.skip_newlines();
                let right = self.parse_expr_prec(3)?;
                let span = left.span.merge(right.span);
                left = Expr::new(
                    ExprKind::Binary {
                        op: BinaryOp::Pipe,
                        left: Box::new(left),
                        right: Box::new(right),
                    },
                    span,
                );
                continue;
            }

            break;
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, Diagnostic> {
        let op = match self.peek_kind() {
            TokenKind::Bang | TokenKind::Aint => Some(UnaryOp::Not),
            TokenKind::Minus => Some(UnaryOp::Neg),
            TokenKind::Holup => Some(UnaryOp::Await),
            _ => None,
        };
        if let Some(op) = op {
            let start = self.advance().span;
            let expr = self.with_depth("expression", |p| p.parse_unary())?;
            let span = start.merge(expr.span);
            return Ok(Expr::new(
                ExprKind::Unary {
                    op,
                    expr: Box::new(expr),
                },
                span,
            ));
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek_kind() {
                TokenKind::LParen => {
                    let args = self.parse_call_args()?;
                    let span = expr.span.merge(self.prev_span());
                    expr = Expr::new(
                        ExprKind::Call {
                            callee: Box::new(expr),
                            args,
                        },
                        span,
                    );
                    continue;
                }
                TokenKind::LBracket => {
                    self.advance(); // `[`
                    self.skip_newlines();
                    let index = self.parse_expr()?;
                    self.skip_newlines();
                    let end = self.expect(
                        &TokenKind::RBracket,
                        "E103",
                        Some("missing closing `]` for index expression"),
                    )?;
                    let span = expr.span.merge(end.span);
                    expr = Expr::new(
                        ExprKind::Index {
                            object: Box::new(expr),
                            index: Box::new(index),
                            optional: false,
                        },
                        span,
                    );
                    continue;
                }
                _ => {}
            }

            // Allow multiline method chaining and optional chaining before `.` and `?.`.
            match self.peek_non_nl().kind {
                TokenKind::Dot => {
                    self.skip_newlines();
                    self.advance(); // `.`
                    self.skip_newlines();
                    let (name, end_span) = self.parse_member_name("property name")?;
                    let span = expr.span.merge(end_span);
                    expr = Expr::new(
                        ExprKind::Member {
                            object: Box::new(expr),
                            name,
                            optional: false,
                        },
                        span,
                    );
                }
                TokenKind::QuestionDot => {
                    self.skip_newlines();
                    self.advance(); // `?.`
                    self.skip_newlines();
                    if self.eat(&TokenKind::LBracket) {
                        self.skip_newlines();
                        let index = self.parse_expr()?;
                        self.skip_newlines();
                        let end = self.expect(
                            &TokenKind::RBracket,
                            "E103",
                            Some("missing closing `]` for optional index expression"),
                        )?;
                        let span = expr.span.merge(end.span);
                        expr = Expr::new(
                            ExprKind::Index {
                                object: Box::new(expr),
                                index: Box::new(index),
                                optional: true,
                            },
                            span,
                        );
                    } else {
                        let (name, end_span) = self.parse_member_name("property name")?;
                        let span = expr.span.merge(end_span);
                        expr = Expr::new(
                            ExprKind::Member {
                                object: Box::new(expr),
                                name,
                                optional: true,
                            },
                            span,
                        );
                    }
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_call_args(&mut self) -> Result<Vec<ListItem>, Diagnostic> {
        self.expect(&TokenKind::LParen, "E103", None)?;
        self.skip_newlines();
        let mut args = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
            if self.eat(&TokenKind::DotDotDot) {
                self.skip_newlines();
                args.push(ListItem::Spread(self.parse_expr()?));
            } else {
                args.push(ListItem::Expr(self.parse_expr()?));
            }
            self.skip_newlines();
            if self.eat(&TokenKind::Comma) {
                self.skip_newlines();
            } else {
                break;
            }
        }
        self.expect(
            &TokenKind::RParen,
            "E103",
            Some("missing closing `)` in function call"),
        )?;
        Ok(args)
    }

    fn parse_primary(&mut self) -> Result<Expr, Diagnostic> {
        match self.peek_kind().clone() {
            TokenKind::Int(v) => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Int(v), tok.span))
            }
            TokenKind::Float(v) => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Float(v), tok.span))
            }
            TokenKind::Nocap => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Bool(true), tok.span))
            }
            TokenKind::Cap => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Bool(false), tok.span))
            }
            TokenKind::Ghost => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Ghost, tok.span))
            }
            TokenKind::Str(s) => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Str(s), tok.span))
            }
            TokenKind::InterpStart(s) => {
                let tok = self.advance();
                self.parse_interp_str(s, tok.span)
            }
            TokenKind::Me => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Me, tok.span))
            }
            TokenKind::Ident(name) => {
                let tok = self.advance();
                if self.eat(&TokenKind::FatArrow) {
                    self.skip_newlines();
                    let body = self.parse_arrow_body()?;
                    let span = tok.span.merge(self.prev_span());
                    let param = Param {
                        name,
                        type_ann: None,
                        default: None,
                        rest: false,
                        span: tok.span,
                    };
                    Ok(Expr::new(
                        ExprKind::Fn {
                            params: vec![param],
                            return_type: None,
                            is_async: false,
                            body,
                        },
                        span,
                    ))
                } else {
                    Ok(Expr::new(ExprKind::Ident(name), tok.span))
                }
            }
            TokenKind::LBracket => self.parse_list(),
            TokenKind::LBrace => self.parse_map(),
            TokenKind::LParen => {
                if self.is_arrow_fn() {
                    let start = self.peek().span;
                    let params = self.parse_params()?;
                    let return_type = self.parse_return_type()?;
                    self.skip_newlines();
                    self.expect(
                        &TokenKind::FatArrow,
                        "E106",
                        Some("expected `=>` for arrow function"),
                    )?;
                    self.skip_newlines();
                    let body = self.parse_arrow_body()?;
                    let span = start.merge(self.prev_span());
                    Ok(Expr::new(
                        ExprKind::Fn {
                            params,
                            return_type,
                            is_async: false,
                            body,
                        },
                        span,
                    ))
                } else {
                    let start = self.advance().span; // `(`
                    self.skip_newlines();
                    let inner = self.parse_expr()?;
                    self.skip_newlines();
                    let end = self.expect(
                        &TokenKind::RParen,
                        "E103",
                        Some("missing closing `)` for grouped expression"),
                    )?;
                    Ok(Expr::new(inner.kind, start.merge(end.span)))
                }
            }
            TokenKind::Cook => self.parse_fn_expr(false),
            TokenKind::Chill => {
                let start = self.advance().span;
                self.skip_newlines();
                if self.peek_kind() != &TokenKind::Cook {
                    return Err(self
                        .err(
                            "E106",
                            format!(
                                "expected `cook` after `chill`, got {}",
                                self.peek_kind().human_name()
                            ),
                            self.peek().span,
                        )
                        .with_hint("write `chill cook(...) { ... }` for async functions"));
                }
                let mut expr = self.parse_fn_expr(true)?;
                expr.span = start.merge(expr.span);
                Ok(expr)
            }
            TokenKind::Clock => self.parse_match(),
            other => Err(self
                .err_here(
                    "E100",
                    format!("unexpected {} — expected an expression", other.human_name()),
                )
                .with_hint("check for a missing operand or stray punctuation")),
        }
    }

    fn is_arrow_fn(&self) -> bool {
        let mut idx = self.pos;
        if self.tokens.get(idx).map(|t| &t.kind) != Some(&TokenKind::LParen) {
            return false;
        }
        idx += 1;
        let mut depth = 1usize;
        while depth > 0 {
            match self.tokens.get(idx).map(|t| &t.kind) {
                Some(TokenKind::LParen) => depth += 1,
                Some(TokenKind::RParen) => depth -= 1,
                Some(TokenKind::Eof) | None => return false,
                _ => {}
            }
            idx += 1;
        }
        while matches!(self.tokens.get(idx).map(|t| &t.kind), Some(TokenKind::Newline)) {
            idx += 1;
        }
        matches!(
            self.tokens.get(idx).map(|t| &t.kind),
            Some(TokenKind::FatArrow | TokenKind::ThinArrow)
        )
    }

    fn parse_arrow_body(&mut self) -> Result<Vec<Stmt>, Diagnostic> {
        if self.peek_kind() == &TokenKind::LBrace && !self.looks_like_map_literal() {
            self.parse_block("function")
        } else {
            let expr = self.parse_expr()?;
            let span = expr.span;
            Ok(vec![Stmt::new(StmtKind::Return(Some(expr)), span)])
        }
    }

    fn parse_fn_expr(&mut self, is_async: bool) -> Result<Expr, Diagnostic> {
        let start = self.advance().span; // `cook`
        let params = self.parse_params()?;
        let return_type = self.parse_return_type()?;
        self.skip_newlines();
        let body = if self.eat(&TokenKind::FatArrow) {
            self.skip_newlines();
            self.parse_arrow_body()?
        } else {
            self.parse_block("function")?
        };
        let span = start.merge(self.prev_span());
        Ok(Expr::new(
            ExprKind::Fn {
                params,
                return_type,
                is_async,
                body,
            },
            span,
        ))
    }

    fn parse_interp_str(&mut self, first: String, start: Span) -> Result<Expr, Diagnostic> {
        let mut parts = Vec::new();
        if !first.is_empty() {
            parts.push(InterpPart::Literal(first));
        }
        let end_span;
        loop {
            self.skip_newlines();
            let expr = self.parse_expr()?;
            parts.push(InterpPart::Expr(expr));
            self.skip_newlines();
            match self.peek_kind().clone() {
                TokenKind::InterpMid(s) => {
                    self.advance();
                    if !s.is_empty() {
                        parts.push(InterpPart::Literal(s));
                    }
                }
                TokenKind::InterpEnd(s) => {
                    let tok = self.advance();
                    end_span = tok.span;
                    if !s.is_empty() {
                        parts.push(InterpPart::Literal(s));
                    }
                    break;
                }
                other => {
                    return Err(self
                        .err_here(
                            "E108",
                            format!(
                                "expected continuation or end of interpolated string, got {}",
                                other.human_name()
                            ),
                        )
                        .with_hint("check that every `${...}` expression closes properly"));
                }
            }
        }
        Ok(Expr::new(
            ExprKind::InterpStr(parts),
            start.merge(end_span),
        ))
    }

    fn parse_list(&mut self) -> Result<Expr, Diagnostic> {
        let start = self.advance().span; // `[`
        self.skip_newlines();
        let mut items = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
            if self.eat(&TokenKind::DotDotDot) {
                self.skip_newlines();
                items.push(ListItem::Spread(self.parse_expr()?));
            } else {
                items.push(ListItem::Expr(self.parse_expr()?));
            }
            self.skip_newlines();
            if self.eat(&TokenKind::Comma) {
                self.skip_newlines();
            } else {
                break;
            }
        }
        let end = self.expect(
            &TokenKind::RBracket,
            "E103",
            Some("missing closing `]` for list literal"),
        )?;
        Ok(Expr::new(ExprKind::List(items), start.merge(end.span)))
    }

    fn parse_map(&mut self) -> Result<Expr, Diagnostic> {
        let start = self.advance().span; // `{`
        self.skip_newlines();
        let mut entries = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            if self.eat(&TokenKind::DotDotDot) {
                self.skip_newlines();
                entries.push(MapEntry::Spread(self.parse_expr()?));
            } else {
                let (key, key_span, is_ident) = match self.peek_kind().clone() {
                    TokenKind::Str(s) => {
                        let tok = self.advance();
                        (s, tok.span, false)
                    }
                    TokenKind::Ident(s) => {
                        let tok = self.advance();
                        (s, tok.span, true)
                    }
                    other => {
                        if let Some(kw) = Self::keyword_str(&other) {
                            let tok = self.advance();
                            (kw.to_string(), tok.span, false)
                        } else {
                            return Err(self
                                .err_here(
                                    "E124",
                                    format!("expected map key, got {}", other.human_name()),
                                )
                                .with_hint("map keys must be identifiers, strings, or `...spread`"));
                        }
                    }
                };
                self.skip_newlines();
                if self.eat(&TokenKind::Colon) {
                    self.skip_newlines();
                    let value = self.parse_expr()?;
                    entries.push(MapEntry::Pair { key, value });
                } else if is_ident {
                    let value = Expr::new(ExprKind::Ident(key.clone()), key_span);
                    entries.push(MapEntry::Pair { key, value });
                } else {
                    return Err(self
                        .err_here(
                            "E124",
                            format!("expected `:` after map key `{key}`"),
                        )
                        .with_hint("write `{ key: value }` (shorthand `{ x }` only works with identifiers)"));
                }
            }
            self.skip_newlines();
            if self.eat(&TokenKind::Comma) {
                self.skip_newlines();
            } else {
                break;
            }
        }
        let end = self.expect(
            &TokenKind::RBrace,
            "E103",
            Some("missing closing `}` for map literal"),
        )?;
        Ok(Expr::new(ExprKind::Map(entries), start.merge(end.span)))
    }

    // ------------------------------------------------------------------
    // Pattern matching (`clock`)
    // ------------------------------------------------------------------

    fn parse_match(&mut self) -> Result<Expr, Diagnostic> {
        let start = self.advance().span; // `clock`
        let subject = self.parse_expr()?;
        self.skip_newlines();
        self.expect(
            &TokenKind::LBrace,
            "E104",
            Some("open the `clock` match body with `{`"),
        )?;
        self.skip_separators();

        let mut arms = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            let arm_start = self.peek().span;
            let (patterns, guard) = match self.peek_kind() {
                TokenKind::Era => {
                    self.advance(); // `era`
                    self.skip_newlines();
                    let mut pats = Vec::new();
                    loop {
                        pats.push(self.parse_match_pattern()?);
                        self.skip_newlines();
                        if self.eat(&TokenKind::Pipe) || self.eat(&TokenKind::Comma) {
                            self.skip_newlines();
                        } else {
                            break;
                        }
                    }
                    let guard = if self.eat(&TokenKind::Fr) {
                        self.skip_newlines();
                        Some(self.parse_expr()?)
                    } else {
                        None
                    };
                    self.skip_newlines();
                    self.expect(
                        &TokenKind::FatArrow,
                        "E125",
                        Some("syntax is `era pattern => result`"),
                    )?;
                    (pats, guard)
                }
                TokenKind::Whatever => {
                    self.advance(); // `whatever`
                    self.skip_newlines();
                    self.expect(
                        &TokenKind::FatArrow,
                        "E125",
                        Some("syntax is `whatever => result`"),
                    )?;
                    (vec![MatchPattern::Wildcard], None)
                }
                other => {
                    return Err(self
                        .err_here(
                            "E125",
                            format!(
                                "expected `era` or `whatever` arm in `clock`, got {}",
                                other.human_name()
                            ),
                        )
                        .with_hint("start each match arm with `era <pattern> =>` or `whatever =>`"));
                }
            };

            self.skip_newlines();
            let is_block =
                self.peek_kind() == &TokenKind::LBrace && !self.looks_like_map_literal();
            let body = if is_block {
                MatchBody::Block(self.parse_block("match arm")?)
            } else {
                MatchBody::Expr(self.parse_expr()?)
            };
            let arm_span = arm_start.merge(self.prev_span());
            arms.push(MatchArm {
                patterns,
                guard,
                body,
                span: arm_span,
            });

            if self.eat(&TokenKind::Comma) {
                self.skip_separators();
            } else if matches!(self.peek_kind(), TokenKind::Newline | TokenKind::Semicolon) {
                self.skip_separators();
            } else if is_block || self.peek_kind() == &TokenKind::RBrace {
                // Comma is optional after a `{ ... }` arm or before closing `}`.
            } else {
                return Err(self
                    .err_here(
                        "E126",
                        format!(
                            "expected `,` or newline between `clock` arms, got {}",
                            self.peek_kind().human_name()
                        ),
                    )
                    .with_hint("separate `clock` arms with a comma or newline"));
            }
        }

        let end = self.expect(
            &TokenKind::RBrace,
            "E103",
            Some("missing closing `}` for `clock` match expression"),
        )?;
        Ok(Expr::new(
            ExprKind::Match {
                subject: Box::new(subject),
                arms,
            },
            start.merge(end.span),
        ))
    }

    fn parse_match_pattern(&mut self) -> Result<MatchPattern, Diagnostic> {
        // Check wildcard `_`
        if let TokenKind::Ident(ref s) = self.peek_kind() {
            if s == "_" {
                self.advance();
                return Ok(MatchPattern::Wildcard);
            }
        }

        let start_expr = self.parse_pattern_atom()?;
        let inclusive = match self.peek_kind() {
            TokenKind::DotDot => Some(false),
            TokenKind::DotDotEq => Some(true),
            _ => None,
        };

        if let Some(inclusive) = inclusive {
            self.advance();
            self.skip_newlines();
            let end_expr = self.parse_pattern_atom()?;
            return Ok(MatchPattern::Range {
                start: start_expr,
                end: end_expr,
                inclusive,
            });
        }

        match start_expr.kind {
            ExprKind::Ident(name) => Ok(MatchPattern::Bind(name)),
            _ => Ok(MatchPattern::Literal(start_expr)),
        }
    }

    fn parse_pattern_atom(&mut self) -> Result<Expr, Diagnostic> {
        match self.peek_kind().clone() {
            TokenKind::Int(v) => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Int(v), tok.span))
            }
            TokenKind::Float(v) => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Float(v), tok.span))
            }
            TokenKind::Minus => {
                let start = self.advance().span;
                match self.peek_kind().clone() {
                    TokenKind::Int(v) => {
                        let tok = self.advance();
                        let inner = Expr::new(ExprKind::Int(v), tok.span);
                        Ok(Expr::new(
                            ExprKind::Unary {
                                op: UnaryOp::Neg,
                                expr: Box::new(inner),
                            },
                            start.merge(tok.span),
                        ))
                    }
                    TokenKind::Float(v) => {
                        let tok = self.advance();
                        let inner = Expr::new(ExprKind::Float(v), tok.span);
                        Ok(Expr::new(
                            ExprKind::Unary {
                                op: UnaryOp::Neg,
                                expr: Box::new(inner),
                            },
                            start.merge(tok.span),
                        ))
                    }
                    other => Err(self.err_here(
                        "E127",
                        format!("expected number after `-` in pattern, got {}", other.human_name()),
                    )),
                }
            }
            TokenKind::Str(s) => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Str(s), tok.span))
            }
            TokenKind::Nocap => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Bool(true), tok.span))
            }
            TokenKind::Cap => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Bool(false), tok.span))
            }
            TokenKind::Ghost => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Ghost, tok.span))
            }
            TokenKind::LBracket => {
                let start = self.advance().span;
                self.skip_newlines();
                let mut items = Vec::new();
                while self.peek_kind() != &TokenKind::RBracket && !self.is_at_end() {
                    let elem = self.with_depth("pattern", |p| p.parse_pattern_atom())?;
                    items.push(ListItem::Expr(elem));
                    self.skip_newlines();
                    if self.eat(&TokenKind::Comma) {
                        self.skip_newlines();
                    } else {
                        break;
                    }
                }
                let end = self
                    .expect(&TokenKind::RBracket, "E127", Some("expected `]` to close list pattern"))?
                    .span;
                Ok(Expr::new(ExprKind::List(items), start.merge(end)))
            }
            TokenKind::Ident(name) => {
                let tok = self.advance();
                Ok(Expr::new(ExprKind::Ident(name), tok.span))
            }
            other => Err(self
                .err_here(
                    "E127",
                    format!("invalid pattern {} in `era` arm", other.human_name()),
                )
                .with_hint("patterns can be literals, lists (`[a, b]`), ranges (`1..=5`), identifiers, or `_`")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;

    fn parse_src(src: &str) -> Result<Program, Diagnostic> {
        let sf = SourceFile::new("test.cook", src);
        let toks = tokenize(&sf)?;
        parse(&sf, toks)
    }

    #[test]
    fn deep_nesting_returns_e128_instead_of_stack_overflow() {
        // Unoptimized debug frames for 128 recursive levels exceed Rust's default 2 MB
        // test-thread stack (release passes under a 1 MB stack). Match the 8 MB OS main thread.
        let handle = std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let cases = [
                    format!("yap({}1{})", "(".repeat(2000), ")".repeat(2000)),
                    format!("lowkey x = {}1{}", "[".repeat(1000), "]".repeat(1000)),
                    format!("lowkey x = {}1{}", "{ a: ".repeat(500), " }".repeat(500)),
                    format!("lowkey x = {}nocap", "!".repeat(500)),
                    format!("lowkey x = {}1", "-".repeat(500)),
                    format!("lowkey x = {}1", "holup ".repeat(500)),
                    format!("{}1", "a = ".repeat(500)),
                    format!("{}1{}", "a ? ".repeat(500), " : 2".repeat(500)),
                    format!("lowkey x: {}Int{} = []", "List<".repeat(500), ">".repeat(500)),
                    format!("clock x {{ era {}1{} => 1 }}", "[".repeat(500), "]".repeat(500)),
                    format!("{}yap(1){}", "{ ".repeat(500), " }".repeat(500)),
                    format!("{}1{}", "cook() { ".repeat(500), " }".repeat(500)),
                ];
                for (i, src) in cases.iter().enumerate() {
                    let err =
                        parse_src(src).expect_err(&format!("case {i} should fail with E128"));
                    assert_eq!(err.code, "E128", "case {i} returned unexpected error: {err:?}");
                }
            })
            .expect("spawn test thread");
        handle.join().expect("deep nesting test thread panicked");
    }

    #[test]
    fn depth_resets_across_sequential_siblings() {
        let mut src = String::new();
        for i in 0..200 {
            src.push_str(&format!("fr (nocap) {{ lowkey x{i} = (!nocap) }}\n"));
        }
        assert!(parse_src(&src).is_ok());
    }

    #[test]
    fn i64_min_parses_cleanly() {
        let prog = parse_src("lowkey x = -9223372036854775808").expect("should parse i64::MIN");
        assert_eq!(prog.stmts.len(), 1);
        match &prog.stmts[0].kind {
            StmtKind::VarDecl { init, .. } => assert!(matches!(init.kind, ExprKind::Int(i64::MIN))),
            other => panic!("expected VarDecl, got {other:?}"),
        }
    }
}
