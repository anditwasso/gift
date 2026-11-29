// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(AUTO-REFACTOR-ENGINE)

//! Compiler-Proven Whole-Workspace Refactoring & Dead-Code Pruning Engine
//! (`@spec(AUTO-REFACTOR-ENGINE)`).
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic ordered collections (`BTreeMap` / `BTreeSet` only)
//!
//!   Zero floating-point types or operations
//!
//!   Lossless lexical partitioning so 100% of comments and string literals
//!   remain byte-for-byte untouched during identifier renaming and refactoring
//!
//!   Strict rejection of P-1 reserved keywords and cross-workspace symbol
//!   collisions (`E-REFACTOR-COLLISION`)

const ERR_E_REFACTOR_COLLISION: &str = "E-REFACTOR-COLLISION";
const ERR_E_REFACTOR_EMPTY_EXPR: &str = "E-REFACTOR-EMPTY-EXPR";
const ERR_E_REFACTOR_IMPURE_EXPR: &str = "E-REFACTOR-IMPURE-EXPR";
const ERR_E_REFACTOR_INVALID_EDIT: &str = "E-REFACTOR-INVALID-EDIT";
const ERR_E_REFACTOR_INVALID_IDENT: &str = "E-REFACTOR-INVALID-IDENT";
const ERR_E_REFACTOR_INVALID_SPAN: &str = "E-REFACTOR-INVALID-SPAN";
const ERR_E_REFACTOR_INVALID_TYPE: &str = "E-REFACTOR-INVALID-TYPE";
const ERR_E_REFACTOR_OVERLAPPING_EDIT: &str = "E-REFACTOR-OVERLAPPING-EDIT";
const ERR_E_REFACTOR_RESERVED_KEYWORD: &str = "E-REFACTOR-RESERVED-KEYWORD";
const ERR_E_REFACTOR_SPLIT_LITERAL: &str = "E-REFACTOR-SPLIT-LITERAL";
const ERR_E_REFACTOR_UNBALANCED_EXPR: &str = "E-REFACTOR-UNBALANCED-EXPR";

use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// P-1 Reserved Keyword Registry (ADR-072 / ADR-073: 16 + 4 + 2 = 22 keywords)
// ============================================================================

/// 16 global reserved keywords in Gift P-1.
pub const P1_GLOBAL_KEYWORDS: [&str; 16] = [
    "type", "fn", "port", "unit", "bind", "always", "keep", "never", "when", "else", "check",
    "match", "for", "decide", "true", "false",
];

/// 4 contextual reserved keywords in Gift P-1.
pub const P1_CONTEXTUAL_KEYWORDS: [&str; 4] = ["in", "by", "within", "round"];

/// 2 loop-domain reserved keywords in Gift P-1.
pub const P1_LOOP_DOMAIN_KEYWORDS: [&str; 2] = ["break", "continue"];

/// Returns `true` if `ident` is any of the 22 reserved Gift P-1 keywords.
pub fn is_p1_reserved_keyword(ident: &str) -> bool {
    matches!(
        ident,
        "type"
            | "fn"
            | "port"
            | "unit"
            | "bind"
            | "always"
            | "keep"
            | "never"
            | "when"
            | "else"
            | "check"
            | "match"
            | "for"
            | "decide"
            | "true"
            | "false"
            | "in"
            | "by"
            | "within"
            | "round"
            | "break"
            | "continue"
    )
}

/// Returns `true` if `ident` is a valid non-wildcard Gift P-1 symbol identifier.
pub fn is_valid_p1_identifier(ident: &str) -> bool {
    let bytes = ident.as_bytes();
    if bytes.is_empty() || ident == "_" {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return false;
    }
    let mut i = 1;
    while i < bytes.len() {
        let b = bytes[i];
        if !(b.is_ascii_alphanumeric() || b == b'_') {
            return false;
        }
        i += 1;
    }
    true
}

/// Returns `true` if `name` is a module-private Gift P-1 identifier (`_helper`, FE-04).
pub fn is_private_identifier(name: &str) -> bool {
    name.starts_with('_') && name.len() > 1
}

// ============================================================================
// Core Public Data Structures
// ============================================================================

/// Byte-exact text replacement edit (`[start, end)` in UTF-8 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}

/// Per-file deterministic patch produced by a workspace refactoring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePatch {
    pub path: String,
    pub edits: Vec<TextEdit>,
    pub updated_source: String,
}

/// Whole-workspace atomic rename patch set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefactorPatchSet {
    pub old_ident: String,
    pub new_ident: String,
    pub file_patches: BTreeMap<String, FilePatch>,
    pub updated_files: BTreeMap<String, String>,
    pub total_edits: usize,
    pub comments_and_strings_preserved: bool,
}

/// Category of dead code identified by reachability DFS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PrunedItemKind {
    /// Top-level `bind` import/binding unreachable from all entrypoints.
    UnusedBind,
    /// Module-private `decide _name(...)` function unreachable from all entrypoints.
    UnreachablePrivateDecide,
}

/// Single unreachable item paired with its exact removal edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrunedItem {
    pub name: String,
    pub kind: PrunedItemKind,
    pub edit: TextEdit,
}

/// Complete reachability and dead-code pruning report for a single module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadCodePruneReport {
    pub entrypoints: BTreeSet<String>,
    pub reachable_symbols: BTreeSet<String>,
    pub unused_binds: Vec<String>,
    pub dead_private_decides: Vec<String>,
    pub pruned_items: Vec<PrunedItem>,
    pub removal_edits: Vec<TextEdit>,
    pub pruned_source: String,
}

// ============================================================================
// Lossless Token Scanner (Comment & String-Literal Barrier)
// ============================================================================

/// Classification of lossless source segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LexTokenKind {
    Ident,
    Comment,
    StringLit,
    NumberLit,
    Punct,
    Whitespace,
}

/// Byte-exact lossless token slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LexToken {
    pub kind: LexTokenKind,
    pub start: usize,
    pub end: usize,
}

