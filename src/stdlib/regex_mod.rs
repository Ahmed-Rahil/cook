use crate::value::Value;

const MAX_STEPS: usize = 2_000_000;

/// Build the `regex` standard library module for `cook`.
pub fn build_module() -> Value {
    Value::new_module(
        "regex",
        vec![
            (
                "is_match".to_string(),
                Value::new_native("regex.is_match", |_vm, args| {
                    check_arity(&args, 2, "is_match")?;
                    let pattern = expect_str_arg(&args, 0, "is_match", "pattern")?;
                    let text = expect_str_arg(&args, 1, "is_match", "text")?;
                    let re = Regex::compile(&pattern)?;
                    Ok(Value::Bool(re.is_match(&text)?))
                }),
            ),
            (
                "find".to_string(),
                Value::new_native("regex.find", |_vm, args| {
                    check_arity(&args, 2, "find")?;
                    let pattern = expect_str_arg(&args, 0, "find", "pattern")?;
                    let text = expect_str_arg(&args, 1, "find", "text")?;
                    let re = Regex::compile(&pattern)?;
                    match re.find(&text)? {
                        Some(m) => Ok(Value::Str(m.to_string())),
                        None => Ok(Value::Ghost),
                    }
                }),
            ),
            (
                "find_all".to_string(),
                Value::new_native("regex.find_all", |_vm, args| {
                    check_arity(&args, 2, "find_all")?;
                    let pattern = expect_str_arg(&args, 0, "find_all", "pattern")?;
                    let text = expect_str_arg(&args, 1, "find_all", "text")?;
                    let re = Regex::compile(&pattern)?;
                    let matches = re.find_all(&text)?;
                    Ok(Value::new_list(
                        matches.into_iter().map(|m| Value::Str(m.to_string())).collect(),
                    ))
                }),
            ),
            (
                "replace".to_string(),
                Value::new_native("regex.replace", |_vm, args| {
                    check_arity(&args, 3, "replace")?;
                    let pattern = expect_str_arg(&args, 0, "replace", "pattern")?;
                    let text = expect_str_arg(&args, 1, "replace", "text")?;
                    let replacement = expect_str_arg(&args, 2, "replace", "replacement")?;
                    let re = Regex::compile(&pattern)?;
                    Ok(Value::Str(re.replace(&text, &replacement)?))
                }),
            ),
            (
                "replace_all".to_string(),
                Value::new_native("regex.replace_all", |_vm, args| {
                    check_arity(&args, 3, "replace_all")?;
                    let pattern = expect_str_arg(&args, 0, "replace_all", "pattern")?;
                    let text = expect_str_arg(&args, 1, "replace_all", "text")?;
                    let replacement = expect_str_arg(&args, 2, "replace_all", "replacement")?;
                    let re = Regex::compile(&pattern)?;
                    Ok(Value::Str(re.replace_all(&text, &replacement)?))
                }),
            ),
            (
                "split".to_string(),
                Value::new_native("regex.split", |_vm, args| {
                    check_arity(&args, 2, "split")?;
                    let pattern = expect_str_arg(&args, 0, "split", "pattern")?;
                    let text = expect_str_arg(&args, 1, "split", "text")?;
                    let re = Regex::compile(&pattern)?;
                    let parts = re.split(&text)?;
                    Ok(Value::new_list(
                        parts.into_iter().map(|p| Value::Str(p.to_string())).collect(),
                    ))
                }),
            ),
            (
                "captures".to_string(),
                Value::new_native("regex.captures", |_vm, args| {
                    check_arity(&args, 2, "captures")?;
                    let pattern = expect_str_arg(&args, 0, "captures", "pattern")?;
                    let text = expect_str_arg(&args, 1, "captures", "text")?;
                    let re = Regex::compile(&pattern)?;
                    match re.captures(&text)? {
                        Some(groups) => Ok(Value::new_list(
                            groups
                                .into_iter()
                                .map(|g| match g {
                                    Some(s) => Value::Str(s.to_string()),
                                    None => Value::Ghost,
                                })
                                .collect(),
                        )),
                        None => Ok(Value::Ghost),
                    }
                }),
            ),
        ],
    )
}

fn check_arity(args: &[Value], expected: usize, fn_name: &str) -> Result<(), String> {
    if args.len() != expected {
        return Err(format!(
            "regex.{fn_name}: expected {expected} argument(s), got {}",
            args.len()
        ));
    }
    Ok(())
}

fn expect_str_arg(args: &[Value], idx: usize, fn_name: &str, arg_name: &str) -> Result<String, String> {
    match args.get(idx) {
        Some(Value::Str(s)) => Ok(s.clone()),
        Some(other) => Err(format!(
            "regex.{fn_name}: expected string for `{arg_name}`, got {}",
            other.type_name()
        )),
        None => Err(format!("regex.{fn_name}: missing argument `{arg_name}`")),
    }
}

