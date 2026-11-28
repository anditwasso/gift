// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
//! Pure safe Rust 2024 JSON-RPC 2.0 stdio Language Server (`gift lsp`) wired to
//! `gift_v1_frontend` (Unified Gift FE-07 + legacy IR compatibility).
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`-clean (zero `unsafe` blocks)
//! - Zero external crates beyond `std` and `gift_v1_frontend`
//! - Strictly deterministic `BTreeMap` document store (zero `HashMap`)
//! - Real `Content-Length: N\r\n\r\n` LSP framing over any `BufRead`/`Write`

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, Read, Write};
use std::str::FromStr;
use std::sync::{Mutex, OnceLock};

use lsp_types::{
    CodeActionProviderCapability, CompletionItem, CompletionItemKind, CompletionOptions,
    Diagnostic, DiagnosticSeverity, Documentation, Hover, HoverContents, HoverProviderCapability,
    InitializeResult, InlayHint, InlayHintKind, InlayHintLabel, InlayHintTooltip, Location,
    MarkupContent, MarkupKind, NumberOrString, OneOf, ParameterInformation, ParameterLabel,
    Position, PublishDiagnosticsParams, Range, RenameOptions, ServerCapabilities, ServerInfo,
    SignatureHelp, SignatureHelpOptions, SignatureInformation, TextDocumentSyncCapability,
    TextDocumentSyncKind, TextEdit, Uri,
};
use serde::Serialize;
use serde_json::{Value, json};

/// Maximum allowed incoming LSP message body size (16 MiB).
pub const MAX_LSP_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// Maximum allowed byte length of a single LSP header line (including CRLF).
pub const MAX_LSP_HEADER_LINE_BYTES: usize = 8_192;

/// Maximum allowed number of LSP header lines per frame (including leading blank lines).
pub const MAX_LSP_HEADER_COUNT: usize = 64;

/// Maximum number of historical revision snapshots retained per document in `IncrementalLspDb`.
pub const MAX_REVISION_HISTORY: usize = 64;

/// Maximum number of simultaneously open documents retained in `IncrementalLspDb` (LRU eviction).
pub const MAX_OPEN_DOCUMENTS: usize = 512;

/// Default indentation width (spaces) used by `format_gift_source`.
pub const DEFAULT_LSP_FORMAT_INDENT_SPACES: usize = 4;

/// Default target-derived stack frame bound in bytes (16 KiB compatibility default).
pub const DEFAULT_TARGET_DERIVED_STACK_BOUND_BYTES: usize = 16_384;

/// Configurable thresholds and limits for `LspServer`, `IncrementalLspDb`, and LSP framing.
///
/// Defaults preserve backwards compatibility with the canonical `MAX_LSP_*` / `MAX_*` constants
/// and target-derived stack bound defaults.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct LspServerConfig {
    pub max_message_bytes: usize,
    pub max_header_line_bytes: usize,
    pub max_header_count: usize,
    pub max_revision_history: usize,
    pub max_open_documents: usize,
    pub format_indent_spaces: usize,
    /// Target-derived stack frame bound in bytes (defaults to `DEFAULT_TARGET_DERIVED_STACK_BOUND_BYTES`).
    pub target_derived_stack_bound_bytes: usize,
}

impl Default for LspServerConfig {
    fn default() -> Self {
        Self {
            max_message_bytes: MAX_LSP_MESSAGE_BYTES,
            max_header_line_bytes: MAX_LSP_HEADER_LINE_BYTES,
            max_header_count: MAX_LSP_HEADER_COUNT,
            max_revision_history: MAX_REVISION_HISTORY,
            max_open_documents: MAX_OPEN_DOCUMENTS,
            format_indent_spaces: DEFAULT_LSP_FORMAT_INDENT_SPACES,
            target_derived_stack_bound_bytes: DEFAULT_TARGET_DERIVED_STACK_BOUND_BYTES,
        }
    }
}

/// Kind of a deterministic IDE completion candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum LspCompletionKind {
    Field,
    Method,
    EnumMember,
    Keyword,
    Type,
}

/// A single deterministic completion item produced by `IncrementalLspDb::complete_at_position`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LspCompletionItem {
    pub label: String,
    pub kind: LspCompletionKind,
    pub detail: String,
    pub insert_text: String,
    pub documentation: Option<String>,
}

impl LspCompletionItem {
    pub fn new(
        label: impl Into<String>,
        kind: LspCompletionKind,
        detail: impl Into<String>,
        insert_text: impl Into<String>,
        documentation: Option<String>,
    ) -> Self {
        Self {
            label: label.into(),
            kind,
            detail: detail.into(),
            insert_text: insert_text.into(),
            documentation,
        }
    }

    /// Converts this deterministic completion candidate into an LSP 3.17 `CompletionItem`.
    pub fn into_lsp_types(self) -> CompletionItem {
        let kind = match self.kind {
            LspCompletionKind::Field => CompletionItemKind::FIELD,
            LspCompletionKind::Method => CompletionItemKind::METHOD,
            LspCompletionKind::EnumMember => CompletionItemKind::ENUM_MEMBER,
            LspCompletionKind::Keyword => CompletionItemKind::KEYWORD,
            LspCompletionKind::Type => CompletionItemKind::STRUCT,
        };
        CompletionItem {
            label: self.label,
            kind: Some(kind),
            detail: Some(self.detail),
            documentation: self.documentation.map(Documentation::String),
            insert_text: Some(self.insert_text),
            ..CompletionItem::default()
        }
    }
}

/// Bounded historical revision snapshot retained per document in `IncrementalLspDb`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionSnapshot {
    pub revision: u64,
    pub content_digest: u64,
    pub interface_digest: u64,
}

/// A single diagnostic produced for a Gift v1 source document.
///
/// `line` and `col` are 0-based (matching LSP `Position`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LspDiagnostic {
    pub line: usize,
    pub col: usize,
    pub code: String,
    pub message: String,
}

impl LspDiagnostic {
    pub fn new(
        line: usize,
        col: usize,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            line,
            col,
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Pluggable diagnostic checker signature for `LspServer`.
pub type DocumentCheckFn = fn(&str) -> Vec<LspDiagnostic>;

// ============================================================================
// Function-Body-Level Incremental Query Graph & Early-Cutoff Database
// ============================================================================

/// Deterministic telemetry counters for `IncrementalLspDb`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IncrementalMetrics {
    /// Number of updates that preserved `interface_digest` and skipped downstream rechecks.
    pub early_cutoff_hits: u64,
    /// Number of cache hits (exact document reuse and unchanged function-body reuse).
    pub cache_hits: u64,
    /// Number of function-body-level incremental rechecks performed.
    pub incremental_rechecks: u64,
    /// Number of full document rechecks performed (initial open or interface change).
    pub full_rechecks: u64,
    /// Number of downstream dependent module rechecks triggered by interface changes.
    pub downstream_rechecks: u64,
    /// Number of documents explicitly closed and freed via `close_document` / `didClose`.
    pub closed_documents: u64,
    /// Number of least-recently-used documents evicted when exceeding `MAX_OPEN_DOCUMENTS`.
    pub evicted_documents: u64,
}

/// Per-document deterministic query-graph state tracked by `IncrementalLspDb`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentQueryState {
    pub uri: String,
    pub revision: u64,
    pub content_digest: u64,
    pub interface_digest: u64,
    pub fn_body_digests: BTreeMap<String, u64>,
    pub cached_diagnostics: Vec<LspDiagnostic>,
    pub fn_diagnostics: BTreeMap<String, Vec<LspDiagnostic>>,
    pub top_level_diagnostics: Vec<LspDiagnostic>,
    pub source: String,
    pub structure_balanced: bool,
}

/// Result returned by `IncrementalLspDb::update_document_incremental`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncrementalUpdateOutcome {
    pub uri: String,
    pub revision: u64,
    pub interface_digest: u64,
    pub early_cutoff: bool,
    pub cache_hit: bool,
    pub changed_functions: Vec<String>,
    pub rechecked_dependents: Vec<String>,
    pub diagnostics: Vec<LspDiagnostic>,
}

#[derive(Debug, Clone)]
struct ExtractedFunction {
    name: String,
    start_line: usize,
    end_line: usize,
    full_source: String,
    body_digest: u64,
}

#[derive(Debug, Clone)]
struct DocumentStructure {
    interface_digest: u64,
    fn_body_digests: BTreeMap<String, u64>,
    functions: Vec<ExtractedFunction>,
    non_fn_header: String,
    non_fn_header_lines: usize,
    declared_module: Option<String>,
    imported_modules: BTreeSet<String>,
    balanced: bool,
}

fn deterministic_digest_u64(domain: &[u8], payload: &[u8]) -> u64 {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain);
    hasher.update(&(payload.len() as u64).to_le_bytes());
    hasher.update(payload);
    let hash = hasher.finalize();
    let bytes = hash.as_bytes();
    u64::from_le_bytes([
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
    ])
}

fn push_interface_token(buf: &mut Vec<u8>, tok: &[u8]) {
    if !tok.is_empty() {
        if !buf.is_empty() {
            buf.push(b' ');
        }
        buf.extend_from_slice(tok);
    }
}

fn is_scan_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_scan_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn skip_ws_and_comments(
    bytes: &[u8],
    mut i: usize,
    mut line: usize,
    balanced: &mut bool,
) -> (usize, usize) {
    let len = bytes.len();
    while i < len {
        let ch = bytes[i];
        if ch.is_ascii_whitespace() {
            if ch == b'\n' {
                line += 1;
            }
            i += 1;
            continue;
        }
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let mut depth = 1usize;
            i += 2;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    if bytes[i] == b'\n' {
                        line += 1;
                    }
                    i += 1;
                }
            }
            if depth > 0 {
                *balanced = false;
            }
            continue;
        }
        break;
    }
    (i, line)
}

fn skip_string_literal(bytes: &[u8], start: usize, mut line: usize) -> (usize, usize) {
    let len = bytes.len();
    let mut i = start + 1;
    while i < len {
        let c = bytes[i];
        if c == b'\\' {
            i = (i + 2).min(len);
            continue;
        }
        if c == b'\x22' {
            return (i + 1, line);
        }
        if c == b'\n' {
            line += 1;
        }
        i += 1;
    }
    (len, line)
}

fn scan_module_root_ident(
    src: &str,
    mut i: usize,
    mut line: usize,
    balanced: &mut bool,
) -> Option<String> {
    let bytes = src.as_bytes();
    (i, line) = skip_ws_and_comments(bytes, i, line, balanced);
    let _ = line;
    if i < bytes.len() && is_scan_ident_start(bytes[i]) {
        let start = i;
        while i < bytes.len() && is_scan_ident_continue(bytes[i]) {
            i += 1;
        }
        Some(src[start..i].to_string())
    } else {
        None
    }
}

/// Extracts the deterministic top-level interface fingerprint and per-function body digests.
fn extract_document_structure(src: &str) -> DocumentStructure {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    let mut line: usize = 0;
    let mut brace_depth: usize = 0;
    let mut balanced = true;

    let mut interface_tokens: Vec<u8> = Vec::with_capacity(src.len().min(4096));
    let mut functions: Vec<ExtractedFunction> = Vec::new();
    let mut fn_body_digests: BTreeMap<String, u64> = BTreeMap::new();
    let mut fn_name_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut declared_module: Option<String> = None;
    let mut imported_modules: BTreeSet<String> = BTreeSet::new();

    let mut non_fn_header = String::new();
    let mut non_fn_cursor: usize = 0;
    let mut pending_pub: Option<(usize, usize)> = None;

    while i < len {
        let (next_i, next_line) = skip_ws_and_comments(bytes, i, line, &mut balanced);
        i = next_i;
        line = next_line;
        if i >= len {
            break;
        }

        let ch = bytes[i];

        if ch == b'\x22' {
            pending_pub = None;
            let str_start = i;
            let (str_end, new_line) = skip_string_literal(bytes, i, line);
            push_interface_token(&mut interface_tokens, &bytes[str_start..str_end]);
            i = str_end;
            line = new_line;
            continue;
        }

        if ch == b'{' {
            pending_pub = None;
            brace_depth += 1;
            push_interface_token(&mut interface_tokens, b"{");
            i += 1;
            continue;
        }

        if ch == b'}' {
            pending_pub = None;
            if let Some(d) = brace_depth.checked_sub(1) {
                brace_depth = d;
            } else {
                balanced = false;
            }
            push_interface_token(&mut interface_tokens, b"}");
            i += 1;
            continue;
        }

        if is_scan_ident_start(ch) {
            let tok_start = i;
            let tok_line = line;
            while i < len && is_scan_ident_continue(bytes[i]) {
                i += 1;
            }
            let ident = &src[tok_start..i];

            if brace_depth == 0 && ident == "pub" {
                push_interface_token(&mut interface_tokens, b"pub");
                pending_pub = Some((tok_start, tok_line));
                continue;
            }

            if brace_depth == 0 && (ident == "module" || ident == "use") {
                pending_pub = None;
                push_interface_token(&mut interface_tokens, ident.as_bytes());
                let mut peek_balanced = balanced;
                if let Some(root) = scan_module_root_ident(src, i, line, &mut peek_balanced) {
                    if ident == "module" && declared_module.is_none() {
                        declared_module = Some(root);
                    } else if ident == "use" {
                        imported_modules.insert(root);
                    }
                }
                continue;
            }

            if brace_depth == 0 && (ident == "fn" || ident == "decide") {
                let (fn_start_byte, fn_start_line) =
                    pending_pub.take().unwrap_or((tok_start, tok_line));
                push_interface_token(&mut interface_tokens, ident.as_bytes());

                let (name_i, name_line) = skip_ws_and_comments(bytes, i, line, &mut balanced);
                i = name_i;
                line = name_line;

                if i < len && is_scan_ident_start(bytes[i]) {
                    let name_start = i;
                    while i < len && is_scan_ident_continue(bytes[i]) {
                        i += 1;
                    }
                    let raw_fn_name = src[name_start..i].to_string();
                    push_interface_token(&mut interface_tokens, raw_fn_name.as_bytes());

                    // Scan signature tokens up to opening `{` of the function body
                    let mut found_body_open = false;
                    while i < len {
                        let (sig_i, sig_line) = skip_ws_and_comments(bytes, i, line, &mut balanced);
                        i = sig_i;
                        line = sig_line;
                        if i >= len {
                            break;
                        }
                        let sc = bytes[i];
                        if sc == b'{' {
                            push_interface_token(&mut interface_tokens, b"{");
                            found_body_open = true;
                            i += 1;
                            break;
                        }
                        if sc == b';' {
                            push_interface_token(&mut interface_tokens, b";");
                            i += 1;
                            break;
                        }
                        if sc == b'\x22' {
                            let s0 = i;
                            let (s1, nl) = skip_string_literal(bytes, i, line);
                            push_interface_token(&mut interface_tokens, &bytes[s0..s1]);
                            i = s1;
                            line = nl;
                            continue;
                        }
                        let s0 = i;
                        if is_scan_ident_start(sc) {
                            while i < len && is_scan_ident_continue(bytes[i]) {
                                i += 1;
                            }
                        } else {
                            i += 1;
                        }
                        push_interface_token(&mut interface_tokens, &bytes[s0..i]);
                    }

                    if found_body_open {
                        let body_start_byte = i;
                        let mut local_depth: usize = 1;
                        let mut body_end_byte: Option<usize> = None;

                        while i < len && local_depth > 0 {
                            let bc = bytes[i];
                            if bc == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
                                i += 2;
                                while i < len && bytes[i] != b'\n' {
                                    i += 1;
                                }
                                continue;
                            }
                            if bc == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                                let mut cdepth = 1usize;
                                i += 2;
                                while i < len && cdepth > 0 {
                                    if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                                        cdepth += 1;
                                        i += 2;
                                    } else if bytes[i] == b'*'
                                        && i + 1 < len
                                        && bytes[i + 1] == b'/'
                                    {
                                        cdepth -= 1;
                                        i += 2;
                                    } else {
                                        if bytes[i] == b'\n' {
                                            line += 1;
                                        }
                                        i += 1;
                                    }
                                }
                                if cdepth > 0 {
                                    balanced = false;
                                }
                                continue;
                            }
                            if bc == b'\x22' {
                                let (s1, nl) = skip_string_literal(bytes, i, line);
                                i = s1;
                                line = nl;
                                continue;
                            }
                            if bc == b'\n' {
                                line += 1;
                                i += 1;
                                continue;
                            }
                            if bc == b'{' {
                                local_depth += 1;
                                i += 1;
                                continue;
                            }
                            if bc == b'}' {
                                local_depth -= 1;
                                if local_depth == 0 {
                                    body_end_byte = Some(i);
                                    i += 1;
                                    break;
                                }
                                i += 1;
                                continue;
                            }
                            i += 1;
                        }

                        if let Some(body_end) = body_end_byte {
                            let fn_end_byte = i;
                            let fn_end_line = line;
                            push_interface_token(&mut interface_tokens, b"}");

                            if let Some(seg) = src.get(non_fn_cursor..fn_start_byte) {
                                non_fn_header.push_str(seg);
                            }
                            non_fn_cursor = fn_end_byte;

                            let body_digest = deterministic_digest_u64(
                                b"gift.lsp.fn_body.v1",
                                &bytes[body_start_byte..body_end],
                            );
                            let count = fn_name_counts.entry(raw_fn_name.clone()).or_insert(0);
                            let key = if *count == 0 {
                                raw_fn_name
                            } else {
                                format!("{raw_fn_name}#{count}")
                            };
                            *count += 1;

                            fn_body_digests.insert(key.clone(), body_digest);
                            functions.push(ExtractedFunction {
                                name: key,
                                start_line: fn_start_line,
                                end_line: fn_end_line,
                                full_source: src
                                    .get(fn_start_byte..fn_end_byte)
                                    .unwrap_or("")
                                    .to_string(),
                                body_digest,
                            });
                        } else {
                            balanced = false;
                            push_interface_token(&mut interface_tokens, b"<UNCLOSED_FN_BODY>");
                        }
                    }
                    continue;
                }
                continue;
            }

            pending_pub = None;
            push_interface_token(&mut interface_tokens, ident.as_bytes());
            continue;
        }

        // Punctuation / operator / numeric byte
        pending_pub = None;
        let p_start = i;
        i += 1;
        push_interface_token(&mut interface_tokens, &bytes[p_start..i]);
    }

    if brace_depth != 0 {
        balanced = false;
        push_interface_token(&mut interface_tokens, b"<UNBALANCED_TOP_LEVEL>");
    }

    if non_fn_cursor < len
        && let Some(tail) = src.get(non_fn_cursor..len)
    {
        non_fn_header.push_str(tail);
    }
    let trimmed_header = non_fn_header.trim();
    let (clean_header, header_lines) = if trimmed_header.is_empty() {
        (String::new(), 0usize)
    } else {
        let mut h = trimmed_header.to_string();
        h.push('\n');
        let lines = h.lines().count();
        (h, lines)
    };

    let interface_digest = deterministic_digest_u64(b"gift.lsp.interface.v1", &interface_tokens);

    DocumentStructure {
        interface_digest,
        fn_body_digests,
        functions,
        non_fn_header: clean_header,
        non_fn_header_lines: header_lines,
        declared_module,
        imported_modules,
        balanced,
    }
}

fn partition_diagnostics(
    full_diags: Vec<LspDiagnostic>,
    functions: &[ExtractedFunction],
) -> (Vec<LspDiagnostic>, BTreeMap<String, Vec<LspDiagnostic>>) {
    let mut top_level = Vec::new();
    let mut by_fn: BTreeMap<String, Vec<LspDiagnostic>> = BTreeMap::new();
    for f in functions {
        by_fn.entry(f.name.clone()).or_default();
    }

    for diag in full_diags {
        let mut owner_opt: Option<&ExtractedFunction> = None;
        for f in functions {
            if diag.line >= f.start_line && diag.line <= f.end_line {
                owner_opt = Some(f);
                break;
            }
        }
        if let Some(owner) = owner_opt {
            by_fn
                .entry(owner.name.clone())
                .or_default()
                .push(LspDiagnostic::new(
                    diag.line - owner.start_line,
                    diag.col,
                    diag.code,
                    diag.message,
                ));
        } else {
            top_level.push(diag);
        }
    }

    (top_level, by_fn)
}

fn materialize_diagnostics(
    top_level: &[LspDiagnostic],
    fn_diags: &BTreeMap<String, Vec<LspDiagnostic>>,
    functions: &[ExtractedFunction],
) -> Vec<LspDiagnostic> {
    let mut out = top_level.to_vec();
    for f in functions {
        if let Some(rel_list) = fn_diags.get(&f.name) {
            for rel in rel_list {
                out.push(LspDiagnostic::new(
                    f.start_line + rel.line,
                    rel.col,
                    rel.code.clone(),
                    rel.message.clone(),
                ));
            }
        }
    }
    out.sort_by(|a, b| {
        (a.line, a.col, &a.code, &a.message).cmp(&(b.line, b.col, &b.code, &b.message))
    });
    out
}

fn check_single_function(
    check_fn: DocumentCheckFn,
    non_fn_header: &str,
    non_fn_header_lines: usize,
    func: &ExtractedFunction,
) -> Vec<LspDiagnostic> {
    if non_fn_header_lines == 0 {
        return (check_fn)(&func.full_source);
    }
    let mut snippet = String::with_capacity(non_fn_header.len() + func.full_source.len());
    snippet.push_str(non_fn_header);
    snippet.push_str(&func.full_source);
    (check_fn)(&snippet)
        .into_iter()
        .filter(|d| d.line >= non_fn_header_lines)
        .map(|d| LspDiagnostic::new(d.line - non_fn_header_lines, d.col, d.code, d.message))
        .collect()
}

/// Deterministic function-body-level incremental query graph & Early-Cutoff LSP database.
///
/// Uses strictly ordered `BTreeMap` / `BTreeSet` storage (zero `HashMap` / `HashSet`).
pub struct IncrementalLspDb {
    documents: BTreeMap<String, DocumentQueryState>,
    /// Bounded per-document revision history (`<= MAX_REVISION_HISTORY` entries per URI).
    revision_history: BTreeMap<String, Vec<RevisionSnapshot>>,
    /// Monotonically increasing logical access clock for deterministic LRU eviction.
    access_clock: u64,
    /// Maps `uri -> last_access_tick` for O(log N) deterministic LRU updates.
    lru_uri_to_tick: BTreeMap<String, u64>,
    /// Maps `last_access_tick -> uri` ordered oldest-first for O(log N) LRU eviction.
    lru_tick_to_uri: BTreeMap<u64, String>,
    /// Reverse dependency adjacency: `provider_uri -> BTreeSet<dependent_uri>`.
    dependents: BTreeMap<String, BTreeSet<String>>,
    /// Forward dependency adjacency: `dependent_uri -> BTreeSet<provider_uri>`.
    dependencies: BTreeMap<String, BTreeSet<String>>,
    /// Module name -> URI index for automatic `use <module>` dependency wiring.
    module_index: BTreeMap<String, String>,
    check_fn: DocumentCheckFn,
    config: LspServerConfig,
    metrics: IncrementalMetrics,
}

impl Default for IncrementalLspDb {
    fn default() -> Self {
        Self::new()
    }
}

impl IncrementalLspDb {
    /// Creates a new `IncrementalLspDb` wired to `check_gift_document`.
    pub fn new() -> Self {
        Self::with_checker(check_gift_document)
    }

    /// Creates a new `IncrementalLspDb` with a custom diagnostic checker function.
    pub fn with_checker(check_fn: DocumentCheckFn) -> Self {
        Self::with_config(check_fn, LspServerConfig::default())
    }

    /// Creates a new `IncrementalLspDb` with explicit [`LspServerConfig`] thresholds.
    pub fn with_config(check_fn: DocumentCheckFn, config: LspServerConfig) -> Self {
        Self {
            documents: BTreeMap::new(),
            revision_history: BTreeMap::new(),
            access_clock: 0,
            lru_uri_to_tick: BTreeMap::new(),
            lru_tick_to_uri: BTreeMap::new(),
            dependents: BTreeMap::new(),
            dependencies: BTreeMap::new(),
            module_index: BTreeMap::new(),
            check_fn,
            config,
            metrics: IncrementalMetrics::default(),
        }
    }

    /// Returns the active [`LspServerConfig`] thresholds for this incremental database.
    pub fn config(&self) -> LspServerConfig {
        self.config
    }

    /// Returns the accumulated incremental telemetry metrics.
    pub fn metrics(&self) -> &IncrementalMetrics {
        &self.metrics
    }

    /// Returns the tracked query state for a document URI, if present.
    pub fn document(&self, uri: &str) -> Option<&DocumentQueryState> {
        self.documents.get(uri)
    }

    /// Returns all tracked document query states keyed deterministically by URI.
    pub fn documents(&self) -> &BTreeMap<String, DocumentQueryState> {
        &self.documents
    }

    /// Returns cached diagnostics for a document URI, if present.
    pub fn cached_diagnostics(&self, uri: &str) -> Option<&[LspDiagnostic]> {
        self.documents
            .get(uri)
            .map(|d| d.cached_diagnostics.as_slice())
    }

    /// Explicitly registers a directed dependency edge: `dependent_uri` depends on `provider_uri`.
    pub fn register_dependency(&mut self, dependent_uri: &str, provider_uri: &str) {
        if dependent_uri == provider_uri {
            return;
        }
        self.dependents
            .entry(provider_uri.to_string())
            .or_default()
            .insert(dependent_uri.to_string());
        self.dependencies
            .entry(dependent_uri.to_string())
            .or_default()
            .insert(provider_uri.to_string());
    }

    /// Returns the bounded revision history for a document URI (at most `MAX_REVISION_HISTORY`).
    pub fn revision_history(&self, uri: &str) -> &[RevisionSnapshot] {
        self.revision_history
            .get(uri)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Returns the number of currently open documents retained in the database.
    pub fn open_document_count(&self) -> usize {
        self.documents.len()
    }

    fn purge_document_state(&mut self, uri: &str) -> bool {
        let existed = self.documents.remove(uri).is_some();
        self.revision_history.remove(uri);
        if let Some(old_tick) = self.lru_uri_to_tick.remove(uri) {
            self.lru_tick_to_uri.remove(&old_tick);
        }
        if let Some(providers) = self.dependencies.remove(uri) {
            for provider in providers {
                if let Some(deps) = self.dependents.get_mut(&provider) {
                    deps.remove(uri);
                }
            }
        }
        self.dependents.remove(uri);
        self.module_index
            .retain(|_, indexed_uri| indexed_uri != uri);
        existed
    }

    fn touch_lru(&mut self, uri: &str) {
        self.access_clock = self.access_clock.saturating_add(1);
        let tick = self.access_clock;
        if let Some(old_tick) = self.lru_uri_to_tick.insert(uri.to_string(), tick) {
            self.lru_tick_to_uri.remove(&old_tick);
        }
        self.lru_tick_to_uri.insert(tick, uri.to_string());
    }

    fn record_revision(
        &mut self,
        uri: &str,
        revision: u64,
        content_digest: u64,
        interface_digest: u64,
    ) {
        let history = self.revision_history.entry(uri.to_string()).or_default();
        history.push(RevisionSnapshot {
            revision,
            content_digest,
            interface_digest,
        });
        if history.len() > self.config.max_revision_history {
            let excess = history.len() - self.config.max_revision_history;
            history.drain(0..excess);
        }
    }

    fn evict_lru_if_needed(&mut self) -> Vec<String> {
        let mut evicted = Vec::new();
        while self.documents.len() > self.config.max_open_documents {
            let Some((_, oldest_uri)) = self.lru_tick_to_uri.pop_first() else {
                break;
            };
            self.lru_uri_to_tick.remove(&oldest_uri);
            if self.purge_document_state(&oldest_uri) {
                self.metrics.evicted_documents += 1;
                evicted.push(oldest_uri);
            }
        }
        evicted
    }

    /// Immediately frees all cached state, revision history, LRU tracking, and dependency
    /// edges for a closed document (`textDocument/didClose`).
    pub fn close_document(&mut self, uri: &str) -> bool {
        let existed = self.purge_document_state(uri);
        if existed {
            self.metrics.closed_documents += 1;
        }
        existed
    }

    /// Removes a closed document and cleans up its dependency edges.
    pub fn remove_document(&mut self, uri: &str) {
        let _ = self.close_document(uri);
    }

    /// Context-aware incomplete-input completion engine for continuous IDE sessions.
    ///
    /// - `expr.`: resolves local/entity type and returns exact fields + deterministic methods
    ///   (`.rev()`, `.step()`, `.indexed()`, etc.).
    /// - `== .` / `!= .` / `else .`: resolves LHS enum type or enclosing function return error
    ///   type and emits **only** legal variant candidates (zero noise).
    /// - Top-level / statement anchor positions: emits Gift anchor keywords (`type`/`fn`/`port`/
    ///   `bind`/`check`/`when`/`match`/`for`) and Prelude types (`Untrusted`/`Outcome`/`Option`/
    ///   `Decimal`).
    pub fn complete_at_position(
        &self,
        uri: &str,
        line: usize,
        col: usize,
    ) -> Vec<LspCompletionItem> {
        let Some(doc) = self.documents.get(uri) else {
            return Vec::new();
        };
        complete_in_source(&doc.source, line, col)
    }

    fn sync_module_dependencies(&mut self, uri: &str, structure: &DocumentStructure) {
        let inferred_name = structure
            .declared_module
            .clone()
            .unwrap_or_else(|| p1_module_name_from_uri(uri));
        if !inferred_name.is_empty() {
            self.module_index.insert(inferred_name, uri.to_string());
        }

        let mut resolved_providers: Vec<String> = Vec::new();
        for imported in &structure.imported_modules {
            if let Some(provider_uri) = self.module_index.get(imported)
                && provider_uri != uri
            {
                resolved_providers.push(provider_uri.clone());
            }
        }
        for provider_uri in resolved_providers {
            self.register_dependency(uri, &provider_uri);
        }
    }

    fn collect_transitive_dependents(&self, root_uri: &str) -> Vec<String> {
        let mut visited: BTreeSet<String> = BTreeSet::new();
        let mut frontier: Vec<String> = vec![root_uri.to_string()];
        while let Some(current) = frontier.pop() {
            if let Some(direct) = self.dependents.get(&current) {
                for dep in direct {
                    if dep != root_uri && visited.insert(dep.clone()) {
                        frontier.push(dep.clone());
                    }
                }
            }
        }
        visited.into_iter().collect()
    }

    /// Incrementally updates a document in the query graph.
    ///
    /// - Identical content triggers an exact cache hit (`cache_hits += 1`, zero rechecks).
    /// - Function-body-only edits with unchanged `interface_digest` trigger **Early-Cutoff**:
    ///   only the modified function(s) are rechecked (`incremental_rechecks`), unchanged
    ///   functions reuse cached diagnostics (`cache_hits`), and downstream dependent modules
    ///   are completely skipped (`early_cutoff_hits += 1`).
    /// - Initial opens or edits that change `interface_digest` run a full document check and
    ///   deterministically recheck all transitive downstream dependent modules.
    pub fn update_document_incremental(
        &mut self,
        uri: &str,
        text: &str,
    ) -> IncrementalUpdateOutcome {
        let content_digest = deterministic_digest_u64(b"gift.lsp.content.v1", text.as_bytes());

        // Fast path 1: Exact content cache hit
        if let Some(prev) = self.documents.get(uri)
            && prev.content_digest == content_digest
            && prev.source == text
        {
            let outcome = IncrementalUpdateOutcome {
                uri: uri.to_string(),
                revision: prev.revision,
                interface_digest: prev.interface_digest,
                early_cutoff: false,
                cache_hit: true,
                changed_functions: Vec::new(),
                rechecked_dependents: Vec::new(),
                diagnostics: prev.cached_diagnostics.clone(),
            };
            self.metrics.cache_hits += 1;
            self.touch_lru(uri);
            return outcome;
        }

        let structure = extract_document_structure(text);
        self.sync_module_dependencies(uri, &structure);

        // Fast path 2: Early-Cutoff (top-level interface_digest unchanged, balanced structure)
        if let Some(prev) = self.documents.get(uri).cloned()
            && prev.structure_balanced
            && structure.balanced
            && prev.interface_digest == structure.interface_digest
        {
            let mut changed_functions = Vec::new();
            let mut unchanged_fn_count: u64 = 0;
            let mut next_fn_diagnostics = BTreeMap::new();

            for func in &structure.functions {
                let prev_digest = prev.fn_body_digests.get(&func.name).copied();
                if prev_digest == Some(func.body_digest) {
                    unchanged_fn_count += 1;
                    let cached = prev
                        .fn_diagnostics
                        .get(&func.name)
                        .cloned()
                        .unwrap_or_default();
                    next_fn_diagnostics.insert(func.name.clone(), cached);
                } else {
                    changed_functions.push(func.name.clone());
                    let diags = check_single_function(
                        self.check_fn,
                        &structure.non_fn_header,
                        structure.non_fn_header_lines,
                        func,
                    );
                    next_fn_diagnostics.insert(func.name.clone(), diags);
                }
            }

            let next_revision = prev.revision.saturating_add(1);
            self.metrics.early_cutoff_hits += 1;
            if changed_functions.is_empty() {
                self.metrics.cache_hits += 1;
            } else {
                self.metrics.cache_hits += unchanged_fn_count;
                self.metrics.incremental_rechecks += changed_functions.len() as u64;
            }

            let cached_diagnostics = materialize_diagnostics(
                &prev.top_level_diagnostics,
                &next_fn_diagnostics,
                &structure.functions,
            );

            self.documents.insert(
                uri.to_string(),
                DocumentQueryState {
                    uri: uri.to_string(),
                    revision: next_revision,
                    content_digest,
                    interface_digest: structure.interface_digest,
                    fn_body_digests: structure.fn_body_digests,
                    cached_diagnostics: cached_diagnostics.clone(),
                    fn_diagnostics: next_fn_diagnostics,
                    top_level_diagnostics: prev.top_level_diagnostics,
                    source: text.to_string(),
                    structure_balanced: true,
                },
            );
            self.touch_lru(uri);
            self.record_revision(
                uri,
                next_revision,
                content_digest,
                structure.interface_digest,
            );
            let _ = self.evict_lru_if_needed();

            return IncrementalUpdateOutcome {
                uri: uri.to_string(),
                revision: next_revision,
                interface_digest: structure.interface_digest,
                early_cutoff: true,
                cache_hit: false,
                changed_functions,
                rechecked_dependents: Vec::new(),
                diagnostics: cached_diagnostics,
            };
        }

        // Full document recheck path (initial open, interface_digest changed, or unbalanced edit)
        let prev_existed = self.documents.contains_key(uri);
        let next_revision = self
            .documents
            .get(uri)
            .map(|d| d.revision.saturating_add(1))
            .unwrap_or(1);

        let full_diags = (self.check_fn)(text);
        self.metrics.full_rechecks += 1;

        let (top_level_diagnostics, fn_diagnostics) =
            partition_diagnostics(full_diags, &structure.functions);
        let cached_diagnostics = materialize_diagnostics(
            &top_level_diagnostics,
            &fn_diagnostics,
            &structure.functions,
        );
        let changed_functions: Vec<String> =
            structure.functions.iter().map(|f| f.name.clone()).collect();

        self.documents.insert(
            uri.to_string(),
            DocumentQueryState {
                uri: uri.to_string(),
                revision: next_revision,
                content_digest,
                interface_digest: structure.interface_digest,
                fn_body_digests: structure.fn_body_digests,
                cached_diagnostics: cached_diagnostics.clone(),
                fn_diagnostics,
                top_level_diagnostics,
                source: text.to_string(),
                structure_balanced: structure.balanced,
            },
        );
        self.touch_lru(uri);
        self.record_revision(
            uri,
            next_revision,
            content_digest,
            structure.interface_digest,
        );
        let _ = self.evict_lru_if_needed();

        // If an existing module changed its top-level interface, recheck downstream dependents.
        let mut rechecked_dependents = Vec::new();
        if prev_existed {
            let dep_uris = self.collect_transitive_dependents(uri);
            for dep_uri in dep_uris {
                if let Some(dep_source) = self.documents.get(&dep_uri).map(|d| d.source.clone()) {
                    let dep_structure = extract_document_structure(&dep_source);
                    let dep_full = (self.check_fn)(&dep_source);
                    let (dep_top, dep_fn) =
                        partition_diagnostics(dep_full, &dep_structure.functions);
                    let dep_materialized =
                        materialize_diagnostics(&dep_top, &dep_fn, &dep_structure.functions);
                    if let Some(dep_state) = self.documents.get_mut(&dep_uri) {
                        dep_state.revision = dep_state.revision.saturating_add(1);
                        dep_state.cached_diagnostics = dep_materialized;
                        dep_state.fn_diagnostics = dep_fn;
                        dep_state.top_level_diagnostics = dep_top;
                    }
                    self.metrics.downstream_rechecks += 1;
                    rechecked_dependents.push(dep_uri);
                }
            }
        }

        IncrementalUpdateOutcome {
            uri: uri.to_string(),
            revision: next_revision,
            interface_digest: structure.interface_digest,
            early_cutoff: false,
            cache_hit: false,
            changed_functions,
            rechecked_dependents,
            diagnostics: cached_diagnostics,
        }
    }
}

/// Stateful JSON-RPC 2.0 Language Server for Gift v1 backed by `IncrementalLspDb`.
pub struct LspServer {
    documents: BTreeMap<String, String>,
    db: IncrementalLspDb,
    config: LspServerConfig,
    initialized: bool,
    shutdown_requested: bool,
    should_exit: bool,
}

impl Default for LspServer {
    fn default() -> Self {
        Self::new()
    }
}

impl LspServer {
    /// Creates a new `LspServer` wired to the default `check_gift_document` checker.
    pub fn new() -> Self {
        Self::with_checker(check_gift_document)
    }

    /// Creates a new `LspServer` with a custom diagnostic checker function.
    pub fn with_checker(check_fn: DocumentCheckFn) -> Self {
        Self::with_config(check_fn, LspServerConfig::default())
    }

    /// Creates a new `LspServer` with explicit [`LspServerConfig`] thresholds.
    pub fn with_config(check_fn: DocumentCheckFn, config: LspServerConfig) -> Self {
        Self {
            documents: BTreeMap::new(),
            db: IncrementalLspDb::with_config(check_fn, config),
            config,
            initialized: false,
            shutdown_requested: false,
            should_exit: false,
        }
    }

    /// Returns the active [`LspServerConfig`] thresholds for this LSP server.
    pub fn config(&self) -> LspServerConfig {
        self.config
    }

    /// Returns a reference to the underlying `IncrementalLspDb` query graph.
    pub fn incremental_db(&self) -> &IncrementalLspDb {
        &self.db
    }

    /// Returns a mutable reference to the underlying `IncrementalLspDb` query graph.
    pub fn incremental_db_mut(&mut self) -> &mut IncrementalLspDb {
        &mut self.db
    }

    /// Returns the accumulated `IncrementalMetrics` for this LSP server.
    pub fn incremental_metrics(&self) -> &IncrementalMetrics {
        self.db.metrics()
    }

    /// Returns whether the server has received an `exit` notification.
    pub fn should_exit(&self) -> bool {
        self.should_exit
    }

    /// Returns whether the server has completed `initialize`.
    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// Returns whether the server has received `shutdown`.
    pub fn is_shutdown_requested(&self) -> bool {
        self.shutdown_requested
    }

    /// Returns a reference to the currently tracked documents keyed by URI.
    pub fn documents(&self) -> &BTreeMap<String, String> {
        &self.documents
    }

    /// Processes a single JSON-RPC 2.0 payload string and returns zero or more
    /// outgoing JSON-RPC 2.0 payload strings (responses and/or notifications).
    pub fn handle_message(&mut self, json_payload: &str) -> Vec<String> {
        let parsed: Value = match serde_json::from_str(json_payload) {
            Ok(val) => val,
            Err(err) => {
                return vec![format_error_response(
                    None,
                    -32700,
                    &format!("Parse error: {err}"),
                )];
            }
        };

        let Some(obj) = parsed.as_object() else {
            return vec![format_error_response(
                None,
                -32600,
                "Invalid Request: root JSON value must be an object",
            )];
        };

        let id = obj.get("id");
        let method = obj.get("method").and_then(Value::as_str).unwrap_or("");
        let params = obj.get("params");

        if method.is_empty() {
            return if id.is_some() {
                vec![format_error_response(
                    id,
                    -32600,
                    "Invalid Request: missing method",
                )]
            } else {
                Vec::new()
            };
        }

        // LSP 3.17 lifecycle gate: after `shutdown`, only `exit` is permitted.
        if self.shutdown_requested && method != "exit" {
            return if id.is_some() {
                vec![format_error_response(
                    id,
                    -32600,
                    "Invalid Request: server has received shutdown request",
                )]
            } else {
                Vec::new()
            };
        }

        // LSP 3.17 lifecycle gate: before `initialize`, only `initialize` and `exit` are permitted.
        if !self.initialized && method != "initialize" && method != "exit" {
            return if id.is_some() {
                vec![format_error_response(
                    id,
                    -32002,
                    "ServerNotInitialized: server must be initialized before handling requests",
                )]
            } else {
                Vec::new()
            };
        }

        match method {
            "initialize" => {
                self.initialized = true;
                let result = InitializeResult {
                    capabilities: ServerCapabilities {
                        text_document_sync: Some(TextDocumentSyncCapability::Kind(
                            TextDocumentSyncKind::INCREMENTAL,
                        )),
                        hover_provider: Some(HoverProviderCapability::Simple(true)),
                        completion_provider: Some(CompletionOptions {
                            trigger_characters: Some(vec![".".to_string()]),
                            ..CompletionOptions::default()
                        }),
                        document_formatting_provider: Some(OneOf::Left(true)),
                        definition_provider: Some(OneOf::Left(true)),
                        inlay_hint_provider: Some(OneOf::Left(true)),
                        code_action_provider: Some(CodeActionProviderCapability::Simple(true)),
                        document_symbol_provider: Some(OneOf::Left(true)),
                        references_provider: Some(OneOf::Left(true)),
                        rename_provider: Some(OneOf::Right(RenameOptions {
                            prepare_provider: Some(true),
                            work_done_progress_options: lsp_types::WorkDoneProgressOptions::default(
                            ),
                        })),
                        signature_help_provider: Some(SignatureHelpOptions {
                            trigger_characters: Some(vec!["(".to_string(), ",".to_string()]),
                            ..SignatureHelpOptions::default()
                        }),
                        ..ServerCapabilities::default()
                    },
                    server_info: Some(ServerInfo {
                        name: "gift-lsp".to_string(),
                        version: Some("0.1.0".to_string()),
                    }),
                };
                vec![format_result(id, &result)]
            }
            "initialized" | "$/cancelRequest" => Vec::new(),
            "textDocument/didOpen" => {
                if let Some((uri, text)) = extract_did_open(params) {
                    let outcome = self.db.update_document_incremental(&uri, &text);
                    self.documents.insert(uri.clone(), text);
                    if self.documents.len() > self.config.max_open_documents {
                        self.documents.retain(|u, _| self.db.document(u).is_some());
                    }
                    let src_ref = self.documents.get(&uri).map(String::as_str);
                    vec![format_publish_diagnostics(
                        &uri,
                        src_ref,
                        &outcome.diagnostics,
                    )]
                } else {
                    Vec::new()
                }
            }
            "textDocument/didChange" => {
                if let Some((uri, changes)) = extract_did_change_events(params) {
                    let prev_doc = self.documents.get(&uri).map(String::as_str).unwrap_or("");
                    let text = apply_incremental_content_changes(prev_doc, &changes);
                    let outcome = self.db.update_document_incremental(&uri, &text);
                    self.documents.insert(uri.clone(), text);
                    if self.documents.len() > self.config.max_open_documents {
                        self.documents.retain(|u, _| self.db.document(u).is_some());
                    }
                    let src_ref = self.documents.get(&uri).map(String::as_str);
                    let mut out = vec![format_publish_diagnostics(
                        &uri,
                        src_ref,
                        &outcome.diagnostics,
                    )];
                    for dep_uri in &outcome.rechecked_dependents {
                        if let Some(dep_diags) = self.db.cached_diagnostics(dep_uri) {
                            let dep_src =
                                self.documents.get(dep_uri).map(String::as_str).or_else(|| {
                                    self.db.document(dep_uri).map(|d| d.source.as_str())
                                });
                            out.push(format_publish_diagnostics(dep_uri, dep_src, dep_diags));
                        }
                    }
                    out
                } else {
                    Vec::new()
                }
            }
            "textDocument/didSave" => {
                if let Some(uri) = extract_text_document_uri(params) {
                    let maybe_text = params
                        .and_then(|p| p.get("text"))
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    if let Some(text) = maybe_text {
                        let outcome = self.db.update_document_incremental(&uri, &text);
                        self.documents.insert(uri.clone(), text);
                        let src_ref = self.documents.get(&uri).map(String::as_str);
                        vec![format_publish_diagnostics(
                            &uri,
                            src_ref,
                            &outcome.diagnostics,
                        )]
                    } else if let Some(existing) = self.documents.get(&uri).cloned() {
                        let outcome = self.db.update_document_incremental(&uri, &existing);
                        vec![format_publish_diagnostics(
                            &uri,
                            Some(&existing),
                            &outcome.diagnostics,
                        )]
                    } else {
                        Vec::new()
                    }
                } else {
                    Vec::new()
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = extract_text_document_uri(params) {
                    self.documents.remove(&uri);
                    let _ = self.db.close_document(&uri);
                    vec![format_publish_diagnostics(&uri, None, &[])]
                } else {
                    Vec::new()
                }
            }
            "textDocument/completion" => {
                let result = self.handle_completion(params);
                vec![format_result(id, &result)]
            }
            "textDocument/hover" => {
                let result = self.handle_hover(params);
                vec![format_result(id, &result)]
            }
            "textDocument/definition" => {
                vec![self.format_definition_response(id, params)]
            }
            "textDocument/formatting" => {
                let result = self.handle_formatting(params);
                vec![format_result(id, &result)]
            }
            "textDocument/inlayHint" => {
                let result = self.handle_inlay_hint(params);
                vec![format_result(id, &result)]
            }
            "textDocument/codeAction" => {
                let result = self.handle_code_action(params);
                vec![format_result(id, &result)]
            }
            "textDocument/documentSymbol" => {
                let result = self.handle_document_symbol(params);
                vec![format_result(id, &result)]
            }
            "textDocument/references" => {
                let result = self.handle_references(params);
                vec![format_result(id, &result)]
            }
            "textDocument/prepareRename" => {
                let result = compute_prepare_rename_from_db(&self.db, params);
                vec![format_result(id, &result)]
            }
            "textDocument/rename" => {
                let result = compute_rename_from_db(&self.db, params);
                vec![format_result(id, &result)]
            }
            "textDocument/signatureHelp" => {
                let result = self.handle_signature_help(params);
                vec![format_result(id, &result)]
            }
            "shutdown" => {
                self.shutdown_requested = true;
                vec![format_result(id, &Value::Null)]
            }
            "exit" => {
                self.should_exit = true;
                Vec::new()
            }
            other => {
                if id.is_some() {
                    vec![format_error_response(
                        id,
                        -32601,
                        &format!("Method not found: {other}"),
                    )]
                } else {
                    Vec::new()
                }
            }
        }
    }

    /// Delegates context-aware completion at `(line, col)` to the underlying `IncrementalLspDb`.
    pub fn complete_at_position(
        &self,
        uri: &str,
        line: usize,
        col: usize,
    ) -> Vec<LspCompletionItem> {
        self.db.complete_at_position(uri, line, col)
    }

    fn handle_completion(&self, params: Option<&Value>) -> Vec<CompletionItem> {
        let Some((uri, line, character)) = extract_text_document_position(params) else {
            return Vec::new();
        };
        self.db
            .complete_at_position(&uri, line, character)
            .into_iter()
            .map(LspCompletionItem::into_lsp_types)
            .collect()
    }

    fn handle_code_action(&self, params: Option<&Value>) -> Vec<GiftCodeAction> {
        compute_code_actions_from_db(&self.db, params)
    }

    fn handle_document_symbol(&self, params: Option<&Value>) -> Vec<GiftDocumentSymbol> {
        compute_document_symbols_from_db(&self.db, params)
    }

    fn handle_references(&self, params: Option<&Value>) -> Vec<GiftLocation> {
        compute_references_from_db(&self.db, params)
    }

    fn handle_signature_help(&self, params: Option<&Value>) -> Option<SignatureHelp> {
        compute_signature_help_from_db(&self.db, params)
    }

    fn handle_hover(&self, params: Option<&Value>) -> Option<Hover> {
        let (uri, line, character) = extract_text_document_position(params)?;
        let src = self.documents.get(&uri)?;
        let word = extract_word_at(src, line, character)?;

        let doc = lookup_hover_markdown(&word)
            .map(str::to_string)
            .or_else(|| lookup_unified_dynamic_hover(&uri, src, line, &word))
            .or_else(|| lookup_local_symbol_hover(src, &word))?;

        Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value: doc,
            }),
            range: None,
        })
    }

    fn format_definition_response(&self, id: Option<&Value>, params: Option<&Value>) -> String {
        let Some((uri, line, character)) = extract_text_document_position(params) else {
            return format_result(id, &Value::Null);
        };
        let Some(src) = self.documents.get(&uri) else {
            return format_result(id, &Value::Null);
        };
        let Some(word) = extract_word_at(src, line, character) else {
            return format_result(id, &Value::Null);
        };
        let Some((def_line, def_col)) = find_local_definition(src, &word) else {
            return format_result(id, &Value::Null);
        };

        let start_utf16 = def_col as u32;
        let end_utf16 = if let Some(def_line_str) = src.lines().nth(def_line) {
            let start_byte = utf16_col_to_byte_offset(def_line_str, start_utf16);
            byte_offset_to_utf16_col(def_line_str, start_byte.saturating_add(word.len()))
        } else {
            start_utf16.saturating_add(word.encode_utf16().count() as u32)
        };
        let range = Range::new(
            Position::new(def_line as u32, start_utf16),
            Position::new(def_line as u32, end_utf16),
        );
        if let Ok(parsed_uri) = Uri::from_str(&uri) {
            format_result(id, &Location::new(parsed_uri, range))
        } else {
            format_result(id, &json!({ "uri": uri, "range": range }))
        }
    }

    fn handle_formatting(&self, params: Option<&Value>) -> Vec<TextEdit> {
        let Some(uri) = extract_text_document_uri(params) else {
            return Vec::new();
        };
        let Some(src) = self.documents.get(&uri) else {
            return Vec::new();
        };

        let formatted = if crate::detect_surface(src) != crate::Surface::Legacy {
            let frontend = gift_v1_frontend::p1_canonical::P1CanonicalFrontend::new();
            if frontend.parse_p1_cst(src).is_ok() {
                crate::format_source(src)
            } else {
                format_gift_source_with_indent(src, self.config.format_indent_spaces)
            }
        } else {
            format_gift_source_with_indent(src, self.config.format_indent_spaces)
        };
        let (end_line, end_char) = document_end_position(src);
        vec![TextEdit::new(
            Range::new(
                Position::new(0, 0),
                Position::new(end_line as u32, end_char as u32),
            ),
            formatted,
        )]
    }

    /// FE-07: Returns zero-overhead inline types, Wall-2 invariant badges, and synthesized bit-width hints for unified Gift documents.
    fn handle_inlay_hint(&self, params: Option<&Value>) -> Vec<InlayHint> {
        let Some(uri) = extract_text_document_uri(params) else {
            return Vec::new();
        };
        let Some(src) = self.documents.get(&uri) else {
            return Vec::new();
        };
        if crate::detect_surface(src) == crate::Surface::Legacy {
            return Vec::new();
        }
        // First derive compact bit-widths and Wall-2 badges via omega_stage6_bitwidth_bridge.
        if let Ok(entity) =
            gift_v1_frontend::omega_stage6_bitwidth_bridge::parse_omega_entity_intervals(src)
        {
            let wall2_ok =
                gift_v1_frontend::omega_stage6_bitwidth_bridge::emit_stage6_bitwidth_rust(src)
                    .is_ok();
            return entity
                .fields
                .iter()
                .map(|f| {
                    let (hint_line, hint_col) = find_omega_field_hint_position(src, &f.name);
                    let opt =
                        gift_v1_frontend::omega_bitwidth_synth::synthesize_optimal_int(f.interval);
                    let label = if wall2_ok {
                        format!(
                            ": {} [{}..={}] (Wall2)",
                            opt.rust_type_name(),
                            f.interval.lo,
                            f.interval.hi
                        )
                    } else {
                        format!(
                            ": {} [{}..={}]",
                            opt.rust_type_name(),
                            f.interval.lo,
                            f.interval.hi
                        )
                    };
                    InlayHint {
                        position: Position::new(hint_line, hint_col),
                        label: InlayHintLabel::String(label),
                        kind: Some(InlayHintKind::TYPE),
                        text_edits: None,
                        tooltip: Some(InlayHintTooltip::MarkupContent(MarkupContent {
                            kind: MarkupKind::Markdown,
                            value: format!(
                                "`{}` : `{}` (Wall2 bitwidth synthesis)",
                                f.name,
                                opt.rust_type_name()
                            ),
                        })),
                        padding_left: Some(true),
                        padding_right: None,
                        data: None,
                    }
                })
                .collect();
        }
        // Query the canonical P-1 frontend (`p1_canonical` / `v27_unified_cst`) directly for inline types and Wall-2 badges.
        let frontend = gift_v1_frontend::p1_canonical::P1CanonicalFrontend::new();
        if let Ok(cst) = frontend.parse_p1_cst(src) {
            let mut hints = Vec::new();
            for item in &cst.items {
                match item {
                    gift_v1_frontend::v27_unified_cst::CstItem::Unit(u) => {
                        for f in &u.fields {
                            hints.push(InlayHint {
                                position: Position::new(
                                    f.span.line.saturating_sub(1),
                                    f.span.col.saturating_sub(1),
                                ),
                                label: InlayHintLabel::String(format!(": {:?} (Wall2)", f.ty)),
                                kind: Some(InlayHintKind::TYPE),
                                text_edits: None,
                                tooltip: Some(InlayHintTooltip::MarkupContent(MarkupContent {
                                    kind: MarkupKind::Markdown,
                                    value: format!(
                                        "P-1 unit field `{}.{}` (Wall2)",
                                        u.name, f.name
                                    ),
                                })),
                                padding_left: Some(true),
                                padding_right: None,
                                data: None,
                            });
                        }
                    }
                    gift_v1_frontend::v27_unified_cst::CstItem::Decide(d) => {
                        if let Some(ret) = &d.ret_ty {
                            hints.push(InlayHint {
                                position: Position::new(
                                    d.span.line.saturating_sub(1),
                                    d.span.col.saturating_sub(1),
                                ),
                                label: InlayHintLabel::String(format!("-> {:?} (Wall2)", ret)),
                                kind: Some(InlayHintKind::TYPE),
                                text_edits: None,
                                tooltip: Some(InlayHintTooltip::MarkupContent(MarkupContent {
                                    kind: MarkupKind::Markdown,
                                    value: format!("P-1 decide `{}` (Wall2)", d.name),
                                })),
                                padding_left: Some(true),
                                padding_right: None,
                                data: None,
                            });
                        }
                    }
                    gift_v1_frontend::v27_unified_cst::CstItem::Fn(f) => {
                        if let Some(ret) = &f.ret_type {
                            hints.push(InlayHint {
                                position: Position::new(
                                    f.span.line.saturating_sub(1),
                                    f.span.col.saturating_sub(1),
                                ),
                                label: InlayHintLabel::String(format!("-> {ret} (Wall2)")),
                                kind: Some(InlayHintKind::TYPE),
                                text_edits: None,
                                tooltip: Some(InlayHintTooltip::MarkupContent(MarkupContent {
                                    kind: MarkupKind::Markdown,
                                    value: format!("P-1 fn `{}` (Wall2)", f.name),
                                })),
                                padding_left: Some(true),
                                padding_right: None,
                                data: None,
                            });
                        }
                    }
                    _ => {}
                }
            }
            return hints;
        }
        Vec::new()
    }
}

/// Runs the JSON-RPC 2.0 `Content-Length` framed stdio loop until `exit` or EOF.
pub fn run_stdio_loop<R: BufRead, W: Write>(reader: R, writer: W) -> io::Result<()> {
    let mut server = LspServer::new();
    run_stdio_loop_with_server(&mut server, reader, writer)
}

/// Runs the JSON-RPC 2.0 `Content-Length` framed stdio loop with a caller-supplied `LspServer`.
pub fn run_stdio_loop_with_server<R: BufRead, W: Write>(
    server: &mut LspServer,
    mut reader: R,
    mut writer: W,
) -> io::Result<()> {
    while !server.should_exit() {
        let Some(payload) = read_lsp_frame_with_config(&mut reader, server.config())? else {
            break;
        };

        let outgoing = server.handle_message(&payload);
        for msg in outgoing {
            write_lsp_frame(&mut writer, &msg)?;
        }
        writer.flush()?;
    }
    Ok(())
}

/// Conditional `sota-wheels` stdio transport bridge backed by `lsp_server::Connection::stdio()`
/// and `LspServer` (`IncrementalLspDb`).
#[cfg(feature = "sota-wheels")]
pub fn run_sota_stdio_loop() -> io::Result<()> {
    let mut server = LspServer::new();
    run_sota_stdio_loop_with_server(&mut server)
}

/// Conditional `sota-wheels` stdio transport bridge backed by `lsp_server::Connection::stdio()`
/// with a caller-supplied `LspServer`.
#[cfg(feature = "sota-wheels")]
pub fn run_sota_stdio_loop_with_server(server: &mut LspServer) -> io::Result<()> {
    let (connection, io_threads) = lsp_server::Connection::stdio();
    for msg in &connection.receiver {
        let payload = serde_json::to_string(&msg)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        let outgoing = server.handle_message(&payload);
        for raw in outgoing {
            let out_msg: lsp_server::Message = serde_json::from_str(&raw)
                .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
            if connection.sender.send(out_msg).is_err() {
                break;
            }
        }
        if server.should_exit() {
            break;
        }
    }
    io_threads.join()
}

/// Reads a single `Content-Length: N\r\n\r\n<payload>` frame using default [`LspServerConfig`].
///
/// Returns `Ok(None)` on clean EOF before any header bytes are read.
pub fn read_lsp_frame<R: BufRead>(reader: &mut R) -> io::Result<Option<String>> {
    read_lsp_frame_with_config(reader, LspServerConfig::default())
}

/// Reads a single `Content-Length: N\r\n\r\n<payload>` frame under explicit [`LspServerConfig`] limits.
///
/// Returns `Ok(None)` on clean EOF before any header bytes are read.
pub fn read_lsp_frame_with_config<R: BufRead>(
    reader: &mut R,
    cfg: LspServerConfig,
) -> io::Result<Option<String>> {
    let mut content_length: Option<usize> = None;
    let mut saw_any_header = false;
    let mut header_count: usize = 0;
    let mut line_buf: Vec<u8> = Vec::new();

    loop {
        line_buf.clear();
        let bytes_read = (&mut *reader)
            .take((cfg.max_header_line_bytes.saturating_add(1)) as u64)
            .read_until(b'\n', &mut line_buf)?;
        if bytes_read == 0 {
            if !saw_any_header {
                return Ok(None);
            }
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "unexpected EOF while reading LSP headers",
            ));
        }
        if bytes_read > cfg.max_header_line_bytes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "LSP header line exceeds MAX_LSP_HEADER_LINE_BYTES",
            ));
        }

        let line = std::str::from_utf8(&line_buf).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidData, "LSP header is not valid UTF-8")
        })?;
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if saw_any_header {
                break;
            }
            header_count += 1;
            if header_count > cfg.max_header_count {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "LSP header count exceeds MAX_LSP_HEADER_COUNT",
                ));
            }
            continue;
        }

        header_count += 1;
        if header_count > cfg.max_header_count {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "LSP header count exceeds MAX_LSP_HEADER_COUNT",
            ));
        }

        saw_any_header = true;
        if let Some((name, value)) = trimmed.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            let parsed_len = value.trim().parse::<usize>().map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "invalid Content-Length header")
            })?;
            if parsed_len > cfg.max_message_bytes {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "LSP message exceeds MAX_LSP_MESSAGE_BYTES",
                ));
            }
            content_length = Some(parsed_len);
        }
    }

    let len = content_length.ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "missing Content-Length header")
    })?;

    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    String::from_utf8(body)
        .map(Some)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "LSP body is not valid UTF-8"))
}

/// Writes a single `Content-Length: N\r\n\r\n<payload>` frame.
pub fn write_lsp_frame<W: Write>(writer: &mut W, payload: &str) -> io::Result<()> {
    let bytes = payload.as_bytes();
    write!(writer, "Content-Length: {}\r\n\r\n", bytes.len())?;
    writer.write_all(bytes)
}

// ============================================================================
// Gift v1 Document Diagnostics & Formatting
// ============================================================================

fn parse_p1_diag_line(raw: &str) -> (String, String, usize, usize) {
    let trimmed = raw.trim();
    let mut line = 0usize;
    let mut col = 0usize;
    let (code, rest) = if let Some(after_open) = trimmed.strip_prefix('[') {
        if let Some((c, msg)) = after_open.split_once("] ") {
            (c.to_string(), msg.to_string())
        } else {
            ("E-P1-CHECK".to_string(), trimmed.to_string())
        }
    } else if let Some((head, msg)) = trimmed.split_once(": ") {
        if head.starts_with("E-") {
            // Support both `E-CODE:LINE:COL: msg` and `E-CODE: msg`.
            let mut parts = head.split(':');
            let raw_code = parts.next().unwrap_or(head);
            if let (Some(l_str), Some(c_str), None) = (parts.next(), parts.next(), parts.next()) {
                if let (Ok(l), Ok(c)) = (l_str.parse::<usize>(), c_str.parse::<usize>()) {
                    line = l.saturating_sub(1);
                    col = c.saturating_sub(1);
                    (raw_code.to_string(), msg.to_string())
                } else {
                    (head.to_string(), msg.to_string())
                }
            } else {
                (raw_code.to_string(), msg.to_string())
            }
        } else {
            ("E-P1-CHECK".to_string(), trimmed.to_string())
        }
    } else {
        ("E-P1-CHECK".to_string(), trimmed.to_string())
    };
    if let Some(open_paren) = rest.rfind('(')
        && let Some(inner) = rest
            .get(open_paren + 1..)
            .and_then(|s| s.strip_suffix(')'))
        && let Some((l_str, c_str)) = inner.split_once(':')
        && let (Ok(l), Ok(c)) = (l_str.parse::<usize>(), c_str.parse::<usize>())
    {
        line = l.saturating_sub(1);
        col = c.saturating_sub(1);
    }
    (code, rest, line, col)
}

/// Default Gift document checker routing non-legacy documents directly through
/// the canonical P-1 frontend (`p1_canonical`) without shelling out.
pub fn check_gift_document(src: &str) -> Vec<LspDiagnostic> {
    if crate::detect_surface(src) != crate::Surface::Legacy {
        let frontend = gift_v1_frontend::p1_canonical::P1CanonicalFrontend::new();
        let mut diags = match frontend.check_p1_end_to_end("lsp_doc", src) {
            Ok(_) => Vec::new(),
            Err(errs) => {
                let mut out = Vec::with_capacity(errs.len());
                for err in errs {
                    let (code, msg, line, col) = parse_p1_diag_line(&err);
                    push_unique_diag(&mut out, LspDiagnostic::new(line, col, code, msg));
                }
                out
            }
        };
        for diag in scan_lexical_surface_diagnostics(src) {
            push_unique_diag(&mut diags, diag);
        }
        return diags;
    }

    let mut diags = scan_lexical_surface_diagnostics(src);

    // Wire directly to `gift_v1_frontend::parse` and `gift_v1_frontend::check_program`
    // for full grammar, type, effect, and ownership diagnostics.
    match gift_v1_frontend::parse(src) {
        Ok(program) => {
            if let Err(frontend_errs) = gift_v1_frontend::check_program(&program) {
                for err in frontend_errs {
                    push_unique_diag(
                        &mut diags,
                        LspDiagnostic::new(
                            err.span.line.saturating_sub(1),
                            err.span.col.saturating_sub(1),
                            err.code,
                            err.message,
                        ),
                    );
                }
            }
        }
        Err(err) => {
            push_unique_diag(
                &mut diags,
                LspDiagnostic::new(
                    err.span.line.saturating_sub(1),
                    err.span.col.saturating_sub(1),
                    err.code,
                    err.message,
                ),
            );
        }
    }

    diags
}

/// Deterministic surface lexical/structural scanner enforcing Gift v1/P-1 hard rules
/// (`@` attributes, balanced `{}` braces, non-deterministic `HashMap`/`HashSet`, and day durations `1d`).
fn scan_lexical_surface_diagnostics(src: &str) -> Vec<LspDiagnostic> {
    let mut diags = Vec::new();
    let mut brace_stack: Vec<(usize, usize)> = Vec::new();

    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i: usize = 0;
    let mut line: usize = 0;
    let mut col: usize = 0;
    let mut block_comment_depth: usize = 0;

    while i < len {
        let ch = bytes[i];

        if block_comment_depth > 0 {
            if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                block_comment_depth += 1;
                i += 2;
                col += 2;
            } else if ch == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                block_comment_depth -= 1;
                i += 2;
                col += 2;
            } else if ch == b'\n' {
                i += 1;
                line += 1;
                col = 0;
            } else {
                i += 1;
                col += 1;
            }
            continue;
        }

        // Line comment: // ...
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
                col += 1;
            }
            continue;
        }

        // Block comment: /* ... */
        if ch == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            block_comment_depth = 1;
            i += 2;
            col += 2;
            continue;
        }

        // String literal: skip contents safely
        if ch == b'\x22' {
            i += 1;
            col += 1;
            while i < len {
                let c = bytes[i];
                if c == b'\\' {
                    i = (i + 2).min(len);
                    col += 2;
                    continue;
                }
                if c == b'\x22' {
                    i += 1;
                    col += 1;
                    break;
                }
                if c == b'\n' {
                    i += 1;
                    line += 1;
                    col = 0;
                } else {
                    i += 1;
                    col += 1;
                }
            }
            continue;
        }

        if ch == b'\n' {
            i += 1;
            line += 1;
            col = 0;
            continue;
        }

        // Hard rule: `@` is unconditionally forbidden in Gift v1
        if ch == b'@' {
            diags.push(LspDiagnostic::new(
                line,
                col,
                "E-SYN-NO-AT-ATTR",
                "at-sign attributes (`@`) are forbidden in Gift v1 syntax",
            ));
            i += 1;
            col += 1;
            continue;
        }

        // Balanced braces check
        if ch == b'{' {
            brace_stack.push((line, col));
            i += 1;
            col += 1;
            continue;
        }
        if ch == b'}' {
            if brace_stack.pop().is_none() {
                diags.push(LspDiagnostic::new(
                    line,
                    col,
                    "E-SYN-UNBALANCED-BRACE",
                    "unmatched closing brace `}`",
                ));
            }
            i += 1;
            col += 1;
            continue;
        }

        // Identifier scan: reject non-deterministic HashMap / HashSet
        if ch.is_ascii_alphabetic() || ch == b'_' {
            let start = i;
            let start_col = col;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            let ident = &src[start..i];
            if ident == "HashMap" || ident == "HashSet" {
                diags.push(LspDiagnostic::new(
                    line,
                    start_col,
                    "E-COL-NONDETERMINISTIC",
                    format!(
                        "non-deterministic collection `{ident}` is forbidden in Gift v1; use `BTreeMap` or `BTreeSet`"
                    ),
                ));
            }
            continue;
        }

        // Numeric literal scan: reject day-suffixed durations like `1d`, `7d`
        // while allowing decimal literals like `10.50d`.
        if ch.is_ascii_digit() {
            let start = i;
            let start_col = col;
            while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            if i + 1 < len && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                // Decimal literal (e.g. `10.50d`): consume fractional digits & suffix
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
                continue;
            }
            if i < len && bytes[i].is_ascii_alphabetic() {
                let suffix_start = i;
                while i < len && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                    col += 1;
                }
                let suffix = &src[suffix_start..i];
                if suffix == "d" {
                    let raw = &src[start..i];
                    diags.push(LspDiagnostic::new(
                        line,
                        start_col,
                        "E-LIT-DURATION-NO-DAYS",
                        format!(
                            "day duration literal `{raw}` is forbidden in Gift v1; use SI hours (`h`), minutes (`m`), seconds (`s`), or milliseconds (`ms`)"
                        ),
                    ));
                }
                continue;
            }
            continue;
        }

        i += 1;
        col += 1;
    }

    for (open_line, open_col) in brace_stack {
        diags.push(LspDiagnostic::new(
            open_line,
            open_col,
            "E-SYN-UNBALANCED-BRACE",
            "unclosed opening brace `{`",
        ));
    }

    diags
}

fn push_unique_diag(diags: &mut Vec<LspDiagnostic>, candidate: LspDiagnostic) {
    let exists = diags
        .iter()
        .any(|d| d.line == candidate.line && d.code == candidate.code);
    if !exists {
        diags.push(candidate);
    }
}

/// Deterministic Gift v1 source formatter (default 4-space brace indentation, normalized LF,
/// trimmed trailing whitespace, collapsed multi-blank lines).
pub fn format_gift_source(src: &str) -> String {
    format_gift_source_with_indent(src, DEFAULT_LSP_FORMAT_INDENT_SPACES)
}

/// Deterministic Gift v1 source formatter with configurable indentation width.
pub fn format_gift_source_with_indent(src: &str, indent_spaces: usize) -> String {
    let normalized = src.replace("\r\n", "\n");
    let mut out_lines: Vec<String> = Vec::new();
    let mut indent_level: usize = 0;
    let mut prev_blank = false;
    let indent_unit: String = " ".repeat(indent_spaces);

    for raw_line in normalized.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            if !out_lines.is_empty() && !prev_blank {
                out_lines.push(String::new());
                prev_blank = true;
            }
            continue;
        }
        prev_blank = false;

        let leading_closes = trimmed.chars().take_while(|&c| c == '}').count();
        let line_indent = indent_level.saturating_sub(leading_closes);

        let mut formatted_line =
            String::with_capacity(line_indent.saturating_mul(indent_spaces) + trimmed.len());
        for _ in 0..line_indent {
            formatted_line.push_str(&indent_unit);
        }
        formatted_line.push_str(trimmed);
        out_lines.push(formatted_line);

        let (opens, closes) = count_code_braces(trimmed);
        indent_level = indent_level
            .saturating_sub(leading_closes)
            .saturating_add(opens)
            .saturating_sub(closes.saturating_sub(leading_closes));
    }

    while out_lines.last().is_some_and(String::is_empty) {
        out_lines.pop();
    }

    if out_lines.is_empty() {
        String::new()
    } else {
        let mut result = out_lines.join("\n");
        result.push('\n');
        result
    }
}

fn count_code_braces(line: &str) -> (usize, usize) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut opens = 0;
    let mut closes = 0;
    let mut in_string = false;

    while i < len {
        let c = bytes[i];
        if in_string {
            if c == b'\\' {
                i = (i + 2).min(len);
                continue;
            }
            if c == b'\x22' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if c == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            break;
        }
        if c == b'\x22' {
            in_string = true;
            i += 1;
            continue;
        }
        if c == b'{' {
            opens += 1;
        } else if c == b'}' {
            closes += 1;
        }
        i += 1;
    }

    (opens, closes)
}

// ============================================================================
// Context-Aware Incomplete-Input Completion Engine
// ============================================================================

#[derive(Debug, Default)]
struct CompletionSchemaIndex {
    /// Record / entity / unit / struct fields: `TypeName -> Vec<(field_name, field_type)>`.
    records: BTreeMap<String, Vec<(String, String)>>,
    /// Enum / algebraic sum variants: `EnumName -> Vec<VariantName>`.
    enums: BTreeMap<String, Vec<String>>,
    /// Functions accepting a receiver as first parameter: `TypeName -> Vec<(fn_name, signature)>`.
    methods: BTreeMap<String, Vec<(String, String)>>,
}

#[derive(Debug, Default)]
struct EnclosingFnContext {
    locals: BTreeMap<String, String>,
    ret_type: Option<String>,
    ret_err_type: Option<String>,
}

fn slice_line_prefix_at_col(line_str: &str, col: usize) -> &str {
    let mut utf16_offset = 0usize;
    let mut byte_idx = 0usize;
    for (idx, ch) in line_str.char_indices() {
        if utf16_offset >= col {
            return &line_str[..idx];
        }
        utf16_offset += ch.len_utf16();
        byte_idx = idx + ch.len_utf8();
    }
    &line_str[..byte_idx]
}

fn find_omega_field_hint_position(src: &str, field_name: &str) -> (u32, u32) {
    for (line_idx, line) in src.lines().enumerate() {
        let code = strip_line_comment(line);
        let trimmed = code.trim_start();
        if let Some(rest) = trimmed.strip_prefix(field_name) {
            let valid_boundary = rest.is_empty()
                || rest.starts_with(':')
                || rest.starts_with('=')
                || rest.starts_with(char::is_whitespace);
            if valid_boundary {
                let leading_bytes = code.len().saturating_sub(trimmed.len());
                let end_byte = leading_bytes
                    .saturating_add(field_name.len())
                    .min(line.len());
                return (line_idx as u32, byte_offset_to_utf16_col(line, end_byte));
            }
        }
    }
    (0, 0)
}

fn strip_line_comment(raw: &str) -> &str {
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    let mut in_string = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'\x22' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'\x22' {
            in_string = true;
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            return &raw[..i];
        }
        i += 1;
    }
    raw
}

fn leading_ident(s: &str) -> Option<(&str, &str)> {
    let trimmed = s.trim_start();
    let bytes = trimmed.as_bytes();
    if bytes.is_empty() || !is_scan_ident_start(bytes[0]) {
        return None;
    }
    let mut i = 1usize;
    while i < bytes.len() && is_scan_ident_continue(bytes[i]) {
        i += 1;
    }
    Some((&trimmed[..i], &trimmed[i..]))
}

fn base_type_name(raw_ty: &str) -> &str {
    let trimmed = raw_ty.trim().trim_start_matches('&');
    let trimmed = trimmed.strip_prefix("mut ").unwrap_or(trimmed).trim();
    let end = trimmed
        .bytes()
        .take_while(|b| is_scan_ident_continue(*b))
        .count();
    &trimmed[..end]
}

fn split_top_level_args(s: &str, delim: u8) -> Vec<&str> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut angle_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut bracket_depth = 0usize;

    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'<' => angle_depth += 1,
            b'>' => angle_depth = angle_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' => brace_depth += 1,
            b'}' => brace_depth = brace_depth.saturating_sub(1),
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            _ if b == delim
                && angle_depth == 0
                && paren_depth == 0
                && brace_depth == 0
                && bracket_depth == 0 =>
            {
                out.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

fn extract_generic_args(raw_ty: &str) -> Vec<&str> {
    let trimmed = raw_ty.trim();
    let Some(open) = trimmed.find('<') else {
        return Vec::new();
    };
    let bytes = trimmed.as_bytes();
    let mut depth = 0usize;
    let mut close = None;
    for (i, &b) in bytes.iter().enumerate().skip(open) {
        if b == b'<' {
            depth += 1;
        } else if b == b'>' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                close = Some(i);
                break;
            }
        }
    }
    let Some(close_idx) = close else {
        return Vec::new();
    };
    split_top_level_args(&trimmed[open + 1..close_idx], b',')
}

fn clean_type_expr(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches([',', ';', '{']);
    let bytes = trimmed.as_bytes();
    let mut depth_angle = 0usize;
    let mut depth_paren = 0usize;
    let mut end = bytes.len();
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'<' => depth_angle += 1,
            b'>' => depth_angle = depth_angle.saturating_sub(1),
            b'(' => depth_paren += 1,
            b')' => depth_paren = depth_paren.saturating_sub(1),
            b'=' | b'{' | b';' | b',' if depth_angle == 0 && depth_paren == 0 => {
                end = i;
                break;
            }
            _ => {}
        }
    }
    trimmed[..end].trim().to_string()
}

fn parse_field_list(raw_fields: &str) -> Vec<(String, String)> {
    let mut fields = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for segment in split_top_level_args(raw_fields, b',') {
        for sub_line in segment.lines() {
            let trimmed = strip_line_comment(sub_line)
                .trim()
                .trim_end_matches([',', ';']);
            if trimmed.is_empty() {
                continue;
            }
            let Some((first_word, after_word)) = leading_ident(trimmed) else {
                continue;
            };
            if matches!(
                first_word,
                "always"
                    | "keep"
                    | "never"
                    | "on"
                    | "when"
                    | "else"
                    | "fn"
                    | "decide"
                    | "spec"
                    | "must"
                    | "forbid"
                    | "check"
                    | "for"
                    | "match"
                    | "bind"
                    | "let"
            ) {
                continue;
            }
            let after_word = after_word.trim_start();
            let Some(after_colon) = after_word.strip_prefix(':') else {
                continue;
            };
            let ty = clean_type_expr(after_colon);
            if !ty.is_empty() && seen.insert(first_word.to_string()) {
                fields.push((first_word.to_string(), ty));
            }
        }
    }
    fields
}

fn parse_enum_variants_from_rhs(rhs: &str) -> Vec<String> {
    let mut variants = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for part in rhs.split('|') {
        let candidate = strip_line_comment(part).trim();
        if candidate.is_empty() {
            continue;
        }
        if let Some((ident, _)) = leading_ident(candidate)
            && ident.chars().next().is_some_and(|c| c.is_ascii_uppercase())
            && seen.insert(ident.to_string())
        {
            variants.push(ident.to_string());
        }
    }
    variants
}

fn parse_enum_variants_from_brace_body(body: &str) -> Vec<String> {
    let mut variants = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for raw_line in body.lines() {
        let clean = strip_line_comment(raw_line).trim();
        for piece in clean.split([',', '|']) {
            let p = piece.trim();
            if p.is_empty() || p.contains(':') {
                continue;
            }
            if let Some((ident, _)) = leading_ident(p)
                && ident.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                && seen.insert(ident.to_string())
            {
                variants.push(ident.to_string());
            }
        }
    }
    variants
}

fn build_completion_schema_index(src: &str) -> CompletionSchemaIndex {
    let mut index = CompletionSchemaIndex::default();

    // Built-in Prelude sum types
    index.enums.insert(
        "Option".to_string(),
        vec!["None".to_string(), "Some".to_string()],
    );
    index.enums.insert(
        "Outcome".to_string(),
        vec!["Err".to_string(), "Ok".to_string()],
    );
    index.enums.insert(
        "Result".to_string(),
        vec!["Err".to_string(), "Ok".to_string()],
    );

    let lines: Vec<&str> = src.lines().collect();
    let mut idx = 0usize;
    while idx < lines.len() {
        let raw = strip_line_comment(lines[idx]).trim();
        if raw.is_empty() {
            idx += 1;
            continue;
        }
        let rest = raw.strip_prefix("pub ").unwrap_or(raw).trim_start();

        // 1. `type Name = VarA | VarB` (single- or multi-line sum type),
        //    `type Name(field: Ty, ...)`, or `type Name { ... }`
        if let Some(after_type) = rest.strip_prefix("type ")
            && let Some((type_name, after_name)) = leading_ident(after_type)
        {
            let after_name = after_name.trim_start();
            if let Some(after_eq) = after_name.strip_prefix('=') {
                let mut combined = after_eq.to_string();
                let mut look = idx + 1;
                while look < lines.len() {
                    let next_clean = strip_line_comment(lines[look]).trim();
                    if next_clean.starts_with('|') {
                        combined.push(' ');
                        combined.push_str(next_clean);
                        look += 1;
                    } else {
                        break;
                    }
                }
                let variants = parse_enum_variants_from_rhs(&combined);
                if !variants.is_empty() {
                    index.enums.insert(type_name.to_string(), variants);
                }
                idx = look;
                continue;
            }
            if let Some(after_lparen) = after_name.strip_prefix('(') {
                let mut combined = after_lparen.to_string();
                let mut look = idx + 1;
                while !combined.contains(')') && look < lines.len() {
                    combined.push('\n');
                    combined.push_str(strip_line_comment(lines[look]));
                    look += 1;
                }
                let inner = combined.split(')').next().unwrap_or("");
                let fields = parse_field_list(inner);
                if !fields.is_empty() {
                    index.records.insert(type_name.to_string(), fields);
                }
                idx = look;
                continue;
            }
            if let Some(open_pos) = after_name.find('{') {
                let (body, next_idx) =
                    collect_brace_block(&lines, idx, &after_name[open_pos + 1..]);
                let fields = parse_field_list(&body);
                if !fields.is_empty() {
                    index.records.insert(type_name.to_string(), fields);
                } else {
                    let variants = parse_enum_variants_from_brace_body(&body);
                    if !variants.is_empty() {
                        index.enums.insert(type_name.to_string(), variants);
                    }
                }
                idx = next_idx;
                continue;
            }
        }

        // 2. `enum Name { VarA, VarB }`
        if let Some(after_enum) = rest.strip_prefix("enum ")
            && let Some((enum_name, after_name)) = leading_ident(after_enum)
            && let Some(open_pos) = after_name.find('{')
        {
            let (body, next_idx) = collect_brace_block(&lines, idx, &after_name[open_pos + 1..]);
            let variants = parse_enum_variants_from_brace_body(&body);
            if !variants.is_empty() {
                index.enums.insert(enum_name.to_string(), variants);
            }
            idx = next_idx;
            continue;
        }

        // 3. `unit Name { ... }`, `design Name { ... }`, `record Name { ... }`, `Entity Name { ... }`
        let record_decl = rest
            .strip_prefix("unit ")
            .or_else(|| rest.strip_prefix("design "))
            .or_else(|| rest.strip_prefix("record "))
            .or_else(|| rest.strip_prefix("Entity "));
        if let Some(after_kw) = record_decl
            && let Some((rec_name, after_name)) = leading_ident(after_kw)
            && let Some(open_pos) = after_name.find('{')
        {
            let (body, next_idx) = collect_brace_block(&lines, idx, &after_name[open_pos + 1..]);
            let fields = parse_field_list(&body);
            if !fields.is_empty() {
                index.records.insert(rec_name.to_string(), fields);
            }
            idx = next_idx;
            continue;
        }

        // 4. Unified record shorthand `Order { id: Int, ... }`
        if let Some((ident, after_ident)) = leading_ident(rest)
            && ident.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        {
            let after_trimmed = after_ident.trim_start();
            if let Some(after_brace) = after_trimmed.strip_prefix('{') {
                let (body, next_idx) = collect_brace_block(&lines, idx, after_brace);
                let fields = parse_field_list(&body);
                if !fields.is_empty() {
                    index.records.insert(ident.to_string(), fields);
                }
                idx = next_idx;
                continue;
            }
        }

        // 5. `fn name(self: TypeName, ...)` receiver methods
        if let Some(after_fn) = rest
            .strip_prefix("fn ")
            .or_else(|| rest.strip_prefix("decide "))
            && let Some((fn_name, after_name)) = leading_ident(after_fn)
            && let Some(open_paren) = after_name.find('(')
            && let Some(close_paren) = after_name[open_paren + 1..].find(')')
        {
            let params_str = &after_name[open_paren + 1..open_paren + 1 + close_paren];
            let params = parse_field_list(params_str);
            if let Some((first_param_name, first_param_ty)) = params.first()
                && first_param_name == "self"
            {
                let recv_ty = base_type_name(first_param_ty).to_string();
                if !recv_ty.is_empty() {
                    index
                        .methods
                        .entry(recv_ty)
                        .or_default()
                        .push((fn_name.to_string(), rest.to_string()));
                }
            }
        }

        idx += 1;
    }

    index
}

fn collect_brace_block(
    lines: &[&str],
    start_line: usize,
    first_line_after_open: &str,
) -> (String, usize) {
    let mut body = String::new();
    let mut depth: usize = 1;

    let consume = |segment: &str, body_out: &mut String, d: &mut usize| {
        for ch in segment.chars() {
            if ch == '{' {
                *d += 1;
                body_out.push(ch);
            } else if ch == '}' {
                *d = d.saturating_sub(1);
                if *d == 0 {
                    break;
                }
                body_out.push(ch);
            } else {
                body_out.push(ch);
            }
        }
    };

    consume(first_line_after_open, &mut body, &mut depth);
    let mut idx = start_line + 1;
    while depth > 0 && idx < lines.len() {
        body.push('\n');
        let clean = strip_line_comment(lines[idx]);
        consume(clean, &mut body, &mut depth);
        idx += 1;
    }
    (body, idx)
}

fn parse_fn_header_signature(
    header: &str,
) -> Option<(Vec<(String, String)>, Option<String>, Option<String>)> {
    let trimmed = strip_line_comment(header).trim();
    let rest = trimmed.strip_prefix("pub ").unwrap_or(trimmed).trim_start();
    let after_kw = rest
        .strip_prefix("fn ")
        .or_else(|| rest.strip_prefix("decide "))
        .or_else(|| rest.strip_prefix("rule "))?;
    let (_fn_name, after_name) = leading_ident(after_kw)?;
    let open_paren = after_name.find('(')?;
    let rest_after_open = &after_name[open_paren + 1..];
    let close_paren = rest_after_open.find(')')?;
    let params_str = &rest_after_open[..close_paren];
    let params = parse_field_list(params_str);

    let after_params = rest_after_open[close_paren + 1..].trim();
    let mut ret_type: Option<String> = None;
    let mut ret_err_type: Option<String> = None;

    if let Some(after_arrow) = after_params.strip_prefix("->") {
        let ret_section = after_arrow.split('{').next().unwrap_or(after_arrow).trim();
        if let Some((ok_part, err_part)) = ret_section.split_once('!') {
            let ok_clean = clean_type_expr(ok_part);
            if !ok_clean.is_empty() {
                ret_type = Some(ok_clean);
            }
            let err_clean = clean_type_expr(err_part);
            if !err_clean.is_empty() {
                ret_err_type = Some(err_clean);
            }
        } else {
            let full_ret = clean_type_expr(ret_section);
            if !full_ret.is_empty() {
                let base = base_type_name(&full_ret);
                if base == "Outcome" || base == "Result" {
                    let gargs = extract_generic_args(&full_ret);
                    if let Some(err_arg) = gargs.get(1) {
                        ret_err_type = Some((*err_arg).to_string());
                    }
                }
                ret_type = Some(full_ret);
            }
        }
    }

    Some((params, ret_type, ret_err_type))
}

fn infer_rhs_type(
    rhs: &str,
    locals: &BTreeMap<String, String>,
    schema: &CompletionSchemaIndex,
) -> Option<String> {
    let trimmed = strip_line_comment(rhs).trim().trim_end_matches(';');
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.contains("..") {
        return Some("Range".to_string());
    }
    if trimmed.starts_with('[') {
        return Some("Vec".to_string());
    }
    if let Some((ident, after)) = leading_ident(trimmed) {
        let after_trim = after.trim_start();
        let has_ctor_delim = after_trim.starts_with('(') || after_trim.starts_with('{');
        if has_ctor_delim && ident.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
            return Some(ident.to_string());
        }
        if after_trim.is_empty() {
            return locals.get(ident).cloned();
        }
        if after_trim.starts_with('.') {
            return resolve_dotted_expr_type(trimmed, locals, schema);
        }
    }
    None
}

fn resolve_dotted_expr_type(
    expr: &str,
    locals: &BTreeMap<String, String>,
    schema: &CompletionSchemaIndex,
) -> Option<String> {
    let cleaned = expr
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .trim();
    if cleaned.contains("..") {
        return Some("Range".to_string());
    }
    if cleaned.ends_with(".rev()")
        || cleaned.ends_with(".indexed()")
        || (cleaned.contains(".step(") && cleaned.ends_with(')'))
    {
        return Some("Range".to_string());
    }

    let mut segments = cleaned.split('.');
    let first = segments.next()?.trim();
    let first_ident = first.split('(').next().unwrap_or(first).trim();
    let mut current_ty = if let Some(ty) = locals.get(first_ident) {
        ty.clone()
    } else if schema.records.contains_key(first_ident) || schema.enums.contains_key(first_ident) {
        first_ident.to_string()
    } else {
        return None;
    };

    for seg in segments {
        let seg_clean = seg.trim();
        if seg_clean.is_empty() {
            continue;
        }
        let seg_name = seg_clean.split('(').next().unwrap_or(seg_clean).trim();
        if matches!(seg_name, "rev" | "step" | "indexed") {
            current_ty = "Range".to_string();
            continue;
        }
        let base = base_type_name(&current_ty);
        let fields = schema.records.get(base)?;
        let mut found_ty: Option<&String> = None;
        for (fname, fty) in fields {
            if fname == seg_name {
                found_ty = Some(fty);
                break;
            }
        }
        let field_ty = found_ty?;
        current_ty = field_ty.clone();
    }

    Some(current_ty)
}

fn collect_enclosing_fn_context(
    lines: &[&str],
    cursor_line: usize,
    schema: &CompletionSchemaIndex,
) -> (EnclosingFnContext, usize) {
    let mut ctx = EnclosingFnContext::default();
    let mut brace_depth = 0usize;
    let mut fn_start_line: Option<usize> = None;

    let limit = cursor_line.min(lines.len().saturating_sub(1));
    for (i, raw_line) in lines.iter().enumerate().take(limit + 1) {
        let clean = strip_line_comment(raw_line);
        if brace_depth == 0
            && let Some((params, ret_ty, ret_err_ty)) = parse_fn_header_signature(clean)
        {
            ctx = EnclosingFnContext {
                locals: BTreeMap::new(),
                ret_type: ret_ty,
                ret_err_type: ret_err_ty,
            };
            for (pname, pty) in params {
                ctx.locals.insert(pname, pty);
            }
            fn_start_line = Some(i);
        }
        if i < cursor_line {
            let (opens, closes) = count_code_braces(clean);
            brace_depth = brace_depth.saturating_add(opens).saturating_sub(closes);
            if brace_depth == 0 {
                fn_start_line = None;
            }
        }
    }

    // Collect local `bind` / `let` / `for` declarations from the enclosing function start up to cursor_line
    if let Some(start) = fn_start_line {
        for raw_line in lines.iter().take(limit + 1).skip(start) {
            let trimmed = strip_line_comment(raw_line).trim();
            if let Some(after_bind) = trimmed
                .strip_prefix("bind ")
                .or_else(|| trimmed.strip_prefix("let "))
            {
                let after_mut = after_bind.strip_prefix("mut ").unwrap_or(after_bind);
                if let Some((var_name, after_name)) = leading_ident(after_mut) {
                    let after_name = after_name.trim_start();
                    if let Some(after_colon) = after_name.strip_prefix(':') {
                        let ty = clean_type_expr(after_colon);
                        if !ty.is_empty() {
                            ctx.locals.insert(var_name.to_string(), ty);
                        }
                    } else if let Some(after_eq) = after_name.strip_prefix('=')
                        && let Some(inferred) = infer_rhs_type(after_eq, &ctx.locals, schema)
                    {
                        ctx.locals.insert(var_name.to_string(), inferred);
                    }
                }
            } else if let Some(after_for) = trimmed.strip_prefix("for ")
                && let Some((var_name, after_name)) = leading_ident(after_for)
            {
                let after_in = after_name.trim_start().strip_prefix("in ").unwrap_or("");
                if after_in.contains("..") {
                    ctx.locals.insert(var_name.to_string(), "Int".to_string());
                } else if let Some(iter_ty) = infer_rhs_type(after_in, &ctx.locals, schema) {
                    let gargs = extract_generic_args(&iter_ty);
                    if let Some(elem_ty) = gargs.first() {
                        ctx.locals
                            .insert(var_name.to_string(), (*elem_ty).to_string());
                    }
                }
            }
        }
    }

    (ctx, brace_depth)
}

fn extract_trailing_expr(s: &str) -> &str {
    let trimmed = s.trim_end();
    let bytes = trimmed.as_bytes();
    if bytes.is_empty() {
        return "";
    }
    let mut i = bytes.len();
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;

    while i > 0 {
        let b = bytes[i - 1];
        if b == b')' {
            paren_depth += 1;
            i -= 1;
            continue;
        }
        if b == b'(' {
            if paren_depth > 0 {
                paren_depth -= 1;
                i -= 1;
                continue;
            }
            break;
        }
        if b == b']' {
            bracket_depth += 1;
            i -= 1;
            continue;
        }
        if b == b'[' {
            if bracket_depth > 0 {
                bracket_depth -= 1;
                i -= 1;
                continue;
            }
            break;
        }
        if paren_depth > 0 || bracket_depth > 0 {
            i -= 1;
            continue;
        }
        if b.is_ascii_alphanumeric() || b == b'_' || b == b'.' {
            i -= 1;
            continue;
        }
        // Allow `..=` inclusive range token inside receiver expression
        if b == b'=' && i >= 3 && bytes[i - 2] == b'.' && bytes[i - 3] == b'.' {
            i -= 1;
            continue;
        }
        break;
    }

    trimmed.get(i..).unwrap_or("").trim()
}

fn ends_with_keyword(s: &str, kw: &str) -> bool {
    let trimmed = s.trim_end();
    let Some(prefix) = trimmed.strip_suffix(kw) else {
        return false;
    };
    prefix
        .as_bytes()
        .last()
        .is_none_or(|b| !is_scan_ident_continue(*b))
}

fn deterministic_iterable_methods() -> Vec<LspCompletionItem> {
    vec![
        LspCompletionItem::new(
            "indexed",
            LspCompletionKind::Method,
            "fn(self) -> IndexedIter",
            "indexed()",
            Some("Yields deterministic `(index, item)` pairs in canonical order.".to_string()),
        ),
        LspCompletionItem::new(
            "len",
            LspCompletionKind::Method,
            "fn(self) -> Int",
            "len()",
            Some("Returns the exact deterministic element count.".to_string()),
        ),
        LspCompletionItem::new(
            "rev",
            LspCompletionKind::Method,
            "fn(self) -> RevIter",
            "rev()",
            Some("Reverses iteration order deterministically.".to_string()),
        ),
        LspCompletionItem::new(
            "step",
            LspCompletionKind::Method,
            "fn(self, n: Int) -> StepIter",
            "step(n)",
            Some("Advances deterministic iteration by stride `n`.".to_string()),
        ),
    ]
}

fn builtin_methods_for_type(base_ty: &str) -> Vec<LspCompletionItem> {
    match base_ty {
        "Range" | "RangeInclusive" => deterministic_iterable_methods(),
        "Vec" | "Slice" | "Array" | "List" | "BTreeSet" => {
            let mut items = deterministic_iterable_methods();
            items.push(LspCompletionItem::new(
                "is_empty",
                LspCompletionKind::Method,
                "fn(self) -> Bool",
                "is_empty()",
                Some("Returns `true` when the collection contains zero elements.".to_string()),
            ));
            items
        }
        "BTreeMap" => {
            let mut items = deterministic_iterable_methods();
            items.push(LspCompletionItem::new(
                "contains_key",
                LspCompletionKind::Method,
                "fn(self, key: K) -> Bool",
                "contains_key(key)",
                Some("Checks whether the ordered map contains `key`.".to_string()),
            ));
            items.push(LspCompletionItem::new(
                "get",
                LspCompletionKind::Method,
                "fn(self, key: K) -> Option<V>",
                "get(key)",
                Some("Looks up `key` in deterministic `BTreeMap` order.".to_string()),
            ));
            items.push(LspCompletionItem::new(
                "is_empty",
                LspCompletionKind::Method,
                "fn(self) -> Bool",
                "is_empty()",
                Some("Returns `true` when the ordered map has no entries.".to_string()),
            ));
            items.push(LspCompletionItem::new(
                "keys",
                LspCompletionKind::Method,
                "fn(self) -> KeysIter",
                "keys()",
                Some("Iterates over map keys in strictly ascending order.".to_string()),
            ));
            items.push(LspCompletionItem::new(
                "values",
                LspCompletionKind::Method,
                "fn(self) -> ValuesIter",
                "values()",
                Some("Iterates over map values in canonical key order.".to_string()),
            ));
            items
        }
        "Untrusted" => vec![
            LspCompletionItem::new(
                "parse",
                LspCompletionKind::Method,
                "fn(self) -> Outcome<T, ParseError>",
                "parse()",
                Some("Parses Zone C `Untrusted` payload across the taint boundary.".to_string()),
            ),
            LspCompletionItem::new(
                "validate",
                LspCompletionKind::Method,
                "fn(self) -> Outcome<T, ValidationError>",
                "validate()",
                Some("Sanitizes Zone C `Untrusted` input into a verified value.".to_string()),
            ),
        ],
        "Outcome" | "Result" => vec![
            LspCompletionItem::new(
                "is_err",
                LspCompletionKind::Method,
                "fn(self) -> Bool",
                "is_err()",
                Some("Returns `true` if this outcome is an error variant.".to_string()),
            ),
            LspCompletionItem::new(
                "is_ok",
                LspCompletionKind::Method,
                "fn(self) -> Bool",
                "is_ok()",
                Some("Returns `true` if this outcome is a success value.".to_string()),
            ),
            LspCompletionItem::new(
                "map",
                LspCompletionKind::Method,
                "fn(self, f) -> Outcome<U, E>",
                "map(f)",
                Some("Transforms the success value while preserving the error.".to_string()),
            ),
            LspCompletionItem::new(
                "map_err",
                LspCompletionKind::Method,
                "fn(self, f) -> Outcome<T, F>",
                "map_err(f)",
                Some("Transforms the error value while preserving success.".to_string()),
            ),
        ],
        "Option" => vec![
            LspCompletionItem::new(
                "is_none",
                LspCompletionKind::Method,
                "fn(self) -> Bool",
                "is_none()",
                Some("Returns `true` when the option is `.None`.".to_string()),
            ),
            LspCompletionItem::new(
                "is_some",
                LspCompletionKind::Method,
                "fn(self) -> Bool",
                "is_some()",
                Some("Returns `true` when the option holds a value.".to_string()),
            ),
            LspCompletionItem::new(
                "map",
                LspCompletionKind::Method,
                "fn(self, f) -> Option<U>",
                "map(f)",
                Some("Transforms the contained value if present.".to_string()),
            ),
            LspCompletionItem::new(
                "unwrap_or",
                LspCompletionKind::Method,
                "fn(self, default: T) -> T",
                "unwrap_or(default)",
                Some("Returns the contained value or a deterministic fallback.".to_string()),
            ),
        ],
        "Decimal" => vec![
            LspCompletionItem::new(
                "abs",
                LspCompletionKind::Method,
                "fn(self) -> Decimal",
                "abs()",
                Some("Returns the exact absolute decimal value.".to_string()),
            ),
            LspCompletionItem::new(
                "round",
                LspCompletionKind::Method,
                "fn(self, scale: Int) -> Decimal",
                "round(scale)",
                Some("Rounds deterministically to `scale` fractional digits.".to_string()),
            ),
            LspCompletionItem::new(
                "scale",
                LspCompletionKind::Method,
                "fn(self) -> Int",
                "scale()",
                Some("Returns the fixed decimal scale.".to_string()),
            ),
        ],
        _ => Vec::new(),
    }
}

fn filter_and_sort_completions(
    items: Vec<LspCompletionItem>,
    typed_prefix: &str,
) -> Vec<LspCompletionItem> {
    let mut dedup: BTreeMap<(LspCompletionKind, String), LspCompletionItem> = BTreeMap::new();
    for item in items {
        if typed_prefix.is_empty() || item.label.starts_with(typed_prefix) {
            dedup.entry((item.kind, item.label.clone())).or_insert(item);
        }
    }
    dedup.into_values().collect()
}

fn emit_enum_variant_completions(
    enum_name: &str,
    schema: &CompletionSchemaIndex,
    typed_prefix: &str,
) -> Vec<LspCompletionItem> {
    let base = base_type_name(enum_name);
    let Some(variants) = schema.enums.get(base) else {
        return Vec::new();
    };
    let items: Vec<LspCompletionItem> = variants
        .iter()
        .map(|variant| {
            LspCompletionItem::new(
                variant.clone(),
                LspCompletionKind::EnumMember,
                format!("{base}.{variant}"),
                variant.clone(),
                Some(format!("Variant `.{variant}` of enum `{base}`.")),
            )
        })
        .collect();
    filter_and_sort_completions(items, typed_prefix)
}

fn anchor_completions(
    brace_depth: usize,
    fn_ctx: &EnclosingFnContext,
    typed_prefix: &str,
) -> Vec<LspCompletionItem> {
    let mut items = Vec::new();

    if brace_depth == 0 {
        // Top-level anchor keywords
        let top_keywords = [
            ("type", "Nominal record or algebraic sum type declaration"),
            (
                "fn",
                "Pure or explicitly effect-annotated function declaration",
            ),
            ("port", "World boundary I/O capability port contract"),
            (
                "bind",
                "Bind an implementation or simulation stub to a `port`",
            ),
            ("unit", "State unit / dimension declaration with invariants"),
            ("decide", "Explicit interactive decision hole"),
        ];
        for (kw, doc) in top_keywords {
            items.push(LspCompletionItem::new(
                kw,
                LspCompletionKind::Keyword,
                "Gift top-level keyword",
                kw,
                Some(doc.to_string()),
            ));
        }
    } else {
        // Statement-level anchor keywords
        let stmt_keywords = [
            ("bind", "Immutable local variable binding"),
            (
                "check",
                "Static or runtime invariant assertion with `else` error branch",
            ),
            ("when", "Guarded conditional branch"),
            ("match", "Exhaustive pattern matching expression"),
            ("for", "Deterministic bounded loop (`for i in 0..n`)"),
            ("else", "Fallback or error branch"),
        ];
        for (kw, doc) in stmt_keywords {
            items.push(LspCompletionItem::new(
                kw,
                LspCompletionKind::Keyword,
                "Gift statement keyword",
                kw,
                Some(doc.to_string()),
            ));
        }
        // In-scope locals
        for (var_name, var_ty) in &fn_ctx.locals {
            items.push(LspCompletionItem::new(
                var_name.clone(),
                LspCompletionKind::Field,
                format!("local: {var_ty}"),
                var_name.clone(),
                None,
            ));
        }
    }

    // Core Prelude types available at both top-level and statement anchors
    let prelude_types = [
        (
            "Untrusted",
            "Zone C tainted external boundary wrapper (`Untrusted<T>`)",
        ),
        ("Outcome", "Typed deterministic result (`Outcome<T, E>`)"),
        ("Option", "Optional value (`Option<T>`)"),
        ("Decimal", "Fixed-scale exact decimal (`Decimal<S>`)"),
    ];
    for (ty, doc) in prelude_types {
        items.push(LspCompletionItem::new(
            ty,
            LspCompletionKind::Type,
            "Gift Prelude type",
            ty,
            Some(doc.to_string()),
        ));
    }

    filter_and_sort_completions(items, typed_prefix)
}

fn complete_in_source(src: &str, line: usize, col: usize) -> Vec<LspCompletionItem> {
    let lines: Vec<&str> = src.lines().collect();
    let line_str = lines.get(line).copied().unwrap_or("");
    let line_prefix = slice_line_prefix_at_col(line_str, col);

    let typed_len = line_prefix
        .as_bytes()
        .iter()
        .rev()
        .take_while(|b| is_scan_ident_continue(**b))
        .count();
    let split_idx = line_prefix.len() - typed_len;
    let before_typed = &line_prefix[..split_idx];
    let typed_prefix = &line_prefix[split_idx..];

    let schema = build_completion_schema_index(src);
    let (fn_ctx, brace_depth) = collect_enclosing_fn_context(&lines, line, &schema);

    // Trigger 1 & 2: Dot-triggered completion (`.` right before typed_prefix)
    if let Some(before_dot_raw) = before_typed.strip_suffix('.') {
        // Guard against `..` range operator being mistaken for member access
        if before_dot_raw.ends_with('.') {
            return Vec::new();
        }
        let before_dot = before_dot_raw.trim_end();

        // Mode A: Leading-dot variant completion after `else .` -> strictly return error / enum variants (0 noise)
        if ends_with_keyword(before_dot, "else") {
            if let Some(err_ty) = fn_ctx.ret_err_type.as_deref() {
                return emit_enum_variant_completions(err_ty, &schema, typed_prefix);
            }
            if let Some(ret_ty) = fn_ctx.ret_type.as_deref() {
                return emit_enum_variant_completions(ret_ty, &schema, typed_prefix);
            }
            return Vec::new();
        }

        // Mode B: Leading-dot variant completion after `== .` or `!= .` -> strictly LHS enum variants (0 noise)
        if let Some(lhs_raw) = before_dot
            .strip_suffix("==")
            .or_else(|| before_dot.strip_suffix("!="))
        {
            let lhs_expr = extract_trailing_expr(lhs_raw);
            if let Some(lhs_ty) = resolve_dotted_expr_type(lhs_expr, &fn_ctx.locals, &schema) {
                return emit_enum_variant_completions(&lhs_ty, &schema, typed_prefix);
            }
            return Vec::new();
        }

        // Mode C: Member access `expr.` -> exact entity/record fields + deterministic methods
        let receiver_expr = extract_trailing_expr(before_dot);
        if receiver_expr.is_empty() {
            return Vec::new();
        }

        let mut items = Vec::new();
        if let Some(resolved_ty) = resolve_dotted_expr_type(receiver_expr, &fn_ctx.locals, &schema)
        {
            let base = base_type_name(&resolved_ty);
            if let Some(fields) = schema.records.get(base) {
                for (fname, fty) in fields {
                    items.push(LspCompletionItem::new(
                        fname.clone(),
                        LspCompletionKind::Field,
                        format!("{base}.{fname}: {fty}"),
                        fname.clone(),
                        Some(format!("Field `{fname}: {fty}` on `{base}`.")),
                    ));
                }
            }
            if let Some(user_methods) = schema.methods.get(base) {
                for (mname, msig) in user_methods {
                    items.push(LspCompletionItem::new(
                        mname.clone(),
                        LspCompletionKind::Method,
                        msig.clone(),
                        format!("{mname}()"),
                        Some(format!("Method `{mname}` on `{base}`.")),
                    ));
                }
            }
            items.extend(builtin_methods_for_type(base));
        }

        return filter_and_sort_completions(items, typed_prefix);
    }

    // Trigger 3: Top-level / statement anchor completion
    anchor_completions(brace_depth, &fn_ctx, typed_prefix)
}

// ============================================================================
// Hover & Definition Lookup
// ============================================================================

fn lookup_hover_markdown(symbol: &str) -> Option<&'static str> {
    match symbol {
        "design" => Some(
            "**`design`** *(Gift v1 keyword)*\n\nDeclares a deterministic state machine with typed state fields, guarded `on` command transitions, and verifiable `must` / `conserves` invariants.",
        ),
        "spec" => Some(
            "**`spec`** *(Gift v1 keyword)*\n\nDeclares a formal specification block checked statically and lowered into verifiable proof obligations.",
        ),
        "conserves" => Some(
            "**`conserves`** *(Gift v1 keyword)*\n\nDeclares a conservation invariant (for example, double-entry balance sum preservation) that every transition must uphold.",
        ),
        "must" => Some(
            "**`must`** *(Gift v1 keyword)*\n\nDeclares a mandatory safety invariant that must hold across all reachable states.",
        ),
        "forbid" => Some(
            "**`forbid`** *(Gift v1 keyword)*\n\nDeclares a forbidden state or effect transition rejected at compile/verification time.",
        ),
        "effect" => Some(
            "**`effect`** *(Gift v1 keyword)*\n\nDeclares an algebraic effect capability boundary. Pure functions cannot invoke undeclared effects (`E-EFF-PURE-VIOLATION`).",
        ),
        "handle" => Some(
            "**`handle`** *(Gift v1 keyword)*\n\nInstalls a typed effect handler for an effectful computation block.",
        ),
        "fn" => Some(
            "**`fn`** *(Gift v1 keyword)*\n\nDeclares a pure or explicitly effect-annotated Gift v1 function.",
        ),
        "type" => Some(
            "**`type`** *(Gift v1 keyword)*\n\nDeclares a nominal record or algebraic sum type.",
        ),
        "module" => Some(
            "**`module`** *(Gift v1 keyword)*\n\nDeclares the canonical dotted module path for a Gift v1 compilation unit.",
        ),
        "use" => Some(
            "**`use`** *(Gift v1 keyword)*\n\nImports symbols from another Gift v1 module or the deterministic standard prelude.",
        ),
        "on" => Some(
            "**`on`** *(Gift v1 keyword)*\n\nDefines a command transition handler inside a `design` block.",
        ),
        "when" => Some(
            "**`when`** *(Gift v1 keyword)*\n\nSpecifies a boolean precondition guard on a `design` transition or pattern arm.",
        ),
        "Decimal" => Some(
            "**`Decimal<S>`** *(Gift v1 exact numeric type)*\n\nFixed-scale exact decimal value backed by `i128`. Gift v1 forbids IEEE-754 floating-point types to guarantee deterministic financial arithmetic.",
        ),
        "BTreeMap" => Some(
            "**`BTreeMap<K, V>`** *(Gift v1 deterministic map)*\n\nOrdered key-value map with deterministic iteration order. Required in place of non-deterministic hash maps.",
        ),
        "BTreeSet" => Some(
            "**`BTreeSet<T>`** *(Gift v1 deterministic set)*\n\nOrdered set with deterministic iteration order. Required in place of non-deterministic hash sets.",
        ),
        "HashMap" => Some(
            "**`HashMap`** *(Forbidden — `E-COL-NONDETERMINISTIC`)*\n\nHash-based maps have non-deterministic iteration order and are forbidden in Gift v1. Replace with `BTreeMap<K, V>`.",
        ),
        "Int" => Some(
            "**`Int`** *(Gift v1 primitive)*\n\nSigned 128-bit exact integer (`i128`). Supports checked arithmetic operators `+?`, `-?`, `*?`.",
        ),
        "Bool" => Some("**`Bool`** *(Gift v1 primitive)*\n\nBoolean value (`true` or `false`)."),
        "Duration" => Some(
            "**`Duration`** *(Gift v1 SI duration type)*\n\nExact SI duration literal supporting `ms`, `s`, `m`, and `h`. Day suffixes (`1d`) are rejected (`E-LIT-DURATION-NO-DAYS`).",
        ),
        "Option" => Some(
            "**`Option<T>`** *(Gift v1 prelude type)*\n\nRepresents an optional value (`Some(T)` or `None`).",
        ),
        "Result" => Some(
            "**`Result<T, E>`** *(Gift v1 prelude type)*\n\nRepresents either a success value (`Ok(T)`) or a typed error (`Err(E)`).",
        ),
        "Vec" => Some(
            "**`Vec<T>`** *(Gift v1 collection)*\n\nContiguous growable sequence with deterministic order.",
        ),
        "always" => Some(
            "**`always`** *(Gift 不可变事实原语)*\n\n声明实体字段域不变量或端口范围前置条件（参与 N 元位宽合成与 Wall-2 验证）。",
        ),
        "keep" => Some(
            "**`keep`** *(Gift 守恒原语)*\n\n声明状态字段间的多变量守恒定律与模板多面体上界（如 `keep buyer + seller + fee <= 255`），由 Wall-2 `GFC1 v2` 自动证成。",
        ),
        "never" => {
            Some("**`never`** *(Gift 禁止原语)*\n\n声明任何可达状态变迁均严禁触及的禁止条件。")
        }
        "port" => Some(
            "**`port`** *(Gift 世界边界端口)*\n\n声明纯规则与外部 IO/协议之间的显式类型边界契约（`FE-04` 强制全参数显式签名）。",
        ),
        "bind" => Some(
            "**`bind`** *(Gift 端口绑定)*\n\n将外部真实驱动、模拟时钟 `SimClock` 或测试桩绑定到已声明的 `port` 接口。",
        ),
        "unit" => Some(
            "**`unit`** *(Gift 量纲单位)*\n\n声明量纲类型（如 `unit USD`, `unit ms`），防止无意识混算。",
        ),
        "decide" => Some(
            "**`decide`** *(Gift 待决交互洞)*\n\n显式标出尚未冻结的分支，由架构师或编译器交互收敛，绝不静默丢弃。",
        ),
        "else" => Some(
            "**`else`** *(Gift P-1 keyword)*\n\nFallback branch for `when` or error-variant exit for `check <cond> else .<Variant>`.",
        ),
        "check" => Some(
            "**`check`** *(Gift P-1 keyword)*\n\nPrecondition guard (`check <cond> else .<Variant>`) that fails fast with a typed error variant.",
        ),
        "match" => Some(
            "**`match`** *(Gift P-1 keyword)*\n\nExhaustive pattern matching over sum types and values.",
        ),
        "for" => Some(
            "**`for`** *(Gift P-1 keyword)*\n\nBounded deterministic iteration (`for item in range_or_collection { ... }`).",
        ),
        "true" | "false" => Some(
            "**`Bool` literal** *(Gift P-1 keyword)*\n\nBoolean truth value (`true` or `false`).",
        ),
        "in" => Some(
            "**`in`** *(Gift P-1 contextual keyword)*\n\nIntroduces the bounded iterable source in a `for` loop.",
        ),
        "by" => Some(
            "**`by`** *(Gift P-1 contextual keyword)*\n\nSpecifies a deterministic step, ordering, or key projection.",
        ),
        "within" => Some(
            "**`within`** *(Gift P-1 contextual keyword)*\n\nSpecifies a bounded time or resource budget window.",
        ),
        "round" => Some(
            "**`round`** *(Gift P-1 contextual keyword)*\n\nSpecifies explicit deterministic rounding mode for exact `Decimal` arithmetic.",
        ),
        "break" => Some(
            "**`break`** *(Gift P-1 loop keyword)*\n\nExits the innermost enclosing bounded `for` loop.",
        ),
        "continue" => Some(
            "**`continue`** *(Gift P-1 loop keyword)*\n\nAdvances to the next iteration of the innermost enclosing `for` loop.",
        ),
        "Text" => Some("**`Text`** *(Gift v1 primitive)*\n\nUTF-8 encoded immutable text value."),
        "Outcome" => Some(
            "**`Outcome<T, E>`** *(Gift P-1 prelude type)*\n\nTyped fallible outcome (`Ok(T)` or domain error variant `.<Variant>`).",
        ),
        "Untrusted" => Some(
            "**`Untrusted<T>`** *(Gift Zone C taint wrapper)*\n\nMarks external input from Zone C host boundaries until validated via `check`.",
        ),
        _ => None,
    }
}

fn lookup_unified_dynamic_hover(uri: &str, src: &str, line: usize, word: &str) -> Option<String> {
    if crate::detect_surface(src) == crate::Surface::Legacy {
        return None;
    }
    if let Ok(entity) =
        gift_v1_frontend::omega_stage6_bitwidth_bridge::parse_omega_entity_intervals(src)
    {
        let mut matched_fields = Vec::new();
        for f in &entity.fields {
            if f.name == word {
                let opt =
                    gift_v1_frontend::omega_bitwidth_synth::synthesize_optimal_int(f.interval);
                matched_fields.push(format!(
                    "- `{}.{}`: 值域 `[{}..={}]` → 自动压缩 Rust 原生位宽 **`{}`**",
                    entity.entity_name,
                    f.name,
                    f.interval.lo,
                    f.interval.hi,
                    opt.rust_type_name()
                ));
            }
        }
        if !matched_fields.is_empty() {
            return Some(format!(
                "**`{word}`** *(Gift 位宽与守恒透视)*\n\n{}",
                matched_fields.join("\n")
            ));
        }
        if entity.entity_name == word
            && let Ok(cg) =
                gift_v1_frontend::omega_stage6_bitwidth_bridge::emit_stage6_bitwidth_rust(src)
        {
            return Some(format!(
                "**`{word}`** *(Gift 实体布局与 Wall-2 已证)*\n\n- 最优紧凑布局: `{} B`\n- 压缩比 vs i64: `{} bps`",
                cg.optimal_packed_bytes, cg.memory_saved_vs_i64_bps
            ));
        }
    }
    let frontend = gift_v1_frontend::p1_canonical::P1CanonicalFrontend::new();
    match frontend.check_p1_end_to_end(uri, src) {
        Ok(report) => {
            if let Ok(cst) = frontend.parse_p1_cst(src) {
                for item in &cst.items {
                    match item {
                        gift_v1_frontend::v27_unified_cst::CstItem::Unit(u) => {
                            if u.name == word {
                                return Some(format!(
                                    "**`{word}`** *(P-1 Unit · Wall2 `{}`)*\n\n- 字段数: `{}`",
                                    report.wall2_tag,
                                    u.fields.len()
                                ));
                            }
                            for f in &u.fields {
                                if f.name == word {
                                    return Some(format!(
                                        "**`{}.{}`** *(P-1 Unit 字段 · Wall2 `{}`)*\n\n- 类型: `{:?}`",
                                        u.name, f.name, report.wall2_tag, f.ty
                                    ));
                                }
                            }
                        }
                        gift_v1_frontend::v27_unified_cst::CstItem::Decide(d) if d.name == word => {
                            return Some(format!(
                                "**`{word}`** *(P-1 Decide · Wall2 `{}`)*",
                                report.wall2_tag
                            ));
                        }
                        gift_v1_frontend::v27_unified_cst::CstItem::Fn(f) if f.name == word => {
                            return Some(format!(
                                "**`{word}`** *(P-1 Fn · Wall2 `{}`)*",
                                report.wall2_tag
                            ));
                        }
                        _ => {}
                    }
                }
            }
            None
        }
        Err(errs) => {
            let lsp_line1 = line + 1;
            let hit = errs
                .iter()
                .find(|d| d.contains(&format!("({lsp_line1}:")) || d.contains(word))
                .or_else(|| errs.first())?;
            let (code, msg, _, _) = parse_p1_diag_line(hit);
            Some(format!("**[{code}]** `{msg}`"))
        }
    }
}

fn lookup_local_symbol_hover(src: &str, symbol: &str) -> Option<String> {
    let (line_idx, _) = find_local_definition(src, symbol)?;
    let def_line = src.lines().nth(line_idx)?.trim();
    Some(format!(
        "```gift\n{def_line}\n```\n\nDefined on line {}.",
        line_idx + 1
    ))
}

/// Converts a 0-based UTF-16 code-unit column offset within `line` into a valid
/// UTF-8 byte offset on a character boundary (clamped safely to `line.len()`).
pub fn utf16_col_to_byte_offset(line: &str, utf16_col: u32) -> usize {
    let mut cur_utf16: u32 = 0;
    for (byte_idx, ch) in line.char_indices() {
        if cur_utf16 >= utf16_col {
            return byte_idx;
        }
        let ch_utf16 = ch.len_utf16() as u32;
        if cur_utf16.saturating_add(ch_utf16) > utf16_col {
            return byte_idx;
        }
        cur_utf16 = cur_utf16.saturating_add(ch_utf16);
    }
    line.len()
}

/// Converts a 0-based UTF-8 byte offset within `line` into a 0-based UTF-16
/// code-unit column offset (clamped safely to `line.len()` and character boundaries).
pub fn byte_offset_to_utf16_col(line: &str, byte_col: usize) -> u32 {
    let clamped = byte_col.min(line.len());
    let mut utf16_col: u32 = 0;
    for (byte_idx, ch) in line.char_indices() {
        if byte_idx.saturating_add(ch.len_utf8()) > clamped {
            break;
        }
        utf16_col = utf16_col.saturating_add(ch.len_utf16() as u32);
    }
    utf16_col
}

fn utf16_position_to_byte_offset(src: &str, target_line: u32, target_utf16_col: u32) -> usize {
    let target = target_line as usize;
    let mut cur_line: usize = 0;
    let mut line_start: usize = 0;
    let bytes = src.as_bytes();
    let len = bytes.len();

    while cur_line < target && line_start < len {
        match bytes[line_start..].iter().position(|&b| b == b'\n') {
            Some(rel_nl) => {
                line_start += rel_nl + 1;
                cur_line += 1;
            }
            None => {
                return len;
            }
        }
    }

    if cur_line < target {
        return len;
    }

    let tail = &src[line_start..];
    let line_end_rel = tail.find('\n').unwrap_or(tail.len());
    let line_without_lf = &tail[..line_end_rel];
    let line_content = line_without_lf
        .strip_suffix('\r')
        .unwrap_or(line_without_lf);
    let col_bytes = utf16_col_to_byte_offset(line_content, target_utf16_col);
    let offset = line_start + col_bytes;
    debug_assert!(src.is_char_boundary(offset));
    offset
}

/// Applies LSP 3.17 `contentChanges` sequentially to `doc`.
///
/// When an entry carries a `range`, replaces the exact UTF-16 span safely;
/// when `range` is omitted or `null`, performs a full-document replacement.
pub fn apply_incremental_content_changes(doc: &str, changes: &[Value]) -> String {
    let mut current = doc.to_string();
    for change in changes {
        let Some(new_text) = change.get("text").and_then(Value::as_str) else {
            continue;
        };
        if let Some(range_val) = change.get("range").filter(|v| !v.is_null()) {
            let parsed_range = (|| -> Option<(u32, u32, u32, u32)> {
                let start = range_val.get("start")?;
                let end = range_val.get("end")?;
                let sl = u32::try_from(start.get("line")?.as_u64()?).ok()?;
                let sc = u32::try_from(start.get("character")?.as_u64()?).ok()?;
                let el = u32::try_from(end.get("line")?.as_u64()?).ok()?;
                let ec = u32::try_from(end.get("character")?.as_u64()?).ok()?;
                Some((sl, sc, el, ec))
            })();
            if let Some((sl, sc, el, ec)) = parsed_range {
                let start_byte = utf16_position_to_byte_offset(&current, sl, sc);
                let end_byte = utf16_position_to_byte_offset(&current, el, ec);
                let (lo, hi) = if start_byte <= end_byte {
                    (start_byte, end_byte)
                } else {
                    (end_byte, start_byte)
                };
                if current.is_char_boundary(lo) && current.is_char_boundary(hi) {
                    current.replace_range(lo..hi, new_text);
                }
            }
        } else {
            current = new_text.to_string();
        }
    }
    current
}

fn find_local_definition(src: &str, symbol: &str) -> Option<(usize, usize)> {
    const DECL_PREFIXES: [&str; 9] = [
        "fn ", "decide ", "type ", "design ", "effect ", "spec ", "port ", "bind ", "unit ",
    ];

    for (line_idx, raw_line) in src.lines().enumerate() {
        let trimmed_start = raw_line.len() - raw_line.trim_start().len();
        let rest = &raw_line[trimmed_start..];
        let (rest, pub_offset) = match rest.strip_prefix("pub ") {
            Some(stripped) => (stripped, 4),
            None => (rest, 0),
        };

        for prefix in DECL_PREFIXES {
            if let Some(after_kw) = rest.strip_prefix(prefix) {
                let name_len = after_kw
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .count();
                if &after_kw[..name_len] == symbol {
                    let col_bytes = trimmed_start + pub_offset + prefix.len();
                    let utf16_col = byte_offset_to_utf16_col(raw_line, col_bytes) as usize;
                    return Some((line_idx, utf16_col));
                }
            }
        }
        // Detect unified Gift entity and rule definitions: `Entity {`, `Entity:`, `rule_name(...)`.
        let ident_len = rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        if ident_len > 0 && &rest[..ident_len] == symbol {
            let after = rest[ident_len..].trim_start();
            if after.starts_with('(') || after.starts_with('{') || after.starts_with(':') {
                let col_bytes = trimmed_start + pub_offset;
                let utf16_col = byte_offset_to_utf16_col(raw_line, col_bytes) as usize;
                return Some((line_idx, utf16_col));
            }
        }
    }
    None
}

fn extract_word_range_at(
    src: &str,
    line: usize,
    character: usize,
) -> Option<(String, Range, usize)> {
    let target_line = src.lines().nth(line)?;
    let bytes = target_line.as_bytes();
    if bytes.is_empty() {
        return None;
    }

    let utf16_col = u32::try_from(character).unwrap_or(u32::MAX);
    let byte_off = utf16_col_to_byte_offset(target_line, utf16_col);
    let mut idx = if byte_off < bytes.len() {
        byte_off
    } else {
        bytes.len().saturating_sub(1)
    };
    if !is_ident_byte(bytes[idx]) {
        if idx > 0 && is_ident_byte(bytes[idx - 1]) {
            idx -= 1;
        } else {
            return None;
        }
    }

    let mut start = idx;
    while start > 0 && is_ident_byte(bytes[start - 1]) {
        start -= 1;
    }
    let mut end = idx + 1;
    while end < bytes.len() && is_ident_byte(bytes[end]) {
        end += 1;
    }

    let start_utf16 = byte_offset_to_utf16_col(target_line, start);
    let end_utf16 = byte_offset_to_utf16_col(target_line, end);
    let range = Range::new(
        Position::new(line as u32, start_utf16),
        Position::new(line as u32, end_utf16),
    );
    target_line
        .get(start..end)
        .map(|word| (word.to_string(), range, start))
}

fn extract_word_at(src: &str, line: usize, character: usize) -> Option<String> {
    extract_word_range_at(src, line, character).map(|(word, _, _)| word)
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn document_end_position(src: &str) -> (usize, usize) {
    let mut line = 0usize;
    let mut col = 0usize;
    for ch in src.chars() {
        if ch == '\n' {
            line += 1;
            col = 0;
        } else {
            col += ch.len_utf16();
        }
    }
    (line, col)
}

// ============================================================================
// LSP Parameter Extractors & JSON-RPC 2.0 Serializers (serde_json + lsp-types)
// ============================================================================

#[derive(Serialize)]
struct JsonRpcResponse<'a, T: Serialize> {
    jsonrpc: &'static str,
    id: &'a Value,
    result: T,
}

#[derive(Serialize)]
struct JsonRpcErrorBody<'a> {
    code: i64,
    message: &'a str,
}

#[derive(Serialize)]
struct JsonRpcErrorResponse<'a> {
    jsonrpc: &'static str,
    id: &'a Value,
    error: JsonRpcErrorBody<'a>,
}

#[derive(Serialize)]
struct JsonRpcNotification<T: Serialize> {
    jsonrpc: &'static str,
    method: &'static str,
    params: T,
}

// ============================================================================
// LSP 3.17 Daily Developer Features
// codeAction, documentSymbol, references, signatureHelp
// ============================================================================

/// Deterministic LSP 3.17 `WorkspaceEdit` backed by `BTreeMap`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GiftWorkspaceEdit {
    pub changes: BTreeMap<String, Vec<TextEdit>>,
}

/// Deterministic LSP 3.17 `CodeAction` quick-fix item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GiftCodeAction {
    pub title: String,
    pub kind: &'static str,
    pub is_preferred: bool,
    pub edit: GiftWorkspaceEdit,
}

/// Deterministic LSP 3.17 `DocumentSymbol` entry with hierarchical `children`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GiftDocumentSymbol {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub kind: u32,
    pub range: Range,
    pub selection_range: Range,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<GiftDocumentSymbol>,
}

/// Deterministic LSP 3.17 `PrepareRename` result (`{ range, placeholder }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GiftPrepareRenameResult {
    pub range: Range,
    pub placeholder: String,
}

/// Deterministic LSP 3.17 `Location` with total ordering for sorted reference lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GiftLocation {
    pub uri: String,
    pub range: Range,
}

fn extract_range_param(params: Option<&Value>) -> Option<Range> {
    let r = params?.get("range")?;
    let start = r.get("start")?;
    let end = r.get("end")?;
    let sl = u32::try_from(start.get("line")?.as_u64()?).ok()?;
    let sc = u32::try_from(start.get("character")?.as_u64()?).ok()?;
    let el = u32::try_from(end.get("line")?.as_u64()?).ok()?;
    let ec = u32::try_from(end.get("character")?.as_u64()?).ok()?;
    Some(Range::new(Position::new(sl, sc), Position::new(el, ec)))
}

fn extract_include_declaration(params: Option<&Value>) -> bool {
    params
        .and_then(|p| p.get("context"))
        .and_then(|c| c.get("includeDeclaration"))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

fn line_delete_range(lines: &[&str], line_idx: usize) -> Range {
    if line_idx + 1 < lines.len() {
        Range::new(
            Position::new(line_idx as u32, 0),
            Position::new((line_idx + 1) as u32, 0),
        )
    } else {
        Range::new(
            Position::new(line_idx as u32, 0),
            Position::new(
                line_idx as u32,
                lines.get(line_idx).map_or(0, |l| l.len()) as u32,
            ),
        )
    }
}

fn extract_err_variant_name(after_err: &str) -> String {
    let inner = after_err.split(')').next().unwrap_or(after_err).trim();
    let head = inner.split('(').next().unwrap_or(inner).trim();
    let after_colon = head.rsplit("::").next().unwrap_or(head).trim();
    let after_dot = after_colon.rsplit('.').next().unwrap_or(after_colon).trim();
    let ident_len = after_dot
        .bytes()
        .take_while(|b| is_scan_ident_continue(*b))
        .count();
    if ident_len > 0 && is_scan_ident_start(after_dot.as_bytes()[0]) {
        after_dot[..ident_len].to_string()
    } else {
        "Error".to_string()
    }
}

fn make_single_edit_action(
    uri: &str,
    title: String,
    range: Range,
    new_text: String,
) -> GiftCodeAction {
    let mut changes: BTreeMap<String, Vec<TextEdit>> = BTreeMap::new();
    changes.insert(uri.to_string(), vec![TextEdit::new(range, new_text)]);
    GiftCodeAction {
        title,
        kind: "quickfix",
        is_preferred: true,
        edit: GiftWorkspaceEdit { changes },
    }
}

/// Computes deterministic 1-step Fix-It quick-fix `CodeAction` items for a document.
pub fn compute_code_actions(uri: &str, src: &str, range: Option<Range>) -> Vec<GiftCodeAction> {
    let lines: Vec<&str> = src.lines().collect();
    let mut actions: Vec<GiftCodeAction> = Vec::new();

    for (line_idx, raw_line) in lines.iter().enumerate() {
        if let Some(req_range) = range {
            let line_u32 = line_idx as u32;
            if line_u32 < req_range.start.line || line_u32 > req_range.end.line {
                continue;
            }
        }

        let code_part = strip_line_comment(raw_line);
        let trimmed = code_part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let indent_len = raw_line.len() - raw_line.trim_start().len();
        let indent = &raw_line[..indent_len];

        // Quick-Fix 1: Legacy `else { Err(...) }` -> `check <cond> else .<Variant>`
        if let Some(else_err_pos) = code_part.find("else { Err(") {
            let after_err = &code_part[else_err_pos + "else { Err(".len()..];
            let variant = extract_err_variant_name(after_err);

            let guard_cond: Option<&str> = if let Some(rest) = trimmed.strip_prefix("when ") {
                rest.split('{').next().map(str::trim)
            } else if let Some(rest) = trimmed.strip_prefix("if ") {
                rest.split('{').next().map(str::trim)
            } else {
                None
            };

            if let Some(cond_raw) = guard_cond {
                let cond = if cond_raw.is_empty() {
                    "cond"
                } else {
                    cond_raw
                };
                let replacement = format!("{indent}check {cond} else .{variant}");
                let edit_range = Range::new(
                    Position::new(line_idx as u32, 0),
                    Position::new(line_idx as u32, raw_line.len() as u32),
                );
                actions.push(make_single_edit_action(
                    uri,
                    format!(
                        "Replace legacy `else {{ Err(...) }}` with `check {cond} else .{variant}`"
                    ),
                    edit_range,
                    replacement,
                ));
            } else {
                let end_col = match code_part[else_err_pos..].find('}') {
                    Some(rel) => else_err_pos + rel + 1,
                    None => code_part.trim_end().len(),
                };
                let edit_range = Range::new(
                    Position::new(line_idx as u32, else_err_pos as u32),
                    Position::new(line_idx as u32, end_col as u32),
                );
                actions.push(make_single_edit_action(
                    uri,
                    format!(
                        "Replace legacy `else {{ Err(...) }}` with `check ... else .{variant}`"
                    ),
                    edit_range,
                    format!("check cond else .{variant}"),
                ));
            }
        }

        // Quick-Fix 2: Remove redundant prelude `bind` or `use std.prelude`
        if let Some(after_bind) = trimmed.strip_prefix("bind ") {
            if let Some((lhs_raw, rhs_raw)) = after_bind.split_once('=') {
                let lhs = lhs_raw.split(':').next().unwrap_or(lhs_raw).trim();
                let rhs = rhs_raw.trim().trim_end_matches(';').trim();
                let is_prelude_sym = matches!(
                    lhs,
                    "prelude"
                        | "Int"
                        | "Bool"
                        | "Text"
                        | "Outcome"
                        | "Option"
                        | "Vec"
                        | "BTreeMap"
                        | "BTreeSet"
                        | "Ok"
                        | "Err"
                        | "Some"
                        | "None"
                );
                let is_prelude_rhs =
                    rhs.starts_with("std.prelude") || rhs.starts_with("std::prelude") || rhs == lhs;
                if !lhs.is_empty() && (is_prelude_sym || is_prelude_rhs) {
                    actions.push(make_single_edit_action(
                        uri,
                        format!("Remove redundant prelude `bind {lhs}`"),
                        line_delete_range(&lines, line_idx),
                        String::new(),
                    ));
                }
            }
        } else if trimmed.starts_with("use std.prelude") || trimmed.starts_with("use std::prelude")
        {
            actions.push(make_single_edit_action(
                uri,
                "Remove redundant `use std.prelude` import".to_string(),
                line_delete_range(&lines, line_idx),
                String::new(),
            ));
        }

        // Quick-Fix 3: Replace legacy `let` binding with `bind`
        if trimmed.starts_with("let ") {
            let edit_range = Range::new(
                Position::new(line_idx as u32, indent_len as u32),
                Position::new(line_idx as u32, (indent_len + 3) as u32),
            );
            actions.push(make_single_edit_action(
                uri,
                "Replace legacy `let` with `bind`".to_string(),
                edit_range,
                "bind".to_string(),
            ));
        }

        // Quick-Fix 4: Remove legacy trailing semicolon `;`
        let trimmed_end = code_part.trim_end();
        if trimmed_end.ends_with(';') {
            let semi_col = trimmed_end.len() - 1;
            let edit_range = Range::new(
                Position::new(line_idx as u32, semi_col as u32),
                Position::new(line_idx as u32, (semi_col + 1) as u32),
            );
            actions.push(make_single_edit_action(
                uri,
                "Remove legacy trailing semicolon `;`".to_string(),
                edit_range,
                String::new(),
            ));
        }
    }

    actions
}

fn compute_code_actions_from_db(
    db: &IncrementalLspDb,
    params: Option<&Value>,
) -> Vec<GiftCodeAction> {
    let Some(uri) = extract_text_document_uri(params) else {
        return Vec::new();
    };
    let Some(doc) = db.document(&uri) else {
        return Vec::new();
    };
    let range = extract_range_param(params);
    compute_code_actions(&uri, &doc.source, range)
}

fn extract_inline_record_fields(
    raw_line: &str,
    line_idx: usize,
    open_delim: char,
    close_delim: char,
) -> Vec<GiftDocumentSymbol> {
    let code_part = strip_line_comment(raw_line);
    let Some(open_pos) = code_part.find(open_delim) else {
        return Vec::new();
    };
    let delim_len = open_delim.len_utf8();
    let Some(after_open) = code_part.get(open_pos + delim_len..) else {
        return Vec::new();
    };
    let Some(rel_close) = after_open.rfind(close_delim) else {
        return Vec::new();
    };
    let Some(inner) = after_open.get(..rel_close) else {
        return Vec::new();
    };
    let inner_base = open_pos + delim_len;
    let mut fields = Vec::new();
    let mut seg_start = 0usize;
    let mut paren_depth = 0usize;
    let mut angle_depth = 0usize;

    for (idx, ch) in inner.char_indices() {
        match ch {
            '(' | '[' | '{' => paren_depth += 1,
            ')' | ']' | '}' => paren_depth = paren_depth.saturating_sub(1),
            '<' => angle_depth += 1,
            '>' => angle_depth = angle_depth.saturating_sub(1),
            ',' | ';' if paren_depth == 0 && angle_depth == 0 => {
                if let Some(sym) = parse_inline_field_segment(
                    raw_line,
                    line_idx,
                    inner_base + seg_start,
                    inner.get(seg_start..idx).unwrap_or(""),
                ) {
                    fields.push(sym);
                }
                seg_start = idx + ch.len_utf8();
            }
            _ => {}
        }
    }
    if seg_start < inner.len()
        && let Some(sym) = parse_inline_field_segment(
            raw_line,
            line_idx,
            inner_base + seg_start,
            inner.get(seg_start..).unwrap_or(""),
        )
    {
        fields.push(sym);
    }
    fields
}

fn parse_inline_field_segment(
    raw_line: &str,
    line_idx: usize,
    seg_base_byte: usize,
    segment: &str,
) -> Option<GiftDocumentSymbol> {
    let ws = segment.len() - segment.trim_start().len();
    let trimmed = segment.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = trimmed.as_bytes();
    if !is_scan_ident_start(bytes[0]) {
        return None;
    }
    let name_len = bytes
        .iter()
        .take_while(|b| is_scan_ident_continue(**b))
        .count();
    let name = &trimmed[..name_len];
    let after_name = trimmed[name_len..].trim_start();
    if !after_name.starts_with(':') || after_name.starts_with("::") {
        return None;
    }
    let name_start_byte = seg_base_byte + ws;
    let name_end_byte = name_start_byte + name_len;
    let seg_end_byte = name_start_byte + trimmed.len();
    let range = Range::new(
        Position::new(
            line_idx as u32,
            byte_offset_to_utf16_col(raw_line, name_start_byte),
        ),
        Position::new(
            line_idx as u32,
            byte_offset_to_utf16_col(raw_line, seg_end_byte),
        ),
    );
    let selection_range = Range::new(
        Position::new(
            line_idx as u32,
            byte_offset_to_utf16_col(raw_line, name_start_byte),
        ),
        Position::new(
            line_idx as u32,
            byte_offset_to_utf16_col(raw_line, name_end_byte),
        ),
    );
    Some(GiftDocumentSymbol {
        name: name.to_string(),
        detail: Some(trimmed.to_string()),
        kind: 8, // SymbolKind::FIELD
        range,
        selection_range,
        children: Vec::new(),
    })
}

fn scan_block_end(lines: &[&str], line_idx: usize, opens: usize, closes: usize) -> (usize, usize) {
    if opens > closes {
        let mut local_depth = opens - closes;
        let mut scan_line = line_idx;
        while local_depth > 0 && scan_line + 1 < lines.len() {
            scan_line += 1;
            let (o2, c2) = count_code_braces(lines.get(scan_line).copied().unwrap_or(""));
            local_depth = local_depth.saturating_add(o2).saturating_sub(c2);
        }
        (
            scan_line,
            lines.get(scan_line).map_or(0, |l| l.trim_end().len()),
        )
    } else {
        (
            line_idx,
            lines.get(line_idx).map_or(0, |l| l.trim_end().len()),
        )
    }
}

/// Extracts hierarchical `DocumentSymbol` trees (including `unit`/`type`/`port`/`design`
/// fields, methods, and invariants) with exact UTF-16 spans.
pub fn compute_document_symbols(src: &str) -> Vec<GiftDocumentSymbol> {
    const TOP_LEVEL_DECLS: [(&str, u32, bool); 9] = [
        ("type ", 23, true),    // SymbolKind::STRUCT (or 10 for sum types)
        ("fn ", 12, false),     // SymbolKind::FUNCTION
        ("decide ", 12, false), // SymbolKind::FUNCTION
        ("port ", 11, true),    // SymbolKind::INTERFACE
        ("unit ", 5, true),     // SymbolKind::CLASS
        ("design ", 5, true),   // SymbolKind::CLASS
        ("effect ", 11, true),  // SymbolKind::INTERFACE
        ("spec ", 2, true),     // SymbolKind::MODULE
        ("bind ", 13, false),   // SymbolKind::VARIABLE
    ];
    const MEMBER_METHODS: [&str; 3] = ["fn ", "decide ", "on "];
    const INVARIANT_KWS: [&str; 6] = [
        "always ",
        "keep ",
        "never ",
        "must ",
        "conserves ",
        "forbid ",
    ];

    struct SymbolFrame {
        symbol: GiftDocumentSymbol,
        open_depth: usize,
        collect_members: bool,
    }

    let lines: Vec<&str> = src.lines().collect();
    let mut symbols: Vec<GiftDocumentSymbol> = Vec::new();
    let mut stack: Vec<SymbolFrame> = Vec::new();
    let mut brace_depth: usize = 0;

    for (line_idx, raw_line) in lines.iter().enumerate() {
        let depth_before = brace_depth;
        let (opens, closes) = count_code_braces(raw_line);
        brace_depth = brace_depth.saturating_add(opens).saturating_sub(closes);

        let code_part = strip_line_comment(raw_line);
        let trimmed = code_part.trim();
        if !trimmed.is_empty() {
            let indent = raw_line.len() - raw_line.trim_start().len();
            let rest = code_part.get(indent..).unwrap_or(trimmed);
            let (after_pub, pub_len) = match rest.strip_prefix("pub ") {
                Some(s) => (s, 4usize),
                None => (rest, 0usize),
            };

            if depth_before == 0 {
                for (kw, default_kind, is_container) in TOP_LEVEL_DECLS {
                    if let Some(after_kw) = after_pub.strip_prefix(kw) {
                        let ws_after_kw = after_kw.len() - after_kw.trim_start().len();
                        let name_slice = &after_kw[ws_after_kw..];
                        let name_bytes = name_slice.as_bytes();
                        if name_bytes.is_empty() || !is_scan_ident_start(name_bytes[0]) {
                            break;
                        }
                        let name_len = name_bytes
                            .iter()
                            .take_while(|b| is_scan_ident_continue(**b))
                            .count();
                        let name = name_slice[..name_len].to_string();
                        let name_col = indent + pub_len + kw.len() + ws_after_kw;

                        let kind = if kw == "type " && after_kw.contains('|') {
                            10 // SymbolKind::ENUM
                        } else {
                            default_kind
                        };

                        let (end_line, end_col_bytes) =
                            scan_block_end(&lines, line_idx, opens, closes);
                        let end_line_str = lines.get(end_line).copied().unwrap_or("");
                        let range = Range::new(
                            Position::new(
                                line_idx as u32,
                                byte_offset_to_utf16_col(raw_line, indent),
                            ),
                            Position::new(
                                end_line as u32,
                                byte_offset_to_utf16_col(end_line_str, end_col_bytes),
                            ),
                        );
                        let selection_range = Range::new(
                            Position::new(
                                line_idx as u32,
                                byte_offset_to_utf16_col(raw_line, name_col),
                            ),
                            Position::new(
                                line_idx as u32,
                                byte_offset_to_utf16_col(raw_line, name_col + name_len),
                            ),
                        );

                        let mut inline_children = Vec::new();
                        if is_container && opens == closes {
                            if kw == "type " && after_kw.contains('(') && !after_kw.contains('|') {
                                inline_children =
                                    extract_inline_record_fields(raw_line, line_idx, '(', ')');
                            } else if after_kw.contains('{') && after_kw.contains('}') {
                                inline_children =
                                    extract_inline_record_fields(raw_line, line_idx, '{', '}');
                            }
                        }

                        let sym = GiftDocumentSymbol {
                            name,
                            detail: Some(trimmed.to_string()),
                            kind,
                            range,
                            selection_range,
                            children: inline_children,
                        };

                        if opens > closes {
                            stack.push(SymbolFrame {
                                symbol: sym,
                                open_depth: depth_before,
                                collect_members: is_container,
                            });
                        } else {
                            symbols.push(sym);
                        }
                        break;
                    }
                }
            } else if let Some((collect_members, open_depth)) =
                stack.last().map(|f| (f.collect_members, f.open_depth))
                && collect_members
                && depth_before == open_depth + 1
            {
                let mut matched_member = false;

                // 1. Nested methods: `fn`, `decide`, `on`
                for kw in MEMBER_METHODS {
                    if let Some(after_kw) = after_pub.strip_prefix(kw) {
                        let ws_after_kw = after_kw.len() - after_kw.trim_start().len();
                        let name_slice = &after_kw[ws_after_kw..];
                        let name_bytes = name_slice.as_bytes();
                        if !name_bytes.is_empty() && is_scan_ident_start(name_bytes[0]) {
                            let name_len = name_bytes
                                .iter()
                                .take_while(|b| is_scan_ident_continue(**b))
                                .count();
                            let name = name_slice[..name_len].to_string();
                            let name_col = indent + pub_len + kw.len() + ws_after_kw;
                            let (end_line, end_col_bytes) =
                                scan_block_end(&lines, line_idx, opens, closes);
                            let end_line_str = lines.get(end_line).copied().unwrap_or("");
                            let range = Range::new(
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, indent),
                                ),
                                Position::new(
                                    end_line as u32,
                                    byte_offset_to_utf16_col(end_line_str, end_col_bytes),
                                ),
                            );
                            let selection_range = Range::new(
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, name_col),
                                ),
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, name_col + name_len),
                                ),
                            );
                            let method_sym = GiftDocumentSymbol {
                                name,
                                detail: Some(trimmed.to_string()),
                                kind: 6, // SymbolKind::METHOD
                                range,
                                selection_range,
                                children: Vec::new(),
                            };
                            if opens > closes {
                                stack.push(SymbolFrame {
                                    symbol: method_sym,
                                    open_depth: depth_before,
                                    collect_members: false,
                                });
                            } else if let Some(parent) = stack.last_mut() {
                                parent.symbol.children.push(method_sym);
                            }
                            matched_member = true;
                        }
                        break;
                    }
                }

                // 2. Nested invariants: `always`, `keep`, `never`, `must`, `conserves`, `forbid`
                if !matched_member {
                    for inv_kw in INVARIANT_KWS {
                        if after_pub.starts_with(inv_kw) {
                            let kw_clean = inv_kw.trim_end();
                            let kw_start = indent + pub_len;
                            let kw_end = kw_start + kw_clean.len();
                            let range = Range::new(
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, indent),
                                ),
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, raw_line.trim_end().len()),
                                ),
                            );
                            let selection_range = Range::new(
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, kw_start),
                                ),
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, kw_end),
                                ),
                            );
                            if let Some(parent) = stack.last_mut() {
                                parent.symbol.children.push(GiftDocumentSymbol {
                                    name: trimmed.to_string(),
                                    detail: Some(format!("invariant ({kw_clean})")),
                                    kind: 7, // SymbolKind::PROPERTY
                                    range,
                                    selection_range,
                                    children: Vec::new(),
                                });
                            }
                            matched_member = true;
                            break;
                        }
                    }
                }

                // 3. Nested fields: `[pub ]<ident>: <Type> [= <default>]`
                if !matched_member {
                    let bytes = after_pub.as_bytes();
                    if !bytes.is_empty() && is_scan_ident_start(bytes[0]) {
                        let name_len = bytes
                            .iter()
                            .take_while(|b| is_scan_ident_continue(**b))
                            .count();
                        let field_name = &after_pub[..name_len];
                        let after_name = after_pub[name_len..].trim_start();
                        if !is_gift_keyword(field_name)
                            && after_name.starts_with(':')
                            && !after_name.starts_with("::")
                        {
                            let name_col = indent + pub_len;
                            let range = Range::new(
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, indent),
                                ),
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, raw_line.trim_end().len()),
                                ),
                            );
                            let selection_range = Range::new(
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, name_col),
                                ),
                                Position::new(
                                    line_idx as u32,
                                    byte_offset_to_utf16_col(raw_line, name_col + name_len),
                                ),
                            );
                            if let Some(parent) = stack.last_mut() {
                                parent.symbol.children.push(GiftDocumentSymbol {
                                    name: field_name.to_string(),
                                    detail: Some(trimmed.to_string()),
                                    kind: 8, // SymbolKind::FIELD
                                    range,
                                    selection_range,
                                    children: Vec::new(),
                                });
                            }
                        }
                    }
                }
            }
        }

        while let Some(top) = stack.last() {
            if brace_depth <= top.open_depth {
                if let Some(finished) = stack.pop() {
                    if let Some(enclosing) = stack.last_mut() {
                        enclosing.symbol.children.push(finished.symbol);
                    } else {
                        symbols.push(finished.symbol);
                    }
                }
            } else {
                break;
            }
        }
    }

    while let Some(finished) = stack.pop() {
        if let Some(enclosing) = stack.last_mut() {
            enclosing.symbol.children.push(finished.symbol);
        } else {
            symbols.push(finished.symbol);
        }
    }

    symbols
}