/// Scans `source` into contiguous, non-overlapping [`LexToken`] spans covering
/// 100% of `source.len()` bytes while isolating comments and string literals.
pub fn scan_p1_tokens(source: &str) -> Vec<LexToken> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < len {
        let b = bytes[i];

        // 1. Whitespace run
        if b.is_ascii_whitespace() {
            let start = i;
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            tokens.push(LexToken {
                kind: LexTokenKind::Whitespace,
                start,
                end: i,
            });
            continue;
        }

        // 2. Line comment: `// ...` (including `///` doc comments)
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            let start = i;
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            tokens.push(LexToken {
                kind: LexTokenKind::Comment,
                start,
                end: i,
            });
            continue;
        }

        // 3. Nested block comment: `/* ... */`
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            let mut depth: usize = 1;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            tokens.push(LexToken {
                kind: LexTokenKind::Comment,
                start,
                end: i,
            });
            continue;
        }

        // 4. Triple-quoted multiline string literal: `""" ... """`
        if b == b'"' && i + 2 < len && bytes[i + 1] == b'"' && bytes[i + 2] == b'"' {
            let start = i;
            i += 3;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' && i + 2 < len && bytes[i + 1] == b'"' && bytes[i + 2] == b'"' {
                    i += 3;
                    break;
                }
                i += 1;
            }
            tokens.push(LexToken {
                kind: LexTokenKind::StringLit,
                start,
                end: i,
            });
            continue;
        }

        // 5. Standard string literal: `"..."`
        if b == b'"' {
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            tokens.push(LexToken {
                kind: LexTokenKind::StringLit,
                start,
                end: i,
            });
            continue;
        }

        // 6. Raw string literal (`r"..."`, `r#"..."#`) or byte raw string (`br#"..."#`)
        if let Some(raw_end) = try_scan_raw_string(bytes, i) {
            tokens.push(LexToken {
                kind: LexTokenKind::StringLit,
                start: i,
                end: raw_end,
            });
            i = raw_end;
            continue;
        }

        // 7. Byte string literal: `b"..."`
        if b == b'b' && i + 1 < len && bytes[i + 1] == b'"' {
            let start = i;
            i += 2;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            tokens.push(LexToken {
                kind: LexTokenKind::StringLit,
                start,
                end: i,
            });
            continue;
        }

        // 8. Character literal: `'a'`, `'\n'`
        if b == b'\'' {
            let start = i;
            i += 1;
            while i < len && bytes[i] != b'\n' {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'\'' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            tokens.push(LexToken {
                kind: LexTokenKind::StringLit,
                start,
                end: i,
            });
            continue;
        }

        // 9. Numeric literal (including hex/bin/oct/duration suffixes)
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push(LexToken {
                kind: LexTokenKind::NumberLit,
                start,
                end: i,
            });
            continue;
        }

        // 10. Identifier or keyword
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.push(LexToken {
                kind: LexTokenKind::Ident,
                start,
                end: i,
            });
            continue;
        }

        // 11. Multi-character operators & punctuation
        let start = i;
        let adv = if i + 1 < len {
            let pair = (bytes[i], bytes[i + 1]);
            match pair {
                (b'<', b'-')
                | (b'+', b'=')
                | (b'-', b'=')
                | (b'-', b'>')
                | (b'=', b'>')
                | (b'=', b'=')
                | (b'!', b'=')
                | (b'<', b'=')
                | (b'>', b'=')
                | (b'&', b'&')
                | (b'|', b'|')
                | (b'|', b'>')
                | (b'.', b'.') => 2,
                _ => utf8_char_len(bytes[i]),
            }
        } else {
            utf8_char_len(bytes[i])
        };
        let end = (start + adv).min(len);
        tokens.push(LexToken {
            kind: LexTokenKind::Punct,
            start,
            end,
        });
        i = end;
    }

    tokens
}

fn utf8_char_len(first_byte: u8) -> usize {
    if first_byte < 0x80 {
        1
    } else if (first_byte & 0xE0) == 0xC0 {
        2
    } else if (first_byte & 0xF0) == 0xE0 {
        3
    } else {
        4
    }
}

fn try_scan_raw_string(bytes: &[u8], start: usize) -> Option<usize> {
    let len = bytes.len();
    let mut i = start;
    if i < len && bytes[i] == b'b' {
        i += 1;
    }
    if i >= len || bytes[i] != b'r' {
        return None;
    }
    i += 1;
    let mut hashes: usize = 0;
    while i < len && bytes[i] == b'#' {
        hashes += 1;
        i += 1;
    }
    if i >= len || bytes[i] != b'"' {
        return None;
    }
    i += 1;
    while i < len {
        if bytes[i] == b'"' {
            let mut matched = 0;
            while matched < hashes && i + 1 + matched < len && bytes[i + 1 + matched] == b'#' {
                matched += 1;
            }
            if matched == hashes {
                return Some(i + 1 + hashes);
            }
        }
        i += 1;
    }
    Some(len)
}

/// Applies non-overlapping UTF-8 byte edits deterministically.
pub fn apply_text_edits(source: &str, edits: &[TextEdit]) -> Result<String, String> {
    let mut sorted = edits.to_vec();
    sorted.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.end.cmp(&b.end)));

    let mut prev_end: usize = 0;
    for edit in &sorted {
        if edit.start > edit.end || edit.end > source.len() {
            return Err(format!(
                "{ERR_E_REFACTOR_INVALID_EDIT}: span {}..{} out of bounds (len={})",
                edit.start,
                edit.end,
                source.len()
            ));
        }
        if !source.is_char_boundary(edit.start) || !source.is_char_boundary(edit.end) {
            return Err(format!(
                "{ERR_E_REFACTOR_INVALID_EDIT}: span {}..{} is not on UTF-8 char boundaries",
                edit.start, edit.end
            ));
        }
        if edit.start < prev_end {
            return Err(format!(
                "{ERR_E_REFACTOR_OVERLAPPING_EDIT}: edit {}..{} overlaps previous end {}",
                edit.start, edit.end, prev_end
            ));
        }
        prev_end = edit.end;
    }

    let mut out = String::with_capacity(source.len());
    let mut cursor: usize = 0;
    for edit in &sorted {
        out.push_str(&source[cursor..edit.start]);
        out.push_str(&edit.replacement);
        cursor = edit.end;
    }
    out.push_str(&source[cursor..]);
    Ok(out)
}