#[derive(Debug, Clone)]
enum Node {
    Alt(Vec<Node>),
    Seq(Vec<Node>),
    Group {
        group_idx: Option<usize>,
        inner: Box<Node>,
    },
    Repeat {
        atom: Box<Node>,
        min: usize,
        max: Option<usize>,
        lazy: bool,
    },
    StartAnchor,
    EndAnchor,
    Any,
    Literal(char),
    Class(CharClass),
}

#[derive(Debug, Clone, Copy)]
enum Shorthand {
    Digit,
    NonDigit,
    Word,
    NonWord,
    Space,
    NonSpace,
}

impl Shorthand {
    fn matches(self, c: char) -> bool {
        match self {
            Shorthand::Digit => c.is_ascii_digit(),
            Shorthand::NonDigit => !c.is_ascii_digit(),
            Shorthand::Word => c.is_ascii_alphanumeric() || c == '_',
            Shorthand::NonWord => !(c.is_ascii_alphanumeric() || c == '_'),
            Shorthand::Space => c.is_whitespace(),
            Shorthand::NonSpace => !c.is_whitespace(),
        }
    }
}

#[derive(Debug, Clone)]
enum ClassItem {
    Single(char),
    Range(char, char),
    Shorthand(Shorthand),
}

impl ClassItem {
    fn matches(&self, c: char) -> bool {
        match self {
            ClassItem::Single(ch) => c == *ch,
            ClassItem::Range(lo, hi) => c >= *lo && c <= *hi,
            ClassItem::Shorthand(s) => s.matches(c),
        }
    }
}

#[derive(Debug, Clone)]
enum CharClass {
    Shorthand(Shorthand),
    Bracket {
        negated: bool,
        items: Vec<ClassItem>,
    },
}

impl CharClass {
    fn matches(&self, c: char) -> bool {
        match self {
            CharClass::Shorthand(s) => s.matches(c),
            CharClass::Bracket { negated, items } => {
                let matched = items.iter().any(|item| item.matches(c));
                if *negated { !matched } else { matched }
            }
        }
    }
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    num_groups: usize,
}

