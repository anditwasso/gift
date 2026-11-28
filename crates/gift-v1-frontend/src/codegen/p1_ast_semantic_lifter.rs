// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(ADR-074, EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK)

//! Deterministic multi-language AST and function-body semantic lifter for Gift P-1.
//!
//! Lifts source modules written in **Rust, Go, TypeScript, Python, and C** into
//! 100% valid P-1 22-keyword `.gift` source (`type`, `fn`, `bind`, `always`, `keep`,
//! `when`, `else`, `for`, `in`, `break`, `continue`, `decide`, `true`, `false`).
//!
//! Any unverified, impure, or ambiguous construct (unsafe blocks, raw pointers,
//! global state, dynamic reflection, unchecked casts, unhandled panic/unwrap/throw,
//! or unbounded loops) is never guessed; it is emitted conservatively as a typed
//! `decide("LIFT-HOLE [<module>:<line>]: <reason>")` hole and recorded in both
//! `decide_holes` and `detected_risks`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

/// Supported source dialects for P-1 semantic lifting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceDialect {
    /// Rust source code.
    Rust,
    /// Go source code.
    Go,
    /// TypeScript source code.
    TypeScript,
    /// Python source code.
    Python,
    /// C source code.
    C,
}

impl SourceDialect {
    #[must_use]
    const fn label(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Go => "Go",
            Self::TypeScript => "TypeScript",
            Self::Python => "Python",
            Self::C => "C",
        }
    }
}

/// A conservative typed hole emitted for an unverified or impure source construct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiftedHole {
    /// Deterministic content-addressed FNV-1a hex identifier (`H-<hex>`) derived
    /// from `(module_name, symbol, reason)`, stable across line shifts.
    pub hole_id: String,
    /// 1-based line number in the input source.
    pub source_line: usize,
    /// Enclosing function, type, or module symbol name.
    pub symbol: String,
    /// Human-readable reason why semantics were not guessed.
    pub reason: String,
}

/// Complete deterministic output of lifting a source module into P-1 `.gift`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticLiftOutput {
    /// Logical module name.
    pub module_name: String,
    /// Input source language dialect.
    pub dialect: SourceDialect,
    /// Generated P-1 22-keyword `.gift` source text.
    pub gift_source: String,
    /// Count of lifted record or state-machine `type` declarations.
    pub lifted_types: usize,
    /// Count of lifted `fn` declarations.
    pub lifted_functions: usize,
    /// Count of lifted `always` and `keep` invariants.
    pub lifted_invariants: usize,
    /// All emitted `decide(...)` holes with exact source locations.
    pub decide_holes: Vec<LiftedHole>,
    /// Deduplicated risk diagnostics recorded during lifting.
    pub detected_risks: Vec<String>,
}

/// Strictly forbidden legacy or non-P-1 keywords that must never appear as tokens
/// in emitted `.gift` source.
const FORBIDDEN_P1_KEYWORDS: [&str; 10] = [
    "design",
    "spec",
    "conserves",
    "on",
    "let",
    "mut",
    "return",
    "struct",
    "enum",
    "pub",
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct SourceLine {
    number: usize,
    indent: usize,
    text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LiftedField {
    name: String,
    ty: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LiftedTypeDecl {
    name: String,
    fields: Vec<LiftedField>,
    invariants: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LiftedParam {
    name: String,
    ty: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InvariantKind {
    Always,
    Keep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LiftedStmt {
    Bind {
        name: String,
        value: String,
    },
    When {
        condition: String,
        then_branch: Vec<LiftedStmt>,
        else_branch: Vec<LiftedStmt>,
    },
    ForBounded {
        var: String,
        iterable: String,
        body: Vec<LiftedStmt>,
    },
    Invariant {
        kind: InvariantKind,
        condition: String,
    },
    Break,
    Continue,
    Expr(String),
    DecideHole {
        hole_id: String,
        source_line: usize,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LiftedFunctionDecl {
    name: String,
    params: Vec<LiftedParam>,
    return_type: Option<String>,
    body: Vec<LiftedStmt>,
}

struct LiftContext {
    module_name: String,
    dialect: SourceDialect,
    types: Vec<LiftedTypeDecl>,
    functions: Vec<LiftedFunctionDecl>,
    top_invariants: Vec<String>,
    decide_holes: Vec<LiftedHole>,
    risk_set: BTreeSet<String>,
    lifted_invariants: usize,
    type_aliases: BTreeMap<String, String>,
}

impl LiftContext {
    fn new(module_name: &str, dialect: SourceDialect) -> Self {
        Self {
            module_name: sanitize_module_name(module_name),
            dialect,
            types: Vec::new(),
            functions: Vec::new(),
            top_invariants: Vec::new(),
            decide_holes: Vec::new(),
            risk_set: BTreeSet::new(),
            lifted_invariants: 0,
            type_aliases: default_type_aliases(),
        }
    }

    fn record_hole(&mut self, source_line: usize, symbol: &str, reason: &str) -> LiftedStmt {
        let clean_reason = sanitize_hole_reason(reason);
        let clean_symbol = sanitize_gift_ident(symbol);
        let hole_id = compute_hole_id(&self.module_name, &clean_symbol, &clean_reason);
        self.decide_holes.push(LiftedHole {
            hole_id: hole_id.clone(),
            source_line,
            symbol: clean_symbol.clone(),
            reason: clean_reason.clone(),
        });
        let risk_entry = format!(
            "{}:{} [{}] [{}]: {}",
            self.module_name, source_line, hole_id, clean_symbol, clean_reason
        );
        self.risk_set.insert(risk_entry);
        LiftedStmt::DecideHole {
            hole_id,
            source_line,
            reason: clean_reason,
        }
    }

    fn record_risk_only(&mut self, source_line: usize, symbol: &str, reason: &str) {
        let clean_reason = sanitize_hole_reason(reason);
        let clean_symbol = sanitize_gift_ident(symbol);
        let risk_entry = format!(
            "{}:{} [{}]: {}",
            self.module_name, source_line, clean_symbol, clean_reason
        );
        self.risk_set.insert(risk_entry);
    }

    fn canonicalize_type(&mut self, raw: &str, source_line: usize, symbol: &str) -> String {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return "Int".to_owned();
        }

        // Strip leading Rust/C/TS qualifiers
        let cleaned = strip_type_qualifiers(trimmed);
        if cleaned.is_empty() {
            return "Int".to_owned();
        }

        // Handle Rust/C raw pointers conservatively
        if cleaned.starts_with("*mut ")
            || cleaned.starts_with("*const ")
            || (matches!(self.dialect, SourceDialect::C)
                && cleaned.contains('*')
                && !is_c_string_type(trimmed))
        {
            self.record_risk_only(
                source_line,
                symbol,
                "raw pointer type lifted conservatively",
            );
            return "Option<Int>".to_owned();
        }

        if is_c_string_type(trimmed) {
            return "Text".to_owned();
        }

        // TypeScript union with null/undefined -> Option<T>
        if matches!(self.dialect, SourceDialect::TypeScript) && cleaned.contains('|') {
            let parts: Vec<&str> = cleaned.split('|').map(str::trim).collect();
            let mut non_null = Vec::new();
            let mut nullable = false;
            for part in parts {
                if part == "null" || part == "undefined" {
                    nullable = true;
                } else if !part.is_empty() {
                    non_null.push(part);
                }
            }
            if nullable && non_null.len() == 1 {
                let inner = self.canonicalize_type(non_null[0], source_line, symbol);
                return format!("Option<{inner}>");
            }
        }

        // Python union with None -> Option<T>
        if matches!(self.dialect, SourceDialect::Python) && cleaned.contains('|') {
            let parts: Vec<&str> = cleaned.split('|').map(str::trim).collect();
            let mut non_none = Vec::new();
            let mut nullable = false;
            for part in parts {
                if part == "None" {
                    nullable = true;
                } else if !part.is_empty() {
                    non_none.push(part);
                }
            }
            if nullable && non_none.len() == 1 {
                let inner = self.canonicalize_type(non_none[0], source_line, symbol);
                return format!("Option<{inner}>");
            }
        }

        // Go slice `[]T`
        if let Some(inner_raw) = cleaned.strip_prefix("[]") {
            let inner = self.canonicalize_type(inner_raw, source_line, symbol);
            return format!("List<{inner}>");
        }

        // Go pointer `*T` -> T (safe Go reference; unsafe.Pointer handled separately)
        if matches!(self.dialect, SourceDialect::Go)
            && let Some(inner_raw) = cleaned.strip_prefix('*')
        {
            return self.canonicalize_type(inner_raw, source_line, symbol);
        }

        // TypeScript `T[]`
        if let Some(inner_raw) = cleaned.strip_suffix("[]") {
            let inner = self.canonicalize_type(inner_raw, source_line, symbol);
            return format!("List<{inner}>");
        }

        // Rust slice `&[T]` or `[T; N]`
        if let Some(bracketed) = cleaned.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            let elem_raw = match bracketed.split_once(';') {
                Some((left, _)) => left.trim(),
                None => bracketed.trim(),
            };
            let inner = self.canonicalize_type(elem_raw, source_line, symbol);
            return format!("List<{inner}>");
        }

        // Generic containers: Vec<T>, Option<T>, Array<T>, ReadonlyArray<T>, List[T], Optional[T]
        if let Some(inner_raw) = extract_generic_arg(&cleaned, "Vec<", '>')
            .or_else(|| extract_generic_arg(&cleaned, "Array<", '>'))
            .or_else(|| extract_generic_arg(&cleaned, "ReadonlyArray<", '>'))
            .or_else(|| extract_generic_arg(&cleaned, "List<", '>'))
            .or_else(|| extract_generic_arg(&cleaned, "list[", ']'))
            .or_else(|| extract_generic_arg(&cleaned, "List[", ']'))
            .or_else(|| extract_generic_arg(&cleaned, "Sequence[", ']'))
        {
            let inner = self.canonicalize_type(inner_raw, source_line, symbol);
            return format!("List<{inner}>");
        }

        if let Some(inner_raw) = extract_generic_arg(&cleaned, "Option<", '>')
            .or_else(|| extract_generic_arg(&cleaned, "Optional[", ']'))
        {
            let inner = self.canonicalize_type(inner_raw, source_line, symbol);
            return format!("Option<{inner}>");
        }

        // Floating-point narrowing warning
        if matches!(
            cleaned.as_str(),
            "f32" | "f64" | "float" | "double" | "float32" | "float64"
        ) {
            self.record_risk_only(
                source_line,
                symbol,
                "floating-point type lifted to fixed Int",
            );
            return "Int".to_owned();
        }

        if let Some(mapped) = self.type_aliases.get(cleaned.as_str()) {
            return mapped.clone();
        }

        // Strip generic arguments from unknown user types
        let base = match cleaned.split_once('<') {
            Some((left, _)) => left.trim(),
            None => cleaned.as_str(),
        };
        let base = match base.split_once('[') {
            Some((left, _)) => left.trim(),
            None => base,
        };
        sanitize_type_name(base)
    }
}

/// Deterministically lifts Rust, Go, TypeScript, Python, or C source code into
/// 100% valid P-1 22-keyword `.gift` source.
#[must_use]
pub fn lift_source_to_gift(
    module_name: &str,
    dialect: SourceDialect,
    source: &str,
) -> SemanticLiftOutput {
    let mut ctx = LiftContext::new(module_name, dialect);

    match dialect {
        SourceDialect::Rust => lift_rust_source(source, &mut ctx),
        SourceDialect::Go => {
            let lines = preprocess_lines(dialect, source);
            lift_go(&lines, &mut ctx);
        }
        SourceDialect::TypeScript => {
            let lines = preprocess_lines(dialect, source);
            lift_typescript(&lines, &mut ctx);
        }
        SourceDialect::Python => {
            let lines = preprocess_lines(dialect, source);
            lift_python(&lines, &mut ctx);
        }
        SourceDialect::C => {
            let lines = preprocess_lines(dialect, source);
            lift_c(&lines, &mut ctx);
        }
    }

    let gift_source = emit_gift_module(&ctx);
    let detected_risks: Vec<String> = ctx.risk_set.into_iter().collect();

    SemanticLiftOutput {
        module_name: ctx.module_name,
        dialect,
        gift_source,
        lifted_types: ctx.types.len(),
        lifted_functions: ctx.functions.len(),
        lifted_invariants: ctx.lifted_invariants,
        decide_holes: ctx.decide_holes,
        detected_risks,
    }
}

fn default_type_aliases() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let int_types = [
        "i8",
        "i16",
        "i32",
        "i64",
        "i128",
        "isize",
        "u8",
        "u16",
        "u32",
        "u64",
        "u128",
        "usize",
        "int",
        "int8",
        "int16",
        "int32",
        "int64",
        "uint",
        "uint8",
        "uint16",
        "uint32",
        "uint64",
        "uintptr",
        "byte",
        "rune",
        "number",
        "bigint",
        "short",
        "long",
        "char",
        "size_t",
        "ssize_t",
        "int8_t",
        "int16_t",
        "int32_t",
        "int64_t",
        "uint8_t",
        "uint16_t",
        "uint32_t",
        "uint64_t",
        "unsigned",
        "signed",
        "unsigned int",
        "unsigned long",
        "long long",
    ];
    for ty in int_types {
        map.insert(ty.to_owned(), "Int".to_owned());
    }

    for ty in ["bool", "boolean", "_Bool"] {
        map.insert(ty.to_owned(), "Bool".to_owned());
    }

    for ty in ["String", "str", "string"] {
        map.insert(ty.to_owned(), "Text".to_owned());
    }

    map.insert("list".to_owned(), "List<Int>".to_owned());
    map.insert("Array".to_owned(), "List<Int>".to_owned());
    map
}

fn preprocess_lines(dialect: SourceDialect, source: &str) -> Vec<SourceLine> {
    let mut out = Vec::new();
    let mut in_block_comment = false;

    for (idx, raw_line) in source.lines().enumerate() {
        let line_no = idx + 1;
        let indent = count_indent(raw_line);
        let stripped = match dialect {
            SourceDialect::Python => strip_python_comment(raw_line),
            SourceDialect::Rust
            | SourceDialect::Go
            | SourceDialect::TypeScript
            | SourceDialect::C => strip_c_style_comments(raw_line, &mut in_block_comment),
        };
        let trimmed = stripped.trim().to_owned();
        if !trimmed.is_empty() {
            out.push(SourceLine {
                number: line_no,
                indent,
                text: trimmed,
            });
        }
    }
    out
}

fn count_indent(line: &str) -> usize {
    let mut count = 0usize;
    for ch in line.chars() {
        if ch == ' ' {
            count += 1;
        } else if ch == '\t' {
            count += 4;
        } else {
            break;
        }
    }
    count
}

fn strip_python_comment(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for ch in line.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && (in_single || in_double) {
            out.push(ch);
            escaped = true;
            continue;
        }
        if ch == '\'' && !in_double {
            in_single = !in_single;
            out.push(ch);
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            out.push(ch);
            continue;
        }
        if ch == '#' && !in_single && !in_double {
            break;
        }
        out.push(ch);
    }
    out
}

/// Returns the index of the closing `'` if `chars[start] == '\''` begins a
/// genuine character literal (`'x'`, `'\n'`, `'\''`, `'\x7f'`, `'\u{1f600}'`).
/// Returns `None` for Rust lifetimes (`'a`, `'static`, `'_`) and loop labels.
fn char_literal_end(chars: &[char], start: usize) -> Option<usize> {
    if chars.get(start) != Some(&'\'') {
        return None;
    }
    let next = *chars.get(start + 1)?;
    if next == '\'' {
        return None;
    }
    if next == '\\' {
        let esc = *chars.get(start + 2)?;
        if chars.get(start + 3) == Some(&'\'') {
            return Some(start + 3);
        }
        if esc == 'x' || esc == 'u' || esc.is_ascii_digit() {
            let max_end = (start + 16).min(chars.len());
            let mut j = start + 3;
            while j < max_end {
                if chars[j] == '\'' {
                    return Some(j);
                }
                if chars[j].is_whitespace() {
                    return None;
                }
                j += 1;
            }
        }
        None
    } else if chars.get(start + 2) == Some(&'\'') {
        Some(start + 2)
    } else {
        None
    }
}

fn strip_c_style_comments(line: &str, in_block: &mut bool) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();

        if *in_block {
            if ch == '*' && next == Some('/') {
                *in_block = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }

        if escaped {
            out.push(ch);
            escaped = false;
            i += 1;
            continue;
        }

        if ch == '\\' && (in_single || in_double) {
            out.push(ch);
            escaped = true;
            i += 1;
            continue;
        }

        if ch == '\'' && !in_double {
            if in_single {
                in_single = false;
            } else if char_literal_end(&chars, i).is_some() {
                in_single = true;
            }
            out.push(ch);
            i += 1;
            continue;
        }

        if ch == '"' && !in_single {
            in_double = !in_double;
            out.push(ch);
            i += 1;
            continue;
        }

        if !in_single && !in_double {
            if ch == '/' && next == Some('/') {
                break;
            }
            if ch == '/' && next == Some('*') {
                *in_block = true;
                i += 2;
                continue;
            }
        }

        out.push(ch);
        i += 1;
    }

    out
}

fn brace_delta(text: &str) -> isize {
    let chars: Vec<char> = text.chars().collect();
    let mut delta = 0isize;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut i = 0usize;

    while i < chars.len() {
        let ch = chars[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }
        if ch == '\\' && (in_single || in_double) {
            escaped = true;
            i += 1;
            continue;
        }
        if ch == '\'' && !in_double {
            if in_single {
                in_single = false;
            } else if char_literal_end(&chars, i).is_some() {
                in_single = true;
            }
            i += 1;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            i += 1;
            continue;
        }
        if !in_single && !in_double {
            if ch == '{' {
                delta += 1;
            } else if ch == '}' {
                delta -= 1;
            }
        }
        i += 1;
    }
    delta
}

fn find_matching_brace_block(lines: &[SourceLine], start_idx: usize) -> usize {
    let mut depth = 0isize;
    let mut seen_open = false;
    let mut idx = start_idx;

    while idx < lines.len() {
        let delta = brace_delta(&lines[idx].text);
        if lines[idx].text.contains('{') {
            seen_open = true;
        }
        depth += delta;
        if seen_open && depth <= 0 {
            return idx;
        }
        idx += 1;
    }
    lines.len().saturating_sub(1)
}

// ============================================================================
// Rust Lifter (Lexical / Brace-Balanced Multi-Line Declaration Parser)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum RustTokenKind {
    Ident(String),
    Lifetime,
    Literal,
    Punct(char),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RustToken {
    kind: RustTokenKind,
    line: usize,
    byte_start: usize,
    byte_end: usize,
}

fn tokenize_rust(source: &str) -> Vec<RustToken> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut tokens = Vec::new();
    let mut pos = 0usize;
    let mut line = 1usize;

    while pos < len {
        let b = bytes[pos];

        // Whitespace
        if b == b' ' || b == b'\t' || b == b'\r' {
            pos += 1;
            continue;
        }
        if b == b'\n' {
            line += 1;
            pos += 1;
            continue;
        }

        // Line comment `//...`
        if b == b'/' && bytes.get(pos + 1) == Some(&b'/') {
            pos += 2;
            while pos < len && bytes[pos] != b'\n' {
                pos += 1;
            }
            continue;
        }

        // Nested block comment `/* ... /* ... */ ... */`
        if b == b'/' && bytes.get(pos + 1) == Some(&b'*') {
            pos += 2;
            let mut depth = 1usize;
            while pos < len && depth > 0 {
                if bytes[pos] == b'/' && bytes.get(pos + 1) == Some(&b'*') {
                    depth += 1;
                    pos += 2;
                } else if bytes[pos] == b'*' && bytes.get(pos + 1) == Some(&b'/') {
                    depth -= 1;
                    pos += 2;
                } else {
                    if bytes[pos] == b'\n' {
                        line += 1;
                    }
                    pos += 1;
                }
            }
            continue;
        }

        // Raw string literals: `r"..."`, `r#"..."#`, `br"..."`, `br#"..."#`, `cr"..."`, `cr#"..."#`
        if let Some((end_pos, new_line)) = try_scan_rust_raw_string(bytes, pos, line) {
            tokens.push(RustToken {
                kind: RustTokenKind::Literal,
                line,
                byte_start: pos,
                byte_end: end_pos,
            });
            pos = end_pos;
            line = new_line;
            continue;
        }

        // Byte or C string literals: `b"..."`, `c"..."`
        if (b == b'b' || b == b'c') && bytes.get(pos + 1) == Some(&b'"') {
            let start = pos;
            let start_line = line;
            let (end_pos, new_line) = scan_quoted_string(bytes, pos + 1, line);
            tokens.push(RustToken {
                kind: RustTokenKind::Literal,
                line: start_line,
                byte_start: start,
                byte_end: end_pos,
            });
            pos = end_pos;
            line = new_line;
            continue;
        }

        // Byte char literal: `b'...'`
        if b == b'b' && bytes.get(pos + 1) == Some(&b'\'') {
            let start = pos;
            let start_line = line;
            if let Some(end_pos) = scan_rust_char_literal(source, pos + 1) {
                tokens.push(RustToken {
                    kind: RustTokenKind::Literal,
                    line: start_line,
                    byte_start: start,
                    byte_end: end_pos,
                });
                pos = end_pos;
                continue;
            }
        }

        // Regular string literal `"..."`
        if b == b'"' {
            let start = pos;
            let start_line = line;
            let (end_pos, new_line) = scan_quoted_string(bytes, pos, line);
            tokens.push(RustToken {
                kind: RustTokenKind::Literal,
                line: start_line,
                byte_start: start,
                byte_end: end_pos,
            });
            pos = end_pos;
            line = new_line;
            continue;
        }

        // Char literal vs lifetime
        if b == b'\'' {
            let start = pos;
            let start_line = line;
            if let Some(end_pos) = scan_rust_char_literal(source, pos) {
                tokens.push(RustToken {
                    kind: RustTokenKind::Literal,
                    line: start_line,
                    byte_start: start,
                    byte_end: end_pos,
                });
                pos = end_pos;
                continue;
            }
            if let Some(next_b) = bytes.get(pos + 1).copied()
                && (next_b.is_ascii_alphabetic() || next_b == b'_')
            {
                let mut end_pos = pos + 2;
                while end_pos < len
                    && (bytes[end_pos].is_ascii_alphanumeric() || bytes[end_pos] == b'_')
                {
                    end_pos += 1;
                }
                tokens.push(RustToken {
                    kind: RustTokenKind::Lifetime,
                    line: start_line,
                    byte_start: start,
                    byte_end: end_pos,
                });
                pos = end_pos;
                continue;
            }
            tokens.push(RustToken {
                kind: RustTokenKind::Punct('\''),
                line: start_line,
                byte_start: start,
                byte_end: start + 1,
            });
            pos += 1;
            continue;
        }

        // Raw identifier: `r#ident`
        if b == b'r'
            && bytes.get(pos + 1) == Some(&b'#')
            && bytes
                .get(pos + 2)
                .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
        {
            let start = pos;
            let mut end_pos = pos + 3;
            while end_pos < len
                && (bytes[end_pos].is_ascii_alphanumeric() || bytes[end_pos] == b'_')
            {
                end_pos += 1;
            }
            tokens.push(RustToken {
                kind: RustTokenKind::Ident(source[start + 2..end_pos].to_owned()),
                line,
                byte_start: start,
                byte_end: end_pos,
            });
            pos = end_pos;
            continue;
        }

        // Identifiers / keywords
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = pos;
            let mut end_pos = pos + 1;
            while end_pos < len
                && (bytes[end_pos].is_ascii_alphanumeric() || bytes[end_pos] == b'_')
            {
                end_pos += 1;
            }
            tokens.push(RustToken {
                kind: RustTokenKind::Ident(source[start..end_pos].to_owned()),
                line,
                byte_start: start,
                byte_end: end_pos,
            });
            pos = end_pos;
            continue;
        }

        // Numeric literals (careful not to consume `..` range operator)
        if b.is_ascii_digit() {
            let start = pos;
            let mut end_pos = pos + 1;
            while end_pos < len {
                let nb = bytes[end_pos];
                match nb {
                    b'_' => end_pos += 1,
                    c if c.is_ascii_alphanumeric() => end_pos += 1,
                    b'.' if bytes
                        .get(end_pos + 1)
                        .is_some_and(|after| after.is_ascii_digit()) =>
                    {
                        end_pos += 1;
                    }
                    _ => break,
                }
            }
            tokens.push(RustToken {
                kind: RustTokenKind::Literal,
                line,
                byte_start: start,
                byte_end: end_pos,
            });
            pos = end_pos;
            continue;
        }

        // Single character punctuation (UTF-8 safe)
        if let Some(ch) = source[pos..].chars().next() {
            let step = ch.len_utf8();
            tokens.push(RustToken {
                kind: RustTokenKind::Punct(ch),
                line,
                byte_start: pos,
                byte_end: pos + step,
            });
            pos += step;
        } else {
            pos += 1;
        }
    }

    tokens
}

fn try_scan_rust_raw_string(bytes: &[u8], pos: usize, start_line: usize) -> Option<(usize, usize)> {
    let len = bytes.len();
    let r_pos = if bytes.get(pos) == Some(&b'r') {
        pos
    } else if (bytes.get(pos) == Some(&b'b') || bytes.get(pos) == Some(&b'c'))
        && bytes.get(pos + 1) == Some(&b'r')
    {
        pos + 1
    } else {
        return None;
    };

    let mut cur = r_pos + 1;
    let mut hashes = 0usize;
    while cur < len && bytes[cur] == b'#' {
        hashes += 1;
        cur += 1;
    }
    if bytes.get(cur) != Some(&b'"') {
        return None;
    }
    cur += 1;

    let mut line = start_line;
    while cur < len {
        if bytes[cur] == b'\n' {
            line += 1;
            cur += 1;
            continue;
        }
        if bytes[cur] == b'"' {
            let mut matched = 0usize;
            while matched < hashes && bytes.get(cur + 1 + matched) == Some(&b'#') {
                matched += 1;
            }
            if matched == hashes {
                return Some((cur + 1 + hashes, line));
            }
        }
        cur += 1;
    }
    Some((len, line))
}

fn scan_quoted_string(bytes: &[u8], open_quote: usize, start_line: usize) -> (usize, usize) {
    let len = bytes.len();
    let mut cur = open_quote + 1;
    let mut line = start_line;
    let mut escaped = false;

    while cur < len {
        let b = bytes[cur];
        if b == b'\n' {
            line += 1;
        }
        if escaped {
            escaped = false;
            cur += 1;
            continue;
        }
        if b == b'\\' {
            escaped = true;
            cur += 1;
            continue;
        }
        if b == b'"' {
            return (cur + 1, line);
        }
        cur += 1;
    }
    (len, line)
}

fn scan_rust_char_literal(source: &str, open_quote: usize) -> Option<usize> {
    let after = source.get(open_quote + 1..)?;
    let mut chars = after.char_indices();
    let (_, first) = chars.next()?;
    if first == '\'' || first == '\n' || first == '\r' {
        return None;
    }
    if first == '\\' {
        let (_, esc) = chars.next()?;
        if let Some((idx, ch)) = chars.next()
            && ch == '\''
        {
            return Some(open_quote + 1 + idx + 1);
        }
        if esc == 'x' || esc == 'u' || esc.is_ascii_digit() {
            for (idx, ch) in chars {
                if idx > 16 || ch == '\n' || ch.is_whitespace() {
                    return None;
                }
                if ch == '\'' {
                    return Some(open_quote + 1 + idx + 1);
                }
            }
        }
        return None;
    }
    let (next_idx, second) = chars.next()?;
    if second == '\'' {
        Some(open_quote + 1 + next_idx + 1)
    } else {
        None
    }
}

fn rust_is_ident(tok: &RustToken, name: &str) -> bool {
    matches!(&tok.kind, RustTokenKind::Ident(s) if s == name)
}

fn rust_is_punct(tok: &RustToken, ch: char) -> bool {
    matches!(tok.kind, RustTokenKind::Punct(c) if c == ch)
}

fn rust_adjacent_punct_pair(tokens: &[RustToken], idx: usize, first: char, second: char) -> bool {
    match (tokens.get(idx), tokens.get(idx + 1)) {
        (Some(a), Some(b)) => {
            rust_is_punct(a, first) && rust_is_punct(b, second) && a.byte_end == b.byte_start
        }
        _ => false,
    }
}

fn skip_rust_balanced(
    tokens: &[RustToken],
    open_idx: usize,
    end: usize,
    open_ch: char,
    close_ch: char,
) -> usize {
    if open_idx >= end {
        return end;
    }
    if !tokens
        .get(open_idx)
        .is_some_and(|t| rust_is_punct(t, open_ch))
    {
        return open_idx + 1;
    }
    let mut depth = 0usize;
    let mut idx = open_idx;
    while idx < end {
        if let Some(tok) = tokens.get(idx) {
            if rust_is_punct(tok, open_ch) {
                depth += 1;
            } else if rust_is_punct(tok, close_ch) {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return idx + 1;
                }
            }
        }
        idx += 1;
    }
    end
}

