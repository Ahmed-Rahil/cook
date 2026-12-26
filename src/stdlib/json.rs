use crate::value::{map_set, Value};
use std::collections::HashSet;

const MAX_DEPTH: usize = 512;

pub fn build_module() -> Value {
    Value::new_module(
        "json",
        vec![
            (
                "parse".to_string(),
                Value::new_native("json.parse", |_vm, args| {
                    if args.len() != 1 {
                        return Err(format!(
                            "json.parse expects 1 argument (str), got {}",
                            args.len()
                        ));
                    }
                    match &args[0] {
                        Value::Str(s) => parse_json(s),
                        other => Err(format!(
                            "json.parse expects a str, got `{}`",
                            other.type_name()
                        )),
                    }
                }),
            ),
            (
                "stringify".to_string(),
                Value::new_native("json.stringify", |_vm, args| {
                    if args.len() != 1 {
                        return Err(format!(
                            "json.stringify expects 1 argument, got {}",
                            args.len()
                        ));
                    }
                    stringify_json(&args[0], false).map(Value::Str)
                }),
            ),
            (
                "pretty".to_string(),
                Value::new_native("json.pretty", |_vm, args| {
                    if args.is_empty() || args.len() > 2 {
                        return Err(format!(
                            "json.pretty expects 1 or 2 arguments, got {}",
                            args.len()
                        ));
                    }
                    let indent = if args.len() == 2 {
                        match &args[1] {
                            Value::Ghost => Some("  ".to_string()),
                            Value::Int(n) => {
                                if *n < 0 {
                                    return Err(
                                        "json.pretty: indent must be non-negative".to_string()
                                    );
                                } else if *n == 0 {
                                    None
                                } else {
                                    Some(" ".repeat((*n as usize).min(64)))
                                }
                            }
                            Value::Str(s) => {
                                if s.is_empty() {
                                    None
                                } else {
                                    Some(s.clone())
                                }
                            }
                            other => {
                                return Err(format!(
                                    "json.pretty: indent must be an int or str, got `{}`",
                                    other.type_name()
                                ));
                            }
                        }
                    } else {
                        Some("  ".to_string())
                    };
                    stringify_json_with_indent(&args[0], indent.as_deref()).map(Value::Str)
                }),
            ),
        ],
    )
}

pub fn parse_json(input: &str) -> Result<Value, String> {
    let mut parser = Parser::new(input);
    parser.skip_ws();
    if parser.is_eof() {
        return Err(parser.err("unexpected end of JSON input"));
    }
    let value = parser.parse_value(0)?;
    parser.skip_ws();
    if !parser.is_eof() {
        let ch = parser.peek_char().unwrap();
        return Err(parser.err(&format!("unexpected trailing character '{ch}'")));
    }
    Ok(value)
}

pub fn stringify_json(value: &Value, pretty: bool) -> Result<String, String> {
    let indent = if pretty { Some("  ") } else { None };
    stringify_json_with_indent(value, indent)
}

fn stringify_json_with_indent(value: &Value, indent: Option<&str>) -> Result<String, String> {
    let mut out = String::new();
    let mut active = HashSet::new();
    write_value(value, indent, 0, &mut active, &mut out)?;
    Ok(out)
}

