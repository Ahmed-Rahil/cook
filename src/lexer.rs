use crate::diagnostic::Diagnostic;
use crate::span::{SourceFile, Span};
use crate::token::{Token, TokenKind};

/// Tokenize a `cook` source file into a stream of tokens ending with `TokenKind::Eof`.
pub fn tokenize(source: &SourceFile) -> Result<Vec<Token>, Diagnostic> {
    Lexer::new(source).lex_all()
}

#[derive(Debug, Clone, Copy)]
struct InterpState {
    triple: bool,
    brace_depth: usize,
    open_span: Span,
}

struct Lexer<'a> {
    source: &'a SourceFile,
    pos: usize,
    line: usize,
    col: usize,
    interp_stack: Vec<InterpState>,
}

impl<'a> Lexer<'a> {
    fn new(source: &'a SourceFile) -> Self {
        Self {
            source,
            pos: 0,
            line: 1,
            col: 1,
            interp_stack: Vec::new(),
        }
    }

    fn lex_all(mut self) -> Result<Vec<Token>, Diagnostic> {
        let mut tokens = Vec::new();

        while let Some(ch) = self.peek() {
            match ch {
                ' ' | '\t' | '\r' => {
                    self.advance();
                }
                '\n' => {
                    let (start_pos, start_line, start_col) = self.cursor();
                    self.advance();
                    if !matches!(tokens.last().map(|t: &Token| &t.kind), Some(TokenKind::Newline)) {
                        tokens.push(Token::new(
                            TokenKind::Newline,
                            self.span_from(start_pos, start_line, start_col),
                        ));
                    }
                }
                '/' if self.peek_second() == Some('/') => {
                    self.skip_line_comment();
                }
                '/' if self.peek_second() == Some('*') => {
                    self.skip_block_comment()?;
                }
                '\'' => {
                    tokens.push(self.read_single_quoted_string()?);
                }
                '"' => {
                    tokens.push(self.read_double_quoted_string()?);
                }
                '{' => {
                    let (start_pos, start_line, start_col) = self.cursor();
                    self.advance();
                    if let Some(state) = self.interp_stack.last_mut() {
                        state.brace_depth += 1;
                    }
                    tokens.push(Token::new(
                        TokenKind::LBrace,
                        self.span_from(start_pos, start_line, start_col),
                    ));
                }
                '}' => {
                    let (start_pos, start_line, start_col) = self.cursor();
                    if let Some(state) = self.interp_stack.last_mut() {
                        if state.brace_depth > 0 {
                            state.brace_depth -= 1;
                            self.advance();
                            tokens.push(Token::new(
                                TokenKind::RBrace,
                                self.span_from(start_pos, start_line, start_col),
                            ));
                        } else {
                            let triple = state.triple;
                            self.advance();
                            tokens.push(self.scan_string_segment(
                                triple,
                                false,
                                start_pos,
                                start_line,
                                start_col,
                            )?);
                        }
                    } else {
                        self.advance();
                        tokens.push(Token::new(
                            TokenKind::RBrace,
                            self.span_from(start_pos, start_line, start_col),
                        ));
                    }
                }
                '0'..='9' => {
                    let tok = self.read_number(&mut tokens)?;
                    tokens.push(tok);
                }
                c if c.is_alphabetic() || c == '_' => {
                    tokens.push(self.read_ident());
                }
                _ => {
                    tokens.push(self.read_punct_or_op()?);
                }
            }
        }

        if let Some(unclosed) = self.interp_stack.pop() {
            return Err(Diagnostic::error(
                "E001",
                "unterminated string interpolation",
                unclosed.open_span,
                &self.source.name,
            )
            .with_hint("close your `${...}` interpolation with `}` and finish the string"));
        }

        tokens.push(Token::new(
            TokenKind::Eof,
            Span::new(self.pos, self.pos, self.line, self.col),
        ));
        Ok(tokens)
    }

    fn cursor(&self) -> (usize, usize, usize) {
        (self.pos, self.line, self.col)
    }

    fn span_from(&self, start_pos: usize, start_line: usize, start_col: usize) -> Span {
        Span::new(start_pos, self.pos, start_line, start_col)
    }

    fn peek(&self) -> Option<char> {
        self.source.src[self.pos..].chars().next()
    }

