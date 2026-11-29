// SPDX-License-Identifier: MPL-2.0
//! Pure deterministic data/parsing VM intrinsics:
//! `std.text`, `std.bytes`, `std.path`, `std.json` (RFC 8785 canonical key order),
//! `std.regex` (bounded linear-time Thompson NFA, zero-ReDoS),
//! `std.collections`, and `std.codec`.

use std::collections::BTreeMap;

use super::{
    StdError, StdVal, cmp_to_i128, expect_bool, expect_int, expect_record, expect_str, rec_bool,
    rec_int, rec_str,
};

const MAX_PATH_DEPTH: i128 = 32;
const DEFAULT_JSON_MAX_DEPTH: usize = 32;
const DEFAULT_JSON_MAX_BYTES: usize = 1_048_576;
const DEFAULT_REGEX_MAX_STATES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Endian {
    Big,
    Little,
}

fn parse_endian(val: Option<&StdVal>, ctx: &str) -> Result<Endian, StdError> {
    match val {
        Some(StdVal::Str(s)) => match s.as_str() {
            "BigEndian" => Ok(Endian::Big),
            "LittleEndian" => Ok(Endian::Little),
            other => Err(StdError::Trap(format!("{ctx}: unknown Endian `{other}`"))),
        },
        Some(StdVal::Enum { tag, .. }) => match tag {
            0 => Ok(Endian::Big),
            1 => Ok(Endian::Little),
            other => Err(StdError::Trap(format!("{ctx}: unknown Endian tag {other}"))),
        },
        Some(StdVal::Int(n)) => match n {
            0 => Ok(Endian::Big),
            1 => Ok(Endian::Little),
            other => Err(StdError::Trap(format!(
                "{ctx}: unknown Endian index {other}"
            ))),
        },
        other => Err(StdError::Trap(format!(
            "{ctx}: expected Endian, got {other:?}"
        ))),
    }
}

fn norm_form_rank_val(val: Option<&StdVal>, ctx: &str) -> Result<i128, StdError> {
    match val {
        Some(StdVal::Str(s)) => match s.as_str() {
            "Nfc" => Ok(0),
            "AsciiLower" => Ok(1),
            "TrimmedNfc" => Ok(2),
            other => Err(StdError::Trap(format!("{ctx}: unknown NormForm `{other}`"))),
        },
        Some(StdVal::Enum { tag, .. }) if *tag <= 2 => Ok(i128::from(*tag)),
        Some(StdVal::Int(n)) if (0..=2).contains(n) => Ok(*n),
        other => Err(StdError::Trap(format!(
            "{ctx}: expected NormForm, got {other:?}"
        ))),
    }
}

fn order_policy_rank_val(val: Option<&StdVal>, ctx: &str) -> Result<i128, StdError> {
    match val {
        Some(StdVal::Str(s)) => match s.as_str() {
            "InsertionOrder" => Ok(0),
            "SortedKeyOrder" => Ok(1),
            "RingFifoOrder" => Ok(2),
            other => Err(StdError::Trap(format!(
                "{ctx}: unknown OrderPolicy `{other}`"
            ))),
        },
        Some(StdVal::Enum { tag, .. }) if *tag <= 2 => Ok(i128::from(*tag)),
        Some(StdVal::Int(n)) if (0..=2).contains(n) => Ok(*n),
        other => Err(StdError::Trap(format!(
            "{ctx}: expected OrderPolicy, got {other:?}"
        ))),
    }
}

fn is_safe_path_segment(segment: &str) -> bool {
    if segment.is_empty() || segment == "." || segment == ".." {
        return false;
    }
    !segment
        .bytes()
        .any(|b| b == b'/' || b == b'\\' || b == b'\0' || b == b':')
}

fn normalize_relative_path(raw: &str, ctx: &str) -> Result<(String, i128), StdError> {
    if raw.is_empty() {
        return Err(StdError::Trap(format!("{ctx}: empty path")));
    }
    if raw.bytes().any(|b| b == b'\0' || b == b'\\') {
        return Err(StdError::Trap(format!(
            "{ctx}: forbidden null byte or backslash in path"
        )));
    }
    if raw.starts_with('/') {
        return Err(StdError::Trap(format!(
            "{ctx}: absolute path `{raw}` not allowed"
        )));
    }
    let bytes = raw.as_bytes();
    if bytes.len() >= 2 && bytes.get(1) == Some(&b':') {
        return Err(StdError::Trap(format!(
            "{ctx}: drive-prefixed path `{raw}` not allowed"
        )));
    }

    let mut segments: Vec<&str> = Vec::new();
    for seg in raw.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err(StdError::Trap(format!(
                "{ctx}: path traversal segment `..` forbidden"
            )));
        }
        if !is_safe_path_segment(seg) {
            return Err(StdError::Trap(format!(
                "{ctx}: unsafe path segment `{seg}`"
            )));
        }
        segments.push(seg);
    }

    let depth = i128::try_from(segments.len()).unwrap_or(i128::MAX);
    if depth > MAX_PATH_DEPTH {
        return Err(StdError::Trap(format!(
            "{ctx}: path depth {depth} exceeds max {MAX_PATH_DEPTH}"
        )));
    }
    Ok((segments.join("/"), depth))
}

// ---- RFC 8785 Canonical JSON Parser & Serializer (zero external deps, panic-free) ----