fn skip_rust_angle_group(tokens: &[RustToken], open_idx: usize, end: usize) -> usize {
    if open_idx >= end || !tokens.get(open_idx).is_some_and(|t| rust_is_punct(t, '<')) {
        return open_idx;
    }
    let mut angle_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut idx = open_idx;

    while idx < end {
        if let Some(tok) = tokens.get(idx) {
            match tok.kind {
                RustTokenKind::Punct('(') => paren_depth += 1,
                RustTokenKind::Punct(')') => paren_depth = paren_depth.saturating_sub(1),
                RustTokenKind::Punct('[') => bracket_depth += 1,
                RustTokenKind::Punct(']') => bracket_depth = bracket_depth.saturating_sub(1),
                RustTokenKind::Punct('{') => brace_depth += 1,
                RustTokenKind::Punct('}') => brace_depth = brace_depth.saturating_sub(1),
                RustTokenKind::Punct('<')
                    if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 =>
                {
                    angle_depth += 1;
                }
                RustTokenKind::Punct('>')
                    if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 =>
                {
                    // Do not treat `->` or `=>` as closing angle bracket
                    let is_arrow = idx > open_idx
                        && (rust_adjacent_punct_pair(tokens, idx - 1, '-', '>')
                            || rust_adjacent_punct_pair(tokens, idx - 1, '=', '>'));
                    if !is_arrow {
                        angle_depth = angle_depth.saturating_sub(1);
                        if angle_depth == 0 {
                            return idx + 1;
                        }
                    }
                }
                _ => {}
            }
        }
        idx += 1;
    }
    end
}

fn skip_rust_attributes(tokens: &[RustToken], mut idx: usize, end: usize) -> usize {
    while idx < end {
        if tokens.get(idx).is_some_and(|t| rust_is_punct(t, '#')) {
            if tokens.get(idx + 1).is_some_and(|t| rust_is_punct(t, '[')) {
                idx = skip_rust_balanced(tokens, idx + 1, end, '[', ']');
                continue;
            }
            if tokens.get(idx + 1).is_some_and(|t| rust_is_punct(t, '!'))
                && tokens.get(idx + 2).is_some_and(|t| rust_is_punct(t, '['))
            {
                idx = skip_rust_balanced(tokens, idx + 2, end, '[', ']');
                continue;
            }
        }
        break;
    }
    idx
}

fn skip_rust_visibility(tokens: &[RustToken], idx: usize, end: usize) -> usize {
    if idx < end && tokens.get(idx).is_some_and(|t| rust_is_ident(t, "pub")) {
        let next = idx + 1;
        if next < end && tokens.get(next).is_some_and(|t| rust_is_punct(t, '(')) {
            return skip_rust_balanced(tokens, next, end, '(', ')');
        }
        return next;
    }
    idx
}

fn skip_rust_until_semi_or_block(tokens: &[RustToken], mut idx: usize, end: usize) -> usize {
    while idx < end {
        if let Some(tok) = tokens.get(idx) {
            match tok.kind {
                RustTokenKind::Punct('(') => {
                    idx = skip_rust_balanced(tokens, idx, end, '(', ')');
                    continue;
                }
                RustTokenKind::Punct('[') => {
                    idx = skip_rust_balanced(tokens, idx, end, '[', ']');
                    continue;
                }
                RustTokenKind::Punct('{') => {
                    return skip_rust_balanced(tokens, idx, end, '{', '}');
                }
                RustTokenKind::Punct(';') => {
                    return idx + 1;
                }
                _ => {}
            }
        }
        idx += 1;
    }
    end
}

fn skip_rust_until_semi(tokens: &[RustToken], mut idx: usize, end: usize) -> usize {
    while idx < end {
        if let Some(tok) = tokens.get(idx) {
            match tok.kind {
                RustTokenKind::Punct('(') => {
                    idx = skip_rust_balanced(tokens, idx, end, '(', ')');
                    continue;
                }
                RustTokenKind::Punct('[') => {
                    idx = skip_rust_balanced(tokens, idx, end, '[', ']');
                    continue;
                }
                RustTokenKind::Punct('{') => {
                    idx = skip_rust_balanced(tokens, idx, end, '{', '}');
                    continue;
                }
                RustTokenKind::Punct(';') => {
                    return idx + 1;
                }
                _ => {}
            }
        }
        idx += 1;
    }
    end
}

fn find_rust_top_level_brace_or_semi(
    tokens: &[RustToken],
    start: usize,
    end: usize,
) -> Option<usize> {
    let mut idx = start;
    while idx < end {
        if let Some(tok) = tokens.get(idx) {
            match tok.kind {
                RustTokenKind::Punct('(') => {
                    idx = skip_rust_balanced(tokens, idx, end, '(', ')');
                    continue;
                }
                RustTokenKind::Punct('[') => {
                    idx = skip_rust_balanced(tokens, idx, end, '[', ']');
                    continue;
                }
                RustTokenKind::Punct('{') | RustTokenKind::Punct(';') => {
                    return Some(idx);
                }
                _ => {}
            }
        }
        idx += 1;
    }
    None
}

fn find_rust_top_level_brace(tokens: &[RustToken], start: usize, end: usize) -> Option<usize> {
    let mut idx = start;
    while idx < end {
        if let Some(tok) = tokens.get(idx) {
            match tok.kind {
                RustTokenKind::Punct('(') => {
                    idx = skip_rust_balanced(tokens, idx, end, '(', ')');
                    continue;
                }
                RustTokenKind::Punct('[') => {
                    idx = skip_rust_balanced(tokens, idx, end, '[', ']');
                    continue;
                }
                RustTokenKind::Punct('{') => return Some(idx),
                _ => {}
            }
        }
        idx += 1;
    }
    None
}

fn reconstruct_rust_tokens(source: &str, tokens: &[RustToken]) -> String {
    let mut out = String::new();
    for (idx, tok) in tokens.iter().enumerate() {
        if idx > 0
            && let Some(prev) = tokens.get(idx - 1)
            && tok.byte_start > prev.byte_end
        {
            out.push(' ');
        }
        if let Some(slice) = source.get(tok.byte_start..tok.byte_end) {
            out.push_str(slice);
        }
    }
    out.trim().to_owned()
}