    fn peek_second(&self) -> Option<char> {
        let mut chars = self.source.src[self.pos..].chars();
        chars.next()?;
        chars.next()
    }

    fn starts_with(&self, s: &str) -> bool {
        self.source.src[self.pos..].starts_with(s)
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(ch)
    }

    fn skip_line_comment(&mut self) {
        while let Some(ch) = self.peek() {
            if ch == '\n' {
                break;
            }
            self.advance();
        }
    }

    fn skip_block_comment(&mut self) -> Result<(), Diagnostic> {
        let (start_pos, start_line, start_col) = self.cursor();
        self.advance(); // '/'
        self.advance(); // '*'
        let open_span = self.span_from(start_pos, start_line, start_col);
        let mut depth = 1usize;

        while depth > 0 {
            match self.peek() {
                None => {
                    return Err(Diagnostic::error(
                        "E002",
                        "unterminated block comment",
                        open_span,
                        &self.source.name,
                    )
                    .with_hint("every `/*` needs a matching `*/` — don't leave it hanging"));
                }
                Some('/') if self.peek_second() == Some('*') => {
                    self.advance();
                    self.advance();
                    depth += 1;
                }
                Some('*') if self.peek_second() == Some('/') => {
                    self.advance();
                    self.advance();
                    depth -= 1;
                }
                Some(_) => {
                    self.advance();
                }
            }
        }
        Ok(())
    }

    fn read_single_quoted_string(&mut self) -> Result<Token, Diagnostic> {
        let (start_pos, start_line, start_col) = self.cursor();
        self.advance(); // opening '\''
        let open_span = self.span_from(start_pos, start_line, start_col);
        let mut buf = String::new();

        loop {
            match self.peek() {
                None => {
                    return Err(Diagnostic::error(
                        "E001",
                        "unterminated single-quoted string",
                        open_span,
                        &self.source.name,
                    )
                    .with_hint("add a closing `'` before the vibes run out"));
                }
                Some('\'') => {
                    self.advance();
                    return Ok(Token::new(
                        TokenKind::Str(buf),
                        self.span_from(start_pos, start_line, start_col),
                    ));
                }
                Some('\\') => {
                    buf.push(self.read_escape()?);
                }
                Some(_) => {
                    if let Some(ch) = self.advance() {
                        buf.push(ch);
                    }
                }
            }
        }
    }

    fn read_double_quoted_string(&mut self) -> Result<Token, Diagnostic> {
        let (start_pos, start_line, start_col) = self.cursor();
        let triple = self.starts_with("\"\"\"");
        if triple {
            self.advance();
            self.advance();
            self.advance();
        } else {
            self.advance();
        }
        self.scan_string_segment(triple, true, start_pos, start_line, start_col)
    }

    fn scan_string_segment(
        &mut self,
        triple: bool,
        is_start: bool,
        start_pos: usize,
        start_line: usize,
        start_col: usize,
    ) -> Result<Token, Diagnostic> {
        let open_len = if triple { 3 } else { 1 };
        let err_span = if is_start {
            Span::new(start_pos, start_pos + open_len, start_line, start_col)
        } else {
            self.interp_stack
                .last()
                .map(|s| s.open_span)
                .unwrap_or_else(|| Span::new(start_pos, start_pos + 1, start_line, start_col))
        };

        let mut buf = String::new();
        loop {
            if self.peek().is_none() {
                let (msg, hint) = if triple {
                    (
                        "unterminated triple-quoted string",
                        "close it with `\"\"\"` before EOF",
                    )
                } else {
                    (
                        "unterminated string literal",
                        "add the closing `\"` before the vibes run out",
                    )
                };
                return Err(Diagnostic::error("E001", msg, err_span, &self.source.name)
                    .with_hint(hint));
            }

            if (triple && self.starts_with("\"\"\"")) || (!triple && self.peek() == Some('"')) {
                if triple {
                    self.advance();
                    self.advance();
                    self.advance();
                } else {
                    self.advance();
                }
                let kind = if is_start {
                    TokenKind::Str(buf)
                } else {
                    self.interp_stack.pop();
                    TokenKind::InterpEnd(buf)
                };
                return Ok(Token::new(
                    kind,
                    self.span_from(start_pos, start_line, start_col),
                ));
            }

            if self.starts_with("${") {
                self.advance(); // '$'
                self.advance(); // '{'
                let kind = if is_start {
                    self.interp_stack.push(InterpState {
                        triple,
                        brace_depth: 0,
                        open_span: Span::new(
                            start_pos,
                            start_pos + open_len,
                            start_line,
                            start_col,
                        ),
                    });
                    TokenKind::InterpStart(buf)
                } else {
                    TokenKind::InterpMid(buf)
                };
                return Ok(Token::new(
                    kind,
                    self.span_from(start_pos, start_line, start_col),
                ));
            }

            if self.peek() == Some('\\') {
                buf.push(self.read_escape()?);
            } else if let Some(ch) = self.advance() {
                buf.push(ch);
            }
        }
    }