fn collect_protected_slices(source: &str) -> Vec<(LexTokenKind, String)> {
    let tokens = scan_p1_tokens(source);
    let mut slices = Vec::new();
    for tok in tokens {
        if tok.kind == LexTokenKind::Comment || tok.kind == LexTokenKind::StringLit {
            slices.push((tok.kind, source[tok.start..tok.end].to_string()));
        }
    }
    slices
}

// ============================================================================
// 1. Whole-Workspace Token-Aware Symbol Rename
// ============================================================================

/// Renames `old_ident` to `new_ident` across all files in `files`.
///
/// Invariants:
///
///   Rejects invalid identifiers (`E-REFACTOR-INVALID-IDENT`).
///
///   Rejects any of the 22 reserved Gift P-1 keywords (`E-REFACTOR-RESERVED-KEYWORD`).
///
///   Rejects any cross-workspace name collision where `new_ident` already appears
///   as a code identifier in any file (`E-REFACTOR-COLLISION`).
///
///   Operates strictly on `LexTokenKind::Ident` tokens, guaranteeing 100%
///   byte-for-byte preservation of all comments and string literals.
pub fn workspace_rename_symbol(
    files: &BTreeMap<String, String>,
    old_ident: &str,
    new_ident: &str,
) -> Result<RefactorPatchSet, String> {
    if !is_valid_p1_identifier(old_ident) {
        return Err(format!(
            "{ERR_E_REFACTOR_INVALID_IDENT}: source identifier `{old_ident}` is not a valid P-1 identifier"
        ));
    }
    if is_p1_reserved_keyword(old_ident) {
        return Err(format!(
            "{ERR_E_REFACTOR_RESERVED_KEYWORD}: cannot rename reserved P-1 keyword `{old_ident}`"
        ));
    }
    if !is_valid_p1_identifier(new_ident) {
        return Err(format!(
            "{ERR_E_REFACTOR_INVALID_IDENT}: target identifier `{new_ident}` is not a valid P-1 identifier"
        ));
    }
    if is_p1_reserved_keyword(new_ident) {
        return Err(format!(
            "{ERR_E_REFACTOR_RESERVED_KEYWORD}: target identifier `{new_ident}` is a reserved P-1 keyword"
        ));
    }

    // No-op rename when source and target identifiers are identical.
    if old_ident == new_ident {
        return Ok(RefactorPatchSet {
            old_ident: old_ident.to_string(),
            new_ident: new_ident.to_string(),
            file_patches: BTreeMap::new(),
            updated_files: files.clone(),
            total_edits: 0,
            comments_and_strings_preserved: true,
        });
    }

    // Pass 1: Scan all files deterministically to detect any collision with `new_ident`
    // and collect all exact identifier spans matching `old_ident`.
    let mut planned_edits: BTreeMap<String, Vec<TextEdit>> = BTreeMap::new();
    for (path, source) in files {
        let tokens = scan_p1_tokens(source);
        let mut edits = Vec::new();
        for tok in tokens {
            if tok.kind != LexTokenKind::Ident {
                continue;
            }
            let lexeme = &source[tok.start..tok.end];
            if lexeme == new_ident {
                return Err(format!(
                    "{ERR_E_REFACTOR_COLLISION}: identifier `{new_ident}` already exists in `{path}` at byte {}",
                    tok.start
                ));
            }
            if lexeme == old_ident {
                edits.push(TextEdit {
                    start: tok.start,
                    end: tok.end,
                    replacement: new_ident.to_string(),
                });
            }
        }
        if !edits.is_empty() {
            planned_edits.insert(path.clone(), edits);
        }
    }

    // Pass 2: Apply edits and verify 100% comment & string-literal preservation.
    let mut file_patches: BTreeMap<String, FilePatch> = BTreeMap::new();
    let mut updated_files: BTreeMap<String, String> = BTreeMap::new();
    let mut total_edits: usize = 0;
    let mut all_preserved = true;

    for (path, source) in files {
        if let Some(edits) = planned_edits.get(path) {
            let updated_source = apply_text_edits(source, edits)?;
            if collect_protected_slices(source) != collect_protected_slices(&updated_source) {
                all_preserved = false;
            }
            total_edits += edits.len();
            file_patches.insert(
                path.clone(),
                FilePatch {
                    path: path.clone(),
                    edits: edits.clone(),
                    updated_source: updated_source.clone(),
                },
            );
            updated_files.insert(path.clone(), updated_source);
        } else {
            updated_files.insert(path.clone(), source.clone());
        }
    }

    Ok(RefactorPatchSet {
        old_ident: old_ident.to_string(),
        new_ident: new_ident.to_string(),
        file_patches,
        updated_files,
        total_edits,
        comments_and_strings_preserved: all_preserved,
    })
}

// ============================================================================
// 2. Reachability DFS Dead-Code & Unused-Bind Pruning
// ============================================================================

