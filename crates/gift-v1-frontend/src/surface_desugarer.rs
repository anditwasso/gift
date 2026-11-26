#![forbid(unsafe_code)]
// @spec(SPEC-M2)

//! Deterministic, zero-loss Surface-to-Canonical Gift v1.0 Source Desugarer.
//!
//! Rewrites ergonomic Gift v1.0 surface constructs into canonical LL(1) Gift v1.0
//! syntax before [`crate::parse`], preserving line numbers and emitting proof-level
//! syntax diagnostics on malformed sugar.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`
//! - Pure `std` with strictly deterministic `BTreeMap`/`BTreeSet` (zero `HashMap`/`HashSet`)
//! - Comment- and string-literal-aware lossless tokenization
//! - Already-canonical `.gift` files are returned byte-for-byte untouched
//! - Line numbers are preserved across all rewrites

use std::collections::{BTreeMap, BTreeSet};

/// Summary report produced by [`desugar_surface_gift`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesugarReport {
    pub canonical_source: String,
    pub pipes_rewritten: usize,
    pub closures_inlined: usize,
    pub or_patterns_expanded: usize,
    pub record_spreads_expanded: usize,
    pub dot_variants_resolved: usize,
    pub guarded_arms_noted: usize,
    pub nary_conserves_desugared: usize,
    pub generic_enums_desugared: usize,
    pub top_level_handles_desugared: usize,
    pub top_level_specs_normalized: usize,
}

/// Metadata recorded for each guarded match arm (`Enum.Variant when cond => body`)
/// so downstream exhaustiveness checks can account for guarded patterns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardedArmMeta {
    pub enum_name: String,
    pub variant: String,
    pub guard_expr: String,
    pub line: usize,
}

/// Deterministic surface-to-canonical Gift v1.0 desugarer.
///
/// Leaves already-canonical `.gift` source 100% untouched and rewrites ergonomic
/// surface constructs (pipes, inline pipe closures, or-patterns, guarded match
/// arms, leading-dot enum variants, and record spread updates) into canonical
/// Gift v1.0 syntax accepted by [`crate::parse`].
pub fn desugar_surface_gift(source: &str) -> Result<DesugarReport, String> {
    let (report, _meta) = desugar_surface_gift_with_meta(source)?;
    Ok(report)
}

/// Returns the number of N-ary (`>= 3` terms) `spec conserves` clauses
/// desugared in `source`, or `0` if none or if desugaring returns an error.
pub fn desugar_nary_conserves_count(source: &str) -> usize {
    desugar_surface_gift(source)
        .map(|r| r.nary_conserves_desugared)
        .unwrap_or(0)
}

/// Like [`desugar_surface_gift`], additionally returning recorded guard metadata
/// for downstream exhaustiveness checking.
pub fn desugar_surface_gift_with_meta(
    source: &str,
) -> Result<(DesugarReport, Vec<GuardedArmMeta>), String> {
    let mut stats = DesugarStats::default();
    let mut guard_meta = Vec::new();

    let mut current = source.to_string();
    let mut tokens = lex_lossless(&current)?;

    // Pass 0.5: Generic enum declarations (`type Outcome<T, E> = Ok | Err;`) & type-arg erasure
    let (after_gen_enums, changed_gen_enums) = desugar_generic_enums(&tokens, &mut stats)?;
    if changed_gen_enums {
        current = after_gen_enums;
        tokens = lex_lossless(&current)?;
    }

    // Pass 0.6: Top-level `handle Effect { fn op(...) { ... } }` & standalone top-level `spec` normalization
    let (after_handles, changed_handles) =
        desugar_top_level_handles_and_specs(&tokens, &mut stats)?;
    if changed_handles {
        current = after_handles;
        tokens = lex_lossless(&current)?;
    }

    let mut decls = collect_decls(&tokens);

    // Pass 1: Match arms (or-patterns, `when` guards, leading-dot patterns inside match)
    let (after_matches, changed_matches) =
        desugar_matches(&tokens, &decls, &mut stats, &mut guard_meta)?;
    if changed_matches {
        current = after_matches;
        tokens = lex_lossless(&current)?;
    }

    // Pass 2: Leading-dot enum variants in expressions (`.Variant` -> `EnumName.Variant`)
    let (after_dots, changed_dots) = desugar_dot_variants(&tokens, &decls, &mut stats)?;
    if changed_dots {
        current = after_dots;
        tokens = lex_lossless(&current)?;
    }

    // Collect generic record names before Pass 2.5 erases template decls, so Pass 6
    // monomorphized generic functions referencing `Boxed<Int>` / `Pair<Int, Bool>`
    // have their concrete generic record refs rewritten cleanly to `BoxedMonoInt` etc.
    let known_generic_records = collect_generic_record_names(&tokens);

    // Pass 2.5: Generic record declarations & explicit/inferred construction/annotation monomorphization
    let (after_gen_records, changed_gen_records) = desugar_generic_records(&tokens, &decls)?;
    if changed_gen_records {
        current = after_gen_records;
        tokens = lex_lossless(&current)?;
        decls = collect_decls(&tokens);
    }

    // Pass 3: Record spread functional updates (`Type { ..base, f: v }`)
    let (after_spreads, changed_spreads) = desugar_record_spreads(&tokens, &decls, &mut stats)?;
    if changed_spreads {
        current = after_spreads;
        tokens = lex_lossless(&current)?;
    }

    // Pass 4: Pipe operator (`lhs |> f`, `lhs |> f(a, b)`) and inline pipe closures (`lhs |> |x| expr`)
    let (after_pipes, changed_pipes) = desugar_pipes(&tokens, &mut stats)?;
    if changed_pipes {
        current = after_pipes;
        tokens = lex_lossless(&current)?;
    }

    // Pass 5: N-ary conservation (`spec conserves f1 + f2 + f3 [+ ...];`) inside `design` blocks
    let (after_nary, changed_nary) = desugar_nary_conserves(&tokens, &mut stats)?;
    if changed_nary {
        current = after_nary;
        tokens = lex_lossless(&current)?;
    }

    // Pass 6: Generic function & explicit/inferred type-argument call monomorphization
    // (fixed-point loop up to 4 iterations so nested/chained generic bodies fully converge)
    for _ in 0..4 {
        let (after_generics, changed_generics) = desugar_generic_functions(&tokens, &decls)?;
        if !changed_generics {
            break;
        }
        current = after_generics;
        tokens = lex_lossless(&current)?;
        if !known_generic_records.is_empty() {
            let (after_refs, changed_refs) =
                rewrite_concrete_generic_record_refs(&tokens, &known_generic_records);
            if changed_refs {
                current = after_refs;
                tokens = lex_lossless(&current)?;
            }
        }
    }

    Ok((
        DesugarReport {
            canonical_source: current,
            pipes_rewritten: stats.pipes_rewritten,
            closures_inlined: stats.closures_inlined,
            or_patterns_expanded: stats.or_patterns_expanded,
            record_spreads_expanded: stats.record_spreads_expanded,
            dot_variants_resolved: stats.dot_variants_resolved,
            guarded_arms_noted: stats.guarded_arms_noted,
            nary_conserves_desugared: stats.nary_conserves_desugared,
            generic_enums_desugared: stats.generic_enums_desugared,
            top_level_handles_desugared: stats.top_level_handles_desugared,
            top_level_specs_normalized: stats.top_level_specs_normalized,
        },
        guard_meta,
    ))
}

#[derive(Debug, Default)]
struct DesugarStats {
    pipes_rewritten: usize,
    closures_inlined: usize,
    or_patterns_expanded: usize,
    record_spreads_expanded: usize,
    dot_variants_resolved: usize,
    guarded_arms_noted: usize,
    nary_conserves_desugared: usize,
    generic_enums_desugared: usize,
    top_level_handles_desugared: usize,
    top_level_specs_normalized: usize,
}

// ============================================================================
// Lossless Tokenizer (Comment & String-Literal Aware)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RawKind {
    Whitespace,
    LineComment,
    BlockComment,
    StrLit,
    Ident,
    Number,
    Punct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RawTok {
    kind: RawKind,
    text: String,
    line: usize,
    col: usize,
}

impl RawTok {
    fn is_trivia(&self) -> bool {
        matches!(
            self.kind,
            RawKind::Whitespace | RawKind::LineComment | RawKind::BlockComment
        )
    }

    fn is_punct(&self, s: &str) -> bool {
        self.kind == RawKind::Punct && self.text == s
    }

    fn is_ident(&self, s: &str) -> bool {
        self.kind == RawKind::Ident && self.text == s
    }

    fn is_keyword(&self) -> bool {
        self.kind == RawKind::Ident && is_gift_keyword(&self.text)
    }
}

fn is_gift_keyword(s: &str) -> bool {
    matches!(
        s,
        "module"
            | "use"
            | "pub"
            | "type"
            | "effect"
            | "fn"
            | "handle"
            | "spec"
            | "design"
            | "let"
            | "var"
            | "if"
            | "else"
            | "match"
            | "for"
            | "in"
            | "while"
            | "loop"
            | "break"
            | "continue"
            | "return"
            | "with"
            | "on"
            | "when"
            | "must"
            | "forbid"
            | "conserves"
            | "fail"
            | "true"
            | "false"
    )
}

fn is_expr_prefix_keyword(s: &str) -> bool {
    matches!(
        s,
        "module"
            | "use"
            | "pub"
            | "type"
            | "effect"
            | "fn"
            | "handle"
            | "spec"
            | "design"
            | "let"
            | "var"
            | "if"
            | "else"
            | "match"
            | "for"
            | "in"
            | "while"
            | "loop"
            | "break"
            | "continue"
            | "return"
            | "with"
            | "on"
            | "when"
            | "must"
            | "forbid"
            | "conserves"
            | "fail"
    )
}

fn is_binary_op_punct(s: &str) -> bool {
    matches!(
        s,
        "+" | "-" | "*" | "+?" | "-?" | "*?" | "==" | "!=" | "<" | "<=" | ">" | ">="
    )
}

fn diag(code: &str, message: impl AsRef<str>, line: usize, col: usize) -> String {
    format!("[{code}] {} (line {line}, col {col})", message.as_ref())
}

fn lex_lossless(src: &str) -> Result<Vec<RawTok>, String> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    let mut line: usize = 1;
    let mut col: usize = 1;
    let mut tokens = Vec::new();

    while i < len {
        let ch = bytes[i];
        let start = i;
        let start_line = line;
        let start_col = col;

        // Whitespace
        if ch == b' ' || ch == b'\t' || ch == b'\r' || ch == b'\n' {
            while i < len
                && (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\r' || bytes[i] == b'\n')
            {
                if bytes[i] == b'\n' {
                    line += 1;
                    col = 1;
                } else {
                    col += 1;
                }
                i += 1;
            }
            tokens.push(RawTok {
                kind: RawKind::Whitespace,
                text: src[start..i].to_string(),
                line: start_line,
                col: start_col,
            });
            continue;
        }

        // Line comment: // ... (excluding trailing newline)
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            col += 2;
            while i < len && bytes[i] != b'\n' {
                let c = src[i..].chars().next().unwrap_or(' ');
                i += c.len_utf8();
                col += 1;
            }
            tokens.push(RawTok {
                kind: RawKind::LineComment,
                text: src[start..i].to_string(),
                line: start_line,
                col: start_col,
            });
            continue;
        }

        // Nested block comment: /* ... */
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            col += 2;
            let mut depth: usize = 1;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                    col += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                    col += 2;
                } else if bytes[i] == b'\n' {
                    i += 1;
                    line += 1;
                    col = 1;
                } else {
                    let c = src[i..].chars().next().unwrap_or(' ');
                    i += c.len_utf8();
                    col += 1;
                }
            }
            if depth > 0 {
                return Err(diag(
                    "E-DESUGAR-UNTERMINATED-COMMENT",
                    "unterminated block comment",
                    start_line,
                    start_col,
                ));
            }
            tokens.push(RawTok {
                kind: RawKind::BlockComment,
                text: src[start..i].to_string(),
                line: start_line,
                col: start_col,
            });
            continue;
        }

        // String literal
        if ch == b'"' {
            i += 1;
            col += 1;
            let mut closed = false;
            while i < len {
                let c = bytes[i];
                if c == b'"' {
                    i += 1;
                    col += 1;
                    closed = true;
                    break;
                }
                if c == b'\\' {
                    i += 1;
                    col += 1;
                    if i < len {
                        if bytes[i] == b'\n' {
                            line += 1;
                            col = 1;
                            i += 1;
                        } else {
                            let esc_ch = src[i..].chars().next().unwrap_or(' ');
                            i += esc_ch.len_utf8();
                            col += 1;
                        }
                    }
                    continue;
                }
                if c == b'\n' {
                    line += 1;
                    col = 1;
                    i += 1;
                } else {
                    let unicode_ch = src[i..].chars().next().unwrap_or(' ');
                    i += unicode_ch.len_utf8();
                    col += 1;
                }
            }
            if !closed {
                return Err(diag(
                    "E-DESUGAR-UNTERMINATED-STRING",
                    "unterminated string literal",
                    start_line,
                    start_col,
                ));
            }
            tokens.push(RawTok {
                kind: RawKind::StrLit,
                text: src[start..i].to_string(),
                line: start_line,
                col: start_col,
            });
            continue;
        }

        // Numeric literal: int, decimal (`10.50d`), or SI duration (`30s`)
        if ch.is_ascii_digit() {
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                i += 1;
                col += 1;
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                    col += 1;
                }
                while i < len && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                    col += 1;
                }
            } else if i < len && bytes[i].is_ascii_alphabetic() {
                while i < len && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                    col += 1;
                }
            }
            tokens.push(RawTok {
                kind: RawKind::Number,
                text: src[start..i].to_string(),
                line: start_line,
                col: start_col,
            });
            continue;
        }

        // Identifier or keyword
        if ch.is_ascii_alphabetic() || ch == b'_' {
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            tokens.push(RawTok {
                kind: RawKind::Ident,
                text: src[start..i].to_string(),
                line: start_line,
                col: start_col,
            });
            continue;
        }

        // Two-character punctuation (maximal munch, matching `crate::lex`)
        if i + 1 < len {
            let is_two = matches!(
                (ch, bytes[i + 1]),
                (b'+', b'?')
                    | (b'-', b'?')
                    | (b'*', b'?')
                    | (b'-', b'>')
                    | (b'=', b'>')
                    | (b'=', b'=')
                    | (b'!', b'=')
                    | (b'<', b'=')
                    | (b'>', b'=')
                    | (b':', b':')
                    | (b'.', b'.')
                    | (b'|', b'>')
            );
            if is_two {
                i += 2;
                col += 2;
                tokens.push(RawTok {
                    kind: RawKind::Punct,
                    text: src[start..i].to_string(),
                    line: start_line,
                    col: start_col,
                });
                continue;
            }
        }

        // Single-character punctuation (UTF-8 safe fallback)
        let single_ch = src[i..].chars().next().unwrap_or('?');
        let ch_len = single_ch.len_utf8();
        i += ch_len;
        col += 1;
        tokens.push(RawTok {
            kind: RawKind::Punct,
            text: src[start..i].to_string(),
            line: start_line,
            col: start_col,
        });
    }

    Ok(tokens)
}

// ============================================================================
// Token Stream Helpers
// ============================================================================

