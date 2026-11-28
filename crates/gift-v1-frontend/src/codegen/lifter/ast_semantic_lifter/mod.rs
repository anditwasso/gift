//! @spec(ADR-074, EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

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

mod dialect_lifters;
mod emit_and_helpers;
mod rust_lifter;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use dialect_lifters::{lift_c, lift_go, lift_python, lift_typescript};
use emit_and_helpers::{
    compute_hole_id, emit_gift_module, extract_generic_arg, is_c_string_type,
    sanitize_gift_ident, sanitize_hole_reason, sanitize_module_name, sanitize_type_name,
    strip_type_qualifiers,
};
use rust_lifter::lift_rust_source;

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