#[derive(Debug, Clone)]
struct TopLevelItem {
    name: String,
    kind: TopLevelItemKind,
    span_start: usize,
    span_end: usize,
    references: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TopLevelItemKind {
    TopBind,
    PrivateDecide,
    PublicDecide,
    OtherDecl,
}

/// Runs deterministic reachability DFS from `entrypoints` over `source` to
/// identify unused top-level `bind` imports and unreachable module-private
/// `decide` functions (`decide _name(...)`), returning exact removal edits
/// and the pruned source.
pub fn prune_unused_binds_and_dead_fns(
    source: &str,
    entrypoints: &BTreeSet<String>,
) -> DeadCodePruneReport {
    let tokens = scan_p1_tokens(source);
    let items = extract_top_level_items(source, &tokens);

    // Build deterministic adjacency map: symbol -> referenced identifiers.
    let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for item in &items {
        let entry = adj.entry(item.name.clone()).or_default();
        for dep in &item.references {
            entry.insert(dep.clone());
        }
    }

    // Explicit-stack DFS from `entrypoints` (zero recursion limit risk).
    let mut reachable: BTreeSet<String> = BTreeSet::new();
    let mut stack: Vec<String> = Vec::new();
    for ep in entrypoints {
        if reachable.insert(ep.clone()) {
            stack.push(ep.clone());
        }
    }

    while let Some(current) = stack.pop() {
        if let Some(neighbors) = adj.get(&current) {
            for next in neighbors {
                if reachable.insert(next.clone()) {
                    stack.push(next.clone());
                }
            }
        }
    }

    // Collect unused `bind` items and unreachable private `decide` items.
    let mut unused_binds = Vec::new();
    let mut dead_private_decides = Vec::new();
    let mut pruned_items = Vec::new();
    let mut removal_edits = Vec::new();

    for item in &items {
        if reachable.contains(&item.name) {
            continue;
        }
        match item.kind {
            TopLevelItemKind::TopBind => {
                let (rm_start, rm_end) =
                    expand_removal_span(source, item.span_start, item.span_end);
                let edit = TextEdit {
                    start: rm_start,
                    end: rm_end,
                    replacement: String::new(),
                };
                unused_binds.push(item.name.clone());
                removal_edits.push(edit.clone());
                pruned_items.push(PrunedItem {
                    name: item.name.clone(),
                    kind: PrunedItemKind::UnusedBind,
                    edit,
                });
            }
            TopLevelItemKind::PrivateDecide => {
                let (rm_start, rm_end) =
                    expand_removal_span(source, item.span_start, item.span_end);
                let edit = TextEdit {
                    start: rm_start,
                    end: rm_end,
                    replacement: String::new(),
                };
                dead_private_decides.push(item.name.clone());
                removal_edits.push(edit.clone());
                pruned_items.push(PrunedItem {
                    name: item.name.clone(),
                    kind: PrunedItemKind::UnreachablePrivateDecide,
                    edit,
                });
            }
            TopLevelItemKind::PublicDecide | TopLevelItemKind::OtherDecl => {}
        }
    }

    let pruned_source = match apply_text_edits(source, &removal_edits) {
        Ok(s) => s,
        Err(_) => source.to_string(),
    };

    DeadCodePruneReport {
        entrypoints: entrypoints.clone(),
        reachable_symbols: reachable,
        unused_binds,
        dead_private_decides,
        pruned_items,
        removal_edits,
        pruned_source,
    }
}

fn is_code_token(tok: &LexToken) -> bool {
    tok.kind != LexTokenKind::Whitespace && tok.kind != LexTokenKind::Comment
}

fn next_code_index(tokens: &[LexToken], mut idx: usize) -> Option<usize> {
    while idx < tokens.len() {
        if is_code_token(&tokens[idx]) {
            return Some(idx);
        }
        idx += 1;
    }
    None
}

fn extract_top_level_items(source: &str, tokens: &[LexToken]) -> Vec<TopLevelItem> {
    let mut items = Vec::new();
    let mut brace_depth: usize = 0;
    let mut i: usize = 0;

    while i < tokens.len() {
        let tok = tokens[i];
        let text = &source[tok.start..tok.end];

        if tok.kind == LexTokenKind::Punct {
            if text == "{" {
                brace_depth += 1;
            } else if text == "}" {
                brace_depth = brace_depth.saturating_sub(1);
            }
            i += 1;
            continue;
        }

        if brace_depth == 0 && tok.kind == LexTokenKind::Ident {
            if text == "bind" {
                let (item_opt, next_i) = parse_top_bind_item(source, tokens, i);
                if let Some(item) = item_opt {
                    items.push(item);
                }
                i = next_i;
                continue;
            }
            if text == "decide"
                || text == "fn"
                || text == "always"
                || text == "keep"
                || text == "never"
            {
                let (item_opt, next_i) = parse_top_block_decl(source, tokens, i, text);
                if let Some(item) = item_opt {
                    items.push(item);
                }
                i = next_i;
                continue;
            }
        }

        i += 1;
    }

    items
}

fn parse_top_bind_item(
    source: &str,
    tokens: &[LexToken],
    kw_idx: usize,
) -> (Option<TopLevelItem>, usize) {
    let span_start = tokens[kw_idx].start;
    let Some(name_idx) = next_code_index(tokens, kw_idx + 1) else {
        return (None, kw_idx + 1);
    };

    // Determine end of the top-level `bind` statement: extends until a newline at
    // delimiter depth 0 (or EOF).
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut brace_depth: usize = 0;
    let mut end_idx = name_idx;
    let mut scan = kw_idx + 1;

    while scan < tokens.len() {
        let t = tokens[scan];
        let s = &source[t.start..t.end];
        if t.kind == LexTokenKind::Whitespace
            && paren_depth == 0
            && bracket_depth == 0
            && brace_depth == 0
            && s.contains('\n')
        {
            break;
        }
        if t.kind == LexTokenKind::Punct {
            match s {
                "(" => paren_depth += 1,
                ")" => paren_depth = paren_depth.saturating_sub(1),
                "[" => bracket_depth += 1,
                "]" => bracket_depth = bracket_depth.saturating_sub(1),
                "{" => brace_depth += 1,
                "}" => brace_depth = brace_depth.saturating_sub(1),
                _ => {}
            }
        }
        if is_code_token(&t) {
            end_idx = scan;
        }
        scan += 1;
    }

    let span_end = tokens[end_idx].end;

    // Look for `=` between `kw_idx + 1` and `end_idx`.
    let mut eq_idx: Option<usize> = None;
    let mut k = kw_idx + 1;
    while k <= end_idx {
        if tokens[k].kind == LexTokenKind::Punct && &source[tokens[k].start..tokens[k].end] == "=" {
            eq_idx = Some(k);
            break;
        }
        k += 1;
    }

    let mut bound_name = String::new();
    let mut refs = BTreeSet::new();

    if let Some(eq_pos) = eq_idx {
        // `bind <name> = <rhs>`
        if tokens[name_idx].kind == LexTokenKind::Ident {
            bound_name = source[tokens[name_idx].start..tokens[name_idx].end].to_string();
        }
        let mut r = eq_pos + 1;
        while r <= end_idx {
            if tokens[r].kind == LexTokenKind::Ident {
                let lex = &source[tokens[r].start..tokens[r].end];
                if !is_p1_reserved_keyword(lex) && lex != "_" {
                    refs.insert(lex.to_string());
                }
            }
            r += 1;
        }
    } else {
        // Path-style import: `bind std.math.sin` -> bound name is last segment `sin`.
        let mut last_ident = String::new();
        let mut r = kw_idx + 1;
        while r <= end_idx {
            if tokens[r].kind == LexTokenKind::Ident {
                let lex = &source[tokens[r].start..tokens[r].end];
                if !is_p1_reserved_keyword(lex) && lex != "_" {
                    last_ident = lex.to_string();
                }
            }
            r += 1;
        }
        bound_name = last_ident;
    }

    let next_i = scan;
    if bound_name.is_empty() || bound_name == "_" {
        return (None, next_i);
    }

    (
        Some(TopLevelItem {
            name: bound_name,
            kind: TopLevelItemKind::TopBind,
            span_start,
            span_end,
            references: refs,
        }),
        next_i,
    )
}

fn parse_top_block_decl(
    source: &str,
    tokens: &[LexToken],
    kw_idx: usize,
    kw_text: &str,
) -> (Option<TopLevelItem>, usize) {
    let span_start = tokens[kw_idx].start;
    let Some(name_idx) = next_code_index(tokens, kw_idx + 1) else {
        return (None, kw_idx + 1);
    };
    if tokens[name_idx].kind != LexTokenKind::Ident {
        return (None, name_idx + 1);
    }
    let name = source[tokens[name_idx].start..tokens[name_idx].end].to_string();

    // Advance until opening `{` of the declaration body, then match to its closing `}`.
    let mut scan = name_idx + 1;
    let mut found_open_brace = false;
    let mut depth: usize = 0;
    let mut close_brace_idx = name_idx;

    while scan < tokens.len() {
        let t = tokens[scan];
        if t.kind == LexTokenKind::Punct {
            let s = &source[t.start..t.end];
            if s == "{" {
                found_open_brace = true;
                depth += 1;
            } else if s == "}" && found_open_brace {
                depth -= 1;
                if depth == 0 {
                    close_brace_idx = scan;
                    scan += 1;
                    break;
                }
            }
        }
        scan += 1;
    }

    if !found_open_brace {
        return (None, scan);
    }

    let span_end = tokens[close_brace_idx].end;

    // Collect referenced identifiers inside signature + body (excluding self name).
    let mut refs = BTreeSet::new();
    let mut r = name_idx + 1;
    while r <= close_brace_idx {
        if tokens[r].kind == LexTokenKind::Ident {
            let lex = &source[tokens[r].start..tokens[r].end];
            if lex != name && !is_p1_reserved_keyword(lex) && lex != "_" {
                refs.insert(lex.to_string());
            }
        }
        r += 1;
    }

    let kind = if kw_text == "decide" {
        if is_private_identifier(&name) {
            TopLevelItemKind::PrivateDecide
        } else {
            TopLevelItemKind::PublicDecide
        }
    } else {
        TopLevelItemKind::OtherDecl
    };

    (
        Some(TopLevelItem {
            name,
            kind,
            span_start,
            span_end,
            references: refs,
        }),
        scan,
    )
}

/// Expands `[start, end)` to consume leading horizontal indentation on its own
/// line and one trailing newline if the item occupies complete line(s), avoiding
/// orphaned blank lines without touching any adjacent comments or items.
fn expand_removal_span(source: &str, start: usize, end: usize) -> (usize, usize) {
    let bytes = source.as_bytes();
    let mut rm_start = start;
    let mut line_start = start;
    while line_start > 0 && bytes[line_start - 1] != b'\n' {
        line_start -= 1;
    }
    let only_ws_before = bytes[line_start..start]
        .iter()
        .all(|b| *b == b' ' || *b == b'\t');
    if only_ws_before {
        rm_start = line_start;
    }

    let mut rm_end = end;
    let mut after = end;
    while after < bytes.len() && (bytes[after] == b' ' || bytes[after] == b'\t') {
        after += 1;
    }
    if after < bytes.len() && bytes[after] == b'\r' {
        after += 1;
    }
    if after < bytes.len() && bytes[after] == b'\n' {
        rm_end = after + 1;
    }

    (rm_start, rm_end)
}

// ============================================================================
// 3. Pure Function Extraction Refactoring
// ============================================================================

/// Extracts the pure expression at UTF-8 byte span `expr_span` (`(start, end)`)
/// into a new pure P-1 function `new_fn_name` parameterized by `free_vars`
/// (`(param_name, param_type)`) returning `ret_ty`, replacing `expr_span` with
/// the call `new_fn_name(arg1, arg2, ...)`.
///
/// Invariants:
///
///   Validates UTF-8 char boundaries, non-empty expression, and balanced delimiters.
///
///   Rejects spans that split a comment or string literal (`E-REFACTOR-SPLIT-LITERAL`).
///
///   Rejects reserved P-1 keywords (`E-REFACTOR-RESERVED-KEYWORD`) and existing
///   symbol collisions (`E-REFACTOR-COLLISION`).
///
///   Rejects impure expressions containing state transitions (`<-`, `+=`, `-=`)
///   or loop control jumps (`break`, `continue`) (`E-REFACTOR-IMPURE-EXPR`).
///
///   Preserves 100% of comments and string literals verbatim.
pub fn extract_pure_function_refactor(
    source: &str,
    expr_span: (usize, usize),
    new_fn_name: &str,
    free_vars: &[(String, String)],
    ret_ty: &str,
) -> Result<String, String> {
    let (span_start, span_end) = expr_span;

    if span_start >= span_end || span_end > source.len() {
        return Err(format!(
            "{ERR_E_REFACTOR_INVALID_SPAN}: expression span {}..{} is invalid for source len {}",
            span_start,
            span_end,
            source.len()
        ));
    }
    if !source.is_char_boundary(span_start) || !source.is_char_boundary(span_end) {
        return Err(format!(
            "{ERR_E_REFACTOR_INVALID_SPAN}: expression span {}..{} is not on UTF-8 char boundaries",
            span_start, span_end
        ));
    }

    if !is_valid_p1_identifier(new_fn_name) {
        return Err(format!(
            "{ERR_E_REFACTOR_INVALID_IDENT}: extracted function name `{new_fn_name}` is not a valid P-1 identifier"
        ));
    }
    if is_p1_reserved_keyword(new_fn_name) {
        return Err(format!(
            "{ERR_E_REFACTOR_RESERVED_KEYWORD}: extracted function name `{new_fn_name}` is a reserved P-1 keyword"
        ));
    }

    let trimmed_ret_ty = ret_ty.trim();
    if trimmed_ret_ty.is_empty() {
        return Err(format!(
            "{ERR_E_REFACTOR_INVALID_TYPE}: return type cannot be empty"
        ));
    }

    // Validate `free_vars` names and types, ensuring zero duplicate parameters.
    let mut seen_params: BTreeSet<String> = BTreeSet::new();
    for (var_name, var_ty) in free_vars {
        if !is_valid_p1_identifier(var_name) {
            return Err(format!(
                "{ERR_E_REFACTOR_INVALID_IDENT}: parameter `{var_name}` is not a valid P-1 identifier"
            ));
        }
        if is_p1_reserved_keyword(var_name) {
            return Err(format!(
                "{ERR_E_REFACTOR_RESERVED_KEYWORD}: parameter `{var_name}` is a reserved P-1 keyword"
            ));
        }
        if !seen_params.insert(var_name.clone()) {
            return Err(format!(
                "{ERR_E_REFACTOR_COLLISION}: duplicate parameter `{var_name}` in extracted function"
            ));
        }
        if var_ty.trim().is_empty() {
            return Err(format!(
                "{ERR_E_REFACTOR_INVALID_TYPE}: parameter `{var_name}` has an empty type"
            ));
        }
    }

    // Verify no collision with any existing code identifier and verify `expr_span`
    // does not slice into the middle of any comment or string literal.
    let source_tokens = scan_p1_tokens(source);
    for tok in &source_tokens {
        if tok.kind == LexTokenKind::Ident && &source[tok.start..tok.end] == new_fn_name {
            return Err(format!(
                "{ERR_E_REFACTOR_COLLISION}: function name `{new_fn_name}` already exists at byte {}",
                tok.start
            ));
        }
        if tok.kind == LexTokenKind::Comment || tok.kind == LexTokenKind::StringLit {
            let starts_inside = span_start > tok.start && span_start < tok.end;
            let ends_inside = span_end > tok.start && span_end < tok.end;
            if starts_inside || ends_inside {
                return Err(format!(
                    "{ERR_E_REFACTOR_SPLIT_LITERAL}: expression span {}..{} splits protected token {}..{}",
                    span_start, span_end, tok.start, tok.end
                ));
            }
        }
    }

    // Narrow to trimmed expression sub-span so surrounding whitespace stays intact.
    let raw_slice = &source[span_start..span_end];
    let lead_ws = raw_slice.len() - raw_slice.trim_start().len();
    let trail_ws = raw_slice.len() - raw_slice.trim_end().len();
    let trim_start = span_start + lead_ws;
    let trim_end = span_end.saturating_sub(trail_ws);
    if trim_start >= trim_end {
        return Err(format!(
            "{ERR_E_REFACTOR_EMPTY_EXPR}: expression span contains only whitespace"
        ));
    }
    let expr_src = &source[trim_start..trim_end];

    // Verify delimiter balance and purity of `expr_src`.
    validate_pure_expression(expr_src)?;

    // Build call expression and pure function definition.
    let mut call_args = String::new();
    let mut param_list = String::new();
    for (idx, (var_name, var_ty)) in free_vars.iter().enumerate() {
        if idx > 0 {
            call_args.push_str(", ");
            param_list.push_str(", ");
        }
        call_args.push_str(var_name);
        param_list.push_str(var_name);
        param_list.push_str(": ");
        param_list.push_str(var_ty.trim());
    }

    let call_expr = format!("{new_fn_name}({call_args})");
    let replaced = apply_text_edits(
        source,
        &[TextEdit {
            start: trim_start,
            end: trim_end,
            replacement: call_expr,
        }],
    )?;

    let mut fn_def = String::new();
    fn_def.push_str("fn ");
    fn_def.push_str(new_fn_name);
    fn_def.push('(');
    fn_def.push_str(&param_list);
    fn_def.push_str(") -> ");
    fn_def.push_str(trimmed_ret_ty);
    fn_def.push_str(" {\n");
    for line in expr_src.split('\n') {
        fn_def.push_str("  ");
        fn_def.push_str(line);
        fn_def.push('\n');
    }
    fn_def.push_str("}\n");

    let mut result = replaced;
    if !result.ends_with('\n') {
        result.push('\n');
    }
    if !result.ends_with("\n\n") {
        result.push('\n');
    }
    result.push_str(&fn_def);
    Ok(result)
}

fn validate_pure_expression(expr_src: &str) -> Result<(), String> {
    let tokens = scan_p1_tokens(expr_src);
    let mut paren_depth: i64 = 0;
    let mut bracket_depth: i64 = 0;
    let mut brace_depth: i64 = 0;

    for tok in tokens {
        let text = &expr_src[tok.start..tok.end];
        match tok.kind {
            LexTokenKind::Punct => match text {
                "(" => paren_depth += 1,
                ")" => {
                    paren_depth -= 1;
                    if paren_depth < 0 {
                        return Err(format!(
                            "{ERR_E_REFACTOR_UNBALANCED_EXPR}: unmatched `)` in extracted expression"
                        ));
                    }
                }
                "[" => bracket_depth += 1,
                "]" => {
                    bracket_depth -= 1;
                    if bracket_depth < 0 {
                        return Err(format!(
                            "{ERR_E_REFACTOR_UNBALANCED_EXPR}: unmatched `]` in extracted expression"
                        ));
                    }
                }
                "{" => brace_depth += 1,
                "}" => {
                    brace_depth -= 1;
                    if brace_depth < 0 {
                        return Err(format!(
                            "{ERR_E_REFACTOR_UNBALANCED_EXPR}: unmatched `}}` in extracted expression"
                        ));
                    }
                }
                "<-" | "+=" | "-=" => {
                    return Err(format!(
                        "{ERR_E_REFACTOR_IMPURE_EXPR}: state transition operator `{text}` cannot be extracted into a pure function"
                    ));
                }
                _ => {}
            },
            LexTokenKind::Ident => {
                if text == "break" || text == "continue" {
                    return Err(format!(
                        "{ERR_E_REFACTOR_IMPURE_EXPR}: loop control `{text}` cannot be extracted into a pure function"
                    ));
                }
            }
            LexTokenKind::Comment
            | LexTokenKind::StringLit
            | LexTokenKind::NumberLit
            | LexTokenKind::Whitespace => {}
        }
    }

    if paren_depth != 0 || bracket_depth != 0 || brace_depth != 0 {
        return Err(format!(
            "{ERR_E_REFACTOR_UNBALANCED_EXPR}: extracted expression has unbalanced delimiters"
        ));
    }

    Ok(())
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_rename_preserves_all_comments_and_strings() {
        let mut files = BTreeMap::new();
        files.insert(
            "ledger.gift".to_string(),
            "\
/// Computes compute_fee for ledger settlement.
// NOTE: do not touch compute_fee in comments
decide settle(amount: Int) -> Int {
  bind label = \"compute_fee\"
  bind raw = r#\"compute_fee\"#
  bind multi = \"\"\"
compute_fee stays literal
\"\"\"
  bind compute_fee_v2 = compute_fee(amount)
  compute_fee_v2
}
"
            .to_string(),
        );
        files.insert(
            "pricing.gift".to_string(),
            "\
fn compute_fee(x: Int) -> Int {
  x + 5
}
"
            .to_string(),
        );

        let patch = workspace_rename_symbol(&files, "compute_fee", "calculate_fee")
            .expect("rename must succeed");

        assert_eq!(patch.total_edits, 2);
        assert!(patch.comments_and_strings_preserved);
        assert_eq!(patch.file_patches.len(), 2);

        let ledger = &patch.updated_files["ledger.gift"];
        assert!(ledger.contains("/// Computes compute_fee for ledger settlement."));
        assert!(ledger.contains("// NOTE: do not touch compute_fee in comments"));
        assert!(ledger.contains("bind label = \"compute_fee\""));
        assert!(ledger.contains("bind raw = r#\"compute_fee\"#"));
        assert!(ledger.contains("compute_fee stays literal"));
        assert!(ledger.contains("bind compute_fee_v2 = calculate_fee(amount)"));

        let pricing = &patch.updated_files["pricing.gift"];
        assert!(pricing.contains("fn calculate_fee(x: Int) -> Int"));
    }

