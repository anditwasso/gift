// @spec(SPEC-M5)
//! Pure safe Rust 2024 JSON-RPC 2.0 stdio Language Server (`gift lsp`) wired to
//! `gift_v1_frontend` (Unified Gift FE-07 + Legacy IR 兼容).
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`-clean (zero `unsafe` blocks)
//! - Zero external crates beyond `std` and `gift_v1_frontend`
//! - Strictly deterministic `BTreeMap` document store (zero `HashMap`)
//! - Real `Content-Length: N\r\n\r\n` LSP framing over any `BufRead`/`Write`

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, Write};
use std::str::FromStr;

use lsp_types::{
    Diagnostic, DiagnosticSeverity, Hover, HoverContents, HoverProviderCapability,
    InitializeResult, InlayHint, InlayHintKind, InlayHintLabel, InlayHintTooltip, Location,
    MarkupContent, MarkupKind, NumberOrString, OneOf, Position, PublishDiagnosticsParams, Range,
    ServerCapabilities, ServerInfo, TextDocumentSyncCapability, TextDocumentSyncKind, TextEdit,
    Uri,
};
use serde::Serialize;
use serde_json::{Value, json};

/// Maximum allowed incoming LSP message body size (16 MiB).
pub const MAX_LSP_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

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
        bytes[0], bytes[1], bytes[2], bytes[3],
        bytes[4], bytes[5], bytes[6], bytes[7],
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
        if c == b'"' {
            return (i + 1, line);
        }
        if c == b'\n' {
            line += 1;
        }
        i += 1;
    }
    (len, line)
}

fn scan_module_root_ident(src: &str, mut i: usize, mut line: usize, balanced: &mut bool) -> Option<String> {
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

        if ch == b'"' {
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
                let (fn_start_byte, fn_start_line) = pending_pub.take().unwrap_or((tok_start, tok_line));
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
                        if sc == b'"' {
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
                                    } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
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
                            if bc == b'"' {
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

                            if fn_start_byte >= non_fn_cursor {
                                non_fn_header.push_str(&src[non_fn_cursor..fn_start_byte]);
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
                                full_source: src[fn_start_byte..fn_end_byte].to_string(),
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

    if non_fn_cursor < len {
        non_fn_header.push_str(&src[non_fn_cursor..len]);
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
        if let Some(owner) = functions
            .iter()
            .find(|f| diag.line >= f.start_line && diag.line <= f.end_line)
        {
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
        .map(|d| {
            LspDiagnostic::new(
                d.line - non_fn_header_lines,
                d.col,
                d.code,
                d.message,
            )
        })
        .collect()
}

/// Deterministic function-body-level incremental query graph & Early-Cutoff LSP database.
///
/// Uses strictly ordered `BTreeMap` / `BTreeSet` storage (zero `HashMap` / `HashSet`).
pub struct IncrementalLspDb {
    documents: BTreeMap<String, DocumentQueryState>,
    /// Reverse dependency adjacency: `provider_uri -> BTreeSet<dependent_uri>`.
    dependents: BTreeMap<String, BTreeSet<String>>,
    /// Forward dependency adjacency: `dependent_uri -> BTreeSet<provider_uri>`.
    dependencies: BTreeMap<String, BTreeSet<String>>,
    /// Module name -> URI index for automatic `use <module>` dependency wiring.
    module_index: BTreeMap<String, String>,
    check_fn: DocumentCheckFn,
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
        Self {
            documents: BTreeMap::new(),
            dependents: BTreeMap::new(),
            dependencies: BTreeMap::new(),
            module_index: BTreeMap::new(),
            check_fn,
            metrics: IncrementalMetrics::default(),
        }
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
        self.documents.get(uri).map(|d| d.cached_diagnostics.as_slice())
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

    /// Removes a closed document and cleans up its dependency edges.
    pub fn remove_document(&mut self, uri: &str) {
        self.documents.remove(uri);
        if let Some(providers) = self.dependencies.remove(uri) {
            for provider in providers {
                if let Some(deps) = self.dependents.get_mut(&provider) {
                    deps.remove(uri);
                }
            }
        }
        self.module_index.retain(|_, indexed_uri| indexed_uri != uri);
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
            if let Some(provider_uri) = self.module_index.get(imported) {
                if provider_uri != uri {
                    resolved_providers.push(provider_uri.clone());
                }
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
    pub fn update_document_incremental(&mut self, uri: &str, text: &str) -> IncrementalUpdateOutcome {
        let content_digest = deterministic_digest_u64(b"gift.lsp.content.v1", text.as_bytes());

        // Fast path 1: Exact content cache hit
        if let Some(prev) = self.documents.get(uri) {
            if prev.content_digest == content_digest && prev.source == text {
                self.metrics.cache_hits += 1;
                return IncrementalUpdateOutcome {
                    uri: uri.to_string(),
                    revision: prev.revision,
                    interface_digest: prev.interface_digest,
                    early_cutoff: false,
                    cache_hit: true,
                    changed_functions: Vec::new(),
                    rechecked_dependents: Vec::new(),
                    diagnostics: prev.cached_diagnostics.clone(),
                };
            }
        }

        let structure = extract_document_structure(text);
        self.sync_module_dependencies(uri, &structure);

        // Fast path 2: Early-Cutoff (top-level interface_digest unchanged, balanced structure)
        if let Some(prev) = self.documents.get(uri).cloned() {
            if prev.structure_balanced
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
        let changed_functions: Vec<String> = structure
            .functions
            .iter()
            .map(|f| f.name.clone())
            .collect();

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
        Self {
            documents: BTreeMap::new(),
            db: IncrementalLspDb::with_checker(check_fn),
            initialized: false,
            shutdown_requested: false,
            should_exit: false,
        }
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
        let method = obj
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("");
        let params = obj.get("params");

        match method {
            "initialize" => {
                self.initialized = true;
                let result = InitializeResult {
                    capabilities: ServerCapabilities {
                        text_document_sync: Some(TextDocumentSyncCapability::Kind(
                            TextDocumentSyncKind::FULL,
                        )),
                        hover_provider: Some(HoverProviderCapability::Simple(true)),
                        document_formatting_provider: Some(OneOf::Left(true)),
                        definition_provider: Some(OneOf::Left(true)),
                        inlay_hint_provider: Some(OneOf::Left(true)),
                        ..ServerCapabilities::default()
                    },
                    server_info: Some(ServerInfo {
                        name: "gift-lsp".to_string(),
                        version: Some("0.1.0".to_string()),
                    }),
                };
                vec![format_result(id, &result)]
            }
            "initialized" => Vec::new(),
            "textDocument/didOpen" => {
                if let Some((uri, text)) = extract_did_open(params) {
                    let outcome = self.db.update_document_incremental(&uri, &text);
                    self.documents.insert(uri.clone(), text);
                    vec![format_publish_diagnostics(&uri, &outcome.diagnostics)]
                } else {
                    Vec::new()
                }
            }
            "textDocument/didChange" => {
                if let Some((uri, text)) = extract_did_change(params) {
                    let outcome = self.db.update_document_incremental(&uri, &text);
                    self.documents.insert(uri.clone(), text);
                    let mut out = vec![format_publish_diagnostics(&uri, &outcome.diagnostics)];
                    for dep_uri in &outcome.rechecked_dependents {
                        if let Some(dep_diags) = self.db.cached_diagnostics(dep_uri) {
                            out.push(format_publish_diagnostics(dep_uri, dep_diags));
                        }
                    }
                    out
                } else {
                    Vec::new()
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = extract_text_document_uri(params) {
                    self.documents.remove(&uri);
                    self.db.remove_document(&uri);
                    vec![format_publish_diagnostics(&uri, &[])]
                } else {
                    Vec::new()
                }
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
            "shutdown" => {
                self.shutdown_requested = true;
                vec![format_result(id, &Value::Null)]
            }
            "exit" => {
                self.should_exit = true;
                Vec::new()
            }
            "" => {
                if id.is_some() {
                    vec![format_error_response(
                        id,
                        -32600,
                        "Invalid Request: missing method",
                    )]
                } else {
                    Vec::new()
                }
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

        let end_col = def_col + word.len();
        let range = Range::new(
            Position::new(def_line as u32, def_col as u32),
            Position::new(def_line as u32, end_col as u32),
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
                format_gift_source(src)
            }
        } else {
            format_gift_source(src)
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

    /// FE-07: 返回统一 Gift 文档的零开销内联类型、Wall-2 不变量徽章与合成位宽透视提示。
    fn handle_inlay_hint(&self, params: Option<&Value>) -> Vec<InlayHint> {
        let Some(uri) = extract_text_document_uri(params) else {
            return Vec::new();
        };
        let Some(src) = self.documents.get(&uri) else {
            return Vec::new();
        };
        if (crate::detect_surface(src) == crate::Surface::Legacy) {
            return Vec::new();
        }
        // 优先从 omega_stage6_bitwidth_bridge 推演紧凑位宽与 Wall2 徽章
        if let Ok(entity) = gift_v1_frontend::omega_stage6_bitwidth_bridge::parse_omega_entity_intervals(src) {
            let wall2_ok = gift_v1_frontend::omega_stage6_bitwidth_bridge::emit_stage6_bitwidth_rust(src).is_ok();
            return entity
                .fields
                .iter()
                .map(|f| {
                    let opt = gift_v1_frontend::omega_bitwidth_synth::synthesize_optimal_int(f.interval);
                    let label = if wall2_ok {
                        format!(": {} [{}..={}] (Wall2)", opt.rust_type_name(), f.interval.lo, f.interval.hi)
                    } else {
                        format!(": {} [{}..={}]", opt.rust_type_name(), f.interval.lo, f.interval.hi)
                    };
                    InlayHint {
                        position: Position::new(0, 0),
                        label: InlayHintLabel::String(label),
                        kind: Some(InlayHintKind::TYPE),
                        text_edits: None,
                        tooltip: Some(InlayHintTooltip::MarkupContent(MarkupContent {
                            kind: MarkupKind::Markdown,
                            value: format!("`{}` : `{}` (Wall2 bitwidth synthesis)", f.name, opt.rust_type_name()),
                        })),
                        padding_left: Some(true),
                        padding_right: None,
                        data: None,
                    }
                })
                .collect();
        }
        // 直连唯一 P-1 规范前端 (`p1_canonical` / `v27_unified_cst`) 产出内联类型与 Wall2 徽章
        let frontend = gift_v1_frontend::p1_canonical::P1CanonicalFrontend::new();
        if let Ok(cst) = frontend.parse_p1_cst(src) {
            let mut hints = Vec::new();
            for item in &cst.items {
                match item {
                    gift_v1_frontend::v27_unified_cst::CstItem::Unit(u) => {
                        for f in &u.fields {
                            hints.push(InlayHint {
                                position: Position::new(
                                    f.span.line.saturating_sub(1) as u32,
                                    f.span.col.saturating_sub(1) as u32,
                                ),
                                label: InlayHintLabel::String(format!(": {:?} (Wall2)", f.ty)),
                                kind: Some(InlayHintKind::TYPE),
                                text_edits: None,
                                tooltip: Some(InlayHintTooltip::MarkupContent(MarkupContent {
                                    kind: MarkupKind::Markdown,
                                    value: format!("P-1 unit field `{}.{}` (Wall2)", u.name, f.name),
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
                                    d.span.line.saturating_sub(1) as u32,
                                    d.span.col.saturating_sub(1) as u32,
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
                                    f.span.line.saturating_sub(1) as u32,
                                    f.span.col.saturating_sub(1) as u32,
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
        let Some(payload) = read_lsp_frame(&mut reader)? else {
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

/// Reads a single `Content-Length: N\r\n\r\n<payload>` frame.
///
/// Returns `Ok(None)` on clean EOF before any header bytes are read.
pub fn read_lsp_frame<R: BufRead>(reader: &mut R) -> io::Result<Option<String>> {
    let mut content_length: Option<usize> = None;
    let mut saw_any_header = false;
    let mut line = String::new();

    loop {
        line.clear();
        let bytes_read = reader.read_line(&mut line)?;
        if bytes_read == 0 {
            if !saw_any_header {
                return Ok(None);
            }
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "unexpected EOF while reading LSP headers",
            ));
        }

        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if saw_any_header {
                break;
            }
            continue;
        }

        saw_any_header = true;
        if let Some((name, value)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                let parsed_len = value.trim().parse::<usize>().map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid Content-Length header")
                })?;
                if parsed_len > MAX_LSP_MESSAGE_BYTES {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "LSP message exceeds MAX_LSP_MESSAGE_BYTES",
                    ));
                }
                content_length = Some(parsed_len);
            }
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
    let (code, rest) = if let Some(after_open) = trimmed.strip_prefix('[') {
        if let Some((c, msg)) = after_open.split_once("] ") {
            (c.to_string(), msg.to_string())
        } else {
            ("E-P1-CHECK".to_string(), trimmed.to_string())
        }
    } else if let Some((c, msg)) = trimmed.split_once(": ") {
        if c.starts_with("E-") {
            (c.to_string(), msg.to_string())
        } else {
            ("E-P1-CHECK".to_string(), trimmed.to_string())
        }
    } else {
        ("E-P1-CHECK".to_string(), trimmed.to_string())
    };
    let mut line = 0usize;
    let mut col = 0usize;
    if let Some(open_paren) = rest.rfind('(') {
        if let Some(inner) = rest[open_paren + 1..].strip_suffix(')') {
            if let Some((l_str, c_str)) = inner.split_once(':') {
                if let (Ok(l), Ok(c)) = (l_str.parse::<usize>(), c_str.parse::<usize>()) {
                    line = l.saturating_sub(1);
                    col = c.saturating_sub(1);
                }
            }
        }
    }
    (code, rest, line, col)
}

/// Default Gift document checker routing non-legacy documents directly through
/// the canonical P-1 frontend (`p1_canonical`) without shelling out.
pub fn check_gift_document(src: &str) -> Vec<LspDiagnostic> {
    if crate::detect_surface(src) != crate::Surface::Legacy {
        let frontend = gift_v1_frontend::p1_canonical::P1CanonicalFrontend::new();
        return match frontend.check_p1_end_to_end("<lsp>", src) {
            Ok(_) => Vec::new(),
            Err(errs) => {
                let mut diags = Vec::with_capacity(errs.len());
                for err in errs {
                    let (code, msg, line, col) = parse_p1_diag_line(&err);
                    push_unique_diag(&mut diags, LspDiagnostic::new(line, col, code, msg));
                }
                diags
            }
        };
    }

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
        if ch == b'"' {
            i += 1;
            col += 1;
            while i < len {
                let c = bytes[i];
                if c == b'\\' {
                    i = (i + 2).min(len);
                    col += 2;
                    continue;
                }
                if c == b'"' {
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

fn push_unique_diag(diags: &mut Vec<LspDiagnostic>, candidate: LspDiagnostic) {
    let exists = diags
        .iter()
        .any(|d| d.line == candidate.line && d.code == candidate.code);
    if !exists {
        diags.push(candidate);
    }
}

/// Deterministic Gift v1 source formatter (4-space brace indentation, normalized LF,
/// trimmed trailing whitespace, collapsed multi-blank lines).
pub fn format_gift_source(src: &str) -> String {
    let normalized = src.replace("\r\n", "\n");
    let mut out_lines: Vec<String> = Vec::new();
    let mut indent_level: usize = 0;
    let mut prev_blank = false;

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

        let mut formatted_line = String::with_capacity(line_indent * 4 + trimmed.len());
        for _ in 0..line_indent {
            formatted_line.push_str("    ");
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
            if c == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if c == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            break;
        }
        if c == b'"' {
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
        "Bool" => Some(
            "**`Bool`** *(Gift v1 primitive)*\n\nBoolean value (`true` or `false`).",
        ),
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
        "never" => Some(
            "**`never`** *(Gift 禁止原语)*\n\n声明任何可达状态变迁均严禁触及的禁止条件。",
        ),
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
        _ => None,
    }
}

fn lookup_unified_dynamic_hover(uri: &str, src: &str, line: usize, word: &str) -> Option<String> {
    if crate::detect_surface(src) == crate::Surface::Legacy {
        return None;
    }
    if let Ok(entity) = gift_v1_frontend::omega_stage6_bitwidth_bridge::parse_omega_entity_intervals(src) {
        let mut matched_fields = Vec::new();
        for f in &entity.fields {
            if f.name == word {
                let opt = gift_v1_frontend::omega_bitwidth_synth::synthesize_optimal_int(f.interval);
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
        if entity.entity_name == word {
            if let Ok(cg) = gift_v1_frontend::omega_stage6_bitwidth_bridge::emit_stage6_bitwidth_rust(src) {
                return Some(format!(
                    "**`{word}`** *(Gift 实体布局与 Wall-2 已证)*\n\n- 最优紧凑布局: `{} B`\n- 压缩比 vs i64: `{} bps`",
                    cg.optimal_packed_bytes,
                    cg.memory_saved_vs_i64_bps
                ));
            }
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
                            if let Some(f) = u.fields.iter().find(|f| f.name == word) {
                                return Some(format!(
                                    "**`{}.{}`** *(P-1 Unit 字段 · Wall2 `{}`)*\n\n- 类型: `{:?}`",
                                    u.name, f.name, report.wall2_tag, f.ty
                                ));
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

fn find_local_definition(src: &str, symbol: &str) -> Option<(usize, usize)> {
    const DECL_PREFIXES: [&str; 8] = [
        "fn ", "type ", "design ", "effect ", "spec ", "port ", "bind ", "unit ",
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
                    let col = trimmed_start + pub_offset + prefix.len();
                    return Some((line_idx, col));
                }
            }
        }
        // 统一 Gift 实体/规则定义识别: `Entity {`, `Entity:`, `rule_name(...)`
        let ident_len = rest
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        if ident_len > 0 && &rest[..ident_len] == symbol {
            let after = rest[ident_len..].trim_start();
            if after.starts_with('(') || after.starts_with('{') || after.starts_with(':') {
                return Some((line_idx, trimmed_start + pub_offset));
            }
        }
    }
    None
}

fn extract_word_at(src: &str, line: usize, character: usize) -> Option<String> {
    let target_line = src.lines().nth(line)?;
    let bytes = target_line.as_bytes();
    if bytes.is_empty() {
        return None;
    }

    let mut idx = character.min(bytes.len().saturating_sub(1));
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

    Some(target_line[start..end].to_string())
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

fn extract_did_change(params: Option<&Value>) -> Option<(String, String)> {
    let uri = extract_text_document_uri(params)?;
    let changes = params?.get("contentChanges")?.as_array()?;
    let last = changes.last()?;
    let text = last.get("text")?.as_str()?.to_string();
    Some((uri, text))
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
    serde_json::to_string(&env).unwrap_or_else(|_| r#"{"jsonrpc":"2.0","id":null,"result":null}"#.to_string())
}

fn format_error_response(id: Option<&Value>, code: i64, message: &str) -> String {
    let env = JsonRpcErrorResponse {
        jsonrpc: "2.0",
        id: id.unwrap_or(&Value::Null),
        error: JsonRpcErrorBody { code, message },
    };
    serde_json::to_string(&env).unwrap_or_else(|_| r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32603,"message":"internal error"}}"#.to_string())
}

fn format_publish_diagnostics(uri: &str, diags: &[LspDiagnostic]) -> String {
    let diagnostics: Vec<Diagnostic> = diags
        .iter()
        .map(|d| {
            let start = Position::new(d.line as u32, d.col as u32);
            let end = Position::new(d.line as u32, d.col.saturating_add(1) as u32);
            Diagnostic {
                range: Range::new(start, end),
                severity: Some(DiagnosticSeverity::ERROR),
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
        Ok(quoted) if quoted.len() >= 2 => quoted[1..quoted.len() - 1].to_string(),
        _ => String::new(),
    }
}

// ============================================================================
// P-1 Zero-Dependency JSON-RPC 2.0 Stdio LSP Loop (E-03 / ADR-072 / ADR-073)
// ============================================================================

const P1_HOVER_MARKDOWN: &str = "\
**Gift P-1 Zero-Overload Surface (22 Keywords & EB-2 Three-Zone Architecture)**\n\n\
- **16 Global Keywords**: `type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`\n\
- **4 Contextual Keywords**: `in`, `by`, `within`, `round`\n\
- **2 Loop-Domain Keywords**: `break`, `continue`\n\n\
**EB-2 Three-Zone Execution Model**:\n\
- **Zone A (`core_m0`)**: Pure `#![no_std]`, zero dynamic heap allocation, <= 16 KiB stack bound, Wall-2 GFC1 verified.\n\
- **Zone B (`dynamic_heap`)**: Deterministic managed collections (`BTreeMap`/`BTreeSet`/`Vec`) with bounded fuel.\n\
- **Zone C (`app_host` / `Untrusted`)**: Explicit `port` / `bind` host FFI boundary isolated from Zone A.";

fn p1_escape_json(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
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
    if bytes.get(start) != Some(&b'"') {
        return None;
    }
    let mut i = start + 1;
    let mut out = String::new();
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some((out, i + 1)),
            b'\\' => {
                i += 1;
                let esc = *bytes.get(i)?;
                i += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let hex = s.get(i..i + 4)?;
                        let code = u32::from_str_radix(hex, 16).ok()?;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                        i += 4;
                    }
                    other => out.push(other as char),
                }
            }
            _ => {
                let ch = s[i..].chars().next()?;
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
    if trimmed[end..].trim().is_empty() {
        Some(val)
    } else {
        None
    }
}