impl Parser {
    fn new(pattern: &str) -> Self {
        Self {
            chars: pattern.chars().collect(),
            pos: 0,
            num_groups: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn parse(mut self) -> Result<(Node, usize), String> {
        let root = self.parse_alt()?;
        if let Some(ch) = self.peek() {
            return Err(format!("regex syntax error: unexpected '{ch}' at position {}", self.pos));
        }
        Ok((root, self.num_groups))
    }

    fn parse_alt(&mut self) -> Result<Node, String> {
        let mut branches = vec![self.parse_seq()?];
        while self.peek() == Some('|') {
            self.bump();
            branches.push(self.parse_seq()?);
        }
        if branches.len() == 1 {
            Ok(branches.pop().unwrap())
        } else {
            Ok(Node::Alt(branches))
        }
    }

    fn parse_seq(&mut self) -> Result<Node, String> {
        let mut nodes = Vec::new();
        while let Some(ch) = self.peek() {
            if ch == '|' || ch == ')' {
                break;
            }
            nodes.push(self.parse_piece()?);
        }
        match nodes.len() {
            0 => Ok(Node::Seq(Vec::new())),
            1 => Ok(nodes.pop().unwrap()),
            _ => Ok(Node::Seq(nodes)),
        }
    }

    fn parse_piece(&mut self) -> Result<Node, String> {
        let atom = self.parse_atom()?;
        if let Some((min, max)) = self.try_parse_quantifier()? {
            if matches!(atom, Node::StartAnchor | Node::EndAnchor) {
                return Err("regex syntax error: cannot quantify anchor".to_string());
            }
            let lazy = if self.peek() == Some('?') {
                self.bump();
                true
            } else {
                false
            };
            Ok(Node::Repeat {
                atom: Box::new(atom),
                min,
                max,
                lazy,
            })
        } else {
            Ok(atom)
        }
    }

    fn try_parse_quantifier(&mut self) -> Result<Option<(usize, Option<usize>)>, String> {
        match self.peek() {
            Some('*') => {
                self.bump();
                Ok(Some((0, None)))
            }
            Some('+') => {
                self.bump();
                Ok(Some((1, None)))
            }
            Some('?') => {
                self.bump();
                Ok(Some((0, Some(1))))
            }
            Some('{') => self.try_parse_brace_quantifier(),
            _ => Ok(None),
        }
    }

    fn try_parse_brace_quantifier(&mut self) -> Result<Option<(usize, Option<usize>)>, String> {
        let start = self.pos;
        self.bump(); // consume '{'

        let min_str = self.read_digits();
        if min_str.is_empty() {
            self.pos = start;
            return Ok(None);
        }

        let min = match min_str.parse::<usize>() {
            Ok(n) => n,
            Err(_) => {
                return Err(format!("regex syntax error: quantifier bound overflow '{min_str}'"));
            }
        };

        let max = match self.peek() {
            Some('}') => {
                self.bump();
                Some(min)
            }
            Some(',') => {
                self.bump();
                let max_str = self.read_digits();
                if self.peek() != Some('}') {
                    self.pos = start;
                    return Ok(None);
                }
                self.bump(); // consume '}'
                if max_str.is_empty() {
                    None
                } else {
                    let m = match max_str.parse::<usize>() {
                        Ok(n) => n,
                        Err(_) => {
                            return Err(format!(
                                "regex syntax error: quantifier bound overflow '{max_str}'"
                            ));
                        }
                    };
                    if m < min {
                        return Err(format!(
                            "regex syntax error: quantifier min ({min}) greater than max ({m})"
                        ));
                    }
                    Some(m)
                }
            }
            _ => {
                self.pos = start;
                return Ok(None);
            }
        };

        Ok(Some((min, max)))
    }

    fn read_digits(&mut self) -> String {
        let mut s = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() {
                s.push(ch);
                self.bump();
            } else {
                break;
            }
        }
        s
    }

    fn parse_atom(&mut self) -> Result<Node, String> {
        let ch = match self.bump() {
            Some(c) => c,
            None => return Err("regex syntax error: unexpected end of pattern".to_string()),
        };

        match ch {
            '^' => Ok(Node::StartAnchor),
            '$' => Ok(Node::EndAnchor),
            '.' => Ok(Node::Any),
            '*' | '+' | '?' => Err(format!("regex syntax error: nothing to repeat before '{ch}'")),
            '(' => {
                let group_idx = if self.peek() == Some('?') && self.peek_at(1) == Some(':') {
                    self.bump();
                    self.bump();
                    None
                } else {
                    self.num_groups += 1;
                    Some(self.num_groups)
                };
                let inner = self.parse_alt()?;
                if self.bump() != Some(')') {
                    return Err("regex syntax error: unclosed '('".to_string());
                }
                Ok(Node::Group {
                    group_idx,
                    inner: Box::new(inner),
                })
            }
            '[' => self.parse_bracket_class(),
            '\\' => self.parse_escape_node(),
            other => Ok(Node::Literal(other)),
        }
    }

    fn parse_escape_node(&mut self) -> Result<Node, String> {
        let esc = match self.bump() {
            Some(c) => c,
            None => return Err("regex syntax error: trailing backslash".to_string()),
        };
        match esc {
            'd' => Ok(Node::Class(CharClass::Shorthand(Shorthand::Digit))),
            'D' => Ok(Node::Class(CharClass::Shorthand(Shorthand::NonDigit))),
            'w' => Ok(Node::Class(CharClass::Shorthand(Shorthand::Word))),
            'W' => Ok(Node::Class(CharClass::Shorthand(Shorthand::NonWord))),
            's' => Ok(Node::Class(CharClass::Shorthand(Shorthand::Space))),
            'S' => Ok(Node::Class(CharClass::Shorthand(Shorthand::NonSpace))),
            'n' => Ok(Node::Literal('\n')),
            'r' => Ok(Node::Literal('\r')),
            't' => Ok(Node::Literal('\t')),
            '0' => Ok(Node::Literal('\0')),
            other => Ok(Node::Literal(other)),
        }
    }

    fn parse_bracket_class(&mut self) -> Result<Node, String> {
        let negated = if self.peek() == Some('^') {
            self.bump();
            true
        } else {
            false
        };

        let mut items = Vec::new();
        let mut first = true;

        while let Some(ch) = self.peek() {
            if ch == ']' && !first {
                self.bump();
                return Ok(Node::Class(CharClass::Bracket { negated, items }));
            }
            first = false;

            let start_item = self.parse_class_atom()?;
            if let ClassItem::Single(lo) = start_item {
                if self.peek() == Some('-') && self.peek_at(1).is_some_and(|c| c != ']') {
                    self.bump(); // consume '-'
                    let end_item = self.parse_class_atom()?;
                    match end_item {
                        ClassItem::Single(hi) => {
                            if lo > hi {
                                return Err(format!(
                                    "regex syntax error: invalid character range '{lo}-{hi}'"
                                ));
                            }
                            items.push(ClassItem::Range(lo, hi));
                        }
                        ClassItem::Shorthand(sh) => {
                            items.push(ClassItem::Single(lo));
                            items.push(ClassItem::Single('-'));
                            items.push(ClassItem::Shorthand(sh));
                        }
                        ClassItem::Range(_, _) => unreachable!(),
                    }
                } else {
                    items.push(ClassItem::Single(lo));
                }
            } else {
                items.push(start_item);
            }
        }

        Err("regex syntax error: unclosed '['".to_string())
    }

    fn parse_class_atom(&mut self) -> Result<ClassItem, String> {
        let ch = match self.bump() {
            Some(c) => c,
            None => return Err("regex syntax error: unclosed '['".to_string()),
        };
        if ch == '\\' {
            let esc = match self.bump() {
                Some(c) => c,
                None => return Err("regex syntax error: trailing backslash in '['".to_string()),
            };
            match esc {
                'd' => Ok(ClassItem::Shorthand(Shorthand::Digit)),
                'D' => Ok(ClassItem::Shorthand(Shorthand::NonDigit)),
                'w' => Ok(ClassItem::Shorthand(Shorthand::Word)),
                'W' => Ok(ClassItem::Shorthand(Shorthand::NonWord)),
                's' => Ok(ClassItem::Shorthand(Shorthand::Space)),
                'S' => Ok(ClassItem::Shorthand(Shorthand::NonSpace)),
                'n' => Ok(ClassItem::Single('\n')),
                'r' => Ok(ClassItem::Single('\r')),
                't' => Ok(ClassItem::Single('\t')),
                '0' => Ok(ClassItem::Single('\0')),
                other => Ok(ClassItem::Single(other)),
            }
        } else {
            Ok(ClassItem::Single(ch))
        }
    }
}

#[derive(Clone, Copy)]
enum Cont<'a> {
    Done,
    Seq {
        nodes: &'a [Node],
        idx: usize,
        next: &'a Cont<'a>,
    },
    SetGroupEnd {
        group_idx: usize,
        start: usize,
        next: &'a Cont<'a>,
    },
    RepeatAfter {
        atom: &'a Node,
        min: usize,
        max: Option<usize>,
        lazy: bool,
        count: usize,
        last_pos: Option<usize>,
        next: &'a Cont<'a>,
    },
}