fn compute_document_symbols_from_db(
    db: &IncrementalLspDb,
    params: Option<&Value>,
) -> Vec<GiftDocumentSymbol> {
    let Some(uri) = extract_text_document_uri(params) else {
        return Vec::new();
    };
    let Some(doc) = db.document(&uri) else {
        return Vec::new();
    };
    compute_document_symbols(&doc.source)
}

fn is_declaration_site(raw_line: &str, ident_start: usize) -> bool {
    const DECL_KWS: [&str; 9] = [
        "fn", "type", "port", "unit", "bind", "decide", "effect", "design", "spec",
    ];
    let Some(prefix_raw) = raw_line.get(..ident_start) else {
        return false;
    };
    let prefix = prefix_raw.trim_end();
    for kw in DECL_KWS {
        if let Some(before) = prefix.strip_suffix(kw) {
            let boundary_ok =
                before.is_empty() || !is_scan_ident_continue(before.as_bytes()[before.len() - 1]);
            if boundary_ok {
                return true;
            }
        }
    }
    false
}

/// Scans all open documents in `IncrementalLspDb` for exact token-boundary matches
/// of the identifier at `(line, character)`, returning a deterministically sorted list.
pub fn compute_references(
    db: &IncrementalLspDb,
    uri: &str,
    line: usize,
    character: usize,
    include_declaration: bool,
) -> Vec<GiftLocation> {
    let Some(doc) = db.document(uri) else {
        return Vec::new();
    };
    let Some(target) = extract_word_at(&doc.source, line, character) else {
        return Vec::new();
    };

    let mut locations: Vec<GiftLocation> = Vec::new();
    for (doc_uri, state) in db.documents() {
        let mut block_comment_depth: usize = 0;
        for (line_idx, raw_line) in state.source.lines().enumerate() {
            let bytes = raw_line.as_bytes();
            let len = bytes.len();
            let mut i: usize = 0;

            while i < len {
                if block_comment_depth > 0 {
                    if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                        block_comment_depth += 1;
                        i += 2;
                    } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                        block_comment_depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                    continue;
                }
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
                    break;
                }
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    block_comment_depth = 1;
                    i += 2;
                    continue;
                }
                if bytes[i] == b'\x22' {
                    i += 1;
                    while i < len {
                        if bytes[i] == b'\\' {
                            i = (i + 2).min(len);
                            continue;
                        }
                        if bytes[i] == b'\x22' {
                            i += 1;
                            break;
                        }
                        i += 1;
                    }
                    continue;
                }
                if is_scan_ident_start(bytes[i]) {
                    let start = i;
                    while i < len && is_scan_ident_continue(bytes[i]) {
                        i += 1;
                    }
                    if raw_line[start..i] == target {
                        if !include_declaration && is_declaration_site(raw_line, start) {
                            continue;
                        }
                        let start_utf16 = byte_offset_to_utf16_col(raw_line, start);
                        let end_utf16 = byte_offset_to_utf16_col(raw_line, i);
                        locations.push(GiftLocation {
                            uri: doc_uri.clone(),
                            range: Range::new(
                                Position::new(line_idx as u32, start_utf16),
                                Position::new(line_idx as u32, end_utf16),
                            ),
                        });
                    }
                    continue;
                }
                i += 1;
            }
        }
    }

    locations.sort_by(|a, b| {
        (
            &a.uri,
            a.range.start.line,
            a.range.start.character,
            a.range.end.line,
            a.range.end.character,
        )
            .cmp(&(
                &b.uri,
                b.range.start.line,
                b.range.start.character,
                b.range.end.line,
                b.range.end.character,
            ))
    });
    locations
}