struct Parser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input,
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_char(&self) -> Option<char> {
        self.input[self.pos..].chars().next()
    }

    fn err(&self, msg: &str) -> String {
        let (line, col) = self.line_col();
        format!("invalid JSON at {line}:{col}: {msg}")
    }

    fn line_col(&self) -> (usize, usize) {
        let mut line = 1;
        let mut col = 1;
        for ch in self.input[..self.pos].chars() {
            if ch == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        (line, col)
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            match b {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return Err(self.err(&format!("maximum nesting depth ({MAX_DEPTH}) exceeded")));
        }
        self.skip_ws();
        let b = match self.peek() {
            Some(b) => b,
            None => return Err(self.err("unexpected end of JSON input")),
        };
        match b {
            b'{' => self.parse_object(depth + 1),
            b'[' => self.parse_array(depth + 1),
            b'"' => self.parse_string().map(Value::Str),
            b't' => self.parse_literal(b"true", Value::Bool(true)),
            b'f' => self.parse_literal(b"false", Value::Bool(false)),
            b'n' => self.parse_literal(b"null", Value::Ghost),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => {
                let ch = self.peek_char().unwrap();
                Err(self.err(&format!("unexpected character '{ch}'")))
            }
        }
    }

    fn parse_literal(&mut self, expected: &[u8], value: Value) -> Result<Value, String> {
        if self.bytes[self.pos..].starts_with(expected) {
            self.pos += expected.len();
            Ok(value)
        } else {
            let word = std::str::from_utf8(expected).unwrap_or("literal");
            Err(self.err(&format!("expected '{word}'")))
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<Value, String> {
        self.pos += 1; // consume '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Value::new_list(items));
        }
        loop {
            let val = self.parse_value(depth)?;
            items.push(val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some(b']') {
                        return Err(self.err("trailing comma in array"));
                    }
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Value::new_list(items));
                }
                Some(_) => {
                    let ch = self.peek_char().unwrap();
                    return Err(self.err(&format!("expected ',' or ']' in array, got '{ch}'")));
                }
                None => return Err(self.err("unterminated array")),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<Value, String> {
        self.pos += 1; // consume '{'
        self.skip_ws();
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Value::new_map(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return match self.peek_char() {
                    Some(ch) => Err(self.err(&format!("expected string key in object, got '{ch}'"))),
                    None => Err(self.err("unterminated object")),
                };
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return match self.peek_char() {
                    Some(ch) => Err(self.err(&format!("expected ':' after object key, got '{ch}'"))),
                    None => Err(self.err("unterminated object")),
                };
            }
            self.pos += 1; // consume ':'
            let val = self.parse_value(depth)?;
            map_set(&mut entries, key, val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some(b'}') {
                        return Err(self.err("trailing comma in object"));
                    }
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Value::new_map(entries));
                }
                Some(_) => {
                    let ch = self.peek_char().unwrap();
                    return Err(self.err(&format!("expected ',' or '}}' in object, got '{ch}'")));
                }
                None => return Err(self.err("unterminated object")),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.pos += 1; // consume opening '"'
        let mut out = String::new();
        let mut seg_start = self.pos;

        while let Some(&b) = self.bytes.get(self.pos) {
            match b {
                b'"' => {
                    out.push_str(&self.input[seg_start..self.pos]);
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    out.push_str(&self.input[seg_start..self.pos]);
                    self.pos += 1;
                    let esc = match self.peek() {
                        Some(e) => e,
                        None => return Err(self.err("unterminated escape sequence")),
                    };
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let ch = self.parse_unicode_escape()?;
                            out.push(ch);
                        }
                        _ => {
                            return Err(self.err(&format!(
                                "invalid escape sequence '\\{}'",
                                esc as char
                            )));
                        }
                    }
                    seg_start = self.pos;
                }
                0x00..=0x1F => {
                    return Err(self.err(&format!(
                        "unescaped control character 0x{b:02X} in string"
                    )));
                }
                _ => {
                    self.pos += 1;
                }
            }
        }

        Err(self.err("unterminated string"))
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err(self.err("incomplete \\uXXXX escape sequence"));
        }
        let mut val: u16 = 0;
        for _ in 0..4 {
            let b = self.bytes[self.pos];
            let digit = match b {
                b'0'..=b'9' => (b - b'0') as u16,
                b'a'..=b'f' => (b - b'a' + 10) as u16,
                b'A'..=b'F' => (b - b'A' + 10) as u16,
                _ => {
                    return Err(self.err(&format!(
                        "invalid hex digit '{}' in \\uXXXX escape",
                        b as char
                    )));
                }
            };
            val = (val << 4) | digit;
            self.pos += 1;
        }
        Ok(val)
    }

    fn parse_unicode_escape(&mut self) -> Result<char, String> {
        let first = self.parse_hex4()?;
        if (0xD800..=0xDBFF).contains(&first) {
            if self.pos + 2 > self.bytes.len()
                || self.bytes[self.pos] != b'\\'
                || self.bytes[self.pos + 1] != b'u'
            {
                return Err(self.err("unpaired high surrogate in string"));
            }
            self.pos += 2; // consume "\u"
            let second = self.parse_hex4()?;
            if !(0xDC00..=0xDFFF).contains(&second) {
                return Err(self.err("expected low surrogate after high surrogate"));
            }
            let code_point =
                0x10000 + ((((first - 0xD800) as u32) << 10) | ((second - 0xDC00) as u32));
            char::from_u32(code_point).ok_or_else(|| self.err("invalid Unicode surrogate pair"))
        } else if (0xDC00..=0xDFFF).contains(&first) {
            Err(self.err("unexpected lone low surrogate in string"))
        } else {
            char::from_u32(first as u32).ok_or_else(|| self.err("invalid Unicode code point"))
        }
    }

    fn parse_number(&mut self) -> Result<Value, String> {
        let start = self.pos;

        if self.peek() == Some(b'-') {
            self.pos += 1;
        }

        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
                if let Some(b'0'..=b'9') = self.peek() {
                    return Err(self.err("leading zeros are not allowed in JSON numbers"));
                }
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while let Some(b'0'..=b'9') = self.peek() {
                    self.pos += 1;
                }
            }
            _ => return Err(self.err("invalid number")),
        }

        let mut is_float = false;

        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            let frac_start = self.pos;
            while let Some(b'0'..=b'9') = self.peek() {
                self.pos += 1;
            }
            if self.pos == frac_start {
                return Err(self.err("expected digit after decimal point"));
            }
        }

        if let Some(b'e' | b'E') = self.peek() {
            is_float = true;
            self.pos += 1;
            if let Some(b'+' | b'-') = self.peek() {
                self.pos += 1;
            }
            let exp_start = self.pos;
            while let Some(b'0'..=b'9') = self.peek() {
                self.pos += 1;
            }
            if self.pos == exp_start {
                return Err(self.err("expected digit in exponent"));
            }
        }

        let slice = &self.input[start..self.pos];
        if !is_float {
            if let Ok(i) = slice.parse::<i64>() {
                return Ok(Value::Int(i));
            }
        }
        match slice.parse::<f64>() {
            Ok(f) if f.is_finite() => Ok(Value::Float(f)),
            _ => Err(self.err(&format!("number out of range: {slice}"))),
        }
    }
}