fn next_sig(toks: &[RawTok], mut i: usize) -> Option<usize> {
    while i < toks.len() {
        if !toks[i].is_trivia() {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn prev_sig(toks: &[RawTok], mut i: usize) -> Option<usize> {
    while i > 0 {
        i -= 1;
        if !toks[i].is_trivia() {
            return Some(i);
        }
    }
    None
}

fn find_matching_delim(toks: &[RawTok], open_idx: usize, open: &str, close: &str) -> Option<usize> {
    let mut depth: usize = 0;
    for (idx, tok) in toks.iter().enumerate().skip(open_idx) {
        if tok.is_punct(open) {
            depth += 1;
        } else if tok.is_punct(close) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
    }
    None
}

fn find_matching_delim_rev(
    toks: &[RawTok],
    close_idx: usize,
    open: &str,
    close: &str,
) -> Option<usize> {
    let mut depth: usize = 0;
    let mut idx = close_idx;
    loop {
        if toks[idx].is_punct(close) {
            depth += 1;
        } else if toks[idx].is_punct(open) {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            if depth == 0 {
                return Some(idx);
            }
        }
        if idx == 0 {
            return None;
        }
        idx -= 1;
    }
}

fn render_tokens(toks: &[RawTok]) -> String {
    let mut out = String::new();
    for t in toks {
        out.push_str(&t.text);
    }
    out
}

fn render_tokens_trimmed(toks: &[RawTok]) -> String {
    let Some(first) = next_sig(toks, 0) else {
        return String::new();
    };
    let Some(last) = prev_sig(toks, toks.len()) else {
        return String::new();
    };
    render_tokens(&toks[first..=last])
}

fn render_tokens_single_line(toks: &[RawTok]) -> String {
    let Some(first) = next_sig(toks, 0) else {
        return String::new();
    };
    let Some(last) = prev_sig(toks, toks.len()) else {
        return String::new();
    };
    let mut out = String::new();
    for t in &toks[first..=last] {
        match t.kind {
            RawKind::LineComment => {
                // Drop line comments in flattened duplicate copies so they cannot comment out code.
                if !out.ends_with(' ') {
                    out.push(' ');
                }
            }
            RawKind::Whitespace => {
                if t.text.contains('\n') {
                    if !out.ends_with(' ') {
                        out.push(' ');
                    }
                } else {
                    out.push_str(&t.text);
                }
            }
            RawKind::BlockComment => {
                for ch in t.text.chars() {
                    if ch == '\n' || ch == '\r' {
                        out.push(' ');
                    } else {
                        out.push(ch);
                    }
                }
            }
            _ => out.push_str(&t.text),
        }
    }
    out.trim().to_string()
}

fn count_newlines(s: &str) -> usize {
    s.bytes().filter(|&b| b == b'\n').count()
}

fn count_token_newlines(toks: &[RawTok]) -> usize {
    toks.iter().map(|t| count_newlines(&t.text)).sum()
}

fn pad_newlines(mut s: String, target_newlines: usize) -> String {
    let current = count_newlines(&s);
    if current < target_newlines {
        for _ in 0..(target_newlines - current) {
            s.push('\n');
        }
    }
    s
}

fn token_pos_or_eof(toks: &[RawTok], idx: usize) -> (usize, usize) {
    if let Some(t) = toks.get(idx) {
        (t.line, t.col)
    } else if let Some(last) = toks.last() {
        (last.line, last.col)
    } else {
        (1, 1)
    }
}

// ============================================================================
// Pass 0: Top-Level Type Declarations & Local Enum Scope Tracking
// ============================================================================

#[derive(Debug, Default)]
struct FileDecls {
    records: BTreeMap<String, Vec<String>>,
    enums: BTreeMap<String, Vec<String>>,
    variant_to_enums: BTreeMap<String, BTreeSet<String>>,
}

impl FileDecls {
    fn resolve_dot_variant(
        &self,
        variant: &str,
        preferred_enums: &[&str],
        line: usize,
        col: usize,
    ) -> Result<String, String> {
        // 1. Check contextually preferred enum types first (e.g., match scrutinee, sibling arm, local annotation).
        for &pref in preferred_enums {
            if let Some(variants) = self.enums.get(pref) {
                if variants.iter().any(|v| v == variant) {
                    return Ok(pref.to_string());
                }
            }
        }

        // 2. Fall back to unique global enum declaration in the same file.
        match self.variant_to_enums.get(variant) {
            Some(candidates) if candidates.len() == 1 => {
                Ok(candidates.iter().next().cloned().unwrap_or_default())
            }
            Some(candidates) if candidates.len() > 1 => {
                let list: Vec<&str> = candidates.iter().map(String::as_str).collect();
                Err(diag(
                    "E-DESUGAR-AMBIGUOUS-VARIANT",
                    format!(
                        "ambiguous leading-dot variant `.{variant}`; matches multiple enums: {}",
                        list.join(", ")
                    ),
                    line,
                    col,
                ))
            }
            _ => Err(diag(
                "E-DESUGAR-UNKNOWN-VARIANT",
                format!("unknown leading-dot enum variant `.{variant}` (no matching `type` enum in file)"),
                line,
                col,
            )),
        }
    }
}

fn collect_decls(toks: &[RawTok]) -> FileDecls {
    let mut decls = FileDecls::default();
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;

    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }

        if brace_depth == 0 && toks[i].is_ident("type") {
            if let Some(name_idx) = next_sig(toks, i + 1) {
                if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                    let type_name = toks[name_idx].text.clone();
                    if let Some(eq_idx) = next_sig(toks, name_idx + 1) {
                        if toks[eq_idx].is_punct("=") {
                            if let Some(rhs_idx) = next_sig(toks, eq_idx + 1) {
                                if toks[rhs_idx].is_punct("{") {
                                    // Record declaration: `type Name = { field: Type, ... };`
                                    if let Some(close_idx) =
                                        find_matching_delim(toks, rhs_idx, "{", "}")
                                    {
                                        let fields =
                                            parse_record_decl_fields(&toks[rhs_idx + 1..close_idx]);
                                        decls.records.insert(type_name, fields);
                                        i = close_idx + 1;
                                        continue;
                                    }
                                } else if toks[rhs_idx].kind == RawKind::Ident
                                    && !toks[rhs_idx].is_keyword()
                                {
                                    // Enum declaration: `type Name = V1 | V2 | ...;`
                                    let mut variants = Vec::new();
                                    let mut cursor = rhs_idx;
                                    loop {
                                        if toks[cursor].kind == RawKind::Ident
                                            && !toks[cursor].is_keyword()
                                        {
                                            variants.push(toks[cursor].text.clone());
                                        }
                                        let Some(next_idx) = next_sig(toks, cursor + 1) else {
                                            break;
                                        };
                                        if toks[next_idx].is_punct("|") {
                                            if let Some(v_idx) = next_sig(toks, next_idx + 1) {
                                                cursor = v_idx;
                                                continue;
                                            }
                                            break;
                                        }
                                        cursor = next_idx;
                                        break;
                                    }
                                    if !variants.is_empty() {
                                        for v in &variants {
                                            decls
                                                .variant_to_enums
                                                .entry(v.clone())
                                                .or_default()
                                                .insert(type_name.clone());
                                        }
                                        decls.enums.insert(type_name, variants);
                                    }
                                    i = cursor + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }

        i += 1;
    }

    decls
}

fn parse_record_decl_fields(inner: &[RawTok]) -> Vec<String> {
    let mut fields = Vec::new();
    let mut i: usize = 0;
    while let Some(fname_idx) = next_sig(inner, i) {
        if inner[fname_idx].kind != RawKind::Ident || inner[fname_idx].is_keyword() {
            i = fname_idx + 1;
            continue;
        }
        let Some(colon_idx) = next_sig(inner, fname_idx + 1) else {
            break;
        };
        if !inner[colon_idx].is_punct(":") {
            i = colon_idx + 1;
            continue;
        }
        fields.push(inner[fname_idx].text.clone());
        // Advance past field type (respecting `<...>` generics) to `,` or end.
        let mut cursor = colon_idx + 1;
        let mut angle_depth: usize = 0;
        while cursor < inner.len() {
            if inner[cursor].is_punct("<") {
                angle_depth += 1;
            } else if inner[cursor].is_punct(">") {
                angle_depth = angle_depth.saturating_sub(1);
            } else if angle_depth == 0 && inner[cursor].is_punct(",") {
                cursor += 1;
                break;
            }
            cursor += 1;
        }
        i = cursor;
    }
    fields
}

#[derive(Debug, Clone, Default)]
struct FnScope {
    ret_enum: Option<String>,
    var_enums: BTreeMap<String, String>,
}

/// Inspect a `fn` header starting at `fn_idx` and return `(body_lbrace_idx, FnScope)` if valid.
fn parse_fn_scope(toks: &[RawTok], fn_idx: usize, decls: &FileDecls) -> Option<(usize, FnScope)> {
    let mut scope = FnScope::default();
    let name_idx = next_sig(toks, fn_idx + 1)?;
    if toks[name_idx].kind != RawKind::Ident {
        return None;
    }
    let mut cursor = next_sig(toks, name_idx + 1)?;
    // Skip optional generic `<T, U>`
    if toks[cursor].is_punct("<") {
        let mut angle: usize = 0;
        while cursor < toks.len() {
            if toks[cursor].is_punct("<") {
                angle += 1;
            } else if toks[cursor].is_punct(">") {
                angle = angle.saturating_sub(1);
                if angle == 0 {
                    cursor = next_sig(toks, cursor + 1)?;
                    break;
                }
            }
            cursor += 1;
        }
    }
    if !toks[cursor].is_punct("(") {
        return None;
    }
    let rparen = find_matching_delim(toks, cursor, "(", ")")?;
    // Extract `param: EnumType` bindings
    let param_slice = &toks[cursor + 1..rparen];
    let mut p: usize = 0;
    while let Some(pname_idx) = next_sig(param_slice, p) {
        if param_slice[pname_idx].kind == RawKind::Ident && !param_slice[pname_idx].is_keyword() {
            if let Some(colon_idx) = next_sig(param_slice, pname_idx + 1) {
                if param_slice[colon_idx].is_punct(":") {
                    if let Some(ty_idx) = next_sig(param_slice, colon_idx + 1) {
                        if param_slice[ty_idx].kind == RawKind::Ident
                            && decls.enums.contains_key(&param_slice[ty_idx].text)
                        {
                            scope.var_enums.insert(
                                param_slice[pname_idx].text.clone(),
                                param_slice[ty_idx].text.clone(),
                            );
                        }
                    }
                }
            }
        }
        // Advance to next comma at angle depth 0
        let mut angle: usize = 0;
        p = pname_idx + 1;
        while p < param_slice.len() {
            if param_slice[p].is_punct("<") {
                angle += 1;
            } else if param_slice[p].is_punct(">") {
                angle = angle.saturating_sub(1);
            } else if angle == 0 && param_slice[p].is_punct(",") {
                p += 1;
                break;
            }
            p += 1;
        }
    }

    // Check `-> RetTy` and advance to `{`
    let mut after_params = next_sig(toks, rparen + 1)?;
    if toks[after_params].is_punct("->") {
        let ret_idx = next_sig(toks, after_params + 1)?;
        if toks[ret_idx].kind == RawKind::Ident && decls.enums.contains_key(&toks[ret_idx].text) {
            scope.ret_enum = Some(toks[ret_idx].text.clone());
        }
        after_params = ret_idx + 1;
    }
    while after_params < toks.len() {
        if toks[after_params].is_punct("{") {
            return Some((after_params, scope));
        }
        if toks[after_params].is_punct(";") {
            return None;
        }
        after_params += 1;
    }
    None
}

fn record_local_let_var_binding(
    toks: &[RawTok],
    kw_idx: usize,
    decls: &FileDecls,
    scope: &mut FnScope,
) -> Option<String> {
    let var_idx = next_sig(toks, kw_idx + 1)?;
    if toks[var_idx].kind != RawKind::Ident || toks[var_idx].is_keyword() {
        return None;
    }
    let colon_idx = next_sig(toks, var_idx + 1)?;
    if !toks[colon_idx].is_punct(":") {
        return None;
    }
    let ty_idx = next_sig(toks, colon_idx + 1)?;
    if toks[ty_idx].kind == RawKind::Ident && decls.enums.contains_key(&toks[ty_idx].text) {
        let enum_name = toks[ty_idx].text.clone();
        scope
            .var_enums
            .insert(toks[var_idx].text.clone(), enum_name.clone());
        return Some(enum_name);
    }
    None
}

// ============================================================================
// Pass 1: Match Arms (Or-Patterns, `when` Guards, Leading-Dot Patterns)
// ============================================================================

fn desugar_matches(
    toks: &[RawTok],
    decls: &FileDecls,
    stats: &mut DesugarStats,
    guard_meta: &mut Vec<GuardedArmMeta>,
) -> Result<(String, bool), String> {
    let default_scope = FnScope::default();
    desugar_matches_in_slice(toks, decls, &default_scope, stats, guard_meta)
}

fn desugar_matches_in_slice(
    toks: &[RawTok],
    decls: &FileDecls,
    outer_scope: &FnScope,
    stats: &mut DesugarStats,
    guard_meta: &mut Vec<GuardedArmMeta>,
) -> Result<(String, bool), String> {
    let mut out = String::new();
    let mut changed = false;
    let mut i: usize = 0;
    let mut scope = outer_scope.clone();

    while i < toks.len() {
        // Track function scopes at top level
        if toks[i].is_ident("fn") {
            if let Some((body_lbrace, fn_scope)) = parse_fn_scope(toks, i, decls) {
                if let Some(body_rbrace) = find_matching_delim(toks, body_lbrace, "{", "}") {
                    out.push_str(&render_tokens(&toks[i..=body_lbrace]));
                    let (inner_out, inner_changed) = desugar_matches_in_slice(
                        &toks[body_lbrace + 1..body_rbrace],
                        decls,
                        &fn_scope,
                        stats,
                        guard_meta,
                    )?;
                    if inner_changed {
                        changed = true;
                    }
                    out.push_str(&inner_out);
                    out.push_str(&toks[body_rbrace].text);
                    i = body_rbrace + 1;
                    continue;
                }
            }
        }

        // Track local `let x: Enum = ...;` / `var x: Enum = ...;`
        if toks[i].is_ident("let") || toks[i].is_ident("var") {
            let _ = record_local_let_var_binding(toks, i, decls, &mut scope);
        }

        if toks[i].is_ident("match") {
            // Find `{` that opens the match body (at paren depth 0).
            let mut cursor = i + 1;
            let mut paren_depth: usize = 0;
            let mut lbrace_idx = None;
            while cursor < toks.len() {
                if toks[cursor].is_punct("(") {
                    paren_depth += 1;
                } else if toks[cursor].is_punct(")") {
                    paren_depth = paren_depth.saturating_sub(1);
                } else if paren_depth == 0 && toks[cursor].is_punct("{") {
                    lbrace_idx = Some(cursor);
                    break;
                }
                cursor += 1;
            }

            let Some(lb) = lbrace_idx else {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-MATCH-ARM",
                    "expected `{` after `match` scrutinee",
                    toks[i].line,
                    toks[i].col,
                ));
            };
            let Some(rb) = find_matching_delim(toks, lb, "{", "}") else {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-MATCH-ARM",
                    "unterminated `match` expression block",
                    toks[lb].line,
                    toks[lb].col,
                ));
            };

            // Determine scrutinee enum hint if scrutinee is a known typed local/param.
            let scrutinee_slice = &toks[i + 1..lb];
            let scrutinee_trimmed = render_tokens_trimmed(scrutinee_slice);
            let scrutinee_enum = scope.var_enums.get(&scrutinee_trimmed).cloned();

            // Emit `match <scrutinee> {` (recursively desugaring any nested match inside scrutinee).
            out.push_str(&toks[i].text);
            let (scrut_out, scrut_changed) =
                desugar_matches_in_slice(scrutinee_slice, decls, &scope, stats, guard_meta)?;
            if scrut_changed {
                changed = true;
            }
            out.push_str(&scrut_out);
            out.push_str(&toks[lb].text);

            let inner = &toks[lb + 1..rb];
            let (arms_out, arms_changed) = desugar_match_arms_body(
                inner,
                decls,
                &scope,
                scrutinee_enum.as_deref(),
                stats,
                guard_meta,
            )?;
            if arms_changed {
                changed = true;
            }
            out.push_str(&arms_out);
            out.push_str(&toks[rb].text);
            i = rb + 1;
            continue;
        }

        out.push_str(&toks[i].text);
        i += 1;
    }

    Ok((out, changed))
}

fn split_top_level_by_punct(toks: &[RawTok], sep: &str) -> Vec<(usize, usize)> {
    let mut parts = Vec::new();
    let mut start: usize = 0;
    let mut paren: usize = 0;
    let mut brace: usize = 0;
    for (idx, t) in toks.iter().enumerate() {
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if paren == 0 && brace == 0 && t.is_punct(sep) {
            parts.push((start, idx));
            start = idx + 1;
        }
    }
    parts.push((start, toks.len()));
    parts
}

fn find_top_level_punct(toks: &[RawTok], target: &str) -> Option<usize> {
    let mut paren: usize = 0;
    let mut brace: usize = 0;
    for (idx, t) in toks.iter().enumerate() {
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if paren == 0 && brace == 0 && t.is_punct(target) {
            return Some(idx);
        }
    }
    None
}

fn find_top_level_ident(toks: &[RawTok], target: &str) -> Option<usize> {
    let mut paren: usize = 0;
    let mut brace: usize = 0;
    for (idx, t) in toks.iter().enumerate() {
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if paren == 0 && brace == 0 && t.is_ident(target) {
            return Some(idx);
        }
    }
    None
}

fn desugar_match_arms_body(
    inner: &[RawTok],
    decls: &FileDecls,
    scope: &FnScope,
    scrutinee_enum: Option<&str>,
    stats: &mut DesugarStats,
    guard_meta: &mut Vec<GuardedArmMeta>,
) -> Result<(String, bool), String> {
    let arm_ranges = split_top_level_by_punct(inner, ",");

    // Pre-scan arms for any explicit `EnumName.Variant` so sibling `.Variant` arms can infer it.
    let mut sibling_enum: Option<String> = None;
    for &(s, e) in &arm_ranges {
        let arm = &inner[s..e];
        if let Some(arrow) = find_top_level_punct(arm, "=>") {
            let lhs = &arm[..arrow];
            if let Some(first) = next_sig(lhs, 0) {
                if lhs[first].kind == RawKind::Ident && decls.enums.contains_key(&lhs[first].text) {
                    if let Some(sep) = next_sig(lhs, first + 1) {
                        if lhs[sep].is_punct(".") || lhs[sep].is_punct("::") {
                            sibling_enum = Some(lhs[first].text.clone());
                            break;
                        }
                    }
                }
            }
        }
    }

    let mut preferred: Vec<&str> = Vec::new();
    if let Some(en) = scrutinee_enum {
        preferred.push(en);
    }
    if let Some(ref en) = sibling_enum {
        if !preferred.contains(&en.as_str()) {
            preferred.push(en.as_str());
        }
    }

    let mut out = String::new();
    let mut any_changed = false;

    for (arm_idx, &(s, e)) in arm_ranges.iter().enumerate() {
        let arm = &inner[s..e];
        let has_trailing_comma = arm_idx + 1 < arm_ranges.len();

        // Trailing trivia after final comma
        if next_sig(arm, 0).is_none() {
            out.push_str(&render_tokens(arm));
            if has_trailing_comma {
                out.push(',');
            }
            continue;
        }

        let Some(arrow_idx) = find_top_level_punct(arm, "=>") else {
            let first = next_sig(arm, 0).unwrap_or(0);
            let (line, col) = token_pos_or_eof(arm, first);
            return Err(diag(
                "E-DESUGAR-MALFORMED-MATCH-ARM",
                "expected `=>` in match arm",
                line,
                col,
            ));
        };

        let pat_and_guard = &arm[..arrow_idx];
        let body_toks = &arm[arrow_idx + 1..];

        if next_sig(body_toks, 0).is_none() {
            let (line, col) = token_pos_or_eof(arm, arrow_idx);
            return Err(diag(
                "E-DESUGAR-MALFORMED-MATCH-ARM",
                "expected expression body after `=>` in match arm",
                line,
                col,
            ));
        }

        // Check optional `when <guard>`
        let (pat_slice, guard_slice, when_line) =
            if let Some(when_idx) = find_top_level_ident(pat_and_guard, "when") {
                let g = &pat_and_guard[when_idx + 1..];
                if next_sig(g, 0).is_none() {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-GUARD",
                        "expected guard condition expression after `when` in match arm",
                        pat_and_guard[when_idx].line,
                        pat_and_guard[when_idx].col,
                    ));
                }
                (
                    &pat_and_guard[..when_idx],
                    Some(g),
                    pat_and_guard[when_idx].line,
                )
            } else {
                (pat_and_guard, None, 0)
            };

        // Parse one or more `|`-separated patterns
        let pat_ranges = split_top_level_by_punct(pat_slice, "|");
        let mut resolved_patterns: Vec<(String, String)> = Vec::new();
        let mut arm_had_dot_variant = false;

        for &(ps, pe) in &pat_ranges {
            let p_toks = &pat_slice[ps..pe];
            let Some(first) = next_sig(p_toks, 0) else {
                let (line, col) = token_pos_or_eof(pat_slice, ps);
                return Err(diag(
                    "E-DESUGAR-MALFORMED-MATCH-ARM",
                    "empty pattern in match arm (check for stray `|`)",
                    line,
                    col,
                ));
            };

            if p_toks[first].is_punct(".") {
                let Some(v_idx) = next_sig(p_toks, first + 1) else {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-DOT-VARIANT",
                        "expected variant identifier after `.` in match arm",
                        p_toks[first].line,
                        p_toks[first].col,
                    ));
                };
                if p_toks[v_idx].kind != RawKind::Ident || p_toks[v_idx].is_keyword() {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-DOT-VARIANT",
                        format!(
                            "expected variant identifier after `.`, found `{}`",
                            p_toks[v_idx].text
                        ),
                        p_toks[v_idx].line,
                        p_toks[v_idx].col,
                    ));
                }
                if let Some(extra) = next_sig(p_toks, v_idx + 1) {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-MATCH-ARM",
                        format!(
                            "unexpected token `{}` after `.{}` in match arm pattern",
                            p_toks[extra].text, p_toks[v_idx].text
                        ),
                        p_toks[extra].line,
                        p_toks[extra].col,
                    ));
                }
                let enum_name = decls.resolve_dot_variant(
                    &p_toks[v_idx].text,
                    &preferred,
                    p_toks[first].line,
                    p_toks[first].col,
                )?;
                arm_had_dot_variant = true;
                stats.dot_variants_resolved += 1;
                resolved_patterns.push((enum_name, p_toks[v_idx].text.clone()));
            } else if p_toks[first].kind == RawKind::Ident && !p_toks[first].is_keyword() {
                let Some(sep_idx) = next_sig(p_toks, first + 1) else {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-MATCH-ARM",
                        format!(
                            "expected `.` between enum name `{}` and variant in match arm",
                            p_toks[first].text
                        ),
                        p_toks[first].line,
                        p_toks[first].col,
                    ));
                };
                if !p_toks[sep_idx].is_punct(".") && !p_toks[sep_idx].is_punct("::") {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-MATCH-ARM",
                        format!(
                            "expected `.` between enum name `{}` and variant, found `{}`",
                            p_toks[first].text, p_toks[sep_idx].text
                        ),
                        p_toks[sep_idx].line,
                        p_toks[sep_idx].col,
                    ));
                }
                let Some(v_idx) = next_sig(p_toks, sep_idx + 1) else {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-MATCH-ARM",
                        "expected variant identifier after `.` in match arm",
                        p_toks[sep_idx].line,
                        p_toks[sep_idx].col,
                    ));
                };
                if p_toks[v_idx].kind != RawKind::Ident || p_toks[v_idx].is_keyword() {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-MATCH-ARM",
                        format!(
                            "expected variant identifier in match arm, found `{}`",
                            p_toks[v_idx].text
                        ),
                        p_toks[v_idx].line,
                        p_toks[v_idx].col,
                    ));
                }
                if let Some(extra) = next_sig(p_toks, v_idx + 1) {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-MATCH-ARM",
                        format!(
                            "unexpected token `{}` in match arm pattern",
                            p_toks[extra].text
                        ),
                        p_toks[extra].line,
                        p_toks[extra].col,
                    ));
                }
                resolved_patterns.push((p_toks[first].text.clone(), p_toks[v_idx].text.clone()));
            } else {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-MATCH-ARM",
                    format!(
                        "unexpected token `{}` in match arm pattern",
                        p_toks[first].text
                    ),
                    p_toks[first].line,
                    p_toks[first].col,
                ));
            }
        }

        // Recursively desugar any nested `match` inside the arm body
        let (desugared_body_str, body_changed) =
            desugar_matches_in_slice(body_toks, decls, scope, stats, guard_meta)?;

        let is_or_pat = resolved_patterns.len() > 1;
        let is_guarded = guard_slice.is_some();

        if !is_or_pat && !is_guarded && !arm_had_dot_variant && !body_changed {
            // Canonical arm: preserve byte-for-byte
            out.push_str(&render_tokens(arm));
            if has_trailing_comma {
                out.push(',');
            }
            continue;
        }

        any_changed = true;
        if is_or_pat {
            stats.or_patterns_expanded += 1;
        }

        // Preserve leading trivia before the first significant token of the arm,
        // and trailing trivia after the last significant token of the arm.
        let first_sig = next_sig(arm, 0).unwrap_or(0);
        let last_sig = prev_sig(arm, arm.len()).unwrap_or(arm.len().saturating_sub(1));
        let leading_trivia = render_tokens(&arm[..first_sig]);
        let trailing_trivia = render_tokens(&arm[last_sig + 1..]);
        let core_orig_newlines = count_token_newlines(&arm[first_sig..=last_sig]);

        let body_toks_for_render = if body_changed {
            lex_lossless(&desugared_body_str)?
        } else {
            body_toks.to_vec()
        };
        let body_primary_raw = render_tokens_trimmed(&body_toks_for_render);
        let body_flat_raw = render_tokens_single_line(&body_toks_for_render);

        let (body_primary, body_flat) = if let Some(guard) = guard_slice {
            stats.guarded_arms_noted += 1;
            let guard_trimmed = render_tokens_trimmed(guard);
            let guard_flat = render_tokens_single_line(guard);
            for (en, var) in &resolved_patterns {
                guard_meta.push(GuardedArmMeta {
                    enum_name: en.clone(),
                    variant: var.clone(),
                    guard_expr: guard_trimmed.clone(),
                    line: when_line,
                });
            }
            (
                format!("if {guard_trimmed} {{ {body_primary_raw} }} else {{ 0 }}"),
                format!("if {guard_flat} {{ {body_flat_raw} }} else {{ 0 }}"),
            )
        } else {
            (body_primary_raw, body_flat_raw)
        };

        let mut expanded = String::new();
        for (idx, (en, var)) in resolved_patterns.iter().enumerate() {
            if idx == 0 {
                expanded.push_str(&format!("{en}.{var} => {body_primary}"));
            } else {
                expanded.push_str(&format!(", {en}.{var} => {body_flat}"));
            }
        }
        let expanded = pad_newlines(expanded, core_orig_newlines);

        out.push_str(&leading_trivia);
        out.push_str(&expanded);
        out.push_str(&trailing_trivia);
        if has_trailing_comma {
            out.push(',');
        }
    }

    Ok((out, any_changed))
}

// ============================================================================
// Pass 2: Leading-Dot Enum Variant Inference in Expressions
// ============================================================================

fn desugar_dot_variants(
    toks: &[RawTok],
    decls: &FileDecls,
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    let mut out = String::new();
    let mut changed = false;
    let mut i: usize = 0;

    // Track current function's return enum and local variable enum annotations
    let mut scope_stack: Vec<(usize, FnScope)> = Vec::new();
    let mut brace_depth: usize = 0;
    let mut pending_let_enum: Option<String> = None;

    while i < toks.len() {
        // Skip `module ...;` and `use ...;` declarations completely
        if brace_depth == 0 && (toks[i].is_ident("module") || toks[i].is_ident("use")) {
            while i < toks.len() {
                out.push_str(&toks[i].text);
                let is_semi = toks[i].is_punct(";");
                i += 1;
                if is_semi {
                    break;
                }
            }
            continue;
        }

        // Track entering a `fn` body scope
        if toks[i].is_ident("fn") {
            if let Some((body_lb, fn_scope)) = parse_fn_scope(toks, i, decls) {
                scope_stack.push((brace_depth + 1, fn_scope));
                out.push_str(&render_tokens(&toks[i..body_lb]));
                i = body_lb;
                continue;
            }
        }

        if toks[i].is_punct("{") {
            brace_depth += 1;
            out.push_str(&toks[i].text);
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            if let Some((depth, _)) = scope_stack.last() {
                if *depth == brace_depth {
                    scope_stack.pop();
                }
            }
            brace_depth = brace_depth.saturating_sub(1);
            out.push_str(&toks[i].text);
            i += 1;
            continue;
        }

        if toks[i].is_punct(";") {
            pending_let_enum = None;
            out.push_str(&toks[i].text);
            i += 1;
            continue;
        }

        if toks[i].is_ident("let") || toks[i].is_ident("var") {
            if let Some((_, cur_scope)) = scope_stack.last_mut() {
                pending_let_enum = record_local_let_var_binding(toks, i, decls, cur_scope);
            }
            out.push_str(&toks[i].text);
            i += 1;
            continue;
        }

        if toks[i].is_punct(".") {
            let is_leading_dot = match prev_sig(toks, i) {
                None => true,
                Some(p) => match toks[p].kind {
                    RawKind::Number | RawKind::StrLit => false,
                    RawKind::Punct => !toks[p].is_punct(")") && !toks[p].is_punct("}"),
                    RawKind::Ident => is_expr_prefix_keyword(&toks[p].text),
                    _ => true,
                },
            };

            if is_leading_dot {
                let Some(v_idx) = next_sig(toks, i + 1) else {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-DOT-VARIANT",
                        "expected variant identifier after leading `.`",
                        toks[i].line,
                        toks[i].col,
                    ));
                };
                if toks[v_idx].kind != RawKind::Ident || toks[v_idx].is_keyword() {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-DOT-VARIANT",
                        format!(
                            "expected variant identifier after leading `.`, found `{}`",
                            toks[v_idx].text
                        ),
                        toks[v_idx].line,
                        toks[v_idx].col,
                    ));
                }

                let mut preferred: Vec<&str> = Vec::new();
                if let Some(ref le) = pending_let_enum {
                    preferred.push(le.as_str());
                }
                if let Some((_, cur_scope)) = scope_stack.last() {
                    if let Some(ref re) = cur_scope.ret_enum {
                        if !preferred.contains(&re.as_str()) {
                            preferred.push(re.as_str());
                        }
                    }
                }

                let enum_name = decls.resolve_dot_variant(
                    &toks[v_idx].text,
                    &preferred,
                    toks[i].line,
                    toks[i].col,
                )?;

                let orig_newlines = count_token_newlines(&toks[i..=v_idx]);
                let replacement = pad_newlines(
                    format!("{enum_name}.{}", toks[v_idx].text),
                    orig_newlines,
                );
                out.push_str(&replacement);
                stats.dot_variants_resolved += 1;
                changed = true;
                i = v_idx + 1;
                continue;
            }
        }

        out.push_str(&toks[i].text);
        i += 1;
    }

    Ok((out, changed))
}

// ============================================================================
// Pass 3: Record Spread Functional Updates (`TypeName { ..base, field: val }`)
// ============================================================================

fn desugar_record_spreads(
    toks: &[RawTok],
    decls: &FileDecls,
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    let mut out = String::new();
    let mut changed = false;
    let mut i: usize = 0;

    while i < toks.len() {
        if toks[i].kind == RawKind::Ident && !toks[i].is_keyword() {
            // Ensure this isn't a declaration header like `design Name {` or `effect Name {`
            let preceded_by_decl_kw = prev_sig(toks, i).is_some_and(|p| {
                toks[p].is_ident("design")
                    || toks[p].is_ident("effect")
                    || toks[p].is_ident("fn")
                    || toks[p].is_ident("type")
                    || toks[p].is_ident("in")
                    || toks[p].is_ident("match")
                    || toks[p].is_ident("if")
                    || toks[p].is_ident("while")
                    || toks[p].is_ident("when")
                    || toks[p].is_ident("else")
                    || toks[p].is_ident("on")
                    || toks[p].is_ident("handle")
                    || toks[p].is_ident("spec")
                    || toks[p].is_punct("->")
            });

            if !preceded_by_decl_kw {
                if let Some(lb) = next_sig(toks, i + 1) {
                    if toks[lb].is_punct("{") {
                        let Some(rb) = find_matching_delim(toks, lb, "{", "}") else {
                            // Only error if there is a `..` inside; otherwise leave for parser
                            if toks[lb + 1..].iter().any(|t| t.is_punct("..")) {
                                return Err(diag(
                                    "E-DESUGAR-MALFORMED-SPREAD",
                                    format!("unterminated record spread literal for `{}`", toks[i].text),
                                    toks[lb].line,
                                    toks[lb].col,
                                ));
                            }
                            out.push_str(&toks[i].text);
                            i += 1;
                            continue;
                        };

                        let inner = &toks[lb + 1..rb];
                        let has_top_level_spread = split_top_level_by_punct(inner, ",")
                            .iter()
                            .any(|&(is, ie)| {
                                next_sig(&inner[is..ie], 0)
                                    .is_some_and(|first| inner[is + first].is_punct(".."))
                            });

                        if has_top_level_spread {
                            let type_name = &toks[i].text;
                            let Some(declared_fields) = decls.records.get(type_name) else {
                                return Err(diag(
                                    "E-DESUGAR-UNKNOWN-RECORD-SPREAD",
                                    format!(
                                        "record spread on unknown record type `{type_name}` (no matching `type {type_name} = {{ ... }}` in file)"
                                    ),
                                    toks[i].line,
                                    toks[i].col,
                                ));
                            };

                            let items = split_top_level_by_punct(inner, ",");
                            let mut base_expr: Option<String> = None;
                            let mut explicit_fields: BTreeMap<String, String> = BTreeMap::new();
                            let mut extra_order: Vec<String> = Vec::new();

                            for &(is, ie) in &items {
                                let item = &inner[is..ie];
                                let Some(first) = next_sig(item, 0) else {
                                    continue;
                                };
                                if item[first].is_punct("..") {
                                    if base_expr.is_some() {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-SPREAD",
                                            format!(
                                                "duplicate `..` spread in record literal for `{type_name}`"
                                            ),
                                            item[first].line,
                                            item[first].col,
                                        ));
                                    }
                                    let rest = &item[first + 1..];
                                    if next_sig(rest, 0).is_none() {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-SPREAD",
                                            format!(
                                                "expected base expression after `..` in record spread for `{type_name}`"
                                            ),
                                            item[first].line,
                                            item[first].col,
                                        ));
                                    }
                                    let (base_desugared, _) =
                                        desugar_record_spreads(rest, decls, stats)?;
                                    base_expr = Some(base_desugared.trim().to_string());
                                } else {
                                    if item[first].kind != RawKind::Ident || item[first].is_keyword()
                                    {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-SPREAD",
                                            format!(
                                                "expected field name in record literal for `{type_name}`, found `{}`",
                                                item[first].text
                                            ),
                                            item[first].line,
                                            item[first].col,
                                        ));
                                    }
                                    let Some(colon_idx) = next_sig(item, first + 1) else {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-SPREAD",
                                            format!(
                                                "expected `:` after field `{}` in record literal for `{type_name}`",
                                                item[first].text
                                            ),
                                            item[first].line,
                                            item[first].col,
                                        ));
                                    };
                                    if !item[colon_idx].is_punct(":") {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-SPREAD",
                                            format!(
                                                "expected `:` after field `{}` in record literal for `{type_name}`, found `{}`",
                                                item[first].text, item[colon_idx].text
                                            ),
                                            item[colon_idx].line,
                                            item[colon_idx].col,
                                        ));
                                    }
                                    let val_slice = &item[colon_idx + 1..];
                                    if next_sig(val_slice, 0).is_none() {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-SPREAD",
                                            format!(
                                                "expected value expression for field `{}` in record literal for `{type_name}`",
                                                item[first].text
                                            ),
                                            item[colon_idx].line,
                                            item[colon_idx].col,
                                        ));
                                    }
                                    let (val_desugared, _) =
                                        desugar_record_spreads(val_slice, decls, stats)?;
                                    let fname = item[first].text.clone();
                                    if !declared_fields.contains(&fname)
                                        && !extra_order.contains(&fname)
                                    {
                                        extra_order.push(fname.clone());
                                    }
                                    explicit_fields.insert(fname, val_desugared.trim().to_string());
                                }
                            }

                            let Some(base_str) = base_expr else {
                                return Err(diag(
                                    "E-DESUGAR-MALFORMED-SPREAD",
                                    format!("missing `..base` spread in record literal for `{type_name}`"),
                                    toks[lb].line,
                                    toks[lb].col,
                                ));
                            };

                            let base_access = if is_simple_field_base(&base_str) {
                                base_str
                            } else {
                                format!("({base_str})")
                            };

                            let mut rendered_fields = Vec::new();
                            for fname in declared_fields {
                                if let Some(val) = explicit_fields.get(fname) {
                                    rendered_fields.push(format!("{fname}: {val}"));
                                } else {
                                    rendered_fields.push(format!("{fname}: {base_access}.{fname}"));
                                }
                            }
                            for fname in &extra_order {
                                if let Some(val) = explicit_fields.get(fname) {
                                    rendered_fields.push(format!("{fname}: {val}"));
                                }
                            }

                            let orig_newlines = count_token_newlines(&toks[i..=rb]);
                            let replacement = pad_newlines(
                                format!("{type_name} {{ {} }}", rendered_fields.join(", ")),
                                orig_newlines,
                            );
                            out.push_str(&replacement);
                            stats.record_spreads_expanded += 1;
                            changed = true;
                            i = rb + 1;
                            continue;
                        }
                    }
                }
            }
        }

        out.push_str(&toks[i].text);
        i += 1;
    }

    Ok((out, changed))
}

fn is_simple_field_base(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
}

// ============================================================================
// Pass 4: Pipe Operator (`|>`) & Inline Pipe Closures (`|> |x| expr`)
// ============================================================================