fn compute_references_from_db(db: &IncrementalLspDb, params: Option<&Value>) -> Vec<GiftLocation> {
    let Some((uri, line, character)) = extract_text_document_position(params) else {
        return Vec::new();
    };
    let include_declaration = extract_include_declaration(params);
    compute_references(db, &uri, line, character, include_declaration)
}

#[derive(Debug, Clone)]
struct CallScanFrame {
    callee: Option<String>,
    commas: u32,
    inner_brackets: usize,
}

fn is_gift_keyword(ident: &str) -> bool {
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
            | "pub"
            | "let"
            | "if"
            | "module"
            | "use"
            | "design"
            | "spec"
            | "effect"
            | "handle"
            | "on"
            | "must"
            | "conserves"
            | "forbid"
    )
}

fn is_valid_gift_identifier(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || !is_scan_ident_start(bytes[0]) {
        return false;
    }
    bytes.iter().all(|b| is_scan_ident_continue(*b)) && !is_gift_keyword(name)
}

fn is_byte_pos_in_code(src: &str, target_line: usize, target_byte_col: usize) -> bool {
    let mut block_comment_depth: usize = 0;
    for (line_idx, raw_line) in src.lines().enumerate() {
        let bytes = raw_line.as_bytes();
        let len = bytes.len();
        let mut i: usize = 0;
        while i < len {
            if line_idx == target_line && i == target_byte_col {
                return block_comment_depth == 0;
            }
            if block_comment_depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    block_comment_depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    block_comment_depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
                if line_idx == target_line && target_byte_col >= i {
                    return false;
                }
                break;
            }
            if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                block_comment_depth = 1;
                i += 2;
                continue;
            }
            if bytes[i] == b'\x22' {
                let str_start = i;
                i += 1;
                while i < len {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(len);
                        continue;
                    }
                    if bytes[i] == b'\x22' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                if line_idx == target_line && target_byte_col >= str_start && target_byte_col < i {
                    return false;
                }
                continue;
            }
            i += 1;
        }
        if line_idx == target_line {
            return block_comment_depth == 0;
        }
    }
    false
}