    fn read_escape(&mut self) -> Result<char, Diagnostic> {
        let (esc_pos, esc_line, esc_col) = self.cursor();
        self.advance(); // '\\'
        match self.advance() {
            Some('n') => Ok('\n'),
            Some('r') => Ok('\r'),
            Some('t') => Ok('\t'),
            Some('\\') => Ok('\\'),
            Some('\'') => Ok('\''),
            Some('"') => Ok('"'),
            Some('0') => Ok('\0'),
            Some('$') => Ok('$'),
            Some('u') => self.read_unicode_escape(esc_pos, esc_line, esc_col),
            Some(other) => Err(Diagnostic::error(
                "E003",
                format!("invalid escape sequence `\\{other}`"),
                self.span_from(esc_pos, esc_line, esc_col),
                &self.source.name,
            )
            .with_hint(
                "valid escapes are `\\n`, `\\r`, `\\t`, `\\\\`, `\\'`, `\\\"`, `\\0`, `\\$`, and `\\u{XXXX}`",
            )),
            None => Err(Diagnostic::error(
                "E001",
                "unterminated escape sequence at end of string",
                self.span_from(esc_pos, esc_line, esc_col),
                &self.source.name,
            )
            .with_hint("finish the escape sequence and close the string literal")),
        }
    }

    fn read_unicode_escape(
        &mut self,
        esc_pos: usize,
        esc_line: usize,
        esc_col: usize,
    ) -> Result<char, Diagnostic> {
        if self.peek() != Some('{') {
            return Err(Diagnostic::error(
                "E004",
                "expected `{` after `\\u` in unicode escape",
                self.span_from(esc_pos, esc_line, esc_col),
                &self.source.name,
            )
            .with_hint("use `\\u{XXXX}` with 1-6 hex digits, like `\\u{1F525}`"));
        }
        self.advance(); // '{'

        let mut hex = String::new();
        loop {
            match self.peek() {
                None => {
                    return Err(Diagnostic::error(
                        "E004",
                        "unterminated unicode escape sequence",
                        self.span_from(esc_pos, esc_line, esc_col),
                        &self.source.name,
                    )
                    .with_hint("close the unicode escape with `}` — e.g. `\\u{0041}`"));
                }
                Some('}') => {
                    self.advance();
                    break;
                }
                Some(ch) if ch.is_ascii_hexdigit() => {
                    self.advance();
                    hex.push(ch);
                }
                Some(bad) => {
                    self.advance();
                    return Err(Diagnostic::error(
                        "E004",
                        format!("invalid hex digit `{bad}` in unicode escape"),
                        self.span_from(esc_pos, esc_line, esc_col),
                        &self.source.name,
                    )
                    .with_hint("only hex digits `0-9`, `a-f`, `A-F` belong inside `\\u{...}`"));
                }
            }
        }

        if hex.is_empty() || hex.len() > 6 {
            return Err(Diagnostic::error(
                "E004",
                "unicode escape must contain 1 to 6 hex digits",
                self.span_from(esc_pos, esc_line, esc_col),
                &self.source.name,
            )
            .with_hint("example: `\\u{41}` for `'A'` or `\\u{1F525}` for a fire emoji"));
        }

        let code = u32::from_str_radix(&hex, 16).map_err(|_| {
            Diagnostic::error(
                "E004",
                format!("invalid unicode code point `\\u{{{hex}}}`"),
                self.span_from(esc_pos, esc_line, esc_col),
                &self.source.name,
            )
            .with_hint("make sure the code point is a valid Unicode scalar value")
        })?;

        char::from_u32(code).ok_or_else(|| {
            Diagnostic::error(
                "E004",
                format!("`\\u{{{hex}}}` is not a valid Unicode scalar value"),
                self.span_from(esc_pos, esc_line, esc_col),
                &self.source.name,
            )
            .with_hint("code points must be in `0x0..=0xD7FF` or `0xE000..=0x10FFFF`")
        })
    }