#[derive(Debug, Clone, PartialEq, Eq)]
enum JsonVal {
    Null,
    Bool(bool),
    Number(String),
    Str(String),
    Array(Vec<JsonVal>),
    Object(Vec<(String, JsonVal)>),
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    max_depth: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str, max_depth: usize) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
            max_depth,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_root(&mut self) -> Result<JsonVal, StdError> {
        self.skip_ws();
        let val = self.parse_value(0)?;
        self.skip_ws();
        if self.pos != self.bytes.len() {
            return Err(StdError::Trap(format!(
                "std.json: trailing content at byte {}",
                self.pos
            )));
        }
        Ok(val)
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonVal, StdError> {
        if depth > self.max_depth {
            return Err(StdError::Trap(format!(
                "std.json: nesting depth {depth} exceeds max {}",
                self.max_depth
            )));
        }
        self.skip_ws();
        let Some(b) = self.peek() else {
            return Err(StdError::Trap("std.json: unexpected end of input".to_string()));
        };
        match b {
            b'n' => {
                self.expect_literal(b"null")?;
                Ok(JsonVal::Null)
            }
            b't' => {
                self.expect_literal(b"true")?;
                Ok(JsonVal::Bool(true))
            }
            b'f' => {
                self.expect_literal(b"false")?;
                Ok(JsonVal::Bool(false))
            }
            b'"' => Ok(JsonVal::Str(self.parse_string()?)),
            b'[' => self.parse_array(depth + 1),
            b'{' => self.parse_object(depth + 1),
            b'-' | b'0'..=b'9' => Ok(JsonVal::Number(self.parse_number()?)),
            _ => Err(StdError::Trap(format!(
                "std.json: unexpected byte 0x{b:02x} at offset {}",
                self.pos
            ))),
        }
    }

    fn expect_literal(&mut self, lit: &[u8]) -> Result<(), StdError> {
        let end = self
            .pos
            .checked_add(lit.len())
            .ok_or_else(|| StdError::Trap("std.json: literal offset overflow".to_string()))?;
        if self.bytes.get(self.pos..end) == Some(lit) {
            self.pos = end;
            Ok(())
        } else {
            Err(StdError::Trap(format!(
                "std.json: syntax error at offset {}",
                self.pos
            )))
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, StdError> {
        let mut acc: u16 = 0;
        for _ in 0..4 {
            let Some(b) = self.bump() else {
                return Err(StdError::Trap("std.json: truncated \\u escape".to_string()));
            };
            let digit = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => {
                    return Err(StdError::Trap(format!(
                        "std.json: invalid hex digit in \\u escape at offset {}",
                        self.pos
                    )));
                }
            };
            acc = (acc << 4) | digit;
        }
        Ok(acc)
    }

    fn parse_string(&mut self) -> Result<String, StdError> {
        if self.bump() != Some(b'"') {
            return Err(StdError::Trap("std.json: expected opening quote".to_string()));
        }
        let mut out = String::new();
        loop {
            let Some(b) = self.bump() else {
                return Err(StdError::Trap("std.json: unterminated string".to_string()));
            };
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let Some(esc) = self.bump() else {
                        return Err(StdError::Trap("std.json: unterminated escape".to_string()));
                    };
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
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.bump() != Some(b'\\') || self.bump() != Some(b'u') {
                                    return Err(StdError::Trap(
                                        "std.json: unpaired high surrogate".to_string(),
                                    ));
                                }
                                let low = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err(StdError::Trap(
                                        "std.json: invalid low surrogate".to_string(),
                                    ));
                                }
                                let combined = 0x1_0000
                                    + ((u32::from(code) - 0xD800) << 10)
                                    + (u32::from(low) - 0xDC00);
                                let ch = char::from_u32(combined).ok_or_else(|| {
                                    StdError::Trap("std.json: invalid unicode scalar".to_string())
                                })?;
                                out.push(ch);
                            } else if (0xDC00..=0xDFFF).contains(&code) {
                                return Err(StdError::Trap(
                                    "std.json: unpaired low surrogate".to_string(),
                                ));
                            } else {
                                let ch = char::from_u32(u32::from(code)).ok_or_else(|| {
                                    StdError::Trap("std.json: invalid unicode scalar".to_string())
                                })?;
                                out.push(ch);
                            }
                        }
                        _ => {
                            return Err(StdError::Trap(format!(
                                "std.json: invalid escape \\{}",
                                char::from(esc)
                            )));
                        }
                    }
                }
                0x00..=0x1F => {
                    return Err(StdError::Trap(format!(
                        "std.json: unescaped control character 0x{b:02x}"
                    )));
                }
                _ => {
                    // Reconstruct UTF-8 scalar cleanly from valid input `&str`.
                    let start = self.pos - 1;
                    let rest = self.bytes.get(start..).ok_or_else(|| {
                        StdError::Trap("std.json: unexpected string EOF".to_string())
                    })?;
                    let s = std::str::from_utf8(rest).map_err(|_| {
                        StdError::Trap("std.json: invalid UTF-8 in string".to_string())
                    })?;
                    let Some(ch) = s.chars().next() else {
                        return Err(StdError::Trap("std.json: unexpected string EOF".to_string()));
                    };
                    self.pos = start + ch.len_utf8();
                    out.push(ch);
                }
            }
        }
    }

    fn parse_number(&mut self) -> Result<String, StdError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => {
                self.pos += 1;
            }
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => {
                return Err(StdError::Trap(format!(
                    "std.json: invalid number at offset {start}"
                )));
            }
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(StdError::Trap(format!(
                    "std.json: expected digit after decimal point at offset {}",
                    self.pos
                )));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(StdError::Trap(format!(
                    "std.json: expected exponent digit at offset {}",
                    self.pos
                )));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let slice = self.bytes.get(start..self.pos).ok_or_else(|| {
            StdError::Trap("std.json: number slice out of bounds".to_string())
        })?;
        let text = std::str::from_utf8(slice)
            .map_err(|_| StdError::Trap("std.json: invalid UTF-8 in number".to_string()))?;
        if text == "-0" {
            Ok("0".to_string())
        } else {
            Ok(text.to_string())
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonVal, StdError> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b']') => return Ok(JsonVal::Array(items)),
                _ => {
                    return Err(StdError::Trap(format!(
                        "std.json: expected ',' or ']' at offset {}",
                        self.pos
                    )));
                }
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonVal, StdError> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Object(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(StdError::Trap(format!(
                    "std.json: expected object key string at offset {}",
                    self.pos
                )));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.bump() != Some(b':') {
                return Err(StdError::Trap(format!(
                    "std.json: expected ':' after key at offset {}",
                    self.pos
                )));
            }
            let val = self.parse_value(depth)?;
            entries.push((key, val));
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b'}') => {
                    // RFC 8785 §3.2.3: sort object keys by UTF-16 code unit order.
                    entries.sort_by(|(a, _), (b, _)| a.encode_utf16().cmp(b.encode_utf16()));
                    return Ok(JsonVal::Object(entries));
                }
                _ => {
                    return Err(StdError::Trap(format!(
                        "std.json: expected ',' or '}}' at offset {}",
                        self.pos
                    )));
                }
            }
        }
    }
}