/// Validates and locates the identifier at `(line, character)` for `textDocument/prepareRename`.
pub fn compute_prepare_rename(
    db: &IncrementalLspDb,
    uri: &str,
    line: usize,
    character: usize,
) -> Option<GiftPrepareRenameResult> {
    let doc = db.document(uri)?;
    let (word, range, start_byte) = extract_word_range_at(&doc.source, line, character)?;
    if is_gift_keyword(&word) || !is_byte_pos_in_code(&doc.source, line, start_byte) {
        return None;
    }
    Some(GiftPrepareRenameResult {
        range,
        placeholder: word,
    })
}

fn compute_prepare_rename_from_db(
    db: &IncrementalLspDb,
    params: Option<&Value>,
) -> Option<GiftPrepareRenameResult> {
    let (uri, line, character) = extract_text_document_position(params)?;
    compute_prepare_rename(db, &uri, line, character)
}

/// Computes a deterministic cross-document `GiftWorkspaceEdit` renaming the identifier
/// at `(line, character)` to `new_name` across all open documents, skipping comments
/// and string literals.
pub fn compute_rename(
    db: &IncrementalLspDb,
    uri: &str,
    line: usize,
    character: usize,
    new_name: &str,
) -> Option<GiftWorkspaceEdit> {
    if !is_valid_gift_identifier(new_name) {
        return None;
    }
    let _ = compute_prepare_rename(db, uri, line, character)?;
    let locations = compute_references(db, uri, line, character, true);
    if locations.is_empty() {
        return None;
    }
    let mut changes: BTreeMap<String, Vec<TextEdit>> = BTreeMap::new();
    for loc in locations {
        changes
            .entry(loc.uri)
            .or_default()
            .push(TextEdit::new(loc.range, new_name.to_string()));
    }
    Some(GiftWorkspaceEdit { changes })
}