#[derive(Debug, Clone)]
struct MatchSpans {
    /// Span 0 is the full match; spans 1..=num_groups are capture groups.
    groups: Vec<Option<(usize, usize)>>,
}

impl MatchSpans {
    fn full(&self) -> (usize, usize) {
        self.groups[0].expect("full match span missing")
    }
}

struct Regex {
    root: Node,
    num_groups: usize,
}

impl Regex {
    fn compile(pattern: &str) -> Result<Self, String> {
        let (root, num_groups) = Parser::new(pattern).parse()?;
        Ok(Self { root, num_groups })
    }

    fn is_match(&self, text: &str) -> Result<bool, String> {
        let (chars, _) = chars_and_byte_offsets(text);
        Ok(self.find_from(&chars, 0)?.is_some())
    }

    fn find<'a>(&self, text: &'a str) -> Result<Option<&'a str>, String> {
        let (chars, offsets) = chars_and_byte_offsets(text);
        Ok(self.find_from(&chars, 0)?.map(|m| {
            let (s, e) = m.full();
            &text[offsets[s]..offsets[e]]
        }))
    }

    fn find_all<'a>(&self, text: &'a str) -> Result<Vec<&'a str>, String> {
        let (chars, offsets) = chars_and_byte_offsets(text);
        let mut results = Vec::new();
        let mut search_pos = 0;

        while let Some(m) = self.find_from(&chars, search_pos)? {
            let (s, e) = m.full();
            results.push(&text[offsets[s]..offsets[e]]);
            if s == e {
                if e >= chars.len() {
                    break;
                }
                search_pos = e + 1;
            } else {
                search_pos = e;
            }
        }

        Ok(results)
    }

    fn captures<'a>(&self, text: &'a str) -> Result<Option<Vec<Option<&'a str>>>, String> {
        let (chars, offsets) = chars_and_byte_offsets(text);
        Ok(self.find_from(&chars, 0)?.map(|m| {
            m.groups
                .into_iter()
                .map(|span| span.map(|(s, e)| &text[offsets[s]..offsets[e]]))
                .collect()
        }))
    }

    fn replace(&self, text: &str, replacement: &str) -> Result<String, String> {
        let (chars, offsets) = chars_and_byte_offsets(text);
        let Some(m) = self.find_from(&chars, 0)? else {
            return Ok(text.to_string());
        };
        let (s, e) = m.full();
        let mut out = String::with_capacity(text.len() + replacement.len());
        out.push_str(&text[..offsets[s]]);
        expand_replacement(replacement, text, &offsets, &m.groups, &mut out);
        out.push_str(&text[offsets[e]..]);
        Ok(out)
    }

    fn replace_all(&self, text: &str, replacement: &str) -> Result<String, String> {
        let (chars, offsets) = chars_and_byte_offsets(text);
        let mut out = String::with_capacity(text.len());
        let mut last_end = 0;
        let mut search_pos = 0;

        while let Some(m) = self.find_from(&chars, search_pos)? {
            let (s, e) = m.full();
            out.push_str(&text[offsets[last_end]..offsets[s]]);
            expand_replacement(replacement, text, &offsets, &m.groups, &mut out);

            if s == e {
                if e >= chars.len() {
                    last_end = e;
                    break;
                }
                // Advance past one character without losing it in the output.
                out.push(chars[e]);
                last_end = e + 1;
                search_pos = e + 1;
            } else {
                last_end = e;
                search_pos = e;
            }
        }

        out.push_str(&text[offsets[last_end]..]);
        Ok(out)
    }

    fn split<'a>(&self, text: &'a str) -> Result<Vec<&'a str>, String> {
        let (chars, offsets) = chars_and_byte_offsets(text);
        let mut parts = Vec::new();
        let mut last_end = 0;
        let mut search_pos = 0;

        while let Some(m) = self.find_from(&chars, search_pos)? {
            let (s, e) = m.full();
            parts.push(&text[offsets[last_end]..offsets[s]]);
            last_end = e;
            if s == e {
                if e >= chars.len() {
                    break;
                }
                search_pos = e + 1;
            } else {
                search_pos = e;
            }
        }

        parts.push(&text[offsets[last_end]..]);
        Ok(parts)
    }

    fn find_from(&self, chars: &[char], search_pos: usize) -> Result<Option<MatchSpans>, String> {
        let mut caps = vec![None; self.num_groups + 1];
        let mut steps = 0usize;

        for start in search_pos..=chars.len() {
            caps.fill(None);
            if let Some(end) = match_node(chars, start, &self.root, &Cont::Done, &mut caps, &mut steps)? {
                caps[0] = Some((start, end));
                return Ok(Some(MatchSpans { groups: caps }));
            }
        }

        Ok(None)
    }
}

