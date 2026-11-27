// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)

//! Shared data structures, diagnostic helpers, lossless tokenizer, token-stream
//! utilities, and Pass 0 declaration/scope tables for [`crate::surface_desugarer`].

use std::collections::{BTreeMap, BTreeSet};

/// Summary report produced by [`crate::surface_desugarer::desugar_surface_gift`].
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


#[derive(Debug, Default)]
pub(super) struct DesugarStats {
    pub(super) pipes_rewritten: usize,
    pub(super) closures_inlined: usize,
    pub(super) or_patterns_expanded: usize,
    pub(super) record_spreads_expanded: usize,
    pub(super) dot_variants_resolved: usize,
    pub(super) guarded_arms_noted: usize,
    pub(super) nary_conserves_desugared: usize,
    pub(super) generic_enums_desugared: usize,
    pub(super) top_level_handles_desugared: usize,
    pub(super) top_level_specs_normalized: usize,
}

// ============================================================================
// Lossless Tokenizer (Comment & String-Literal Aware)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RawKind {
    Whitespace,
    LineComment,
    BlockComment,
    StrLit,
    Ident,
    Number,
    Punct,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawTok {
    pub(super) kind: RawKind,
    pub(super) text: String,
    pub(super) line: usize,
    pub(super) col: usize,
}

impl RawTok {
    pub(super) fn is_trivia(&self) -> bool {
        matches!(
            self.kind,
            RawKind::Whitespace | RawKind::LineComment | RawKind::BlockComment
        )
    }

    pub(super) fn is_punct(&self, s: &str) -> bool {
        self.kind == RawKind::Punct && self.text == s
    }

    pub(super) fn is_ident(&self, s: &str) -> bool {
        self.kind == RawKind::Ident && self.text == s
    }

    pub(super) fn is_keyword(&self) -> bool {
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

pub(super) fn is_expr_prefix_keyword(s: &str) -> bool {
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

pub(super) fn is_binary_op_punct(s: &str) -> bool {
    matches!(
        s,
        "+" | "-" | "*" | "+?" | "-?" | "*?" | "==" | "!=" | "<" | "<=" | ">" | ">="
    )
}

pub(super) fn diag(code: &str, message: impl AsRef<str>, line: usize, col: usize) -> String {
    format!("[{code}] {} (line {line}, col {col})", message.as_ref())
}

pub(super) fn lex_lossless(src: &str) -> Result<Vec<RawTok>, String> {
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

pub(super) fn next_sig(toks: &[RawTok], mut i: usize) -> Option<usize> {
    while i < toks.len() {
        if !toks[i].is_trivia() {
            return Some(i);
        }
        i += 1;
    }
    None
}

pub(super) fn prev_sig(toks: &[RawTok], mut i: usize) -> Option<usize> {
    while i > 0 {
        i -= 1;
        if !toks[i].is_trivia() {
            return Some(i);
        }
    }
    None
}

pub(super) fn find_matching_delim(toks: &[RawTok], open_idx: usize, open: &str, close: &str) -> Option<usize> {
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

pub(super) fn find_matching_delim_rev(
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

pub(super) fn render_tokens(toks: &[RawTok]) -> String {
    let mut out = String::new();
    for t in toks {
        out.push_str(&t.text);
    }
    out
}

pub(super) fn render_tokens_trimmed(toks: &[RawTok]) -> String {
    let Some(first) = next_sig(toks, 0) else {
        return String::new();
    };
    let Some(last) = prev_sig(toks, toks.len()) else {
        return String::new();
    };
    render_tokens(&toks[first..=last])
}

pub(super) fn render_tokens_single_line(toks: &[RawTok]) -> String {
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

pub(super) fn count_token_newlines(toks: &[RawTok]) -> usize {
    toks.iter().map(|t| count_newlines(&t.text)).sum()
}

pub(super) fn pad_newlines(mut s: String, target_newlines: usize) -> String {
    let current = count_newlines(&s);
    if current < target_newlines {
        for _ in 0..(target_newlines - current) {
            s.push('\n');
        }
    }
    s
}

pub(super) fn token_pos_or_eof(toks: &[RawTok], idx: usize) -> (usize, usize) {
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
pub(super) struct FileDecls {
    pub(super) records: BTreeMap<String, Vec<String>>,
    pub(super) enums: BTreeMap<String, Vec<String>>,
    pub(super) variant_to_enums: BTreeMap<String, BTreeSet<String>>,
}

impl FileDecls {
    pub(super) fn resolve_dot_variant(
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

pub(super) fn collect_decls(toks: &[RawTok]) -> FileDecls {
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
pub(super) struct FnScope {
    pub(super) ret_enum: Option<String>,
    pub(super) var_enums: BTreeMap<String, String>,
}

/// Inspect a `fn` header starting at `fn_idx` and return `(body_lbrace_idx, FnScope)` if valid.
pub(super) fn parse_fn_scope(toks: &[RawTok], fn_idx: usize, decls: &FileDecls) -> Option<(usize, FnScope)> {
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

pub(super) fn record_local_let_var_binding(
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
// Top-Level Delimiter Splitting Helpers
// ============================================================================

pub(super) fn split_top_level_by_punct(toks: &[RawTok], sep: &str) -> Vec<(usize, usize)> {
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

pub(super) fn find_top_level_punct(toks: &[RawTok], target: &str) -> Option<usize> {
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

pub(super) fn find_top_level_ident(toks: &[RawTok], target: &str) -> Option<usize> {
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

pub(super) fn split_top_level_semis(toks: &[RawTok]) -> Vec<&[RawTok]> {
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