    #[test]
    fn workspace_rename_rejects_reserved_p1_keywords_and_wildcard() {
        let mut files = BTreeMap::new();
        files.insert(
            "main.gift".to_string(),
            "fn alpha(x: Int) -> Int { x }\n".to_string(),
        );

        for kw in [
            "decide", "bind", "when", "within", "round", "break", "continue",
        ] {
            let err = workspace_rename_symbol(&files, "alpha", kw)
                .expect_err("reserved P-1 keyword must be rejected");
            assert!(err.contains(ERR_E_REFACTOR_RESERVED_KEYWORD));
        }

        let wild_err = workspace_rename_symbol(&files, "alpha", "_")
            .expect_err("wildcard `_` must be rejected");
        assert!(wild_err.contains(ERR_E_REFACTOR_INVALID_IDENT));
    }

    #[test]
    fn workspace_rename_rejects_cross_file_collision() {
        let mut files = BTreeMap::new();
        files.insert(
            "a.gift".to_string(),
            "fn alpha(x: Int) -> Int { x + 1 }\n".to_string(),
        );
        files.insert(
            "b.gift".to_string(),
            "fn beta(y: Int) -> Int { y + 2 }\n".to_string(),
        );

        let err = workspace_rename_symbol(&files, "alpha", "beta")
            .expect_err("collision with existing symbol must fail");
        assert!(err.contains(ERR_E_REFACTOR_COLLISION));
        assert!(err.contains("b.gift"));
    }