fn write_canonical_json_str(s: &str, out: &mut String) {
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
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn write_canonical_json(val: &JsonVal, out: &mut String) {
    match val {
        JsonVal::Null => out.push_str("null"),
        JsonVal::Bool(true) => out.push_str("true"),
        JsonVal::Bool(false) => out.push_str("false"),
        JsonVal::Number(n) => out.push_str(n),
        JsonVal::Str(s) => write_canonical_json_str(s, out),
        JsonVal::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_canonical_json(item, out);
            }
            out.push(']');
        }
        JsonVal::Object(entries) => {
            out.push('{');
            for (idx, (k, v)) in entries.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_canonical_json_str(k, out);
                out.push(':');
                write_canonical_json(v, out);
            }
            out.push('}');
        }
    }
}

// ---- Zero-ReDoS Linear-Time Thompson NFA Regex Engine ----

#[derive(Debug, Clone)]
enum RegexState {
    Match,
    Literal(char, usize),
    Any(usize),
    AnchorStart(usize),
    AnchorEnd(usize),
    Split(usize, usize),
}

struct NfaFrag {
    start: usize,
    outs: Vec<usize>,
}

struct RegexCompiler {
    chars: Vec<char>,
    pos: usize,
    states: Vec<RegexState>,
    max_states: usize,
}