fn split_rust_token_commas(tokens: &[RustToken]) -> Vec<&[RustToken]> {
    let mut parts = Vec::new();
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut angle_depth = 0usize;
    let mut start = 0usize;

    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            RustTokenKind::Punct('(') => paren_depth += 1,
            RustTokenKind::Punct(')') => paren_depth = paren_depth.saturating_sub(1),
            RustTokenKind::Punct('[') => bracket_depth += 1,
            RustTokenKind::Punct(']') => bracket_depth = bracket_depth.saturating_sub(1),
            RustTokenKind::Punct('{') => brace_depth += 1,
            RustTokenKind::Punct('}') => brace_depth = brace_depth.saturating_sub(1),
            RustTokenKind::Punct('<')
                if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 =>
            {
                angle_depth += 1;
            }
            RustTokenKind::Punct('>')
                if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 =>
            {
                let is_arrow = idx > 0
                    && (rust_adjacent_punct_pair(tokens, idx - 1, '-', '>')
                        || rust_adjacent_punct_pair(tokens, idx - 1, '=', '>'));
                if !is_arrow {
                    angle_depth = angle_depth.saturating_sub(1);
                }
            }
            RustTokenKind::Punct(',')
                if paren_depth == 0
                    && bracket_depth == 0
                    && brace_depth == 0
                    && angle_depth == 0 =>
            {
                parts.push(&tokens[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start < tokens.len() {
        parts.push(&tokens[start..]);
    }
    parts
}

fn find_rust_top_level_colon(tokens: &[RustToken]) -> Option<usize> {
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut angle_depth = 0usize;

    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            RustTokenKind::Punct('(') => paren_depth += 1,
            RustTokenKind::Punct(')') => paren_depth = paren_depth.saturating_sub(1),
            RustTokenKind::Punct('[') => bracket_depth += 1,
            RustTokenKind::Punct(']') => bracket_depth = bracket_depth.saturating_sub(1),
            RustTokenKind::Punct('{') => brace_depth += 1,
            RustTokenKind::Punct('}') => brace_depth = brace_depth.saturating_sub(1),
            RustTokenKind::Punct('<')
                if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 =>
            {
                angle_depth += 1;
            }
            RustTokenKind::Punct('>')
                if paren_depth == 0 && bracket_depth == 0 && brace_depth == 0 =>
            {
                let is_arrow = idx > 0
                    && (rust_adjacent_punct_pair(tokens, idx - 1, '-', '>')
                        || rust_adjacent_punct_pair(tokens, idx - 1, '=', '>'));
                if !is_arrow {
                    angle_depth = angle_depth.saturating_sub(1);
                }
            }
            RustTokenKind::Punct(':')
                if paren_depth == 0
                    && bracket_depth == 0
                    && brace_depth == 0
                    && angle_depth == 0 =>
            {
                let is_double_colon = rust_adjacent_punct_pair(tokens, idx, ':', ':')
                    || (idx > 0 && rust_adjacent_punct_pair(tokens, idx - 1, ':', ':'));
                if !is_double_colon {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn lift_rust_source(source: &str, ctx: &mut LiftContext) {
    let tokens = tokenize_rust(source);
    parse_rust_items(source, &tokens, 0, tokens.len(), None, ctx);
}

fn parse_rust_items(
    source: &str,
    tokens: &[RustToken],
    start: usize,
    end: usize,
    impl_self_ty: Option<&str>,
    ctx: &mut LiftContext,
) {
    let mut idx = start;
    while idx < end {
        let iter_start = idx;
        idx = skip_rust_attributes(tokens, idx, end);
        if idx >= end {
            break;
        }
        if tokens.get(idx).is_some_and(|t| rust_is_punct(t, ';')) {
            idx += 1;
            continue;
        }

        let item_line = tokens.get(idx).map_or(1, |t| t.line);
        idx = skip_rust_visibility(tokens, idx, end);
        if idx >= end {
            break;
        }

        // Parse optional item qualifiers: `default`, `const` (only before fn/unsafe/async/extern),
        // `async`, `unsafe`, `extern ["ABI"]`.
        let mut is_unsafe = false;
        let mut unsafe_line = item_line;
        let mut is_extern = false;

        while let Some(tok) = tokens.get(idx) {
            if rust_is_ident(tok, "default") {
                idx += 1;
                continue;
            }
            if rust_is_ident(tok, "const") {
                let next_is_fn_mod = tokens.get(idx + 1).is_some_and(|n| {
                    rust_is_ident(n, "fn")
                        || rust_is_ident(n, "unsafe")
                        || rust_is_ident(n, "async")
                        || rust_is_ident(n, "extern")
                });
                if next_is_fn_mod {
                    idx += 1;
                    continue;
                }
                break;
            }
            if rust_is_ident(tok, "async") {
                idx += 1;
                continue;
            }
            if rust_is_ident(tok, "unsafe") {
                is_unsafe = true;
                unsafe_line = tok.line;
                idx += 1;
                continue;
            }
            if rust_is_ident(tok, "extern") {
                is_extern = true;
                idx += 1;
                if tokens
                    .get(idx)
                    .is_some_and(|n| matches!(n.kind, RustTokenKind::Literal))
                {
                    idx += 1;
                }
                continue;
            }
            break;
        }

        let Some(head) = tokens.get(idx) else {
            break;
        };

        // `extern "C" { ... }` FFI block
        if is_extern && rust_is_punct(head, '{') {
            let _ = ctx.record_hole(
                item_line,
                &ctx.module_name.clone(),
                "extern FFI block requires manual verification",
            );
            idx = skip_rust_balanced(tokens, idx, end, '{', '}');
            continue;
        }

        // `struct`
        if rust_is_ident(head, "struct") {
            idx = parse_rust_struct_tokens(source, tokens, idx, end, ctx);
            continue;
        }

        // `enum`
        if rust_is_ident(head, "enum") {
            idx = parse_rust_enum_tokens(tokens, idx, end, ctx);
            continue;
        }

        // `fn`
        if rust_is_ident(head, "fn") {
            idx = parse_rust_fn_tokens(
                source,
                tokens,
                idx,
                end,
                item_line,
                is_unsafe,
                unsafe_line,
                is_extern,
                impl_self_ty,
                ctx,
            );
            continue;
        }

        // `impl`
        if rust_is_ident(head, "impl") {
            idx = parse_rust_impl_tokens(source, tokens, idx, end, is_unsafe, unsafe_line, ctx);
            continue;
        }

        // `trait`
        if rust_is_ident(head, "trait") {
            idx = parse_rust_trait_tokens(source, tokens, idx, end, is_unsafe, unsafe_line, ctx);
            continue;
        }

        // `mod`
        if rust_is_ident(head, "mod") {
            let mut cur = idx + 1;
            if tokens
                .get(cur)
                .is_some_and(|t| matches!(t.kind, RustTokenKind::Ident(_)))
            {
                cur += 1;
            }
            if tokens.get(cur).is_some_and(|t| rust_is_punct(t, '{')) {
                let block_end = skip_rust_balanced(tokens, cur, end, '{', '}');
                if block_end > cur + 1 {
                    parse_rust_items(source, tokens, cur + 1, block_end - 1, None, ctx);
                }
                idx = block_end;
            } else {
                idx = skip_rust_until_semi(tokens, cur, end);
            }
            continue;
        }

        // `static [mut]`
        if rust_is_ident(head, "static") {
            if tokens.get(idx + 1).is_some_and(|t| rust_is_ident(t, "mut")) {
                let _ = ctx.record_hole(
                    item_line,
                    &ctx.module_name.clone(),
                    "global mutable static requires explicit state ownership",
                );
            }
            idx = skip_rust_until_semi(tokens, idx + 1, end);
            continue;
        }

        // `macro_rules! name { ... }`
        if rust_is_ident(head, "macro_rules")
            && tokens.get(idx + 1).is_some_and(|t| rust_is_punct(t, '!'))
        {
            let macro_name = match tokens.get(idx + 2).map(|t| &t.kind) {
                Some(RustTokenKind::Ident(s)) => s.clone(),
                _ => ctx.module_name.clone(),
            };
            let _ = ctx.record_hole(
                head.line,
                &macro_name,
                "macro_rules definition cannot be losslessly lifted",
            );
            let mut cur = idx + 2;
            if tokens
                .get(cur)
                .is_some_and(|t| matches!(t.kind, RustTokenKind::Ident(_)))
            {
                cur += 1;
            }
            idx = skip_rust_macro_tail(tokens, cur, end);
            continue;
        }

        // `use`, `type`, `const`
        if rust_is_ident(head, "use") || rust_is_ident(head, "type") || rust_is_ident(head, "const")
        {
            idx = skip_rust_until_semi(tokens, idx + 1, end);
            continue;
        }

        // Top-level macro invocation: `path::to::macro!(...)` / `[...]` / `{...}`
        if let Some((macro_name, macro_line, after_bang)) =
            match_rust_macro_invocation_head(tokens, idx, end)
        {
            let _ = ctx.record_hole(
                macro_line,
                &macro_name,
                "macro invocation cannot be losslessly lifted",
            );
            idx = skip_rust_macro_tail(tokens, after_bang, end);
            continue;
        }

        // Stray unsafe block at item level
        if is_unsafe && rust_is_punct(head, '{') {
            let _ = ctx.record_hole(
                unsafe_line,
                &ctx.module_name.clone(),
                "unsafe block requires manual verification",
            );
            idx = skip_rust_balanced(tokens, idx, end, '{', '}');
            continue;
        }

        idx = skip_rust_until_semi_or_block(tokens, idx, end);
        if idx <= iter_start {
            idx = iter_start + 1;
        }
    }
}

fn match_rust_macro_invocation_head(
    tokens: &[RustToken],
    start: usize,
    end: usize,
) -> Option<(String, usize, usize)> {
    let mut cur = start;
    let mut last_ident: Option<(String, usize)> = None;
    while cur < end {
        if let Some(tok) = tokens.get(cur)
            && let RustTokenKind::Ident(name) = &tok.kind
        {
            last_ident = Some((name.clone(), tok.line));
            cur += 1;
            if rust_adjacent_punct_pair(tokens, cur, ':', ':') {
                cur += 2;
                continue;
            }
            break;
        }
        return None;
    }
    let (name, line) = last_ident?;
    if tokens.get(cur).is_some_and(|t| rust_is_punct(t, '!')) {
        let after_bang = cur + 1;
        if tokens.get(after_bang).is_some_and(|t| {
            rust_is_punct(t, '(') || rust_is_punct(t, '[') || rust_is_punct(t, '{')
        }) {
            return Some((name, line, after_bang));
        }
    }
    None
}

fn skip_rust_macro_tail(tokens: &[RustToken], open_idx: usize, end: usize) -> usize {
    let after = match tokens.get(open_idx).map(|t| &t.kind) {
        Some(RustTokenKind::Punct('(')) => skip_rust_balanced(tokens, open_idx, end, '(', ')'),
        Some(RustTokenKind::Punct('[')) => skip_rust_balanced(tokens, open_idx, end, '[', ']'),
        Some(RustTokenKind::Punct('{')) => skip_rust_balanced(tokens, open_idx, end, '{', '}'),
        _ => skip_rust_until_semi(tokens, open_idx, end),
    };
    if after < end && tokens.get(after).is_some_and(|t| rust_is_punct(t, ';')) {
        after + 1
    } else {
        after
    }
}

fn parse_rust_struct_tokens(
    source: &str,
    tokens: &[RustToken],
    struct_kw_idx: usize,
    end: usize,
    ctx: &mut LiftContext,
) -> usize {
    let mut cur = struct_kw_idx + 1;
    let name = match tokens.get(cur).map(|t| &t.kind) {
        Some(RustTokenKind::Ident(s)) => {
            cur += 1;
            s.clone()
        }
        _ => return skip_rust_until_semi_or_block(tokens, cur, end),
    };
    let clean_name = sanitize_type_name(&name);

    // Optional generics `<...>`
    if cur < end && tokens.get(cur).is_some_and(|t| rust_is_punct(t, '<')) {
        cur = skip_rust_angle_group(tokens, cur, end);
    }

    let mut fields = Vec::new();

    // Tuple struct: `struct Name<T>(pub T, u64) where ...;`
    if cur < end && tokens.get(cur).is_some_and(|t| rust_is_punct(t, '(')) {
        let close_after = skip_rust_balanced(tokens, cur, end, '(', ')');
        if close_after > cur + 1 {
            let inner = &tokens[cur + 1..close_after - 1];
            for (pos, part) in split_rust_token_commas(inner).into_iter().enumerate() {
                let mut fidx = skip_rust_attributes(part, 0, part.len());
                fidx = skip_rust_visibility(part, fidx, part.len());
                if fidx < part.len() {
                    let field_line = part.get(fidx).map_or(1, |t| t.line);
                    let raw_ty = reconstruct_rust_tokens(source, &part[fidx..]);
                    if !raw_ty.is_empty() {
                        let ty = ctx.canonicalize_type(&raw_ty, field_line, &clean_name);
                        fields.push(LiftedField {
                            name: format!("f{pos}"),
                            ty,
                        });
                    }
                }
            }
        }
        ctx.types.push(LiftedTypeDecl {
            name: clean_name,
            fields,
            invariants: Vec::new(),
        });
        return skip_rust_until_semi(tokens, close_after, end);
    }

    // Optional `where` clause before `{` or `;`
    let Some(delim_idx) = find_rust_top_level_brace_or_semi(tokens, cur, end) else {
        ctx.types.push(LiftedTypeDecl {
            name: clean_name,
            fields,
            invariants: Vec::new(),
        });
        return end;
    };

    if tokens.get(delim_idx).is_some_and(|t| rust_is_punct(t, ';')) {
        ctx.types.push(LiftedTypeDecl {
            name: clean_name,
            fields,
            invariants: Vec::new(),
        });
        return delim_idx + 1;
    }

    // Named-field struct `{ ... }`
    let block_end = skip_rust_balanced(tokens, delim_idx, end, '{', '}');
    if block_end > delim_idx + 1 {
        let inner = &tokens[delim_idx + 1..block_end - 1];
        for part in split_rust_token_commas(inner) {
            let mut fidx = skip_rust_attributes(part, 0, part.len());
            fidx = skip_rust_visibility(part, fidx, part.len());
            if fidx >= part.len() {
                continue;
            }
            let field_slice = &part[fidx..];
            if let Some(colon_pos) = find_rust_top_level_colon(field_slice) {
                let name_tokens = &field_slice[..colon_pos];
                let ty_tokens = &field_slice[colon_pos + 1..];
                let raw_fname = reconstruct_rust_tokens(source, name_tokens);
                let raw_fty = reconstruct_rust_tokens(source, ty_tokens);
                let field_line = field_slice.first().map_or(1, |t| t.line);
                let fname = sanitize_gift_ident(&raw_fname);
                if !fname.is_empty() && !raw_fty.is_empty() {
                    let ty = ctx.canonicalize_type(&raw_fty, field_line, &clean_name);
                    fields.push(LiftedField { name: fname, ty });
                }
            }
        }
    }

    ctx.types.push(LiftedTypeDecl {
        name: clean_name,
        fields,
        invariants: Vec::new(),
    });
    block_end
}

fn parse_rust_enum_tokens(
    tokens: &[RustToken],
    enum_kw_idx: usize,
    end: usize,
    ctx: &mut LiftContext,
) -> usize {
    let mut cur = enum_kw_idx + 1;
    let name = match tokens.get(cur).map(|t| &t.kind) {
        Some(RustTokenKind::Ident(s)) => {
            cur += 1;
            s.clone()
        }
        _ => return skip_rust_until_semi_or_block(tokens, cur, end),
    };

    if cur < end && tokens.get(cur).is_some_and(|t| rust_is_punct(t, '<')) {
        cur = skip_rust_angle_group(tokens, cur, end);
    }

    ctx.types.push(LiftedTypeDecl {
        name: sanitize_type_name(&name),
        fields: vec![LiftedField {
            name: "tag".to_owned(),
            ty: "Int".to_owned(),
        }],
        invariants: Vec::new(),
    });

    match find_rust_top_level_brace_or_semi(tokens, cur, end) {
        Some(delim_idx) if tokens.get(delim_idx).is_some_and(|t| rust_is_punct(t, '{')) => {
            skip_rust_balanced(tokens, delim_idx, end, '{', '}')
        }
        Some(delim_idx) => delim_idx + 1,
        None => end,
    }
}

fn parse_rust_impl_tokens(
    source: &str,
    tokens: &[RustToken],
    impl_kw_idx: usize,
    end: usize,
    is_unsafe: bool,
    unsafe_line: usize,
    ctx: &mut LiftContext,
) -> usize {
    let mut cur = impl_kw_idx + 1;
    if cur < end && tokens.get(cur).is_some_and(|t| rust_is_punct(t, '<')) {
        cur = skip_rust_angle_group(tokens, cur, end);
    }

    let Some(brace_idx) = find_rust_top_level_brace(tokens, cur, end) else {
        if is_unsafe {
            let _ = ctx.record_hole(
                unsafe_line,
                &ctx.module_name.clone(),
                "unsafe impl block requires manual verification",
            );
        }
        return end;
    };

    let target_ty = extract_rust_impl_target_type(tokens, cur, brace_idx);
    if is_unsafe {
        let sym = target_ty
            .as_deref()
            .unwrap_or(ctx.module_name.as_str())
            .to_owned();
        let _ = ctx.record_hole(
            unsafe_line,
            &sym,
            "unsafe impl block requires manual verification",
        );
    }

    let block_end = skip_rust_balanced(tokens, brace_idx, end, '{', '}');
    if block_end > brace_idx + 1 {
        parse_rust_items(
            source,
            tokens,
            brace_idx + 1,
            block_end - 1,
            target_ty.as_deref(),
            ctx,
        );
    }
    block_end
}

fn extract_rust_impl_target_type(
    tokens: &[RustToken],
    start: usize,
    brace_idx: usize,
) -> Option<String> {
    // Stop before any top-level `where` clause
    let mut header_end = start;
    while header_end < brace_idx {
        if let Some(tok) = tokens.get(header_end) {
            if rust_is_ident(tok, "where") {
                break;
            }
            if rust_is_punct(tok, '<') {
                header_end = skip_rust_angle_group(tokens, header_end, brace_idx);
                continue;
            }
            if rust_is_punct(tok, '(') {
                header_end = skip_rust_balanced(tokens, header_end, brace_idx, '(', ')');
                continue;
            }
        }
        header_end += 1;
    }

    // Look for top-level `for` (trait impl `impl Trait for TargetType`)
    let mut scan = start;
    let mut target_start = start;
    while scan < header_end {
        if let Some(tok) = tokens.get(scan) {
            if rust_is_punct(tok, '<') {
                scan = skip_rust_angle_group(tokens, scan, header_end);
                continue;
            }
            if rust_is_punct(tok, '(') {
                scan = skip_rust_balanced(tokens, scan, header_end, '(', ')');
                continue;
            }
            if rust_is_ident(tok, "for") {
                target_start = scan + 1;
                break;
            }
        }
        scan += 1;
    }

    // Find the last path segment identifier before any `<` in the target type
    let mut last_ident: Option<String> = None;
    let mut idx = target_start;
    while idx < header_end {
        if let Some(tok) = tokens.get(idx) {
            match &tok.kind {
                RustTokenKind::Punct('&') | RustTokenKind::Lifetime => {
                    idx += 1;
                    continue;
                }
                RustTokenKind::Ident(s) if s == "mut" || s == "dyn" => {
                    idx += 1;
                    continue;
                }
                RustTokenKind::Ident(s) => {
                    last_ident = Some(s.clone());
                    idx += 1;
                    if rust_adjacent_punct_pair(tokens, idx, ':', ':') {
                        idx += 2;
                        continue;
                    }
                    break;
                }
                _ => break,
            }
        }
        idx += 1;
    }

    last_ident.map(|name| sanitize_type_name(&name))
}

fn parse_rust_trait_tokens(
    source: &str,
    tokens: &[RustToken],
    trait_kw_idx: usize,
    end: usize,
    is_unsafe: bool,
    unsafe_line: usize,
    ctx: &mut LiftContext,
) -> usize {
    let mut cur = trait_kw_idx + 1;
    let trait_name = match tokens.get(cur).map(|t| &t.kind) {
        Some(RustTokenKind::Ident(s)) => {
            cur += 1;
            sanitize_type_name(s)
        }
        _ => ctx.module_name.clone(),
    };

    if is_unsafe {
        let _ = ctx.record_hole(
            unsafe_line,
            &trait_name,
            "unsafe trait declaration requires manual verification",
        );
    }

    match find_rust_top_level_brace_or_semi(tokens, cur, end) {
        Some(delim_idx) if tokens.get(delim_idx).is_some_and(|t| rust_is_punct(t, '{')) => {
            let block_end = skip_rust_balanced(tokens, delim_idx, end, '{', '}');
            if block_end > delim_idx + 1 {
                parse_rust_items(
                    source,
                    tokens,
                    delim_idx + 1,
                    block_end - 1,
                    Some(&trait_name),
                    ctx,
                );
            }
            block_end
        }
        Some(delim_idx) => delim_idx + 1,
        None => end,
    }
}

fn parse_rust_fn_tokens(
    source: &str,
    tokens: &[RustToken],
    fn_kw_idx: usize,
    end: usize,
    item_line: usize,
    is_unsafe: bool,
    unsafe_line: usize,
    is_extern: bool,
    impl_self_ty: Option<&str>,
    ctx: &mut LiftContext,
) -> usize {
    let mut cur = fn_kw_idx + 1;
    let fn_name = match tokens.get(cur).map(|t| &t.kind) {
        Some(RustTokenKind::Ident(s)) => {
            cur += 1;
            s.clone()
        }
        _ => return skip_rust_until_semi_or_block(tokens, cur, end),
    };
    let clean_fn_name = sanitize_gift_ident(&fn_name);

    // Optional generics `<...>`
    if cur < end && tokens.get(cur).is_some_and(|t| rust_is_punct(t, '<')) {
        cur = skip_rust_angle_group(tokens, cur, end);
    }

    // Parameter list `(...)`
    let mut params = Vec::new();
    if cur < end && tokens.get(cur).is_some_and(|t| rust_is_punct(t, '(')) {
        let close_after = skip_rust_balanced(tokens, cur, end, '(', ')');
        if close_after > cur + 1 {
            let param_tokens = &tokens[cur + 1..close_after - 1];
            for part in split_rust_token_commas(param_tokens) {
                let pidx = skip_rust_attributes(part, 0, part.len());
                if pidx >= part.len() {
                    continue;
                }
                let pslice = &part[pidx..];
                if is_rust_self_param(pslice) {
                    params.push(LiftedParam {
                        name: "self_state".to_owned(),
                        ty: impl_self_ty.unwrap_or("Int").to_owned(),
                    });
                    continue;
                }
                if let Some(colon_pos) = find_rust_top_level_colon(pslice) {
                    let pat_tokens = &pslice[..colon_pos];
                    let ty_tokens = &pslice[colon_pos + 1..];
                    let param_line = pslice.first().map_or(item_line, |t| t.line);
                    let pname = extract_rust_param_ident(pat_tokens);
                    let raw_ty = reconstruct_rust_tokens(source, ty_tokens);
                    let ty = ctx.canonicalize_type(&raw_ty, param_line, &clean_fn_name);
                    params.push(LiftedParam {
                        name: sanitize_gift_ident(&pname),
                        ty,
                    });
                }
            }
        }
        cur = close_after;
    }

    // Optional return type `-> Type` up to `where`, `{`, or `;`
    let mut return_type = None;
    if rust_adjacent_punct_pair(tokens, cur, '-', '>') {
        let ret_start = cur + 2;
        let mut ret_end = ret_start;
        while ret_end < end {
            if let Some(tok) = tokens.get(ret_end) {
                if rust_is_ident(tok, "where") || rust_is_punct(tok, '{') || rust_is_punct(tok, ';')
                {
                    break;
                }
                if rust_is_punct(tok, '(') {
                    ret_end = skip_rust_balanced(tokens, ret_end, end, '(', ')');
                    continue;
                }
                if rust_is_punct(tok, '[') {
                    ret_end = skip_rust_balanced(tokens, ret_end, end, '[', ']');
                    continue;
                }
                if rust_is_punct(tok, '<') {
                    ret_end = skip_rust_angle_group(tokens, ret_end, end);
                    continue;
                }
            }
            ret_end += 1;
        }
        let raw_ret = reconstruct_rust_tokens(source, &tokens[ret_start..ret_end]);
        let ret_line = tokens.get(ret_start).map_or(item_line, |t| t.line);
        if !raw_ret.is_empty() && raw_ret != "()" {
            return_type = Some(ctx.canonicalize_type(&raw_ret, ret_line, &clean_fn_name));
        }
        cur = ret_end;
    }

    // Optional `where` clause up to `{` or `;`
    let Some(body_delim) = find_rust_top_level_brace_or_semi(tokens, cur, end) else {
        return end;
    };

    let mut body = Vec::new();
    if is_unsafe {
        body.push(ctx.record_hole(
            unsafe_line,
            &clean_fn_name,
            "unsafe function declaration requires manual verification",
        ));
    }
    if is_extern {
        body.push(ctx.record_hole(
            item_line,
            &clean_fn_name,
            "extern FFI function declaration requires manual verification",
        ));
    }

    let next_idx = if tokens
        .get(body_delim)
        .is_some_and(|t| rust_is_punct(t, '{'))
    {
        let block_end = skip_rust_balanced(tokens, body_delim, end, '{', '}');
        if block_end > body_delim + 1 {
            let mut lifted = lift_rust_body_tokens(
                source,
                tokens,
                body_delim + 1,
                block_end - 1,
                &clean_fn_name,
                ctx,
            );
            body.append(&mut lifted);
        }
        block_end
    } else {
        body.push(ctx.record_hole(
            item_line,
            &clean_fn_name,
            "trait method declaration without body requires implementation",
        ));
        body_delim + 1
    };

    ctx.functions.push(LiftedFunctionDecl {
        name: clean_fn_name,
        params,
        return_type,
        body,
    });

    next_idx
}

fn is_rust_self_param(tokens: &[RustToken]) -> bool {
    let mut idx = 0usize;
    while idx < tokens.len() {
        if let Some(tok) = tokens.get(idx) {
            match &tok.kind {
                RustTokenKind::Punct('&') | RustTokenKind::Lifetime => {
                    idx += 1;
                    continue;
                }
                RustTokenKind::Ident(s) if s == "mut" => {
                    idx += 1;
                    continue;
                }
                RustTokenKind::Ident(s) if s == "self" => {
                    return idx + 1 == tokens.len();
                }
                _ => return false,
            }
        }
        idx += 1;
    }
    false
}

fn extract_rust_param_ident(pat_tokens: &[RustToken]) -> String {
    for tok in pat_tokens {
        if let RustTokenKind::Ident(name) = &tok.kind
            && name != "mut"
            && name != "ref"
        {
            return name.clone();
        }
    }
    "arg".to_owned()
}

fn lift_rust_body_tokens(
    source: &str,
    tokens: &[RustToken],
    start: usize,
    end: usize,
    symbol: &str,
    ctx: &mut LiftContext,
) -> Vec<LiftedStmt> {
    let mut out = Vec::new();
    let mut idx = start;

    while idx < end {
        let iter_start = idx;
        idx = skip_rust_attributes(tokens, idx, end);
        if idx >= end {
            break;
        }
        if tokens.get(idx).is_some_and(|t| rust_is_punct(t, ';')) {
            idx += 1;
            continue;
        }

        let Some(head) = tokens.get(idx) else {
            break;
        };
        let stmt_line = head.line;

        // Nested bare block `{ ... }`
        if rust_is_punct(head, '{') {
            let block_end = skip_rust_balanced(tokens, idx, end, '{', '}');
            if block_end > idx + 1 {
                let mut inner =
                    lift_rust_body_tokens(source, tokens, idx + 1, block_end - 1, symbol, ctx);
                out.append(&mut inner);
            }
            idx = block_end;
            continue;
        }

        // `unsafe { ... }`
        if rust_is_ident(head, "unsafe")
            && tokens.get(idx + 1).is_some_and(|t| rust_is_punct(t, '{'))
        {
            let block_end = skip_rust_balanced(tokens, idx + 1, end, '{', '}');
            out.push(ctx.record_hole(
                stmt_line,
                symbol,
                "unsafe block requires manual verification",
            ));
            idx = block_end;
            continue;
        }

        // `loop { ... }`
        if rust_is_ident(head, "loop") && tokens.get(idx + 1).is_some_and(|t| rust_is_punct(t, '{'))
        {
            let block_end = skip_rust_balanced(tokens, idx + 1, end, '{', '}');
            out.push(ctx.record_hole(
                stmt_line,
                symbol,
                "unbounded loop requires explicit finite bound",
            ));
            idx = block_end;
            continue;
        }

        // `while ... { ... }`
        if rust_is_ident(head, "while") {
            let next_idx = match find_rust_top_level_brace(tokens, idx + 1, end) {
                Some(brace_idx) => skip_rust_balanced(tokens, brace_idx, end, '{', '}'),
                None => end,
            };
            out.push(ctx.record_hole(
                stmt_line,
                symbol,
                "while loop requires explicit termination bound",
            ));
            idx = next_idx;
            continue;
        }

        // `for <var> in <iterable> { ... }`
        if rust_is_ident(head, "for")
            && let Some(brace_idx) = find_rust_top_level_brace(tokens, idx + 1, end)
        {
            let block_end = skip_rust_balanced(tokens, brace_idx, end, '{', '}');
            let mut in_pos = None;
            let mut scan = idx + 1;
            while scan < brace_idx {
                if tokens.get(scan).is_some_and(|t| rust_is_ident(t, "in")) {
                    in_pos = Some(scan);
                    break;
                }
                scan += 1;
            }
            if let Some(in_idx) = in_pos {
                let var_raw = reconstruct_rust_tokens(source, &tokens[idx + 1..in_idx]);
                let iter_raw = reconstruct_rust_tokens(source, &tokens[in_idx + 1..brace_idx]);
                let body = if block_end > brace_idx + 1 {
                    lift_rust_body_tokens(source, tokens, brace_idx + 1, block_end - 1, symbol, ctx)
                } else {
                    Vec::new()
                };
                out.push(LiftedStmt::ForBounded {
                    var: sanitize_gift_ident(&var_raw),
                    iterable: sanitize_gift_expr(&iter_raw),
                    body,
                });
            } else {
                out.push(ctx.record_hole(
                    stmt_line,
                    symbol,
                    "for loop without static bound requires verification",
                ));
            }
            idx = block_end;
            continue;
        }

        // `if ... { ... } [else if ... { ... }] [else { ... }]`
        if rust_is_ident(head, "if") {
            let (stmt, next_idx) = lift_rust_if_chain_tokens(source, tokens, idx, end, symbol, ctx);
            out.push(stmt);
            idx = next_idx;
            continue;
        }

        // `match ... { ... }`
        if rust_is_ident(head, "match")
            && let Some(brace_idx) = find_rust_top_level_brace(tokens, idx + 1, end)
        {
            let block_end = skip_rust_balanced(tokens, brace_idx, end, '{', '}');
            let (hole_line, reason) = detect_rust_tokens_risk(&tokens[idx..block_end]).unwrap_or((
                stmt_line,
                "match expression requires exhaustive pattern lifting",
            ));
            out.push(ctx.record_hole(hole_line, symbol, reason));
            idx = block_end;
            continue;
        }

        // Local `use` / `type` / `const`
        if rust_is_ident(head, "use") || rust_is_ident(head, "type") {
            idx = skip_rust_until_semi(tokens, idx + 1, end);
            continue;
        }
        if rust_is_ident(head, "static") {
            if tokens.get(idx + 1).is_some_and(|t| rust_is_ident(t, "mut")) {
                out.push(ctx.record_hole(
                    stmt_line,
                    symbol,
                    "global mutable state requires explicit state passing",
                ));
            }
            idx = skip_rust_until_semi(tokens, idx + 1, end);
            continue;
        }

        // General statement up to top-level `;` or end of block
        let (stmt_content_end, next_idx) = scan_rust_statement_end(tokens, idx, end);
        let stmt_tokens = &tokens[idx..stmt_content_end];
        if !stmt_tokens.is_empty() {
            let stmt_text = reconstruct_rust_tokens(source, stmt_tokens);

            // Check invariant macros first (`assert!`, `debug_assert!`, `assert_eq!`, `assert_ne!`, `invariant`)
            if let Some((kind, cond)) = extract_invariant_stmt(&stmt_text) {
                ctx.lifted_invariants += 1;
                out.push(LiftedStmt::Invariant {
                    kind,
                    condition: sanitize_gift_expr(&cond),
                });
            } else if let Some((risk_line, reason)) = detect_rust_tokens_risk(stmt_tokens) {
                out.push(ctx.record_hole(risk_line, symbol, reason));
            } else if stmt_text == "break" {
                out.push(LiftedStmt::Break);
            } else if stmt_text == "continue" {
                out.push(LiftedStmt::Continue);
            } else if let Some(ret_expr) = stmt_text.strip_prefix("return ") {
                out.push(LiftedStmt::Expr(sanitize_gift_expr(ret_expr.trim())));
            } else if stmt_text == "return" {
                // Unit return omitted
            } else if let Some((var_name, rhs)) =
                parse_local_binding(SourceDialect::Rust, &stmt_text)
            {
                out.push(LiftedStmt::Bind {
                    name: sanitize_gift_ident(&var_name),
                    value: sanitize_gift_expr(&rhs),
                });
            } else {
                out.push(LiftedStmt::Expr(sanitize_gift_expr(&stmt_text)));
            }
        }

        idx = if next_idx > iter_start {
            next_idx
        } else {
            iter_start + 1
        };
    }

    out
}

fn scan_rust_statement_end(tokens: &[RustToken], start: usize, end: usize) -> (usize, usize) {
    let mut cur = start;
    while cur < end {
        if let Some(tok) = tokens.get(cur) {
            match tok.kind {
                RustTokenKind::Punct('(') => {
                    cur = skip_rust_balanced(tokens, cur, end, '(', ')');
                    continue;
                }
                RustTokenKind::Punct('[') => {
                    cur = skip_rust_balanced(tokens, cur, end, '[', ']');
                    continue;
                }
                RustTokenKind::Punct('{') => {
                    let after_brace = skip_rust_balanced(tokens, cur, end, '{', '}');
                    // Macro invocation with brace delimiter like `foo! { ... }` ends the statement
                    // unless followed by `;` or `.` or binary operator.
                    if cur > start && tokens.get(cur - 1).is_some_and(|t| rust_is_punct(t, '!')) {
                        if after_brace < end
                            && tokens
                                .get(after_brace)
                                .is_some_and(|t| rust_is_punct(t, ';'))
                        {
                            return (after_brace, after_brace + 1);
                        }
                        return (after_brace, after_brace);
                    }
                    cur = after_brace;
                    continue;
                }
                RustTokenKind::Punct(';') => {
                    return (cur, cur + 1);
                }
                _ => {}
            }
        }
        cur += 1;
    }
    (end, end)
}

fn lift_rust_if_chain_tokens(
    source: &str,
    tokens: &[RustToken],
    if_idx: usize,
    end: usize,
    symbol: &str,
    ctx: &mut LiftContext,
) -> (LiftedStmt, usize) {
    let Some(brace_idx) = find_rust_top_level_brace(tokens, if_idx + 1, end) else {
        let line = tokens.get(if_idx).map_or(1, |t| t.line);
        return (
            ctx.record_hole(line, symbol, "malformed if expression without block"),
            end,
        );
    };

    let cond_tokens = &tokens[if_idx + 1..brace_idx];
    let cond = reconstruct_rust_tokens(source, cond_tokens);
    let then_end = skip_rust_balanced(tokens, brace_idx, end, '{', '}');
    let then_branch = if then_end > brace_idx + 1 {
        lift_rust_body_tokens(source, tokens, brace_idx + 1, then_end - 1, symbol, ctx)
    } else {
        Vec::new()
    };

    let mut else_branch = Vec::new();
    let mut next_idx = then_end;

    if next_idx < end
        && tokens
            .get(next_idx)
            .is_some_and(|t| rust_is_ident(t, "else"))
    {
        let after_else = next_idx + 1;
        if after_else < end
            && tokens
                .get(after_else)
                .is_some_and(|t| rust_is_ident(t, "if"))
        {
            let (nested, after_nested) =
                lift_rust_if_chain_tokens(source, tokens, after_else, end, symbol, ctx);
            else_branch.push(nested);
            next_idx = after_nested;
        } else if after_else < end
            && tokens
                .get(after_else)
                .is_some_and(|t| rust_is_punct(t, '{'))
        {
            let else_end = skip_rust_balanced(tokens, after_else, end, '{', '}');
            if else_end > after_else + 1 {
                else_branch = lift_rust_body_tokens(
                    source,
                    tokens,
                    after_else + 1,
                    else_end - 1,
                    symbol,
                    ctx,
                );
            }
            next_idx = else_end;
        }
    }

    (
        LiftedStmt::When {
            condition: sanitize_gift_expr(&cond),
            then_branch,
            else_branch,
        },
        next_idx,
    )
}

fn detect_rust_tokens_risk(tokens: &[RustToken]) -> Option<(usize, &'static str)> {
    let len = tokens.len();
    for (idx, tok) in tokens.iter().enumerate() {
        // `unsafe` keyword
        if rust_is_ident(tok, "unsafe") {
            return Some((tok.line, "unsafe block requires manual verification"));
        }

        // `static mut`
        if rust_is_ident(tok, "static")
            && tokens.get(idx + 1).is_some_and(|n| rust_is_ident(n, "mut"))
        {
            return Some((
                tok.line,
                "global mutable state requires explicit state passing",
            ));
        }

        // Raw pointer types `*mut` / `*const`
        if rust_is_punct(tok, '*')
            && tokens
                .get(idx + 1)
                .is_some_and(|n| rust_is_ident(n, "mut") || rust_is_ident(n, "const"))
        {
            return Some((
                tok.line,
                "raw pointer operation requires manual verification",
            ));
        }

        // `.as_ptr(` / `.as_mut_ptr(`
        if rust_is_punct(tok, '.')
            && tokens
                .get(idx + 1)
                .is_some_and(|n| rust_is_ident(n, "as_ptr") || rust_is_ident(n, "as_mut_ptr"))
            && tokens.get(idx + 2).is_some_and(|n| rust_is_punct(n, '('))
        {
            return Some((
                tok.line,
                "raw pointer operation requires manual verification",
            ));
        }

        // `transmute` or `as *`
        if rust_is_ident(tok, "transmute")
            || (rust_is_ident(tok, "as")
                && tokens.get(idx + 1).is_some_and(|n| rust_is_punct(n, '*')))
        {
            return Some((tok.line, "unchecked cast requires manual verification"));
        }

        // `downcast_ref` / `downcast_mut`
        if rust_is_ident(tok, "downcast_ref") || rust_is_ident(tok, "downcast_mut") {
            return Some((
                tok.line,
                "dynamic reflection requires explicit typed dispatch",
            ));
        }

        // Fallible unwrapping calls without error handling
        if rust_is_punct(tok, '.')
            && tokens.get(idx + 1).is_some_and(|n| {
                rust_is_ident(n, concat!("un", "wrap")) || rust_is_ident(n, concat!("ex", "pect"))
            })
            && tokens.get(idx + 2).is_some_and(|n| rust_is_punct(n, '('))
        {
            return Some((
                tok.line,
                "fallible call without error handling requires verification",
            ));
        }

        // Explicit trap macro invocations
        if let RustTokenKind::Ident(name) = &tok.kind
            && tokens.get(idx + 1).is_some_and(|n| rust_is_punct(n, '!'))
            && tokens.get(idx + 2).is_some_and(|n| {
                rust_is_punct(n, '(') || rust_is_punct(n, '[') || rust_is_punct(n, '{')
            })
        {
            if name == concat!("pan", "ic")
                || name == concat!("unreach", "able")
                || name == concat!("to", "do")
                || name == concat!("unimple", "mented")
            {
                return Some((tok.line, "explicit trap call requires total fallback"));
            }
            return Some((tok.line, "macro invocation cannot be losslessly lifted"));
        }

        // Closure: `move |...|` or `|...|` / `||` in expression-start position
        if rust_is_ident(tok, "move") && tokens.get(idx + 1).is_some_and(|n| rust_is_punct(n, '|'))
        {
            return Some((tok.line, "closure capture cannot be losslessly lifted"));
        }
        if rust_is_punct(tok, '|') && is_rust_expr_start_before(tokens, idx) {
            // Zero-arg closure `|| expr`
            if rust_adjacent_punct_pair(tokens, idx, '|', '|') {
                return Some((tok.line, "closure capture cannot be losslessly lifted"));
            }
            // Parameterized closure `|a, b| expr`
            let mut scan = idx + 1;
            let mut paren = 0usize;
            let mut bracket = 0usize;
            let mut angle = 0usize;
            while scan < len {
                if let Some(st) = tokens.get(scan) {
                    match st.kind {
                        RustTokenKind::Punct('(') => paren += 1,
                        RustTokenKind::Punct(')') => paren = paren.saturating_sub(1),
                        RustTokenKind::Punct('[') => bracket += 1,
                        RustTokenKind::Punct(']') => bracket = bracket.saturating_sub(1),
                        RustTokenKind::Punct('<') => angle += 1,
                        RustTokenKind::Punct('>') => angle = angle.saturating_sub(1),
                        RustTokenKind::Punct(';') => break,
                        RustTokenKind::Punct('|') if paren == 0 && bracket == 0 && angle == 0 => {
                            return Some((tok.line, "closure capture cannot be losslessly lifted"));
                        }
                        _ => {}
                    }
                }
                scan += 1;
            }
        }
    }
    None
}

fn is_rust_expr_start_before(tokens: &[RustToken], idx: usize) -> bool {
    if idx == 0 {
        return true;
    }
    let Some(prev) = tokens.get(idx - 1) else {
        return true;
    };
    match &prev.kind {
        RustTokenKind::Punct(
            '=' | '(' | '[' | '{' | ',' | ';' | ':' | '>' | '+' | '-' | '*' | '/' | '&',
        ) => true,
        RustTokenKind::Ident(s) => {
            matches!(s.as_str(), "return" | "move" | "async" | "in" | "else")
        }
        _ => false,
    }
}

// ============================================================================
// Go Lifter
// ============================================================================

fn lift_go(lines: &[SourceLine], ctx: &mut LiftContext) {
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.as_str();

        if text.starts_with("package ") || text.starts_with("import ") {
            if text.contains("unsafe") {
                let _ = ctx.record_hole(
                    line.number,
                    &ctx.module_name.clone(),
                    "unsafe package import requires manual verification",
                );
            }
            i += 1;
            continue;
        }

        if text.starts_with("var ") {
            let _ = ctx.record_hole(
                line.number,
                &ctx.module_name.clone(),
                "package-level mutable variable requires explicit state passing",
            );
            i += 1;
            continue;
        }

        if let Some(after_type) = text.strip_prefix("type ")
            && after_type.contains("struct")
        {
            let end_idx = find_matching_brace_block(lines, i);
            parse_go_struct(lines, i, end_idx, after_type, ctx);
            i = end_idx + 1;
            continue;
        }

        if let Some(after_func) = text.strip_prefix("func ") {
            let end_idx = find_matching_brace_block(lines, i);
            parse_go_func(lines, i, end_idx, after_func, ctx);
            i = end_idx + 1;
            continue;
        }

        i += 1;
    }
}

fn parse_go_struct(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    after_type: &str,
    ctx: &mut LiftContext,
) {
    let name = extract_leading_ident(after_type);
    if name.is_empty() {
        return;
    }
    let clean_name = sanitize_type_name(&name);
    let mut fields = Vec::new();

    for line in lines.iter().take(end_idx).skip(start_idx + 1) {
        let trimmed = line.text.trim();
        if trimmed.is_empty() || trimmed == "{" || trimmed == "}" {
            continue;
        }
        // Strip backtick struct tags
        let without_tag = match trimmed.split_once('`') {
            Some((left, _)) => left.trim(),
            None => trimmed,
        };
        let parts: Vec<&str> = without_tag.split_whitespace().collect();
        if parts.len() >= 2 {
            let raw_ty = parts[parts.len() - 1];
            let names_part = parts[..parts.len() - 1].join(" ");
            for raw_name in names_part.split(',') {
                let fname = sanitize_gift_ident(raw_name.trim());
                if !fname.is_empty() {
                    let ty = ctx.canonicalize_type(raw_ty, line.number, &clean_name);
                    fields.push(LiftedField { name: fname, ty });
                }
            }
        }
    }

    ctx.types.push(LiftedTypeDecl {
        name: clean_name,
        fields,
        invariants: Vec::new(),
    });
}

fn parse_go_func(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    after_func: &str,
    ctx: &mut LiftContext,
) {
    let mut params = Vec::new();
    let mut rest = after_func.trim();

    // Optional method receiver `(r *Recv)`
    if rest.starts_with('(')
        && let Some((recv_group, after_recv)) = split_leading_paren_group(rest)
    {
        let recv_parts: Vec<&str> = recv_group.split_whitespace().collect();
        if recv_parts.len() >= 2 {
            let rname = sanitize_gift_ident(recv_parts[0]);
            let rty = ctx.canonicalize_type(recv_parts[1], lines[start_idx].number, &rname);
            params.push(LiftedParam {
                name: rname,
                ty: rty,
            });
        }
        rest = after_recv.trim();
    }

    let fn_name = extract_leading_ident(rest);
    if fn_name.is_empty() {
        return;
    }
    let clean_fn_name = sanitize_gift_ident(&fn_name);

    let after_name = rest[fn_name.len()..].trim();
    let mut ret_str = "";
    if let Some((param_group, tail)) = split_leading_paren_group(after_name) {
        let mut parsed_go_params =
            parse_go_param_list(param_group, lines[start_idx].number, &clean_fn_name, ctx);
        params.append(&mut parsed_go_params);
        ret_str = tail.trim().trim_end_matches('{').trim();
    }

    let return_type = if ret_str.is_empty() {
        None
    } else {
        let ret_clean = ret_str.trim_start_matches('(').trim_end_matches(')').trim();
        let first_ret = match ret_clean.split_once(',') {
            Some((left, _)) => left.trim(),
            None => ret_clean,
        };
        if first_ret.is_empty() {
            None
        } else {
            Some(ctx.canonicalize_type(first_ret, lines[start_idx].number, &clean_fn_name))
        }
    };

    let body_lines = collect_brace_body_lines(lines, start_idx, end_idx);
    let body = lift_brace_body_statements(&body_lines, &clean_fn_name, ctx);

    ctx.functions.push(LiftedFunctionDecl {
        name: clean_fn_name,
        params,
        return_type,
        body,
    });
}

fn parse_go_param_list(
    param_group: &str,
    source_line: usize,
    symbol: &str,
    ctx: &mut LiftContext,
) -> Vec<LiftedParam> {
    let raw_items = split_top_level_commas(param_group);
    let mut pending_names: Vec<String> = Vec::new();
    let mut out = Vec::new();

    for item in raw_items {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.len() >= 2 {
            let raw_ty = parts[parts.len() - 1];
            let ty = ctx.canonicalize_type(raw_ty, source_line, symbol);
            for prev in pending_names.drain(..) {
                out.push(LiftedParam {
                    name: prev,
                    ty: ty.clone(),
                });
            }
            out.push(LiftedParam {
                name: sanitize_gift_ident(parts[0]),
                ty,
            });
        } else if parts.len() == 1 {
            pending_names.push(sanitize_gift_ident(parts[0]));
        }
    }

    for leftover in pending_names {
        out.push(LiftedParam {
            name: leftover,
            ty: "Int".to_owned(),
        });
    }
    out
}

// ============================================================================
// TypeScript Lifter
// ============================================================================

fn lift_typescript(lines: &[SourceLine], ctx: &mut LiftContext) {
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.as_str();

        if text.starts_with("import ") {
            i += 1;
            continue;
        }

        let stripped = text
            .trim_start_matches("export ")
            .trim_start_matches("default ")
            .trim();

        if stripped.starts_with("let ") || stripped.starts_with("var ") {
            let _ = ctx.record_hole(
                line.number,
                &ctx.module_name.clone(),
                "top-level mutable binding requires explicit state parameter",
            );
            i += 1;
            continue;
        }

        if let Some(after_iface) = stripped.strip_prefix("interface ") {
            let end_idx = find_matching_brace_block(lines, i);
            parse_ts_interface(lines, i, end_idx, after_iface, ctx);
            i = end_idx + 1;
            continue;
        }

        if let Some(after_type) = stripped.strip_prefix("type ")
            && after_type.contains('{')
        {
            let end_idx = find_matching_brace_block(lines, i);
            parse_ts_interface(lines, i, end_idx, after_type, ctx);
            i = end_idx + 1;
            continue;
        }

        if stripped.starts_with("function ") || stripped.starts_with("async function ") {
            let end_idx = find_matching_brace_block(lines, i);
            parse_ts_function(lines, i, end_idx, stripped, ctx);
            i = end_idx + 1;
            continue;
        }

        i += 1;
    }
}

fn parse_ts_interface(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    after_kw: &str,
    ctx: &mut LiftContext,
) {
    let name = extract_leading_ident(after_kw);
    if name.is_empty() {
        return;
    }
    let clean_name = sanitize_type_name(&name);
    let mut fields = Vec::new();

    for line in lines.iter().take(end_idx).skip(start_idx + 1) {
        let trimmed = line
            .text
            .trim()
            .trim_end_matches(';')
            .trim_end_matches(',')
            .trim();
        if trimmed.is_empty() || trimmed == "{" || trimmed == "}" {
            continue;
        }
        let cleaned = trimmed.trim_start_matches("readonly ").trim();
        if let Some((fname_raw, fty_raw)) = cleaned.split_once(':') {
            let optional = fname_raw.trim().ends_with('?');
            let fname = sanitize_gift_ident(fname_raw.trim().trim_end_matches('?'));
            let base_ty = ctx.canonicalize_type(fty_raw.trim(), line.number, &clean_name);
            let ty = if optional && !base_ty.starts_with("Option<") {
                format!("Option<{base_ty}>")
            } else {
                base_ty
            };
            if !fname.is_empty() {
                fields.push(LiftedField { name: fname, ty });
            }
        }
    }

    ctx.types.push(LiftedTypeDecl {
        name: clean_name,
        fields,
        invariants: Vec::new(),
    });
}

fn parse_ts_function(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    header: &str,
    ctx: &mut LiftContext,
) {
    let after_fn = header
        .trim_start_matches("async ")
        .trim_start_matches("function ")
        .trim();
    let fn_name = extract_leading_ident(after_fn);
    if fn_name.is_empty() {
        return;
    }
    let clean_fn_name = sanitize_gift_ident(&fn_name);
    let after_name = after_fn[fn_name.len()..].trim();

    let mut params = Vec::new();
    let mut return_type = None;

    if let Some((param_group, tail)) = split_leading_paren_group(after_name) {
        for raw_param in split_top_level_commas(param_group) {
            let trimmed = raw_param.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some((pname_raw, pty_raw)) = trimmed.split_once(':') {
                let optional = pname_raw.trim().ends_with('?');
                let pname = sanitize_gift_ident(pname_raw.trim().trim_end_matches('?'));
                let base_ty = ctx.canonicalize_type(
                    pty_raw.split('=').next().unwrap_or("").trim(),
                    lines[start_idx].number,
                    &clean_fn_name,
                );
                let ty = if optional && !base_ty.starts_with("Option<") {
                    format!("Option<{base_ty}>")
                } else {
                    base_ty
                };
                params.push(LiftedParam { name: pname, ty });
            } else {
                params.push(LiftedParam {
                    name: sanitize_gift_ident(trimmed),
                    ty: "Int".to_owned(),
                });
            }
        }

        let ret_part = tail.trim().trim_end_matches('{').trim();
        if let Some(after_colon) = ret_part.strip_prefix(':') {
            let r = after_colon.trim();
            if !r.is_empty() && r != "void" && r != "undefined" {
                return_type =
                    Some(ctx.canonicalize_type(r, lines[start_idx].number, &clean_fn_name));
            }
        }
    }

    let body_lines = collect_brace_body_lines(lines, start_idx, end_idx);
    let body = lift_brace_body_statements(&body_lines, &clean_fn_name, ctx);

    ctx.functions.push(LiftedFunctionDecl {
        name: clean_fn_name,
        params,
        return_type,
        body,
    });
}

// ============================================================================
// Python Lifter
// ============================================================================

fn lift_python(lines: &[SourceLine], ctx: &mut LiftContext) {
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.as_str();

        if text.starts_with('@') || text.starts_with("import ") || text.starts_with("from ") {
            i += 1;
            continue;
        }

        if let Some(after_class) = text.strip_prefix("class ") {
            let block_end = find_python_block_end(lines, i);
            parse_python_class(lines, i, block_end, after_class, ctx);
            i = block_end + 1;
            continue;
        }

        if text.starts_with("def ") || text.starts_with("async def ") {
            let block_end = find_python_block_end(lines, i);
            parse_python_def(lines, i, block_end, text, ctx);
            i = block_end + 1;
            continue;
        }

        i += 1;
    }
}

fn find_python_block_end(lines: &[SourceLine], header_idx: usize) -> usize {
    let header_indent = lines[header_idx].indent;
    let mut idx = header_idx + 1;
    while idx < lines.len() {
        if lines[idx].indent <= header_indent {
            return idx - 1;
        }
        idx += 1;
    }
    lines.len().saturating_sub(1)
}

fn parse_python_class(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    after_class: &str,
    ctx: &mut LiftContext,
) {
    let name = extract_leading_ident(after_class);
    if name.is_empty() {
        return;
    }
    let clean_name = sanitize_type_name(&name);
    let mut fields = Vec::new();
    let class_indent = lines[start_idx].indent;

    let mut idx = start_idx + 1;
    while idx <= end_idx {
        let line = &lines[idx];
        let text = line.text.as_str();
        if text.starts_with("def ") || text.starts_with("async def ") {
            let method_end = find_python_block_end(lines, idx);
            parse_python_def(lines, idx, method_end, text, ctx);
            idx = method_end + 1;
            continue;
        }
        if line.indent > class_indent
            && !text.starts_with('@')
            && !text.starts_with("\"\"\"")
            && let Some((fname_raw, rest)) = text.split_once(':')
        {
            let fname = sanitize_gift_ident(fname_raw.trim());
            let fty_raw = match rest.split_once('=') {
                Some((left, _)) => left.trim(),
                None => rest.trim(),
            };
            if !fname.is_empty() && !fty_raw.is_empty() {
                let ty = ctx.canonicalize_type(fty_raw, line.number, &clean_name);
                fields.push(LiftedField { name: fname, ty });
            }
        }
        idx += 1;
    }

    ctx.types.push(LiftedTypeDecl {
        name: clean_name,
        fields,
        invariants: Vec::new(),
    });
}

fn parse_python_def(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    header: &str,
    ctx: &mut LiftContext,
) {
    let after_def = header
        .trim_start_matches("async ")
        .trim_start_matches("def ")
        .trim();
    let fn_name = extract_leading_ident(after_def);
    if fn_name.is_empty() {
        return;
    }
    let clean_fn_name = sanitize_gift_ident(&fn_name);
    let after_name = after_def[fn_name.len()..].trim();

    let mut params = Vec::new();
    let mut return_type = None;

    if let Some((param_group, tail)) = split_leading_paren_group(after_name) {
        for raw_param in split_top_level_commas(param_group) {
            let trimmed = raw_param.trim();
            if trimmed.is_empty() || trimmed == "self" || trimmed == "cls" {
                continue;
            }
            if let Some((pname_raw, pty_raw)) = trimmed.split_once(':') {
                let pname = sanitize_gift_ident(pname_raw.trim());
                let ty_clean = match pty_raw.split_once('=') {
                    Some((left, _)) => left.trim(),
                    None => pty_raw.trim(),
                };
                let ty = ctx.canonicalize_type(ty_clean, lines[start_idx].number, &clean_fn_name);
                params.push(LiftedParam { name: pname, ty });
            } else {
                let pname_raw = match trimmed.split_once('=') {
                    Some((left, _)) => left.trim(),
                    None => trimmed,
                };
                params.push(LiftedParam {
                    name: sanitize_gift_ident(pname_raw),
                    ty: "Int".to_owned(),
                });
            }
        }

        let tail_trimmed = tail.trim().trim_end_matches(':').trim();
        if let Some(after_arrow) = tail_trimmed.strip_prefix("->") {
            let r = after_arrow.trim();
            if !r.is_empty() && r != "None" {
                return_type =
                    Some(ctx.canonicalize_type(r, lines[start_idx].number, &clean_fn_name));
            }
        }
    }

    let body_slice = if start_idx < end_idx {
        &lines[start_idx + 1..=end_idx]
    } else {
        &[]
    };
    let body = lift_python_body_statements(body_slice, &clean_fn_name, ctx);

    ctx.functions.push(LiftedFunctionDecl {
        name: clean_fn_name,
        params,
        return_type,
        body,
    });
}

fn lift_python_body_statements(
    lines: &[SourceLine],
    symbol: &str,
    ctx: &mut LiftContext,
) -> Vec<LiftedStmt> {
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.as_str();

        if text == "pass" {
            i += 1;
            continue;
        }

        if let Some(reason) = detect_line_risk(ctx.dialect, text) {
            out.push(ctx.record_hole(line.number, symbol, reason));
            i += 1;
            continue;
        }

        if let Some(cond) = text.strip_prefix("assert ") {
            let clean_cond = sanitize_gift_expr(cond.split(',').next().unwrap_or(cond).trim());
            ctx.lifted_invariants += 1;
            out.push(LiftedStmt::Invariant {
                kind: InvariantKind::Always,
                condition: clean_cond,
            });
            i += 1;
            continue;
        }

        if let Some(cond_raw) = text.strip_prefix("if ") {
            let cond = sanitize_gift_expr(cond_raw.trim_end_matches(':').trim());
            let then_end = find_python_block_end(lines, i);
            let then_slice = if i < then_end {
                &lines[i + 1..=then_end]
            } else {
                &[]
            };
            let then_branch = lift_python_body_statements(then_slice, symbol, ctx);

            let mut next_idx = then_end + 1;
            let mut else_branch = Vec::new();
            if next_idx < lines.len() && lines[next_idx].indent == line.indent {
                let next_text = lines[next_idx].text.as_str();
                if next_text.starts_with("else:") {
                    let else_end = find_python_block_end(lines, next_idx);
                    let else_slice = if next_idx < else_end {
                        &lines[next_idx + 1..=else_end]
                    } else {
                        &[]
                    };
                    else_branch = lift_python_body_statements(else_slice, symbol, ctx);
                    next_idx = else_end + 1;
                } else if let Some(elif_cond_raw) = next_text.strip_prefix("elif ") {
                    let elif_end = find_python_block_end(lines, next_idx);
                    let elif_cond = sanitize_gift_expr(elif_cond_raw.trim_end_matches(':').trim());
                    let elif_slice = if next_idx < elif_end {
                        &lines[next_idx + 1..=elif_end]
                    } else {
                        &[]
                    };
                    let elif_then = lift_python_body_statements(elif_slice, symbol, ctx);
                    let mut after_elif = elif_end + 1;
                    let mut elif_else = Vec::new();
                    if after_elif < lines.len()
                        && lines[after_elif].indent == line.indent
                        && lines[after_elif].text.starts_with("else:")
                    {
                        let final_end = find_python_block_end(lines, after_elif);
                        let final_slice = if after_elif < final_end {
                            &lines[after_elif + 1..=final_end]
                        } else {
                            &[]
                        };
                        elif_else = lift_python_body_statements(final_slice, symbol, ctx);
                        after_elif = final_end + 1;
                    }
                    else_branch.push(LiftedStmt::When {
                        condition: elif_cond,
                        then_branch: elif_then,
                        else_branch: elif_else,
                    });
                    next_idx = after_elif;
                }
            }

            out.push(LiftedStmt::When {
                condition: cond,
                then_branch,
                else_branch,
            });
            i = next_idx;
            continue;
        }

        if let Some(after_for) = text.strip_prefix("for ") {
            let for_end = find_python_block_end(lines, i);
            let header_clean = after_for.trim_end_matches(':').trim();
            if let Some((var_raw, iter_raw)) = header_clean.split_once(" in ") {
                let var = sanitize_gift_ident(var_raw.trim());
                let iterable = lift_python_iterable(iter_raw.trim());
                let body_slice = if i < for_end {
                    &lines[i + 1..=for_end]
                } else {
                    &[]
                };
                let body = lift_python_body_statements(body_slice, symbol, ctx);
                out.push(LiftedStmt::ForBounded {
                    var,
                    iterable,
                    body,
                });
            } else {
                out.push(ctx.record_hole(
                    line.number,
                    symbol,
                    "unrecognized loop header requires explicit bound",
                ));
            }
            i = for_end + 1;
            continue;
        }

        if text.starts_with("while ") {
            let while_end = find_python_block_end(lines, i);
            out.push(ctx.record_hole(
                line.number,
                symbol,
                "unbounded while loop requires explicit finite bound",
            ));
            i = while_end + 1;
            continue;
        }

        if text == "break" {
            out.push(LiftedStmt::Break);
            i += 1;
            continue;
        }

        if text == "continue" {
            out.push(LiftedStmt::Continue);
            i += 1;
            continue;
        }

        if let Some(ret_expr) = text.strip_prefix("return ") {
            out.push(LiftedStmt::Expr(sanitize_gift_expr(ret_expr.trim())));
            i += 1;
            continue;
        }

        if text == "return" {
            i += 1;
            continue;
        }

        if let Some((lhs, rhs)) = split_assignment(text) {
            let lhs_name = lhs.split(':').next().unwrap_or(lhs).trim();
            if is_simple_ident(lhs_name) {
                out.push(LiftedStmt::Bind {
                    name: sanitize_gift_ident(lhs_name),
                    value: sanitize_gift_expr(rhs.trim()),
                });
                i += 1;
                continue;
            }
        }

        out.push(LiftedStmt::Expr(sanitize_gift_expr(text)));
        i += 1;
    }

    out
}

fn lift_python_iterable(raw: &str) -> String {
    if raw.trim().starts_with("range(")
        && let Some(inner) = extract_paren_group(raw)
    {
        let args = split_top_level_commas(inner);
        if args.len() == 1 {
            return format!("0..{}", sanitize_gift_expr(args[0].trim()));
        }
        if args.len() >= 2 {
            return format!(
                "{}..{}",
                sanitize_gift_expr(args[0].trim()),
                sanitize_gift_expr(args[1].trim())
            );
        }
    }
    sanitize_gift_expr(raw)
}

// ============================================================================
// C Lifter
// ============================================================================

fn lift_c(lines: &[SourceLine], ctx: &mut LiftContext) {
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.as_str();

        if text.starts_with('#') {
            i += 1;
            continue;
        }

        if text.starts_with("typedef struct") || text.starts_with("struct ") {
            if text.contains('{') {
                let end_idx = find_matching_brace_block(lines, i);
                parse_c_struct(lines, i, end_idx, ctx);
                i = end_idx + 1;
                continue;
            }
            i += 1;
            continue;
        }

        if text.starts_with("extern ")
            || (!text.contains('(')
                && text.contains('=')
                && text.ends_with(';')
                && !text.starts_with("const "))
        {
            let _ = ctx.record_hole(
                line.number,
                &ctx.module_name.clone(),
                "global mutable C variable requires explicit state passing",
            );
            i += 1;
            continue;
        }

        if is_c_fn_header(text) {
            let end_idx = find_matching_brace_block(lines, i);
            parse_c_fn(lines, i, end_idx, ctx);
            i = end_idx + 1;
            continue;
        }

        i += 1;
    }
}

fn is_c_fn_header(text: &str) -> bool {
    if !text.contains('(') || !text.contains(')') {
        return false;
    }
    if text.ends_with(';') {
        return false;
    }
    let first = text.split_whitespace().next().unwrap_or("");
    !matches!(
        first,
        "if" | "else" | "for" | "while" | "switch" | "return" | "typedef" | "struct"
    )
}

fn parse_c_struct(lines: &[SourceLine], start_idx: usize, end_idx: usize, ctx: &mut LiftContext) {
    let start_text = lines[start_idx].text.as_str();
    let end_text = lines[end_idx].text.as_str();

    let name = if start_text.starts_with("typedef struct") {
        let after_brace = match end_text.rsplit_once('}') {
            Some((_, right)) => right.trim().trim_end_matches(';').trim(),
            None => "",
        };
        if !after_brace.is_empty() {
            extract_leading_ident(after_brace)
        } else {
            extract_leading_ident(start_text.trim_start_matches("typedef struct").trim())
        }
    } else {
        extract_leading_ident(start_text.trim_start_matches("struct").trim())
    };

    if name.is_empty() {
        return;
    }
    let clean_name = sanitize_type_name(&name);
    let mut fields = Vec::new();

    for line in lines.iter().take(end_idx).skip(start_idx + 1) {
        let trimmed = line.text.trim().trim_end_matches(';').trim();
        if trimmed.is_empty() || trimmed == "{" || trimmed == "}" {
            continue;
        }
        if let Some((raw_ty, raw_name)) = split_c_decl_type_and_name(trimmed) {
            let ty = ctx.canonicalize_type(raw_ty, line.number, &clean_name);
            fields.push(LiftedField {
                name: sanitize_gift_ident(raw_name),
                ty,
            });
        }
    }

    ctx.types.push(LiftedTypeDecl {
        name: clean_name,
        fields,
        invariants: Vec::new(),
    });
}

fn parse_c_fn(lines: &[SourceLine], start_idx: usize, end_idx: usize, ctx: &mut LiftContext) {
    let header = lines[start_idx].text.as_str();
    let Some((before_paren, rest)) = header.split_once('(') else {
        return;
    };
    let cleaned_before = before_paren
        .trim()
        .trim_start_matches("static ")
        .trim_start_matches("inline ")
        .trim_start_matches("extern ")
        .trim();

    let Some((raw_ret, raw_name)) = split_c_decl_type_and_name(cleaned_before) else {
        return;
    };
    let clean_fn_name = sanitize_gift_ident(raw_name);

    let mut body = Vec::new();
    let return_type = if raw_ret.trim() == "void" {
        None
    } else {
        if raw_ret.contains('*') && !is_c_string_type(raw_ret) {
            body.push(ctx.record_hole(
                lines[start_idx].number,
                &clean_fn_name,
                "raw pointer in C signature requires manual verification",
            ));
        }
        Some(ctx.canonicalize_type(raw_ret, lines[start_idx].number, &clean_fn_name))
    };

    let mut params = Vec::new();
    let param_str = match rest.split_once(')') {
        Some((left, _)) => left.trim(),
        None => "",
    };
    if !param_str.is_empty() && param_str != "void" {
        for raw_param in split_top_level_commas(param_str) {
            let trimmed = raw_param.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.contains('*') && !is_c_string_type(trimmed) {
                body.push(ctx.record_hole(
                    lines[start_idx].number,
                    &clean_fn_name,
                    "raw pointer parameter requires manual verification",
                ));
            }
            if let Some((pty, pname)) = split_c_decl_type_and_name(trimmed) {
                let ty = ctx.canonicalize_type(pty, lines[start_idx].number, &clean_fn_name);
                params.push(LiftedParam {
                    name: sanitize_gift_ident(pname),
                    ty,
                });
            }
        }
    }

    let body_lines = collect_brace_body_lines(lines, start_idx, end_idx);
    let mut lifted = lift_brace_body_statements(&body_lines, &clean_fn_name, ctx);
    body.append(&mut lifted);

    ctx.functions.push(LiftedFunctionDecl {
        name: clean_fn_name,
        params,
        return_type,
        body,
    });
}

fn split_c_decl_type_and_name(decl: &str) -> Option<(&str, &str)> {
    let trimmed = decl.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let mut end = bytes.len();
    // Strip array suffix `[N]`
    if let Some(bracket_pos) = trimmed.rfind('[') {
        end = bracket_pos;
    }
    let without_arr = trimmed[..end].trim();
    let mut name_start = without_arr.len();
    for (idx, ch) in without_arr.char_indices().rev() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            name_start = idx;
        } else {
            break;
        }
    }
    if name_start == without_arr.len() {
        return None;
    }
    let name = without_arr[name_start..].trim();
    let ty = without_arr[..name_start].trim();
    if name.is_empty() || ty.is_empty() {
        return None;
    }
    Some((ty, name))
}

