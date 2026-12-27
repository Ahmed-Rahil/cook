use crate::span::{SourceFile, Span};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub span: Span,
    pub file: String,
    pub hint: Option<String>,
    pub stack: Vec<String>,
}

impl Diagnostic {
    pub fn error(code: &'static str, message: impl Into<String>, span: Span, file: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Error,
            message: message.into(),
            span,
            file: file.into(),
            hint: None,
            stack: Vec::new(),
        }
    }

    pub fn warning(code: &'static str, message: impl Into<String>, span: Span, file: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Warning,
            message: message.into(),
            span,
            file: file.into(),
            hint: None,
            stack: Vec::new(),
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn with_stack(mut self, stack: Vec<String>) -> Self {
        self.stack = stack;
        self
    }

    /// Render a crisp Rust/Gleam-grade diagnostic with 30% Gen-Z spice.
    pub fn render(&self, source: Option<&SourceFile>, color: bool) -> String {
        let (red, yellow, cyan, dim, bold, reset) = if color {
            ("\x1b[1;31m", "\x1b[1;33m", "\x1b[36m", "\x1b[2m", "\x1b[1m", "\x1b[0m")
        } else {
            ("", "", "", "", "", "")
        };

        let (label_color, label) = match self.severity {
            Severity::Error => (red, "cooked"),
            Severity::Warning => (yellow, "sus"),
        };

        let mut out = String::new();
        out.push_str(&format!(
            "{label_color}{label}[{}]{reset}: {bold}{}{reset}\n",
            self.code, self.message
        ));

        let line = self.span.line.max(1);
        let col = self.span.col.max(1);
        out.push_str(&format!(
            "  {cyan}-->{reset} {}:{}:{}\n",
            self.file, line, col
        ));

        if let Some(sf) = source {
            let text = sf.line_text(line);
            if !text.is_empty() || line <= sf.line_count() {
                let gutter = line.to_string().len().max(2);
                out.push_str(&format!("  {dim}{:>width$} |{reset}\n", "", width = gutter));
                out.push_str(&format!(
                    "  {cyan}{:>width$} |{reset} {}\n",
                    line,
                    text,
                    width = gutter
                ));
                let caret_offset = col.saturating_sub(1);
                let span_len = if self.span.end > self.span.start {
                    let approx = self.span.end - self.span.start;
                    let max_len = text.chars().count().saturating_sub(caret_offset).max(1);
                    approx.min(max_len).max(1)
                } else {
                    1
                };
                out.push_str(&format!(
                    "  {dim}{:>width$} |{reset} {}{}{}{}\n",
                    "",
                    " ".repeat(caret_offset),
                    label_color,
                    "^".repeat(span_len),
                    reset,
                    width = gutter
                ));
            }
        }

        if let Some(ref hint) = self.hint {
            out.push_str(&format!("  {cyan}try:{reset} {}\n", hint));
        }

        if !self.stack.is_empty() {
            out.push_str(&format!("  {dim}cook trace:{reset}\n"));
            if self.stack.len() > 24 {
                for frame in &self.stack[..15] {
                    out.push_str(&format!("    {dim}at{reset} {}\n", frame));
                }
                let hidden = self.stack.len() - 20;
                out.push_str(&format!("    {dim}... ({hidden} more frame(s) hidden) ...{reset}\n"));
                for frame in &self.stack[self.stack.len() - 5..] {
                    out.push_str(&format!("    {dim}at{reset} {}\n", frame));
                }
            } else {
                for frame in &self.stack {
                    out.push_str(&format!("    {dim}at{reset} {}\n", frame));
                }
            }
        }

        out
    }

    pub fn render_plain(&self, source: Option<&SourceFile>) -> String {
        self.render(source, false)
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.render_plain(None))
    }
}

impl std::error::Error for Diagnostic {}

/// Levenshtein edit distance for helpful "did you mean?" hints.
pub fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let m = a.len();
    let n = b.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0; n + 1];
    for i in 1..=m {
        curr[0] = i;
        for j in 1..=n {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            curr[j] = (prev[j] + 1)
                .min(curr[j - 1] + 1)
                .min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

/// Find the closest identifier candidate within a sensible edit distance.
pub fn suggest_similar<'a>(target: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let max_dist = match target.len() {
        0..=2 => 1,
        3..=5 => 2,
        _ => 3,
    };
    let mut best: Option<(&'a str, usize)> = None;
    for cand in candidates {
        if cand == target {
            continue;
        }
        let d = levenshtein(target, cand);
        if d <= max_dist && best.map_or(true, |(_, bd)| d < bd) {
            best = Some((cand, d));
        }
    }
    best.map(|(s, _)| s)
}

/// Whether stderr likely supports ANSI colors.
pub fn supports_color() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        false
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if std::env::var_os("NO_COLOR").is_some() {
            return false;
        }
        std::env::var("TERM").map(|t| t != "dumb").unwrap_or(false)
    }
}