    #[test]
    fn prune_unused_binds_and_unreachable_private_decides_exact_edits() {
        let src = "\
// Keep top-level doc comment
bind used_const = std.math.scale
bind unused_mod = std.crypto.hash
bind dead_only_bind = std.legacy.old

decide main(x: Int) -> Int {
  _live_helper(x)
}

decide public_api(x: Int) -> Int {
  x + 1
}

decide _live_helper(v: Int) -> Int {
  v + used_const
}

decide _dead_outer(v: Int) -> Int {
  _dead_inner(v) + dead_only_bind
}

decide _dead_inner(v: Int) -> Int {
  v * 2
}
";
        let mut entrypoints = BTreeSet::new();
        entrypoints.insert("main".to_string());

        let report = prune_unused_binds_and_dead_fns(src, &entrypoints);

        assert_eq!(
            report.unused_binds,
            vec!["unused_mod".to_string(), "dead_only_bind".to_string()]
        );
        assert_eq!(
            report.dead_private_decides,
            vec!["_dead_outer".to_string(), "_dead_inner".to_string()]
        );
        assert_eq!(report.removal_edits.len(), 4);
        assert!(
            report
                .pruned_source
                .contains("// Keep top-level doc comment")
        );
        assert!(
            report
                .pruned_source
                .contains("bind used_const = std.math.scale")
        );
        assert!(report.pruned_source.contains("decide main(x: Int) -> Int"));
        assert!(
            report
                .pruned_source
                .contains("decide public_api(x: Int) -> Int")
        );
        assert!(
            report
                .pruned_source
                .contains("decide _live_helper(v: Int) -> Int")
        );
        assert!(!report.pruned_source.contains("unused_mod"));
        assert!(!report.pruned_source.contains("dead_only_bind"));
        assert!(!report.pruned_source.contains("_dead_outer"));
        assert!(!report.pruned_source.contains("_dead_inner"));
    }