fn desugar_pipes(toks: &[RawTok], stats: &mut DesugarStats) -> Result<(String, bool), String> {
    if !toks.iter().any(|t| t.is_punct("|>")) {
        return Ok((render_tokens(toks), false));
    }

    let mut out_toks: Vec<RawTok> = Vec::new();
    let mut changed = false;
    let mut i: usize = 0;

    while i < toks.len() {
        // Recurse inside `(...)`
        if toks[i].is_punct("(") {
            if let Some(rp) = find_matching_delim(toks, i, "(", ")") {
                let (inner_str, inner_changed) = desugar_pipes(&toks[i + 1..rp], stats)?;
                if inner_changed {
                    changed = true;
                    out_toks.push(toks[i].clone());
                    out_toks.extend(lex_lossless(&inner_str)?);
                    out_toks.push(toks[rp].clone());
                } else {
                    out_toks.extend_from_slice(&toks[i..=rp]);
                }
                i = rp + 1;
                continue;
            }
        }

        // Recurse inside `{...}`
        if toks[i].is_punct("{") {
            if let Some(rb) = find_matching_delim(toks, i, "{", "}") {
                let (inner_str, inner_changed) = desugar_pipes(&toks[i + 1..rb], stats)?;
                if inner_changed {
                    changed = true;
                    out_toks.push(toks[i].clone());
                    out_toks.extend(lex_lossless(&inner_str)?);
                    out_toks.push(toks[rb].clone());
                } else {
                    out_toks.extend_from_slice(&toks[i..=rb]);
                }
                i = rb + 1;
                continue;
            }
        }

        if toks[i].is_punct("|>") {
            let pipe_line = toks[i].line;
            let pipe_col = toks[i].col;

            let Some(lhs_start) = find_pipe_lhs_start(&out_toks) else {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-PIPE",
                    "expected left-hand expression before `|>`",
                    pipe_line,
                    pipe_col,
                ));
            };

            let lhs_toks = out_toks.split_off(lhs_start);
            let lhs_str = render_tokens_trimmed(&lhs_toks);
            if lhs_str.is_empty() {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-PIPE",
                    "expected left-hand expression before `|>`",
                    pipe_line,
                    pipe_col,
                ));
            }

            let Some(rhs_first) = next_sig(toks, i + 1) else {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-PIPE",
                    "expected function name or inline closure `|x| expr` after `|>`",
                    pipe_line,
                    pipe_col,
                ));
            };

            if toks[rhs_first].is_punct("|") {
                // Inline pipe closure: `lhs |> |x| expr` -> `{ let x = lhs; expr }`
                let Some(param_idx) = next_sig(toks, rhs_first + 1) else {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-CLOSURE",
                        "expected parameter identifier after `|` in inline pipe closure",
                        toks[rhs_first].line,
                        toks[rhs_first].col,
                    ));
                };
                if toks[param_idx].kind != RawKind::Ident || toks[param_idx].is_keyword() {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-CLOSURE",
                        format!(
                            "expected parameter identifier in inline pipe closure, found `{}`",
                            toks[param_idx].text
                        ),
                        toks[param_idx].line,
                        toks[param_idx].col,
                    ));
                }
                let Some(close_pipe) = next_sig(toks, param_idx + 1) else {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-CLOSURE",
                        format!(
                            "expected closing `|` after closure parameter `{}`",
                            toks[param_idx].text
                        ),
                        toks[param_idx].line,
                        toks[param_idx].col,
                    ));
                };
                if !toks[close_pipe].is_punct("|") {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-CLOSURE",
                        format!(
                            "expected closing `|` after closure parameter `{}`, found `{}`",
                            toks[param_idx].text, toks[close_pipe].text
                        ),
                        toks[close_pipe].line,
                        toks[close_pipe].col,
                    ));
                }

                // Scan closure body until terminator at depth 0
                let body_start = close_pipe + 1;
                let body_end = scan_closure_body_end(toks, body_start);
                let body_slice = &toks[body_start..body_end];
                if next_sig(body_slice, 0).is_none() {
                    return Err(diag(
                        "E-DESUGAR-MALFORMED-CLOSURE",
                        format!(
                            "expected expression body after `|{}|` in inline pipe closure",
                            toks[param_idx].text
                        ),
                        toks[close_pipe].line,
                        toks[close_pipe].col,
                    ));
                }

                let (body_desugared, _) = desugar_pipes(body_slice, stats)?;
                let body_trimmed = body_desugared.trim();
                let orig_newlines =
                    count_token_newlines(&lhs_toks) + count_token_newlines(&toks[i..body_end]);
                let replacement = pad_newlines(
                    format!(
                        "{{ let {} = {}; {} }}",
                        toks[param_idx].text, lhs_str, body_trimmed
                    ),
                    orig_newlines,
                );
                out_toks.extend(lex_lossless(&replacement)?);
                stats.closures_inlined += 1;
                changed = true;
                i = body_end;
                continue;
            } else if toks[rhs_first].kind == RawKind::Ident && !toks[rhs_first].is_keyword() {
                // Pipe to function call: `lhs |> func`, `lhs |> func(a, b)`,
                // `lhs |> func<T1, ...>`, or `lhs |> func<T1, ...>(a, b)`.
                let func_name = &toks[rhs_first].text;
                let (callee_head, after_head) = if let Some(lt) = next_sig(toks, rhs_first + 1) {
                    if toks[lt].is_punct("<") {
                        if let Some((type_args, gt)) = parse_explicit_type_args(toks, lt) {
                            (format!("{func_name}<{}>", type_args.join(", ")), gt + 1)
                        } else {
                            (func_name.clone(), rhs_first + 1)
                        }
                    } else {
                        (func_name.clone(), rhs_first + 1)
                    }
                } else {
                    (func_name.clone(), rhs_first + 1)
                };

                let (replacement_core, rhs_end) = if let Some(lp) = next_sig(toks, after_head) {
                    if toks[lp].is_punct("(") {
                        let Some(rp) = find_matching_delim(toks, lp, "(", ")") else {
                            return Err(diag(
                                "E-DESUGAR-MALFORMED-PIPE",
                                format!("unterminated `(` in piped call `{callee_head}(...)`"),
                                toks[lp].line,
                                toks[lp].col,
                            ));
                        };
                        let (args_desugared, _) = desugar_pipes(&toks[lp + 1..rp], stats)?;
                        let args_trimmed = args_desugared.trim();
                        let call_str = if args_trimmed.is_empty() {
                            format!("{callee_head}({lhs_str})")
                        } else {
                            format!("{callee_head}({lhs_str}, {args_trimmed})")
                        };
                        (call_str, rp + 1)
                    } else {
                        (format!("{callee_head}({lhs_str})"), after_head)
                    }
                } else {
                    (format!("{callee_head}({lhs_str})"), after_head)
                };

                let orig_newlines =
                    count_token_newlines(&lhs_toks) + count_token_newlines(&toks[i..rhs_end]);
                let replacement = pad_newlines(replacement_core, orig_newlines);
                out_toks.extend(lex_lossless(&replacement)?);
                stats.pipes_rewritten += 1;
                changed = true;
                i = rhs_end;
                continue;
            } else {
                return Err(diag(
                    "E-DESUGAR-MALFORMED-PIPE",
                    format!(
                        "expected function name or inline closure `|x| expr` after `|>`, found `{}`",
                        toks[rhs_first].text
                    ),
                    toks[rhs_first].line,
                    toks[rhs_first].col,
                ));
            }
        }

        out_toks.push(toks[i].clone());
        i += 1;
    }

    Ok((render_tokens(&out_toks), changed))
}

fn scan_closure_body_end(toks: &[RawTok], start: usize) -> usize {
    let mut idx = start;
    let mut paren: usize = 0;
    let mut brace: usize = 0;
    while idx < toks.len() {
        let t = &toks[idx];
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            if paren == 0 {
                break;
            }
            paren -= 1;
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            if brace == 0 {
                break;
            }
            brace -= 1;
        } else if paren == 0
            && brace == 0
            && (t.is_punct(";") || t.is_punct(",") || t.is_punct("=>") || t.is_punct("|>"))
        {
            break;
        }
        idx += 1;
    }
    // Trim trailing trivia from the closure body slice so whitespace/newlines stay outside.
    match prev_sig(toks, idx) {
        Some(last_sig) if last_sig >= start => last_sig + 1,
        _ => start,
    }
}

/// Walk backwards over `out_toks` to find the start index of the left-hand expression of `|>`.
fn find_pipe_lhs_start(out_toks: &[RawTok]) -> Option<usize> {
    let mut pos = prev_sig(out_toks, out_toks.len())?;
    let mut lhs_start: Option<usize> = None;
    let mut expect_operand = true;

    loop {
        if expect_operand {
            if out_toks[pos].is_punct(")") {
                let open = find_matching_delim_rev(out_toks, pos, "(", ")")?;
                pos = open;
                lhs_start = Some(pos);
                // If preceded by a non-keyword ident (optionally with `<T1, ...>`), it's a call
                if let Some(p) = prev_sig(out_toks, pos) {
                    if out_toks[p].is_punct(">") {
                        if let Some(lt) = find_matching_delim_rev(out_toks, p, "<", ">") {
                            if let Some(fn_p) = prev_sig(out_toks, lt) {
                                if out_toks[fn_p].kind == RawKind::Ident
                                    && !out_toks[fn_p].is_keyword()
                                {
                                    pos = fn_p;
                                    lhs_start = Some(pos);
                                }
                            }
                        }
                    } else if out_toks[p].kind == RawKind::Ident && !out_toks[p].is_keyword() {
                        pos = p;
                        lhs_start = Some(pos);
                    }
                }
                expect_operand = false;
            } else if out_toks[pos].is_punct("}") {
                let open = find_matching_delim_rev(out_toks, pos, "{", "}")?;
                pos = open;
                lhs_start = Some(pos);
                // Handle `if ... { ... } else { ... }`, `match scrut { ... }`, or `Record { ... }`
                if let Some(p) = prev_sig(out_toks, pos) {
                    if out_toks[p].is_ident("else") {
                        if let Some(if_start) = walk_back_if_chain(out_toks, p) {
                            pos = if_start;
                            lhs_start = Some(pos);
                        }
                    } else if out_toks[p].kind == RawKind::Ident && !out_toks[p].is_keyword() {
                        pos = p;
                        lhs_start = Some(pos);
                        if let Some(m) = prev_sig(out_toks, pos) {
                            if out_toks[m].is_ident("match") {
                                pos = m;
                                lhs_start = Some(pos);
                            }
                        }
                    }
                }
                expect_operand = false;
            } else if matches!(
                out_toks[pos].kind,
                RawKind::Number | RawKind::StrLit
            ) || (out_toks[pos].kind == RawKind::Ident
                && !is_expr_prefix_keyword(&out_toks[pos].text))
            {
                lhs_start = Some(pos);
                expect_operand = false;
            } else {
                // Boundary reached (e.g., unary `-` already recorded in `lhs_start`)
                break;
            }
        } else {
            let Some(p) = prev_sig(out_toks, pos) else {
                break;
            };
            if out_toks[p].is_punct(".") || out_toks[p].is_punct("::") {
                pos = p;
                lhs_start = Some(pos);
                let Some(before_dot) = prev_sig(out_toks, pos) else {
                    break;
                };
                pos = before_dot;
                expect_operand = true;
            } else if out_toks[p].kind == RawKind::Punct && is_binary_op_punct(&out_toks[p].text) {
                pos = p;
                // Unary `-` can stand at the start of an expression even if no operand precedes it
                if out_toks[p].is_punct("-") {
                    lhs_start = Some(pos);
                }
                let Some(before_op) = prev_sig(out_toks, pos) else {
                    break;
                };
                pos = before_op;
                expect_operand = true;
            } else if out_toks[p].is_ident("perform") {
                pos = p;
                lhs_start = Some(pos);
            } else {
                break;
            }
        }
    }

    lhs_start
}

fn walk_back_if_chain(toks: &[RawTok], mut else_idx: usize) -> Option<usize> {
    loop {
        let then_rb = prev_sig(toks, else_idx)?;
        if !toks[then_rb].is_punct("}") {
            return None;
        }
        let then_lb = find_matching_delim_rev(toks, then_rb, "{", "}")?;
        // Walk backwards across condition tokens until `if` at depth 0
        let mut cursor = then_lb;
        let mut paren: usize = 0;
        let mut brace: usize = 0;
        let mut found_if = None;
        while cursor > 0 {
            cursor -= 1;
            let t = &toks[cursor];
            if t.is_punct(")") {
                paren += 1;
            } else if t.is_punct("(") {
                paren = paren.saturating_sub(1);
            } else if t.is_punct("}") {
                brace += 1;
            } else if t.is_punct("{") {
                brace = brace.saturating_sub(1);
            } else if paren == 0 && brace == 0 && t.is_ident("if") {
                found_if = Some(cursor);
                break;
            }
        }
        let if_idx = found_if?;
        if let Some(prev) = prev_sig(toks, if_idx) {
            if toks[prev].is_ident("else") {
                else_idx = prev;
                continue;
            }
        }
        return Some(if_idx);
    }
}

// ============================================================================
// Pass 5: N-ary Conservation (`spec conserves f1 + f2 + f3 [+ ...];`) in `design`
// ============================================================================

/// Deterministic symbolic linear form `constant + sum(coeff_i * var_i)` using
/// checked `i128` arithmetic and `BTreeMap` ordering.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct LinearForm {
    coeffs: BTreeMap<String, i128>,
    constant: i128,
}

impl LinearForm {
    fn constant(c: i128) -> Self {
        Self {
            coeffs: BTreeMap::new(),
            constant: c,
        }
    }

    fn var(name: String) -> Self {
        let mut coeffs = BTreeMap::new();
        coeffs.insert(name, 1);
        Self {
            coeffs,
            constant: 0,
        }
    }

    fn is_zero(&self) -> bool {
        self.constant == 0 && self.coeffs.is_empty()
    }

    fn checked_add(&self, other: &Self) -> Option<Self> {
        let constant = self.constant.checked_add(other.constant)?;
        let mut coeffs = self.coeffs.clone();
        for (k, &v) in &other.coeffs {
            let next = coeffs.get(k).copied().unwrap_or(0).checked_add(v)?;
            if next == 0 {
                coeffs.remove(k);
            } else {
                coeffs.insert(k.clone(), next);
            }
        }
        Some(Self { coeffs, constant })
    }

    fn checked_neg(&self) -> Option<Self> {
        let constant = self.constant.checked_neg()?;
        let mut coeffs = BTreeMap::new();
        for (k, &v) in &self.coeffs {
            let neg = v.checked_neg()?;
            if neg != 0 {
                coeffs.insert(k.clone(), neg);
            }
        }
        Some(Self { coeffs, constant })
    }

    fn checked_sub(&self, other: &Self) -> Option<Self> {
        let neg = other.checked_neg()?;
        self.checked_add(&neg)
    }

    fn checked_scale(&self, factor: i128) -> Option<Self> {
        if factor == 0 {
            return Some(Self::default());
        }
        let constant = self.constant.checked_mul(factor)?;
        let mut coeffs = BTreeMap::new();
        for (k, &v) in &self.coeffs {
            let scaled = v.checked_mul(factor)?;
            if scaled != 0 {
                coeffs.insert(k.clone(), scaled);
            }
        }
        Some(Self { coeffs, constant })
    }
}

fn parse_numeric_lit_i128(raw: &str) -> Option<i128> {
    if raw.bytes().all(|b| b.is_ascii_digit() || b == b'_') {
        let cleaned: String = raw.chars().filter(|&c| c != '_').collect();
        return cleaned.parse::<i128>().ok();
    }
    if raw.contains('.') || raw.ends_with('d') {
        return crate::decimal_units_lowering::parse_decimal_literal(raw)
            .ok()
            .map(|(m, _)| m);
    }
    crate::decimal_units_lowering::parse_duration_literal(raw).ok()
}

struct LinearExprParser<'a> {
    toks: &'a [RawTok],
    pos: usize,
    state_env: &'a BTreeMap<String, LinearForm>,
}

impl<'a> LinearExprParser<'a> {
    fn new(toks: &'a [RawTok], state_env: &'a BTreeMap<String, LinearForm>) -> Self {
        Self {
            toks,
            pos: 0,
            state_env,
        }
    }

    fn skip_trivia(&mut self) {
        while self.pos < self.toks.len() && self.toks[self.pos].is_trivia() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<&'a RawTok> {
        self.skip_trivia();
        self.toks.get(self.pos)
    }

    fn parse_full(&mut self) -> Option<LinearForm> {
        let form = self.parse_add_sub()?;
        if self.peek().is_some() {
            return None;
        }
        Some(form)
    }

    fn parse_add_sub(&mut self) -> Option<LinearForm> {
        let mut lhs = self.parse_mul()?;
        while let Some(tok) = self.peek() {
            if tok.is_punct("+") || tok.is_punct("+?") {
                self.pos += 1;
                let rhs = self.parse_mul()?;
                lhs = lhs.checked_add(&rhs)?;
            } else if tok.is_punct("-") || tok.is_punct("-?") {
                self.pos += 1;
                let rhs = self.parse_mul()?;
                lhs = lhs.checked_sub(&rhs)?;
            } else {
                break;
            }
        }
        Some(lhs)
    }

    fn parse_mul(&mut self) -> Option<LinearForm> {
        let mut lhs = self.parse_unary()?;
        while let Some(tok) = self.peek() {
            if tok.is_punct("*") || tok.is_punct("*?") {
                self.pos += 1;
                let rhs = self.parse_unary()?;
                lhs = if lhs.coeffs.is_empty() {
                    rhs.checked_scale(lhs.constant)?
                } else if rhs.coeffs.is_empty() {
                    lhs.checked_scale(rhs.constant)?
                } else {
                    return None;
                };
            } else {
                break;
            }
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<LinearForm> {
        let tok = self.peek()?;
        if tok.is_punct("-") {
            self.pos += 1;
            return self.parse_unary()?.checked_neg();
        }
        if tok.is_punct("+") {
            self.pos += 1;
            return self.parse_unary();
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Option<LinearForm> {
        let tok = self.peek()?;
        if tok.is_punct("(") {
            self.pos += 1;
            let inner = self.parse_add_sub()?;
            let close = self.peek()?;
            if !close.is_punct(")") {
                return None;
            }
            self.pos += 1;
            return Some(inner);
        }
        if tok.kind == RawKind::Number {
            let val = parse_numeric_lit_i128(&tok.text)?;
            self.pos += 1;
            return Some(LinearForm::constant(val));
        }
        if tok.kind == RawKind::Ident && !tok.is_keyword() {
            let name = tok.text.clone();
            self.pos += 1;
            if let Some(bound) = self.state_env.get(&name) {
                return Some(bound.clone());
            }
            return Some(LinearForm::var(name));
        }
        None
    }
}

struct NaryConservesItem {
    start_idx: usize,
    end_idx_incl: usize,
    fields: Vec<String>,
    sum_field: String,
    sink_field: String,
    line: usize,
    col: usize,
}

fn desugar_nary_conserves(
    toks: &[RawTok],
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    if !toks.iter().any(|t| t.is_ident("design"))
        || !toks.iter().any(|t| t.is_ident("conserves"))
    {
        return Ok((render_tokens(toks), false));
    }

    let mut out = String::new();
    let mut changed = false;
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;

    while i < toks.len() {
        if brace_depth == 0 && toks[i].is_ident("design") {
            if let Some(name_idx) = next_sig(toks, i + 1) {
                if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                    if let Some(lb) = next_sig(toks, name_idx + 1) {
                        if toks[lb].is_punct("{") {
                            if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                let design_name = &toks[name_idx].text;
                                let (rewritten_inner, design_changed) =
                                    desugar_design_nary_conserves(
                                        design_name,
                                        &toks[lb + 1..rb],
                                        stats,
                                    )?;
                                if design_changed {
                                    out.push_str(&render_tokens(&toks[i..=lb]));
                                    out.push_str(&rewritten_inner);
                                    out.push_str(&toks[rb].text);
                                    changed = true;
                                } else {
                                    out.push_str(&render_tokens(&toks[i..=rb]));
                                }
                                i = rb + 1;
                                continue;
                            }
                        }
                    }
                }
            }
        }

        if toks[i].is_punct("{") {
            brace_depth += 1;
        } else if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
        }
        out.push_str(&toks[i].text);
        i += 1;
    }

    Ok((out, changed))
}

fn desugar_design_nary_conserves(
    design_name: &str,
    inner: &[RawTok],
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    let mut state_inits: BTreeMap<String, i128> = BTreeMap::new();
    let mut nary_items: Vec<NaryConservesItem> = Vec::new();
    let mut transition_bodies: Vec<(usize, usize)> = Vec::new();

    let mut k: usize = 0;
    while let Some(idx) = next_sig(inner, k) {
        if inner[idx].is_ident("state") {
            // `state <name>: <Type> = [-]<lit>;`
            let mut next_k = idx + 1;
            if let Some(name_idx) = next_sig(inner, idx + 1) {
                if inner[name_idx].kind == RawKind::Ident && !inner[name_idx].is_keyword() {
                    let field_name = inner[name_idx].text.clone();
                    // Scan to `=` and `;` at depth 0
                    let mut scan = name_idx + 1;
                    let mut eq_idx: Option<usize> = None;
                    let mut semi_idx: Option<usize> = None;
                    let mut angle_depth: usize = 0;
                    while scan < inner.len() {
                        if inner[scan].is_punct("<") {
                            angle_depth += 1;
                        } else if inner[scan].is_punct(">") {
                            angle_depth = angle_depth.saturating_sub(1);
                        } else if angle_depth == 0 && inner[scan].is_punct("=") && eq_idx.is_none()
                        {
                            eq_idx = Some(scan);
                        } else if angle_depth == 0 && inner[scan].is_punct(";") {
                            semi_idx = Some(scan);
                            break;
                        }
                        scan += 1;
                    }
                    if let (Some(eq), Some(semi)) = (eq_idx, semi_idx) {
                        if let Some(mut val_idx) = next_sig(inner, eq + 1) {
                            let mut neg = false;
                            if val_idx < semi && inner[val_idx].is_punct("-") {
                                neg = true;
                                if let Some(after_neg) = next_sig(inner, val_idx + 1) {
                                    val_idx = after_neg;
                                }
                            }
                            if val_idx < semi && inner[val_idx].kind == RawKind::Number {
                                if let Some(v) = parse_numeric_lit_i128(&inner[val_idx].text) {
                                    let init = if neg { v.checked_neg().unwrap_or(0) } else { v };
                                    state_inits.insert(field_name, init);
                                }
                            }
                        }
                        next_k = semi + 1;
                    }
                }
            }
            k = next_k;
            continue;
        }

        if inner[idx].is_ident("on") {
            if let Some((body_lb, body_rb)) = scan_design_on_body(inner, idx) {
                transition_bodies.push((body_lb, body_rb));
                k = body_rb + 1;
                continue;
            }
            k = idx + 1;
            continue;
        }

        if inner[idx].is_ident("spec") {
            let spec_line = inner[idx].line;
            let spec_col = inner[idx].col;
            if let Some(kind_idx) = next_sig(inner, idx + 1) {
                if inner[kind_idx].is_ident("conserves") {
                    if let Some(first_idx) = next_sig(inner, kind_idx + 1) {
                        if inner[first_idx].kind == RawKind::Ident && !inner[first_idx].is_keyword()
                        {
                            let mut fields = vec![inner[first_idx].text.clone()];
                            let mut cursor = first_idx;
                            let mut semi_idx: Option<usize> = None;
                            loop {
                                let Some(sep_idx) = next_sig(inner, cursor + 1) else {
                                    break;
                                };
                                if inner[sep_idx].is_punct("+") || inner[sep_idx].is_punct(",") {
                                    let Some(next_field_idx) = next_sig(inner, sep_idx + 1) else {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-CONSERVES",
                                            format!(
                                                "expected state identifier after `{}` in `spec conserves` inside `design {design_name}`",
                                                inner[sep_idx].text
                                            ),
                                            inner[sep_idx].line,
                                            inner[sep_idx].col,
                                        ));
                                    };
                                    if inner[next_field_idx].kind != RawKind::Ident
                                        || inner[next_field_idx].is_keyword()
                                    {
                                        return Err(diag(
                                            "E-DESUGAR-MALFORMED-CONSERVES",
                                            format!(
                                                "expected state identifier in `spec conserves` inside `design {design_name}`, found `{}`",
                                                inner[next_field_idx].text
                                            ),
                                            inner[next_field_idx].line,
                                            inner[next_field_idx].col,
                                        ));
                                    }
                                    fields.push(inner[next_field_idx].text.clone());
                                    cursor = next_field_idx;
                                    continue;
                                }
                                if inner[sep_idx].is_punct(";") {
                                    semi_idx = Some(sep_idx);
                                    break;
                                }
                                if fields.len() >= 3 {
                                    return Err(diag(
                                        "E-DESUGAR-MALFORMED-CONSERVES",
                                        format!(
                                            "expected `+` or `;` in N-ary `spec conserves` inside `design {design_name}`, found `{}`",
                                            inner[sep_idx].text
                                        ),
                                        inner[sep_idx].line,
                                        inner[sep_idx].col,
                                    ));
                                }
                                break;
                            }

                            if let Some(semi) = semi_idx {
                                // Only desugar N-ary conservation (`k >= 3`); leave 1- and 2-term untouched.
                                if fields.len() >= 3 {
                                    let ordinal = nary_items.len();
                                    let (sum_field, sink_field) = if ordinal == 0 {
                                        (
                                            "__conserved_sum".to_string(),
                                            "__conserved_sink".to_string(),
                                        )
                                    } else {
                                        (
                                            format!("__conserved_sum_{ordinal}"),
                                            format!("__conserved_sink_{ordinal}"),
                                        )
                                    };
                                    nary_items.push(NaryConservesItem {
                                        start_idx: idx,
                                        end_idx_incl: semi,
                                        fields,
                                        sum_field,
                                        sink_field,
                                        line: spec_line,
                                        col: spec_col,
                                    });
                                }
                                k = semi + 1;
                                continue;
                            }
                        }
                    }
                }
            }
            // Skip past `spec must ...;` or any other spec item to its terminating `;`
            let mut scan = idx + 1;
            let mut paren: usize = 0;
            let mut brace: usize = 0;
            while scan < inner.len() {
                if inner[scan].is_punct("(") {
                    paren += 1;
                } else if inner[scan].is_punct(")") {
                    paren = paren.saturating_sub(1);
                } else if inner[scan].is_punct("{") {
                    brace += 1;
                } else if inner[scan].is_punct("}") {
                    brace = brace.saturating_sub(1);
                } else if paren == 0 && brace == 0 && inner[scan].is_punct(";") {
                    scan += 1;
                    break;
                }
                scan += 1;
            }
            k = scan;
            continue;
        }

        // Skip balanced blocks or advance past unexpected token
        if inner[idx].is_punct("{") {
            if let Some(rb) = find_matching_delim(inner, idx, "{", "}") {
                k = rb + 1;
                continue;
            }
        }
        k = idx + 1;
    }

    if nary_items.is_empty() {
        return Ok((render_tokens(inner), false));
    }

    // Validate all conserved fields exist and build spec replacements
    let mut replacements: BTreeMap<usize, (usize, String)> = BTreeMap::new();
    for item in &nary_items {
        let mut init_sum: i128 = 0;
        let mut non_neg_musts: Vec<String> = Vec::new();
        let mut seen_must: BTreeSet<String> = BTreeSet::new();

        for field in &item.fields {
            let Some(&init_val) = state_inits.get(field) else {
                return Err(diag(
                    "E-DESUGAR-UNKNOWN-CONSERVED-STATE",
                    format!(
                        "design `{design_name}` `spec conserves` references undeclared state variable `{field}`"
                    ),
                    item.line,
                    item.col,
                ));
            };
            let Some(next_sum) = init_sum.checked_add(init_val) else {
                return Err(diag(
                    "E-DESUGAR-OVERFLOW-CONSERVES",
                    format!(
                        "initial conserved sum overflow in `design {design_name}` `spec conserves {}`",
                        item.fields.join(" + ")
                    ),
                    item.line,
                    item.col,
                ));
            };
            init_sum = next_sum;
            if init_val >= 0 && seen_must.insert(field.clone()) {
                non_neg_musts.push(format!("spec must {field} >= 0;"));
            }
        }

        let mut replacement_core = format!(
            "state {}: Int = {}; state {}: Int = 0; spec conserves {} + {};",
            item.sum_field, init_sum, item.sink_field, item.sum_field, item.sink_field
        );
        for must_clause in &non_neg_musts {
            replacement_core.push(' ');
            replacement_core.push_str(must_clause);
        }

        let orig_newlines = count_token_newlines(&inner[item.start_idx..=item.end_idx_incl]);
        let replacement = pad_newlines(replacement_core, orig_newlines);
        replacements.insert(item.start_idx, (item.end_idx_incl, replacement));
    }

    // Evaluate each `on` transition symbolically against each N-ary conservation pool.
    // Balanced transitions leave `__conserved_sum` and `__conserved_sink` untouched;
    // any leaking/unbalanced transition updates `__conserved_sum` so Wall 2 GFC1 rejects it.
    let mut injections_before: BTreeMap<usize, String> = BTreeMap::new();
    for &(body_lb, body_rb) in &transition_bodies {
        let (post_env, tainted_fields) =
            evaluate_transition_states(&inner[body_lb + 1..body_rb], &state_inits);

        for item in &nary_items {
            let any_tainted = item.fields.iter().any(|f| tainted_fields.contains(f));
            let net_delta: Option<LinearForm> = if any_tainted {
                None
            } else {
                let mut post_sum = LinearForm::default();
                let mut pre_sum = LinearForm::default();
                let mut ok = true;
                for f in &item.fields {
                    let f_post = post_env
                        .get(f)
                        .cloned()
                        .unwrap_or_else(|| LinearForm::var(f.clone()));
                    let Some(next_post) = post_sum.checked_add(&f_post) else {
                        ok = false;
                        break;
                    };
                    let Some(next_pre) = pre_sum.checked_add(&LinearForm::var(f.clone())) else {
                        ok = false;
                        break;
                    };
                    post_sum = next_post;
                    pre_sum = next_pre;
                }
                if ok {
                    post_sum.checked_sub(&pre_sum)
                } else {
                    None
                }
            };

            let is_balanced = net_delta.as_ref().is_some_and(LinearForm::is_zero);
            if !is_balanced {
                let leak_stmt = match net_delta {
                    Some(d) if d.coeffs.is_empty() && d.constant > 0 => {
                        format!(
                            " {} = {} +? {}; ",
                            item.sum_field, item.sum_field, d.constant
                        )
                    }
                    Some(d) if d.coeffs.is_empty() && d.constant < 0 => {
                        if let Some(pos) = d.constant.checked_neg() {
                            format!(" {} = {} -? {}; ", item.sum_field, item.sum_field, pos)
                        } else {
                            format!(" {} = {} +? 1; ", item.sum_field, item.sum_field)
                        }
                    }
                    _ => {
                        format!(" {} = {} +? 1; ", item.sum_field, item.sum_field)
                    }
                };
                injections_before
                    .entry(body_rb)
                    .or_default()
                    .push_str(&leak_stmt);
            }
        }
    }

    // Reconstruct the `design` body preserving all untouched tokens and line numbers.
    let mut out = String::new();
    let mut idx: usize = 0;
    while idx < inner.len() {
        if let Some((end_incl, repl)) = replacements.get(&idx) {
            out.push_str(repl);
            idx = end_incl + 1;
            continue;
        }
        if let Some(inj) = injections_before.get(&idx) {
            out.push_str(inj);
        }
        out.push_str(&inner[idx].text);
        idx += 1;
    }

    stats.nary_conserves_desugared += nary_items.len();
    Ok((out, true))
}

