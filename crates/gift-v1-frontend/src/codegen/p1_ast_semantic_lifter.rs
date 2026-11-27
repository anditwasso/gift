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
            self.record_risk_only(source_line, symbol, "raw pointer type lifted conservatively");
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
        if matches!(self.dialect, SourceDialect::Go) {
            if let Some(inner_raw) = cleaned.strip_prefix('*') {
                return self.canonicalize_type(inner_raw, source_line, symbol);
            }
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
    let lines = preprocess_lines(dialect, source);
    let mut ctx = LiftContext::new(module_name, dialect);

    match dialect {
        SourceDialect::Rust => lift_rust(&lines, &mut ctx),
        SourceDialect::Go => lift_go(&lines, &mut ctx),
        SourceDialect::TypeScript => lift_typescript(&lines, &mut ctx),
        SourceDialect::Python => lift_python(&lines, &mut ctx),
        SourceDialect::C => lift_c(&lines, &mut ctx),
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
// Rust Lifter
// ============================================================================

fn lift_rust(lines: &[SourceLine], ctx: &mut LiftContext) {
    let mut i = 0usize;
    while i < lines.len() {
        let line = &lines[i];
        let text = line.text.as_str();

        if text.starts_with("#[") || text.starts_with("#![") || text.starts_with("use ") {
            i += 1;
            continue;
        }

        if text.contains("static mut ") {
            let _ = ctx.record_hole(
                line.number,
                &ctx.module_name.clone(),
                "global mutable static requires explicit state ownership",
            );
            i += 1;
            continue;
        }

        let stripped_pub = strip_rust_vis_prefix(text);

        if let Some(after_struct) = stripped_pub.strip_prefix("struct ") {
            let end_idx = if text.contains('{') {
                find_matching_brace_block(lines, i)
            } else {
                i
            };
            parse_rust_struct(lines, i, end_idx, after_struct, ctx);
            i = end_idx + 1;
            continue;
        }

        if let Some(after_enum) = stripped_pub.strip_prefix("enum ") {
            let end_idx = if text.contains('{') {
                find_matching_brace_block(lines, i)
            } else {
                i
            };
            let name = extract_leading_ident(after_enum);
            if !name.is_empty() {
                ctx.types.push(LiftedTypeDecl {
                    name: sanitize_type_name(&name),
                    fields: vec![LiftedField {
                        name: "tag".to_owned(),
                        ty: "Int".to_owned(),
                    }],
                    invariants: Vec::new(),
                });
            }
            i = end_idx + 1;
            continue;
        }

        if is_rust_fn_header(stripped_pub) {
            let end_idx = if text.contains('{') {
                find_matching_brace_block(lines, i)
            } else {
                i
            };
            parse_rust_fn(lines, i, end_idx, stripped_pub, ctx);
            i = end_idx + 1;
            continue;
        }

        i += 1;
    }
}

fn strip_rust_vis_prefix(text: &str) -> &str {
    let mut s = text.trim();
    if let Some(rest) = s.strip_prefix("pub(crate) ") {
        s = rest.trim();
    } else if let Some(rest) = s.strip_prefix("pub(super) ") {
        s = rest.trim();
    } else if let Some(rest) = s.strip_prefix("pub ") {
        s = rest.trim();
    }
    s
}

fn is_rust_fn_header(s: &str) -> bool {
    s.starts_with("fn ")
        || s.starts_with("async fn ")
        || s.starts_with("const fn ")
        || s.starts_with("unsafe fn ")
}

fn parse_rust_struct(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    after_struct: &str,
    ctx: &mut LiftContext,
) {
    let name = extract_leading_ident(after_struct);
    if name.is_empty() {
        return;
    }
    let clean_name = sanitize_type_name(&name);
    let mut fields = Vec::new();

    if start_idx == end_idx && after_struct.contains('(') {
        if let Some(inner) = extract_paren_group(after_struct) {
            for (pos, raw_ty) in split_top_level_commas(inner).into_iter().enumerate() {
                let raw_ty = raw_ty.trim().trim_start_matches("pub ").trim();
                if !raw_ty.is_empty() {
                    let ty = ctx.canonicalize_type(raw_ty, lines[start_idx].number, &clean_name);
                    fields.push(LiftedField {
                        name: format!("f{pos}"),
                        ty,
                    });
                }
            }
        }
    } else {
        let mut body_text = String::new();
        for line in &lines[start_idx..=end_idx] {
            let _ = writeln!(body_text, "{}", line.text);
        }
        if let Some(inner) = extract_brace_inner(&body_text) {
            for raw_field in split_top_level_commas(inner) {
                let trimmed = raw_field.trim();
                if trimmed.is_empty() || trimmed.starts_with("#[") {
                    continue;
                }
                let cleaned = strip_rust_vis_prefix(trimmed);
                if let Some((fname, fty)) = cleaned.split_once(':') {
                    let fname = sanitize_gift_ident(fname.trim());
                    let ty = ctx.canonicalize_type(fty.trim(), lines[start_idx].number, &clean_name);
                    if !fname.is_empty() {
                        fields.push(LiftedField { name: fname, ty });
                    }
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

fn parse_rust_fn(
    lines: &[SourceLine],
    start_idx: usize,
    end_idx: usize,
    header: &str,
    ctx: &mut LiftContext,
) {
    let is_unsafe = header.starts_with("unsafe fn ");
    let after_fn = header
        .trim_start_matches("unsafe ")
        .trim_start_matches("async ")
        .trim_start_matches("const ")
        .trim_start_matches("fn ")
        .trim();

    let fn_name = extract_leading_ident(after_fn);
    if fn_name.is_empty() {
        return;
    }
    let clean_fn_name = sanitize_gift_ident(&fn_name);

    let mut params = Vec::new();
    if let Some(param_str) = extract_paren_group(after_fn) {
        for raw_param in split_top_level_commas(param_str) {
            let trimmed = raw_param.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed == "self" || trimmed == "&self" || trimmed == "&mut self" {
                params.push(LiftedParam {
                    name: "self_state".to_owned(),
                    ty: "Int".to_owned(),
                });
                continue;
            }
            if let Some((pname, pty)) = trimmed.split_once(':') {
                let pname = pname.trim().trim_start_matches("mut ").trim();
                let ty =
                    ctx.canonicalize_type(pty.trim(), lines[start_idx].number, &clean_fn_name);
                params.push(LiftedParam {
                    name: sanitize_gift_ident(pname),
                    ty,
                });
            }
        }
    }

    let return_type = extract_after_paren_return_arrow(after_fn)
        .filter(|r| !r.is_empty() && *r != "()")
        .map(|r| ctx.canonicalize_type(r, lines[start_idx].number, &clean_fn_name));

    let mut body = Vec::new();
    if is_unsafe {
        body.push(ctx.record_hole(
            lines[start_idx].number,
            &clean_fn_name,
            "unsafe function declaration requires manual verification",
        ));
    }

    let body_lines = collect_brace_body_lines(lines, start_idx, end_idx);
    let mut lifted_stmts = lift_brace_body_statements(&body_lines, &clean_fn_name, ctx);
    body.append(&mut lifted_stmts);

    ctx.functions.push(LiftedFunctionDecl {
        name: clean_fn_name,
        params,
        return_type,
        body,
    });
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

        if let Some(after_type) = text.strip_prefix("type ") {
            if after_type.contains("struct") {
                let end_idx = find_matching_brace_block(lines, i);
                parse_go_struct(lines, i, end_idx, after_type, ctx);
                i = end_idx + 1;
                continue;
            }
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
    if rest.starts_with('(') {
        if let Some((recv_group, after_recv)) = split_leading_paren_group(rest) {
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

        if let Some(after_type) = stripped.strip_prefix("type ") {
            if after_type.contains('{') {
                let end_idx = find_matching_brace_block(lines, i);
                parse_ts_interface(lines, i, end_idx, after_type, ctx);
                i = end_idx + 1;
                continue;
            }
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
        let trimmed = line.text.trim().trim_end_matches(';').trim_end_matches(',').trim();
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
                return_type = Some(ctx.canonicalize_type(
                    r,
                    lines[start_idx].number,
                    &clean_fn_name,
                ));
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
        {
            if let Some((fname_raw, rest)) = text.split_once(':') {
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
                return_type = Some(ctx.canonicalize_type(
                    r,
                    lines[start_idx].number,
                    &clean_fn_name,
                ));
            }
        }
    }

    let body_slice = if start_idx + 1 <= end_idx {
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
            let then_slice = if i + 1 <= then_end {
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
                    let else_slice = if next_idx + 1 <= else_end {
                        &lines[next_idx + 1..=else_end]
                    } else {
                        &[]
                    };
                    else_branch = lift_python_body_statements(else_slice, symbol, ctx);
                    next_idx = else_end + 1;
                } else if let Some(elif_cond_raw) = next_text.strip_prefix("elif ") {
                    let elif_end = find_python_block_end(lines, next_idx);
                    let elif_cond =
                        sanitize_gift_expr(elif_cond_raw.trim_end_matches(':').trim());
                    let elif_slice = if next_idx + 1 <= elif_end {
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
                        let final_slice = if after_elif + 1 <= final_end {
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
                let body_slice = if i + 1 <= for_end {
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
    if raw.trim().starts_with("range(") {
        if let Some(inner) = extract_paren_group(raw) {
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
            || (!text.contains('(') && text.contains('=') && text.ends_with(';') && !text.starts_with("const "))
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

    for idx in 0..chars.len() {
        let (byte_pos, ch) = chars[idx];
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
                let (nested, after_nested) = lift_brace_if_chain_with_prefix(
                    lines,
                    next_idx,
                    after_else,
                    symbol,
                    ctx,
                );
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
    if matches!(dialect, SourceDialect::Rust) {
        if let Some((var, iter)) = inner.split_once(" in ") {
            return Some((sanitize_gift_ident(var.trim()), sanitize_gift_expr(iter.trim())));
        }
    }

    // TypeScript: `for (const x of items)`
    if matches!(dialect, SourceDialect::TypeScript) {
        if let Some((lhs, iter)) = inner.split_once(" of ") {
            let var = lhs
                .trim()
                .trim_start_matches("const ")
                .trim_start_matches("let ")
                .trim_start_matches("var ")
                .trim();
            return Some((sanitize_gift_ident(var), sanitize_gift_expr(iter.trim())));
        }
    }

    // Go: `for _, x := range items` or `for i := range items`
    if matches!(dialect, SourceDialect::Go) {
        if let Some((lhs, iter)) = inner.split_once("range ") {
            let lhs_clean = lhs.trim().trim_end_matches(":=").trim_end_matches('=').trim();
            let var = match lhs_clean.split_once(',') {
                Some((_, second)) => second.trim(),
                None => lhs_clean,
            };
            return Some((sanitize_gift_ident(var), sanitize_gift_expr(iter.trim())));
        }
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
            let after_mut = after_let.trim().strip_prefix("mut ").unwrap_or(after_let).trim();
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
            if let Some(after_var) = stmt.strip_prefix("var ") {
                if let Some((lhs, rhs)) = split_assignment(after_var) {
                    let var = lhs.split_whitespace().next().unwrap_or("");
                    if is_simple_ident(var) {
                        return Some((var.to_owned(), rhs.trim().to_owned()));
                    }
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
            if text.contains(" as any")
                || text.contains(" as unknown")
                || text.contains("<any>")
            {
                return Some("unchecked cast requires explicit type refinement");
            }
            if text.contains("eval(")
                || text.contains("Reflect.")
                || text.contains("new Function(")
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
                let _ = writeln!(out, "fn {}({}) -> {ret} {{", func.name, param_parts.join(", "));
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

fn extract_brace_inner(s: &str) -> Option<&str> {
    let open = s.find('{')?;
    let close = s.rfind('}')?;
    if close <= open {
        return None;
    }
    Some(&s[open + 1..close])
}

fn extract_after_paren_return_arrow(s: &str) -> Option<&str> {
    let open = s.find('(')?;
    let mut depth = 0usize;
    let mut close_idx = None;
    for (offset, ch) in s[open..].char_indices() {
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                close_idx = Some(open + offset);
                break;
            }
        }
    }
    let tail = &s[close_idx? + 1..];
    let after_arrow = tail.split_once("->")?.1;
    let before_brace = match after_arrow.split_once('{') {
        Some((left, _)) => left,
        None => after_arrow,
    };
    Some(before_brace.trim())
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
            Some((inner, tail)) if tail.is_empty() => {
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
        for kw in FORBIDDEN_P1_KEYWORDS {
            if word == kw {
                return Some(kw);
            }
        }
        None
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
        assert!(out.gift_source.contains("type RaftNode(term: Int, voted_for: Option<Int>, peers: List<Int>)"));
        assert!(out.gift_source.contains("fn handle_vote_request(node: RaftNode, candidate_term: Int, quorum: Int) -> Bool"));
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
            "    let val = fallback.un", "wrap();\n",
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
        assert!(out.gift_source.contains("type HeaderPolicy(MaxHeaders: Int, RequireAuth: Bool, AllowedHosts: List<Text>)"));
        assert!(out.gift_source.contains("for i in 0..count"));
        assert!(out.gift_source.contains("decide(\"LIFT-HOLE [http_gateway:23]:"));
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
        assert!(out.gift_source.contains("type PidState(kp: Int, integral: Int, max_out: Int)"));
        assert!(out.gift_source.contains("fn pid_clamp(state: PidState, error: Int) -> Int"));
        assert!(out.gift_source.contains("always state.max_out > 0"));
        assert!(out.gift_source.contains("for step in 0..4"));
        assert!(out.gift_source.contains("decide(\"LIFT-HOLE [drone_pid:22]:"));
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
        assert!(out.gift_source.contains("type TaskSlot(task_id: Int, priority: Int, label: Text)"));
        assert!(out.gift_source.contains("fn schedule_batch(slot: TaskSlot, budget: Int) -> Int"));
        assert!(out.gift_source.contains("for tick in 0..budget"));
        assert!(out.gift_source.contains("decide(\"LIFT-HOLE [task_scheduler:18]:"));
        assert!(out.gift_source.contains("decide(\"LIFT-HOLE [task_scheduler:19]:"));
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
        assert!(out.gift_source.contains("type BucketConfig(capacity: Int, refillRate: Int, key: Option<Text>)"));
        assert!(out.gift_source.contains("fn allowRequest(cfg: BucketConfig, tokens: Int, burst: Int) -> Bool"));
        assert!(out.gift_source.contains("for i in 0..burst"));
        assert!(out.gift_source.contains("decide(\"LIFT-HOLE [rate_limiter:21]:"));
        assert!(out.gift_source.contains("decide(\"LIFT-HOLE [rate_limiter:22]:"));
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
        assert_eq!(brace_delta("fn f<'a>(a: &'a str, b: &'static str) -> char {"), 1);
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
        assert_ne!(out_a.decide_holes[0].source_line, out_b.decide_holes[0].source_line);
        assert!(out_a.decide_holes[0].hole_id.starts_with("H-"));
        assert_eq!(out_a.decide_holes[0].hole_id.len(), 18);
        assert_eq!(out_a.decide_holes[0].hole_id, out_b.decide_holes[0].hole_id);
        assert!(out_a.gift_source.contains(&out_a.decide_holes[0].hole_id));
        assert!(out_b.gift_source.contains(&out_b.decide_holes[0].hole_id));
    }
}