fn compute_rename_from_db(
    db: &IncrementalLspDb,
    params: Option<&Value>,
) -> Option<GiftWorkspaceEdit> {
    let (uri, line, character) = extract_text_document_position(params)?;
    let new_name = params?.get("newName")?.as_str()?;
    compute_rename(db, &uri, line, character, new_name)
}

fn compute_hover_from_db(db: &IncrementalLspDb, params: Option<&Value>) -> Option<Hover> {
    let (uri, line, character) = extract_text_document_position(params)?;
    let doc = db.document(&uri)?;
    let (word, range, _) = extract_word_range_at(&doc.source, line, character)?;

    let markdown = lookup_hover_markdown(&word)
        .map(str::to_string)
        .or_else(|| lookup_unified_dynamic_hover(&uri, &doc.source, line, &word))
        .or_else(|| {
            find_callable_signature(&doc.source, &word)
                .or_else(|| {
                    db.documents().iter().find_map(|(other_uri, other_doc)| {
                        if other_uri == &uri {
                            None
                        } else {
                            find_callable_signature(&other_doc.source, &word)
                        }
                    })
                })
                .map(|(sig, _)| format!("```gift\n{sig}\n```"))
        })
        .or_else(|| lookup_local_symbol_hover(&doc.source, &word))
        .or_else(|| {
            db.documents().iter().find_map(|(other_uri, other_doc)| {
                if other_uri == &uri {
                    None
                } else {
                    lookup_local_symbol_hover(&other_doc.source, &word)
                }
            })
        })?;

    Some(Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value: markdown,
        }),
        range: Some(range),
    })
}