fn write_value(
    value: &Value,
    indent: Option<&str>,
    depth: usize,
    active: &mut HashSet<usize>,
    out: &mut String,
) -> Result<(), String> {
    match value {
        Value::Ghost => {
            out.push_str("null");
            Ok(())
        }
        Value::Bool(b) => {
            out.push_str(if *b { "true" } else { "false" });
            Ok(())
        }
        Value::Int(i) => {
            out.push_str(&i.to_string());
            Ok(())
        }
        Value::Float(f) => {
            if !f.is_finite() {
                return Err(format!("cannot serialize non-finite float `{f}` to JSON"));
            }
            out.push_str(&f.to_string());
            Ok(())
        }
        Value::Str(s) => {
            write_escaped_string(s, out);
            Ok(())
        }
        Value::List(list_rc) => {
            let ptr = std::rc::Rc::as_ptr(list_rc) as usize;
            if !active.insert(ptr) {
                return Err("cannot serialize circular list to JSON".to_string());
            }
            let res = (|| {
                let items = list_rc
                    .try_borrow()
                    .map_err(|_| "cannot borrow list during JSON serialization".to_string())?;
                out.push('[');
                if !items.is_empty() {
                    if let Some(ind) = indent {
                        out.push('\n');
                        for (i, item) in items.iter().enumerate() {
                            if i > 0 {
                                out.push_str(",\n");
                            }
                            write_indent(ind, depth + 1, out);
                            write_value(item, indent, depth + 1, active, out)?;
                        }
                        out.push('\n');
                        write_indent(ind, depth, out);
                    } else {
                        for (i, item) in items.iter().enumerate() {
                            if i > 0 {
                                out.push(',');
                            }
                            write_value(item, indent, depth + 1, active, out)?;
                        }
                    }
                }
                out.push(']');
                Ok(())
            })();
            active.remove(&ptr);
            res
        }
        Value::Map(map_rc) => {
            let ptr = std::rc::Rc::as_ptr(map_rc) as usize;
            if !active.insert(ptr) {
                return Err("cannot serialize circular map to JSON".to_string());
            }
            let res = (|| {
                let entries = map_rc
                    .try_borrow()
                    .map_err(|_| "cannot borrow map during JSON serialization".to_string())?;
                write_object(&entries, indent, depth, active, out)
            })();
            active.remove(&ptr);
            res
        }
        Value::Instance(inst_rc) => {
            let ptr = std::rc::Rc::as_ptr(inst_rc) as usize;
            if !active.insert(ptr) {
                return Err("cannot serialize circular instance to JSON".to_string());
            }
            let res = (|| {
                let inst = inst_rc
                    .try_borrow()
                    .map_err(|_| "cannot borrow instance during JSON serialization".to_string())?;
                write_object(&inst.fields, indent, depth, active, out)
            })();
            active.remove(&ptr);
            res
        }
        other => Err(format!(
            "cannot serialize value of type `{}` to JSON",
            other.type_name()
        )),
    }
}