fn chars_and_byte_offsets(text: &str) -> (Vec<char>, Vec<usize>) {
    let mut chars = Vec::new();
    let mut offsets = Vec::new();
    for (byte_idx, ch) in text.char_indices() {
        offsets.push(byte_idx);
        chars.push(ch);
    }
    offsets.push(text.len());
    (chars, offsets)
}

fn expand_replacement(
    replacement: &str,
    text: &str,
    offsets: &[usize],
    groups: &[Option<(usize, usize)>],
    out: &mut String,
) {
    let bytes = replacement.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            if next == b'$' {
                out.push('$');
                i += 2;
                continue;
            }
            if next == b'{' {
                let mut j = i + 2;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > i + 2 && j < bytes.len() && bytes[j] == b'}' {
                    if let Ok(idx) = replacement[i + 2..j].parse::<usize>() {
                        if idx < groups.len() {
                            if let Some((s, e)) = groups[idx] {
                                out.push_str(&text[offsets[s]..offsets[e]]);
                            }
                            i = j + 1;
                            continue;
                        }
                    }
                }
            } else if next.is_ascii_digit() {
                let mut j = i + 1;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if let Ok(idx) = replacement[i + 1..j].parse::<usize>() {
                    if idx < groups.len() {
                        if let Some((s, e)) = groups[idx] {
                            out.push_str(&text[offsets[s]..offsets[e]]);
                        }
                        i = j;
                        continue;
                    }
                }
            }
        }
        let ch = replacement[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
}

fn step_budget(steps: &mut usize) -> Result<(), String> {
    *steps += 1;
    if *steps > MAX_STEPS {
        Err("regex execution limit exceeded (possible catastrophic backtracking)".to_string())
    } else {
        Ok(())
    }
}

fn match_cont(
    chars: &[char],
    pos: usize,
    cont: &Cont<'_>,
    caps: &mut [Option<(usize, usize)>],
    steps: &mut usize,
) -> Result<Option<usize>, String> {
    step_budget(steps)?;
    match cont {
        Cont::Done => Ok(Some(pos)),
        Cont::Seq { nodes, idx, next } => {
            if *idx >= nodes.len() {
                match_cont(chars, pos, next, caps, steps)
            } else {
                let rest = Cont::Seq {
                    nodes,
                    idx: idx + 1,
                    next,
                };
                match_node(chars, pos, &nodes[*idx], &rest, caps, steps)
            }
        }
        Cont::SetGroupEnd {
            group_idx,
            start,
            next,
        } => {
            let prev = caps[*group_idx];
            caps[*group_idx] = Some((*start, pos));
            match match_cont(chars, pos, next, caps, steps)? {
                Some(end) => Ok(Some(end)),
                None => {
                    caps[*group_idx] = prev;
                    Ok(None)
                }
            }
        }
        Cont::RepeatAfter {
            atom,
            min,
            max,
            lazy,
            count,
            last_pos,
            next,
        } => match_repeat(
            chars,
            pos,
            atom,
            *min,
            *max,
            *lazy,
            *count,
            *last_pos,
            next,
            caps,
            steps,
        ),
    }
}