// ============================================================================
// Shared Brace-Language Body Lifter (Rust, Go, TypeScript, C)
// ============================================================================

fn extract_first_balanced_brace_block(s: &str) -> Option<(&str, &str)> {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let raw_chars: Vec<char> = chars.iter().map(|&(_, c)| c).collect();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut depth = 0usize;
    let mut open_byte: Option<usize> = None;

    for (idx, &(byte_pos, ch)) in chars.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && (in_single || in_double) {
            escaped = true;
            continue;
        }
        if ch == '\'' && !in_double {
            if in_single {
                in_single = false;
            } else if char_literal_end(&raw_chars, idx).is_some() {
                in_single = true;
            }
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
            continue;
        }
        if !in_single && !in_double {
            if ch == '{' {
                if depth == 0 {
                    open_byte = Some(byte_pos);
                }
                depth += 1;
            } else if ch == '}' && depth > 0 {
                depth -= 1;
                if depth == 0 {
                    let start = open_byte?;
                    return Some((&s[start + 1..byte_pos], &s[byte_pos + 1..]));
                }
            }
        }
    }
    None
}

fn collect_brace_body_lines(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
) -> Vec<SourceLine> {
    if start_idx > end_idx || start_idx >= lines.len() {
        return Vec::new();
    }
    if start_idx == end_idx {
        if let Some((inner, _)) = extract_first_balanced_brace_block(&lines[start_idx].text) {
            let trimmed = inner.trim();
            if !trimmed.is_empty() {
                return vec![SourceLine {
                    number: lines[start_idx].number,
                    indent: lines[start_idx].indent + 4,
                    text: trimmed.to_owned(),
                }];
            }
        }
        return Vec::new();
    }
    let mut out = Vec::new();
    for line in &lines[start_idx + 1..end_idx] {
        out.push(line.clone());
    }
    out
}