    #[test]
    fn prune_handles_mutually_recursive_private_decides_deterministically() {
        let src = "\
decide entry(n: Int) -> Int {
  _ping(n)
}

decide _ping(n: Int) -> Int {
  _pong(n)
}

decide _pong(n: Int) -> Int {
  _ping(n)
}

decide _dead_a(n: Int) -> Int {
  _dead_b(n)
}

decide _dead_b(n: Int) -> Int {
  _dead_a(n)
}
";
        let mut entrypoints = BTreeSet::new();
        entrypoints.insert("entry".to_string());

        let report = prune_unused_binds_and_dead_fns(src, &entrypoints);
        assert!(report.unused_binds.is_empty());
        assert_eq!(
            report.dead_private_decides,
            vec!["_dead_a".to_string(), "_dead_b".to_string()]
        );
        assert!(report.reachable_symbols.contains("_ping"));
        assert!(report.reachable_symbols.contains("_pong"));

        // Verify idempotence: running prune again produces zero edits.
        let second = prune_unused_binds_and_dead_fns(&report.pruned_source, &entrypoints);
        assert!(second.removal_edits.is_empty());
        assert_eq!(second.pruned_source, report.pruned_source);
    }

    #[test]
    fn extract_pure_function_refactor_rewrites_callsite_and_emits_fn() {
        let src = "\
// Pricing rule comment: \"base * rate + fee\"
decide quote(base: Int, rate: Int, fee: Int) -> Int {
  bind tag = \"base * rate + fee\"
  bind total = base * rate + fee
  total
}
";
        let expr = "base * rate + fee";
        let needle = "bind total = ";
        let expr_start = src.find(needle).expect("needle present") + needle.len();
        let expr_end = expr_start + expr.len();

        let free_vars = vec![
            ("base".to_string(), "Int".to_string()),
            ("rate".to_string(), "Int".to_string()),
            ("fee".to_string(), "Int".to_string()),
        ];

        let refactored = extract_pure_function_refactor(
            src,
            (expr_start, expr_end),
            "_calc_total",
            &free_vars,
            "Int",
        )
        .expect("extraction must succeed");

        assert!(refactored.contains("// Pricing rule comment: \"base * rate + fee\""));
        assert!(refactored.contains("bind tag = \"base * rate + fee\""));
        assert!(refactored.contains("bind total = _calc_total(base, rate, fee)"));
        assert!(refactored.contains(
            "fn _calc_total(base: Int, rate: Int, fee: Int) -> Int {\n  base * rate + fee\n}"
        ));
    }

    #[test]
    fn extract_pure_function_rejects_collision_impure_and_split_literal() {
        let src = "\
decide run(acc: Int) -> Int {
  bind msg = \"hello world\"
  acc += 1
  acc
}
";
        // Collision with existing symbol `run`
        let acc_pos = src.rfind("acc").expect("acc present");
        let collision_err = extract_pure_function_refactor(
            src,
            (acc_pos, acc_pos + 3),
            "run",
            &[("acc".to_string(), "Int".to_string())],
            "Int",
        )
        .expect_err("collision must fail");
        assert!(collision_err.contains(ERR_E_REFACTOR_COLLISION));

        // Impure transition operator `+=`
        let impure_start = src.find("acc += 1").expect("impure present");
        let impure_err = extract_pure_function_refactor(
            src,
            (impure_start, impure_start + "acc += 1".len()),
            "_bump",
            &[("acc".to_string(), "Int".to_string())],
            "Int",
        )
        .expect_err("impure expression must fail");
        assert!(impure_err.contains(ERR_E_REFACTOR_IMPURE_EXPR));

        // Splitting inside string literal `"hello world"`
        let lit_start = src.find("hello").expect("literal present");
        let split_err =
            extract_pure_function_refactor(src, (lit_start, lit_start + 5), "_greet", &[], "Str")
                .expect_err("splitting string literal must fail");
        assert!(split_err.contains(ERR_E_REFACTOR_SPLIT_LITERAL));
    }

    #[test]
    fn large_workspace_rename_is_deterministic_across_25_files() {
        let mut files = BTreeMap::new();
        for idx in 0..25usize {
            let path = format!("pkg/mod_{idx:02}.gift");
            let body = format!(
                "// legacy_sym comment {idx}\nfn f_{idx:02}(x: Int) -> Int {{\n  legacy_sym(x)\n}}\n"
            );
            files.insert(path, body);
        }

        let patch = workspace_rename_symbol(&files, "legacy_sym", "modern_sym")
            .expect("25-file rename must succeed");
        assert_eq!(patch.total_edits, 25);
        assert_eq!(patch.file_patches.len(), 25);
        assert!(patch.comments_and_strings_preserved);
        for idx in 0..25usize {
            let path = format!("pkg/mod_{idx:02}.gift");
            let updated = &patch.updated_files[&path];
            assert!(updated.contains(&format!("// legacy_sym comment {idx}")));
            assert!(updated.contains("modern_sym(x)"));
        }
    }
}