fn cursor_byte_offset(src: &str, target_line: usize, target_col: usize) -> Option<usize> {
    let target_utf16 = u32::try_from(target_col).unwrap_or(u32::MAX);
    let mut current_line = 0usize;
    let mut line_start = 0usize;
    for (idx, ch) in src.char_indices() {
        if current_line == target_line {
            let line_tail = &src[line_start..];
            let line_end_rel = line_tail.find('\n').unwrap_or(line_tail.len());
            let line_str = &line_tail[..line_end_rel];
            let offset = line_start + utf16_col_to_byte_offset(line_str, target_utf16);
            debug_assert!(src.is_char_boundary(offset));
            return Some(offset);
        }
        if ch == '\n' {
            current_line += 1;
            line_start = idx + 1;
        }
    }
    if current_line == target_line {
        let line_tail = &src[line_start..];
        let offset = line_start + utf16_col_to_byte_offset(line_tail, target_utf16);
        debug_assert!(src.is_char_boundary(offset));
        Some(offset)
    } else {
        None
    }
}

fn find_active_call_at_position(src: &str, line: usize, character: usize) -> Option<(String, u32)> {
    let end_byte = cursor_byte_offset(src, line, character)?;
    let prefix = src.get(..end_byte)?;
    let bytes = prefix.as_bytes();
    let len = bytes.len();

    let mut stack: Vec<CallScanFrame> = Vec::new();
    let mut last_ident: Option<String> = None;
    let mut i: usize = 0;

    while i < len {
        let c = bytes[i];
        if c == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if c == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        if c == b'\x22' {
            last_ident = None;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                    continue;
                }
                if bytes[i] == b'\x22' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        if is_scan_ident_start(c) {
            let start = i;
            while i < len && is_scan_ident_continue(bytes[i]) {
                i += 1;
            }
            last_ident = Some(prefix[start..i].to_string());
            continue;
        }
        if c == b'(' {
            stack.push(CallScanFrame {
                callee: last_ident.take(),
                commas: 0,
                inner_brackets: 0,
            });
            i += 1;
            continue;
        }
        if c == b')' {
            let _ = stack.pop();
            last_ident = None;
            i += 1;
            continue;
        }
        if c == b'[' || c == b'{' {
            if let Some(top) = stack.last_mut() {
                top.inner_brackets += 1;
            }
            last_ident = None;
            i += 1;
            continue;
        }
        if c == b']' || c == b'}' {
            if let Some(top) = stack.last_mut() {
                top.inner_brackets = top.inner_brackets.saturating_sub(1);
            }
            last_ident = None;
            i += 1;
            continue;
        }
        if c == b',' {
            if let Some(top) = stack.last_mut()
                && top.inner_brackets == 0
            {
                top.commas += 1;
            }
            last_ident = None;
            i += 1;
            continue;
        }
        if !c.is_ascii_whitespace() {
            last_ident = None;
        }
        i += 1;
    }

    for frame in stack.iter().rev() {
        if let Some(callee) = &frame.callee {
            return Some((callee.clone(), frame.commas));
        }
    }
    None
}

fn find_callable_signature(src: &str, callee: &str) -> Option<(String, Vec<String>)> {
    for raw_line in src.lines() {
        let code_part = strip_line_comment(raw_line).trim();
        let rest = code_part
            .strip_prefix("pub ")
            .unwrap_or(code_part)
            .trim_start();

        let fn_after = rest
            .strip_prefix("fn ")
            .or_else(|| rest.strip_prefix("decide "))
            .or_else(|| rest.strip_prefix("rule "));
        if let Some(after_kw) = fn_after
            && let Some((name, _)) = leading_ident(after_kw)
            && name == callee
            && let Some((params, ret_type, ret_err_type)) = parse_fn_header_signature(raw_line)
        {
            let param_labels: Vec<String> = params
                .into_iter()
                .map(|(pname, ptype)| {
                    if ptype.is_empty() {
                        pname
                    } else {
                        format!("{pname}: {ptype}")
                    }
                })
                .collect();
            let params_joined = param_labels.join(", ");
            let sig_label = match (ret_type, ret_err_type) {
                (Some(ok_ty), Some(err_ty))
                    if !ok_ty.starts_with("Outcome") && !ok_ty.starts_with("Result") =>
                {
                    format!("fn {callee}({params_joined}) -> {ok_ty} ! {err_ty}")
                }
                (Some(ok_ty), _) => {
                    format!("fn {callee}({params_joined}) -> {ok_ty}")
                }
                (None, _) => format!("fn {callee}({params_joined})"),
            };
            return Some((sig_label, param_labels));
        }

        if let Some(after_type) = rest.strip_prefix("type ")
            && let Some((name, after_name)) = leading_ident(after_type)
            && name == callee
        {
            let trimmed_after = after_name.trim_start();
            if let Some(after_open) = trimmed_after.strip_prefix('(')
                && let Some(close_idx) = after_open.find(')')
            {
                let fields = parse_field_list(&after_open[..close_idx]);
                let param_labels: Vec<String> = fields
                    .into_iter()
                    .map(|(fname, ftype)| {
                        if ftype.is_empty() {
                            fname
                        } else {
                            format!("{fname}: {ftype}")
                        }
                    })
                    .collect();
                let sig_label = format!("type {callee}({})", param_labels.join(", "));
                return Some((sig_label, param_labels));
            }
        }
    }
    None
}

/// Computes active function signature and parameter labels for the call expression at cursor.
pub fn compute_signature_help(
    db: &IncrementalLspDb,
    uri: &str,
    line: usize,
    character: usize,
) -> Option<SignatureHelp> {
    let doc = db.document(uri)?;
    let (callee, active_param) = find_active_call_at_position(&doc.source, line, character)?;

    let mut found = find_callable_signature(&doc.source, &callee);
    if found.is_none() {
        for (other_uri, other_doc) in db.documents() {
            if other_uri == uri {
                continue;
            }
            if let Some(sig) = find_callable_signature(&other_doc.source, &callee) {
                found = Some(sig);
                break;
            }
        }
    }

    let (sig_label, param_labels) = found?;
    let parameters: Vec<ParameterInformation> = param_labels
        .into_iter()
        .map(|pl| ParameterInformation {
            label: ParameterLabel::Simple(pl),
            documentation: None,
        })
        .collect();
    let clamped_active = if parameters.is_empty() {
        0
    } else {
        active_param.min((parameters.len() - 1) as u32)
    };

    Some(SignatureHelp {
        signatures: vec![SignatureInformation {
            label: sig_label,
            documentation: None,
            parameters: Some(parameters),
            active_parameter: Some(clamped_active),
        }],
        active_signature: Some(0),
        active_parameter: Some(clamped_active),
    })
}

fn compute_signature_help_from_db(
    db: &IncrementalLspDb,
    params: Option<&Value>,
) -> Option<SignatureHelp> {
    let (uri, line, character) = extract_text_document_position(params)?;
    compute_signature_help(db, &uri, line, character)
}

fn p1_lsp_db() -> &'static Mutex<IncrementalLspDb> {
    static P1_DB: OnceLock<Mutex<IncrementalLspDb>> = OnceLock::new();
    P1_DB.get_or_init(|| Mutex::new(IncrementalLspDb::new()))
}

fn extract_text_document_uri(params: Option<&Value>) -> Option<String> {
    params?
        .get("textDocument")?
        .get("uri")?
        .as_str()
        .map(str::to_string)
}

fn extract_did_open(params: Option<&Value>) -> Option<(String, String)> {
    let td = params?.get("textDocument")?;
    let uri = td.get("uri")?.as_str()?.to_string();
    let text = td.get("text")?.as_str()?.to_string();
    Some((uri, text))
}

fn extract_did_change_events(params: Option<&Value>) -> Option<(String, Vec<Value>)> {
    let uri = extract_text_document_uri(params)?;
    let changes = params?.get("contentChanges")?.as_array()?;
    if changes.is_empty() {
        return None;
    }
    Some((uri, changes.clone()))
}

fn extract_text_document_position(params: Option<&Value>) -> Option<(String, usize, usize)> {
    let uri = extract_text_document_uri(params)?;
    let pos = params?.get("position")?;
    let line = usize::try_from(pos.get("line")?.as_u64()?).ok()?;
    let character = usize::try_from(pos.get("character")?.as_u64()?).ok()?;
    Some((uri, line, character))
}

fn format_result<T: Serialize>(id: Option<&Value>, result: &T) -> String {
    let env = JsonRpcResponse {
        jsonrpc: "2.0",
        id: id.unwrap_or(&Value::Null),
        result,
    };
    serde_json::to_string(&env)
        .unwrap_or_else(|_| r#"{"jsonrpc":"2.0","id":null,"result":null}"#.to_string())
}

fn format_error_response(id: Option<&Value>, code: i64, message: &str) -> String {
    let env = JsonRpcErrorResponse {
        jsonrpc: "2.0",
        id: id.unwrap_or(&Value::Null),
        error: JsonRpcErrorBody { code, message },
    };
    serde_json::to_string(&env).unwrap_or_else(|_| {
        r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32603,"message":"internal error"}}"#
            .to_string()
    })
}

fn diagnostic_severity_for_code(code: &str, message: &str) -> DiagnosticSeverity {
    let code_upper = code.trim();
    if code_upper.starts_with("W-")
        || code_upper.starts_with("WARN")
        || code_upper.eq_ignore_ascii_case("warning")
        || message.starts_with("warning:")
        || message.starts_with("WARNING:")
    {
        DiagnosticSeverity::WARNING
    } else {
        DiagnosticSeverity::ERROR
    }
}

fn compute_diagnostic_utf16_range(source: Option<&str>, line: usize, byte_col: usize) -> Range {
    if let Some(line_str) = source.and_then(|s| s.lines().nth(line)) {
        let mut start_byte = byte_col.min(line_str.len());
        while start_byte > 0 && !line_str.is_char_boundary(start_byte) {
            start_byte -= 1;
        }
        let bytes = line_str.as_bytes();
        let end_byte = if start_byte < bytes.len() {
            let b = bytes[start_byte];
            if is_scan_ident_start(b) {
                let mut e = start_byte + 1;
                while e < bytes.len() && is_scan_ident_continue(bytes[e]) {
                    e += 1;
                }
                e
            } else if b.is_ascii_digit() {
                let mut e = start_byte + 1;
                while e < bytes.len()
                    && (bytes[e].is_ascii_alphanumeric() || bytes[e] == b'_' || bytes[e] == b'.')
                {
                    e += 1;
                }
                e
            } else if b == b'@' {
                let mut e = start_byte + 1;
                while e < bytes.len() && is_scan_ident_continue(bytes[e]) {
                    e += 1;
                }
                e
            } else if b == b'\x22' {
                let mut e = start_byte + 1;
                while e < bytes.len() {
                    if bytes[e] == b'\\' {
                        e = (e + 2).min(bytes.len());
                        continue;
                    }
                    if bytes[e] == b'\x22' {
                        e += 1;
                        break;
                    }
                    e += 1;
                }
                e
            } else {
                let ch_len = line_str
                    .get(start_byte..)
                    .unwrap_or("")
                    .chars()
                    .next()
                    .map(char::len_utf8)
                    .unwrap_or(1);
                (start_byte + ch_len).min(bytes.len())
            }
        } else {
            start_byte
        };

        let start_utf16 = byte_offset_to_utf16_col(line_str, start_byte);
        let mut end_utf16 = byte_offset_to_utf16_col(line_str, end_byte);
        if end_utf16 <= start_utf16 {
            end_utf16 = start_utf16.saturating_add(1);
        }
        Range::new(
            Position::new(line as u32, start_utf16),
            Position::new(line as u32, end_utf16),
        )
    } else {
        let start = Position::new(line as u32, byte_col as u32);
        let end = Position::new(line as u32, byte_col.saturating_add(1) as u32);
        Range::new(start, end)
    }
}

fn format_publish_diagnostics(uri: &str, source: Option<&str>, diags: &[LspDiagnostic]) -> String {
    let diagnostics: Vec<Diagnostic> = diags
        .iter()
        .map(|d| {
            let range = compute_diagnostic_utf16_range(source, d.line, d.col);
            let severity = diagnostic_severity_for_code(&d.code, &d.message);
            Diagnostic {
                range,
                severity: Some(severity),
                code: Some(NumberOrString::String(d.code.clone())),
                code_description: None,
                source: Some("gift-lsp".to_string()),
                message: d.message.clone(),
                related_information: None,
                tags: None,
                data: None,
            }
        })
        .collect();
    if let Ok(parsed_uri) = Uri::from_str(uri) {
        let env = JsonRpcNotification {
            jsonrpc: "2.0",
            method: "textDocument/publishDiagnostics",
            params: PublishDiagnosticsParams {
                uri: parsed_uri,
                diagnostics,
                version: None,
            },
        };
        serde_json::to_string(&env).unwrap_or_default()
    } else {
        let env = JsonRpcNotification {
            jsonrpc: "2.0",
            method: "textDocument/publishDiagnostics",
            params: json!({ "uri": uri, "diagnostics": diagnostics }),
        };
        serde_json::to_string(&env).unwrap_or_default()
    }
}

/// Escapes a Rust string into a valid JSON string literal body (without outer quotes) via `serde_json`.
pub fn escape_json_string(input: &str) -> String {
    match serde_json::to_string(input) {
        Ok(quoted) if quoted.len() >= 2 => quoted
            .get(1..quoted.len() - 1)
            .unwrap_or("")
            .to_string(),
        _ => String::new(),
    }
}

// ============================================================================
// P-1 Zero-Dependency JSON-RPC 2.0 Stdio LSP Loop (E-03 / ADR-072 / ADR-073)
// ============================================================================

fn p1_escape_json(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\x22' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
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
    out
}

fn p1_skip_ws(bytes: &[u8], mut idx: usize) -> usize {
    while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }
    idx
}