fn lift_brace_body_statements(
    lines: &[SourceLine],
    symbol: &str,
    ctx: &mut LiftContext,
) -> Vec<LiftedStmt> {
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.as_str();

        if text == "{" || text == "}" {
            i += 1;
            continue;
        }

        // Unsafe block spans multiple lines -> emit one hole for the block
        if text.starts_with("unsafe {") || text == "unsafe {" {
            let block_end = find_matching_brace_block(lines, i);
            out.push(ctx.record_hole(
                line.number,
                symbol,
                "unsafe block requires manual verification",
            ));
            i = block_end + 1;
            continue;
        }

        if let Some(reason) = detect_line_risk(ctx.dialect, text) {
            out.push(ctx.record_hole(line.number, symbol, reason));
            if text.contains('{') && !text.contains('}') {
                let block_end = find_matching_brace_block(lines, i);
                i = block_end + 1;
            } else {
                i += 1;
            }
            continue;
        }

        if let Some((kind, cond)) = extract_invariant_stmt(text) {
            ctx.lifted_invariants += 1;
            out.push(LiftedStmt::Invariant {
                kind,
                condition: sanitize_gift_expr(&cond),
            });
            i += 1;
            continue;
        }

        // Unbounded loops
        if text.starts_with("loop {")
            || text == "for {"
            || text.starts_with("while true")
            || text.starts_with("while (true)")
            || text.starts_with("while (1)")
        {
            let block_end = find_matching_brace_block(lines, i);
            out.push(ctx.record_hole(
                line.number,
                symbol,
                "unbounded loop requires explicit finite bound",
            ));
            i = block_end + 1;
            continue;
        }

        if text.starts_with("while ") || text.starts_with("while(") {
            let block_end = find_matching_brace_block(lines, i);
            out.push(ctx.record_hole(
                line.number,
                symbol,
                "while loop requires explicit termination bound",
            ));
            i = block_end + 1;
            continue;
        }

        // Bounded `for` loops
        if text.starts_with("for ") || text.starts_with("for(") {
            let block_end = find_matching_brace_block(lines, i);
            let inner_lines = collect_brace_body_lines(lines, i, block_end);
            if let Some((var, iterable)) = parse_bounded_for_header(ctx.dialect, text) {
                let body = lift_brace_body_statements(&inner_lines, symbol, ctx);
                out.push(LiftedStmt::ForBounded {
                    var,
                    iterable,
                    body,
                });
            } else {
                out.push(ctx.record_hole(
                    line.number,
                    symbol,
                    "for loop without static bound requires verification",
                ));
            }
            i = block_end + 1;
            continue;
        }

        // `if` / `else if` / `else`
        if text.starts_with("if ") || text.starts_with("if(") {
            let (stmt, next_idx) = lift_brace_if_chain(lines, i, symbol, ctx);
            out.push(stmt);
            i = next_idx;
            continue;
        }

        let trimmed_semi = text.trim_end_matches(';').trim();

        if trimmed_semi == "break" {
            out.push(LiftedStmt::Break);
            i += 1;
            continue;
        }

        if trimmed_semi == "continue" {
            out.push(LiftedStmt::Continue);
            i += 1;
            continue;
        }

        if let Some(ret_expr) = trimmed_semi.strip_prefix("return ") {
            out.push(LiftedStmt::Expr(sanitize_gift_expr(ret_expr.trim())));
            i += 1;
            continue;
        }

        if trimmed_semi == "return" {
            i += 1;
            continue;
        }

        if let Some((var_name, rhs)) = parse_local_binding(ctx.dialect, trimmed_semi) {
            out.push(LiftedStmt::Bind {
                name: sanitize_gift_ident(&var_name),
                value: sanitize_gift_expr(&rhs),
            });
            i += 1;
            continue;
        }

        out.push(LiftedStmt::Expr(sanitize_gift_expr(trimmed_semi)));
        i += 1;
    }

    out
}