fn match_node(
    chars: &[char],
    pos: usize,
    node: &Node,
    next: &Cont<'_>,
    caps: &mut [Option<(usize, usize)>],
    steps: &mut usize,
) -> Result<Option<usize>, String> {
    step_budget(steps)?;
    match node {
        Node::StartAnchor => {
            if pos == 0 {
                match_cont(chars, pos, next, caps, steps)
            } else {
                Ok(None)
            }
        }
        Node::EndAnchor => {
            if pos == chars.len() {
                match_cont(chars, pos, next, caps, steps)
            } else {
                Ok(None)
            }
        }
        Node::Any => match chars.get(pos) {
            Some(&c) if c != '\n' => match_cont(chars, pos + 1, next, caps, steps),
            _ => Ok(None),
        },
        Node::Literal(expected) => match chars.get(pos) {
            Some(actual) if actual == expected => match_cont(chars, pos + 1, next, caps, steps),
            _ => Ok(None),
        },
        Node::Class(class) => match chars.get(pos) {
            Some(&c) if class.matches(c) => match_cont(chars, pos + 1, next, caps, steps),
            _ => Ok(None),
        },
        Node::Seq(nodes) => {
            let seq_cont = Cont::Seq {
                nodes,
                idx: 0,
                next,
            };
            match_cont(chars, pos, &seq_cont, caps, steps)
        }
        Node::Alt(branches) => {
            let saved = caps.to_vec();
            for branch in branches {
                if let Some(end) = match_node(chars, pos, branch, next, caps, steps)? {
                    return Ok(Some(end));
                }
                caps.copy_from_slice(&saved);
            }
            Ok(None)
        }
        Node::Group { group_idx, inner } => match group_idx {
            Some(g) => {
                let set_end = Cont::SetGroupEnd {
                    group_idx: *g,
                    start: pos,
                    next,
                };
                let saved = caps.to_vec();
                match match_node(chars, pos, inner, &set_end, caps, steps)? {
                    Some(end) => Ok(Some(end)),
                    None => {
                        caps.copy_from_slice(&saved);
                        Ok(None)
                    }
                }
            }
            None => match_node(chars, pos, inner, next, caps, steps),
        },
        Node::Repeat {
            atom,
            min,
            max,
            lazy,
        } => match_repeat(chars, pos, atom, *min, *max, *lazy, 0, None, next, caps, steps),
    }
}