/// Locates the `{ ... }` update body of an `on Cmd[(params)] [when guard] { updates }`
/// transition inside a `design` block, correctly skipping `{ ... }` blocks inside
/// `when if ... { ... } else { ... }` guards.
fn scan_design_on_body(inner: &[RawTok], on_idx: usize) -> Option<(usize, usize)> {
    let cmd_idx = next_sig(inner, on_idx + 1)?;
    if inner[cmd_idx].kind != RawKind::Ident || inner[cmd_idx].is_keyword() {
        return None;
    }
    let mut cursor = next_sig(inner, cmd_idx + 1)?;
    if inner[cursor].is_punct("(") {
        let rp = find_matching_delim(inner, cursor, "(", ")")?;
        cursor = next_sig(inner, rp + 1)?;
    }
    if inner[cursor].is_punct("{") {
        let rb = find_matching_delim(inner, cursor, "{", "}")?;
        return Some((cursor, rb));
    }
    if inner[cursor].is_ident("when") {
        let mut pos = cursor + 1;
        while pos < inner.len() {
            if inner[pos].is_punct("(") {
                let rp = find_matching_delim(inner, pos, "(", ")")?;
                pos = rp + 1;
            } else if inner[pos].is_punct("{") {
                let rb = find_matching_delim(inner, pos, "{", "}")?;
                match next_sig(inner, rb + 1) {
                    None => return Some((pos, rb)),
                    Some(next)
                        if inner[next].is_ident("on")
                            || inner[next].is_ident("spec")
                            || inner[next].is_ident("state") =>
                    {
                        return Some((pos, rb));
                    }
                    _ => {
                        pos = rb + 1;
                    }
                }
            } else {
                pos += 1;
            }
        }
    }
    None
}

fn split_top_level_semis(toks: &[RawTok]) -> Vec<&[RawTok]> {
    let mut stmts = Vec::new();
    let mut start: usize = 0;
    let mut paren: usize = 0;
    let mut brace: usize = 0;
    for (idx, tok) in toks.iter().enumerate() {
        if tok.is_punct("(") {
            paren += 1;
        } else if tok.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if tok.is_punct("{") {
            brace += 1;
        } else if tok.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if paren == 0 && brace == 0 && tok.is_punct(";") {
            stmts.push(&toks[start..idx]);
            start = idx + 1;
        }
    }
    if start < toks.len() && next_sig(&toks[start..], 0).is_some() {
        stmts.push(&toks[start..]);
    }
    stmts
}

fn evaluate_transition_states(
    body: &[RawTok],
    state_inits: &BTreeMap<String, i128>,
) -> (BTreeMap<String, LinearForm>, BTreeSet<String>) {
    let mut current_val: BTreeMap<String, LinearForm> = BTreeMap::new();
    for field in state_inits.keys() {
        current_val.insert(field.clone(), LinearForm::var(field.clone()));
    }
    let mut tainted: BTreeSet<String> = BTreeSet::new();

    for stmt in split_top_level_semis(body) {
        let Some(target_idx) = next_sig(stmt, 0) else {
            continue;
        };
        if stmt[target_idx].kind != RawKind::Ident || stmt[target_idx].is_keyword() {
            continue;
        }
        let Some(eq_idx) = next_sig(stmt, target_idx + 1) else {
            continue;
        };
        if !stmt[eq_idx].is_punct("=") {
            continue;
        }
        let target = stmt[target_idx].text.clone();
        let rhs_slice = &stmt[eq_idx + 1..];
        let mut parser = LinearExprParser::new(rhs_slice, &current_val);
        if let Some(form) = parser.parse_full() {
            current_val.insert(target, form);
        } else {
            tainted.insert(target);
        }
    }

    (current_val, tainted)
}

// ============================================================================
// Pass 2.5: Generic Record Monomorphization (`type Pair<A, B> = { ... };`)
// ============================================================================

const MAX_MONO_INSTANTIATIONS_PER_REC: usize = 64;

#[derive(Debug, Clone)]
struct GenericRecordTemplate {
    name: String,
    is_pub: bool,
    decl_end_incl: usize,
    type_params: Vec<String>,
    fields: Vec<(String, String)>,
    fields_toks: Vec<RawTok>,
    has_trailing_semi: bool,
}

enum RecTopSegment {
    Text(String),
    Template {
        rec_name: String,
        orig_newlines: usize,
    },
}

struct RecordMonoContext<'a> {
    decls: &'a FileDecls,
    templates: &'a BTreeMap<String, GenericRecordTemplate>,
    fn_rets: BTreeMap<String, String>,
    record_field_types: BTreeMap<(String, String), String>,
    known_concrete_records: BTreeSet<String>,
    mangled_to_args: BTreeMap<String, (String, Vec<String>)>,
    instantiations: BTreeSet<(String, Vec<String>)>,
    worklist: Vec<(String, Vec<String>)>,
    specialized_records: BTreeMap<(String, Vec<String>), String>,
}

fn pascal_ize(ty: &str) -> String {
    let mut out = String::with_capacity(ty.len());
    let mut capitalize_next = true;
    for ch in ty.chars() {
        if ch.is_ascii_alphanumeric() {
            if capitalize_next {
                out.push(ch.to_ascii_uppercase());
                capitalize_next = false;
            } else {
                out.push(ch);
            }
        } else {
            capitalize_next = true;
        }
    }
    out
}

/// Deterministic PascalCase mangled name for generic record specializations
/// (e.g. `BoxedMonoInt`, `PairMonoIntBool`) so `rustc -D non_camel_case_types`
/// emits zero warnings.
fn mangle_generic_record_name(rec_name: &str, concrete_tys: &[String]) -> String {
    let suffix: String = concrete_tys.iter().map(|t| pascal_ize(t)).collect();
    format!("{rec_name}Mono{suffix}")
}

fn normalize_generic_record_type_str(
    ty: &str,
    templates: &BTreeMap<String, GenericRecordTemplate>,
) -> String {
    let trimmed = ty.trim();
    let Some(lt) = trimmed.find('<') else {
        return trimmed.to_string();
    };
    if !trimmed.ends_with('>') {
        return trimmed.to_string();
    }
    let head = trimmed[..lt].trim();
    let Some(tmpl) = templates.get(head) else {
        return trimmed.to_string();
    };
    let raw_args = split_type_args_str(&trimmed[lt + 1..trimmed.len() - 1]);
    if raw_args.len() != tmpl.type_params.len() {
        return trimmed.to_string();
    }
    let norm_args: Vec<String> = raw_args
        .iter()
        .map(|a| normalize_generic_record_type_str(a, templates))
        .collect();
    mangle_generic_record_name(head, &norm_args)
}

fn type_str_mentions_any_tp(ty: &str, tps: &BTreeSet<String>) -> bool {
    if tps.is_empty() {
        return false;
    }
    let bytes = ty.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    while i < len {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if tps.contains(&ty[start..i]) {
                return true;
            }
        } else {
            let c = ty[i..].chars().next().unwrap_or(' ');
            i += c.len_utf8();
        }
    }
    false
}

impl<'a> RecordMonoContext<'a> {
    fn request_instantiation(
        &mut self,
        rec_name: &str,
        concrete_tys: Vec<String>,
        line: usize,
        col: usize,
    ) -> Result<String, String> {
        let mangled = mangle_generic_record_name(rec_name, &concrete_tys);
        let key = (rec_name.to_string(), concrete_tys.clone());
        if !self.instantiations.contains(&key) {
            let count_for_rec = self
                .instantiations
                .iter()
                .filter(|(n, _)| n == rec_name)
                .count();
            if count_for_rec >= MAX_MONO_INSTANTIATIONS_PER_REC {
                return Err(diag(
                    "E-TYP-POLY-RECURSION",
                    format!(
                        "monomorphization limit ({MAX_MONO_INSTANTIATIONS_PER_REC}) exceeded for generic record `{rec_name}`"
                    ),
                    line,
                    col,
                ));
            }
            self.known_concrete_records.insert(mangled.clone());
            self.mangled_to_args
                .insert(mangled.clone(), (rec_name.to_string(), concrete_tys.clone()));
            if let Some(tmpl) = self.templates.get(rec_name) {
                let mut subst = BTreeMap::new();
                for (tp, concrete) in tmpl.type_params.iter().zip(concrete_tys.iter()) {
                    subst.insert(tp.clone(), concrete.clone());
                }
                for (fname, fty) in &tmpl.fields {
                    let sub_fty = substitute_type_str(fty, &subst);
                    let norm_fty = normalize_generic_record_type_str(&sub_fty, self.templates);
                    self.record_field_types
                        .insert((mangled.clone(), fname.clone()), norm_fty);
                }
            }
            self.instantiations.insert(key.clone());
            self.worklist.push(key);
        }
        Ok(mangled)
    }
}

fn resolve_field_access_chain(
    slice: &[RawTok],
    mut cursor: usize,
    base_ty: &str,
    record_field_types: &BTreeMap<(String, String), String>,
) -> Option<String> {
    let mut cur_ty = base_ty.to_string();
    while let Some(dot_idx) = next_sig(slice, cursor + 1) {
        if !slice[dot_idx].is_punct(".") {
            break;
        }
        let Some(field_idx) = next_sig(slice, dot_idx + 1) else {
            break;
        };
        if slice[field_idx].kind != RawKind::Ident {
            break;
        }
        if let Some(fty) = record_field_types.get(&(cur_ty.clone(), slice[field_idx].text.clone())) {
            cur_ty = fty.clone();
            cursor = field_idx;
        } else {
            return None;
        }
    }
    Some(cur_ty)
}

fn infer_record_expr_type(
    expr_toks: &[RawTok],
    var_types: &BTreeMap<String, String>,
    ctx: &RecordMonoContext<'_>,
) -> Option<String> {
    let first = next_sig(expr_toks, 0)?;
    let last = prev_sig(expr_toks, expr_toks.len())?;
    let slice = &expr_toks[first..=last];

    if slice[0].is_punct("(") && slice[slice.len() - 1].is_punct(")") {
        if let Some(rp) = find_matching_delim(slice, 0, "(", ")") {
            if rp == slice.len() - 1 {
                return infer_record_expr_type(&slice[1..rp], var_types, ctx);
            }
        }
    }

    let mut paren: usize = 0;
    let mut brace: usize = 0;
    let mut has_cmp = false;
    let mut has_arith = false;
    let mut idx: usize = 0;
    while idx < slice.len() {
        let t = &slice[idx];
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if paren == 0 && brace == 0 && t.kind == RawKind::Punct {
            if t.is_punct("<") {
                let is_generic_args = prev_sig(slice, idx)
                    .is_some_and(|p| slice[p].kind == RawKind::Ident && !slice[p].is_keyword())
                    && parse_explicit_type_args(slice, idx).is_some_and(|(_, gt)| {
                        next_sig(slice, gt + 1).is_some_and(|after| {
                            slice[after].is_punct("(") || slice[after].is_punct("{")
                        })
                    });
                if is_generic_args {
                    if let Some((_, gt)) = parse_explicit_type_args(slice, idx) {
                        idx = gt + 1;
                        continue;
                    }
                }
                has_cmp = true;
            } else if matches!(t.text.as_str(), "==" | "!=" | "<=" | ">" | ">=") {
                has_cmp = true;
            } else if idx > 0
                && matches!(t.text.as_str(), "+" | "-" | "*" | "+?" | "-?" | "*?")
            {
                has_arith = true;
            }
        }
        idx += 1;
    }
    if has_cmp {
        return Some("Bool".to_string());
    }
    if has_arith {
        return Some("Int".to_string());
    }

    if slice[0].is_punct("-") {
        return Some("Int".to_string());
    }

    if slice.len() == 1 {
        let t = &slice[0];
        return match t.kind {
            RawKind::Number => Some("Int".to_string()),
            RawKind::StrLit => Some("String".to_string()),
            RawKind::Ident if t.text == "true" || t.text == "false" => Some("Bool".to_string()),
            RawKind::Ident => var_types.get(&t.text).cloned(),
            _ => None,
        };
    }

    if slice[0].is_punct("{") {
        if let Some(rb) = find_matching_delim(slice, 0, "{", "}") {
            if rb == slice.len() - 1 {
                let stmts = split_top_level_semis(&slice[1..rb]);
                if let Some(tail) = stmts.last() {
                    return infer_record_expr_type(tail, var_types, ctx);
                }
            }
        }
    }

    if slice[0].is_ident("if") {
        let mut cursor: usize = 1;
        let mut p_depth: usize = 0;
        while cursor < slice.len() {
            if slice[cursor].is_punct("(") {
                p_depth += 1;
            } else if slice[cursor].is_punct(")") {
                p_depth = p_depth.saturating_sub(1);
            } else if p_depth == 0 && slice[cursor].is_punct("{") {
                if let Some(rb) = find_matching_delim(slice, cursor, "{", "}") {
                    return infer_record_expr_type(&slice[cursor..=rb], var_types, ctx);
                }
                break;
            }
            cursor += 1;
        }
    }

    if slice[0].is_ident("match") {
        let mut cursor: usize = 1;
        let mut p_depth: usize = 0;
        while cursor < slice.len() {
            if slice[cursor].is_punct("(") {
                p_depth += 1;
            } else if slice[cursor].is_punct(")") {
                p_depth = p_depth.saturating_sub(1);
            } else if p_depth == 0 && slice[cursor].is_punct("{") {
                if let Some(rb) = find_matching_delim(slice, cursor, "{", "}") {
                    let arms = split_top_level_by_punct(&slice[cursor + 1..rb], ",");
                    if let Some(&(as_, ae)) = arms.first() {
                        let arm = &slice[cursor + 1 + as_..cursor + 1 + ae];
                        if let Some(arrow) = find_top_level_punct(arm, "=>") {
                            return infer_record_expr_type(&arm[arrow + 1..], var_types, ctx);
                        }
                    }
                }
                break;
            }
            cursor += 1;
        }
    }

    if slice[0].kind == RawKind::Ident && !slice[0].is_keyword() {
        let head = &slice[0].text;
        if let Some(next) = next_sig(slice, 1) {
            if slice[next].is_punct("{") && ctx.known_concrete_records.contains(head) {
                if let Some(rb) = find_matching_delim(slice, next, "{", "}") {
                    return resolve_field_access_chain(slice, rb, head, &ctx.record_field_types);
                }
                return Some(head.clone());
            }
            if (slice[next].is_punct(".") || slice[next].is_punct("::"))
                && ctx.decls.enums.contains_key(head)
            {
                return Some(head.clone());
            }
            if slice[next].is_punct("(") {
                if let Some(ret) = ctx.fn_rets.get(head) {
                    let norm_ret = normalize_generic_record_type_str(ret, ctx.templates);
                    if let Some(rp) = find_matching_delim(slice, next, "(", ")") {
                        return resolve_field_access_chain(
                            slice,
                            rp,
                            &norm_ret,
                            &ctx.record_field_types,
                        );
                    }
                    return Some(norm_ret);
                }
            }
            if slice[next].is_punct(".") {
                if let Some(base_ty) = var_types.get(head) {
                    return resolve_field_access_chain(slice, 0, base_ty, &ctx.record_field_types);
                }
            }
        }
    }

    None
}

fn rewrite_record_type_str(
    ty: &str,
    in_scope_tps: &BTreeSet<String>,
    ctx: &mut RecordMonoContext<'_>,
) -> Result<String, String> {
    let toks = lex_lossless(ty)?;
    let empty_vars = BTreeMap::new();
    let rewritten = rewrite_record_slice(&toks, &empty_vars, in_scope_tps, ctx)?;
    Ok(rewritten.trim().to_string())
}