    fn read_number(&mut self, tokens: &mut Vec<Token>) -> Result<Token, Diagnostic> {
        let (start_pos, start_line, start_col) = self.cursor();

        if self.peek() == Some('0') {
            match self.peek_second() {
                Some('x' | 'X') => {
                    self.advance();
                    self.advance();
                    return self.read_radix_int(16, "hex", start_pos, start_line, start_col, tokens);
                }
                Some('b' | 'B') => {
                    self.advance();
                    self.advance();
                    return self.read_radix_int(
                        2,
                        "binary",
                        start_pos,
                        start_line,
                        start_col,
                        tokens,
                    );
                }
                _ => {}
            }
        }

        let mut buf = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() {
                buf.push(ch);
                self.advance();
            } else if ch == '_' {
                self.advance();
            } else {
                break;
            }
        }

        let mut is_float = false;

        // Only treat `.` as decimal point when followed by a digit so `0..10`,
        // `0..=10`, and `1.abs()` stay intact.
        if self.peek() == Some('.') && self.peek_second().map_or(false, |c| c.is_ascii_digit()) {
            is_float = true;
            buf.push('.');
            self.advance();
            while let Some(ch) = self.peek() {
                if ch.is_ascii_digit() {
                    buf.push(ch);
                    self.advance();
                } else if ch == '_' {
                    self.advance();
                } else {
                    break;
                }
            }
        }

        if matches!(self.peek(), Some('e' | 'E')) {
            is_float = true;
            buf.push(self.advance().unwrap_or('e'));
            if matches!(self.peek(), Some('+' | '-')) {
                buf.push(self.advance().unwrap_or('+'));
            }
            let mut exp_digits = 0usize;
            while let Some(ch) = self.peek() {
                if ch.is_ascii_digit() {
                    buf.push(ch);
                    exp_digits += 1;
                    self.advance();
                } else if ch == '_' {
                    self.advance();
                } else {
                    break;
                }
            }
            if exp_digits == 0 {
                return Err(Diagnostic::error(
                    "E007",
                    "invalid float exponent",
                    self.span_from(start_pos, start_line, start_col),
                    &self.source.name,
                )
                .with_hint("finish the exponent with digits, like `1e10` or `2.5e-3`"));
            }
        }