#[allow(clippy::too_many_arguments)]
fn match_repeat(
    chars: &[char],
    pos: usize,
    atom: &Node,
    min: usize,
    max: Option<usize>,
    lazy: bool,
    count: usize,
    last_pos: Option<usize>,
    next: &Cont<'_>,
    caps: &mut [Option<(usize, usize)>],
    steps: &mut usize,
) -> Result<Option<usize>, String> {
    if count >= min {
        let can_repeat = max.map_or(true, |m| count < m) && last_pos != Some(pos);
        if lazy {
            let saved = caps.to_vec();
            if let Some(end) = match_cont(chars, pos, next, caps, steps)? {
                return Ok(Some(end));
            }
            caps.copy_from_slice(&saved);
            if can_repeat {
                let after = Cont::RepeatAfter {
                    atom,
                    min,
                    max,
                    lazy,
                    count: count + 1,
                    last_pos: Some(pos),
                    next,
                };
                match_node(chars, pos, atom, &after, caps, steps)
            } else {
                Ok(None)
            }
        } else {
            if can_repeat {
                let saved = caps.to_vec();
                let after = Cont::RepeatAfter {
                    atom,
                    min,
                    max,
                    lazy,
                    count: count + 1,
                    last_pos: Some(pos),
                    next,
                };
                if let Some(end) = match_node(chars, pos, atom, &after, caps, steps)? {
                    return Ok(Some(end));
                }
                caps.copy_from_slice(&saved);
            }
            match_cont(chars, pos, next, caps, steps)
        }
    } else {
        let after = Cont::RepeatAfter {
            atom,
            min,
            max,
            lazy,
            count: count + 1,
            last_pos: Some(pos),
            next,
        };
        match_node(chars, pos, atom, &after, caps, steps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compile(p: &str) -> Regex {
        Regex::compile(p).expect("pattern should compile")
    }

    #[test]
    fn literal_and_wildcard() {
        let re = compile("h.llo");
        assert!(re.is_match("hello").unwrap());
        assert!(re.is_match("hallo").unwrap());
        assert!(re.is_match("say hello!").unwrap());
        assert!(!re.is_match("h\nllo").unwrap());
        assert!(!re.is_match("hllo").unwrap());
        assert_eq!(re.find("xxhillo yy").unwrap(), Some("hillo"));
        assert_eq!(re.find("nope").unwrap(), None);
    }

    #[test]
    fn anchors() {
        assert!(compile("^abc$").is_match("abc").unwrap());
        assert!(!compile("^abc$").is_match("abcd").unwrap());
        assert!(!compile("^abc$").is_match("zabc").unwrap());
        assert!(compile("^$").is_match("").unwrap());
        assert!(!compile("^$").is_match("a").unwrap());
        assert_eq!(compile("^a").find_all("aba").unwrap(), vec!["a"]);
        assert_eq!(compile("a$").find_all("aba").unwrap(), vec!["a"]);
        assert!(compile("^(foo|bar)$").is_match("bar").unwrap());
        assert!(!compile("^(foo|bar)$").is_match("foobar").unwrap());
    }

    #[test]
    fn quantifiers_greedy_and_lazy() {
        assert_eq!(compile("a+").find("baaaac").unwrap(), Some("aaaa"));
        assert_eq!(compile("a+?").find("baaaac").unwrap(), Some("a"));
        assert_eq!(compile("a*").find("aaa").unwrap(), Some("aaa"));
        assert_eq!(compile("a*?").find("aaa").unwrap(), Some(""));
        assert_eq!(compile("a*?b").find("aaab").unwrap(), Some("aaab"));
        assert_eq!(compile("<.*>").find("<a><b>").unwrap(), Some("<a><b>"));
        assert_eq!(compile("<.*?>").find("<a><b>").unwrap(), Some("<a>"));
        assert_eq!(compile("<.+?>").find("<a><b>").unwrap(), Some("<a>"));
        assert_eq!(compile("colou?r").find("color").unwrap(), Some("color"));
        assert_eq!(compile("colou?r").find("colour").unwrap(), Some("colour"));
        assert_eq!(compile("colou??r").find("colour").unwrap(), Some("colour"));
        assert_eq!(compile("a??").find("a").unwrap(), Some(""));
    }

    #[test]
    fn brace_quantifiers() {
        assert_eq!(compile("a{3}").find("aaaaa").unwrap(), Some("aaa"));
        assert_eq!(compile("a{3}").find("aa").unwrap(), None);
        assert_eq!(compile("a{2,}").find("a").unwrap(), None);
        assert_eq!(compile("a{2,}").find("aaaa").unwrap(), Some("aaaa"));
        assert_eq!(compile("a{2,4}").find("aaaaa").unwrap(), Some("aaaa"));
        assert_eq!(compile("a{2,4}?").find("aaaaa").unwrap(), Some("aa"));
        assert_eq!(compile("a{0}").find("aaa").unwrap(), Some(""));
        assert_eq!(compile("a{2,2}").find("aaa").unwrap(), Some("aa"));
        // Non-quantifier brace stays literal
        assert!(compile("a{foo}").is_match("a{foo}").unwrap());
        assert!(compile("a{1,2").is_match("a{1,2").unwrap());
        // Invalid range errors
        assert!(Regex::compile("a{4,2}").is_err());
    }

    #[test]
    fn character_classes_and_escapes() {
        assert_eq!(compile("[abc]+").find("zzcabzz").unwrap(), Some("cab"));
        assert_eq!(compile("[a-z]+").find("123hello456").unwrap(), Some("hello"));
        assert_eq!(compile("[^0-9]+").find("123abc456").unwrap(), Some("abc"));
        assert_eq!(compile(r"\d+").find("id=4209!").unwrap(), Some("4209"));
        assert_eq!(compile(r"\D+").find("123abc456").unwrap(), Some("abc"));
        assert_eq!(compile(r"\w+").find("--hello_9--").unwrap(), Some("hello_9"));
        assert_eq!(compile(r"\W+").find("abc !? def").unwrap(), Some(" !? "));
        assert_eq!(compile(r"\s+").find("a \t\nb").unwrap(), Some(" \t\n"));
        assert_eq!(compile(r"\S+").find("  cook!  ").unwrap(), Some("cook!"));
        assert_eq!(compile(r"\.\*\+\?\(\)").find(".*+?()").unwrap(), Some(".*+?()"));
        assert_eq!(compile(r"[]a]+").find("b]a]c").unwrap(), Some("]a]"));
        assert_eq!(compile(r"[a-]+").find("x-a-y").unwrap(), Some("-a-"));
        assert_eq!(compile(r"[\d_]+").find("x12_3y").unwrap(), Some("12_3"));
        assert_eq!(compile(r"[^\s,]+").find(" ,foo, bar").unwrap(), Some("foo"));
        assert_eq!(compile(r"a\nb\tc").find("a\nb\tc").unwrap(), Some("a\nb\tc"));
        assert!(Regex::compile("[z-a]").is_err());
        assert!(Regex::compile("[abc").is_err());
        assert!(Regex::compile(r"abc\").is_err());
    }

    #[test]
    fn grouping_alternation_and_backtracking() {
        assert_eq!(compile("(a|ab)c").find("abc").unwrap(), Some("abc"));
        assert_eq!(compile("(a+)+b").find("aaab").unwrap(), Some("aaab"));
        assert_eq!(compile("(a+)a").find("aaaa").unwrap(), Some("aaaa"));
        assert_eq!(compile("cat|dog").find_all("cat and dog and cat").unwrap(), vec!["cat", "dog", "cat"]);
        assert_eq!(compile("(?:foo|bar)+").find("barfoobaz").unwrap(), Some("barfoo"));
        assert_eq!(
            compile("(\\w+)-(\\d+)").captures("item-42").unwrap(),
            Some(vec![Some("item-42"), Some("item"), Some("42")])
        );
        // Matches Rust regex / Python re / PCRE semantics: prior iteration captures persist.
        assert_eq!(
            compile("((a)|(b))+").captures("ab").unwrap(),
            Some(vec![Some("ab"), Some("b"), Some("a"), Some("b")])
        );
        assert_eq!(
            compile("(a|b)+a").captures("aba").unwrap(),
            Some(vec![Some("aba"), Some("b")])
        );
        assert_eq!(compile("(a)|(b)").captures("b").unwrap(), Some(vec![Some("b"), None, Some("b")]));
        assert_eq!(compile("(a)").captures("z").unwrap(), None);
        assert_eq!(
            compile("(\\d{4})-(\\d{2})-(\\d{2})").captures("today is 2026-12-26!").unwrap(),
            Some(vec![Some("2026-12-26"), Some("2026"), Some("12"), Some("26")])
        );
        assert_eq!(compile("(?:foo)(\\d+)").captures("foo99").unwrap(), Some(vec![Some("foo99"), Some("99")]));
        assert!(Regex::compile("(abc").is_err());
        assert!(Regex::compile("abc)").is_err());
    }

    #[test]
    fn find_all_replace_and_split() {
        let digits = compile(r"\d+");
        assert_eq!(digits.find_all("a1 b22 c333").unwrap(), vec!["1", "22", "333"]);
        assert_eq!(digits.find_all("none").unwrap(), Vec::<&str>::new());
        assert_eq!(digits.replace("a1 b22", "#").unwrap(), "a# b22");
        assert_eq!(digits.replace_all("a1 b22", "#").unwrap(), "a# b#");
        assert_eq!(digits.replace("abc", "#").unwrap(), "abc");
        assert_eq!(digits.replace_all("abc", "#").unwrap(), "abc");

        let swap = compile(r"(\w+)\s+(\w+)");
        assert_eq!(swap.replace("hello world", "$2 $1").unwrap(), "world hello");
        assert_eq!(swap.replace_all("a b, c d", "$2:$1").unwrap(), "b:a, d:c");
        assert_eq!(compile(r"\d+").replace("val=7", "[$0]").unwrap(), "val=[7]");
        assert_eq!(compile(r"\d+").replace("val=7", "$$5").unwrap(), "val=$5");
        assert_eq!(compile(r"(\d+)").replace("n=7", "${1}0").unwrap(), "n=70");
        assert_eq!(compile(r"\d+").replace("price 10", "$20").unwrap(), "price $20");

        assert_eq!(compile(r"\s*,\s*").split("a, b ,c,d").unwrap(), vec!["a", "b", "c", "d"]);
        assert_eq!(compile(",").split(",a,").unwrap(), vec!["", "a", ""]);
        assert_eq!(compile(",").split("abc").unwrap(), vec!["abc"]);
    }

    #[test]
    fn zero_length_match_protection() {
        assert_eq!(compile("a*").find_all("ba").unwrap(), vec!["", "a", ""]);
        assert_eq!(compile("a*").find_all("").unwrap(), vec![""]);
        assert_eq!(compile("").find_all("ab").unwrap(), vec!["", "", ""]);
        assert_eq!(compile("a*").replace_all("ba", "X").unwrap(), "XbXX");
        assert_eq!(compile("^").replace_all("hi", ">").unwrap(), ">hi");
        assert_eq!(compile("$").replace_all("hi", "!").unwrap(), "hi!");
        assert_eq!(compile("").split("abc").unwrap(), vec!["", "a", "b", "c", ""]);
        assert_eq!(compile("^").find_all("abc").unwrap(), vec![""]);
        assert_eq!(compile("$").find_all("abc").unwrap(), vec![""]);
        assert_eq!(compile("(a*)*").find("aa").unwrap(), Some("aa"));
        assert_eq!(compile("(a*)*").find("").unwrap(), Some(""));
        assert_eq!(compile("(a?){2,5}").find("b").unwrap(), Some(""));
        assert_eq!(compile("()+").find_all("x").unwrap(), vec!["", ""]);
    }

    #[test]
    fn unicode_safety() {
        let re = compile("café|🚀+");
        assert_eq!(re.find("hi café!").unwrap(), Some("café"));
        assert_eq!(re.find_all("a🚀🚀b🚀c").unwrap(), vec!["🚀🚀", "🚀"]);
        assert_eq!(re.replace_all("café 🚀", "X").unwrap(), "X X");
        assert_eq!(compile(".").find_all("é🚀").unwrap(), vec!["é", "🚀"]);
        assert_eq!(compile("").split("é🚀").unwrap(), vec!["", "é", "🚀", ""]);
    }

    #[test]
    fn module_exports_and_value_api() {
        let module = build_module();
        let exports = match module {
            Value::Module { ref name, ref exports } => {
                assert_eq!(name, "regex");
                exports.borrow().clone()
            }
            _ => panic!("expected Value::Module"),
        };

        let names: Vec<&str> = exports.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "is_match",
                "find",
                "find_all",
                "replace",
                "replace_all",
                "split",
                "captures",
            ]
        );
    }

    #[test]
    fn syntax_errors_and_catastrophic_backtracking_guard() {
        assert!(Regex::compile("*abc").is_err());
        assert!(Regex::compile("+abc").is_err());
        assert!(Regex::compile("?abc").is_err());
        assert!(Regex::compile("^*").is_err());
        assert!(Regex::compile("$+").is_err());
        assert!(Regex::compile("a{5,2}").is_err());
        assert!(Regex::compile("(a|b").is_err());
        assert!(Regex::compile("a|b)").is_err());
        // Must terminate quickly via step budget rather than hanging.
        let evil = compile("(a+)+b");
        let res = evil.is_match(&"a".repeat(30));
        assert!(res.is_err());
    }
}