fn p1_skip_json_value(s: &str, start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let first = *bytes.get(start)?;
    match first {
        b'"' => {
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
                    if b == b'"' {
                        in_string = false;
                    }
                    i += 1;
                    continue;
                }
                match b {
                    b'"' => in_string = true,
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
            return Some(&obj_json[val_start..val_end]);
        }
        i = p1_skip_ws(bytes, val_end);
        match bytes.get(i) {
            Some(&b',') => i += 1,
            Some(&b'}') => return None,
            _ => return None,
        }
    }
}

fn p1_last_array_element(arr_json: &str) -> Option<&str> {
    let bytes = arr_json.as_bytes();
    let mut i = p1_skip_ws(bytes, 0);
    if bytes.get(i) != Some(&b'[') {
        return None;
    }
    i += 1;

    let mut last: Option<&str> = None;
    loop {
        i = p1_skip_ws(bytes, i);
        if bytes.get(i) == Some(&b']') {
            return last;
        }
        let elem_start = i;
        let elem_end = p1_skip_json_value(arr_json, elem_start)?;
        last = Some(&arr_json[elem_start..elem_end]);
        i = p1_skip_ws(bytes, elem_end);
        match bytes.get(i) {
            Some(&b',') => i += 1,
            Some(&b']') => return last,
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
    {
        if let (Ok(line1), Ok(col1)) = (p1.trim().parse::<usize>(), p2.trim().parse::<usize>()) {
            return (
                line1.saturating_sub(1),
                col1.saturating_sub(1),
                p0.trim().to_string(),
                p3.trim().to_string(),
            );
        }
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
                let end_col = col.saturating_add(1);
                items.push(format!(
                    r#"{{"range":{{"start":{{"line":{line},"character":{col}}},"end":{{"line":{line},"character":{end_col}}}}},"severity":1,"code":"{}","source":"gift-p1-lsp","message":"{}"}}"#,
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
            r#"{{"jsonrpc":"2.0","id":{id_json},"result":{{"capabilities":{{"textDocumentSync":1,"hoverProvider":true}},"serverInfo":{{"name":"gift-p1-lsp","version":"0.1.0"}}}}}}"#
        )),
        "initialized" | "exit" => None,
        "textDocument/didOpen" => {
            let td = params.and_then(|p| p1_find_top_level_field(p, "textDocument"))?;
            let uri = p1_find_top_level_field(td, "uri").and_then(p1_parse_json_string_value)?;
            let text =
                p1_find_top_level_field(td, "text").and_then(p1_parse_json_string_value)?;
            Some(p1_build_publish_diagnostics(&uri, &text))
        }
        "textDocument/didChange" => {
            let p = params?;
            let td = p1_find_top_level_field(p, "textDocument")?;
            let uri = p1_find_top_level_field(td, "uri").and_then(p1_parse_json_string_value)?;
            let changes = p1_find_top_level_field(p, "contentChanges")?;
            let last_change = p1_last_array_element(changes)?;
            let text = p1_find_top_level_field(last_change, "text")
                .and_then(p1_parse_json_string_value)?;
            Some(p1_build_publish_diagnostics(&uri, &text))
        }
        "textDocument/hover" => Some(format!(
            r#"{{"jsonrpc":"2.0","id":{id_json},"result":{{"contents":{{"kind":"markdown","value":"{}"}}}}}}"#,
            p1_escape_json(P1_HOVER_MARKDOWN)
        )),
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
    loop {
        let Some(payload) = read_lsp_frame(&mut reader)? else {
            break;
        };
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
        input_stream.push_str(&frame(
            r#"{"jsonrpc":"2.0","method":"exit","params":null}"#,
        ));

        let reader = Cursor::new(input_stream.into_bytes());
        let mut output_bytes: Vec<u8> = Vec::new();

        run_stdio_loop(reader, &mut output_bytes).expect("stdio loop succeeds");

        let responses = read_all_frames(&output_bytes);
        assert_eq!(responses.len(), 5, "expected 5 framed LSP messages");

        // 1. Verify initialize capabilities
        assert!(responses[0].contains(r#""id":1"#));
        assert!(responses[0].contains(r#""textDocumentSync":1"#));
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

        assert!(codes.contains(&"E-SYN-NO-AT-ATTR"), "missing @ diag: {codes:?}");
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

        let open_msg = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///ledger.gift","text":"@bad\nfn main() -> Int { 1 }"}}}"#;
        let out_open = server.handle_message(open_msg);
        assert_eq!(out_open.len(), 1);
        assert!(out_open[0].contains("E-SYN-NO-AT-ATTR"));

        let change_msg = r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"file:///ledger.gift","version":2},"contentChanges":[{"text":"fn main() -> Int { 1 +? 2 }"}]}}"#;
        let out_change = server.handle_message(change_msg);
        assert_eq!(out_change.len(), 1);
        assert!(out_change[0].contains(r#""diagnostics":[]"#));
        assert_eq!(
            server.documents().get("file:///ledger.gift").map(String::as_str),
            Some("fn main() -> Int { 1 +? 2 }")
        );
    }

    #[test]
    fn hover_covers_core_gift_keywords_and_types() {
        let mut server = LspServer::new();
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
        assert!(open_res[0].contains(r#""diagnostics":[]"#), "unexpected diags: {}", open_res[0]);

        let inlay_req = r#"{"jsonrpc":"2.0","id":10,"method":"textDocument/inlayHint","params":{"textDocument":{"uri":"file:///escrow.gift"}}}"#;
        let inlay_resp = server.handle_message(inlay_req);
        assert_eq!(inlay_resp.len(), 1);
        assert!(inlay_resp[0].contains("Wall2"), "expected Wall2 badge: {}", inlay_resp[0]);

        let hover_req = r#"{"jsonrpc":"2.0","id":11,"method":"textDocument/hover","params":{"textDocument":{"uri":"file:///escrow.gift"},"position":{"line":1,"character":3}}}"#;
        let hover_resp = server.handle_message(hover_req);
        assert!(hover_resp[0].contains("buyer"), "expected buyer dynamic hover: {}", hover_resp[0]);

        let fmt_req = r#"{"jsonrpc":"2.0","id":12,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///escrow.gift"},"options":{"tabSize":4,"insertSpaces":true}}}"#;
        let fmt_resp = server.handle_message(fmt_req);
        assert!(fmt_resp[0].contains("unit Escrow3 {"), "expected canonical P-1 brace fmt: {}", fmt_resp[0]);

        // Forbidden `@` attribute produces canonical P-1 diagnostic
        let bad = "@bad\nunit Vault { buyer: Int }\n";
        let bad_msg = format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"file:///escrow.gift","version":2}},"contentChanges":[{{"text":"{}"}}]}}}}"#,
            escape_json_string(bad)
        );
        let bad_resp = server.handle_message(&bad_msg);
        assert!(bad_resp[0].contains("E-SYN-NO-AT-ATTR"), "expected P-1 @ diag: {}", bad_resp[0]);
    }

    #[test]
    fn p1_jsonrpc_initialize_didopen_ok_and_error_diagnostics() {
        // 1. initialize
        let init_req = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null,"rootUri":null,"capabilities":{}}}"#;
        let init_resp = handle_p1_jsonrpc_message(init_req)
            .expect("initialize must return JSON-RPC response");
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
        let ok_resp = handle_p1_jsonrpc_message(&open_ok)
            .expect("didOpen must return publishDiagnostics");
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
        assert!(hover_resp.contains("16 Global Keywords"), "hover: {hover_resp}");
        assert!(hover_resp.contains("Zone A"), "hover: {hover_resp}");
        assert!(hover_resp.contains("Zone C"), "hover: {hover_resp}");

        let shutdown_resp = handle_p1_jsonrpc_message(
            r#"{"jsonrpc":"2.0","id":3,"method":"shutdown","params":null}"#,
        )
        .expect("shutdown must return null result");
        assert_eq!(
            shutdown_resp,
            r#"{"jsonrpc":"2.0","id":3,"result":null}"#
        );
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
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","method":"exit","params":null}"#,
        ));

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

        let provider_v1 = "module provider;\n\nfn alpha() -> Int {\n    1\n}\n\nfn beta() -> Int {\n    2\n}\n";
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
        assert!(o3.early_cutoff, "expected Early-Cutoff hit on fn-body-only edit");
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
        input.push_str(&frame(
            r#"{"jsonrpc":"2.0","method":"exit","params":null}"#,
        ));

        let mut output: Vec<u8> = Vec::new();
        run_stdio_loop_with_server(&mut server, Cursor::new(input.into_bytes()), &mut output)
            .expect("incremental stdio loop succeeds");

        let frames = read_all_frames(&output);
        assert_eq!(frames.len(), 4, "expected 4 publishDiagnostics notifications");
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
}