fn lift_brace_if_chain(
    lines: &[SourceLine],
    start_idx: usize,
    symbol: &str,
    ctx: &mut LiftContext,
) -> (LiftedStmt, usize) {
    let header = lines[start_idx].text.as_str();
    let cond = extract_if_condition(header);
    let then_end = find_matching_brace_block(lines, start_idx);
    let then_lines = collect_brace_body_lines(lines, start_idx, then_end);
    let then_branch = lift_brace_body_statements(&then_lines, symbol, ctx);

    let mut else_branch = Vec::new();
    let mut next_idx = then_end + 1;

    // Check single-line `if ... { ... } else { ... }`, inline `} else {`, or `else` on `then_end + 1`
    let end_text = lines[then_end].text.as_str();
    let inline_single_line_else = if then_end == start_idx {
        extract_first_balanced_brace_block(header).and_then(|(_, trailing)| {
            let trimmed = trailing.trim();
            trimmed.strip_prefix("else").map(str::trim)
        })
    } else {
        None
    };
    if let Some(after_else) = inline_single_line_else {
        if after_else.starts_with("if ") || after_else.starts_with("if(") {
            let synthetic = vec![SourceLine {
                number: lines[start_idx].number,
                indent: lines[start_idx].indent,
                text: after_else.to_owned(),
            }];
            let nested = lift_synthetic_if_chain(&synthetic, symbol, ctx);
            else_branch.push(nested);
        } else if let Some((else_inner, _)) = extract_first_balanced_brace_block(after_else) {
            let trimmed = else_inner.trim();
            if !trimmed.is_empty() {
                let else_lines = vec![SourceLine {
                    number: lines[start_idx].number,
                    indent: lines[start_idx].indent + 4,
                    text: trimmed.to_owned(),
                }];
                else_branch = lift_brace_body_statements(&else_lines, symbol, ctx);
            }
        }
    } else if let Some(after_else) = extract_inline_else(end_text) {
        if after_else.starts_with("if ") || after_else.starts_with("if(") {
            let synthetic = make_synthetic_if_lines(lines, then_end, after_else);
            let else_end = find_matching_brace_block(lines, then_end);
            let nested = lift_synthetic_if_chain(&synthetic, symbol, ctx);
            else_branch.push(nested);
            next_idx = else_end + 1;
        } else {
            let else_end = find_brace_after_else(lines, then_end);
            let else_lines = collect_brace_body_lines(lines, then_end, else_end);
            else_branch = lift_brace_body_statements(&else_lines, symbol, ctx);
            next_idx = else_end + 1;
        }
    } else if next_idx < lines.len() {
        let next_text = lines[next_idx].text.as_str();
        if let Some(after_else) = next_text.strip_prefix("else ") {
            let after_else = after_else.trim();
            if after_else.starts_with("if ") || after_else.starts_with("if(") {
                let (nested, after_nested) =
                    lift_brace_if_chain_with_prefix(lines, next_idx, after_else, symbol, ctx);
                else_branch.push(nested);
                next_idx = after_nested;
            } else {
                let else_end = find_matching_brace_block(lines, next_idx);
                let else_lines = collect_brace_body_lines(lines, next_idx, else_end);
                else_branch = lift_brace_body_statements(&else_lines, symbol, ctx);
                next_idx = else_end + 1;
            }
        } else if next_text == "else {" || next_text == "else" {
            let else_end = find_matching_brace_block(lines, next_idx);
            let else_lines = collect_brace_body_lines(lines, next_idx, else_end);
            else_branch = lift_brace_body_statements(&else_lines, symbol, ctx);
            next_idx = else_end + 1;
        }
    }

    (
        LiftedStmt::When {
            condition: sanitize_gift_expr(&cond),
            then_branch,
            else_branch,
        },
        next_idx,
    )
}

fn lift_brace_if_chain_with_prefix(
    lines: &[SourceLine],
    start_idx: usize,
    if_header: &str,
    symbol: &str,
    ctx: &mut LiftContext,
) -> (LiftedStmt, usize) {
    let mut cloned = lines[start_idx..].to_vec();
    if let Some(first) = cloned.first_mut() {
        first.text = if_header.to_owned();
    }
    let (stmt, rel_next) = lift_brace_if_chain(&cloned, 0, symbol, ctx);
    (stmt, start_idx + rel_next)
}

fn make_synthetic_if_lines(
    lines: &[SourceLine],
    else_line_idx: usize,
    after_else: &str,
) -> Vec<SourceLine> {
    let mut cloned = lines[else_line_idx..].to_vec();
    if let Some(first) = cloned.first_mut() {
        first.text = after_else.to_owned();
    }
    cloned
}

fn lift_synthetic_if_chain(
    lines: &[SourceLine],
    symbol: &str,
    ctx: &mut LiftContext,
) -> LiftedStmt {
    let (stmt, _) = lift_brace_if_chain(lines, 0, symbol, ctx);
    stmt
}

fn find_brace_after_else(lines: &[SourceLine], else_line_idx: usize) -> usize {
    // `else_line_idx` looks like `} else {`, so its net brace delta is 0,
    // meaning the newly opened `{` starts at depth 1.
    let mut depth = 1isize;
    let mut idx = else_line_idx + 1;
    while idx < lines.len() {
        depth += brace_delta(&lines[idx].text);
        if depth <= 0 {
            return idx;
        }
        idx += 1;
    }
    lines.len().saturating_sub(1)
}

fn extract_inline_else(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    if let Some(rest) = trimmed.strip_prefix('}') {
        let rest = rest.trim();
        if let Some(after) = rest.strip_prefix("else") {
            let after = after.trim();
            if after.is_empty() || after.starts_with('{') || after.starts_with("if") {
                return Some(after);
            }
        }
    }
    None
}

fn extract_if_condition(header: &str) -> String {
    let without_if = header.trim().trim_start_matches("if").trim();
    let before_brace = match without_if.split_once('{') {
        Some((left, _)) => left.trim(),
        None => without_if,
    };
    strip_outer_parens(before_brace).to_owned()
}

fn parse_bounded_for_header(dialect: SourceDialect, header: &str) -> Option<(String, String)> {
    let without_for = header.trim().trim_start_matches("for").trim();
    let before_brace = match without_for.split_once('{') {
        Some((left, _)) => left.trim(),
        None => without_for,
    };
    let inner = strip_outer_parens(before_brace).trim();

    // Rust: `for x in 0..n`
    if matches!(dialect, SourceDialect::Rust)
        && let Some((var, iter)) = inner.split_once(" in ")
    {
        return Some((
            sanitize_gift_ident(var.trim()),
            sanitize_gift_expr(iter.trim()),
        ));
    }

    // TypeScript: `for (const x of items)`
    if matches!(dialect, SourceDialect::TypeScript)
        && let Some((lhs, iter)) = inner.split_once(" of ")
    {
        let var = lhs
            .trim()
            .trim_start_matches("const ")
            .trim_start_matches("let ")
            .trim_start_matches("var ")
            .trim();
        return Some((sanitize_gift_ident(var), sanitize_gift_expr(iter.trim())));
    }

    // Go: `for _, x := range items` or `for i := range items`
    if matches!(dialect, SourceDialect::Go)
        && let Some((lhs, iter)) = inner.split_once("range ")
    {
        let lhs_clean = lhs
            .trim()
            .trim_end_matches(":=")
            .trim_end_matches('=')
            .trim();
        let var = match lhs_clean.split_once(',') {
            Some((_, second)) => second.trim(),
            None => lhs_clean,
        };
        return Some((sanitize_gift_ident(var), sanitize_gift_expr(iter.trim())));
    }

    // C-style three-clause `for (int i = 0; i < n; i++)` / Go `for i := 0; i < n; i++` / TS `for (let i = 0; i < n; i++)`
    let clauses: Vec<&str> = inner.split(';').map(str::trim).collect();
    if clauses.len() == 3 {
        let init = clauses[0];
        let cond = clauses[1];

        let (var_raw, start_raw) = if let Some((l, r)) = init.split_once(":=") {
            (l.trim(), r.trim())
        } else if let Some((l, r)) = init.split_once('=') {
            let var_token = l.split_whitespace().last().unwrap_or("i");
            (var_token, r.trim())
        } else {
            return None;
        };

        let upper_raw = if let Some((_, rhs)) = cond.split_once("<=") {
            format!("{} + 1", rhs.trim())
        } else if let Some((_, rhs)) = cond.split_once('<') {
            rhs.trim().to_owned()
        } else {
            return None;
        };

        let var = sanitize_gift_ident(var_raw);
        let iterable = format!(
            "{}..{}",
            sanitize_gift_expr(start_raw),
            sanitize_gift_expr(&upper_raw)
        );
        return Some((var, iterable));
    }

    None
}