        let span = self.span_from(start_pos, start_line, start_col);
        if is_float {
            let val = buf.parse::<f64>().map_err(|_| {
                Diagnostic::error(
                    "E007",
                    format!("invalid float literal `{buf}`"),
                    span,
                    &self.source.name,
                )
                .with_hint("check the digits and exponent format (e.g. `3.14`, `2.5e-3`)")
            })?;
            Ok(Token::new(TokenKind::Float(val), span))
        } else {
            match buf.parse::<i64>() {
                Ok(val) => Ok(Token::new(TokenKind::Int(val), span)),
                Err(_)
                    if buf.parse::<u64>() == Ok(1u64 << 63)
                        && Self::can_fold_neg_i64_min(tokens, start_pos) =>
                {
                    let minus_tok = tokens.pop().expect("checked last token is Minus");
                    Ok(Token::new(
                        TokenKind::Int(i64::MIN),
                        minus_tok.span.merge(span),
                    ))
                }
                Err(_) => Err(Diagnostic::error(
                    "E006",
                    format!("integer literal `{buf}` overflows 64-bit signed int"),
                    span,
                    &self.source.name,
                )
                .with_hint(
                    "integers max out at `9_223_372_036_854_775_807` (min `-9_223_372_036_854_775_808`) — try a float instead",
                )),
            }
        }
    }

    fn can_fold_neg_i64_min(tokens: &[Token], num_start: usize) -> bool {
        let Some(last) = tokens.last() else {
            return false;
        };
        if last.kind != TokenKind::Minus || last.span.end != num_start {
            return false;
        }
        match tokens.len().checked_sub(2).and_then(|i| tokens.get(i)) {
            None => true,
            Some(prev) => !Self::can_end_expr(&prev.kind),
        }
    }

    fn can_end_expr(kind: &TokenKind) -> bool {
        matches!(
            kind,
            TokenKind::Int(_)
                | TokenKind::Float(_)
                | TokenKind::Str(_)
                | TokenKind::InterpEnd(_)
                | TokenKind::Ident(_)
                | TokenKind::Nocap
                | TokenKind::Cap
                | TokenKind::Ghost
                | TokenKind::Me
                | TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace
        )
    }

    fn read_radix_int(
        &mut self,
        radix: u32,
        label: &str,
        start_pos: usize,
        start_line: usize,
        start_col: usize,
        tokens: &mut Vec<Token>,
    ) -> Result<Token, Diagnostic> {
        let mut digits = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_digit(radix) {
                digits.push(ch);
                self.advance();
            } else if ch == '_' {
                self.advance();
            } else {
                break;
            }
        }

        if let Some(bad) = self.peek() {
            if bad.is_ascii_alphanumeric() || bad == '_' {
                while let Some(ch) = self.peek() {
                    if ch.is_ascii_alphanumeric() || ch == '_' {
                        self.advance();
                    } else {
                        break;
                    }
                }
                let hint = if radix == 16 {
                    "hex literals only vibe with `0-9`, `a-f`, and `A-F`"
                } else {
                    "binary literals only vibe with `0` and `1`"
                };
                return Err(Diagnostic::error(
                    "E005",
                    format!("invalid {label} digit `{bad}` in numeric literal"),
                    self.span_from(start_pos, start_line, start_col),
                    &self.source.name,
                )
                .with_hint(hint));
            }
        }

        let span = self.span_from(start_pos, start_line, start_col);
        if digits.is_empty() {
            let hint = if radix == 16 {
                "add hex digits after `0x`, like `0xFF`"
            } else {
                "add binary digits after `0b`, like `0b1010`"
            };
            return Err(Diagnostic::error(
                "E005",
                format!("empty {label} numeric literal"),
                span,
                &self.source.name,
            )
            .with_hint(hint));
        }

        match i64::from_str_radix(&digits, radix) {
            Ok(val) => Ok(Token::new(TokenKind::Int(val), span)),
            Err(_)
                if u64::from_str_radix(&digits, radix) == Ok(1u64 << 63)
                    && Self::can_fold_neg_i64_min(tokens, start_pos) =>
            {
                let minus_tok = tokens.pop().expect("checked last token is Minus");
                Ok(Token::new(
                    TokenKind::Int(i64::MIN),
                    minus_tok.span.merge(span),
                ))
            }
            Err(_) => Err(Diagnostic::error(
                "E006",
                format!("{label} integer literal overflows 64-bit signed int"),
                span,
                &self.source.name,
            )
            .with_hint("keep integer literals within signed 64-bit range")),
        }
    }

    fn read_ident(&mut self) -> Token {
        let (start_pos, start_line, start_col) = self.cursor();
        let mut word = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_alphanumeric() || ch == '_' {
                word.push(ch);
                self.advance();
            } else {
                break;
            }
        }
        let kind = TokenKind::lookup_keyword(&word).unwrap_or(TokenKind::Ident(word));
        Token::new(kind, self.span_from(start_pos, start_line, start_col))
    }

    fn read_punct_or_op(&mut self) -> Result<Token, Diagnostic> {
        let (start_pos, start_line, start_col) = self.cursor();
        let ch = self.advance().expect("caller checked peek() is Some");

        let kind = match ch {
            '(' => TokenKind::LParen,
            ')' => TokenKind::RParen,
            '[' => TokenKind::LBracket,
            ']' => TokenKind::RBracket,
            ',' => TokenKind::Comma,
            ':' => TokenKind::Colon,
            ';' => TokenKind::Semicolon,
            '.' => {
                if self.peek() == Some('.') {
                    self.advance();
                    if self.peek() == Some('.') {
                        self.advance();
                        TokenKind::DotDotDot
                    } else if self.peek() == Some('=') {
                        self.advance();
                        TokenKind::DotDotEq
                    } else {
                        TokenKind::DotDot
                    }
                } else {
                    TokenKind::Dot
                }
            }
            '?' => {
                if self.peek() == Some('.') {
                    self.advance();
                    TokenKind::QuestionDot
                } else if self.peek() == Some('?') {
                    self.advance();
                    TokenKind::QuestionQuestion
                } else {
                    TokenKind::Question
                }
            }
            '=' => {
                if self.peek() == Some('>') {
                    self.advance();
                    TokenKind::FatArrow
                } else if self.peek() == Some('=') {
                    self.advance();
                    TokenKind::EqEq
                } else {
                    TokenKind::Eq
                }
            }
            '-' => {
                if self.peek() == Some('>') {
                    self.advance();
                    TokenKind::ThinArrow
                } else if self.peek() == Some('=') {
                    self.advance();
                    TokenKind::MinusEq
                } else {
                    TokenKind::Minus
                }
            }
            '|' => {
                if self.peek() == Some('>') {
                    self.advance();
                    TokenKind::PipeGt
                } else if self.peek() == Some('|') {
                    self.advance();
                    TokenKind::PipePipe
                } else {
                    TokenKind::Pipe
                }
            }
            '&' => {
                if self.peek() == Some('&') {
                    self.advance();
                    TokenKind::AmpAmp
                } else {
                    return Err(Diagnostic::error(
                        "E008",
                        "unexpected `&`",
                        self.span_from(start_pos, start_line, start_col),
                        &self.source.name,
                    )
                    .with_hint("use `&&` or `and` for logical AND — solo `&` isn't a thing in cook"));
                }
            }
            '+' => {
                if self.peek() == Some('=') {
                    self.advance();
                    TokenKind::PlusEq
                } else {
                    TokenKind::Plus
                }
            }
            '*' => {
                if self.peek() == Some('=') {
                    self.advance();
                    TokenKind::StarEq
                } else {
                    TokenKind::Star
                }
            }
            '/' => {
                if self.peek() == Some('=') {
                    self.advance();
                    TokenKind::SlashEq
                } else {
                    TokenKind::Slash
                }
            }
            '%' => {
                if self.peek() == Some('=') {
                    self.advance();
                    TokenKind::PercentEq
                } else {
                    TokenKind::Percent
                }
            }
            '!' => {
                if self.peek() == Some('=') {
                    self.advance();
                    TokenKind::BangEq
                } else {
                    TokenKind::Bang
                }
            }
            '<' => {
                if self.peek() == Some('=') {
                    self.advance();
                    TokenKind::LtEq
                } else {
                    TokenKind::Lt
                }
            }
            '>' => {
                if self.peek() == Some('=') {
                    self.advance();
                    TokenKind::GtEq
                } else {
                    TokenKind::Gt
                }
            }
            other => {
                let hint = if other == '#' {
                    "use `//` for line comments instead of `#`"
                } else {
                    "remove this character or check for a typo — cook doesn't recognize it"
                };
                return Err(Diagnostic::error(
                    "E009",
                    format!("unexpected character `{other}`"),
                    self.span_from(start_pos, start_line, start_col),
                    &self.source.name,
                )
                .with_hint(hint));
            }
        };

        Ok(Token::new(
            kind,
            self.span_from(start_pos, start_line, start_col),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex(src: &str) -> Result<Vec<Token>, Diagnostic> {
        let sf = SourceFile::new("test.cook", src);
        tokenize(&sf)
    }

    fn kinds(src: &str) -> Vec<TokenKind> {
        lex(src)
            .expect("expected valid tokens")
            .into_iter()
            .map(|t| t.kind)
            .collect()
    }

    #[test]
    fn comments_and_nested_blocks() {
        let k = kinds("lowkey a = 1 // trailing\n/* outer /* inner */ still outer */ 2");
        assert_eq!(
            k,
            vec![
                TokenKind::Lowkey,
                TokenKind::Ident("a".into()),
                TokenKind::Eq,
                TokenKind::Int(1),
                TokenKind::Newline,
                TokenKind::Int(2),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn numbers_and_ranges() {
        let k = kinds("1_000_000 0xFF 0b1010 3.25 1e10 2.5e-3 0..10 1..=5 1.abs()");
        assert_eq!(
            k,
            vec![
                TokenKind::Int(1_000_000),
                TokenKind::Int(0xFF),
                TokenKind::Int(0b1010),
                TokenKind::Float(3.25),
                TokenKind::Float(1e10),
                TokenKind::Float(2.5e-3),
                TokenKind::Int(0),
                TokenKind::DotDot,
                TokenKind::Int(10),
                TokenKind::Int(1),
                TokenKind::DotDotEq,
                TokenKind::Int(5),
                TokenKind::Int(1),
                TokenKind::Dot,
                TokenKind::Ident("abs".into()),
                TokenKind::LParen,
                TokenKind::RParen,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn single_quoted_strings_no_interp() {
        let k = kinds(r#"'raw ${x} \n\t\r\\\'\"\0\u{1F525}'"#);
        assert_eq!(
            k,
            vec![
                TokenKind::Str("raw ${x} \n\t\r\\'\"\0\u{1F525}".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn double_and_triple_quoted_strings_plain() {
        let k = kinds(r#""""hello "world"
line 2""" "" """""""#);
        assert_eq!(
            k,
            vec![
                TokenKind::Str("hello \"world\"\nline 2".into()),
                TokenKind::Str("".into()),
                TokenKind::Str("".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn interpolated_strings_nested_and_escaped() {
        let k = kinds(r#""yo \${lit} ${{ a: 1, b: { c: 2 } }} and ${"in ${x}!"} end""#);
        assert_eq!(
            k,
            vec![
                TokenKind::InterpStart("yo ${lit} ".into()),
                TokenKind::LBrace,
                TokenKind::Ident("a".into()),
                TokenKind::Colon,
                TokenKind::Int(1),
                TokenKind::Comma,
                TokenKind::Ident("b".into()),
                TokenKind::Colon,
                TokenKind::LBrace,
                TokenKind::Ident("c".into()),
                TokenKind::Colon,
                TokenKind::Int(2),
                TokenKind::RBrace,
                TokenKind::RBrace,
                TokenKind::InterpMid(" and ".into()),
                TokenKind::InterpStart("in ".into()),
                TokenKind::Ident("x".into()),
                TokenKind::InterpEnd("!".into()),
                TokenKind::InterpEnd(" end".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn triple_quoted_interpolation() {
        let k = kinds("\"\"\"hi \"${a}\"\n${b}\"\"\"");
        assert_eq!(
            k,
            vec![
                TokenKind::InterpStart("hi \"".into()),
                TokenKind::Ident("a".into()),
                TokenKind::InterpMid("\"\n".into()),
                TokenKind::Ident("b".into()),
                TokenKind::InterpEnd("".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn dollar_without_brace_is_literal() {
        let k = kinds(r#""$foo $$ ${bar}""#);
        assert_eq!(
            k,
            vec![
                TokenKind::InterpStart("$foo $$ ".into()),
                TokenKind::Ident("bar".into()),
                TokenKind::InterpEnd("".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn all_operators_and_delimiters() {
        let k = kinds("... ..= .. . ?. ?? ? => -> |> || | && += -= *= /= %= == != <= >= + - * / % = ! < > ( ) { } [ ] , : ;");
        assert_eq!(
            k,
            vec![
                TokenKind::DotDotDot,
                TokenKind::DotDotEq,
                TokenKind::DotDot,
                TokenKind::Dot,
                TokenKind::QuestionDot,
                TokenKind::QuestionQuestion,
                TokenKind::Question,
                TokenKind::FatArrow,
                TokenKind::ThinArrow,
                TokenKind::PipeGt,
                TokenKind::PipePipe,
                TokenKind::Pipe,
                TokenKind::AmpAmp,
                TokenKind::PlusEq,
                TokenKind::MinusEq,
                TokenKind::StarEq,
                TokenKind::SlashEq,
                TokenKind::PercentEq,
                TokenKind::EqEq,
                TokenKind::BangEq,
                TokenKind::LtEq,
                TokenKind::GtEq,
                TokenKind::Plus,
                TokenKind::Minus,
                TokenKind::Star,
                TokenKind::Slash,
                TokenKind::Percent,
                TokenKind::Eq,
                TokenKind::Bang,
                TokenKind::Lt,
                TokenKind::Gt,
                TokenKind::LParen,
                TokenKind::RParen,
                TokenKind::LBrace,
                TokenKind::RBrace,
                TokenKind::LBracket,
                TokenKind::RBracket,
                TokenKind::Comma,
                TokenKind::Colon,
                TokenKind::Semicolon,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn unicode_idents_keywords_and_collapsed_newlines() {
        let k = kinds("cook café()\n\n\r\nyeet π");
        assert_eq!(
            k,
            vec![
                TokenKind::Cook,
                TokenKind::Ident("café".into()),
                TokenKind::LParen,
                TokenKind::RParen,
                TokenKind::Newline,
                TokenKind::Yeet,
                TokenKind::Ident("π".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn exact_spans_with_unicode() {
        let src = "lowkey café = 42\nyap";
        let sf = SourceFile::new("test.cook", src);
        let toks = tokenize(&sf).unwrap();
        assert_eq!(toks[0].span, Span::new(0, 6, 1, 1)); // lowkey
        assert_eq!(toks[1].span, Span::new(7, 12, 1, 8)); // café (5 bytes, 4 chars)
        assert_eq!(toks[2].span, Span::new(13, 14, 1, 13)); // =
        assert_eq!(toks[3].span, Span::new(15, 17, 1, 15)); // 42
        assert_eq!(toks[4].span, Span::new(17, 18, 1, 17)); // \n
        assert_eq!(toks[5].span, Span::new(18, 21, 2, 1)); // yap
        assert_eq!(toks[6].span, Span::new(21, 21, 2, 4)); // Eof
    }

    #[test]
    fn lexer_errors() {
        assert_eq!(lex("\"unterminated").unwrap_err().code, "E001");
        assert_eq!(lex("'unterminated").unwrap_err().code, "E001");
        assert_eq!(lex("\"\"\"unterminated").unwrap_err().code, "E001");
        assert_eq!(lex("\"hi ${name").unwrap_err().code, "E001");
        assert_eq!(lex("/* /* nested */").unwrap_err().code, "E002");
        assert_eq!(lex(r#""\q""#).unwrap_err().code, "E003");
        assert_eq!(lex(r#""\u{ZZ}""#).unwrap_err().code, "E004");
        assert_eq!(lex(r#""\u{}""#).unwrap_err().code, "E004");
        assert_eq!(lex(r#""\u{D800}""#).unwrap_err().code, "E004");
        assert_eq!(lex("0x").unwrap_err().code, "E005");
        assert_eq!(lex("0b102").unwrap_err().code, "E005");
        assert_eq!(lex("0x1g").unwrap_err().code, "E005");
        assert_eq!(lex("99999999999999999999999").unwrap_err().code, "E006");
        assert_eq!(lex("1e+").unwrap_err().code, "E007");
        assert_eq!(lex("a & b").unwrap_err().code, "E008");
        assert_eq!(lex("@").unwrap_err().code, "E009");
        assert_eq!(lex("# comment").unwrap_err().code, "E009");
    }

    #[test]
    fn i64_min_literal() {
        assert_eq!(
            kinds("-9223372036854775808"),
            vec![TokenKind::Int(i64::MIN), TokenKind::Eof]
        );
        assert_eq!(
            kinds("lowkey x = -9_223_372_036_854_775_808"),
            vec![
                TokenKind::Lowkey,
                TokenKind::Ident("x".into()),
                TokenKind::Eq,
                TokenKind::Int(i64::MIN),
                TokenKind::Eof,
            ]
        );
        assert_eq!(
            kinds("-0x8000000000000000"),
            vec![TokenKind::Int(i64::MIN), TokenKind::Eof]
        );
        assert_eq!(
            kinds("1 - -9223372036854775808"),
            vec![
                TokenKind::Int(1),
                TokenKind::Minus,
                TokenKind::Int(i64::MIN),
                TokenKind::Eof,
            ]
        );
        // Binary subtraction and positive overflow must still fail with E006.
        assert_eq!(lex("9223372036854775808").unwrap_err().code, "E006");
        assert_eq!(lex("-9223372036854775809").unwrap_err().code, "E006");
        assert_eq!(lex("1 - 9223372036854775808").unwrap_err().code, "E006");
        assert_eq!(lex("1-9223372036854775808").unwrap_err().code, "E006");
        assert_eq!(lex("a-9223372036854775808").unwrap_err().code, "E006");
        assert_eq!(lex("0x8000000000000000").unwrap_err().code, "E006");
    }
}