fn p1_parse_json_string_at(s: &str, start: usize) -> Option<(String, usize)> {
    let bytes = s.as_bytes();
    if bytes.get(start) != Some(&b'\x22') {
        return None;
    }
    let mut i = start + 1;
    let mut out = String::new();
    while i < bytes.len() {
        match bytes[i] {
            b'\x22' => return Some((out, i + 1)),
            b'\\' => {
                i += 1;
                let esc = s.get(i..)?.chars().next()?;
                i += esc.len_utf8();
                match esc {
                    '\x22' => out.push('\x22'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let hex = s.get(i..i + 4)?;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                        i += 4;
                    }
                    other => out.push(other),
                }
            }
            _ => {
                let ch = s.get(i..)?.chars().next()?;
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    None
}

fn p1_parse_json_string_value(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let (val, end) = p1_parse_json_string_at(trimmed, 0)?;
    if trimmed
        .get(end..)
        .is_some_and(|rest| rest.trim().is_empty())
    {
        Some(val)
    } else {
        None
    }
}

fn p1_skip_json_value(s: &str, start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let first = *bytes.get(start)?;
    match first {
        b'\x22' => {
            let (_str_val, end) = p1_parse_json_string_at(s, start)?;
            Some(end)
        }
        b'{' | b'[' => {
            let mut i = start;
            let mut depth: usize = 0;
            let mut in_string = false;
            while i < bytes.len() {
                let b = bytes[i];
                if in_string {
                    if b == b'\\' {
                        i = (i + 2).min(bytes.len());
                        continue;
                    }
                    if b == b'\x22' {
                        in_string = false;
                    }
                    i += 1;
                    continue;
                }
                match b {
                    b'\x22' => in_string = true,
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth = depth.checked_sub(1)?;
                        if depth == 0 {
                            return Some(i + 1);
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            None
        }
        _ => {
            let mut i = start;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && !matches!(bytes[i], b',' | b'}' | b']')
            {
                i += 1;
            }
            if i > start { Some(i) } else { None }
        }
    }
}

fn p1_find_top_level_field<'a>(obj_json: &'a str, target_key: &str) -> Option<&'a str> {
    let bytes = obj_json.as_bytes();
    let mut i = p1_skip_ws(bytes, 0);
    if bytes.get(i) != Some(&b'{') {
        return None;
    }
    i += 1;

    loop {
        i = p1_skip_ws(bytes, i);
        if bytes.get(i) == Some(&b'}') {
            return None;
        }
        let (key, next_i) = p1_parse_json_string_at(obj_json, i)?;
        i = p1_skip_ws(bytes, next_i);
        if bytes.get(i) != Some(&b':') {
            return None;
        }
        i = p1_skip_ws(bytes, i + 1);
        let val_start = i;
        let val_end = p1_skip_json_value(obj_json, val_start)?;
        if key == target_key {
            return obj_json.get(val_start..val_end);
        }
        i = p1_skip_ws(bytes, val_end);
        match bytes.get(i) {
            Some(&b',') => i += 1,
            Some(&b'}') => return None,
            _ => return None,
        }
    }
}

fn p1_module_name_from_uri(uri: &str) -> String {
    let tail = uri.rsplit('/').next().unwrap_or("p1_lsp_doc");
    let stem = tail.strip_suffix(".gift").unwrap_or(tail);
    if stem.is_empty() {
        "p1_lsp_doc".to_string()
    } else {
        stem.to_string()
    }
}

fn p1_parse_diag_parts(raw: &str) -> (usize, usize, String, String) {
    let mut parts = raw.splitn(4, ':');
    if let (Some(p0), Some(p1), Some(p2), Some(p3)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
        && let (Ok(line1), Ok(col1)) = (p1.trim().parse::<usize>(), p2.trim().parse::<usize>())
    {
        return (
            line1.saturating_sub(1),
            col1.saturating_sub(1),
            p0.trim().to_string(),
            p3.trim().to_string(),
        );
    }

    if let Some((code, msg)) = raw.split_once(':') {
        let code_trimmed = code.trim();
        if code_trimmed.starts_with("E-") {
            return (0, 0, code_trimmed.to_string(), msg.trim().to_string());
        }
    }

    (0, 0, "E-P1-CHECK".to_string(), raw.trim().to_string())
}

fn p1_build_publish_diagnostics(uri: &str, text: &str) -> String {
    let module_name = p1_module_name_from_uri(uri);
    let diag_items = match gift_v1_frontend::spine_driver::spine_p1_check_source(&module_name, text)
    {
        Ok(_report) => String::new(),
        Err(errs) => {
            let mut items = Vec::with_capacity(errs.len());
            for raw in errs {
                let (line, col, code, msg) = p1_parse_diag_parts(&raw);
                let range = compute_diagnostic_utf16_range(Some(text), line, col);
                let severity_num = match diagnostic_severity_for_code(&code, &msg) {
                    DiagnosticSeverity::WARNING => 2u32,
                    _ => 1u32,
                };
                items.push(format!(
                    r#"{{"range":{{"start":{{"line":{},"character":{}}},"end":{{"line":{},"character":{}}}}},"severity":{severity_num},"code":"{}","source":"gift-p1-lsp","message":"{}"}}"#,
                    range.start.line,
                    range.start.character,
                    range.end.line,
                    range.end.character,
                    p1_escape_json(&code),
                    p1_escape_json(&msg)
                ));
            }
            items.join(",")
        }
    };

    format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":"{}","diagnostics":[{diag_items}]}}}}"#,
        p1_escape_json(uri)
    )
}

fn p1_is_exit_notification(raw_json: &str) -> bool {
    p1_find_top_level_field(raw_json, "method")
        .and_then(p1_parse_json_string_value)
        .as_deref()
        == Some("exit")
}

/// Zero-external-dependency JSON-RPC 2.0 message handler for the Gift P-1 LSP surface.
///
/// Handles `initialize`, `textDocument/didOpen`, `textDocument/didChange` (real-time
/// `spine_p1_check_source` diagnostics), `textDocument/hover` (P-1 22 keywords & EB-2
/// 3-zone documentation), `shutdown`, and `exit`.
pub fn handle_p1_jsonrpc_message(raw_json: &str) -> Option<String> {
    let trimmed = raw_json.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return Some(
            r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error: expected JSON object"}}"#
                .to_string(),
        );
    }

    let id_raw = p1_find_top_level_field(trimmed, "id");
    let id_json = id_raw.unwrap_or("null");
    let method = p1_find_top_level_field(trimmed, "method")
        .and_then(p1_parse_json_string_value)
        .unwrap_or_default();
    let params = p1_find_top_level_field(trimmed, "params");

    match method.as_str() {
        "initialize" => Some(format!(
            r#"{{"jsonrpc":"2.0","id":{id_json},"result":{{"capabilities":{{"textDocumentSync":2,"hoverProvider":true,"codeActionProvider":true,"documentSymbolProvider":true,"referencesProvider":true,"renameProvider":{{"prepareProvider":true}},"signatureHelpProvider":{{"triggerCharacters":["(",","]}}}},"serverInfo":{{"name":"gift-p1-lsp","version":"0.1.0"}}}}}}"#
        )),
        "initialized" | "exit" | "$/cancelRequest" => None,
        "textDocument/didOpen" => {
            let td = params.and_then(|p| p1_find_top_level_field(p, "textDocument"))?;
            let uri = p1_find_top_level_field(td, "uri").and_then(p1_parse_json_string_value)?;
            let text =
                p1_find_top_level_field(td, "text").and_then(p1_parse_json_string_value)?;
            if let Ok(mut db) = p1_lsp_db().lock() {
                let _ = db.update_document_incremental(&uri, &text);
            }
            Some(p1_build_publish_diagnostics(&uri, &text))
        }
        "textDocument/didChange" => {
            let parsed_val = serde_json::from_str::<Value>(trimmed).ok()?;
            let parsed_params = parsed_val.get("params");
            let (uri, changes) = extract_did_change_events(parsed_params)?;
            let updated_text = if let Ok(mut db) = p1_lsp_db().lock() {
                let prev_doc = db
                    .document(&uri)
                    .map(|d| d.source.as_str())
                    .unwrap_or("");
                let next_text = apply_incremental_content_changes(prev_doc, &changes);
                let _ = db.update_document_incremental(&uri, &next_text);
                next_text
            } else {
                apply_incremental_content_changes("", &changes)
            };
            Some(p1_build_publish_diagnostics(&uri, &updated_text))
        }
        "textDocument/didSave" => {
            let parsed_val = serde_json::from_str::<Value>(trimmed).ok()?;
            let parsed_params = parsed_val.get("params");
            let uri = extract_text_document_uri(parsed_params)?;
            let maybe_text = parsed_params
                .and_then(|p| p.get("text"))
                .and_then(Value::as_str)
                .map(str::to_string);
            let saved_text = if let Ok(mut db) = p1_lsp_db().lock() {
                if let Some(text) = maybe_text {
                    let _ = db.update_document_incremental(&uri, &text);
                    Some(text)
                } else {
                    db.document(&uri).map(|d| d.source.clone())
                }
            } else {
                maybe_text
            };
            saved_text.map(|text| p1_build_publish_diagnostics(&uri, &text))
        }
        "textDocument/didClose" => {
            let td = params.and_then(|p| p1_find_top_level_field(p, "textDocument"))?;
            let uri = p1_find_top_level_field(td, "uri").and_then(p1_parse_json_string_value)?;
            if let Ok(mut db) = p1_lsp_db().lock() {
                let _ = db.close_document(&uri);
            }
            Some(format!(
                r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":"{}","diagnostics":[]}}}}"#,
                p1_escape_json(&uri)
            ))
        }
        "textDocument/hover" => {
            let parsed_val = serde_json::from_str::<Value>(trimmed).ok();
            let parsed_id = parsed_val.as_ref().and_then(|v| v.get("id"));
            let parsed_params = parsed_val.as_ref().and_then(|v| v.get("params"));
            let hover = match p1_lsp_db().lock() {
                Ok(db) => compute_hover_from_db(&db, parsed_params),
                Err(_) => None,
            };
            Some(format_result(parsed_id, &hover))
        }
        "textDocument/prepareRename" => {
            let parsed_val = serde_json::from_str::<Value>(trimmed).ok();
            let parsed_id = parsed_val.as_ref().and_then(|v| v.get("id"));
            let parsed_params = parsed_val.as_ref().and_then(|v| v.get("params"));
            let prep = match p1_lsp_db().lock() {
                Ok(db) => compute_prepare_rename_from_db(&db, parsed_params),
                Err(_) => None,
            };
            Some(format_result(parsed_id, &prep))
        }
        "textDocument/rename" => {
            let parsed_val = serde_json::from_str::<Value>(trimmed).ok();
            let parsed_id = parsed_val.as_ref().and_then(|v| v.get("id"));
            let parsed_params = parsed_val.as_ref().and_then(|v| v.get("params"));
            let edit = match p1_lsp_db().lock() {
                Ok(db) => compute_rename_from_db(&db, parsed_params),
                Err(_) => None,
            };
            Some(format_result(parsed_id, &edit))
        }
        "textDocument/codeAction" => {
            let parsed_val = serde_json::from_str::<Value>(trimmed).ok();
            let parsed_id = parsed_val.as_ref().and_then(|v| v.get("id"));
            let parsed_params = parsed_val.as_ref().and_then(|v| v.get("params"));
            let actions = match p1_lsp_db().lock() {
                Ok(db) => compute_code_actions_from_db(&db, parsed_params),
                Err(_) => Vec::new(),
            };
            Some(format_result(parsed_id, &actions))
        }
        "textDocument/documentSymbol" => {
            let parsed_val = serde_json::from_str::<Value>(trimmed).ok();
            let parsed_id = parsed_val.as_ref().and_then(|v| v.get("id"));
            let parsed_params = parsed_val.as_ref().and_then(|v| v.get("params"));
            let symbols = match p1_lsp_db().lock() {
                Ok(db) => compute_document_symbols_from_db(&db, parsed_params),
                Err(_) => Vec::new(),
            };
            Some(format_result(parsed_id, &symbols))
        }
        "textDocument/references" => {
            let parsed_val = serde_json::from_str::<Value>(trimmed).ok();
            let parsed_id = parsed_val.as_ref().and_then(|v| v.get("id"));
            let parsed_params = parsed_val.as_ref().and_then(|v| v.get("params"));
            let locations = match p1_lsp_db().lock() {
                Ok(db) => compute_references_from_db(&db, parsed_params),
                Err(_) => Vec::new(),
            };
            Some(format_result(parsed_id, &locations))
        }
        "textDocument/signatureHelp" => {
            let parsed_val = serde_json::from_str::<Value>(trimmed).ok();
            let parsed_id = parsed_val.as_ref().and_then(|v| v.get("id"));
            let parsed_params = parsed_val.as_ref().and_then(|v| v.get("params"));
            let sig_help = match p1_lsp_db().lock() {
                Ok(db) => compute_signature_help_from_db(&db, parsed_params),
                Err(_) => None,
            };
            Some(format_result(parsed_id, &sig_help))
        }
        "shutdown" => Some(format!(r#"{{"jsonrpc":"2.0","id":{id_json},"result":null}}"#)),
        "" => id_raw.map(|id| {
            format!(
                r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32600,"message":"Invalid Request: missing method"}}}}"#
            )
        }),
        other => id_raw.map(|id| {
            format!(
                r#"{{"jsonrpc":"2.0","id":{id},"error":{{"code":-32601,"message":"Method not found: {}"}}}}"#,
                p1_escape_json(other)
            )
        }),
    }
}

/// Runs the P-1 JSON-RPC 2.0 `Content-Length: N\r\n\r\n<payload>` loop over any `BufRead`/`Write`.
pub fn run_p1_stdio_loop_io<R: BufRead, W: Write>(mut reader: R, mut writer: W) -> io::Result<()> {
    while let Some(payload) = read_lsp_frame(&mut reader)? {
        if p1_is_exit_notification(&payload) {
            let _ = handle_p1_jsonrpc_message(&payload);
            break;
        }
        if let Some(response) = handle_p1_jsonrpc_message(&payload) {
            write_lsp_frame(&mut writer, &response)?;
            writer.flush()?;
        }
    }
    Ok(())
}

/// Runs the real `stdin`/`stdout` `Content-Length: N\r\n\r\n<payload>` JSON-RPC 2.0 event loop
/// for the Gift Language Server until `exit` or EOF.
///
/// Under `--features sota-wheels`, routes through `run_sota_stdio_loop()`
/// (`lsp_server::Connection::stdio()` + `IncrementalLspDb`).
pub fn run_stdio_lsp_loop() -> std::io::Result<()> {
    #[cfg(feature = "sota-wheels")]
    {
        run_sota_stdio_loop()
    }
    #[cfg(not(feature = "sota-wheels"))]
    {
        let stdin = io::stdin();
        let stdout = io::stdout();
        let reader = io::BufReader::new(stdin.lock());
        let writer = stdout.lock();
        run_p1_stdio_loop_io(reader, writer)
    }
}

// ============================================================================
// Unit & End-to-End Framed Session Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn frame(json: &str) -> String {
        format!("Content-Length: {}\r\n\r\n{}", json.len(), json)
    }

    fn read_all_frames(buf: &[u8]) -> Vec<String> {
        let mut cursor = Cursor::new(buf);
        let mut frames = Vec::new();
        while let Some(msg) = read_lsp_frame(&mut cursor).expect("valid LSP frame") {
            frames.push(msg);
        }
        frames
    }

    #[test]
    fn full_framed_stdio_session_initialize_didopen_hover_formatting_shutdown_exit() {
        let sample_src = "fn main() -> Int {\nlet x: Int = 10;\nx +? 5\n}\n";
        let escaped_src = escape_json_string(sample_src);

        let mut input_stream = String::new();
        // 1. initialize
        input_stream.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"rootUri":null,"capabilities":{}}}"#,
        ));
        // 2. textDocument/didOpen
        input_stream.push_str(&frame(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///app/main.gift","languageId":"gift","version":1,"text":"{escaped_src}"}}}}}}"#
        )));
        // 3. textDocument/hover on `Int` (line 0, char 14)
        input_stream.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///app/main.gift"},"position":{"line":0,"character":14}}}"#,
        ));
        // 4. textDocument/formatting
        input_stream.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///app/main.gift"},"options":{"tabSize":4,"insertSpaces":true}}}"#,
        ));
        // 5. shutdown
        input_stream.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":4,"method":"shutdown","params":null}"#,
        ));
        // 6. exit
        input_stream.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

        let reader = Cursor::new(input_stream.into_bytes());
        let mut output_bytes: Vec<u8> = Vec::new();

        run_stdio_loop(reader, &mut output_bytes).expect("stdio loop succeeds");

        let responses = read_all_frames(&output_bytes);
        assert_eq!(responses.len(), 5, "expected 5 framed LSP messages");

        // 1. Verify initialize capabilities
        assert!(responses[0].contains(r#""id":1"#));
        assert!(responses[0].contains(r#""textDocumentSync":2"#));
        assert!(responses[0].contains(r#""hoverProvider":true"#));
        assert!(responses[0].contains(r#""documentFormattingProvider":true"#));
        assert!(responses[0].contains(r#""definitionProvider":true"#));
        assert!(responses[0].contains(r#""inlayHintProvider":true"#));

        // 2. Verify didOpen publishDiagnostics (clean valid Gift program -> 0 diagnostics)
        assert!(responses[1].contains(r#""method":"textDocument/publishDiagnostics""#));
        assert!(responses[1].contains(r#""uri":"file:///app/main.gift""#));
        assert!(responses[1].contains(r#""diagnostics":[]"#));

        // 3. Verify hover markdown for `Int`
        assert!(responses[2].contains(r#""id":2"#));
        assert!(responses[2].contains(r#""kind":"markdown""#));
        assert!(responses[2].contains("128-bit exact integer"));

        // 4. Verify formatting TextEdit indents the body by 4 spaces
        assert!(responses[3].contains(r#""id":3"#));
        assert!(responses[3].contains(r#"    let x: Int = 10;\n    x +? 5\n"#));

        // 5. Verify shutdown returns null result
        assert_eq!(responses[4], r#"{"jsonrpc":"2.0","id":4,"result":null}"#);
    }

    #[test]
    fn diagnostics_detect_forbidden_at_hashmap_day_duration_and_unbalanced_braces() {
        let bad_src = concat!(
            "@inline\n",
            "fn bad() -> Int {\n",
            "    let m: HashMap<Int, Int> = 0;\n",
            "    let ttl = 1d;\n",
            "    if true {\n",
            "        1\n",
            "}\n"
        );

        let diags = check_gift_document(bad_src);
        let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();

        assert!(
            codes.contains(&"E-SYN-NO-AT-ATTR"),
            "missing @ diag: {codes:?}"
        );
        assert!(
            codes.contains(&"E-COL-NONDETERMINISTIC"),
            "missing HashMap diag: {codes:?}"
        );
        assert!(
            codes.contains(&"E-LIT-DURATION-NO-DAYS"),
            "missing 1d diag: {codes:?}"
        );
        assert!(
            codes.contains(&"E-SYN-UNBALANCED-BRACE"),
            "missing brace diag: {codes:?}"
        );
    }

    #[test]
    fn did_change_updates_document_and_republishes_diagnostics() {
        let mut server = LspServer::new();
        let _ =
            server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);

        let open_msg = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///ledger.gift","text":"@bad\nfn main() -> Int { 1 }"}}}"#;
        let out_open = server.handle_message(open_msg);
        assert_eq!(out_open.len(), 1);
        assert!(out_open[0].contains("E-SYN-NO-AT-ATTR"));

        let change_msg = r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"file:///ledger.gift","version":2},"contentChanges":[{"text":"fn main() -> Int { 1 +? 2 }"}]}}"#;
        let out_change = server.handle_message(change_msg);
        assert_eq!(out_change.len(), 1);
        assert!(out_change[0].contains(r#""diagnostics":[]"#));
        assert_eq!(
            server
                .documents()
                .get("file:///ledger.gift")
                .map(String::as_str),
            Some("fn main() -> Int { 1 +? 2 }")
        );
    }

    #[test]
    fn hover_covers_core_gift_keywords_and_types() {
        let mut server = LspServer::new();
        let _ =
            server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
        let src = "design Ledger {\n    spec conserves Decimal BTreeMap\n}\n";
        let open = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///d.gift","text":"{}"}}}}}}"#,
            escape_json_string(src)
        );
        server.handle_message(&open);

        let cases = [
            (0usize, 1usize, "deterministic state machine"),
            (1usize, 5usize, "formal specification"),
            (1usize, 10usize, "conservation invariant"),
            (1usize, 20usize, "Fixed-scale exact decimal"),
            (1usize, 28usize, "Ordered key-value map"),
        ];

        for (idx, (line, col, expected_snippet)) in cases.iter().enumerate() {
            let req = format!(
                r#"{{"jsonrpc":"2.0","id":{},"method":"textDocument/hover","params":{{"textDocument":{{"uri":"file:///d.gift"}},"position":{{"line":{},"character":{}}}}}}}"#,
                idx + 10,
                line,
                col
            );
            let resp = server.handle_message(&req);
            assert_eq!(resp.len(), 1);
            assert!(
                resp[0].contains(expected_snippet),
                "expected `{expected_snippet}` in hover response: {}",
                resp[0]
            );
        }
    }

    #[test]
    fn decimal_literal_with_d_suffix_is_not_flagged_as_day_duration() {
        let src = "fn price() -> Int {\n    let p = 10.50d;\n    1\n}\n";
        let diags = check_gift_document(src);
        assert!(
            !diags.iter().any(|d| d.code == "E-LIT-DURATION-NO-DAYS"),
            "decimal literal `10.50d` must not trigger E-LIT-DURATION-NO-DAYS: {diags:?}"
        );
    }

    #[test]
    fn definition_locates_local_function_declaration() {
        let mut server = LspServer::new();
        let _ =
            server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
        let src = "fn helper() -> Int { 42 }\nfn main() -> Int { helper() }\n";
        let open = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///def.gift","text":"{}"}}}}}}"#,
            escape_json_string(src)
        );
        server.handle_message(&open);

        let req = r#"{"jsonrpc":"2.0","id":99,"method":"textDocument/definition","params":{"textDocument":{"uri":"file:///def.gift"},"position":{"line":1,"character":21}}}"#;
        let resp = server.handle_message(req);
        assert_eq!(resp.len(), 1);
        assert!(resp[0].contains(r#""uri":"file:///def.gift""#));
        assert!(resp[0].contains(r#""line":0,"character":3"#));
    }

    #[test]
    fn unified_inlay_hint_hover_formatting_and_counterexample_diagnostics_end_to_end() {
        let mut server = LspServer::new();
        let _ =
            server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
        let src = "\
unit Escrow3 {
  buyer: Int
  seller: Int
  fee: Int
}

decide main() -> Int {
  1
}
";
        let open = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///escrow.gift","languageId":"gift","version":1,"text":"{}"}}}}}}"#,
            escape_json_string(src)
        );
        let open_res = server.handle_message(&open);
        assert!(
            open_res[0].contains(r#""diagnostics":[]"#),
            "unexpected diags: {}",
            open_res[0]
        );

        let inlay_req = r#"{"jsonrpc":"2.0","id":10,"method":"textDocument/inlayHint","params":{"textDocument":{"uri":"file:///escrow.gift"}}}"#;
        let inlay_resp = server.handle_message(inlay_req);
        assert_eq!(inlay_resp.len(), 1);
        assert!(
            inlay_resp[0].contains("Wall2"),
            "expected Wall2 badge: {}",
            inlay_resp[0]
        );

        let hover_req = r#"{"jsonrpc":"2.0","id":11,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///escrow.gift"},"position":{"line":1,"character":3}}}"#;
        let hover_resp = server.handle_message(hover_req);
        assert!(
            hover_resp[0].contains("buyer"),
            "expected buyer dynamic hover: {}",
            hover_resp[0]
        );

        let fmt_req = r#"{"jsonrpc":"2.0","id":12,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///escrow.gift"},"options":{"tabSize":4,"insertSpaces":true}}}"#;
        let fmt_resp = server.handle_message(fmt_req);
        assert!(
            fmt_resp[0].contains("unit Escrow3 {"),
            "expected canonical P-1 brace fmt: {}",
            fmt_resp[0]
        );

        // Forbidden `@` attribute produces canonical P-1 diagnostic
        let bad = "@bad\nunit Vault { buyer: Int }\n";
        let bad_msg = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///escrow.gift","version":2}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
            escape_json_string(bad)
        );
        let bad_resp = server.handle_message(&bad_msg);
        assert!(
            bad_resp[0].contains("E-SYN-NO-AT-ATTR"),
            "expected P-1 @ diag: {}",
            bad_resp[0]
        );
    }

    #[test]
    fn p1_jsonrpc_initialize_didopen_ok_and_error_diagnostics() {
        // 1. initialize
        let init_req = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"rootUri":null,"capabilities":{}}}"#;
        let init_resp =
            handle_p1_jsonrpc_message(init_req).expect("initialize must return JSON-RPC response");
        assert!(init_resp.contains(r#""id":1"#), "init: {init_resp}");
        assert!(
            init_resp.contains(r#""hoverProvider":true"#),
            "init: {init_resp}"
        );
        assert!(
            init_resp.contains(r#""name":"gift-p1-lsp""#),
            "init: {init_resp}"
        );

        // 2. didOpen with valid P-1 source -> empty diagnostics
        let valid_p1 = "\
type Order(id: Int, amount: Int)

unit Vault {
    balance: Int = 0
    always balance >= 0
    keep balance >= old(balance)
    never balance < 0
}

fn settle(o: Order) -> Int {
    bind fee = 5
    for i in 0..4 {
        check i < 4
        bind step = 1
    }
    when o.amount > fee {
        o.amount - fee
    } else {
        0
    }
}
";
        let open_ok = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///p1/vault.gift","languageId":"gift","version":1,"text":"{}"}}}}}}"#,
            p1_escape_json(valid_p1)
        );
        let ok_resp =
            handle_p1_jsonrpc_message(&open_ok).expect("didOpen must return publishDiagnostics");
        assert!(
            ok_resp.contains(r#""method":"textDocument/publishDiagnostics""#),
            "ok_resp: {ok_resp}"
        );
        assert!(
            ok_resp.contains(r#""uri":"file:///p1/vault.gift""#),
            "ok_resp: {ok_resp}"
        );
        assert!(
            ok_resp.contains(r#""diagnostics":[]"#),
            "expected empty diagnostics for valid P-1 source: {ok_resp}"
        );

        // 3. didOpen with invalid P-1 source (forbidden `@` and `;`) -> non-empty error diagnostics
        let bad_p1 = "@pure\nfn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
        let open_bad = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///p1/bad.gift","languageId":"gift","version":1,"text":"{}"}}}}}}"#,
            p1_escape_json(bad_p1)
        );
        let bad_resp = handle_p1_jsonrpc_message(&open_bad)
            .expect("didOpen error must return publishDiagnostics");
        assert!(
            bad_resp.contains(r#""method":"textDocument/publishDiagnostics""#),
            "bad_resp: {bad_resp}"
        );
        assert!(
            !bad_resp.contains(r#""diagnostics":[]"#),
            "expected non-empty diagnostics for invalid P-1 source: {bad_resp}"
        );
        assert!(
            bad_resp.contains(r#""severity":1"#),
            "expected error severity in diagnostics: {bad_resp}"
        );

        // 4. didChange, hover (P-1 22 keywords + 3 zones), shutdown, exit
        let change_ok = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///p1/bad.gift","version":2}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
            p1_escape_json(valid_p1)
        );
        let change_resp = handle_p1_jsonrpc_message(&change_ok)
            .expect("didChange must return publishDiagnostics");
        assert!(
            change_resp.contains(r#""diagnostics":[]"#),
            "expected clean diagnostics after didChange fix: {change_resp}"
        );

        let hover_req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///p1/vault.gift"},"position":{"line":0,"character":1}}}"#;
        let hover_resp =
            handle_p1_jsonrpc_message(hover_req).expect("hover must return markdown docs");
        assert!(
            hover_resp.contains("`type`"),
            "hover on `type`: {hover_resp}"
        );
        assert!(
            hover_resp.contains("nominal record"),
            "hover on `type`: {hover_resp}"
        );

        let hover_fn_req = r#"{"jsonrpc":"2.0","id":20,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///p1/vault.gift"},"position":{"line":9,"character":5}}}"#;
        let hover_fn_resp =
            handle_p1_jsonrpc_message(hover_fn_req).expect("hover on settle must return signature");
        assert!(
            hover_fn_resp.contains("settle"),
            "hover on `settle`: {hover_fn_resp}"
        );

        let shutdown_resp = handle_p1_jsonrpc_message(
            r#"{"jsonrpc":"2.0","id":3,"method":"shutdown","params":null}"#,
        )
        .expect("shutdown must return null result");
        assert_eq!(shutdown_resp, r#"{"jsonrpc":"2.0","id":3,"result":null}"#);
        assert_eq!(
            handle_p1_jsonrpc_message(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#),
            None
        );
    }

    #[test]
    fn p1_framed_stdio_loop_roundtrip_initialize_didopen_shutdown_exit() {
        let mut input = String::new();
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        ));
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///p1/bad.gift","text":"@bad\nfn f() -> Int { 1; }"}}}"#,
        ));
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":2,"method":"shutdown","params":null}"#,
        ));
        input.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

        let mut output: Vec<u8> = Vec::new();
        run_p1_stdio_loop_io(Cursor::new(input.into_bytes()), &mut output)
            .expect("P-1 framed stdio loop must succeed");
        let frames = read_all_frames(&output);
        assert_eq!(frames.len(), 3, "expected init + diagnostics + shutdown");
        assert!(frames[0].contains(r#""name":"gift-p1-lsp""#));
        assert!(frames[1].contains(r#""method":"textDocument/publishDiagnostics""#));
        assert!(!frames[1].contains(r#""diagnostics":[]"#));
        assert_eq!(frames[2], r#"{"jsonrpc":"2.0","id":2,"result":null}"#);
    }

    #[test]
    fn incremental_db_early_cutoff_rechecks_only_changed_fn_and_skips_downstream() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        static CHECK_CALLS: AtomicUsize = AtomicUsize::new(0);
        fn counting_checker(src: &str) -> Vec<LspDiagnostic> {
            CHECK_CALLS.fetch_add(1, Ordering::SeqCst);
            check_gift_document(src)
        }

        CHECK_CALLS.store(0, Ordering::SeqCst);
        let mut db = IncrementalLspDb::with_checker(counting_checker);

        let provider_v1 =
            "module provider;\n\nfn alpha() -> Int {\n    1\n}\n\nfn beta() -> Int {\n    2\n}\n";
        let consumer_v1 = "use provider;\n\nfn run() -> Int {\n    10\n}\n";

        let o1 = db.update_document_incremental("file:///provider.gift", provider_v1);
        assert_eq!(o1.revision, 1);
        assert!(!o1.early_cutoff);
        assert!(!o1.cache_hit);
        assert!(o1.diagnostics.is_empty());

        let o2 = db.update_document_incremental("file:///consumer.gift", consumer_v1);
        assert_eq!(o2.revision, 1);
        assert!(o2.diagnostics.is_empty());
        assert_eq!(CHECK_CALLS.load(Ordering::SeqCst), 2);

        // Edit ONLY `beta`'s body while keeping top-level interface_digest unchanged.
        let provider_v2 = "module provider;\n\nfn alpha() -> Int {\n    1\n}\n\nfn beta() -> Int {\n    2 +? 3\n}\n";
        let o3 = db.update_document_incremental("file:///provider.gift", provider_v2);
        assert!(
            o3.early_cutoff,
            "expected Early-Cutoff hit on fn-body-only edit"
        );
        assert!(!o3.cache_hit);
        assert_eq!(o3.revision, 2);
        assert_eq!(o3.interface_digest, o1.interface_digest);
        assert_eq!(o3.changed_functions, vec!["beta".to_string()]);
        assert!(
            o3.rechecked_dependents.is_empty(),
            "downstream consumer must be skipped on Early-Cutoff"
        );
        assert!(o3.diagnostics.is_empty());
        assert_eq!(
            CHECK_CALLS.load(Ordering::SeqCst),
            3,
            "checker must run only once for the single changed function"
        );
        assert_eq!(
            db.document("file:///consumer.gift").unwrap().revision,
            1,
            "consumer revision must remain unchanged on Early-Cutoff"
        );
        assert_eq!(db.metrics().early_cutoff_hits, 1);
        assert_eq!(db.metrics().incremental_rechecks, 1);
        assert_eq!(db.metrics().cache_hits, 1);
        assert_eq!(db.metrics().downstream_rechecks, 0);

        // Identical content must hit exact document cache with zero checker calls.
        let o4 = db.update_document_incremental("file:///provider.gift", provider_v2);
        assert!(o4.cache_hit);
        assert!(!o4.early_cutoff);
        assert_eq!(o4.revision, 2);
        assert_eq!(CHECK_CALLS.load(Ordering::SeqCst), 3);
        assert_eq!(db.metrics().cache_hits, 2);
        assert_eq!(db.metrics().incremental_rechecks, 1);
    }

    #[test]
    fn incremental_db_interface_change_rechecks_downstream_dependents() {
        let mut db = IncrementalLspDb::new();
        let provider_v1 = "module math;\n\nfn add(a: Int) -> Int {\n    a\n}\n";
        let consumer_v1 = "use math;\n\nfn main() -> Int {\n    1\n}\n";

        let p1 = db.update_document_incremental("file:///math.gift", provider_v1);
        let c1 = db.update_document_incremental("file:///app.gift", consumer_v1);
        assert_eq!(p1.revision, 1);
        assert_eq!(c1.revision, 1);

        // Change top-level function signature -> interface_digest changes -> downstream rechecked.
        let provider_v2 = "module math;\n\nfn add(a: Int, b: Int) -> Int {\n    a +? b\n}\n";
        let p2 = db.update_document_incremental("file:///math.gift", provider_v2);
        assert!(!p2.early_cutoff);
        assert_ne!(p2.interface_digest, p1.interface_digest);
        assert_eq!(p2.revision, 2);
        assert_eq!(
            p2.rechecked_dependents,
            vec!["file:///app.gift".to_string()]
        );
        assert_eq!(db.document("file:///app.gift").unwrap().revision, 2);
        assert_eq!(db.metrics().downstream_rechecks, 1);
        assert_eq!(db.metrics().early_cutoff_hits, 0);
    }

    #[test]
    fn lsp_server_did_change_and_stdio_loop_trigger_incremental_early_cutoff() {
        let mut server = LspServer::new();
        let _ =
            server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
        let v1 = "fn alpha() -> Int {\n    1\n}\n\nfn beta() -> Int {\n    2\n}\n";
        let v2_bad = "fn alpha() -> Int {\n    1\n}\n\nfn beta() -> Int {\n    let m: HashMap<Int, Int> = 0;\n    2\n}\n";
        let v3_fixed = "fn alpha() -> Int {\n    1\n}\n\nfn beta() -> Int {\n    2 +? 3\n}\n";

        let mut input = String::new();
        input.push_str(&frame(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///inc.gift","version":1,"text":"{}"}}}}}}"#,
            escape_json_string(v1)
        )));
        input.push_str(&frame(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///inc.gift","version":2}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
            escape_json_string(v2_bad)
        )));
        input.push_str(&frame(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///inc.gift","version":3}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
            escape_json_string(v3_fixed)
        )));
        input.push_str(&frame(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///inc.gift","version":4}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
            escape_json_string(v3_fixed)
        )));
        input.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

        let mut output: Vec<u8> = Vec::new();
        run_stdio_loop_with_server(&mut server, Cursor::new(input.into_bytes()), &mut output)
            .expect("incremental stdio loop succeeds");

        let frames = read_all_frames(&output);
        assert_eq!(
            frames.len(),
            4,
            "expected 4 publishDiagnostics notifications"
        );
        assert!(frames[0].contains(r#""diagnostics":[]"#));
        assert!(
            frames[1].contains("E-COL-NONDETERMINISTIC"),
            "expected incremental fn-body diagnostic: {}",
            frames[1]
        );
        assert!(
            frames[1].contains(r#""line":5"#),
            "expected exact shifted line 5 in diagnostic: {}",
            frames[1]
        );
        assert!(frames[2].contains(r#""diagnostics":[]"#));
        assert!(frames[3].contains(r#""diagnostics":[]"#));

        let metrics = server.incremental_metrics();
        assert_eq!(metrics.early_cutoff_hits, 2);
        assert_eq!(metrics.incremental_rechecks, 2);
        assert_eq!(metrics.cache_hits, 3);
        let doc_state = server
            .incremental_db()
            .document("file:///inc.gift")
            .expect("document tracked in IncrementalLspDb");
        assert_eq!(doc_state.revision, 3);
        assert_eq!(doc_state.fn_body_digests.len(), 2);
        assert!(doc_state.fn_body_digests.contains_key("alpha"));
        assert!(doc_state.fn_body_digests.contains_key("beta"));
    }
    #[test]
    fn completion_dot_member_access_resolves_entity_fields_and_deterministic_methods() {
        let mut db = IncrementalLspDb::new();
        let src = "\
type Order(id: Int, amount: Decimal, items: Vec<Int>)

fn process(order: Order) -> Int {
    order.
    order.items.
    for i in (0..10).
}
";
        let _ = db.update_document_incremental("file:///order.gift", src);

        // 1. `order.` -> exact fields of `Order` (id, amount, items), zero unrelated noise
        let order_items = db.complete_at_position("file:///order.gift", 3, 10);
        let order_labels: Vec<&str> = order_items.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(order_labels, vec!["amount", "id", "items"]);
        assert!(
            order_items
                .iter()
                .all(|c| c.kind == LspCompletionKind::Field)
        );

        // 2. `order.items.` -> chained field type `Vec<Int>` deterministic methods
        let vec_items = db.complete_at_position("file:///order.gift", 4, 16);
        let vec_labels: Vec<&str> = vec_items.iter().map(|c| c.label.as_str()).collect();
        assert!(
            vec_labels.contains(&"rev"),
            "missing .rev(): {vec_labels:?}"
        );
        assert!(
            vec_labels.contains(&"step"),
            "missing .step(): {vec_labels:?}"
        );
        assert!(
            vec_labels.contains(&"indexed"),
            "missing .indexed(): {vec_labels:?}"
        );
        assert!(
            vec_labels.contains(&"len"),
            "missing .len(): {vec_labels:?}"
        );

        // 3. `(0..10).` -> deterministic range iterator methods
        let range_items = db.complete_at_position("file:///order.gift", 5, 21);
        let range_labels: Vec<&str> = range_items.iter().map(|c| c.label.as_str()).collect();
        assert!(
            range_labels.contains(&"rev"),
            "missing range .rev(): {range_labels:?}"
        );
        assert!(
            range_labels.contains(&"step"),
            "missing range .step(): {range_labels:?}"
        );
        assert!(
            range_labels.contains(&"indexed"),
            "missing range .indexed(): {range_labels:?}"
        );
    }

    #[test]
    fn completion_leading_dot_variants_for_else_and_eq_have_zero_noise() {
        let mut db = IncrementalLspDb::new();
        let src = "\
type OrderStatus = Pending | Paid | Cancelled
type PaymentError = InsufficientFunds | CardExpired | FraudBlocked

fn settle(status: OrderStatus, balance: Int) -> Outcome<Int, PaymentError> {
    check balance > 0 else .
    when status == .
}
";
        let _ = db.update_document_incremental("file:///settle.gift", src);

        // 1. `else .` -> ONLY `PaymentError` variants (0 noise, no `OrderStatus` or keywords)
        let else_items = db.complete_at_position("file:///settle.gift", 4, 28);
        let else_labels: Vec<&str> = else_items.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(
            else_labels,
            vec!["CardExpired", "FraudBlocked", "InsufficientFunds"]
        );
        assert!(
            else_items
                .iter()
                .all(|c| c.kind == LspCompletionKind::EnumMember)
        );

        // 2. `status == .` -> ONLY `OrderStatus` variants (0 noise, no `PaymentError` or keywords)
        let eq_items = db.complete_at_position("file:///settle.gift", 5, 20);
        let eq_labels: Vec<&str> = eq_items.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(eq_labels, vec!["Cancelled", "Paid", "Pending"]);
        assert!(
            eq_items
                .iter()
                .all(|c| c.kind == LspCompletionKind::EnumMember)
        );
    }

    #[test]
    fn completion_top_level_and_statement_anchors_include_keywords_and_prelude() {
        let mut db = IncrementalLspDb::new();
        let src = "\nfn demo() -> Int {\n    \n}\n";
        let _ = db.update_document_incremental("file:///anchors.gift", src);

        // Top-level anchor (line 0, col 0)
        let top_items = db.complete_at_position("file:///anchors.gift", 0, 0);
        let top_labels: Vec<&str> = top_items.iter().map(|c| c.label.as_str()).collect();
        for kw in [
            "type",
            "fn",
            "port",
            "bind",
            "Untrusted",
            "Outcome",
            "Option",
            "Decimal",
        ] {
            assert!(
                top_labels.contains(&kw),
                "missing top-level anchor `{kw}` in {top_labels:?}"
            );
        }

        // Statement-level anchor inside fn body (line 2, col 4)
        let stmt_items = db.complete_at_position("file:///anchors.gift", 2, 4);
        let stmt_labels: Vec<&str> = stmt_items.iter().map(|c| c.label.as_str()).collect();
        for kw in [
            "bind",
            "check",
            "when",
            "match",
            "for",
            "Untrusted",
            "Outcome",
            "Option",
            "Decimal",
        ] {
            assert!(
                stmt_labels.contains(&kw),
                "missing statement anchor `{kw}` in {stmt_labels:?}"
            );
        }
    }

    #[test]
    fn incremental_db_did_close_revision_cap_and_lru_eviction_bound_memory() {
        fn noop_checker(_src: &str) -> Vec<LspDiagnostic> {
            Vec::new()
        }

        let mut db = IncrementalLspDb::with_checker(noop_checker);

        // 1. Revision history cap (`MAX_REVISION_HISTORY = 64`)
        for rev in 1..=80usize {
            let src = format!("fn f() -> Int {{ {rev} }}\n");
            let _ = db.update_document_incremental("file:///rev_cap.gift", &src);
        }
        let hist = db.revision_history("file:///rev_cap.gift");
        assert_eq!(hist.len(), MAX_REVISION_HISTORY);
        assert_eq!(hist.first().unwrap().revision, 17);
        assert_eq!(hist.last().unwrap().revision, 80);

        // 2. `close_document` immediately releases document cache & revision history
        assert!(db.close_document("file:///rev_cap.gift"));
        assert!(!db.close_document("file:///rev_cap.gift"));
        assert!(db.document("file:///rev_cap.gift").is_none());
        assert!(db.revision_history("file:///rev_cap.gift").is_empty());
        assert_eq!(db.metrics().closed_documents, 1);

        // 3. LRU eviction cap (`MAX_OPEN_DOCUMENTS = 512`)
        let total_docs = MAX_OPEN_DOCUMENTS + 8;
        for i in 0..total_docs {
            let uri = format!("file:///doc_{i:04}.gift");
            let _ = db.update_document_incremental(&uri, "fn f() -> Int { 1 }\n");
        }
        assert_eq!(db.open_document_count(), MAX_OPEN_DOCUMENTS);
        assert_eq!(db.metrics().evicted_documents, 8);
        // Oldest 8 documents (0..8) were evicted, newest 512 remain
        assert!(db.document("file:///doc_0000.gift").is_none());
        assert!(db.document("file:///doc_0007.gift").is_none());
        assert!(db.document("file:///doc_0008.gift").is_some());
        assert!(
            db.document(&format!("file:///doc_{:04}.gift", total_docs - 1))
                .is_some()
        );
    }

    #[test]
    fn stdio_loop_dispatches_completion_and_did_close() {
        let src = "\
type ErrKind = BadInput | Timeout

fn run() -> Outcome<Int, ErrKind> {
    check true else .
}
";
        let mut input = String::new();
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
        ));
        input.push_str(&frame(&format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///ide.gift","version":1,"text":"{}"}}}}}}"#,
            escape_json_string(src)
        )));
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///ide.gift"},"position":{"line":3,"character":21}}}"#,
        ));
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":"file:///ide.gift"}}}"#,
        ));
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/completion","params":{"textDocument":{"uri":"file:///ide.gift"},"position":{"line":3,"character":21}}}"#,
        ));
        input.push_str(&frame(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#));

        let mut server = LspServer::new();
        let mut output: Vec<u8> = Vec::new();
        run_stdio_loop_with_server(&mut server, Cursor::new(input.into_bytes()), &mut output)
            .expect("stdio loop with completion & didClose succeeds");

        let frames = read_all_frames(&output);
        assert_eq!(
            frames.len(),
            5,
            "expected init + didOpen diag + completion + didClose diag + post-close completion"
        );
        assert!(
            frames[0].contains(r#""completionProvider""#),
            "init missing completionProvider: {}",
            frames[0]
        );
        assert!(
            frames[2].contains("BadInput"),
            "expected BadInput variant: {}",
            frames[2]
        );
        assert!(
            frames[2].contains("Timeout"),
            "expected Timeout variant: {}",
            frames[2]
        );
        assert!(
            frames[3].contains(r#""diagnostics":[]"#),
            "didClose must clear diagnostics"
        );
        assert!(
            frames[4].contains(r#""result":[]"#),
            "post-close completion must be empty: {}",
            frames[4]
        );
        assert!(
            server
                .incremental_db()
                .document("file:///ide.gift")
                .is_none()
        );
        assert_eq!(server.incremental_metrics().closed_documents, 1);
    }

    #[test]
    fn lsp_3_17_code_action_quick_fixes_and_capabilities() {
        let src = "\
bind prelude = std.prelude.prelude
fn validate(x: Int) -> Outcome<Int, ErrKind> {
    when x > 0 { Ok(x) } else { Err(InvalidAmount) }
    let y = x;
    Ok(y)
}
";
        let mut server = LspServer::new();
        let init_resp =
            server.handle_message(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#);
        assert!(
            init_resp[0].contains(r#""codeActionProvider":true"#),
            "init: {}",
            init_resp[0]
        );
        assert!(
            init_resp[0].contains(r#""documentSymbolProvider":true"#),
            "init: {}",
            init_resp[0]
        );
        assert!(
            init_resp[0].contains(r#""referencesProvider":true"#),
            "init: {}",
            init_resp[0]
        );
        assert!(
            init_resp[0].contains(r#""signatureHelpProvider""#),
            "init: {}",
            init_resp[0]
        );

        let open_msg = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///w010_ca.gift","version":1,"text":"{}"}}}}}}"#,
            escape_json_string(src)
        );
        let _ = server.handle_message(&open_msg);

        let ca_req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/codeAction","params":{"textDocument":{"uri":"file:///w010_ca.gift"},"range":{"start":{"line":0,"character":0},"end":{"line":4,"character":0}},"context":{"diagnostics":[]}}}"#;
        let ca_resp = server.handle_message(ca_req);
        assert_eq!(ca_resp.len(), 1);
        assert!(
            ca_resp[0].contains("check x > 0 else .InvalidAmount"),
            "ca: {}",
            ca_resp[0]
        );
        assert!(
            ca_resp[0].contains("Remove redundant prelude `bind prelude`"),
            "ca: {}",
            ca_resp[0]
        );
        assert!(
            ca_resp[0].contains("Replace legacy `let` with `bind`"),
            "ca: {}",
            ca_resp[0]
        );
        assert!(
            ca_resp[0].contains("Remove legacy trailing semicolon"),
            "ca: {}",
            ca_resp[0]
        );

        // Also verify P-1 JSON-RPC handler advertises all 4 capabilities and returns Fix-It edits
        let p1_init = handle_p1_jsonrpc_message(
            r#"{"jsonrpc":"2.0","id":10,"method":"initialize","params":{}}"#,
        )
        .expect("p1 initialize response");
        assert!(
            p1_init.contains(r#""codeActionProvider":true"#),
            "p1 init: {p1_init}"
        );
        assert!(
            p1_init.contains(r#""documentSymbolProvider":true"#),
            "p1 init: {p1_init}"
        );
        assert!(
            p1_init.contains(r#""referencesProvider":true"#),
            "p1 init: {p1_init}"
        );
        assert!(
            p1_init.contains(r#""signatureHelpProvider""#),
            "p1 init: {p1_init}"
        );

        let _ = handle_p1_jsonrpc_message(&open_msg);
        let p1_ca = handle_p1_jsonrpc_message(ca_req).expect("p1 codeAction response");
        assert!(
            p1_ca.contains("check x > 0 else .InvalidAmount"),
            "p1 ca: {p1_ca}"
        );
    }

    #[test]
    fn lsp_3_17_document_symbol_extracts_top_level_declarations() {
        let src = "\
type Order(id: Int, amount: Int)

port Ledger {
    fn record(id: Int) -> Bool
}

unit Vault {
    balance: Int = 0
}

bind MAX_FEE: Int = 50

fn settle(o: Order) -> Int {
    bind local_fee = 5
    o.amount - local_fee
}
";
        let mut server = LspServer::new();
        let _ =
            server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
        let open_msg = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///w010_sym.gift","version":1,"text":"{}"}}}}}}"#,
            escape_json_string(src)
        );
        let _ = server.handle_message(&open_msg);

        let sym_req = r#"{"jsonrpc":"2.0","id":20,"method":"textDocument/documentSymbol","params":{"textDocument":{"uri":"file:///w010_sym.gift"}}}"#;
        let sym_resp = server.handle_message(sym_req);
        assert_eq!(sym_resp.len(), 1);
        let parsed: Value = serde_json::from_str(&sym_resp[0]).expect("valid JSON");
        let arr = parsed["result"].as_array().expect("symbol array");
        assert_eq!(
            arr.len(),
            5,
            "expected 5 top-level symbols, got: {}",
            sym_resp[0]
        );
        assert_eq!(arr[0]["name"], "Order");
        assert_eq!(arr[0]["selectionRange"]["start"]["line"], 0);
        assert_eq!(arr[0]["selectionRange"]["start"]["character"], 5);
        assert_eq!(arr[1]["name"], "Ledger");
        assert_eq!(arr[1]["range"]["start"]["line"], 2);
        assert_eq!(arr[1]["range"]["end"]["line"], 4);
        assert_eq!(arr[2]["name"], "Vault");
        assert_eq!(arr[3]["name"], "MAX_FEE");
        assert_eq!(arr[4]["name"], "settle");
        assert_eq!(arr[4]["range"]["start"]["line"], 12);
        assert_eq!(arr[4]["range"]["end"]["line"], 15);
        assert!(
            !sym_resp[0].contains("local_fee"),
            "nested bind must not appear: {}",
            sym_resp[0]
        );

        let _ = handle_p1_jsonrpc_message(&open_msg);
        let p1_sym = handle_p1_jsonrpc_message(sym_req).expect("p1 documentSymbol response");
        assert!(p1_sym.contains(r#""name":"Order""#), "p1 sym: {p1_sym}");
        assert!(p1_sym.contains(r#""name":"settle""#), "p1 sym: {p1_sym}");
    }

    #[test]
    fn lsp_3_17_references_scans_all_open_documents_with_token_boundaries() {
        let doc_a = "\
type Order(id: Int)
type OrderItem(qty: Int)
// Order in comment
fn make_order() -> Order {
    bind label = \"Order\"
    Order(1)
}
";
        let doc_b = "\
fn process(o: Order) -> Order {
    o
}
";
        let mut server = LspServer::new();
        let _ =
            server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
        let open_a = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///w010_ref_a.gift","version":1,"text":"{}"}}}}}}"#,
            escape_json_string(doc_a)
        );
        let open_b = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///w010_ref_b.gift","version":1,"text":"{}"}}}}}}"#,
            escape_json_string(doc_b)
        );
        let _ = server.handle_message(&open_a);
        let _ = server.handle_message(&open_b);

        // Cursor on `Order` at line 0, char 6 in doc_a
        let ref_req = r#"{"jsonrpc":"2.0","id":30,"method":"textDocument/references","params":{"textDocument":{"uri":"file:///w010_ref_a.gift"},"position":{"line":0,"character":6},"context":{"includeDeclaration":true}}}"#;
        let ref_resp = server.handle_message(ref_req);
        assert_eq!(ref_resp.len(), 1);
        let parsed: Value = serde_json::from_str(&ref_resp[0]).expect("valid JSON");
        let locs = parsed["result"].as_array().expect("locations array");
        // Expected: doc_a lines 0, 3, 5 + doc_b line 0 (two occurrences) = 5 total
        assert_eq!(
            locs.len(),
            5,
            "expected 5 exact token matches: {}",
            ref_resp[0]
        );
        assert_eq!(locs[0]["uri"], "file:///w010_ref_a.gift");
        assert_eq!(locs[0]["range"]["start"]["line"], 0);
        assert_eq!(locs[1]["range"]["start"]["line"], 3);
        assert_eq!(locs[2]["range"]["start"]["line"], 5);
        assert_eq!(locs[3]["uri"], "file:///w010_ref_b.gift");
        assert_eq!(locs[3]["range"]["start"]["line"], 0);
        assert_eq!(locs[4]["uri"], "file:///w010_ref_b.gift");
        assert_eq!(locs[4]["range"]["start"]["line"], 0);
        assert!(
            locs[3]["range"]["start"]["character"].as_u64().unwrap()
                < locs[4]["range"]["start"]["character"].as_u64().unwrap()
        );

        let _ = handle_p1_jsonrpc_message(&open_a);
        let _ = handle_p1_jsonrpc_message(&open_b);
        let p1_ref = handle_p1_jsonrpc_message(ref_req).expect("p1 references response");
        assert!(
            p1_ref.contains("file:///w010_ref_a.gift"),
            "p1 ref: {p1_ref}"
        );
        assert!(
            p1_ref.contains("file:///w010_ref_b.gift"),
            "p1 ref: {p1_ref}"
        );
    }

    #[test]
    fn lsp_3_17_signature_help_active_signature_and_parameter_index() {
        let src = "\
fn transfer(from: Int, to: Int, amount: Int) -> Bool {
    amount > 0
}

fn main() -> Bool {
    transfer(1, 2, 100)
}
";
        let mut server = LspServer::new();
        let _ =
            server.handle_message(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{}}"#);
        let open_msg = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///w010_sig.gift","version":1,"text":"{}"}}}}}}"#,
            escape_json_string(src)
        );
        let _ = server.handle_message(&open_msg);

        // Cursor on 2nd argument (`2`, line 5, character 16) -> activeParameter == 1
        let sig_req_1 = r#"{"jsonrpc":"2.0","id":40,"method":"textDocument/signatureHelp","params":{"textDocument":{"uri":"file:///w010_sig.gift"},"position":{"line":5,"character":16}}}"#;
        let resp_1 = server.handle_message(sig_req_1);
        assert_eq!(resp_1.len(), 1);
        let parsed_1: Value = serde_json::from_str(&resp_1[0]).expect("valid JSON");
        assert_eq!(parsed_1["result"]["activeSignature"], 0);
        assert_eq!(parsed_1["result"]["activeParameter"], 1);
        let sig0 = &parsed_1["result"]["signatures"][0];
        assert_eq!(
            sig0["label"],
            "fn transfer(from: Int, to: Int, amount: Int) -> Bool"
        );
        let params_arr = sig0["parameters"].as_array().expect("parameters array");
        assert_eq!(params_arr.len(), 3);
        assert_eq!(params_arr[0]["label"], "from: Int");
        assert_eq!(params_arr[1]["label"], "to: Int");
        assert_eq!(params_arr[2]["label"], "amount: Int");

        // Cursor on 3rd argument (`100`, line 5, character 20) -> activeParameter == 2
        let sig_req_2 = r#"{"jsonrpc":"2.0","id":41,"method":"textDocument/signatureHelp","params":{"textDocument":{"uri":"file:///w010_sig.gift"},"position":{"line":5,"character":20}}}"#;
        let _ = handle_p1_jsonrpc_message(&open_msg);
        let p1_sig = handle_p1_jsonrpc_message(sig_req_2).expect("p1 signatureHelp response");
        let parsed_p1: Value = serde_json::from_str(&p1_sig).expect("valid P-1 JSON");
        assert_eq!(parsed_p1["result"]["activeParameter"], 2);
        assert_eq!(
            parsed_p1["result"]["signatures"][0]["label"],
            "fn transfer(from: Int, to: Int, amount: Int) -> Bool"
        );
    }

    #[test]
    fn cursor_byte_offset_multibyte_utf8_and_surrogate_pairs_never_panic() {
        let src =
            "// 中文注释 + 🦀 emoji\nfn transfer(a: Int, b: Int) -> Int { a + b }\n// café 🦀\n";

        // Sweep every line and every column past line length, verifying every offset is a valid char boundary
        // and slicing `&src[..off]` never panics.
        for line in 0..4 {
            for col in 0..80 {
                if let Some(off) = cursor_byte_offset(src, line, col) {
                    assert!(
                        src.is_char_boundary(off),
                        "line={line} col={col} produced non-char-boundary offset {off}"
                    );
                    let _ = &src[..off];
                }
            }
        }

        // Exact UTF-16 column checks on line 0: `"// 中文注释 + 🦀 emoji"`
        // "// " = 3 bytes / 3 UTF-16 units
        // "中" = 3 bytes / 1 UTF-16 unit -> col 4 is byte 6
        assert_eq!(cursor_byte_offset(src, 0, 3), Some(3));
        assert_eq!(cursor_byte_offset(src, 0, 4), Some(6));

        // On line 2: `"// café 🦀"` -> "// caf" (6 bytes, 6 UTF-16), "é" (2 bytes, 1 UTF-16), " " (1 byte, 1 UTF-16), "🦀" (4 bytes, 2 UTF-16)
        let line2_start = src.find("// café").expect("line 2 start");
        assert_eq!(cursor_byte_offset(src, 2, 7), Some(line2_start + 8));
        // Col 9 lands inside the 2-unit UTF-16 surrogate pair for '🦀' (starts at UTF-16 col 8, byte +9): must snap to char boundary.
        let mid_emoji = cursor_byte_offset(src, 2, 9).expect("mid-emoji offset");
        assert!(src.is_char_boundary(mid_emoji));
        assert_eq!(mid_emoji, line2_start + 9);
        // Col 10 is right after '🦀' (byte +13).
        assert_eq!(cursor_byte_offset(src, 2, 10), Some(line2_start + 13));

        // Signature help on a document with multi-byte UTF-8 prefixes must not panic.
        let _ = find_active_call_at_position("// 中文🦀\nfn f() { transfer(1, 2) }", 0, 4);
        let call = find_active_call_at_position("// 中文🦀\nfn f() { transfer(1, 2) }", 1, 20);
        assert_eq!(call, Some(("transfer".to_string(), 1)));
    }

    #[test]
    fn read_lsp_frame_rejects_oversized_header_line() {
        let oversized_line = format!(
            "X-Pad: {}\r\n\r\n",
            "A".repeat(MAX_LSP_HEADER_LINE_BYTES + 32)
        );
        let mut cursor = Cursor::new(oversized_line.into_bytes());
        let err = read_lsp_frame(&mut cursor).expect_err("oversized header line must fail");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(
            err.to_string().contains("MAX_LSP_HEADER_LINE_BYTES"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn read_lsp_frame_rejects_excessive_header_count_and_endless_blank_lines() {
        let mut many_headers = String::new();
        for i in 0..=MAX_LSP_HEADER_COUNT {
            many_headers.push_str(&format!("X-H-{i}: v\r\n"));
        }
        many_headers.push_str("Content-Length: 2\r\n\r\n{}");
        let mut cursor = Cursor::new(many_headers.into_bytes());
        let err = read_lsp_frame(&mut cursor).expect_err("too many headers must fail");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(
            err.to_string().contains("MAX_LSP_HEADER_COUNT"),
            "unexpected error: {err}"
        );

        let endless_blanks = "\r\n".repeat(MAX_LSP_HEADER_COUNT + 2);
        let mut blank_cursor = Cursor::new(endless_blanks.into_bytes());
        let blank_err =
            read_lsp_frame(&mut blank_cursor).expect_err("endless blank lines must fail");
        assert_eq!(blank_err.kind(), io::ErrorKind::InvalidData);
        assert!(
            blank_err.to_string().contains("MAX_LSP_HEADER_COUNT"),
            "unexpected error: {blank_err}"
        );
    }

    #[test]
    fn utf16_conversion_and_non_ascii_word_def_ref_diag_ranges_are_exact() {
        let line = "/* 中文🦀 */ fn calc(x: Int) -> Int";
        // "/* " = 3 bytes / 3 UTF-16
        // "中文" = 6 bytes / 2 UTF-16
        // "🦀" = 4 bytes / 2 UTF-16
        // " */ " = 4 bytes / 4 UTF-16
        // Total prefix before `fn`: 17 bytes, 11 UTF-16 code units.
        assert_eq!(utf16_col_to_byte_offset(line, 11), 17);
        assert_eq!(byte_offset_to_utf16_col(line, 17), 11);
        // Mid-surrogate pair inside '🦀' (UTF-16 col 6) snaps safely to byte 9.
        assert_eq!(utf16_col_to_byte_offset(line, 6), 9);
        assert_eq!(byte_offset_to_utf16_col(line, 10), 5);
        // Past-end clamping never panics.
        assert_eq!(utf16_col_to_byte_offset(line, 9999), line.len());

        // `calc` starts at UTF-16 col 14 (byte 20)
        assert_eq!(extract_word_at(line, 0, 14).as_deref(), Some("calc"));

        // Diagnostic range & severity: real token span for `HashMap` + ERROR vs WARNING
        let diag_src = "fn f() -> Int { let m: HashMap<Int, Int> = 0; }";
        let hm_byte = diag_src.find("HashMap").expect("HashMap byte");
        let err_diag =
            LspDiagnostic::new(0, hm_byte, "E-COL-NONDETERMINISTIC", "forbidden HashMap");
        let warn_diag = LspDiagnostic::new(0, hm_byte, "W-STYLE-UNUSED", "unused variable");
        let pub_json = format_publish_diagnostics(
            "file:///utf16.gift",
            Some(diag_src),
            &[err_diag, warn_diag],
        );
        let parsed: Value = serde_json::from_str(&pub_json).expect("valid publishDiagnostics JSON");
        let ds = parsed["params"]["diagnostics"]
            .as_array()
            .expect("diagnostics array");
        assert_eq!(ds.len(), 2);
        assert_eq!(ds[0]["severity"], 1); // ERROR
        assert_eq!(ds[0]["range"]["start"]["character"], hm_byte as u64);
        assert_eq!(
            ds[0]["range"]["end"]["character"],
            (hm_byte + "HashMap".len()) as u64
        );
        assert_eq!(ds[1]["severity"], 2); // WARNING
    }

    #[test]
    fn incremental_content_changes_apply_utf16_ranges_and_full_fallback() {
        let initial = "fn greet() -> Text {\n    // 中文🦀\n    bind x = 1\n}\n";
        let changes = vec![
            json!({
                "range": {
                    "start": { "line": 1, "character": 9 },
                    "end": { "line": 1, "character": 11 }
                },
                "text": "ok"
            }),
            json!({
                "range": {
                    "start": { "line": 2, "character": 13 },
                    "end": { "line": 2, "character": 14 }
                },
                "text": "42"
            }),
        ];
        let updated = apply_incremental_content_changes(initial, &changes);
        assert_eq!(
            updated,
            "fn greet() -> Text {\n    // 中文ok\n    bind x = 42\n}\n"
        );

        // Full-document fallback when `range` is omitted
        let full = apply_incremental_content_changes(
            &updated,
            &[json!({ "text": "fn z() -> Int { 0 }\n" })],
        );
        assert_eq!(full, "fn z() -> Int { 0 }\n");
    }

    #[test]
    fn document_symbols_build_hierarchical_children_for_unit_and_type() {
        let src = "\
unit Vault {
    balance: Int = 0
    always balance >= 0
    keep balance >= old(balance)
    fn deposit(amount: Int) -> Int {
        bind local_tmp = amount
        balance + local_tmp
    }
}

type Account {
    owner: Text
    limit: Int
}
";
        let syms = compute_document_symbols(src);
        assert_eq!(syms.len(), 2);
        assert_eq!(syms[0].name, "Vault");
        let vault_children: Vec<&str> = syms[0].children.iter().map(|c| c.name.as_str()).collect();
        assert!(
            vault_children.contains(&"balance"),
            "missing field: {vault_children:?}"
        );
        assert!(
            vault_children.contains(&"always balance >= 0"),
            "missing always: {vault_children:?}"
        );
        assert!(
            vault_children.contains(&"keep balance >= old(balance)"),
            "missing keep: {vault_children:?}"
        );
        assert!(
            vault_children.contains(&"deposit"),
            "missing method: {vault_children:?}"
        );
        assert!(
            !vault_children.contains(&"local_tmp"),
            "local bind must not leak into children"
        );

        assert_eq!(syms[1].name, "Account");
        let acct_children: Vec<&str> = syms[1].children.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(acct_children, vec!["owner", "limit"]);
    }

    #[test]
    fn p1_handler_supports_didsave_cancel_prepare_rename_and_cross_doc_rename() {
        let doc_a = "\
type Invoice(total: Int)
// Invoice in comment
fn make_inv() -> Invoice {
    bind label = \"Invoice\"
    Invoice(10)
}
";
        let doc_b = "fn audit(inv: Invoice) -> Invoice { inv }\n";

        let open_a = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///ren_a.gift","version":1,"text":"{}"}}}}}}"#,
            p1_escape_json(doc_a)
        );
        let open_b = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"file:///ren_b.gift","version":1,"text":"{}"}}}}}}"#,
            p1_escape_json(doc_b)
        );
        let _ = handle_p1_jsonrpc_message(&open_a);
        let _ = handle_p1_jsonrpc_message(&open_b);

        // $/cancelRequest returns None cleanly
        assert_eq!(
            handle_p1_jsonrpc_message(
                r#"{"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":999}}"#
            ),
            None
        );

        // textDocument/didSave republishes diagnostics
        let save_resp = handle_p1_jsonrpc_message(
            r#"{"jsonrpc":"2.0","method":"textDocument/didSave","params":{"textDocument":{"uri":"file:///ren_a.gift"}}}"#,
        )
        .expect("didSave must publish diagnostics");
        assert!(save_resp.contains(r#""method":"textDocument/publishDiagnostics""#));

        // prepareRename on `Invoice` (line 0, col 6)
        let prep_resp = handle_p1_jsonrpc_message(
            r#"{"jsonrpc":"2.0","id":70,"method":"textDocument/prepareRename","params":{"textDocument":{"uri":"file:///ren_a.gift"},"position":{"line":0,"character":6}}}"#,
        )
        .expect("prepareRename response");
        let prep_val: Value = serde_json::from_str(&prep_resp).expect("valid JSON");
        assert_eq!(prep_val["result"]["placeholder"], "Invoice");
        assert_eq!(prep_val["result"]["range"]["start"]["character"], 5);
        assert_eq!(prep_val["result"]["range"]["end"]["character"], 12);

        // prepareRename on keyword `type` (line 0, col 1) -> null
        let kw_prep = handle_p1_jsonrpc_message(
            r#"{"jsonrpc":"2.0","id":71,"method":"textDocument/prepareRename","params":{"textDocument":{"uri":"file:///ren_a.gift"},"position":{"line":0,"character":1}}}"#,
        )
        .expect("keyword prepareRename response");
        assert!(
            kw_prep.contains(r#""result":null"#),
            "keyword must not be renamable: {kw_prep}"
        );

        // rename `Invoice` -> `Receipt` across both open docs, skipping comment & string literal
        let ren_resp = handle_p1_jsonrpc_message(
            r#"{"jsonrpc":"2.0","id":72,"method":"textDocument/rename","params":{"textDocument":{"uri":"file:///ren_a.gift"},"position":{"line":0,"character":6},"newName":"Receipt"}}"#,
        )
        .expect("rename response");
        let ren_val: Value = serde_json::from_str(&ren_resp).expect("valid JSON");
        let edits_a = ren_val["result"]["changes"]["file:///ren_a.gift"]
            .as_array()
            .expect("edits in doc_a");
        let edits_b = ren_val["result"]["changes"]["file:///ren_b.gift"]
            .as_array()
            .expect("edits in doc_b");
        // doc_a: line 0, line 2, line 4 (skips comment on line 1 and string literal on line 3)
        assert_eq!(edits_a.len(), 3, "expected 3 edits in doc_a: {ren_resp}");
        assert_eq!(edits_b.len(), 2, "expected 2 edits in doc_b: {ren_resp}");
        assert_eq!(edits_a[0]["newText"], "Receipt");
    }

    #[test]
    fn lsp_3_17_lifecycle_gate_enforces_initialize_and_shutdown() {
        let mut server = LspServer::new();

        // Request before `initialize` -> -32002 (ServerNotInitialized)
        let pre_init = server.handle_message(
            r#"{"jsonrpc":"2.0","id":1,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///a.gift"},"position":{"line":0,"character":0}}}"#,
        );
        assert_eq!(pre_init.len(), 1);
        let pre_val: Value = serde_json::from_str(&pre_init[0]).expect("valid JSON error");
        assert_eq!(pre_val["error"]["code"], -32002);

        // Notification before `initialize` (other than `exit`) -> dropped
        let pre_notif = server.handle_message(
            r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///a.gift","text":"fn f() -> Int { 1 }"}}}"#,
        );
        assert!(pre_notif.is_empty());

        // `initialize` succeeds
        let init_resp =
            server.handle_message(r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{}}"#);
        assert_eq!(init_resp.len(), 1);
        assert!(server.is_initialized());

        // `shutdown` succeeds with null result
        let shutdown_resp =
            server.handle_message(r#"{"jsonrpc":"2.0","id":3,"method":"shutdown","params":null}"#);
        assert_eq!(shutdown_resp.len(), 1);
        assert!(server.is_shutdown_requested());

        // Non-`exit` request after `shutdown` -> -32600 (InvalidRequest)
        let post_shutdown = server.handle_message(
            r#"{"jsonrpc":"2.0","id":4,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///a.gift"},"position":{"line":0,"character":0}}}"#,
        );
        assert_eq!(post_shutdown.len(), 1);
        let post_val: Value = serde_json::from_str(&post_shutdown[0]).expect("valid JSON error");
        assert_eq!(post_val["error"]["code"], -32600);

        // `exit` after `shutdown` is permitted and marks server for exit
        let exit_resp = server.handle_message(r#"{"jsonrpc":"2.0","method":"exit","params":null}"#);
        assert!(exit_resp.is_empty());
        assert!(server.should_exit());
    }

    #[test]
    fn lsp_server_config_parameterizes_limits_and_indent() {
        let cfg = LspServerConfig {
            max_message_bytes: 16,
            max_header_line_bytes: 64,
            max_header_count: 4,
            max_revision_history: 2,
            max_open_documents: 2,
            format_indent_spaces: 2,
            target_derived_stack_bound_bytes: 32_768,
        };
        let mut db = IncrementalLspDb::with_config(check_gift_document, cfg);
        assert_eq!(db.config(), cfg);

        db.update_document_incremental("file:///1.gift", "fn a() -> Int { 1 }");
        db.update_document_incremental("file:///2.gift", "fn b() -> Int { 2 }");
        db.update_document_incremental("file:///3.gift", "fn c() -> Int { 3 }");
        assert_eq!(db.open_document_count(), 2);

        let oversized_frame = b"Content-Length: 32\r\n\r\n01234567890123456789012345678901";
        let mut cursor = io::Cursor::new(&oversized_frame[..]);
        assert!(read_lsp_frame_with_config(&mut cursor, cfg).is_err());

        let formatted = format_gift_source_with_indent("fn f() {\n1\n}\n", 2);
        assert_eq!(formatted, "fn f() {\n  1\n}\n");
    }
}