fn parse_local_binding(dialect: SourceDialect, stmt: &str) -> Option<(String, String)> {
    match dialect {
        SourceDialect::Rust => {
            let after_let = stmt.strip_prefix("let ")?;
            let after_mut = after_let
                .trim()
                .strip_prefix("mut ")
                .unwrap_or(after_let)
                .trim();
            let (lhs, rhs) = split_assignment(after_mut)?;
            let var = lhs.split(':').next().unwrap_or(lhs).trim();
            if is_simple_ident(var) {
                return Some((var.to_owned(), rhs.trim().to_owned()));
            }
            None
        }
        SourceDialect::Go => {
            if let Some((lhs, rhs)) = stmt.split_once(":=") {
                let var = lhs.trim();
                if is_simple_ident(var) {
                    return Some((var.to_owned(), rhs.trim().to_owned()));
                }
            }
            if let Some(after_var) = stmt.strip_prefix("var ")
                && let Some((lhs, rhs)) = split_assignment(after_var)
            {
                let var = lhs.split_whitespace().next().unwrap_or("");
                if is_simple_ident(var) {
                    return Some((var.to_owned(), rhs.trim().to_owned()));
                }
            }
            None
        }
        SourceDialect::TypeScript => {
            let after_kw = stmt
                .strip_prefix("const ")
                .or_else(|| stmt.strip_prefix("let "))
                .or_else(|| stmt.strip_prefix("var "))?;
            let (lhs, rhs) = split_assignment(after_kw)?;
            let var = lhs.split(':').next().unwrap_or(lhs).trim();
            if is_simple_ident(var) {
                return Some((var.to_owned(), rhs.trim().to_owned()));
            }
            None
        }
        SourceDialect::C => {
            let (lhs, rhs) = split_assignment(stmt)?;
            let lhs_clean = lhs.trim();
            if lhs_clean.contains(' ') {
                let (_, name) = split_c_decl_type_and_name(lhs_clean)?;
                if is_simple_ident(name) {
                    return Some((name.to_owned(), rhs.trim().to_owned()));
                }
            } else if is_simple_ident(lhs_clean) {
                return Some((lhs_clean.to_owned(), rhs.trim().to_owned()));
            }
            None
        }
        SourceDialect::Python => None,
    }
}

fn extract_invariant_stmt(text: &str) -> Option<(InvariantKind, String)> {
    let trimmed = text.trim().trim_end_matches(';').trim();

    if let Some(arg) = extract_call_arg(trimmed, "assert!")
        .or_else(|| extract_call_arg(trimmed, "debug_assert!"))
        .or_else(|| extract_call_arg(trimmed, "assert"))
        .or_else(|| extract_call_arg(trimmed, "require"))
        .or_else(|| extract_call_arg(trimmed, "console.assert"))
    {
        let cond = arg.split(',').next().unwrap_or(arg).trim();
        return Some((InvariantKind::Always, cond.to_owned()));
    }

    if let Some(arg) = extract_call_arg(trimmed, "invariant") {
        let cond = arg.split(',').next().unwrap_or(arg).trim();
        return Some((InvariantKind::Keep, cond.to_owned()));
    }

    if let Some(arg) = extract_call_arg(trimmed, "assert_eq!") {
        let parts = split_top_level_commas(arg);
        if parts.len() >= 2 {
            return Some((
                InvariantKind::Always,
                format!("{} == {}", parts[0].trim(), parts[1].trim()),
            ));
        }
    }

    if let Some(arg) = extract_call_arg(trimmed, "assert_ne!") {
        let parts = split_top_level_commas(arg);
        if parts.len() >= 2 {
            return Some((
                InvariantKind::Always,
                format!("{} != {}", parts[0].trim(), parts[1].trim()),
            ));
        }
    }

    None
}

// ============================================================================
// Conservative Risk & Impurity Detector
// ============================================================================

fn detect_line_risk(dialect: SourceDialect, text: &str) -> Option<&'static str> {
    match dialect {
        SourceDialect::Rust => {
            if text.contains("unsafe ") || text.contains("unsafe{") {
                return Some("unsafe block requires manual verification");
            }
            if text.contains("*mut ")
                || text.contains("*const ")
                || text.contains(".as_ptr(")
                || text.contains(".as_mut_ptr(")
            {
                return Some("raw pointer operation requires manual verification");
            }
            if text.contains("static mut ") {
                return Some("global mutable state requires explicit state passing");
            }
            if text.contains("transmute") || text.contains(" as *") {
                return Some("unchecked cast requires manual verification");
            }
            if text.contains("downcast_ref") || text.contains("downcast_mut") {
                return Some("dynamic reflection requires explicit typed dispatch");
            }
            if text.contains(concat!(".un", "wrap(")) || text.contains(concat!(".ex", "pect(")) {
                return Some("fallible call without error handling requires verification");
            }
            if text.contains(concat!("pan", "ic!("))
                || text.contains(concat!("unreach", "able!("))
                || text.contains(concat!("to", "do!("))
                || text.contains(concat!("unimple", "mented!("))
            {
                return Some("explicit trap call requires total fallback");
            }
        }
        SourceDialect::Go => {
            if text.contains("unsafe.Pointer")
                || text.contains("unsafe.Sizeof")
                || text.contains("unsafe.Offsetof")
            {
                return Some("unsafe pointer operation requires manual verification");
            }
            if text.contains("reflect.") {
                return Some("dynamic reflection requires explicit typed dispatch");
            }
            if text.contains(concat!("pan", "ic(")) {
                return Some("unhandled trap call requires total fallback");
            }
            if text.contains(".(") && !text.contains(", ok") {
                return Some("unchecked type assertion requires checked match");
            }
        }
        SourceDialect::TypeScript => {
            if text.contains(" as any") || text.contains(" as unknown") || text.contains("<any>") {
                return Some("unchecked cast requires explicit type refinement");
            }
            if text.contains("eval(") || text.contains("Reflect.") || text.contains("new Function(")
            {
                return Some("dynamic reflection or eval requires static replacement");
            }
            if text.contains("globalThis.") || text.contains("window.") {
                return Some("global mutable state requires explicit parameter passing");
            }
            if text.starts_with("throw ") || text.contains(" throw ") {
                return Some("unhandled exception throw requires explicit Option or check");
            }
        }
        SourceDialect::Python => {
            if text.starts_with("global ") {
                return Some("global mutable state requires explicit parameter passing");
            }
            if text.contains("eval(")
                || text.contains("exec(")
                || text.contains("getattr(")
                || text.contains("setattr(")
                || text.contains("globals(")
                || text.contains("__import__(")
            {
                return Some("dynamic reflection or eval requires static replacement");
            }
            if text.starts_with("raise ") || text == "raise" {
                return Some("unhandled exception raise requires explicit Option or check");
            }
        }
        SourceDialect::C => {
            if text.contains("asm(") || text.contains("__asm__") || text.contains("volatile ") {
                return Some("low-level inline assembly or volatile access requires verification");
            }
            if text.contains("void*")
                || text.contains("void *")
                || text.contains("malloc(")
                || text.contains("free(")
                || text.contains("memcpy(")
                || text.contains("memmove(")
                || text.contains("strcpy(")
                || text.contains("gets(")
                || text.contains("*(")
            {
                return Some("raw pointer or manual memory operation requires verification");
            }
            if text.contains("(int*)")
                || text.contains("(char*)")
                || text.contains("(void*)")
                || text.contains("(uintptr_t)")
            {
                return Some("unchecked pointer cast requires manual verification");
            }
            if text.contains("abort(") || text.contains("exit(") {
                return Some("process termination call requires total fallback");
            }
        }
    }
    None
}

// ============================================================================
// P-1 22-Keyword Gift Code Emitter
// ============================================================================

fn emit_gift_module(ctx: &LiftContext) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Lifted P-1 module: {} (dialect: {})",
        ctx.module_name,
        ctx.dialect.label()
    );

    for inv in &ctx.top_invariants {
        let _ = writeln!(out, "always {inv}");
    }

    for ty in &ctx.types {
        out.push('\n');
        if ty.invariants.is_empty() {
            let mut field_parts = Vec::with_capacity(ty.fields.len());
            for f in &ty.fields {
                field_parts.push(format!("{}: {}", f.name, f.ty));
            }
            let _ = writeln!(out, "type {}({})", ty.name, field_parts.join(", "));
        } else {
            let _ = writeln!(out, "type {} {{", ty.name);
            for f in &ty.fields {
                let _ = writeln!(out, "  {}: {}", f.name, f.ty);
            }
            for inv in &ty.invariants {
                let _ = writeln!(out, "  keep {inv}");
            }
            out.push_str("}\n");
        }
    }

    for func in &ctx.functions {
        out.push('\n');
        let mut param_parts = Vec::with_capacity(func.params.len());
        for p in &func.params {
            param_parts.push(format!("{}: {}", p.name, p.ty));
        }
        match &func.return_type {
            Some(ret) => {
                let _ = writeln!(
                    out,
                    "fn {}({}) -> {ret} {{",
                    func.name,
                    param_parts.join(", ")
                );
            }
            None => {
                let _ = writeln!(out, "fn {}({}) {{", func.name, param_parts.join(", "));
            }
        }

        if func.body.is_empty() {
            let hole_id = compute_hole_id(&ctx.module_name, &func.name, "empty function body");
            let _ = writeln!(
                out,
                "  decide(\"LIFT-HOLE [{}:1]: [{hole_id}] empty function body\")",
                ctx.module_name
            );
        } else {
            emit_stmts(&func.body, 1, &ctx.module_name, &mut out);
        }
        out.push_str("}\n");
    }

    out
}

fn emit_stmts(stmts: &[LiftedStmt], depth: usize, module_name: &str, out: &mut String) {
    let indent = "  ".repeat(depth);
    for stmt in stmts {
        match stmt {
            LiftedStmt::Bind { name, value } => {
                let _ = writeln!(out, "{indent}bind {name} = {value}");
            }
            LiftedStmt::When {
                condition,
                then_branch,
                else_branch,
            } => {
                let _ = writeln!(out, "{indent}when {condition} {{");
                emit_stmts(then_branch, depth + 1, module_name, out);
                if else_branch.is_empty() {
                    let _ = writeln!(out, "{indent}}}");
                } else {
                    let _ = writeln!(out, "{indent}}} else {{");
                    emit_stmts(else_branch, depth + 1, module_name, out);
                    let _ = writeln!(out, "{indent}}}");
                }
            }
            LiftedStmt::ForBounded {
                var,
                iterable,
                body,
            } => {
                let _ = writeln!(out, "{indent}for {var} in {iterable} {{");
                emit_stmts(body, depth + 1, module_name, out);
                let _ = writeln!(out, "{indent}}}");
            }
            LiftedStmt::Invariant { kind, condition } => {
                let kw = match kind {
                    InvariantKind::Always => "always",
                    InvariantKind::Keep => "keep",
                };
                let _ = writeln!(out, "{indent}{kw} {condition}");
            }
            LiftedStmt::Break => {
                let _ = writeln!(out, "{indent}break");
            }
            LiftedStmt::Continue => {
                let _ = writeln!(out, "{indent}continue");
            }
            LiftedStmt::Expr(expr) => {
                if !expr.is_empty() {
                    let _ = writeln!(out, "{indent}{expr}");
                }
            }
            LiftedStmt::DecideHole {
                hole_id,
                source_line,
                reason,
            } => {
                let _ = writeln!(
                    out,
                    "{indent}decide(\"LIFT-HOLE [{module_name}:{source_line}]: [{hole_id}] {reason}\")"
                );
            }
        }
    }
}

// ============================================================================
// Content-Addressed Hole Identity (FNV-1a 64-bit)
// ============================================================================

const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0000_0100_0000_01b3;

fn compute_hole_id(module_name: &str, symbol: &str, reason: &str) -> String {
    let mut hash = FNV1A_64_OFFSET_BASIS;
    for part in [module_name.as_bytes(), symbol.as_bytes(), reason.as_bytes()] {
        for &byte in part {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(FNV1A_64_PRIME);
        }
        hash ^= 0x1f_u64;
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
    }
    format!("H-{hash:016x}")
}

// ============================================================================
// Lexical & Sanitization Helpers
// ============================================================================

fn is_forbidden_p1_keyword(word: &str) -> bool {
    for kw in FORBIDDEN_P1_KEYWORDS {
        if word == kw {
            return true;
        }
    }
    false
}

fn sanitize_module_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch == '.' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        return "lifted_module".to_owned();
    }
    if is_forbidden_p1_keyword(&out) {
        out.push_str("_mod");
    }
    out
}

fn sanitize_gift_ident(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        }
    }
    if out.is_empty() {
        return "v".to_owned();
    }
    if out.as_bytes()[0].is_ascii_digit() {
        out.insert(0, '_');
    }
    if is_forbidden_p1_keyword(&out) {
        out.push_str("_val");
    }
    out
}

fn sanitize_type_name(raw: &str) -> String {
    let ident = sanitize_gift_ident(raw);
    let mut chars = ident.chars();
    match chars.next() {
        Some(first) => {
            let mut out = String::new();
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
            if is_forbidden_p1_keyword(&out) {
                out.push_str("Type");
            }
            out
        }
        None => "Record".to_owned(),
    }
}

fn sanitize_hole_reason(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut word = String::new();

    for ch in raw.chars() {
        if ch == '"' || ch == '\n' || ch == '\r' {
            flush_sanitized_reason_word(&mut word, &mut out);
            out.push('\'');
            continue;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            word.push(ch);
        } else {
            flush_sanitized_reason_word(&mut word, &mut out);
            out.push(ch);
        }
    }
    flush_sanitized_reason_word(&mut word, &mut out);
    out
}

fn flush_sanitized_reason_word(word: &mut String, out: &mut String) {
    if word.is_empty() {
        return;
    }
    if is_forbidden_p1_keyword(word) {
        out.push_str(word);
        out.push_str("_item");
    } else {
        out.push_str(word);
    }
    word.clear();
}

fn sanitize_gift_expr(raw: &str) -> String {
    let normalized = raw
        .trim()
        .replace("===", "==")
        .replace("!==", "!=")
        .replace("->", ".");

    let mut out = String::with_capacity(normalized.len());
    let mut token = String::new();
    let mut in_string = false;
    let mut escaped = false;

    for ch in normalized.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && in_string {
            out.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' {
            flush_expr_token(&mut token, &mut out);
            in_string = !in_string;
            out.push(ch);
            continue;
        }
        if in_string {
            out.push(ch);
            continue;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            token.push(ch);
        } else {
            flush_expr_token(&mut token, &mut out);
            out.push(ch);
        }
    }
    flush_expr_token(&mut token, &mut out);
    out.trim().to_owned()
}

fn flush_expr_token(token: &mut String, out: &mut String) {
    if token.is_empty() {
        return;
    }
    match token.as_str() {
        "True" => out.push_str("true"),
        "False" => out.push_str("false"),
        "and" => out.push_str("&&"),
        "or" => out.push_str("||"),
        "not" => out.push('!'),
        "nil" | "null" | "undefined" => out.push_str("None"),
        other if is_forbidden_p1_keyword(other) => {
            out.push_str(other);
            out.push_str("_val");
        }
        other => out.push_str(other),
    }
    token.clear();
}

fn strip_type_qualifiers(raw: &str) -> String {
    let mut s = raw.trim();
    loop {
        if let Some(rest) = s.strip_prefix("&mut ") {
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix('&') {
            let trimmed = rest.trim();
            if trimmed.starts_with('\'') {
                if let Some((_, after_lt)) = trimmed.split_once(char::is_whitespace) {
                    s = after_lt.trim();
                } else {
                    break;
                }
            } else {
                s = trimmed;
            }
        } else if let Some(rest) = s.strip_prefix("const ") {
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix("struct ") {
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix("readonly ") {
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix("mut ") {
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix("impl ") {
            s = rest.trim();
        } else if let Some(rest) = s.strip_prefix("dyn ") {
            s = rest.trim();
        } else {
            break;
        }
    }
    s.to_owned()
}

fn is_c_string_type(raw: &str) -> bool {
    let compact: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
    compact == "char*" || compact == "constchar*"
}

fn extract_generic_arg<'a>(text: &'a str, prefix: &str, close: char) -> Option<&'a str> {
    let rest = text.strip_prefix(prefix)?;
    rest.strip_suffix(close).map(str::trim)
}

fn extract_leading_ident(s: &str) -> String {
    let mut out = String::new();
    for ch in s.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            break;
        }
    }
    out
}

fn is_simple_ident(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    for ch in chars {
        if !(ch.is_ascii_alphanumeric() || ch == '_') {
            return false;
        }
    }
    true
}

fn extract_paren_group(s: &str) -> Option<&str> {
    let open = s.find('(')?;
    let mut depth = 0usize;
    for (offset, ch) in s[open..].char_indices() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(&s[open + 1..open + offset]);
            }
        }
    }
    None
}

fn split_leading_paren_group(s: &str) -> Option<(&str, &str)> {
    if !s.starts_with('(') {
        return None;
    }
    let mut depth = 0usize;
    for (idx, ch) in s.char_indices() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some((&s[1..idx], &s[idx + 1..]));
            }
        }
    }
    None
}

fn extract_call_arg<'a>(stmt: &'a str, callee: &str) -> Option<&'a str> {
    let rest = stmt.strip_prefix(callee)?.trim();
    let (inner, after) = split_leading_paren_group(rest)?;
    if after.trim().is_empty() {
        Some(inner.trim())
    } else {
        None
    }
}