fn write_object(
    entries: &[(String, Value)],
    indent: Option<&str>,
    depth: usize,
    active: &mut HashSet<usize>,
    out: &mut String,
) -> Result<(), String> {
    out.push('{');
    if !entries.is_empty() {
        if let Some(ind) = indent {
            out.push('\n');
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push_str(",\n");
                }
                write_indent(ind, depth + 1, out);
                write_escaped_string(k, out);
                out.push_str(": ");
                write_value(v, indent, depth + 1, active, out)?;
            }
            out.push('\n');
            write_indent(ind, depth, out);
        } else {
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_escaped_string(k, out);
                out.push(':');
                write_value(v, indent, depth + 1, active, out)?;
            }
        }
    }
    out.push('}');
    Ok(())
}

fn write_indent(indent: &str, depth: usize, out: &mut String) {
    for _ in 0..depth {
        out.push_str(indent);
    }
}

fn write_escaped_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{map_get, Blueprint, Instance};
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn parse_primitives_and_whitespace() {
        assert!(parse_json("  null \r\n\t").unwrap().equals(&Value::Ghost));
        assert!(parse_json("true").unwrap().equals(&Value::Bool(true)));
        assert!(parse_json("false").unwrap().equals(&Value::Bool(false)));
        assert!(parse_json("0").unwrap().equals(&Value::Int(0)));
        assert!(parse_json("-0").unwrap().equals(&Value::Int(0)));
        assert!(parse_json("42").unwrap().equals(&Value::Int(42)));
        assert!(parse_json("-12345").unwrap().equals(&Value::Int(-12345)));
        assert!(parse_json("3.14").unwrap().equals(&Value::Float(3.14)));
        assert!(parse_json("-0.5").unwrap().equals(&Value::Float(-0.5)));
        assert!(parse_json("1e3").unwrap().equals(&Value::Float(1000.0)));
        assert!(parse_json("1.5E+2").unwrap().equals(&Value::Float(150.0)));
        assert!(parse_json("2.5e-1").unwrap().equals(&Value::Float(0.25)));
    }

    #[test]
    fn parse_large_int_falls_back_to_float() {
        let val = parse_json("99999999999999999999999999").unwrap();
        match val {
            Value::Float(f) => assert!(f.is_finite()),
            other => panic!("expected float, got {other:?}"),
        }
    }

    #[test]
    fn parse_strings_escapes_and_surrogates() {
        assert_eq!(
            parse_json(r#""hello\n\t\r\b\f\"\\\/world""#)
                .unwrap()
                .display_str(),
            "hello\n\t\r\u{0008}\u{000C}\"\\/world"
        );
        // Basic multilingual plane \uXXXX
        assert_eq!(
            parse_json(r#""\u0041\u00e9\u4E2D""#).unwrap().display_str(),
            "Aé中"
        );
        // Surrogate pair: U+1F600 (😀) = \uD83D\uDE00
        assert_eq!(
            parse_json(r#""\uD83D\uDE00""#).unwrap().display_str(),
            "😀"
        );
        // Surrogate pair: U+1D11E (𝄞) = \uD834\uDD1E
        assert_eq!(
            parse_json(r#""\uD834\uDD1E""#).unwrap().display_str(),
            "𝄞"
        );
        // Direct UTF-8
        assert_eq!(parse_json("\"café 🔥\"").unwrap().display_str(), "café 🔥");
    }

    #[test]
    fn parse_arrays_and_objects() {
        let input = r#"{
            "name": "cook",
            "version": 1,
            "tags": ["fast", "zero-deps", {"nested": true}],
            "empty_obj": {},
            "empty_arr": [],
            "nothing": null
        }"#;
        let val = parse_json(input).unwrap();
        match val {
            Value::Map(m) => {
                let entries = m.borrow();
                assert!(map_get(&entries, "name")
                    .unwrap()
                    .equals(&Value::Str("cook".into())));
                assert!(map_get(&entries, "version")
                    .unwrap()
                    .equals(&Value::Int(1)));
                assert!(map_get(&entries, "nothing")
                    .unwrap()
                    .equals(&Value::Ghost));
                match map_get(&entries, "tags").unwrap() {
                    Value::List(l) => {
                        let items = l.borrow();
                        assert_eq!(items.len(), 3);
                        assert!(items[0].equals(&Value::Str("fast".into())));
                    }
                    other => panic!("expected list, got {other:?}"),
                }
            }
            other => panic!("expected map, got {other:?}"),
        }
    }

    #[test]
    fn parse_duplicate_keys_last_wins() {
        let val = parse_json(r#"{"a": 1, "a": 2}"#).unwrap();
        match val {
            Value::Map(m) => {
                let entries = m.borrow();
                assert_eq!(entries.len(), 1);
                assert!(map_get(&entries, "a").unwrap().equals(&Value::Int(2)));
            }
            _ => panic!("expected map"),
        }
    }

    #[test]
    fn parse_rejects_invalid_json() {
        let invalid = [
            "",
            "   ",
            "true false",
            "01",
            "-01",
            "-",
            "+1",
            "1.",
            "1e",
            "1e+",
            "1E-",
            "1e9999",
            "tru",
            "nul",
            "[1,]",
            "[,1]",
            "[1,,2]",
            "[1 2]",
            "[",
            r#"{"a":1,}"#,
            r#"{a:1}"#,
            r#"{"a" 1}"#,
            r#"{"a":}"#,
            "{",
            "\"unterminated",
            "\"bad\\xescape\"",
            "\"raw\nnewline\"",
            "\"raw\x00nul\"",
            r#""\u123""#,
            r#""\u123g""#,
            r#""\uD83D""#,
            r#""\uD83D\u0041""#,
            r#""\uDE00""#,
            "undefined",
            "NaN",
            "Infinity",
        ];
        for s in invalid {
            assert!(parse_json(s).is_err(), "expected error for input: {s:?}");
        }
    }

    #[test]
    fn parse_rejects_excessive_nesting() {
        let depth = MAX_DEPTH + 10;
        let input = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        assert!(parse_json(&input).is_err());
    }

    #[test]
    fn stringify_compact_and_pretty() {
        let val = Value::new_map(vec![
            ("a".into(), Value::Int(1)),
            (
                "b".into(),
                Value::new_list(vec![
                    Value::Bool(true),
                    Value::Bool(false),
                    Value::Ghost,
                    Value::Str("hi\n\"\\".into()),
                ]),
            ),
            ("c".into(), Value::new_map(vec![])),
            ("d".into(), Value::new_list(vec![])),
        ]);

        assert_eq!(
            stringify_json(&val, false).unwrap(),
            r#"{"a":1,"b":[true,false,null,"hi\n\"\\"],"c":{},"d":[]}"#
        );
        assert_eq!(
            stringify_json(&val, true).unwrap(),
            "{\n  \"a\": 1,\n  \"b\": [\n    true,\n    false,\n    null,\n    \"hi\\n\\\"\\\\\"\n  ],\n  \"c\": {},\n  \"d\": []\n}"
        );
    }

    #[test]
    fn stringify_control_chars() {
        let s = Value::Str("\u{0000}\u{0008}\u{000C}\u{001F}\n\r\t\"\\".into());
        assert_eq!(
            stringify_json(&s, false).unwrap(),
            r#""\u0000\b\f\u001f\n\r\t\"\\""#
        );
    }

    #[test]
    fn stringify_instance() {
        let bp = Rc::new(Blueprint {
            name: "User".into(),
            fields: vec!["name".into(), "aura".into()],
            parent: None,
            methods: Rc::new(RefCell::new(vec![])),
            static_methods: Rc::new(RefCell::new(vec![])),
        });
        let inst = Value::Instance(Rc::new(RefCell::new(Instance {
            blueprint: bp,
            fields: vec![
                ("name".into(), Value::Str("Ada".into())),
                ("aura".into(), Value::Int(999)),
            ],
        })));
        assert_eq!(
            stringify_json(&inst, false).unwrap(),
            r#"{"name":"Ada","aura":999}"#
        );
    }

    #[test]
    fn stringify_errors_on_non_serializable_and_cycles() {
        assert!(stringify_json(&Value::Float(f64::NAN), false).is_err());
        assert!(stringify_json(&Value::Float(f64::INFINITY), false).is_err());
        assert!(stringify_json(&Value::Float(f64::NEG_INFINITY), false).is_err());
        assert!(stringify_json(
            &Value::Range {
                start: 0,
                end: 5,
                inclusive: false
            },
            false
        )
        .is_err());
        assert!(stringify_json(&build_module(), false).is_err());

        // Circular list
        let cyclic_list = Rc::new(RefCell::new(vec![]));
        cyclic_list
            .borrow_mut()
            .push(Value::List(Rc::clone(&cyclic_list)));
        assert!(stringify_json(&Value::List(cyclic_list), false).is_err());

        // Circular map
        let cyclic_map = Rc::new(RefCell::new(vec![]));
        cyclic_map
            .borrow_mut()
            .push(("self".into(), Value::Map(Rc::clone(&cyclic_map))));
        assert!(stringify_json(&Value::Map(cyclic_map), false).is_err());
    }

    #[test]
    fn roundtrip_complex() {
        let src = r#"{"unicode":"hello \u00e9 \uD83D\uDE80","nums":[0,-1,42,3.14,1e5],"ok":true,"no":false,"nil":null}"#;
        let parsed = parse_json(src).unwrap();
        let dumped = stringify_json(&parsed, false).unwrap();
        let reparsed = parse_json(&dumped).unwrap();
        assert!(parsed.equals(&reparsed));
    }

    #[test]
    fn module_exports_present() {
        let module = build_module();
        match module {
            Value::Module { name, exports } => {
                assert_eq!(name, "json");
                let ex = exports.borrow();
                assert!(map_get(&ex, "parse").is_some());
                assert!(map_get(&ex, "stringify").is_some());
                assert!(map_get(&ex, "pretty").is_some());
            }
            _ => panic!("expected module"),
        }
    }
}