impl RegexCompiler {
    fn new(pattern: &str, max_states: usize) -> Self {
        Self {
            chars: pattern.chars().collect(),
            pos: 0,
            states: Vec::new(),
            max_states,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn push_state(&mut self, state: RegexState) -> Result<usize, StdError> {
        if self.states.len() >= self.max_states {
            return Err(StdError::Trap(format!(
                "std.regex.is_match_bounded: state budget {} exceeded",
                self.max_states
            )));
        }
        let id = self.states.len();
        self.states.push(state);
        Ok(id)
    }

    fn patch(&mut self, outs: &[usize], target: usize) {
        for &idx in outs {
            if let Some(st) = self.states.get_mut(idx) {
                match st {
                    RegexState::Literal(_, next)
                    | RegexState::Any(next)
                    | RegexState::AnchorStart(next)
                    | RegexState::AnchorEnd(next) => *next = target,
                    RegexState::Split(a, b) => {
                        if *a == usize::MAX {
                            *a = target;
                        }
                        if *b == usize::MAX {
                            *b = target;
                        }
                    }
                    RegexState::Match => {}
                }
            }
        }
    }

    fn compile(mut self) -> Result<(Vec<RegexState>, usize), StdError> {
        if self.chars.is_empty() {
            return Err(StdError::Trap(
                "std.regex.is_match_bounded: empty pattern".to_string(),
            ));
        }
        let frag = self.parse_alt()?;
        if self.pos != self.chars.len() {
            return Err(StdError::Trap(format!(
                "std.regex.is_match_bounded: unexpected token at offset {}",
                self.pos
            )));
        }
        let accept = self.push_state(RegexState::Match)?;
        self.patch(&frag.outs, accept);
        Ok((self.states, frag.start))
    }

    fn parse_alt(&mut self) -> Result<NfaFrag, StdError> {
        let mut left = self.parse_concat()?;
        while self.peek() == Some('|') {
            self.pos += 1;
            let right = self.parse_concat()?;
            let split = self.push_state(RegexState::Split(left.start, right.start))?;
            let mut outs = left.outs;
            outs.extend(right.outs);
            left = NfaFrag { start: split, outs };
        }
        Ok(left)
    }

    fn parse_concat(&mut self) -> Result<NfaFrag, StdError> {
        let mut acc: Option<NfaFrag> = None;
        while let Some(ch) = self.peek() {
            if ch == '|' || ch == ')' {
                break;
            }
            let atom = self.parse_quantified()?;
            acc = Some(match acc {
                None => atom,
                Some(prev) => {
                    self.patch(&prev.outs, atom.start);
                    NfaFrag {
                        start: prev.start,
                        outs: atom.outs,
                    }
                }
            });
        }
        acc.ok_or_else(|| {
            StdError::Trap("std.regex.is_match_bounded: empty branch in pattern".to_string())
        })
    }

    fn parse_quantified(&mut self) -> Result<NfaFrag, StdError> {
        let mut atom = self.parse_atom()?;
        while let Some(q) = self.peek() {
            match q {
                '*' => {
                    self.pos += 1;
                    let split = self.push_state(RegexState::Split(atom.start, usize::MAX))?;
                    self.patch(&atom.outs, split);
                    atom = NfaFrag {
                        start: split,
                        outs: vec![split],
                    };
                }
                '+' => {
                    self.pos += 1;
                    let split = self.push_state(RegexState::Split(atom.start, usize::MAX))?;
                    self.patch(&atom.outs, split);
                    atom = NfaFrag {
                        start: atom.start,
                        outs: vec![split],
                    };
                }
                '?' => {
                    self.pos += 1;
                    let split = self.push_state(RegexState::Split(atom.start, usize::MAX))?;
                    let mut outs = atom.outs;
                    outs.push(split);
                    atom = NfaFrag { start: split, outs };
                }
                _ => break,
            }
        }
        Ok(atom)
    }

    fn parse_atom(&mut self) -> Result<NfaFrag, StdError> {
        let Some(ch) = self.bump() else {
            return Err(StdError::Trap(
                "std.regex.is_match_bounded: unexpected end of pattern".to_string(),
            ));
        };
        match ch {
            '(' => {
                let inner = self.parse_alt()?;
                if self.bump() != Some(')') {
                    return Err(StdError::Trap(
                        "std.regex.is_match_bounded: unclosed '('".to_string(),
                    ));
                }
                Ok(inner)
            }
            '.' => {
                let id = self.push_state(RegexState::Any(usize::MAX))?;
                Ok(NfaFrag {
                    start: id,
                    outs: vec![id],
                })
            }
            '^' => {
                let id = self.push_state(RegexState::AnchorStart(usize::MAX))?;
                Ok(NfaFrag {
                    start: id,
                    outs: vec![id],
                })
            }
            '$' => {
                let id = self.push_state(RegexState::AnchorEnd(usize::MAX))?;
                Ok(NfaFrag {
                    start: id,
                    outs: vec![id],
                })
            }
            '\\' => {
                let Some(esc) = self.bump() else {
                    return Err(StdError::Trap(
                        "std.regex.is_match_bounded: dangling escape".to_string(),
                    ));
                };
                if esc.is_ascii_digit() {
                    return Err(StdError::Trap(
                        "std.regex.is_match_bounded: backreferences are forbidden (zero-ReDoS)"
                            .to_string(),
                    ));
                }
                let id = self.push_state(RegexState::Literal(esc, usize::MAX))?;
                Ok(NfaFrag {
                    start: id,
                    outs: vec![id],
                })
            }
            '*' | '+' | '?' | ')' | '|' => Err(StdError::Trap(format!(
                "std.regex.is_match_bounded: unexpected metacharacter `{ch}`"
            ))),
            lit => {
                let id = self.push_state(RegexState::Literal(lit, usize::MAX))?;
                Ok(NfaFrag {
                    start: id,
                    outs: vec![id],
                })
            }
        }
    }
}

fn add_epsilon_closure(
    states: &[RegexState],
    start: usize,
    at_start: bool,
    at_end: bool,
    out: &mut Vec<usize>,
    visited: &mut [bool],
) {
    let mut stack = vec![start];
    while let Some(id) = stack.pop() {
        let Some(seen) = visited.get_mut(id) else {
            continue;
        };
        if *seen {
            continue;
        }
        *seen = true;
        match states.get(id) {
            Some(RegexState::Split(a, b)) => {
                stack.push(*a);
                stack.push(*b);
            }
            Some(RegexState::AnchorStart(next)) => {
                if at_start {
                    stack.push(*next);
                }
            }
            Some(RegexState::AnchorEnd(next)) => {
                if at_end {
                    stack.push(*next);
                }
            }
            Some(_) => out.push(id),
            None => {}
        }
    }
}

fn nfa_matches_substring(states: &[RegexState], start: usize, text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    for begin in 0..=len {
        let mut current = Vec::new();
        let mut visited = vec![false; states.len()];
        add_epsilon_closure(
            states,
            start,
            begin == 0,
            begin == len,
            &mut current,
            &mut visited,
        );
        if current
            .iter()
            .any(|&id| matches!(states.get(id), Some(RegexState::Match)))
        {
            return true;
        }
        for (offset, &ch) in chars.iter().enumerate().skip(begin) {
            let mut next_states = Vec::new();
            visited.fill(false);
            let next_pos = offset + 1;
            for &id in &current {
                match states.get(id) {
                    Some(RegexState::Literal(expected, next)) if *expected == ch => {
                        add_epsilon_closure(
                            states,
                            *next,
                            false,
                            next_pos == len,
                            &mut next_states,
                            &mut visited,
                        );
                    }
                    Some(RegexState::Any(next)) => {
                        add_epsilon_closure(
                            states,
                            *next,
                            false,
                            next_pos == len,
                            &mut next_states,
                            &mut visited,
                        );
                    }
                    _ => {}
                }
            }
            if next_states
                .iter()
                .any(|&id| matches!(states.get(id), Some(RegexState::Match)))
            {
                return true;
            }
            if next_states.is_empty() {
                break;
            }
            current = next_states;
        }
    }
    false
}

pub(crate) fn dispatch(module: &str, func: &str, args: &[StdVal]) -> Result<StdVal, StdError> {
    match (module, func) {
        // ---- std.text ----
        ("std.text", "is_utf8_continuation_byte") => {
            let b = expect_int(args, 0, "std.text.is_utf8_continuation_byte")?;
            Ok(StdVal::Bool((0x80..=0xBF).contains(&b)))
        }
        ("std.text", "check_char_boundary") => {
            let byte_val = expect_int(args, 0, "std.text.check_char_boundary")?;
            let offset = expect_int(args, 1, "std.text.check_char_boundary")?;
            let byte_len = expect_int(args, 2, "std.text.check_char_boundary")?;
            if offset < 0 || offset > byte_len {
                return Err(StdError::Trap(format!(
                    "std.text.check_char_boundary: offset {offset} out of bounds [0, {byte_len}]"
                )));
            }
            if offset != byte_len && (0x80..=0xBF).contains(&byte_val) {
                return Err(StdError::Trap(format!(
                    "std.text.check_char_boundary: invalid UTF-8 boundary at offset {offset}"
                )));
            }
            Ok(StdVal::Int(offset))
        }
        ("std.text", "norm_form_rank") => {
            Ok(StdVal::Int(norm_form_rank_val(
                args.first(),
                "std.text.norm_form_rank",
            )?))
        }
        ("std.text", "require_norm_form") => {
            let slice = expect_record(args, 0, "std.text.require_norm_form")?;
            let expected = norm_form_rank_val(args.get(1), "std.text.require_norm_form")?;
            let actual = norm_form_rank_val(slice.get("norm"), "std.text.require_norm_form")?;
            if actual != expected {
                return Err(StdError::Trap(format!(
                    "std.text.require_norm_form: expected norm rank {expected}, got {actual}"
                )));
            }
            Ok(StdVal::Record(slice.clone()))
        }
        ("std.text", "scan_prefix_limit") => {
            let text_bytes = expect_int(args, 0, "std.text.scan_prefix_limit")?;
            let prefix_bytes = expect_int(args, 1, "std.text.scan_prefix_limit")?;
            let max_scan = expect_int(args, 2, "std.text.scan_prefix_limit")?;
            if prefix_bytes < 0 || text_bytes < 0 || max_scan < 0 {
                return Err(StdError::Trap(
                    "std.text.scan_prefix_limit: negative length".to_string(),
                ));
            }
            if prefix_bytes > text_bytes || prefix_bytes > max_scan {
                return Err(StdError::Trap(format!(
                    "std.text.scan_prefix_limit: prefix {prefix_bytes} exceeds text {text_bytes} or max_scan {max_scan}"
                )));
            }
            Ok(StdVal::Int(prefix_bytes))
        }
        ("std.text", "compare_text_len") => {
            let left = expect_record(args, 0, "std.text.compare_text_len")?;
            let right = expect_record(args, 1, "std.text.compare_text_len")?;
            let l_len = rec_int(left, "byte_len", "std.text.compare_text_len")?;
            let r_len = rec_int(right, "byte_len", "std.text.compare_text_len")?;
            Ok(StdVal::Int(cmp_to_i128(l_len.cmp(&r_len))))
        }

        // ---- std.bytes ----
        ("std.bytes", "check_u8") => {
            let v = expect_int(args, 0, "std.bytes.check_u8")?;
            if !(0..=0xFF).contains(&v) {
                return Err(StdError::Trap(format!(
                    "std.bytes.check_u8: byte {v} out of range 0..=255"
                )));
            }
            Ok(StdVal::Int(v))
        }
        ("std.bytes", "encode_u16") => {
            let v = expect_int(args, 0, "std.bytes.encode_u16")?;
            let endian = parse_endian(args.get(1), "std.bytes.encode_u16")?;
            if !(0..=0xFFFF).contains(&v) {
                return Err(StdError::Trap(format!(
                    "std.bytes.encode_u16: value {v} out of u16 range"
                )));
            }
            let hi = (v >> 8) & 0xFF;
            let lo = v & 0xFF;
            let (b0, b1) = match endian {
                Endian::Big => (hi, lo),
                Endian::Little => (lo, hi),
            };
            let mut rec = BTreeMap::new();
            rec.insert("b0".to_string(), StdVal::Int(b0));
            rec.insert("b1".to_string(), StdVal::Int(b1));
            Ok(StdVal::Record(rec))
        }
        ("std.bytes", "decode_u16") => {
            let b0 = expect_int(args, 0, "std.bytes.decode_u16")?;
            let b1 = expect_int(args, 1, "std.bytes.decode_u16")?;
            let endian = parse_endian(args.get(2), "std.bytes.decode_u16")?;
            if !(0..=0xFF).contains(&b0) || !(0..=0xFF).contains(&b1) {
                return Err(StdError::Trap(
                    "std.bytes.decode_u16: byte out of range 0..=255".to_string(),
                ));
            }
            let val = match endian {
                Endian::Big => (b0 << 8) | b1,
                Endian::Little => (b1 << 8) | b0,
            };
            Ok(StdVal::Int(val))
        }
        ("std.bytes", "encode_u32") => {
            let v = expect_int(args, 0, "std.bytes.encode_u32")?;
            let endian = parse_endian(args.get(1), "std.bytes.encode_u32")?;
            if !(0..=0xFFFF_FFFF).contains(&v) {
                return Err(StdError::Trap(format!(
                    "std.bytes.encode_u32: value {v} out of u32 range"
                )));
            }
            let b_hi = (v >> 24) & 0xFF;
            let b_m1 = (v >> 16) & 0xFF;
            let b_m2 = (v >> 8) & 0xFF;
            let b_lo = v & 0xFF;
            let (b0, b1, b2, b3) = match endian {
                Endian::Big => (b_hi, b_m1, b_m2, b_lo),
                Endian::Little => (b_lo, b_m2, b_m1, b_hi),
            };
            let mut rec = BTreeMap::new();
            rec.insert("b0".to_string(), StdVal::Int(b0));
            rec.insert("b1".to_string(), StdVal::Int(b1));
            rec.insert("b2".to_string(), StdVal::Int(b2));
            rec.insert("b3".to_string(), StdVal::Int(b3));
            Ok(StdVal::Record(rec))
        }
        ("std.bytes", "decode_u32") => {
            let b0 = expect_int(args, 0, "std.bytes.decode_u32")?;
            let b1 = expect_int(args, 1, "std.bytes.decode_u32")?;
            let b2 = expect_int(args, 2, "std.bytes.decode_u32")?;
            let b3 = expect_int(args, 3, "std.bytes.decode_u32")?;
            let endian = parse_endian(args.get(4), "std.bytes.decode_u32")?;
            for b in [b0, b1, b2, b3] {
                if !(0..=0xFF).contains(&b) {
                    return Err(StdError::Trap(format!(
                        "std.bytes.decode_u32: byte {b} out of range 0..=255"
                    )));
                }
            }
            let val = match endian {
                Endian::Big => (b0 << 24) | (b1 << 16) | (b2 << 8) | b3,
                Endian::Little => (b3 << 24) | (b2 << 16) | (b1 << 8) | b0,
            };
            Ok(StdVal::Int(val))
        }
        ("std.bytes", "rolling_checksum_step") => {
            let byte_count = expect_int(args, 0, "std.bytes.rolling_checksum_step")?;
            let seed = expect_int(args, 1, "std.bytes.rolling_checksum_step")?;
            if byte_count < 0 {
                return Err(StdError::Trap(format!(
                    "std.bytes.rolling_checksum_step: negative byte_count {byte_count}"
                )));
            }
            let mut acc = seed % 65_521;
            for idx in 0..byte_count {
                acc = (acc + (idx % 256) + 1) % 65_521;
            }
            Ok(StdVal::Int(acc))
        }

        // ---- std.path ----
        ("std.path", "max_path_depth") => Ok(StdVal::Int(MAX_PATH_DEPTH)),
        ("std.path", "is_safe_segment") => {
            let seg = expect_str(args, 0, "std.path.is_safe_segment")?;
            Ok(StdVal::Bool(is_safe_path_segment(seg)))
        }
        ("std.path", "join_depth") => {
            let base = expect_int(args, 0, "std.path.join_depth")?;
            let added = expect_int(args, 1, "std.path.join_depth")?;
            if base < 0 || added < 0 {
                return Err(StdError::Trap(
                    "std.path.join_depth: negative path depth forbidden".to_string(),
                ));
            }
            let total = base
                .checked_add(added)
                .ok_or_else(|| StdError::Trap("std.path.join_depth: depth overflow".to_string()))?;
            if total > MAX_PATH_DEPTH {
                return Err(StdError::Trap(format!(
                    "std.path.join_depth: depth {total} exceeds max {MAX_PATH_DEPTH}"
                )));
            }
            Ok(StdVal::Int(total))
        }
        ("std.path", "normalize_depth") => {
            let raw = expect_str(args, 0, "std.path.normalize_depth")?;
            let segment_count = expect_int(args, 1, "std.path.normalize_depth")?;
            let has_parent_ref = expect_bool(args, 2, "std.path.normalize_depth")?;
            let is_absolute = expect_bool(args, 3, "std.path.normalize_depth")?;
            if raw.is_empty() {
                return Err(StdError::Trap(
                    "std.path.normalize_depth: empty path".to_string(),
                ));
            }
            if is_absolute {
                return Err(StdError::Trap(format!(
                    "std.path.normalize_depth: absolute path `{raw}` not allowed"
                )));
            }
            if has_parent_ref || segment_count < 0 {
                return Err(StdError::Trap(
                    "std.path.normalize_depth: path traversal forbidden".to_string(),
                ));
            }
            let _ = normalize_relative_path(raw, "std.path.normalize_depth")?;
            if segment_count > MAX_PATH_DEPTH {
                return Err(StdError::Trap(format!(
                    "std.path.normalize_depth: depth {segment_count} exceeds max {MAX_PATH_DEPTH}"
                )));
            }
            let mut rec = BTreeMap::new();
            rec.insert("raw".to_string(), StdVal::Str(raw.to_string()));
            rec.insert("depth".to_string(), StdVal::Int(segment_count));
            Ok(StdVal::Record(rec))
        }
        ("std.path", "normalize_path") => {
            let raw = expect_str(args, 0, "std.path.normalize_path")?;
            let (normalized, depth) = normalize_relative_path(raw, "std.path.normalize_path")?;
            let mut rec = BTreeMap::new();
            rec.insert("raw".to_string(), StdVal::Str(normalized));
            rec.insert("depth".to_string(), StdVal::Int(depth));
            Ok(StdVal::Record(rec))
        }
        ("std.path", "join_path") => {
            let base = expect_str(args, 0, "std.path.join_path")?;
            let rel = expect_str(args, 1, "std.path.join_path")?;
            let (norm_base, _) = normalize_relative_path(base, "std.path.join_path")?;
            let (norm_rel, _) = normalize_relative_path(rel, "std.path.join_path")?;
            let combined = if norm_base.is_empty() {
                norm_rel
            } else if norm_rel.is_empty() {
                norm_base
            } else {
                format!("{norm_base}/{norm_rel}")
            };
            let (final_path, depth) = normalize_relative_path(&combined, "std.path.join_path")?;
            let mut rec = BTreeMap::new();
            rec.insert("raw".to_string(), StdVal::Str(final_path));
            rec.insert("depth".to_string(), StdVal::Int(depth));
            Ok(StdVal::Record(rec))
        }

        // ---- std.json ----
        ("std.json", "default_json_budget") => {
            let mut rec = BTreeMap::new();
            rec.insert("max_depth".to_string(), StdVal::Int(32));
            rec.insert(
                "max_bytes".to_string(),
                StdVal::Int(i128::try_from(DEFAULT_JSON_MAX_BYTES).unwrap_or(1_048_576)),
            );
            Ok(StdVal::Record(rec))
        }
        ("std.json", "validate_json_depth") => {
            let depth = expect_int(args, 0, "std.json.validate_json_depth")?;
            let budget = expect_record(args, 1, "std.json.validate_json_depth")?;
            let max_depth = rec_int(budget, "max_depth", "std.json.validate_json_depth")?;
            if depth < 0 {
                return Err(StdError::Trap(format!(
                    "std.json.validate_json_depth: negative depth {depth}"
                )));
            }
            if depth > max_depth {
                return Err(StdError::Trap(format!(
                    "std.json.validate_json_depth: depth {depth} exceeds max {max_depth}"
                )));
            }
            Ok(StdVal::Int(depth))
        }
        ("std.json", "is_scalar_kind") => {
            let is_scalar = match args.first() {
                Some(StdVal::Str(s)) => match s.as_str() {
                    "JsonNull" | "JsonBool" | "JsonNumber" | "JsonString" => true,
                    "JsonArray" | "JsonObject" => false,
                    other => {
                        return Err(StdError::Trap(format!(
                            "std.json.is_scalar_kind: unknown JsonKind `{other}`"
                        )));
                    }
                },
                Some(StdVal::Enum { tag, .. }) => match tag {
                    0..=3 => true,
                    4..=5 => false,
                    other => {
                        return Err(StdError::Trap(format!(
                            "std.json.is_scalar_kind: unknown JsonKind tag {other}"
                        )));
                    }
                },
                Some(StdVal::Int(n)) => match n {
                    0..=3 => true,
                    4..=5 => false,
                    other => {
                        return Err(StdError::Trap(format!(
                            "std.json.is_scalar_kind: unknown JsonKind index {other}"
                        )));
                    }
                },
                other => {
                    return Err(StdError::Trap(format!(
                        "std.json.is_scalar_kind: expected JsonKind, got {other:?}"
                    )));
                }
            };
            Ok(StdVal::Bool(is_scalar))
        }
        ("std.json", "canonicalize") => {
            let raw = expect_str(args, 0, "std.json.canonicalize")?;
            if raw.len() > DEFAULT_JSON_MAX_BYTES {
                return Err(StdError::Trap(format!(
                    "std.json.canonicalize: payload {} exceeds max {} bytes",
                    raw.len(),
                    DEFAULT_JSON_MAX_BYTES
                )));
            }
            let max_depth = if let Some(limit_arg) = args.get(1) {
                match limit_arg {
                    StdVal::Int(d) if *d > 0 => {
                        usize::try_from(*d).unwrap_or(DEFAULT_JSON_MAX_DEPTH)
                    }
                    StdVal::Record(rec) => {
                        let d = rec_int(rec, "max_depth", "std.json.canonicalize")?;
                        if d <= 0 {
                            return Err(StdError::Trap(
                                "std.json.canonicalize: max_depth must be positive".to_string(),
                            ));
                        }
                        usize::try_from(d).unwrap_or(DEFAULT_JSON_MAX_DEPTH)
                    }
                    other => {
                        return Err(StdError::Trap(format!(
                            "std.json.canonicalize: invalid depth limit {other:?}"
                        )));
                    }
                }
            } else {
                DEFAULT_JSON_MAX_DEPTH
            };
            let mut parser = JsonParser::new(raw, max_depth);
            let parsed = parser.parse_root()?;
            let mut out = String::with_capacity(raw.len());
            write_canonical_json(&parsed, &mut out);
            Ok(StdVal::Str(out))
        }
        ("std.json", "canonical_keys") => {
            let raw = expect_str(args, 0, "std.json.canonical_keys")?;
            let max_depth = if args.len() >= 2 {
                let d = expect_int(args, 1, "std.json.canonical_keys")?;
                if d <= 0 {
                    return Err(StdError::Trap(
                        "std.json.canonical_keys: max_depth must be positive".to_string(),
                    ));
                }
                usize::try_from(d).unwrap_or(DEFAULT_JSON_MAX_DEPTH)
            } else {
                DEFAULT_JSON_MAX_DEPTH
            };
            let mut parser = JsonParser::new(raw, max_depth);
            let parsed = parser.parse_root()?;
            match parsed {
                JsonVal::Object(entries) => {
                    let keys: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
                    Ok(StdVal::Str(keys.join(",")))
                }
                _ => Err(StdError::Trap(
                    "std.json.canonical_keys: top-level JSON value must be an object".to_string(),
                )),
            }
        }

        // ---- std.regex ----
        ("std.regex", "validate_state_budget") => {
            let states = expect_int(args, 0, "std.regex.validate_state_budget")?;
            let cfg = expect_record(args, 1, "std.regex.validate_state_budget")?;
            let max_states = rec_int(cfg, "max_states", "std.regex.validate_state_budget")?;
            if states <= 0 {
                return Err(StdError::Trap(
                    "std.regex.validate_state_budget: empty pattern (states <= 0)".to_string(),
                ));
            }
            if states > max_states {
                return Err(StdError::Trap(format!(
                    "std.regex.validate_state_budget: states {states} exceeds max {max_states}"
                )));
            }
            Ok(StdVal::Int(states))
        }
        ("std.regex", "validate_no_backreference") => {
            let has_backref = expect_bool(args, 0, "std.regex.validate_no_backreference")?;
            if has_backref {
                return Err(StdError::Trap(
                    "std.regex.validate_no_backreference: backreferences forbidden".to_string(),
                ));
            }
            Ok(StdVal::Bool(true))
        }
        ("std.regex", "make_regex_span") => {
            let start = expect_int(args, 0, "std.regex.make_regex_span")?;
            let end_pos = expect_int(args, 1, "std.regex.make_regex_span")?;
            let input_bytes = expect_int(args, 2, "std.regex.make_regex_span")?;
            if start < 0 || end_pos < start || end_pos > input_bytes {
                return Err(StdError::Trap(format!(
                    "std.regex.make_regex_span: invalid span [{start}, {end_pos}] for input_bytes {input_bytes}"
                )));
            }
            let mut rec = BTreeMap::new();
            rec.insert("start".to_string(), StdVal::Int(start));
            rec.insert("end_pos".to_string(), StdVal::Int(end_pos));
            Ok(StdVal::Record(rec))
        }
        ("std.regex", "span_length") => {
            let span = expect_record(args, 0, "std.regex.span_length")?;
            let start = rec_int(span, "start", "std.regex.span_length")?;
            let end_pos = rec_int(span, "end_pos", "std.regex.span_length")?;
            let len = end_pos
                .checked_sub(start)
                .ok_or_else(|| StdError::Trap("std.regex.span_length: overflow".to_string()))?;
            Ok(StdVal::Int(len))
        }
        ("std.regex", "is_match_bounded") => {
            let pattern = expect_str(args, 0, "std.regex.is_match_bounded")?;
            let haystack = expect_str(args, 1, "std.regex.is_match_bounded")?;
            let max_states = if args.len() >= 3 {
                let s = expect_int(args, 2, "std.regex.is_match_bounded")?;
                if s <= 0 {
                    return Err(StdError::Trap(
                        "std.regex.is_match_bounded: max_states must be positive".to_string(),
                    ));
                }
                usize::try_from(s).unwrap_or(DEFAULT_REGEX_MAX_STATES)
            } else {
                DEFAULT_REGEX_MAX_STATES
            };
            let compiler = RegexCompiler::new(pattern, max_states);
            let (states, start) = compiler.compile()?;
            Ok(StdVal::Bool(nfa_matches_substring(&states, start, haystack)))
        }

        // ---- std.collections ----
        ("std.collections", "require_deterministic_backing") => {
            let uses_hash_table =
                expect_bool(args, 0, "std.collections.require_deterministic_backing")?;
            if uses_hash_table {
                return Err(StdError::Trap(
                    "std.collections.require_deterministic_backing: hash table iteration order is forbidden"
                        .to_string(),
                ));
            }
            Ok(StdVal::Bool(true))
        }
        ("std.collections", "policy_rank") => Ok(StdVal::Int(order_policy_rank_val(
            args.first(),
            "std.collections.policy_rank",
        )?)),
        ("std.collections", "count_bounded_range") => {
            let start = expect_int(args, 0, "std.collections.count_bounded_range")?;
            let end = expect_int(args, 1, "std.collections.count_bounded_range")?;
            let cap = expect_int(args, 2, "std.collections.count_bounded_range")?;
            if start < 0 || end < start || end > cap {
                return Err(StdError::Trap(format!(
                    "std.collections.count_bounded_range: range [{start}, {end}) out of bounds [0, {cap}]"
                )));
            }
            Ok(StdVal::Int(end - start))
        }
        ("std.collections", "compare_collection_len") => {
            let l = expect_int(args, 0, "std.collections.compare_collection_len")?;
            let r = expect_int(args, 1, "std.collections.compare_collection_len")?;
            Ok(StdVal::Int(cmp_to_i128(l.cmp(&r))))
        }

        // ---- std.codec ----
        ("std.codec", "default_dos_limits") => {
            let mut rec = BTreeMap::new();
            rec.insert("max_depth".to_string(), StdVal::Int(32));
            rec.insert("max_payload_bytes".to_string(), StdVal::Int(1_048_576));
            rec.insert("max_collection_items".to_string(), StdVal::Int(4096));
            Ok(StdVal::Record(rec))
        }
        ("std.codec", "validate_manifest") => {
            let manifest = expect_record(args, 0, "std.codec.validate_manifest")?;
            let magic = rec_str(manifest, "magic", "std.codec.validate_manifest")?;
            let hash_hex = rec_str(manifest, "schema_hash_hex", "std.codec.validate_manifest")?;
            let version = rec_int(manifest, "schema_version", "std.codec.validate_manifest")?;
            let sorted = rec_bool(
                manifest,
                "canonical_sorted_keys",
                "std.codec.validate_manifest",
            )?;
            let strict_nfc = rec_bool(manifest, "strict_nfc", "std.codec.validate_manifest")?;
            if magic != "GFCBOR1" {
                return Err(StdError::Trap(format!(
                    "std.codec.validate_manifest: unknown wire magic `{magic}`"
                )));
            }
            if version < 1 {
                return Err(StdError::Trap(format!(
                    "std.codec.validate_manifest: invalid schema_version {version}"
                )));
            }
            if hash_hex.is_empty() || !sorted || !strict_nfc {
                return Err(StdError::Trap(
                    "std.codec.validate_manifest: non-canonical manifest".to_string(),
                ));
            }
            Ok(StdVal::Record(manifest.clone()))
        }
        ("std.codec", "check_frame_dos_bounds") => {
            let frame = expect_record(args, 0, "std.codec.check_frame_dos_bounds")?;
            let limits = expect_record(args, 1, "std.codec.check_frame_dos_bounds")?;
            let canonical = rec_bool(frame, "canonical", "std.codec.check_frame_dos_bounds")?;
            let byte_len = rec_int(frame, "byte_len", "std.codec.check_frame_dos_bounds")?;
            let depth = rec_int(frame, "nesting_depth", "std.codec.check_frame_dos_bounds")?;
            let items = rec_int(frame, "item_count", "std.codec.check_frame_dos_bounds")?;
            let max_bytes =
                rec_int(limits, "max_payload_bytes", "std.codec.check_frame_dos_bounds")?;
            let max_depth = rec_int(limits, "max_depth", "std.codec.check_frame_dos_bounds")?;
            let max_items = rec_int(
                limits,
                "max_collection_items",
                "std.codec.check_frame_dos_bounds",
            )?;
            if !canonical {
                return Err(StdError::Trap(
                    "std.codec.check_frame_dos_bounds: non-canonical wire frame".to_string(),
                ));
            }
            if byte_len < 0 || byte_len > max_bytes {
                return Err(StdError::Trap(format!(
                    "std.codec.check_frame_dos_bounds: payload {byte_len} exceeds max {max_bytes}"
                )));
            }
            if depth < 0 || depth > max_depth {
                return Err(StdError::Trap(format!(
                    "std.codec.check_frame_dos_bounds: depth {depth} exceeds max {max_depth}"
                )));
            }
            if items < 0 || items > max_items {
                return Err(StdError::Trap(format!(
                    "std.codec.check_frame_dos_bounds: items {items} exceeds max {max_items}"
                )));
            }
            Ok(StdVal::Record(frame.clone()))
        }
        _ => Err(StdError::Unimplemented {
            module: module.to_string(),
            func: func.to_string(),
        }),
    }
}