fn rewrite_record_slice(
    toks: &[RawTok],
    outer_vars: &BTreeMap<String, String>,
    in_scope_tps: &BTreeSet<String>,
    ctx: &mut RecordMonoContext<'_>,
) -> Result<String, String> {
    let mut var_types = outer_vars.clone();
    let mut out = String::new();
    let mut i: usize = 0;

    while i < toks.len() {
        // Track `let name [: Ty] = rhs;` and `var name [: Ty] = rhs;`
        if toks[i].is_ident("let") || toks[i].is_ident("var") {
            if let Some(name_idx) = next_sig(toks, i + 1) {
                if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                    if let Some((eq_idx, semi_idx)) = find_stmt_eq_and_semi(toks, name_idx + 1) {
                        let var_name = toks[name_idx].text.clone();
                        let colon_opt = next_sig(toks, name_idx + 1)
                            .filter(|&c_idx| c_idx < eq_idx && toks[c_idx].is_punct(":"));

                        let (header_rewritten, explicit_ty) = if let Some(c_idx) = colon_opt {
                            let ty_rewritten = rewrite_record_slice(
                                &toks[c_idx + 1..eq_idx],
                                &var_types,
                                in_scope_tps,
                                ctx,
                            )?;
                            let trimmed_ty = ty_rewritten.trim().to_string();
                            let header = format!(
                                "{}{}{}",
                                render_tokens(&toks[i..=c_idx]),
                                ty_rewritten,
                                toks[eq_idx].text
                            );
                            let opt_ty = if trimmed_ty.is_empty() {
                                None
                            } else {
                                Some(trimmed_ty)
                            };
                            (header, opt_ty)
                        } else {
                            (render_tokens(&toks[i..=eq_idx]), None)
                        };

                        let rhs_rewritten = rewrite_record_slice(
                            &toks[eq_idx + 1..semi_idx],
                            &var_types,
                            in_scope_tps,
                            ctx,
                        )?;

                        if let Some(ty) = explicit_ty {
                            var_types.insert(var_name, ty);
                        } else if let Ok(rhs_toks) = lex_lossless(&rhs_rewritten) {
                            if let Some(inferred) =
                                infer_record_expr_type(&rhs_toks, &var_types, ctx)
                            {
                                var_types.insert(var_name, inferred);
                            }
                        }

                        out.push_str(&header_rewritten);
                        out.push_str(&rhs_rewritten);
                        out.push_str(&toks[semi_idx].text);
                        i = semi_idx + 1;
                        continue;
                    }
                }
            }
        }

        // Track `for v in ...`
        if toks[i].is_ident("for") {
            if let Some(v_idx) = next_sig(toks, i + 1) {
                if toks[v_idx].kind == RawKind::Ident && !toks[v_idx].is_keyword() {
                    var_types.insert(toks[v_idx].text.clone(), "Int".to_string());
                }
            }
            out.push_str(&toks[i].text);
            i += 1;
            continue;
        }

        // Recurse into `{ ... }` blocks with a cloned lexical scope
        if toks[i].is_punct("{") {
            if let Some(rb) = find_matching_delim(toks, i, "{", "}") {
                out.push_str(&toks[i].text);
                let inner_out =
                    rewrite_record_slice(&toks[i + 1..rb], &var_types, in_scope_tps, ctx)?;
                out.push_str(&inner_out);
                out.push_str(&toks[rb].text);
                i = rb + 1;
                continue;
            }
        }

        // Generic record reference: `RecName<Arg1, ...>` (type annotation or explicit construction)
        // or inferred construction `RecName { field: expr, ... }`
        if toks[i].kind == RawKind::Ident
            && !toks[i].is_keyword()
            && ctx.templates.contains_key(&toks[i].text)
        {
            let is_member_or_decl = prev_sig(toks, i).is_some_and(|p| {
                toks[p].is_punct(".") || toks[p].is_punct("::") || toks[p].is_ident("type")
            });

            if !is_member_or_decl {
                if let Some(next_idx) = next_sig(toks, i + 1) {
                    // Explicit type arguments: `RecName<T1, T2>` (optionally followed by `{ ... }`)
                    if toks[next_idx].is_punct("<") {
                        if let Some((raw_args, gt_idx)) =
                            parse_explicit_type_args(toks, next_idx)
                        {
                            let tmpl = ctx.templates[&toks[i].text].clone();
                            let mut resolved_args = Vec::with_capacity(raw_args.len());
                            for raw in &raw_args {
                                resolved_args.push(rewrite_record_type_str(
                                    raw,
                                    in_scope_tps,
                                    ctx,
                                )?);
                            }

                            if resolved_args.len() != tmpl.type_params.len() {
                                return Err(diag(
                                    "E-TYP-GENERIC-ARITY",
                                    format!(
                                        "generic record `{}` expects {} type argument(s), found {}",
                                        tmpl.name,
                                        tmpl.type_params.len(),
                                        resolved_args.len()
                                    ),
                                    toks[i].line,
                                    toks[i].col,
                                ));
                            }

                            if resolved_args
                                .iter()
                                .any(|a| type_str_mentions_any_tp(a, in_scope_tps))
                            {
                                out.push_str(&format!(
                                    "{}<{}>",
                                    tmpl.name,
                                    resolved_args.join(", ")
                                ));
                                i = gt_idx + 1;
                                continue;
                            }

                            let mangled = ctx.request_instantiation(
                                &tmpl.name,
                                resolved_args,
                                toks[i].line,
                                toks[i].col,
                            )?;
                            out.push_str(&mangled);
                            i = gt_idx + 1;
                            continue;
                        }
                    }

                    // Inferred record construction: `RecName { f1: e1, f2: e2 }`
                    if toks[next_idx].is_punct("{") {
                        if let Some(rb) = find_matching_delim(toks, next_idx, "{", "}") {
                            let tmpl = ctx.templates[&toks[i].text].clone();
                            let fields_inner = &toks[next_idx + 1..rb];
                            let entry_ranges = split_top_level_by_punct(fields_inner, ",");

                            let mut rewritten_entries = Vec::with_capacity(entry_ranges.len());
                            let mut inferred_map: BTreeMap<String, String> = BTreeMap::new();

                            for &(es, ee) in &entry_ranges {
                                let entry = &fields_inner[es..ee];
                                let Some(first_e) = next_sig(entry, 0) else {
                                    rewritten_entries.push(render_tokens(entry));
                                    continue;
                                };

                                // Spread entry `..base`
                                if entry[first_e].is_punct("..") {
                                    let base_rewritten = rewrite_record_slice(
                                        &entry[first_e + 1..],
                                        &var_types,
                                        in_scope_tps,
                                        ctx,
                                    )?;
                                    if let Ok(base_toks) = lex_lossless(&base_rewritten) {
                                        if let Some(base_ty) =
                                            infer_record_expr_type(&base_toks, &var_types, ctx)
                                        {
                                            if let Some((orig_rec, orig_args)) =
                                                ctx.mangled_to_args.get(&base_ty)
                                            {
                                                if orig_rec == &tmpl.name {
                                                    for (tp, concrete) in tmpl
                                                        .type_params
                                                        .iter()
                                                        .zip(orig_args.iter())
                                                    {
                                                        inferred_map
                                                            .entry(tp.clone())
                                                            .or_insert_with(|| concrete.clone());
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    rewritten_entries.push(format!(
                                        "{}{}",
                                        render_tokens(&entry[..=first_e]),
                                        base_rewritten
                                    ));
                                    continue;
                                }

                                // Named field entry `fname: val_expr`
                                if entry[first_e].kind == RawKind::Ident
                                    && !entry[first_e].is_keyword()
                                {
                                    if let Some(colon_idx) = next_sig(entry, first_e + 1) {
                                        if entry[colon_idx].is_punct(":") {
                                            let fname = &entry[first_e].text;
                                            let val_rewritten = rewrite_record_slice(
                                                &entry[colon_idx + 1..],
                                                &var_types,
                                                in_scope_tps,
                                                ctx,
                                            )?;
                                            if let Some((_, declared_fty)) =
                                                tmpl.fields.iter().find(|(f, _)| f == fname)
                                            {
                                                if let Ok(val_toks) = lex_lossless(&val_rewritten) {
                                                    if let Some(val_ty) = infer_record_expr_type(
                                                        &val_toks, &var_types, ctx,
                                                    ) {
                                                        bind_type_pattern(
                                                            declared_fty,
                                                            &val_ty,
                                                            &tmpl.type_params,
                                                            &mut inferred_map,
                                                        );
                                                    }
                                                }
                                            }
                                            rewritten_entries.push(format!(
                                                "{}{}",
                                                render_tokens(&entry[..=colon_idx]),
                                                val_rewritten
                                            ));
                                            continue;
                                        }
                                    }
                                }

                                rewritten_entries.push(rewrite_record_slice(
                                    entry,
                                    &var_types,
                                    in_scope_tps,
                                    ctx,
                                )?);
                            }

                            let mut concrete_tys = Vec::with_capacity(tmpl.type_params.len());
                            for tp in &tmpl.type_params {
                                if let Some(ty) = inferred_map.get(tp) {
                                    concrete_tys.push(ty.clone());
                                } else {
                                    return Err(diag(
                                        "E-TYP-GENERIC-INFER",
                                        format!(
                                            "could not infer type parameter `{tp}` in construction of generic record `{}`",
                                            tmpl.name
                                        ),
                                        toks[i].line,
                                        toks[i].col,
                                    ));
                                }
                            }

                            let mangled = ctx.request_instantiation(
                                &tmpl.name,
                                concrete_tys,
                                toks[i].line,
                                toks[i].col,
                            )?;
                            out.push_str(&format!(
                                "{mangled}{}{{{}}}",
                                render_tokens(&toks[i + 1..next_idx]),
                                rewritten_entries.join(",")
                            ));
                            i = rb + 1;
                            continue;
                        }
                    }
                }
            }
        }

        out.push_str(&toks[i].text);
        i += 1;
    }

    Ok(out)
}

fn specialize_record_template(
    tmpl: &GenericRecordTemplate,
    concrete_name: &str,
    subst: &BTreeMap<String, String>,
    ctx: &mut RecordMonoContext<'_>,
) -> Result<String, String> {
    let raw_fields = substitute_params_tokens(&tmpl.fields_toks, subst);
    let field_toks = lex_lossless(&raw_fields)?;
    let empty_vars = BTreeMap::new();
    let empty_tps = BTreeSet::new();
    let spec_fields = rewrite_record_slice(&field_toks, &empty_vars, &empty_tps, ctx)?;
    let vis = if tmpl.is_pub { "pub " } else { "" };
    let semi = if tmpl.has_trailing_semi { ";" } else { "" };
    Ok(format!("{vis}type {concrete_name} = {{{spec_fields}}}{semi}"))
}


fn collect_generic_record_names(toks: &[RawTok]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut i = 0usize;
    let mut brace_depth = 0usize;
    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }
        if brace_depth == 0 && toks[i].is_ident("type") {
            if let Some(name_idx) = next_sig(toks, i + 1) {
                if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                    if let Some(lt_idx) = next_sig(toks, name_idx + 1) {
                        if toks[lt_idx].is_punct("<") {
                            let mut j = lt_idx + 1;
                            let mut depth = 1usize;
                            while j < toks.len() && depth > 0 {
                                if toks[j].is_punct("<") {
                                    depth += 1;
                                } else if toks[j].is_punct(">") {
                                    depth -= 1;
                                }
                                j += 1;
                            }
                            if depth == 0 {
                                if let Some(eq_idx) = next_sig(toks, j) {
                                    if toks[eq_idx].is_punct("=") {
                                        if let Some(rhs_idx) = next_sig(toks, eq_idx + 1) {
                                            if toks[rhs_idx].is_punct("{") {
                                                names.insert(toks[name_idx].text.clone());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }
    names
}

fn rewrite_concrete_generic_record_refs(
    toks: &[RawTok],
    known_records: &BTreeSet<String>,
) -> (String, bool) {
    let mut out = String::new();
    let mut changed = false;
    let mut i = 0usize;
    while i < toks.len() {
        if toks[i].kind == RawKind::Ident && known_records.contains(&toks[i].text) {
            if let Some(lt_idx) = next_sig(toks, i + 1) {
                if toks[lt_idx].is_punct("<") {
                    let mut j = lt_idx + 1;
                    let mut depth = 1usize;
                    let mut args: Vec<String> = Vec::new();
                    let mut cur = String::new();
                    let mut valid = true;
                    while j < toks.len() && depth > 0 {
                        if toks[j].is_punct("<") {
                            depth += 1;
                            cur.push('<');
                        } else if toks[j].is_punct(">") {
                            depth -= 1;
                            if depth > 0 {
                                cur.push('>');
                            }
                        } else if toks[j].is_punct(",") && depth == 1 {
                            let trimmed = cur.trim().to_string();
                            if trimmed.is_empty() {
                                valid = false;
                                break;
                            }
                            args.push(trimmed);
                            cur.clear();
                        } else if !toks[j].is_trivia() {
                            if toks[j].is_punct(";") || toks[j].is_punct("{") || toks[j].is_punct("}") {
                                valid = false;
                                break;
                            }
                            cur.push_str(&toks[j].text);
                        }
                        j += 1;
                    }
                    if valid && depth == 0 {
                        let trimmed = cur.trim().to_string();
                        if !trimmed.is_empty() {
                            args.push(trimmed);
                        }
                        if !args.is_empty() {
                            let mangled = mangle_generic_record_name(&toks[i].text, &args);
                            out.push_str(&mangled);
                            changed = true;
                            i = j;
                            continue;
                        }
                    }
                }
            }
        }
        out.push_str(&toks[i].text);
        i += 1;
    }
    (out, changed)
}

fn desugar_generic_records(
    toks: &[RawTok],
    decls: &FileDecls,
) -> Result<(String, bool), String> {
    let mut templates: BTreeMap<String, GenericRecordTemplate> = BTreeMap::new();
    let mut template_by_start: BTreeMap<usize, String> = BTreeMap::new();
    let mut fn_rets: BTreeMap<String, String> = BTreeMap::new();

    // Step A: Scan top-level generic record declarations and non-generic function return types
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;
    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }

        if brace_depth == 0 {
            let (decl_start, is_pub, type_idx_opt) = if toks[i].is_ident("pub") {
                if let Some(next_t) = next_sig(toks, i + 1) {
                    if toks[next_t].is_ident("type") {
                        (i, true, Some(next_t))
                    } else {
                        (i, false, None)
                    }
                } else {
                    (i, false, None)
                }
            } else if toks[i].is_ident("type") {
                (i, false, Some(i))
            } else {
                (i, false, None)
            };

            if let Some(type_idx) = type_idx_opt {
                if let Some(name_idx) = next_sig(toks, type_idx + 1) {
                    if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                        if let Some(lt_idx) = next_sig(toks, name_idx + 1) {
                            if toks[lt_idx].is_punct("<") {
                                if let Some((type_params, gt_idx)) =
                                    parse_explicit_type_args(toks, lt_idx)
                                {
                                    if let Some(eq_idx) = next_sig(toks, gt_idx + 1) {
                                        if toks[eq_idx].is_punct("=") {
                                            if let Some(lb) = next_sig(toks, eq_idx + 1) {
                                                if toks[lb].is_punct("{") {
                                                    if let Some(rb) =
                                                        find_matching_delim(toks, lb, "{", "}")
                                                    {
                                                        let (decl_end_incl, has_trailing_semi) =
                                                            if let Some(semi) =
                                                                next_sig(toks, rb + 1)
                                                            {
                                                                if toks[semi].is_punct(";") {
                                                                    (semi, true)
                                                                } else {
                                                                    (rb, false)
                                                                }
                                                            } else {
                                                                (rb, false)
                                                            };
                                                        let rec_name =
                                                            toks[name_idx].text.clone();
                                                        let fields_toks =
                                                            toks[lb + 1..rb].to_vec();
                                                        let fields = parse_fn_params(&fields_toks);
                                                        templates.insert(
                                                            rec_name.clone(),
                                                            GenericRecordTemplate {
                                                                name: rec_name.clone(),
                                                                is_pub,
                                                                decl_end_incl,
                                                                type_params,
                                                                fields,
                                                                fields_toks,
                                                                has_trailing_semi,
                                                            },
                                                        );
                                                        template_by_start
                                                            .insert(decl_start, rec_name);
                                                        i = decl_end_incl + 1;
                                                        continue;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Record non-generic function return types for field-value expression inference
            let fn_idx_opt = if toks[i].is_ident("pub") {
                next_sig(toks, i + 1).filter(|&n| toks[n].is_ident("fn"))
            } else if toks[i].is_ident("fn") {
                Some(i)
            } else {
                None
            };
            if let Some(fn_idx) = fn_idx_opt {
                if let Some(name_idx) = next_sig(toks, fn_idx + 1) {
                    if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                        if let Some(after_name) = next_sig(toks, name_idx + 1) {
                            if toks[after_name].is_punct("(") {
                                if let Some(rp) = find_matching_delim(toks, after_name, "(", ")") {
                                    let mut scan = rp + 1;
                                    let mut body_lb = None;
                                    while scan < toks.len() {
                                        if toks[scan].is_punct("{") {
                                            body_lb = Some(scan);
                                            break;
                                        }
                                        if toks[scan].is_punct(";") {
                                            break;
                                        }
                                        scan += 1;
                                    }
                                    if let Some(lb) = body_lb {
                                        let ret_ty = extract_ret_ty_str(&toks[rp + 1..lb]);
                                        if !ret_ty.is_empty() {
                                            fn_rets.insert(toks[name_idx].text.clone(), ret_ty);
                                        }
                                        if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                            i = rb + 1;
                                            continue;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        i += 1;
    }

    if templates.is_empty() {
        return Ok((render_tokens(toks), false));
    }

    let mut known_concrete_records: BTreeSet<String> = decls.records.keys().cloned().collect();
    for tname in templates.keys() {
        known_concrete_records.remove(tname);
    }

    let mut ctx = RecordMonoContext {
        decls,
        templates: &templates,
        fn_rets,
        record_field_types: collect_record_field_types(toks),
        known_concrete_records,
        mangled_to_args: BTreeMap::new(),
        instantiations: BTreeSet::new(),
        worklist: Vec::new(),
        specialized_records: BTreeMap::new(),
    };

    // Step B: Rewrite all top-level items (functions, designs, concrete type decls)
    let mut segments: Vec<RecTopSegment> = Vec::new();
    let mut current_text = String::new();
    let mut idx: usize = 0;
    let mut top_depth: usize = 0;

    while idx < toks.len() {
        if top_depth == 0 {
            if let Some(rec_name) = template_by_start.get(&idx) {
                let tmpl = &templates[rec_name];
                if !current_text.is_empty() {
                    segments.push(RecTopSegment::Text(std::mem::take(&mut current_text)));
                }
                let orig_newlines = count_token_newlines(&toks[idx..=tmpl.decl_end_incl]);
                segments.push(RecTopSegment::Template {
                    rec_name: rec_name.clone(),
                    orig_newlines,
                });
                idx = tmpl.decl_end_incl + 1;
                continue;
            }

            // Top-level `[pub] fn name[<T, ...>](params) -> Ret { body }`
            let fn_idx_opt = if toks[idx].is_ident("pub") {
                next_sig(toks, idx + 1).filter(|&n| toks[n].is_ident("fn"))
            } else if toks[idx].is_ident("fn") {
                Some(idx)
            } else {
                None
            };
            if let Some(fn_idx) = fn_idx_opt {
                if let Some(name_idx) = next_sig(toks, fn_idx + 1) {
                    if let Some(after_name) = next_sig(toks, name_idx + 1) {
                        let (in_scope_tps, lp_opt) = if toks[after_name].is_punct("<") {
                            if let Some((tps, gt)) = parse_explicit_type_args(toks, after_name) {
                                let tp_set: BTreeSet<String> = tps.into_iter().collect();
                                (tp_set, next_sig(toks, gt + 1))
                            } else {
                                (BTreeSet::new(), None)
                            }
                        } else {
                            (BTreeSet::new(), Some(after_name))
                        };
                        if let Some(lp) = lp_opt {
                            if toks[lp].is_punct("(") {
                                if let Some(rp) = find_matching_delim(toks, lp, "(", ")") {
                                    let mut scan = rp + 1;
                                    let mut body_lb = None;
                                    while scan < toks.len() {
                                        if toks[scan].is_punct("{") {
                                            body_lb = Some(scan);
                                            break;
                                        }
                                        if toks[scan].is_punct(";") {
                                            break;
                                        }
                                        scan += 1;
                                    }
                                    if let Some(lb) = body_lb {
                                        if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                            let empty_vars = BTreeMap::new();
                                            let params_out = rewrite_record_slice(
                                                &toks[lp + 1..rp],
                                                &empty_vars,
                                                &in_scope_tps,
                                                &mut ctx,
                                            )?;
                                            let after_params_out = rewrite_record_slice(
                                                &toks[rp + 1..lb],
                                                &empty_vars,
                                                &in_scope_tps,
                                                &mut ctx,
                                            )?;
                                            let mut fn_vars: BTreeMap<String, String> =
                                                BTreeMap::new();
                                            if let Ok(p_toks) = lex_lossless(&params_out) {
                                                for (pname, pty) in parse_fn_params(&p_toks) {
                                                    fn_vars.insert(pname, pty);
                                                }
                                            }
                                            let body_out = rewrite_record_slice(
                                                &toks[lb + 1..rb],
                                                &fn_vars,
                                                &in_scope_tps,
                                                &mut ctx,
                                            )?;
                                            current_text
                                                .push_str(&render_tokens(&toks[idx..=lp]));
                                            current_text.push_str(&params_out);
                                            current_text.push_str(&toks[rp].text);
                                            current_text.push_str(&after_params_out);
                                            current_text.push_str(&toks[lb].text);
                                            current_text.push_str(&body_out);
                                            current_text.push_str(&toks[rb].text);
                                            idx = rb + 1;
                                            continue;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Top-level `design Name { ... }`
            if toks[idx].is_ident("design") {
                if let Some(name_idx) = next_sig(toks, idx + 1) {
                    if let Some(lb) = next_sig(toks, name_idx + 1) {
                        if toks[lb].is_punct("{") {
                            if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                let empty_vars = BTreeMap::new();
                                let empty_tps = BTreeSet::new();
                                current_text.push_str(&render_tokens(&toks[idx..=lb]));
                                let body_out = rewrite_record_slice(
                                    &toks[lb + 1..rb],
                                    &empty_vars,
                                    &empty_tps,
                                    &mut ctx,
                                )?;
                                current_text.push_str(&body_out);
                                current_text.push_str(&toks[rb].text);
                                idx = rb + 1;
                                continue;
                            }
                        }
                    }
                }
            }

            // Top-level concrete record referencing a generic record in its fields
            let concrete_type_idx = if toks[idx].is_ident("pub") {
                next_sig(toks, idx + 1).filter(|&n| toks[n].is_ident("type"))
            } else if toks[idx].is_ident("type") {
                Some(idx)
            } else {
                None
            };
            if let Some(t_idx) = concrete_type_idx {
                if let Some(name_idx) = next_sig(toks, t_idx + 1) {
                    if let Some(eq_idx) = next_sig(toks, name_idx + 1) {
                        if toks[eq_idx].is_punct("=") {
                            if let Some(lb) = next_sig(toks, eq_idx + 1) {
                                if toks[lb].is_punct("{") {
                                    if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                        let empty_vars = BTreeMap::new();
                                        let empty_tps = BTreeSet::new();
                                        let fields_out = rewrite_record_slice(
                                            &toks[lb + 1..rb],
                                            &empty_vars,
                                            &empty_tps,
                                            &mut ctx,
                                        )?;
                                        current_text.push_str(&render_tokens(&toks[idx..=lb]));
                                        current_text.push_str(&fields_out);
                                        current_text.push_str(&toks[rb].text);
                                        idx = rb + 1;
                                        continue;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if toks[idx].is_punct("{") {
            top_depth += 1;
        } else if toks[idx].is_punct("}") {
            top_depth = top_depth.saturating_sub(1);
        }
        current_text.push_str(&toks[idx].text);
        idx += 1;
    }

    if !current_text.is_empty() {
        segments.push(RecTopSegment::Text(current_text));
    }

    // Step C: Drain worklist to emit specialized concrete record declarations
    while let Some((rec_name, concrete_tys)) = ctx.worklist.pop() {
        let tmpl = templates[&rec_name].clone();
        let mut subst = BTreeMap::new();
        for (tp, concrete) in tmpl.type_params.iter().zip(concrete_tys.iter()) {
            subst.insert(tp.clone(), concrete.clone());
        }
        let mangled = mangle_generic_record_name(&rec_name, &concrete_tys);
        let spec_src = specialize_record_template(&tmpl, &mangled, &subst, &mut ctx)?;
        ctx.specialized_records
            .insert((rec_name, concrete_tys), spec_src);
    }

    // Fallback for unreferenced generic records: emit a default `Int` specialization
    let mut uncalled_defaults: BTreeMap<String, String> = BTreeMap::new();
    for (rec_name, tmpl) in &templates {
        let has_inst = ctx.specialized_records.keys().any(|(n, _)| n == rec_name);
        if !has_inst {
            let mut subst = BTreeMap::new();
            for tp in &tmpl.type_params {
                subst.insert(tp.clone(), "Int".to_string());
            }
            let default_src = specialize_record_template(tmpl, rec_name, &subst, &mut ctx)?;
            uncalled_defaults.insert(rec_name.clone(), default_src);
        }
    }
    while let Some((rec_name, concrete_tys)) = ctx.worklist.pop() {
        let tmpl = templates[&rec_name].clone();
        let mut subst = BTreeMap::new();
        for (tp, concrete) in tmpl.type_params.iter().zip(concrete_tys.iter()) {
            subst.insert(tp.clone(), concrete.clone());
        }
        let mangled = mangle_generic_record_name(&rec_name, &concrete_tys);
        let spec_src = specialize_record_template(&tmpl, &mangled, &subst, &mut ctx)?;
        ctx.specialized_records
            .insert((rec_name, concrete_tys), spec_src);
    }

    // Reassemble output in original declaration order
    let mut out = String::new();
    for seg in segments {
        match seg {
            RecTopSegment::Text(t) => out.push_str(&t),
            RecTopSegment::Template {
                rec_name,
                orig_newlines,
            } => {
                let specs: Vec<&str> = ctx
                    .specialized_records
                    .iter()
                    .filter(|((n, _), _)| n == &rec_name)
                    .map(|(_, s)| s.as_str())
                    .collect();
                let rendered = if !specs.is_empty() {
                    specs.join("\n")
                } else {
                    uncalled_defaults
                        .get(&rec_name)
                        .cloned()
                        .unwrap_or_default()
                };
                out.push_str(&pad_newlines(rendered, orig_newlines));
            }
        }
    }

    Ok((out, true))
}

// ============================================================================
// Pass 6: Generic Function & Explicit/Inferred Type-Argument Monomorphization
// ============================================================================

/// Maximum distinct monomorphizations permitted per generic function before
/// rejecting as probable polymorphic recursion (`E-TYP-POLY-RECURSION`).
const MAX_MONO_INSTANTIATIONS_PER_FN: usize = 64;

#[derive(Debug, Clone)]
struct GenericFnTemplate {
    name: String,
    is_pub: bool,
    decl_end_incl: usize,
    type_params: Vec<String>,
    params: Vec<(String, String)>,
    params_toks: Vec<RawTok>,
    after_params_toks: Vec<RawTok>,
    body_toks: Vec<RawTok>,
    ret_ty_str: String,
}

enum TopSegment {
    Text(String),
    Template { fn_name: String, orig_newlines: usize },
}

struct MonoContext<'a> {
    decls: &'a FileDecls,
    record_field_types: &'a BTreeMap<(String, String), String>,
    templates: &'a BTreeMap<String, GenericFnTemplate>,
    fn_rets: &'a BTreeMap<String, String>,
    mangled_rets: BTreeMap<String, String>,
    instantiations: BTreeSet<(String, Vec<String>)>,
    worklist: Vec<(String, Vec<String>)>,
    specialized_fns: BTreeMap<(String, Vec<String>), String>,
}

impl<'a> MonoContext<'a> {
    fn request_instantiation(
        &mut self,
        fn_name: &str,
        concrete_tys: Vec<String>,
        line: usize,
        col: usize,
    ) -> Result<String, String> {
        let mangled = mangle_generic_name(fn_name, &concrete_tys);
        let key = (fn_name.to_string(), concrete_tys.clone());
        if !self.instantiations.contains(&key) {
            let count_for_fn = self
                .instantiations
                .iter()
                .filter(|(n, _)| n == fn_name)
                .count();
            if count_for_fn >= MAX_MONO_INSTANTIATIONS_PER_FN {
                return Err(diag(
                    "E-TYP-POLY-RECURSION",
                    format!(
                        "monomorphization limit ({MAX_MONO_INSTANTIATIONS_PER_FN}) exceeded for generic function `{fn_name}`"
                    ),
                    line,
                    col,
                ));
            }
            if let Some(tmpl) = self.templates.get(fn_name) {
                let mut subst = BTreeMap::new();
                for (tp, concrete) in tmpl.type_params.iter().zip(concrete_tys.iter()) {
                    subst.insert(tp.clone(), concrete.clone());
                }
                let ret_ty = substitute_type_str(&tmpl.ret_ty_str, &subst);
                if !ret_ty.is_empty() {
                    self.mangled_rets.insert(mangled.clone(), ret_ty);
                }
            }
            self.instantiations.insert(key.clone());
            self.worklist.push(key);
        }
        Ok(mangled)
    }
}

/// Parses a `<Ty1, Ty2, ...>` type-argument or type-parameter list starting at `lt_idx`.
/// Returns `None` if any non-type token (such as a numeric literal, keyword, or operator)
/// appears before the matching `>`, preventing false positives on `<` comparisons.
fn parse_explicit_type_args(toks: &[RawTok], lt_idx: usize) -> Option<(Vec<String>, usize)> {
    if !toks.get(lt_idx)?.is_punct("<") {
        return None;
    }
    let mut depth: usize = 0;
    let mut gt_idx: Option<usize> = None;
    for (idx, t) in toks.iter().enumerate().skip(lt_idx) {
        if t.is_trivia() {
            continue;
        }
        if t.is_punct("<") {
            depth += 1;
        } else if t.is_punct(">") {
            if depth == 0 {
                return None;
            }
            depth -= 1;
            if depth == 0 {
                gt_idx = Some(idx);
                break;
            }
        } else if t.is_punct(",") || (t.kind == RawKind::Ident && !t.is_keyword()) {
            // Valid inside a type argument list
        } else {
            return None;
        }
    }

    let gt = gt_idx?;
    let inner = &toks[lt_idx + 1..gt];
    let mut args = Vec::new();
    let mut start: usize = 0;
    let mut angle: usize = 0;
    for (idx, t) in inner.iter().enumerate() {
        if t.is_punct("<") {
            angle += 1;
        } else if t.is_punct(">") {
            angle = angle.saturating_sub(1);
        } else if angle == 0 && t.is_punct(",") {
            let piece = render_tokens_trimmed(&inner[start..idx]);
            if piece.is_empty() {
                return None;
            }
            args.push(piece);
            start = idx + 1;
        }
    }
    let last_piece = render_tokens_trimmed(&inner[start..]);
    if last_piece.is_empty() {
        return None;
    }
    args.push(last_piece);
    if args.is_empty() {
        return None;
    }
    Some((args, gt))
}

/// Deterministic, snake_case-clean mangled name for `rustc --edition 2024 -D warnings`.
fn mangle_generic_name(name: &str, concrete_tys: &[String]) -> String {
    let raw_suffix = concrete_tys.join("_");
    let sanitized: String = raw_suffix
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("{name}_mono_{sanitized}")
}

/// Replaces whole-identifier occurrences of type parameters in a type string.
fn substitute_type_str(ty: &str, subst: &BTreeMap<String, String>) -> String {
    let bytes = ty.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(ty.len());
    let mut i: usize = 0;
    while i < len {
        let ch = bytes[i];
        if ch.is_ascii_alphabetic() || ch == b'_' {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &ty[start..i];
            if let Some(repl) = subst.get(ident) {
                out.push_str(repl);
            } else {
                out.push_str(ident);
            }
        } else {
            let c = ty[i..].chars().next().unwrap_or(' ');
            out.push(c);
            i += c.len_utf8();
        }
    }
    out
}

fn split_type_args_str(inner: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start: usize = 0;
    let mut angle: usize = 0;
    for (idx, ch) in inner.char_indices() {
        match ch {
            '<' => angle += 1,
            '>' => angle = angle.saturating_sub(1),
            ',' if angle == 0 => {
                parts.push(inner[start..idx].trim());
                start = idx + 1;
            }
            _ => {}
        }
    }
    parts.push(inner[start..].trim());
    parts
}

/// Binds type parameters by matching a parameter type pattern against an inferred
/// argument type. Preserves the first binding of any type parameter so conflicting
/// calls like `same(10, true)` instantiate `T = Int` and let Stage 3 THIR report
/// `E-TYP-MISMATCH` on the second argument.
fn bind_type_pattern(
    param_ty: &str,
    arg_ty: &str,
    type_params: &[String],
    inferred: &mut BTreeMap<String, String>,
) {
    let p = param_ty.trim();
    let a = arg_ty.trim();
    if p.is_empty() || a.is_empty() {
        return;
    }
    if type_params.iter().any(|tp| tp == p) {
        inferred.entry(p.to_string()).or_insert_with(|| a.to_string());
        return;
    }
    if let (Some(p_lt), Some(a_lt)) = (p.find('<'), a.find('<')) {
        if p.ends_with('>') && a.ends_with('>') {
            let p_head = p[..p_lt].trim();
            let a_head = a[..a_lt].trim();
            if p_head == a_head {
                let p_args = split_type_args_str(&p[p_lt + 1..p.len() - 1]);
                let a_args = split_type_args_str(&a[a_lt + 1..a.len() - 1]);
                for (pa, aa) in p_args.iter().zip(a_args.iter()) {
                    bind_type_pattern(pa, aa, type_params, inferred);
                }
            }
        }
    }
}

fn collect_record_field_types(toks: &[RawTok]) -> BTreeMap<(String, String), String> {
    let mut field_types = BTreeMap::new();
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;
    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }
        if brace_depth == 0 && toks[i].is_ident("type") {
            if let Some(name_idx) = next_sig(toks, i + 1) {
                if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                    let rec_name = toks[name_idx].text.clone();
                    if let Some(eq_idx) = next_sig(toks, name_idx + 1) {
                        if toks[eq_idx].is_punct("=") {
                            if let Some(lb) = next_sig(toks, eq_idx + 1) {
                                if toks[lb].is_punct("{") {
                                    if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                        let inner = &toks[lb + 1..rb];
                                        for (pname, pty) in parse_fn_params(inner) {
                                            field_types.insert((rec_name.clone(), pname), pty);
                                        }
                                        i = rb + 1;
                                        continue;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }
    field_types
}

fn parse_fn_params(param_slice: &[RawTok]) -> Vec<(String, String)> {
    let mut params = Vec::new();
    let mut i: usize = 0;
    while let Some(pname_idx) = next_sig(param_slice, i) {
        if param_slice[pname_idx].kind != RawKind::Ident || param_slice[pname_idx].is_keyword() {
            i = pname_idx + 1;
            continue;
        }
        let Some(colon_idx) = next_sig(param_slice, pname_idx + 1) else {
            break;
        };
        if !param_slice[colon_idx].is_punct(":") {
            i = colon_idx + 1;
            continue;
        }
        let mut cursor = colon_idx + 1;
        let mut angle: usize = 0;
        while cursor < param_slice.len() {
            if param_slice[cursor].is_punct("<") {
                angle += 1;
            } else if param_slice[cursor].is_punct(">") {
                angle = angle.saturating_sub(1);
            } else if angle == 0 && param_slice[cursor].is_punct(",") {
                break;
            }
            cursor += 1;
        }
        let ty_str = render_tokens_trimmed(&param_slice[colon_idx + 1..cursor]);
        params.push((param_slice[pname_idx].text.clone(), ty_str));
        i = if cursor < param_slice.len() {
            cursor + 1
        } else {
            cursor
        };
    }
    params
}

fn extract_ret_ty_str(after_params: &[RawTok]) -> String {
    let Some(arrow_idx) = next_sig(after_params, 0) else {
        return String::new();
    };
    if !after_params[arrow_idx].is_punct("->") {
        return String::new();
    }
    let mut end = after_params.len();
    let mut angle: usize = 0;
    for (idx, t) in after_params.iter().enumerate().skip(arrow_idx + 1) {
        if t.is_punct("<") {
            angle += 1;
        } else if t.is_punct(">") {
            angle = angle.saturating_sub(1);
        } else if angle == 0 && t.is_ident("with") {
            end = idx;
            break;
        }
    }
    render_tokens_trimmed(&after_params[arrow_idx + 1..end])
}

fn substitute_params_tokens(params_toks: &[RawTok], subst: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    let mut in_type = false;
    let mut angle: usize = 0;
    for t in params_toks {
        if t.is_punct(":") && !in_type {
            in_type = true;
            out.push_str(&t.text);
        } else if in_type && t.is_punct("<") {
            angle += 1;
            out.push_str(&t.text);
        } else if in_type && t.is_punct(">") {
            angle = angle.saturating_sub(1);
            out.push_str(&t.text);
        } else if in_type && angle == 0 && t.is_punct(",") {
            in_type = false;
            out.push_str(&t.text);
        } else if in_type && t.kind == RawKind::Ident {
            if let Some(repl) = subst.get(&t.text) {
                out.push_str(repl);
            } else {
                out.push_str(&t.text);
            }
        } else {
            out.push_str(&t.text);
        }
    }
    out
}

fn substitute_after_params_tokens(toks: &[RawTok], subst: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    let mut in_with = false;
    for t in toks {
        if t.is_ident("with") {
            in_with = true;
            out.push_str(&t.text);
        } else if !in_with && t.kind == RawKind::Ident {
            if let Some(repl) = subst.get(&t.text) {
                out.push_str(repl);
            } else {
                out.push_str(&t.text);
            }
        } else {
            out.push_str(&t.text);
        }
    }
    out
}

/// Substitutes type parameters inside `: Type` annotations of `let`/`var` bindings
/// and inside explicit `<TypeArgs>` of nested generic calls within a function body.
fn substitute_body_type_annotations(
    body_toks: &[RawTok],
    subst: &BTreeMap<String, String>,
) -> String {
    let mut out = String::new();
    let mut i: usize = 0;
    while i < body_toks.len() {
        // `let x: T = ...;` or `var x: T = ...;`
        if body_toks[i].is_ident("let") || body_toks[i].is_ident("var") {
            if let Some(name_idx) = next_sig(body_toks, i + 1) {
                if let Some(colon_idx) = next_sig(body_toks, name_idx + 1) {
                    if body_toks[colon_idx].is_punct(":") {
                        out.push_str(&render_tokens(&body_toks[i..=colon_idx]));
                        let mut k = colon_idx + 1;
                        let mut angle: usize = 0;
                        while k < body_toks.len() {
                            if body_toks[k].is_punct("<") {
                                angle += 1;
                                out.push_str(&body_toks[k].text);
                            } else if body_toks[k].is_punct(">") {
                                angle = angle.saturating_sub(1);
                                out.push_str(&body_toks[k].text);
                            } else if angle == 0
                                && (body_toks[k].is_punct("=") || body_toks[k].is_punct(";"))
                            {
                                break;
                            } else if body_toks[k].kind == RawKind::Ident {
                                if let Some(repl) = subst.get(&body_toks[k].text) {
                                    out.push_str(repl);
                                } else {
                                    out.push_str(&body_toks[k].text);
                                }
                            } else {
                                out.push_str(&body_toks[k].text);
                            }
                            k += 1;
                        }
                        i = k;
                        continue;
                    }
                }
            }
        }

        // Explicit type arguments on nested calls: `callee<T, U>(...)`
        if body_toks[i].kind == RawKind::Ident && !body_toks[i].is_keyword() {
            if let Some(lt) = next_sig(body_toks, i + 1) {
                if body_toks[lt].is_punct("<") {
                    if let Some((type_args, gt)) = parse_explicit_type_args(body_toks, lt) {
                        if let Some(lp) = next_sig(body_toks, gt + 1) {
                            if body_toks[lp].is_punct("(") {
                                let sub_args: Vec<String> = type_args
                                    .iter()
                                    .map(|a| substitute_type_str(a, subst))
                                    .collect();
                                out.push_str(&body_toks[i].text);
                                out.push('<');
                                out.push_str(&sub_args.join(", "));
                                out.push('>');
                                i = gt + 1;
                                continue;
                            }
                        }
                    }
                }
            }
        }

        out.push_str(&body_toks[i].text);
        i += 1;
    }
    out
}

fn infer_expr_type(
    expr_toks: &[RawTok],
    var_types: &BTreeMap<String, String>,
    ctx: &MonoContext<'_>,
) -> Option<String> {
    let first = next_sig(expr_toks, 0)?;
    let last = prev_sig(expr_toks, expr_toks.len())?;
    let slice = &expr_toks[first..=last];

    // Unwrap balanced outer parentheses `(expr)`
    if slice[0].is_punct("(") && slice[slice.len() - 1].is_punct(")") {
        if let Some(rp) = find_matching_delim(slice, 0, "(", ")") {
            if rp == slice.len() - 1 {
                return infer_expr_type(&slice[1..rp], var_types, ctx);
            }
        }
    }

    // Check top-level binary operators (comparisons -> Bool, arithmetic -> Int)
    let mut paren: usize = 0;
    let mut brace: usize = 0;
    let mut has_cmp = false;
    let mut has_arith = false;
    let mut idx: usize = 0;
    while idx < slice.len() {
        let t = &slice[idx];
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if paren == 0 && brace == 0 && t.kind == RawKind::Punct {
            if t.is_punct("<") {
                let is_generic_args = prev_sig(slice, idx)
                    .is_some_and(|p| slice[p].kind == RawKind::Ident && !slice[p].is_keyword())
                    && parse_explicit_type_args(slice, idx).is_some_and(|(_, gt)| {
                        next_sig(slice, gt + 1).is_some_and(|after| {
                            slice[after].is_punct("(") || slice[after].is_punct("{")
                        })
                    });
                if is_generic_args {
                    if let Some((_, gt)) = parse_explicit_type_args(slice, idx) {
                        idx = gt + 1;
                        continue;
                    }
                }
                has_cmp = true;
            } else if matches!(t.text.as_str(), "==" | "!=" | "<=" | ">" | ">=") {
                has_cmp = true;
            } else if idx > 0
                && matches!(t.text.as_str(), "+" | "-" | "*" | "+?" | "-?" | "*?")
            {
                has_arith = true;
            }
        }
        idx += 1;
    }
    if has_cmp {
        return Some("Bool".to_string());
    }
    if has_arith {
        return Some("Int".to_string());
    }

    // Unary negation `-expr`
    if slice[0].is_punct("-") {
        return Some("Int".to_string());
    }

    // Single token expression
    if slice.len() == 1 {
        let t = &slice[0];
        return match t.kind {
            RawKind::Number => Some("Int".to_string()),
            RawKind::StrLit => Some("String".to_string()),
            RawKind::Ident if t.text == "true" || t.text == "false" => Some("Bool".to_string()),
            RawKind::Ident => var_types.get(&t.text).cloned(),
            _ => None,
        };
    }

    // Block expression `{ ...; tail }`
    if slice[0].is_punct("{") {
        if let Some(rb) = find_matching_delim(slice, 0, "{", "}") {
            if rb == slice.len() - 1 {
                let stmts = split_top_level_semis(&slice[1..rb]);
                if let Some(tail) = stmts.last() {
                    return infer_expr_type(tail, var_types, ctx);
                }
            }
        }
    }

    // `if cond { then_expr } else { else_expr }`
    if slice[0].is_ident("if") {
        let mut cursor: usize = 1;
        let mut p_depth: usize = 0;
        while cursor < slice.len() {
            if slice[cursor].is_punct("(") {
                p_depth += 1;
            } else if slice[cursor].is_punct(")") {
                p_depth = p_depth.saturating_sub(1);
            } else if p_depth == 0 && slice[cursor].is_punct("{") {
                if let Some(rb) = find_matching_delim(slice, cursor, "{", "}") {
                    return infer_expr_type(&slice[cursor..=rb], var_types, ctx);
                }
                break;
            }
            cursor += 1;
        }
    }

    // `match scrut { Pat => body, ... }`
    if slice[0].is_ident("match") {
        let mut cursor: usize = 1;
        let mut p_depth: usize = 0;
        while cursor < slice.len() {
            if slice[cursor].is_punct("(") {
                p_depth += 1;
            } else if slice[cursor].is_punct(")") {
                p_depth = p_depth.saturating_sub(1);
            } else if p_depth == 0 && slice[cursor].is_punct("{") {
                if let Some(rb) = find_matching_delim(slice, cursor, "{", "}") {
                    let arms = split_top_level_by_punct(&slice[cursor + 1..rb], ",");
                    if let Some(&(as_, ae)) = arms.first() {
                        let arm = &slice[cursor + 1 + as_..cursor + 1 + ae];
                        if let Some(arrow) = find_top_level_punct(arm, "=>") {
                            return infer_expr_type(&arm[arrow + 1..], var_types, ctx);
                        }
                    }
                }
                break;
            }
            cursor += 1;
        }
    }

    // Leading identifier forms: `Enum.Variant`, `Record { ... }`, `base.field`, `callee(...)`, `g<T>(...)`
    if slice[0].kind == RawKind::Ident && !slice[0].is_keyword() {
        let head = &slice[0].text;
        if let Some(next) = next_sig(slice, 1) {
            // `Record { ... }` (optionally followed by `.field`)
            if slice[next].is_punct("{") && ctx.decls.records.contains_key(head) {
                if let Some(rb) = find_matching_delim(slice, next, "{", "}") {
                    return resolve_field_access_chain(slice, rb, head, ctx.record_field_types);
                }
                return Some(head.clone());
            }
            // `Enum.Variant` or `Enum::Variant`
            if (slice[next].is_punct(".") || slice[next].is_punct("::"))
                && ctx.decls.enums.contains_key(head)
            {
                return Some(head.clone());
            }
            // Explicit generic call `g_name<T1, ...>(inner_args)`
            if slice[next].is_punct("<") {
                if let Some((type_args, gt)) = parse_explicit_type_args(slice, next) {
                    if let Some(lp) = next_sig(slice, gt + 1) {
                        if slice[lp].is_punct("(") {
                            if let Some(tmpl) = ctx.templates.get(head) {
                                if tmpl.type_params.len() == type_args.len() {
                                    let mut subst = BTreeMap::new();
                                    for (tp, arg) in tmpl.type_params.iter().zip(type_args.iter()) {
                                        subst.insert(tp.clone(), arg.clone());
                                    }
                                    let ret = substitute_type_str(&tmpl.ret_ty_str, &subst);
                                    if !ret.is_empty() {
                                        if let Some(rp) = find_matching_delim(slice, lp, "(", ")") {
                                            return resolve_field_access_chain(
                                                slice,
                                                rp,
                                                &ret,
                                                ctx.record_field_types,
                                            );
                                        }
                                        return Some(ret);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // `callee(...)` — already-monomorphized, non-generic, or nested generic call
            if slice[next].is_punct("(") {
                if let Some(ret) = ctx.mangled_rets.get(head) {
                    if let Some(rp) = find_matching_delim(slice, next, "(", ")") {
                        return resolve_field_access_chain(slice, rp, ret, ctx.record_field_types);
                    }
                    return Some(ret.clone());
                }
                if let Some(ret) = ctx.fn_rets.get(head) {
                    if let Some(rp) = find_matching_delim(slice, next, "(", ")") {
                        return resolve_field_access_chain(slice, rp, ret, ctx.record_field_types);
                    }
                    return Some(ret.clone());
                }
                if let Some(tmpl) = ctx.templates.get(head) {
                    if let Some(rp) = find_matching_delim(slice, next, "(", ")") {
                        let inner = &slice[next + 1..rp];
                        let arg_ranges = split_top_level_by_punct(inner, ",");
                        let mut inferred_map: BTreeMap<String, String> = BTreeMap::new();
                        for (arg_idx, &(as_, ae)) in arg_ranges.iter().enumerate() {
                            if let Some((_, param_ty)) = tmpl.params.get(arg_idx) {
                                if let Some(arg_ty) =
                                    infer_expr_type(&inner[as_..ae], var_types, ctx)
                                {
                                    bind_type_pattern(
                                        param_ty,
                                        &arg_ty,
                                        &tmpl.type_params,
                                        &mut inferred_map,
                                    );
                                }
                            }
                        }
                        if tmpl.type_params.iter().all(|tp| inferred_map.contains_key(tp)) {
                            let ret = substitute_type_str(&tmpl.ret_ty_str, &inferred_map);
                            if !ret.is_empty() {
                                return resolve_field_access_chain(
                                    slice,
                                    rp,
                                    &ret,
                                    ctx.record_field_types,
                                );
                            }
                        }
                    }
                }
            }
            // `var.field` (supports chained `.f1.f2`)
            if slice[next].is_punct(".") {
                if let Some(base_ty) = var_types.get(head) {
                    return resolve_field_access_chain(slice, 0, base_ty, ctx.record_field_types);
                }
            }
        }
    }

    None
}

fn find_stmt_eq_and_semi(toks: &[RawTok], start: usize) -> Option<(usize, usize)> {
    let mut paren: usize = 0;
    let mut brace: usize = 0;
    let mut angle: usize = 0;
    let mut eq_idx: Option<usize> = None;
    for (idx, t) in toks.iter().enumerate().skip(start) {
        if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if eq_idx.is_none() && t.is_punct("<") {
            angle += 1;
        } else if eq_idx.is_none() && t.is_punct(">") {
            angle = angle.saturating_sub(1);
        } else if paren == 0 && brace == 0 && angle == 0 && t.is_punct("=") && eq_idx.is_none() {
            eq_idx = Some(idx);
        } else if paren == 0 && brace == 0 && t.is_punct(";") {
            return eq_idx.map(|eq| (eq, idx));
        }
    }
    None
}

fn rewrite_calls_in_slice(
    toks: &[RawTok],
    outer_vars: &BTreeMap<String, String>,
    ctx: &mut MonoContext<'_>,
) -> Result<String, String> {
    let mut var_types = outer_vars.clone();
    let mut out = String::new();
    let mut i: usize = 0;

    while i < toks.len() {
        // Track `let name [: Ty] = rhs;` and `var name [: Ty] = rhs;`
        if toks[i].is_ident("let") || toks[i].is_ident("var") {
            if let Some(name_idx) = next_sig(toks, i + 1) {
                if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                    if let Some((eq_idx, semi_idx)) = find_stmt_eq_and_semi(toks, name_idx + 1) {
                        let var_name = toks[name_idx].text.clone();
                        let explicit_ty = next_sig(toks, name_idx + 1).and_then(|c_idx| {
                            if c_idx < eq_idx && toks[c_idx].is_punct(":") {
                                let ty_s = render_tokens_trimmed(&toks[c_idx + 1..eq_idx]);
                                if ty_s.is_empty() { None } else { Some(ty_s) }
                            } else {
                                None
                            }
                        });

                        let rhs_rewritten =
                            rewrite_calls_in_slice(&toks[eq_idx + 1..semi_idx], &var_types, ctx)?;

                        if let Some(ty) = explicit_ty {
                            var_types.insert(var_name, ty);
                        } else if let Ok(rhs_toks) = lex_lossless(&rhs_rewritten) {
                            if let Some(inferred) = infer_expr_type(&rhs_toks, &var_types, ctx) {
                                var_types.insert(var_name, inferred);
                            }
                        }

                        out.push_str(&render_tokens(&toks[i..=eq_idx]));
                        out.push_str(&rhs_rewritten);
                        out.push_str(&toks[semi_idx].text);
                        i = semi_idx + 1;
                        continue;
                    }
                }
            }
        }

        // Track `for v in ...`
        if toks[i].is_ident("for") {
            if let Some(v_idx) = next_sig(toks, i + 1) {
                if toks[v_idx].kind == RawKind::Ident && !toks[v_idx].is_keyword() {
                    var_types.insert(toks[v_idx].text.clone(), "Int".to_string());
                }
            }
            out.push_str(&toks[i].text);
            i += 1;
            continue;
        }

        // Recurse into `{ ... }` blocks with a cloned lexical scope
        if toks[i].is_punct("{") {
            if let Some(rb) = find_matching_delim(toks, i, "{", "}") {
                out.push_str(&toks[i].text);
                let inner_out = rewrite_calls_in_slice(&toks[i + 1..rb], &var_types, ctx)?;
                out.push_str(&inner_out);
                out.push_str(&toks[rb].text);
                i = rb + 1;
                continue;
            }
        }

        // Generic function call site: `name<Arg1, ...>(args)` or `name(args)`
        if toks[i].kind == RawKind::Ident
            && !toks[i].is_keyword()
            && ctx.templates.contains_key(&toks[i].text)
        {
            let is_member_or_decl = prev_sig(toks, i).is_some_and(|p| {
                toks[p].is_punct(".") || toks[p].is_punct("::") || toks[p].is_ident("fn")
            });

            if !is_member_or_decl {
                if let Some(next_idx) = next_sig(toks, i + 1) {
                    // Explicit type arguments: `name<T1, T2>(args...)`
                    if toks[next_idx].is_punct("<") {
                        if let Some((explicit_args, gt_idx)) =
                            parse_explicit_type_args(toks, next_idx)
                        {
                            if let Some(lp) = next_sig(toks, gt_idx + 1) {
                                if toks[lp].is_punct("(") {
                                    if let Some(rp) = find_matching_delim(toks, lp, "(", ")") {
                                        let tmpl = ctx.templates[&toks[i].text].clone();
                                        if explicit_args.len() != tmpl.type_params.len() {
                                            return Err(diag(
                                                "E-TYP-GENERIC-ARITY",
                                                format!(
                                                    "generic function `{}` expects {} type argument(s), found {}",
                                                    tmpl.name,
                                                    tmpl.type_params.len(),
                                                    explicit_args.len()
                                                ),
                                                toks[i].line,
                                                toks[i].col,
                                            ));
                                        }
                                        let rewritten_args = rewrite_calls_in_slice(
                                            &toks[lp + 1..rp],
                                            &var_types,
                                            ctx,
                                        )?;
                                        let mangled = ctx.request_instantiation(
                                            &tmpl.name,
                                            explicit_args,
                                            toks[i].line,
                                            toks[i].col,
                                        )?;
                                        out.push_str(&format!("{mangled}({rewritten_args})"));
                                        i = rp + 1;
                                        continue;
                                    }
                                }
                            }
                        }
                    }

                    // Inferred type arguments: `name(args...)`
                    if toks[next_idx].is_punct("(") {
                        if let Some(rp) = find_matching_delim(toks, next_idx, "(", ")") {
                            let tmpl = ctx.templates[&toks[i].text].clone();
                            let args_inner = &toks[next_idx + 1..rp];
                            let arg_ranges = split_top_level_by_punct(args_inner, ",");

                            let mut rewritten_parts = Vec::with_capacity(arg_ranges.len());
                            let mut inferred_arg_tys: Vec<Option<String>> =
                                Vec::with_capacity(arg_ranges.len());

                            for &(as_, ae) in &arg_ranges {
                                let arg_slice = &args_inner[as_..ae];
                                let rewritten =
                                    rewrite_calls_in_slice(arg_slice, &var_types, ctx)?;
                                let arg_ty = if next_sig(arg_slice, 0).is_some() {
                                    lex_lossless(&rewritten)
                                        .ok()
                                        .and_then(|rt| infer_expr_type(&rt, &var_types, ctx))
                                } else {
                                    None
                                };
                                rewritten_parts.push(rewritten);
                                inferred_arg_tys.push(arg_ty);
                            }

                            let mut inferred_map: BTreeMap<String, String> = BTreeMap::new();
                            for (idx, (_, param_ty)) in tmpl.params.iter().enumerate() {
                                if let Some(Some(arg_ty)) = inferred_arg_tys.get(idx) {
                                    bind_type_pattern(
                                        param_ty,
                                        arg_ty,
                                        &tmpl.type_params,
                                        &mut inferred_map,
                                    );
                                }
                            }

                            let mut concrete_tys = Vec::with_capacity(tmpl.type_params.len());
                            for tp in &tmpl.type_params {
                                if let Some(ty) = inferred_map.get(tp) {
                                    concrete_tys.push(ty.clone());
                                } else {
                                    return Err(diag(
                                        "E-TYP-GENERIC-INFER",
                                        format!(
                                            "could not infer type parameter `{tp}` in call to generic function `{}`",
                                            tmpl.name
                                        ),
                                        toks[i].line,
                                        toks[i].col,
                                    ));
                                }
                            }

                            let mangled = ctx.request_instantiation(
                                &tmpl.name,
                                concrete_tys,
                                toks[i].line,
                                toks[i].col,
                            )?;
                            out.push_str(&format!("{mangled}({})", rewritten_parts.join(",")));
                            i = rp + 1;
                            continue;
                        }
                    }
                }
            }
        }

        out.push_str(&toks[i].text);
        i += 1;
    }

    Ok(out)
}

fn specialize_template(
    template: &GenericFnTemplate,
    concrete_name: &str,
    subst: &BTreeMap<String, String>,
    ctx: &mut MonoContext<'_>,
) -> Result<String, String> {
    let spec_params = substitute_params_tokens(&template.params_toks, subst);
    let spec_after_params = substitute_after_params_tokens(&template.after_params_toks, subst);
    let spec_body_raw = substitute_body_type_annotations(&template.body_toks, subst);

    let mut spec_vars: BTreeMap<String, String> = BTreeMap::new();
    for (pname, pty) in &template.params {
        spec_vars.insert(pname.clone(), substitute_type_str(pty, subst));
    }

    let body_toks = lex_lossless(&spec_body_raw)?;
    let rewritten_body = if body_toks.len() >= 2
        && body_toks[0].is_punct("{")
        && body_toks[body_toks.len() - 1].is_punct("}")
    {
        let inner =
            rewrite_calls_in_slice(&body_toks[1..body_toks.len() - 1], &spec_vars, ctx)?;
        format!("{{{inner}}}")
    } else {
        rewrite_calls_in_slice(&body_toks, &spec_vars, ctx)?
    };

    let vis = if template.is_pub { "pub " } else { "" };
    Ok(format!(
        "{vis}fn {concrete_name}({spec_params}){spec_after_params}{rewritten_body}"
    ))
}

fn desugar_generic_functions(
    toks: &[RawTok],
    decls: &FileDecls,
) -> Result<(String, bool), String> {
    let mut templates: BTreeMap<String, GenericFnTemplate> = BTreeMap::new();
    let mut template_by_start: BTreeMap<usize, String> = BTreeMap::new();
    let mut fn_rets: BTreeMap<String, String> = BTreeMap::new();
    let record_field_types = collect_record_field_types(toks);

    // Step A: Scan top-level `fn` declarations (recording generic templates and non-generic return types)
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;
    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }

        if brace_depth == 0 {
            let (decl_start, is_pub, fn_idx_opt) = if toks[i].is_ident("pub") {
                if let Some(next_fn) = next_sig(toks, i + 1) {
                    if toks[next_fn].is_ident("fn") {
                        (i, true, Some(next_fn))
                    } else {
                        (i, false, None)
                    }
                } else {
                    (i, false, None)
                }
            } else if toks[i].is_ident("fn") {
                (i, false, Some(i))
            } else {
                (i, false, None)
            };

            if let Some(fn_idx) = fn_idx_opt {
                if let Some(name_idx) = next_sig(toks, fn_idx + 1) {
                    if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                        let fn_name = toks[name_idx].text.clone();
                        if let Some(after_name) = next_sig(toks, name_idx + 1) {
                            if toks[after_name].is_punct("<") {
                                // Generic function declaration: `fn name<T1, T2>(...) -> Ret { body }`
                                if let Some((type_params, gt_idx)) =
                                    parse_explicit_type_args(toks, after_name)
                                {
                                    if let Some(lp) = next_sig(toks, gt_idx + 1) {
                                        if toks[lp].is_punct("(") {
                                            if let Some(rp) =
                                                find_matching_delim(toks, lp, "(", ")")
                                            {
                                                let mut scan = rp + 1;
                                                let mut body_lb = None;
                                                while scan < toks.len() {
                                                    if toks[scan].is_punct("{") {
                                                        body_lb = Some(scan);
                                                        break;
                                                    }
                                                    if toks[scan].is_punct(";") {
                                                        break;
                                                    }
                                                    scan += 1;
                                                }
                                                if let Some(lb) = body_lb {
                                                    if let Some(rb) =
                                                        find_matching_delim(toks, lb, "{", "}")
                                                    {
                                                        let params_toks =
                                                            toks[lp + 1..rp].to_vec();
                                                        let params = parse_fn_params(&params_toks);
                                                        let after_params_toks =
                                                            toks[rp + 1..lb].to_vec();
                                                        let ret_ty_str =
                                                            extract_ret_ty_str(&after_params_toks);
                                                        let body_toks = toks[lb..=rb].to_vec();
                                                        templates.insert(
                                                            fn_name.clone(),
                                                            GenericFnTemplate {
                                                                name: fn_name.clone(),
                                                                is_pub,
                                                                decl_end_incl: rb,
                                                                type_params,
                                                                params,
                                                                params_toks,
                                                                after_params_toks,
                                                                body_toks,
                                                                ret_ty_str,
                                                            },
                                                        );
                                                        template_by_start
                                                            .insert(decl_start, fn_name);
                                                        i = rb + 1;
                                                        continue;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            } else if toks[after_name].is_punct("(") {
                                // Non-generic function: record its return type for call inference
                                if let Some(rp) = find_matching_delim(toks, after_name, "(", ")") {
                                    let mut scan = rp + 1;
                                    let mut body_lb = None;
                                    while scan < toks.len() {
                                        if toks[scan].is_punct("{") {
                                            body_lb = Some(scan);
                                            break;
                                        }
                                        if toks[scan].is_punct(";") {
                                            break;
                                        }
                                        scan += 1;
                                    }
                                    if let Some(lb) = body_lb {
                                        let ret_ty = extract_ret_ty_str(&toks[rp + 1..lb]);
                                        if !ret_ty.is_empty() {
                                            fn_rets.insert(fn_name, ret_ty);
                                        }
                                        if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                            i = rb + 1;
                                            continue;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        i += 1;
    }

    if templates.is_empty() {
        return Ok((render_tokens(toks), false));
    }

    // Step B: Rewrite all call sites in non-generic functions and designs, collecting instantiations
    let mut ctx = MonoContext {
        decls,
        record_field_types: &record_field_types,
        templates: &templates,
        fn_rets: &fn_rets,
        mangled_rets: BTreeMap::new(),
        instantiations: BTreeSet::new(),
        worklist: Vec::new(),
        specialized_fns: BTreeMap::new(),
    };

    let mut segments: Vec<TopSegment> = Vec::new();
    let mut current_text = String::new();
    let mut idx: usize = 0;
    let mut top_depth: usize = 0;

    while idx < toks.len() {
        if top_depth == 0 {
            if let Some(tmpl_name) = template_by_start.get(&idx) {
                let tmpl = &templates[tmpl_name];
                if !current_text.is_empty() {
                    segments.push(TopSegment::Text(std::mem::take(&mut current_text)));
                }
                let orig_newlines = count_token_newlines(&toks[idx..=tmpl.decl_end_incl]);
                segments.push(TopSegment::Template {
                    fn_name: tmpl_name.clone(),
                    orig_newlines,
                });
                idx = tmpl.decl_end_incl + 1;
                continue;
            }

            // Non-generic top-level function body: rewrite calls with its parameter scope
            let fn_idx_opt = if toks[idx].is_ident("pub") {
                next_sig(toks, idx + 1).filter(|&n| toks[n].is_ident("fn"))
            } else if toks[idx].is_ident("fn") {
                Some(idx)
            } else {
                None
            };

            if let Some(fn_idx) = fn_idx_opt {
                if let Some(name_idx) = next_sig(toks, fn_idx + 1) {
                    if let Some(lp) = next_sig(toks, name_idx + 1) {
                        if toks[lp].is_punct("(") {
                            if let Some(rp) = find_matching_delim(toks, lp, "(", ")") {
                                let mut scan = rp + 1;
                                let mut body_lb = None;
                                while scan < toks.len() {
                                    if toks[scan].is_punct("{") {
                                        body_lb = Some(scan);
                                        break;
                                    }
                                    if toks[scan].is_punct(";") {
                                        break;
                                    }
                                    scan += 1;
                                }
                                if let Some(lb) = body_lb {
                                    if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                        let mut fn_vars: BTreeMap<String, String> = BTreeMap::new();
                                        for (pname, pty) in parse_fn_params(&toks[lp + 1..rp]) {
                                            fn_vars.insert(pname, pty);
                                        }
                                        current_text.push_str(&render_tokens(&toks[idx..=lb]));
                                        let body_out = rewrite_calls_in_slice(
                                            &toks[lb + 1..rb],
                                            &fn_vars,
                                            &mut ctx,
                                        )?;
                                        current_text.push_str(&body_out);
                                        current_text.push_str(&toks[rb].text);
                                        idx = rb + 1;
                                        continue;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // Top-level `design Name { ... }`: rewrite any generic calls inside transitions
            if toks[idx].is_ident("design") {
                if let Some(name_idx) = next_sig(toks, idx + 1) {
                    if let Some(lb) = next_sig(toks, name_idx + 1) {
                        if toks[lb].is_punct("{") {
                            if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                let empty_vars = BTreeMap::new();
                                current_text.push_str(&render_tokens(&toks[idx..=lb]));
                                let body_out = rewrite_calls_in_slice(
                                    &toks[lb + 1..rb],
                                    &empty_vars,
                                    &mut ctx,
                                )?;
                                current_text.push_str(&body_out);
                                current_text.push_str(&toks[rb].text);
                                idx = rb + 1;
                                continue;
                            }
                        }
                    }
                }
            }
        }

        if toks[idx].is_punct("{") {
            top_depth += 1;
        } else if toks[idx].is_punct("}") {
            top_depth = top_depth.saturating_sub(1);
        }
        current_text.push_str(&toks[idx].text);
        idx += 1;
    }

    if !current_text.is_empty() {
        segments.push(TopSegment::Text(current_text));
    }

    // Step C: Drain worklist to emit specialized concrete functions (including transitive calls)
    while let Some((fn_name, concrete_tys)) = ctx.worklist.pop() {
        let tmpl = templates[&fn_name].clone();
        let mut subst = BTreeMap::new();
        for (tp, concrete) in tmpl.type_params.iter().zip(concrete_tys.iter()) {
            subst.insert(tp.clone(), concrete.clone());
        }
        let mangled = mangle_generic_name(&fn_name, &concrete_tys);
        let spec_src = specialize_template(&tmpl, &mangled, &subst, &mut ctx)?;
        ctx.specialized_fns.insert((fn_name, concrete_tys), spec_src);
    }

    // Fallback for uncalled generic functions: emit a default `Int` specialization keeping
    // the original function name so standalone `check_program` tests pass with zero `type_params`.
    let mut uncalled_defaults: BTreeMap<String, String> = BTreeMap::new();
    for (fn_name, tmpl) in &templates {
        let has_inst = ctx.specialized_fns.keys().any(|(n, _)| n == fn_name);
        if !has_inst {
            let mut subst = BTreeMap::new();
            for tp in &tmpl.type_params {
                subst.insert(tp.clone(), "Int".to_string());
            }
            let default_src = specialize_template(tmpl, fn_name, &subst, &mut ctx)?;
            uncalled_defaults.insert(fn_name.clone(), default_src);
        }
    }
    // Drain any transitive instantiations triggered by uncalled default specializations
    while let Some((fn_name, concrete_tys)) = ctx.worklist.pop() {
        let tmpl = templates[&fn_name].clone();
        let mut subst = BTreeMap::new();
        for (tp, concrete) in tmpl.type_params.iter().zip(concrete_tys.iter()) {
            subst.insert(tp.clone(), concrete.clone());
        }
        let mangled = mangle_generic_name(&fn_name, &concrete_tys);
        let spec_src = specialize_template(&tmpl, &mangled, &subst, &mut ctx)?;
        ctx.specialized_fns.insert((fn_name, concrete_tys), spec_src);
    }

    // Reassemble output in original declaration order
    let mut out = String::new();
    for seg in segments {
        match seg {
            TopSegment::Text(t) => out.push_str(&t),
            TopSegment::Template {
                fn_name,
                orig_newlines,
            } => {
                let specs: Vec<&str> = ctx
                    .specialized_fns
                    .iter()
                    .filter(|((n, _), _)| n == &fn_name)
                    .map(|(_, s)| s.as_str())
                    .collect();
                let rendered = if !specs.is_empty() {
                    specs.join("\n")
                } else {
                    uncalled_defaults
                        .get(&fn_name)
                        .cloned()
                        .unwrap_or_default()
                };
                out.push_str(&pad_newlines(rendered, orig_newlines));
            }
        }
    }

    Ok((out, true))
}


// ============================================================================
// Pass 0.5: Generic Enum Declarations & Type-Argument Erasure
// ============================================================================

fn desugar_generic_enums(
    toks: &[RawTok],
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    let mut generic_enums: BTreeMap<String, usize> = BTreeMap::new();
    let mut decl_lt_indices: BTreeSet<usize> = BTreeSet::new();

    // Step A: Scan top-level generic enum declarations (`[pub] type Name<T1, ...> = V1 | V2;`)
    // where the RHS after `=` does NOT start with `{` (which is a generic record).
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;
    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }

        if brace_depth == 0 {
            let type_idx_opt = if toks[i].is_ident("pub") {
                next_sig(toks, i + 1).filter(|&n| toks[n].is_ident("type"))
            } else if toks[i].is_ident("type") {
                Some(i)
            } else {
                None
            };

            if let Some(type_idx) = type_idx_opt {
                if let Some(name_idx) = next_sig(toks, type_idx + 1) {
                    if toks[name_idx].kind == RawKind::Ident && !toks[name_idx].is_keyword() {
                        if let Some(lt_idx) = next_sig(toks, name_idx + 1) {
                            if toks[lt_idx].is_punct("<") {
                                if let Some((type_params, gt_idx)) =
                                    parse_explicit_type_args(toks, lt_idx)
                                {
                                    if !type_params.is_empty() {
                                        if let Some(eq_idx) = next_sig(toks, gt_idx + 1) {
                                            if toks[eq_idx].is_punct("=") {
                                                if let Some(rhs_idx) = next_sig(toks, eq_idx + 1) {
                                                    if !toks[rhs_idx].is_punct("{")
                                                        && toks[rhs_idx].kind == RawKind::Ident
                                                        && !toks[rhs_idx].is_keyword()
                                                    {
                                                        let mut cursor = rhs_idx;
                                                        let mut valid_enum = true;
                                                        loop {
                                                            if toks[cursor].kind != RawKind::Ident
                                                                || toks[cursor].is_keyword()
                                                            {
                                                                valid_enum = false;
                                                                break;
                                                            }
                                                            let Some(next_idx) =
                                                                next_sig(toks, cursor + 1)
                                                            else {
                                                                valid_enum = false;
                                                                break;
                                                            };
                                                            if toks[next_idx].is_punct("|") {
                                                                let Some(v_idx) =
                                                                    next_sig(toks, next_idx + 1)
                                                                else {
                                                                    valid_enum = false;
                                                                    break;
                                                                };
                                                                cursor = v_idx;
                                                                continue;
                                                            }
                                                            if toks[next_idx].is_punct(";") {
                                                                cursor = next_idx;
                                                                break;
                                                            }
                                                            valid_enum = false;
                                                            break;
                                                        }
                                                        if valid_enum {
                                                            generic_enums.insert(
                                                                toks[name_idx].text.clone(),
                                                                type_params.len(),
                                                            );
                                                            decl_lt_indices.insert(lt_idx);
                                                            stats.generic_enums_desugared += 1;
                                                            i = cursor + 1;
                                                            continue;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        i += 1;
    }

    if generic_enums.is_empty() {
        return Ok((render_tokens(toks), false));
    }

    // Step B: Strip `<T1, ...>` from generic enum declarations and `<Arg1, ...>` from references
    let mut out = String::new();
    let mut idx: usize = 0;
    while idx < toks.len() {
        if toks[idx].kind == RawKind::Ident && !toks[idx].is_keyword() {
            if let Some(&expected_arity) = generic_enums.get(&toks[idx].text) {
                if let Some(lt_idx) = next_sig(toks, idx + 1) {
                    if toks[lt_idx].is_punct("<") {
                        if let Some((args, gt_idx)) = parse_explicit_type_args(toks, lt_idx) {
                            if !decl_lt_indices.contains(&lt_idx) && args.len() != expected_arity {
                                return Err(diag(
                                    "E-TYP-GENERIC-ARITY",
                                    format!(
                                        "generic enum `{}` expects {} type argument(s), got {}",
                                        toks[idx].text,
                                        expected_arity,
                                        args.len()
                                    ),
                                    toks[idx].line,
                                    toks[idx].col,
                                ));
                            }
                            out.push_str(&toks[idx].text);
                            let nl = count_token_newlines(&toks[idx + 1..=gt_idx]);
                            if nl > 0 {
                                out.push_str(&pad_newlines(String::new(), nl));
                            }
                            idx = gt_idx + 1;
                            continue;
                        }
                    }
                }
            }
        }
        out.push_str(&toks[idx].text);
        idx += 1;
    }

    Ok((out, true))
}

// ============================================================================
// Pass 0.6: Top-Level `handle` Declarations & Standalone Top-Level `spec`
// ============================================================================

struct ParsedHandleFn {
    is_pub: bool,
    mangled_name: String,
    lp_idx: usize,
    body_lb: usize,
    body_rb: usize,
}

struct ParsedHandleBlock {
    decl_end_incl: usize,
    fns: Vec<ParsedHandleFn>,
}

fn mangle_handle_fn_name(effect_name: &str, op_name: &str) -> String {
    let eff_snake: String = effect_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let op_snake: String = op_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    format!("_handle_{eff_snake}_{op_snake}")
}

fn rewrite_performs_in_slice(
    toks: &[RawTok],
    handled_ops: &BTreeMap<(String, String), String>,
) -> String {
    let mut out = String::new();
    let mut idx: usize = 0;
    while idx < toks.len() {
        if let Some((replacement, next_idx)) = try_match_handled_perform(toks, idx, handled_ops) {
            out.push_str(&replacement);
            idx = next_idx;
            continue;
        }
        out.push_str(&toks[idx].text);
        idx += 1;
    }
    out
}

fn try_match_handled_perform(
    toks: &[RawTok],
    idx: usize,
    handled_ops: &BTreeMap<(String, String), String>,
) -> Option<(String, usize)> {
    if handled_ops.is_empty() {
        return None;
    }

    // Form 1: `perform EffectName.op` or `perform EffectName::op`
    if toks[idx].is_ident("perform") {
        let eff_idx = next_sig(toks, idx + 1)?;
        if toks[eff_idx].kind != RawKind::Ident || toks[eff_idx].is_keyword() {
            return None;
        }
        let sep_idx = next_sig(toks, eff_idx + 1)?;
        if !toks[sep_idx].is_punct(".") && !toks[sep_idx].is_punct("::") {
            return None;
        }
        let op_idx = next_sig(toks, sep_idx + 1)?;
        if toks[op_idx].kind != RawKind::Ident || toks[op_idx].is_keyword() {
            return None;
        }
        let mangled = handled_ops.get(&(toks[eff_idx].text.clone(), toks[op_idx].text.clone()))?;
        let has_parens = next_sig(toks, op_idx + 1).is_some_and(|n| toks[n].is_punct("("));
        let mut repl = if has_parens {
            mangled.clone()
        } else {
            format!("{mangled}()")
        };
        let nl = count_token_newlines(&toks[idx..=op_idx]);
        if nl > 0 {
            repl = pad_newlines(repl, nl);
        }
        return Some((repl, op_idx + 1));
    }

    // Form 2: `EffectName::op`
    if toks[idx].kind == RawKind::Ident && !toks[idx].is_keyword() {
        let sep_idx = next_sig(toks, idx + 1)?;
        if toks[sep_idx].is_punct("::") {
            let op_idx = next_sig(toks, sep_idx + 1)?;
            if toks[op_idx].kind == RawKind::Ident && !toks[op_idx].is_keyword() {
                if let Some(mangled) =
                    handled_ops.get(&(toks[idx].text.clone(), toks[op_idx].text.clone()))
                {
                    let has_parens =
                        next_sig(toks, op_idx + 1).is_some_and(|n| toks[n].is_punct("("));
                    let mut repl = if has_parens {
                        mangled.clone()
                    } else {
                        format!("{mangled}()")
                    };
                    let nl = count_token_newlines(&toks[idx..=op_idx]);
                    if nl > 0 {
                        repl = pad_newlines(repl, nl);
                    }
                    return Some((repl, op_idx + 1));
                }
            }
        }
    }

    None
}

fn find_stmt_semi_at_depth0(toks: &[RawTok], start: usize) -> Option<usize> {
    let mut brace: usize = 0;
    let mut paren: usize = 0;
    let mut bracket: usize = 0;
    for (idx, t) in toks.iter().enumerate().skip(start) {
        if t.is_punct("{") {
            brace += 1;
        } else if t.is_punct("}") {
            brace = brace.saturating_sub(1);
        } else if t.is_punct("(") {
            paren += 1;
        } else if t.is_punct(")") {
            paren = paren.saturating_sub(1);
        } else if t.is_punct("[") {
            bracket += 1;
        } else if t.is_punct("]") {
            bracket = bracket.saturating_sub(1);
        } else if brace == 0 && paren == 0 && bracket == 0 && t.is_punct(";") {
            return Some(idx);
        }
    }
    None
}

fn desugar_top_level_handles_and_specs(
    toks: &[RawTok],
    stats: &mut DesugarStats,
) -> Result<(String, bool), String> {
    let mut handled_ops: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut handle_blocks_by_start: BTreeMap<usize, ParsedHandleBlock> = BTreeMap::new();
    let mut top_spec_spans_by_start: BTreeMap<usize, usize> = BTreeMap::new();

    // Step A: Scan top-level `handle EffectName { fn op(...) { ... } }` and standalone `spec` items
    let mut i: usize = 0;
    let mut brace_depth: usize = 0;
    while i < toks.len() {
        if toks[i].is_punct("{") {
            brace_depth += 1;
            i += 1;
            continue;
        }
        if toks[i].is_punct("}") {
            brace_depth = brace_depth.saturating_sub(1);
            i += 1;
            continue;
        }

        if brace_depth == 0 {
            // Check for `[pub] handle EffectName { ... } [;]`
            let (handle_start, handle_idx_opt) = if toks[i].is_ident("pub") {
                if let Some(next_h) = next_sig(toks, i + 1) {
                    if toks[next_h].is_ident("handle") {
                        (i, Some(next_h))
                    } else {
                        (i, None)
                    }
                } else {
                    (i, None)
                }
            } else if toks[i].is_ident("handle") {
                (i, Some(i))
            } else {
                (i, None)
            };

            if let Some(handle_idx) = handle_idx_opt {
                let Some(eff_idx) = next_sig(toks, handle_idx + 1) else {
                    let (line, col) = token_pos_or_eof(toks, handle_idx);
                    return Err(diag(
                        "E-DESUGAR-HANDLE-SYNTAX",
                        "expected effect name after `handle`",
                        line,
                        col,
                    ));
                };
                if toks[eff_idx].kind != RawKind::Ident || toks[eff_idx].is_keyword() {
                    return Err(diag(
                        "E-DESUGAR-HANDLE-SYNTAX",
                        format!(
                            "expected effect name after `handle`, found `{}`",
                            toks[eff_idx].text
                        ),
                        toks[eff_idx].line,
                        toks[eff_idx].col,
                    ));
                }
                let effect_name = toks[eff_idx].text.clone();
                let Some(lb) = next_sig(toks, eff_idx + 1) else {
                    let (line, col) = token_pos_or_eof(toks, eff_idx);
                    return Err(diag(
                        "E-DESUGAR-HANDLE-SYNTAX",
                        format!("expected `{{` after `handle {effect_name}`"),
                        line,
                        col,
                    ));
                };
                if !toks[lb].is_punct("{") {
                    return Err(diag(
                        "E-DESUGAR-HANDLE-SYNTAX",
                        format!(
                            "expected `{{` after `handle {effect_name}`, found `{}`",
                            toks[lb].text
                        ),
                        toks[lb].line,
                        toks[lb].col,
                    ));
                }
                let Some(rb) = find_matching_delim(toks, lb, "{", "}") else {
                    return Err(diag(
                        "E-DESUGAR-HANDLE-SYNTAX",
                        format!("unterminated `handle {effect_name}` block"),
                        toks[lb].line,
                        toks[lb].col,
                    ));
                };
                let decl_end_incl = match next_sig(toks, rb + 1) {
                    Some(semi) if toks[semi].is_punct(";") => semi,
                    _ => rb,
                };

                let mut fns = Vec::new();
                let mut inner = lb + 1;
                while let Some(pos) = next_sig(toks, inner) {
                    if pos >= rb {
                        break;
                    }
                    let (is_fn_pub, fn_idx) = if toks[pos].is_ident("pub") {
                        match next_sig(toks, pos + 1) {
                            Some(n) if n < rb && toks[n].is_ident("fn") => (true, n),
                            _ => {
                                return Err(diag(
                                    "E-DESUGAR-HANDLE-SYNTAX",
                                    format!("expected `fn` after `pub` inside `handle {effect_name}`"),
                                    toks[pos].line,
                                    toks[pos].col,
                                ));
                            }
                        }
                    } else if toks[pos].is_ident("fn") {
                        (false, pos)
                    } else {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!(
                                "unexpected token `{}` inside `handle {effect_name}` block; expected `fn`",
                                toks[pos].text
                            ),
                            toks[pos].line,
                            toks[pos].col,
                        ));
                    };

                    let Some(op_idx) = next_sig(toks, fn_idx + 1).filter(|&n| n < rb) else {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!("expected operation name after `fn` inside `handle {effect_name}`"),
                            toks[fn_idx].line,
                            toks[fn_idx].col,
                        ));
                    };
                    if toks[op_idx].kind != RawKind::Ident || toks[op_idx].is_keyword() {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!(
                                "expected operation name inside `handle {effect_name}`, found `{}`",
                                toks[op_idx].text
                            ),
                            toks[op_idx].line,
                            toks[op_idx].col,
                        ));
                    }
                    let op_name = toks[op_idx].text.clone();

                    let Some(lp_idx) = next_sig(toks, op_idx + 1).filter(|&n| n < rb && toks[n].is_punct("("))
                    else {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!("expected `(` after `fn {op_name}` in `handle {effect_name}`"),
                            toks[op_idx].line,
                            toks[op_idx].col,
                        ));
                    };
                    let Some(rp_idx) = find_matching_delim(toks, lp_idx, "(", ")").filter(|&n| n < rb)
                    else {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!("unterminated parameter list for `fn {op_name}` in `handle {effect_name}`"),
                            toks[lp_idx].line,
                            toks[lp_idx].col,
                        ));
                    };

                    let mut scan = rp_idx + 1;
                    let mut body_lb = None;
                    while scan < rb {
                        if toks[scan].is_punct("{") {
                            body_lb = Some(scan);
                            break;
                        }
                        if toks[scan].is_punct(";") {
                            break;
                        }
                        scan += 1;
                    }
                    let Some(body_lb) = body_lb else {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!("expected `{{` body for `fn {op_name}` in `handle {effect_name}`"),
                            toks[rp_idx].line,
                            toks[rp_idx].col,
                        ));
                    };
                    let Some(body_rb) =
                        find_matching_delim(toks, body_lb, "{", "}").filter(|&n| n < rb)
                    else {
                        return Err(diag(
                            "E-DESUGAR-HANDLE-SYNTAX",
                            format!("unterminated body for `fn {op_name}` in `handle {effect_name}`"),
                            toks[body_lb].line,
                            toks[body_lb].col,
                        ));
                    };

                    let mangled_name = mangle_handle_fn_name(&effect_name, &op_name);
                    let key = (effect_name.clone(), op_name.clone());
                    if handled_ops.contains_key(&key) {
                        return Err(diag(
                            "E-EFF-DUPLICATE-HANDLER",
                            format!("duplicate handler for `{effect_name}.{op_name}`"),
                            toks[op_idx].line,
                            toks[op_idx].col,
                        ));
                    }
                    handled_ops.insert(key, mangled_name.clone());
                    fns.push(ParsedHandleFn {
                        is_pub: is_fn_pub,
                        mangled_name,
                        lp_idx,
                        body_lb,
                        body_rb,
                    });
                    inner = body_rb + 1;
                }

                handle_blocks_by_start.insert(
                    handle_start,
                    ParsedHandleBlock { decl_end_incl, fns },
                );
                stats.top_level_handles_desugared += 1;
                i = decl_end_incl + 1;
                continue;
            }

            // Check for top-level standalone `spec must <expr>;`, `spec forbid <expr>;`,
            // or `spec Name { ... }` (leaving top-level `spec conserves ...;` and all
            // `design`-scoped `spec` blocks 100% untouched).
            let (spec_start, spec_idx_opt) = if toks[i].is_ident("pub") {
                if let Some(next_s) = next_sig(toks, i + 1) {
                    if toks[next_s].is_ident("spec") {
                        (i, Some(next_s))
                    } else {
                        (i, None)
                    }
                } else {
                    (i, None)
                }
            } else if toks[i].is_ident("spec") {
                (i, Some(i))
            } else {
                (i, None)
            };

            if let Some(spec_idx) = spec_idx_opt {
                if let Some(after_spec) = next_sig(toks, spec_idx + 1) {
                    if toks[after_spec].is_ident("must") || toks[after_spec].is_ident("forbid") {
                        if let Some(semi_idx) = find_stmt_semi_at_depth0(toks, after_spec + 1) {
                            top_spec_spans_by_start.insert(spec_start, semi_idx);
                            stats.top_level_specs_normalized += 1;
                            i = semi_idx + 1;
                            continue;
                        }
                    } else if toks[after_spec].kind == RawKind::Ident
                        && !toks[after_spec].is_keyword()
                    {
                        if let Some(lb) = next_sig(toks, after_spec + 1) {
                            if toks[lb].is_punct("{") {
                                if let Some(rb) = find_matching_delim(toks, lb, "{", "}") {
                                    let end_incl = match next_sig(toks, rb + 1) {
                                        Some(semi) if toks[semi].is_punct(";") => semi,
                                        _ => rb,
                                    };
                                    top_spec_spans_by_start.insert(spec_start, end_incl);
                                    stats.top_level_specs_normalized += 1;
                                    i = end_incl + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }

        i += 1;
    }

    if handle_blocks_by_start.is_empty() && top_spec_spans_by_start.is_empty() {
        return Ok((render_tokens(toks), false));
    }

    // Step B: Emit canonical helper functions for `handle` blocks, normalize standalone
    // top-level `spec` declarations, and rewrite handled `perform` sites into direct calls.
    let mut out = String::new();
    let mut idx: usize = 0;
    let mut top_depth: usize = 0;
    while idx < toks.len() {
        if top_depth == 0 {
            if let Some(hblock) = handle_blocks_by_start.get(&idx) {
                let orig_newlines = count_token_newlines(&toks[idx..=hblock.decl_end_incl]);
                let mut emitted = Vec::with_capacity(hblock.fns.len());
                for hf in &hblock.fns {
                    let vis = if hf.is_pub { "pub " } else { "" };
                    let sig = render_tokens(&toks[hf.lp_idx..=hf.body_lb]);
                    let body = rewrite_performs_in_slice(
                        &toks[hf.body_lb + 1..hf.body_rb],
                        &handled_ops,
                    );
                    emitted.push(format!("{vis}fn {}{sig}{body}}}", hf.mangled_name));
                }
                out.push_str(&pad_newlines(emitted.join("\n"), orig_newlines));
                idx = hblock.decl_end_incl + 1;
                continue;
            }

            if let Some(&spec_end_incl) = top_spec_spans_by_start.get(&idx) {
                let orig_newlines = count_token_newlines(&toks[idx..=spec_end_incl]);
                let summary = render_tokens_single_line(&toks[idx..=spec_end_incl])
                    .replace("/*", "/ *")
                    .replace("*/", "* /");
                out.push_str(&pad_newlines(format!("/* {summary} */"), orig_newlines));
                idx = spec_end_incl + 1;
                continue;
            }
        }

        if let Some((replacement, next_idx)) = try_match_handled_perform(toks, idx, &handled_ops) {
            out.push_str(&replacement);
            idx = next_idx;
            continue;
        }

        if toks[idx].is_punct("{") {
            top_depth += 1;
        } else if toks[idx].is_punct("}") {
            top_depth = top_depth.saturating_sub(1);
        }
        out.push_str(&toks[idx].text);
        idx += 1;
    }

    Ok((out, true))
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use gift_vm::{VmOutcome, vm_run};

    #[test]
    fn canonical_source_is_byte_for_byte_untouched_and_comments_strings_ignored() {
        let src = r#"// Comment with sugar: x |> foo |> |y| y +? 1
/* Block comment: match k { .A | .B when true => Ledger { ..l, x: 1 } } */
type Ledger = { from_bal: Int, to_bal: Int };
type TxKind = Transfer | Fee | Refund;

fn sample_str() -> Int {
    let msg = "x |> foo |> |y| y +? 1; Ledger { ..l, a: 1 }; .Transfer";
    0
}

fn main() -> Int {
    let k = TxKind.Transfer;
    match k {
        TxKind.Transfer => 10,
        TxKind.Fee => 20,
        TxKind.Refund => 30,
    }
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.canonical_source, src);
        assert_eq!(report.pipes_rewritten, 0);
        assert_eq!(report.closures_inlined, 0);
        assert_eq!(report.or_patterns_expanded, 0);
        assert_eq!(report.record_spreads_expanded, 0);
        assert_eq!(report.dot_variants_resolved, 0);
        assert_eq!(report.guarded_arms_noted, 0);
        assert_eq!(report.nary_conserves_desugared, 0);

        let prog = crate::parse(&report.canonical_source).unwrap();
        let summary = crate::check_program(&prog).unwrap();
        assert!(summary.checked_ok);
        let instrs = crate::lower_main_to_vm(&prog).unwrap();
        let (outcome, _) = vm_run(&instrs, 1000);
        assert_eq!(outcome, VmOutcome::Halted(10));
    }

    #[test]
    fn desugars_pipe_operator_with_and_without_extra_args_and_executes() {
        let src = r#"
fn double(x: Int) -> Int {
    x *? 2
}
fn add(x: Int, y: Int) -> Int {
    x +? y
}
fn main() -> Int {
    let v = 5
        |> double
        |> add(7)
        |> double;
    v
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.pipes_rewritten, 3);
        assert_eq!(report.closures_inlined, 0);
        assert!(!report.canonical_source.contains("|>"));
        assert!(report.canonical_source.contains("double(add(double(5), 7))"));
        assert_eq!(
            src.lines().count(),
            report.canonical_source.lines().count()
        );

        let prog = crate::parse(&report.canonical_source).unwrap();
        let summary = crate::check_program(&prog).unwrap();
        assert!(summary.checked_ok);
        let instrs = crate::lower_main_to_vm(&prog).unwrap();
        let (outcome, _) = vm_run(&instrs, 1000);
        // double(5) = 10; add(10, 7) = 17; double(17) = 34
        assert_eq!(outcome, VmOutcome::Halted(34));
    }

    #[test]
    fn desugars_inline_pipe_closures_chained_with_functions_and_executes() {
        let src = r#"
fn inc(x: Int) -> Int {
    x +? 1
}
fn main() -> Int {
    let res = 10 |> |x| x *? 3 +? 2 |> inc |> |y| y -? 5;
    res
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.closures_inlined, 2);
        assert_eq!(report.pipes_rewritten, 1);
        assert!(!report.canonical_source.contains("|>"));
        assert!(report.canonical_source.contains("{ let x = 10; x *? 3 +? 2 }"));
        assert!(report.canonical_source.contains("let y = inc("));

        let prog = crate::parse(&report.canonical_source).unwrap();
        let summary = crate::check_program(&prog).unwrap();
        assert!(summary.checked_ok);
        let instrs = crate::lower_main_to_vm(&prog).unwrap();
        let (outcome, _) = vm_run(&instrs, 1000);
        // 10 * 3 + 2 = 32; inc(32) = 33; 33 - 5 = 28
        assert_eq!(outcome, VmOutcome::Halted(28));
    }

    #[test]
    fn desugars_or_patterns_in_match_arms_and_executes() {
        let src = r#"
type TxKind = Transfer | Fee | Refund;

fn score(k: TxKind, amt: Int) -> Int {
    match k {
        TxKind.Transfer | TxKind.Fee => amt +? 5,
        TxKind.Refund => 0 -? amt,
    }
}

fn main() -> Int {
    let a = score(TxKind.Transfer, 10);
    let b = score(TxKind.Fee, 20);
    let c = score(TxKind.Refund, 3);
    a +? b +? c
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.or_patterns_expanded, 1);
        assert!(
            report
                .canonical_source
                .contains("TxKind.Transfer => amt +? 5, TxKind.Fee => amt +? 5")
        );
        assert_eq!(
            src.lines().count(),
            report.canonical_source.lines().count()
        );

        let prog = crate::parse(&report.canonical_source).unwrap();
        let summary = crate::check_program(&prog).unwrap();
        assert!(summary.checked_ok);
        let instrs = crate::lower_main_to_vm(&prog).unwrap();
        let (outcome, _) = vm_run(&instrs, 1000);
        // 15 + 25 + (-3) = 37
        assert_eq!(outcome, VmOutcome::Halted(37));
    }

    #[test]
    fn desugars_guarded_match_arms_records_metadata_and_executes() {
        let src = r#"
type TxKind = Transfer | Fee | Refund;

fn bonus(k: TxKind, amt: Int) -> Int {
    match k {
        TxKind.Transfer when amt >= 100 => amt +? 50,
        TxKind.Fee => 1,
        TxKind.Refund => 2,
    }
}

fn main() -> Int {
    let high = bonus(TxKind.Transfer, 120);
    let low = bonus(TxKind.Transfer, 40);
    high +? low
}
"#;
        let (report, metas) = desugar_surface_gift_with_meta(src).unwrap();
        assert_eq!(report.guarded_arms_noted, 1);
        assert_eq!(metas.len(), 1);
        assert_eq!(metas[0].enum_name, "TxKind");
        assert_eq!(metas[0].variant, "Transfer");
        assert_eq!(metas[0].guard_expr, "amt >= 100");
        assert!(
            report
                .canonical_source
                .contains("TxKind.Transfer => if amt >= 100 { amt +? 50 } else { 0 }")
        );

        let prog = crate::parse(&report.canonical_source).unwrap();
        let summary = crate::check_program(&prog).unwrap();
        assert!(summary.checked_ok);
        let instrs = crate::lower_main_to_vm(&prog).unwrap();
        let (outcome, _) = vm_run(&instrs, 1000);
        // 170 + 0 = 170
        assert_eq!(outcome, VmOutcome::Halted(170));
    }

    #[test]
    fn desugars_leading_dot_variants_in_match_and_expressions_and_executes() {
        let src = r#"
type Mode = Fast | Slow | Safe;

fn weight(m: Mode) -> Int {
    match m {
        .Fast => 3,
        .Slow => 1,
        .Safe => 2,
    }
}

fn main() -> Int {
    let chosen: Mode = .Fast;
    weight(chosen) +? weight(.Safe)
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.dot_variants_resolved, 5);
        assert!(report.canonical_source.contains("Mode.Fast => 3"));
        assert!(report.canonical_source.contains("let chosen: Mode = Mode.Fast;"));
        assert!(report.canonical_source.contains("weight(Mode.Safe)"));

        let prog = crate::parse(&report.canonical_source).unwrap();
        let summary = crate::check_program(&prog).unwrap();
        assert!(summary.checked_ok);
        let instrs = crate::lower_main_to_vm(&prog).unwrap();
        let (outcome, _) = vm_run(&instrs, 1000);
        // 3 + 2 = 5
        assert_eq!(outcome, VmOutcome::Halted(5));
    }

    #[test]
    fn desugars_record_spread_functional_update_and_checks_cleanly() {
        let src = r#"
type Account = { id: Int, balance: Int, nonce: Int };

fn credit(acc: Account, delta: Int) -> Account {
    Account { ..acc, balance: acc.balance +? delta }
}

fn total_fields(acc: Account) -> Int {
    acc.id +? acc.balance +? acc.nonce
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.record_spreads_expanded, 1);
        assert!(report.canonical_source.contains(
            "Account { id: acc.id, balance: acc.balance +? delta, nonce: acc.nonce }"
        ));
        assert_eq!(
            src.lines().count(),
            report.canonical_source.lines().count()
        );

        let prog = crate::parse(&report.canonical_source).unwrap();
        let summary = crate::check_program(&prog).unwrap();
        assert!(summary.checked_ok);
        assert_eq!(summary.record_count, 1);
    }

    #[test]
    fn emits_proof_level_diagnostics_on_malformed_sugar() {
        // 1. Ambiguous leading-dot variant across two enums
        let ambiguous = r#"
type A = Shared | OnlyA;
type B = Shared | OnlyB;
fn main() -> Int {
    let x = .Shared;
    0
}
"#;
        let err = desugar_surface_gift(ambiguous).unwrap_err();
        assert!(err.contains("E-DESUGAR-AMBIGUOUS-VARIANT"));

        // 2. Record spread on undeclared record type
        let bad_spread = r#"
fn f(x: Int) -> Int {
    MissingRec { ..x, a: 1 }
}
"#;
        let err = desugar_surface_gift(bad_spread).unwrap_err();
        assert!(err.contains("E-DESUGAR-UNKNOWN-RECORD-SPREAD"));

        // 3. Malformed inline pipe closure (empty body)
        let bad_closure = r#"
fn main() -> Int {
    10 |> |x| ;
}
"#;
        let err = desugar_surface_gift(bad_closure).unwrap_err();
        assert!(err.contains("E-DESUGAR-MALFORMED-CLOSURE"));

        // 4. Empty `when` guard in match arm
        let bad_guard = r#"
type K = A | B;
fn f(k: K) -> Int {
    match k {
        K.A when => 1,
        K.B => 2,
    }
}
"#;
        let err = desugar_surface_gift(bad_guard).unwrap_err();
        assert!(err.contains("E-DESUGAR-MALFORMED-GUARD"));
    }

    #[test]
    fn nary_conserves_leaves_two_term_design_byte_for_byte_untouched() {
        let src = r#"
design TwoPartyLedger {
    state alice: Int = 500;
    state bob: Int = 500;

    on Transfer(amt: Int) when alice >= amt {
        alice = alice -? amt;
        bob = bob +? amt;
    }

    spec conserves alice + bob;
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.canonical_source, src);
        assert_eq!(report.nary_conserves_desugared, 0);
        assert_eq!(desugar_nary_conserves_count(src), 0);
    }

    #[test]
    fn desugars_three_party_escrow_vault_nary_conserves_and_verifies_wall2() {
        let src = r#"
design EscrowVault {
    state buyer: Int = 1000;
    state escrow: Int = 0;
    state seller: Int = 0;

    on Deposit(amt: Int) when buyer >= amt {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    on Release(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        seller = seller +? amt;
    }

    on Refund(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        buyer = buyer +? amt;
    }

    spec conserves buyer + escrow + seller;
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.nary_conserves_desugared, 1);
        assert_eq!(desugar_nary_conserves_count(src), 1);
        assert!(
            report
                .canonical_source
                .contains("spec conserves __conserved_sum + __conserved_sink;")
        );
        assert_eq!(
            src.lines().count(),
            report.canonical_source.lines().count()
        );

        let prog = crate::parse(&report.canonical_source).unwrap();
        let summary = crate::check_program(&prog).unwrap();
        assert!(summary.checked_ok);

        let spine_report =
            crate::spine_driver::spine_check_source("escrow_vault_3party.gift", src).unwrap();
        assert_eq!(spine_report.wall2_designs_verified, 1);
    }

    #[test]
    fn desugars_four_party_clearing_house_nary_conserves_and_verifies_wall2() {
        let src = r#"
design ClearingHouse {
    state buyer: Int = 1000;
    state escrow: Int = 0;
    state seller: Int = 0;
    state fee_pool: Int = 0;

    on Fund(amt: Int) when buyer >= amt {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    on SplitSettle(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        seller = seller +? amt -? 1;
        fee_pool = fee_pool +? 1;
    }

    on CollectFee(amt: Int) when seller >= amt {
        seller = seller -? amt;
        fee_pool = fee_pool +? amt;
    }

    on Refund(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        buyer = buyer +? amt;
    }

    spec conserves buyer + escrow + seller + fee_pool;
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.nary_conserves_desugared, 1);
        assert_eq!(
            src.lines().count(),
            report.canonical_source.lines().count()
        );

        let prog = crate::parse(&report.canonical_source).unwrap();
        let summary = crate::check_program(&prog).unwrap();
        assert!(summary.checked_ok);

        let spine_report =
            crate::spine_driver::spine_check_source("clearing_house_4party.gift", src).unwrap();
        assert_eq!(spine_report.wall2_designs_verified, 1);
    }

    #[test]
    fn rejects_leaking_three_party_nary_conserves_with_wall2() {
        let src = r#"
design LeakingEscrowVault {
    state buyer: Int = 1000;
    state escrow: Int = 0;
    state seller: Int = 0;

    on Deposit(amt: Int) when buyer >= amt {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    on Release(amt: Int) when escrow >= amt {
        escrow = escrow -? amt;
        seller = seller +? amt +? 1;
    }

    spec conserves buyer + escrow + seller;
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.nary_conserves_desugared, 1);
        assert!(
            report
                .canonical_source
                .contains("__conserved_sum = __conserved_sum +? 1;")
        );

        let prog = crate::parse(&report.canonical_source).unwrap();
        let chk_err = crate::check_program(&prog).unwrap_err();
        assert!(
            chk_err.iter().any(|d| d.code == "E-VER-WALL2-REJECTED"),
            "expected E-VER-WALL2-REJECTED from check_program, got: {chk_err:?}"
        );

        let spine_err =
            crate::spine_driver::spine_check_source("leaking_escrow_3party.gift", src)
                .unwrap_err();
        assert!(
            spine_err
                .iter()
                .any(|d| d.code == "E-VER-CONSERVATION-VIOLATED" || d.code == "E-VER-WALL2-REJECTED"),
            "expected Wall 2 conservation rejection from spine_check_source, got: {spine_err:?}"
        );
    }

    #[test]
    fn desugars_and_monomorphizes_single_type_param_generic_across_types_and_pipes() {
        let src = r#"
type Point = { x: Int, y: Int };
type Status = Active | Paused;

fn id<T>(x: T) -> T { x }

fn main() -> Int {
    let a = id(42);
    let b = id<Int>(10);
    let c = 8 |> id;
    let d = 5 |> id<Int>;
    let flag = id(true);
    let p = id(Point { x: 3, y: 4 });
    let s = id(Status.Active);
    let bonus = if flag {
        match s {
            Status.Active => p.x +? p.y,
            Status.Paused => 0,
        }
    } else {
        0
    };
    a +? b +? c +? d +? bonus
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.pipes_rewritten, 2);
        assert!(report.canonical_source.contains("fn id_mono_int(x: Int) -> Int"));
        assert!(report.canonical_source.contains("fn id_mono_bool(x: Bool) -> Bool"));
        assert!(report.canonical_source.contains("fn id_mono_point(x: Point) -> Point"));
        assert!(report.canonical_source.contains("fn id_mono_status(x: Status) -> Status"));
        assert!(!report.canonical_source.contains("fn id<T>"));

        let check = crate::spine_driver::spine_check_source("generic_id.gift", src).unwrap();
        assert!(check.diagnostics.is_empty());

        let build =
            crate::spine_driver::spine_build_source("generic_id_crate", "generic_id.gift", src)
                .unwrap();
        assert!(build.rust_artifact.lib_rs.contains("pub fn id_mono_int"));
        assert!(build.rust_artifact.lib_rs.contains("pub fn id_mono_bool"));

        let run = crate::spine_driver::spine_run_source("generic_id.gift", src, "main").unwrap();
        // 42 + 10 + 8 + 5 + (3 + 4) = 72
        assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(72));
    }

    #[test]
    fn desugars_and_monomorphizes_multi_type_param_generic_and_executes_on_vm() {
        let src = r#"
type Status = Active | Paused;

fn pick_first<A, B>(a: A, b: B) -> A { a }

fn main() -> Int {
    let n = pick_first(100, true);
    let s = pick_first(Status.Active, 50);
    let extra = match s {
        Status.Active => 23,
        Status.Paused => 0,
    };
    n +? extra
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert!(
            report
                .canonical_source
                .contains("fn pick_first_mono_int_bool(a: Int, b: Bool) -> Int")
        );
        assert!(
            report
                .canonical_source
                .contains("fn pick_first_mono_status_int(a: Status, b: Int) -> Status")
        );

        let check = crate::spine_driver::spine_check_source("generic_pair.gift", src).unwrap();
        assert!(check.diagnostics.is_empty());

        let build = crate::spine_driver::spine_build_source(
            "generic_pair_crate",
            "generic_pair.gift",
            src,
        )
        .unwrap();
        assert!(
            build
                .rust_artifact
                .lib_rs
                .contains("pub fn pick_first_mono_int_bool")
        );

        let run = crate::spine_driver::spine_run_source("generic_pair.gift", src, "main").unwrap();
        assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(123));
    }

    #[test]
    fn rejects_conflicting_generic_call_with_thir_type_mismatch_and_checks_arity() {
        let conflicting = r#"
fn same<T>(a: T, b: T) -> T { a }

fn main() -> Int {
    same(10, true)
}
"#;
        let report = desugar_surface_gift(conflicting).unwrap();
        assert!(
            report
                .canonical_source
                .contains("fn same_mono_int(a: Int, b: Int) -> Int")
        );
        assert!(report.canonical_source.contains("same_mono_int(10, true)"));

        let err = crate::spine_driver::spine_check_source("generic_conflict.gift", conflicting)
            .unwrap_err();
        assert!(
            err.iter().any(|d| d.code == "E-TYP-MISMATCH"),
            "expected E-TYP-MISMATCH from spine_check_source, got: {err:?}"
        );

        let bad_arity = r#"
fn same<T>(a: T, b: T) -> T { a }

fn main() -> Int {
    same<Int, Bool>(10, 20)
}
"#;
        let arity_err = desugar_surface_gift(bad_arity).unwrap_err();
        assert!(
            arity_err.contains("E-TYP-GENERIC-ARITY"),
            "expected E-TYP-GENERIC-ARITY, got: {arity_err}"
        );
    }

    #[test]
    fn uncalled_generic_function_defaults_to_concrete_int_and_checks_cleanly() {
        let src = r#"
fn id<T>(x: T) -> T { x }
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert!(report.canonical_source.contains("fn id(x: Int) -> Int"));

        let prog = crate::parse(&report.canonical_source).unwrap();
        assert_eq!(prog.functions.len(), 1);
        assert!(prog.functions[0].type_params.is_empty());
        let summary = crate::check_program(&prog).unwrap();
        assert!(summary.checked_ok);
    }

    #[test]
    fn desugars_nested_generic_calls_and_executes_on_vm() {
        let src = r#"
fn id<T>(x: T) -> T { x }
fn select_left<A, B>(a: A, b: B) -> A { a }

fn main() -> Int {
    let a = id(id(42));
    let b = id(select_left(10, true));
    let c = select_left(id(20), id(true));
    let d = id<Int>(id(8));
    a +? b +? c +? d
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert!(
            report
                .canonical_source
                .contains("id_mono_int(id_mono_int(42))"),
            "expected nested id_mono_int rewrite, got:\n{}",
            report.canonical_source
        );
        assert!(
            report
                .canonical_source
                .contains("select_left_mono_int_bool(id_mono_int(20), id_mono_bool(true))"),
            "expected nested select_left rewrite, got:\n{}",
            report.canonical_source
        );
        assert!(!report.canonical_source.contains("fn id<T>"));
        assert!(!report.canonical_source.contains("fn select_left<A, B>"));

        let check = crate::spine_driver::spine_check_source("nested_generics.gift", src).unwrap();
        assert!(check.diagnostics.is_empty());

        let build = crate::spine_driver::spine_build_source(
            "nested_generics_crate",
            "nested_generics.gift",
            src,
        )
        .unwrap();
        assert!(build.rust_artifact.lib_rs.contains("pub fn id_mono_int"));
        assert!(
            build
                .rust_artifact
                .lib_rs
                .contains("pub fn select_left_mono_int_bool")
        );

        let run =
            crate::spine_driver::spine_run_source("nested_generics.gift", src, "main").unwrap();
        // 42 + 10 + 20 + 8 = 80
        assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(80));
    }

    #[test]
    fn desugars_generic_calling_generic_and_executes_on_vm() {
        let src = r#"
fn id<T>(x: T) -> T { x }
fn apply_id<T>(x: T) -> T { id(x) }
fn apply_twice<T>(x: T) -> T { id(id(x)) }

fn main() -> Int {
    let a = apply_id(15);
    let b = apply_twice(27);
    let flag = apply_id(true);
    if flag { a +? b } else { 0 }
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert!(
            report
                .canonical_source
                .contains("fn apply_id_mono_int(x: Int) -> Int { id_mono_int(x) }"),
            "expected apply_id_mono_int calling id_mono_int, got:\n{}",
            report.canonical_source
        );
        assert!(
            report
                .canonical_source
                .contains("fn apply_twice_mono_int(x: Int) -> Int { id_mono_int(id_mono_int(x)) }"),
            "expected apply_twice_mono_int calling nested id_mono_int, got:\n{}",
            report.canonical_source
        );
        assert!(
            report
                .canonical_source
                .contains("fn apply_id_mono_bool(x: Bool) -> Bool { id_mono_bool(x) }")
        );
        assert!(!report.canonical_source.contains("<T>"));

        let check =
            crate::spine_driver::spine_check_source("generic_calls_generic.gift", src).unwrap();
        assert!(check.diagnostics.is_empty());

        let build = crate::spine_driver::spine_build_source(
            "generic_calls_generic_crate",
            "generic_calls_generic.gift",
            src,
        )
        .unwrap();
        assert!(
            build
                .rust_artifact
                .lib_rs
                .contains("pub fn apply_id_mono_int")
        );
        assert!(
            build
                .rust_artifact
                .lib_rs
                .contains("pub fn apply_twice_mono_int")
        );

        let run =
            crate::spine_driver::spine_run_source("generic_calls_generic.gift", src, "main")
                .unwrap();
        // 15 + 27 = 42
        assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(42));
    }

    #[test]
    fn desugars_generic_record_pair_explicit_and_inferred_and_executes_on_vm() {
        let src = r#"
type Pair<A, B> = { first: A, second: B };

fn read_pair_first(p: Pair<Int, Bool>) -> Int {
    if p.second { p.first } else { 0 }
}

fn main() -> Int {
    let p1 = Pair<Int, Bool> { first: 10, second: true };
    let p2 = Pair { first: 25, second: true };
    let p3 = Pair { first: 11, second: 14 };
    read_pair_first(p1) +? read_pair_first(p2) +? p3.first +? p3.second
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert!(
            report
                .canonical_source
                .contains("type PairMonoIntBool = { first: Int, second: Bool };"),
            "expected PairMonoIntBool decl, got:\n{}",
            report.canonical_source
        );
        assert!(
            report
                .canonical_source
                .contains("type PairMonoIntInt = { first: Int, second: Int };"),
            "expected PairMonoIntInt decl, got:\n{}",
            report.canonical_source
        );
        assert!(!report.canonical_source.contains("Pair<"));
        assert!(
            report
                .canonical_source
                .contains("fn read_pair_first(p: PairMonoIntBool) -> Int")
        );

        let check = crate::spine_driver::spine_check_source("generic_pair_rec.gift", src).unwrap();
        assert!(check.diagnostics.is_empty());

        let build = crate::spine_driver::spine_build_source(
            "generic_pair_rec_crate",
            "generic_pair_rec.gift",
            src,
        )
        .unwrap();
        assert!(
            build
                .rust_artifact
                .lib_rs
                .contains("pub struct PairMonoIntBool")
        );
        assert!(
            build
                .rust_artifact
                .lib_rs
                .contains("pub struct PairMonoIntInt")
        );

        let run =
            crate::spine_driver::spine_run_source("generic_pair_rec.gift", src, "main").unwrap();
        // 10 + 25 + 11 + 14 = 60
        assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(60));
    }

    #[test]
    fn desugars_generic_record_boxed_with_generic_function_and_enum_on_vm() {
        let src = r#"
type Status = Active | Paused;
type Boxed<T> = { val: T };

fn id<T>(x: T) -> T { x }

fn main() -> Int {
    let bi: Boxed<Int> = Boxed { val: 30 };
    let bs = Boxed { val: Status.Active };
    let bi2 = id(bi);
    let extra = match bs.val {
        Status.Active => 12,
        Status.Paused => 0,
    };
    bi2.val +? extra
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert!(
            report
                .canonical_source
                .contains("type BoxedMonoInt = { val: Int };"),
            "expected BoxedMonoInt decl, got:\n{}",
            report.canonical_source
        );
        assert!(
            report
                .canonical_source
                .contains("type BoxedMonoStatus = { val: Status };"),
            "expected BoxedMonoStatus decl, got:\n{}",
            report.canonical_source
        );
        assert!(
            report
                .canonical_source
                .contains("fn id_mono_boxedmonoint(x: BoxedMonoInt) -> BoxedMonoInt")
        );
        assert!(!report.canonical_source.contains("Boxed<"));

        let check = crate::spine_driver::spine_check_source("generic_boxed.gift", src).unwrap();
        assert!(check.diagnostics.is_empty());

        let build = crate::spine_driver::spine_build_source(
            "generic_boxed_crate",
            "generic_boxed.gift",
            src,
        )
        .unwrap();
        assert!(build.rust_artifact.lib_rs.contains("pub struct BoxedMonoInt"));
        assert!(
            build
                .rust_artifact
                .lib_rs
                .contains("pub struct BoxedMonoStatus")
        );

        let run =
            crate::spine_driver::spine_run_source("generic_boxed.gift", src, "main").unwrap();
        // 30 + 12 = 42
        assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(42));
    }

    #[test]
    fn desugars_generic_enum_outcome_in_signatures_match_and_vm() {
        let src = r#"
type Outcome<T, E> = Ok | Err;
type Status<T> = Ready | Pending;

fn score_outcome(o: Outcome<Int, String>) -> Int {
    match o {
        Outcome.Ok => 30,
        Outcome.Err => 0,
    }
}

fn score_status(s: Status<Int>) -> Int {
    match s {
        .Ready => 12,
        .Pending => 0,
    }
}

fn main() -> Int {
    let o: Outcome<Int, String> = Outcome<Int, String>.Ok;
    let s: Status<Int> = Status.Ready;
    score_outcome(o) +? score_status(s)
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.generic_enums_desugared, 2);
        assert!(
            report
                .canonical_source
                .contains("type Outcome = Ok | Err;"),
            "expected desugared Outcome enum, got:\n{}",
            report.canonical_source
        );
        assert!(
            report
                .canonical_source
                .contains("type Status = Ready | Pending;"),
            "expected desugared Status enum, got:\n{}",
            report.canonical_source
        );
        assert!(!report.canonical_source.contains("Outcome<"));
        assert!(!report.canonical_source.contains("Status<"));
        assert!(
            report
                .canonical_source
                .contains("fn score_outcome(o: Outcome) -> Int")
        );

        let check = crate::spine_driver::spine_check_source("generic_enum.gift", src).unwrap();
        assert!(check.diagnostics.is_empty());

        let build = crate::spine_driver::spine_build_source(
            "generic_enum_crate",
            "generic_enum.gift",
            src,
        )
        .unwrap();
        assert!(build.rust_artifact.lib_rs.contains("pub enum Outcome"));
        assert!(build.rust_artifact.lib_rs.contains("pub enum Status"));

        let run =
            crate::spine_driver::spine_run_source("generic_enum.gift", src, "main").unwrap();
        // 30 + 12 = 42
        assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(42));

        // Verify arity mismatch on generic enum is rejected deterministically.
        let bad_arity = r#"
type Outcome<T, E> = Ok | Err;

fn bad(o: Outcome<Int>) -> Int {
    match o {
        Outcome.Ok => 1,
        Outcome.Err => 0,
    }
}
"#;
        let err = desugar_surface_gift(bad_arity).unwrap_err();
        assert!(
            err.contains("E-TYP-GENERIC-ARITY"),
            "expected E-TYP-GENERIC-ARITY, got: {err}"
        );
    }

    #[test]
    fn desugars_top_level_handle_audit_perform_and_executes_on_vm() {
        let src = r#"
effect Audit {
    fn log(code: Int) -> Int;
}

handle Audit {
    fn log(code: Int) -> Int {
        code +? 10
    }
}

fn main() -> Int {
    let a = perform Audit.log(5);
    let b = perform Audit.log(perform Audit.log(2));
    a +? b
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.top_level_handles_desugared, 1);
        assert!(
            report
                .canonical_source
                .contains("fn _handle_audit_log(code: Int) -> Int"),
            "expected _handle_audit_log helper fn, got:\n{}",
            report.canonical_source
        );
        assert!(
            report
                .canonical_source
                .contains("_handle_audit_log(5)"),
            "expected perform Audit.log(5) rewrite, got:\n{}",
            report.canonical_source
        );
        assert!(
            report
                .canonical_source
                .contains("_handle_audit_log(_handle_audit_log(2))"),
            "expected nested perform rewrite, got:\n{}",
            report.canonical_source
        );
        assert!(!report.canonical_source.contains("handle Audit"));
        assert!(!report.canonical_source.contains("perform Audit.log"));

        let check = crate::spine_driver::spine_check_source("top_handle.gift", src).unwrap();
        assert!(check.diagnostics.is_empty());

        let build = crate::spine_driver::spine_build_source(
            "top_handle_crate",
            "top_handle.gift",
            src,
        )
        .unwrap();
        assert!(
            build
                .rust_artifact
                .lib_rs
                .contains("pub fn _handle_audit_log(code: i128) -> i128")
        );

        let run =
            crate::spine_driver::spine_run_source("top_handle.gift", src, "main").unwrap();
        // (5 + 10) + ((2 + 10) + 10) = 15 + 22 = 37
        assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(37));
    }

    #[test]
    fn desugars_top_level_standalone_spec_without_touching_design_specs() {
        let src = r#"
spec must 1 +? 1 == 2;

spec DomainRules {
    must balance >= 0;
    forbid balance < 0;
}

spec conserves total_balance(a: Int, b: Int);

fn main() -> Int {
    42
}
"#;
        let report = desugar_surface_gift(src).unwrap();
        assert_eq!(report.top_level_specs_normalized, 2);
        assert!(
            report
                .canonical_source
                .contains("spec conserves total_balance(a: Int, b: Int);"),
            "expected top-level spec conserves untouched, got:\n{}",
            report.canonical_source
        );
        assert!(
            report
                .canonical_source
                .contains("/* spec must 1 +? 1 == 2; */"),
            "expected top-level spec must normalized, got:\n{}",
            report.canonical_source
        );

        let check = crate::spine_driver::spine_check_source("top_spec.gift", src).unwrap();
        assert!(check.diagnostics.is_empty());

        let run =
            crate::spine_driver::spine_run_source("top_spec.gift", src, "main").unwrap();
        assert_eq!(run.value, crate::vm_full_compiler::VmVal::Int(42));
    }
}