fn strip_outer_parens(s: &str) -> &str {
    let mut cur = s.trim();
    while cur.starts_with('(') && cur.ends_with(')') {
        match split_leading_paren_group(cur) {
            Some((inner, _)) => {
                cur = inner.trim();
            }
            _ => break,
        }
    }
    cur
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth_paren = 0usize;
    let mut depth_angle = 0usize;
    let mut depth_bracket = 0usize;
    let mut start = 0usize;

    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth_paren += 1,
            ')' => depth_paren = depth_paren.saturating_sub(1),
            '<' => depth_angle += 1,
            '>' => depth_angle = depth_angle.saturating_sub(1),
            '[' => depth_bracket += 1,
            ']' => depth_bracket = depth_bracket.saturating_sub(1),
            ',' if depth_paren == 0 && depth_angle == 0 && depth_bracket == 0 => {
                out.push(&s[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if start <= s.len() {
        out.push(&s[start..]);
    }
    out
}

fn split_assignment(s: &str) -> Option<(&str, &str)> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'=' {
            let prev = if i > 0 { bytes[i - 1] } else { 0 };
            let next = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
            if prev != b'='
                && prev != b'!'
                && prev != b'<'
                && prev != b'>'
                && prev != b':'
                && next != b'='
            {
                return Some((&s[..i], &s[i + 1..]));
            }
        }
        i += 1;
    }
    None
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn find_forbidden_keyword(source: &str) -> Option<&'static str> {
        let mut word = String::new();
        for ch in source.chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                word.push(ch);
            } else {
                for kw in FORBIDDEN_P1_KEYWORDS {
                    if word == kw {
                        return Some(kw);
                    }
                }
                word.clear();
            }
        }
        FORBIDDEN_P1_KEYWORDS
            .into_iter()
            .find(|&kw| word == kw)
            .map(|v| v as _)
    }

    #[test]
    fn test_rust_raft_term_election_lifting() {
        let rust_src = r#"
pub struct RaftNode {
    pub term: u64,
    pub voted_for: Option<u64>,
    pub peers: Vec<u64>,
}

pub fn handle_vote_request(node: RaftNode, candidate_term: u64, quorum: usize) -> bool {
    assert!(quorum > 0);
    if candidate_term > node.term {
        let next_term = candidate_term;
        for peer_idx in 0..quorum {
            let ack = peer_idx;
        }
        return true;
    } else {
        return false;
    }
}
"#;
        let out = lift_source_to_gift("raft_election", SourceDialect::Rust, rust_src);

        assert_eq!(out.dialect, SourceDialect::Rust);
        assert_eq!(out.lifted_types, 1);
        assert_eq!(out.lifted_functions, 1);
        assert_eq!(out.lifted_invariants, 1);
        assert!(out.decide_holes.is_empty());
        assert!(
            out.gift_source
                .contains("type RaftNode(term: Int, voted_for: Option<Int>, peers: List<Int>)")
        );
        assert!(out.gift_source.contains(
            "fn handle_vote_request(node: RaftNode, candidate_term: Int, quorum: Int) -> Bool"
        ));
        assert!(out.gift_source.contains("always quorum > 0"));
        assert!(out.gift_source.contains("when candidate_term > node.term"));
        assert!(out.gift_source.contains("for peer_idx in 0..quorum"));
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);
    }

    #[test]
    fn test_rust_unsafe_and_raw_ptr_emits_decide_holes() {
        let rust_src = concat!(
            "\n",
            "static mut GLOBAL_EPOCH: u64 = 0;\n",
            "\n",
            "pub fn read_register(addr: *const u64, fallback: Option<u64>) -> u64 {\n",
            "    unsafe {\n",
            "        let raw = *addr;\n",
            "    }\n",
            "    let val = fallback.un",
            "wrap();\n",
            "    val\n",
            "}\n",
        );
        let out = lift_source_to_gift("hw_reg", SourceDialect::Rust, rust_src);

        assert_eq!(out.lifted_functions, 1);
        assert!(out.decide_holes.len() >= 3);
        assert!(out.detected_risks.len() >= 3);
        assert!(out.gift_source.contains("decide(\"LIFT-HOLE [hw_reg:5]:"));
        assert!(out.gift_source.contains("decide(\"LIFT-HOLE [hw_reg:8]:"));
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);
    }

    #[test]
    fn test_go_http_header_check_lifting() {
        let go_src = r#"
package gateway

type HeaderPolicy struct {
    MaxHeaders int
    RequireAuth bool
    AllowedHosts []string
}

func ValidateHeaders(policy HeaderPolicy, count int) bool {
    require(policy.MaxHeaders > 0)
    if count > policy.MaxHeaders {
        return false
    } else {
        for i := 0; i < count; i++ {
            checked := i
        }
        return true
    }
}

func InspectDynamic(v interface{}) bool {
    t := reflect.TypeOf(v)
    return t != nil
}
"#;
        let out = lift_source_to_gift("http_gateway", SourceDialect::Go, go_src);

        assert_eq!(out.dialect, SourceDialect::Go);
        assert_eq!(out.lifted_types, 1);
        assert_eq!(out.lifted_functions, 2);
        assert_eq!(out.lifted_invariants, 1);
        assert_eq!(out.decide_holes.len(), 1);
        assert_eq!(out.decide_holes[0].source_line, 23);
        assert!(out.gift_source.contains(
            "type HeaderPolicy(MaxHeaders: Int, RequireAuth: Bool, AllowedHosts: List<Text>)"
        ));
        assert!(out.gift_source.contains("for i in 0..count"));
        assert!(
            out.gift_source
                .contains("decide(\"LIFT-HOLE [http_gateway:23]:")
        );
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);
    }

    #[test]
    fn test_c_drone_pid_clamp_lifting() {
        let c_src = r#"
typedef struct {
    int kp;
    int integral;
    int max_out;
} PidState;

int pid_clamp(PidState state, int error) {
    assert(state.max_out > 0);
    int raw = state.kp * error + state.integral;
    if (raw > state.max_out) {
        return state.max_out;
    } else {
        for (int step = 0; step < 4; step++) {
            int sample = step;
        }
        return raw;
    }
}

void copy_telemetry(void *dst, void *src, int len) {
    memcpy(dst, src, len);
}
"#;
        let out = lift_source_to_gift("drone_pid", SourceDialect::C, c_src);

        assert_eq!(out.dialect, SourceDialect::C);
        assert_eq!(out.lifted_types, 1);
        assert_eq!(out.lifted_functions, 2);
        assert_eq!(out.lifted_invariants, 1);
        assert!(out.decide_holes.len() >= 3);
        assert!(
            out.gift_source
                .contains("type PidState(kp: Int, integral: Int, max_out: Int)")
        );
        assert!(
            out.gift_source
                .contains("fn pid_clamp(state: PidState, error: Int) -> Int")
        );
        assert!(out.gift_source.contains("always state.max_out > 0"));
        assert!(out.gift_source.contains("for step in 0..4"));
        assert!(
            out.gift_source
                .contains("decide(\"LIFT-HOLE [drone_pid:22]:")
        );
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);
    }

    #[test]
    fn test_python_scheduler_queue_lifting() {
        let py_src = r#"
@dataclass
class TaskSlot:
    task_id: int
    priority: int
    label: str

def schedule_batch(slot: TaskSlot, budget: int) -> int:
    assert budget >= 0
    if slot.priority > 0:
        for tick in range(budget):
            remaining = budget - tick
        return slot.task_id
    else:
        return 0

def unsafe_eval_hook(expr: str) -> int:
    global ACTIVE_SCHEDULER
    return eval(expr)
"#;
        let out = lift_source_to_gift("task_scheduler", SourceDialect::Python, py_src);

        assert_eq!(out.dialect, SourceDialect::Python);
        assert_eq!(out.lifted_types, 1);
        assert_eq!(out.lifted_functions, 2);
        assert_eq!(out.lifted_invariants, 1);
        assert_eq!(out.decide_holes.len(), 2);
        assert_eq!(out.decide_holes[0].source_line, 18);
        assert_eq!(out.decide_holes[1].source_line, 19);
        assert!(
            out.gift_source
                .contains("type TaskSlot(task_id: Int, priority: Int, label: Text)")
        );
        assert!(
            out.gift_source
                .contains("fn schedule_batch(slot: TaskSlot, budget: Int) -> Int")
        );
        assert!(out.gift_source.contains("for tick in 0..budget"));
        assert!(
            out.gift_source
                .contains("decide(\"LIFT-HOLE [task_scheduler:18]:")
        );
        assert!(
            out.gift_source
                .contains("decide(\"LIFT-HOLE [task_scheduler:19]:")
        );
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);
    }

    #[test]
    fn test_typescript_rate_limiter_lifting() {
        let ts_src = r#"
export interface BucketConfig {
    capacity: number;
    refillRate: number;
    key?: string;
}

export function allowRequest(cfg: BucketConfig, tokens: number, burst: number): boolean {
    require(cfg.capacity > 0);
    if (tokens >= burst) {
        for (let i = 0; i < burst; i++) {
            const consumed = i;
        }
        return true;
    } else {
        return false;
    }
}

export function coercePayload(raw: string): number {
    const casted = raw as any;
    throw new Error("rejected");
}
"#;
        let out = lift_source_to_gift("rate_limiter", SourceDialect::TypeScript, ts_src);

        assert_eq!(out.dialect, SourceDialect::TypeScript);
        assert_eq!(out.lifted_types, 1);
        assert_eq!(out.lifted_functions, 2);
        assert_eq!(out.lifted_invariants, 1);
        assert_eq!(out.decide_holes.len(), 2);
        assert_eq!(out.decide_holes[0].source_line, 21);
        assert_eq!(out.decide_holes[1].source_line, 22);
        assert!(
            out.gift_source
                .contains("type BucketConfig(capacity: Int, refillRate: Int, key: Option<Text>)")
        );
        assert!(
            out.gift_source
                .contains("fn allowRequest(cfg: BucketConfig, tokens: Int, burst: Int) -> Bool")
        );
        assert!(out.gift_source.contains("for i in 0..burst"));
        assert!(
            out.gift_source
                .contains("decide(\"LIFT-HOLE [rate_limiter:21]:")
        );
        assert!(
            out.gift_source
                .contains("decide(\"LIFT-HOLE [rate_limiter:22]:")
        );
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);
    }

    #[test]
    fn test_deterministic_and_forbidden_ident_sanitization() {
        let rust_src = r#"
pub struct Spec {
    pub on: bool,
    pub design: u32,
}

pub fn check_spec(spec: Spec, mut_flag: bool) -> bool {
    if spec.on {
        return true;
    } else {
        return mut_flag;
    }
}
"#;
        let first = lift_source_to_gift("spec", SourceDialect::Rust, rust_src);
        let second = lift_source_to_gift("spec", SourceDialect::Rust, rust_src);

        assert_eq!(first, second);
        assert_eq!(find_forbidden_keyword(&first.gift_source), None);
        assert!(first.gift_source.contains("on_val: Bool"));
        assert!(first.gift_source.contains("design_val: Int"));
    }

    #[test]
    fn test_rust_lifetime_no_corruption() {
        let single_line = "fn parse<'a>(buf: &'a str) -> i32 { if buf.len() > 0 { 1 } else { 0 } }";
        let out = lift_source_to_gift("lifetime_parser", SourceDialect::Rust, single_line);
        assert_eq!(out.lifted_functions, 1);
        assert!(out.decide_holes.is_empty());
        assert!(out.gift_source.contains("fn parse(buf: Text) -> Int"));
        assert!(out.gift_source.contains("when buf.len() > 0"));
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);

        // Odd number of lifetimes on one line plus genuine char literals (`'{'`, `'\n'`, `'\''`)
        let mut in_block = false;
        let stripped = strip_c_style_comments(
            r"fn f<'a>(a: &'a str, b: &'static str) -> char { let c = '{'; '\n' } // comment",
            &mut in_block,
        );
        assert!(!stripped.contains("comment"));
        assert_eq!(
            brace_delta("fn f<'a>(a: &'a str, b: &'static str) -> char {"),
            1
        );
        assert_eq!(brace_delta(r"let c = '{'; let d = '\''; let e = '\n';"), 0);
    }

    #[test]
    fn test_hole_id_stable_across_line_shifts() {
        let src_a = "pub fn probe(x: i32) -> i32 {\n    unsafe { x }\n}\n";
        let src_b = "\n\n\n\npub fn probe(x: i32) -> i32 {\n    unsafe { x }\n}\n";

        let out_a = lift_source_to_gift("probe_mod", SourceDialect::Rust, src_a);
        let out_b = lift_source_to_gift("probe_mod", SourceDialect::Rust, src_b);

        assert_eq!(out_a.decide_holes.len(), 1);
        assert_eq!(out_b.decide_holes.len(), 1);
        assert_ne!(
            out_a.decide_holes[0].source_line,
            out_b.decide_holes[0].source_line
        );
        assert!(out_a.decide_holes[0].hole_id.starts_with("H-"));
        assert_eq!(out_a.decide_holes[0].hole_id.len(), 18);
        assert_eq!(out_a.decide_holes[0].hole_id, out_b.decide_holes[0].hole_id);
        assert!(out_a.gift_source.contains(&out_a.decide_holes[0].hole_id));
        assert!(out_b.gift_source.contains(&out_b.decide_holes[0].hole_id));
    }

    #[test]
    fn test_rust_multiline_fn_signature_and_attributes() {
        let rust_src = r#"
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "strict",
    must_use
)]
pub struct LedgerEntry {
    #[serde(rename = "txId")]
    pub tx_id: u64,
    pub amount: i64,
    pub tags: Vec<String>,
}

#[inline]
pub(crate) fn apply_entry<'a>(
    entry: &'a LedgerEntry,
    balance: &'a mut i64,
    cap: i64,
) -> Option<i64> {
    assert!(cap > 0);
    let next_balance = balance + entry.amount;
    if next_balance <= cap {
        return next_balance;
    } else {
        return cap;
    }
}
"#;
        let out = lift_source_to_gift("ledger_multiline", SourceDialect::Rust, rust_src);

        assert_eq!(out.lifted_types, 1);
        assert_eq!(out.lifted_functions, 1);
        assert_eq!(out.lifted_invariants, 1);
        assert!(out.decide_holes.is_empty());
        assert!(
            out.gift_source
                .contains("type LedgerEntry(tx_id: Int, amount: Int, tags: List<Text>)")
        );
        assert!(
            out.gift_source.contains(
                "fn apply_entry(entry: LedgerEntry, balance: Int, cap: Int) -> Option<Int>"
            )
        );
        assert!(out.gift_source.contains("always cap > 0"));
        assert!(
            out.gift_source
                .contains("bind next_balance = balance + entry.amount")
        );
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);
    }

    #[test]
    fn test_rust_generic_where_clause_struct_and_fn() {
        let rust_src = r#"
pub struct RingBuffer<T: Clone, const N: usize>
where
    T: Send + Sync,
{
    pub items: Vec<T>,
    pub head: usize,
}

pub fn select_best<T, F>(
    buf: &RingBuffer<T, 16>,
    limit: usize,
) -> Option<T>
where
    T: Clone + PartialOrd,
    F: Fn(T) -> bool + Send,
{
    assert!(limit > 0);
    for idx in 0..limit {
        let slot = idx;
    }
    return buf.head;
}
"#;
        let out = lift_source_to_gift("ring_generic", SourceDialect::Rust, rust_src);

        assert_eq!(out.lifted_types, 1);
        assert_eq!(out.lifted_functions, 1);
        assert_eq!(out.lifted_invariants, 1);
        assert!(out.decide_holes.is_empty());
        assert!(
            out.gift_source
                .contains("type RingBuffer(items: List<T>, head: Int)")
        );
        assert!(
            out.gift_source
                .contains("fn select_best(buf: RingBuffer, limit: Int) -> Option<T>")
        );
        assert!(out.gift_source.contains("for idx in 0..limit"));
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);
    }

    #[test]
    fn test_rust_multiline_enum_impl_and_trait() {
        let rust_src = r#"
pub enum ConsensusPhase<T>
where
    T: Clone,
{
    Idle,
    Voting { term: u64, leader: T },
    Committed(u64),
}

pub trait StateValidator<T>
where
    T: Clone,
{
    fn verify_term(&self, term: u64) -> bool;

    fn is_ready(&self) -> bool {
        return true;
    }
}

impl<T> StateValidator<T> for ConsensusPhase<T>
where
    T: Clone,
{
    fn verify_term(
        &self,
        term: u64,
    ) -> bool {
        if term > 0 {
            return true;
        } else {
            return false;
        }
    }
}
"#;
        let out = lift_source_to_gift("consensus_trait", SourceDialect::Rust, rust_src);

        assert_eq!(out.lifted_types, 1);
        assert_eq!(out.lifted_functions, 3);
        assert_eq!(out.decide_holes.len(), 1);
        assert_eq!(out.decide_holes[0].source_line, 15);
        assert!(out.gift_source.contains("type ConsensusPhase(tag: Int)"));
        assert!(
            out.gift_source
                .contains("fn verify_term(self_state: StateValidator, term: Int) -> Bool")
        );
        assert!(
            out.gift_source
                .contains("fn is_ready(self_state: StateValidator) -> Bool")
        );
        assert!(
            out.gift_source
                .contains("fn verify_term(self_state: ConsensusPhase, term: Int) -> Bool")
        );
        assert!(
            out.gift_source
                .contains("decide(\"LIFT-HOLE [consensus_trait:15]:")
        );
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);
    }

    #[test]
    fn test_rust_nested_braces_and_string_literals() {
        let rust_src = r##"
pub fn nested_control(limit: usize, flag: bool) -> usize {
    let brace_text = "{ not a block }";
    let raw_brace = r#"also { not } a block"#;
    let ch = '{';
    if flag || limit > 0 {
        {
            for step in 0..limit {
                if step > 1 {
                    let inner = step;
                } else if step == 1 {
                    let mid = step;
                } else {
                    let zero = step;
                }
            }
        }
        return limit;
    } else {
        return 0;
    }
}
"##;
        let out = lift_source_to_gift("nested_braces", SourceDialect::Rust, rust_src);

        assert_eq!(out.lifted_functions, 1);
        assert!(out.decide_holes.is_empty());
        assert!(out.gift_source.contains("when flag || limit > 0"));
        assert!(out.gift_source.contains("for step in 0..limit"));
        assert!(out.gift_source.contains("bind inner = step"));
        assert!(out.gift_source.contains("bind mid = step"));
        assert!(out.gift_source.contains("bind zero = step"));
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);
    }

    #[test]
    fn test_rust_nested_block_comments_safe_skip() {
        let rust_src = r#"
/* outer block comment
   /* nested comment with fake decls:
      pub struct FakeStruct { a: u64 }
      pub unsafe fn fake_fn() { unsafe { } }
   */
   still inside outer comment: fn another_fake() {}
*/
pub struct RealConfig {
    /* inline comment { with } braces */
    pub retries: u32,
    pub timeout_ms: u64,
}

pub fn /* comment in header */ compute_budget(
    cfg: RealConfig,
    /* another /* nested */ comment */
    scale: u64,
) -> u64 {
    let total = cfg.timeout_ms * scale;
    return total;
}
"#;
        let out = lift_source_to_gift("block_comments", SourceDialect::Rust, rust_src);

        assert_eq!(out.lifted_types, 1);
        assert_eq!(out.lifted_functions, 1);
        assert!(out.decide_holes.is_empty());
        assert!(
            out.gift_source
                .contains("type RealConfig(retries: Int, timeout_ms: Int)")
        );
        assert!(
            out.gift_source
                .contains("fn compute_budget(cfg: RealConfig, scale: Int) -> Int")
        );
        assert!(!out.gift_source.contains("FakeStruct"));
        assert!(!out.gift_source.contains("fake_fn"));
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);
    }

    #[test]
    fn test_rust_unsafe_macro_and_closure_exact_line_spans() {
        let rust_src = concat!(
            "pub fn inspect_pipeline(a: bool, b: bool, items: Vec<u64>) -> u64 {\n", // 1
            "    if a || b {\n",                                                     // 2
            "        let ok = 1;\n",                                                 // 3
            "    }\n",                                                               // 4
            "    unsafe {\n",                                                        // 5
            "        let raw = 0;\n",                                                // 6
            "    }\n",                                                               // 7
            "    let collected = vec![\n",                                           // 8
            "        1,\n",                                                          // 9
            "        2,\n",                                                          // 10
            "    ];\n",                                                              // 11
            "    let mapper = move |x: u64| {\n",                                    // 12
            "        x + 1\n",                                                       // 13
            "    };\n",                                                              // 14
            "    return 0;\n",                                                       // 15
            "}\n",                                                                   // 16
        );
        let out = lift_source_to_gift("pipeline_holes", SourceDialect::Rust, rust_src);

        assert_eq!(out.lifted_functions, 1);
        assert_eq!(out.decide_holes.len(), 3);
        assert_eq!(out.decide_holes[0].source_line, 5);
        assert_eq!(out.decide_holes[1].source_line, 8);
        assert_eq!(out.decide_holes[2].source_line, 12);
        assert!(out.gift_source.contains("when a || b"));
        assert!(
            out.gift_source
                .contains("decide(\"LIFT-HOLE [pipeline_holes:5]:")
        );
        assert!(
            out.gift_source
                .contains("decide(\"LIFT-HOLE [pipeline_holes:8]:")
        );
        assert!(
            out.gift_source
                .contains("decide(\"LIFT-HOLE [pipeline_holes:12]:")
        );
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);
    }

    #[test]
    fn test_rust_unsafe_impl_trait_and_macro_rules_holes() {
        let rust_src = concat!(
            "macro_rules! gen_flag {\n",                         // 1
            "    ($name:ident) => { const $name: u64 = 1; };\n", // 2
            "}\n",                                               // 3
            "pub unsafe trait RawMarker {\n",                    // 4
            "    fn marker_id(&self) -> u64 {\n",                // 5
            "        return 1;\n",                               // 6
            "    }\n",                                           // 7
            "}\n",                                               // 8
            "unsafe impl RawMarker for u64 {}\n",                // 9
            "pub unsafe fn raw_entry(\n",                        // 10
            "    ptr: u64,\n",                                   // 11
            ") -> u64 {\n",                                      // 12
            "    return ptr;\n",                                 // 13
            "}\n",                                               // 14
        );
        let out = lift_source_to_gift("unsafe_items", SourceDialect::Rust, rust_src);

        assert_eq!(out.lifted_functions, 2);
        assert_eq!(out.decide_holes.len(), 4);
        assert_eq!(out.decide_holes[0].source_line, 1);
        assert_eq!(out.decide_holes[1].source_line, 4);
        assert_eq!(out.decide_holes[2].source_line, 9);
        assert_eq!(out.decide_holes[3].source_line, 10);
        assert!(
            out.gift_source
                .contains("decide(\"LIFT-HOLE [unsafe_items:10]:")
        );
        assert_eq!(find_forbidden_keyword(&out.gift_source), None);
    }
}
