// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M5)
//! Incremental LSP query database (`IncrementalLspDb`), document structure
//! extraction, Gift v1 diagnostics checking, and source formatting.

const BUF_CAP_4K: usize = 4_096;
const MANIFEST_GIFT_TOML: &str = "gift.toml";
use std::collections::BTreeSet;

use super::completion::complete_in_source;
use super::protocol::p1_module_name_from_uri;
use super::*;

use gift_v1_frontend::diagnostic_catalog_ssot::{
    ERR_E_COL_NONDETERMINISTIC, ERR_E_IO_READ, ERR_E_LIT_DURATION_NO_DAYS, ERR_E_SYN_NO_AT_ATTR,
};
const ERR_P1_CHECK: &str = "E-P1-CHECK";
const ERR_PKG_PARSE: &str = "E-PKG-PARSE";
const ERR_SYN_UNBALANCED_BRACE: &str = "E-SYN-UNBALANCED-BRACE";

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
    let [b0, b1, b2, b3, b4, b5, b6, b7, ..] = *hash.as_bytes();
    u64::from_le_bytes([b0, b1, b2, b3, b4, b5, b6, b7])
}

fn push_interface_token(buf: &mut Vec<u8>, tok: &[u8]) {
    if !tok.is_empty() {
        if !buf.is_empty() {
            buf.push(b' ');
        }
        buf.extend_from_slice(tok);
    }
}

pub(super) fn is_scan_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

pub(super) fn is_scan_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn skip_ws_and_comments(
    bytes: &[u8],
    mut i: usize,
    mut line: usize,
    balanced: &mut bool,
) -> (usize, usize) {
    while let Some(&ch) = bytes.get(i) {
        if ch.is_ascii_whitespace() {
            if ch == b'\n' {
                line += 1;
            }
            i += 1;
            continue;
        }
        if ch == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i += 2;
            while bytes.get(i).is_some_and(|&b| b != b'\n') {
                i += 1;
            }
            continue;
        }
        if ch == b'/' && bytes.get(i + 1) == Some(&b'*') {
            let mut depth = 1usize;
            i += 2;
            while depth > 0
                && let Some(&cur) = bytes.get(i)
            {
                if cur == b'/' && bytes.get(i + 1) == Some(&b'*') {
                    depth += 1;
                    i += 2;
                } else if cur == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    depth -= 1;
                    i += 2;
                } else {
                    if cur == b'\n' {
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
    while let Some(&c) = bytes.get(i) {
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
    if bytes.get(i).is_some_and(|&b| is_scan_ident_start(b)) {
        let start = i;
        while bytes.get(i).is_some_and(|&b| is_scan_ident_continue(b)) {
            i += 1;
        }
        src.get(start..i).map(str::to_string)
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

    let mut interface_tokens: Vec<u8> = Vec::with_capacity(src.len().min(BUF_CAP_4K));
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
        let Some(&ch) = bytes.get(i) else {
            break;
        };

        if ch == b'\x22' {
            pending_pub = None;
            let str_start = i;
            let (str_end, new_line) = skip_string_literal(bytes, i, line);
            if let Some(tok) = bytes.get(str_start..str_end) {
                push_interface_token(&mut interface_tokens, tok);
            }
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
            while bytes.get(i).is_some_and(|&b| is_scan_ident_continue(b)) {
                i += 1;
            }
            let ident = src.get(tok_start..i).unwrap_or("");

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

                if bytes.get(i).is_some_and(|&b| is_scan_ident_start(b)) {
                    let name_start = i;
                    while bytes.get(i).is_some_and(|&b| is_scan_ident_continue(b)) {
                        i += 1;
                    }
                    let raw_fn_name = src.get(name_start..i).unwrap_or("").to_string();
                    push_interface_token(&mut interface_tokens, raw_fn_name.as_bytes());

                    // Scan signature tokens up to opening `{` of the function body
                    let mut found_body_open = false;
                    while i < len {
                        let (sig_i, sig_line) = skip_ws_and_comments(bytes, i, line, &mut balanced);
                        i = sig_i;
                        line = sig_line;
                        let Some(&sc) = bytes.get(i) else {
                            break;
                        };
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
                            if let Some(tok) = bytes.get(s0..s1) {
                                push_interface_token(&mut interface_tokens, tok);
                            }
                            i = s1;
                            line = nl;
                            continue;
                        }
                        let s0 = i;
                        if is_scan_ident_start(sc) {
                            while bytes.get(i).is_some_and(|&b| is_scan_ident_continue(b)) {
                                i += 1;
                            }
                        } else {
                            i += 1;
                        }
                        if let Some(tok) = bytes.get(s0..i) {
                            push_interface_token(&mut interface_tokens, tok);
                        }
                    }

                    if found_body_open {
                        let body_start_byte = i;
                        let mut local_depth: usize = 1;
                        let mut body_end_byte: Option<usize> = None;

                        while local_depth > 0
                            && let Some(&bc) = bytes.get(i)
                        {
                            if bc == b'/' && bytes.get(i + 1) == Some(&b'/') {
                                i += 2;
                                while bytes.get(i).is_some_and(|&b| b != b'\n') {
                                    i += 1;
                                }
                                continue;
                            }
                            if bc == b'/' && bytes.get(i + 1) == Some(&b'*') {
                                let mut cdepth = 1usize;
                                i += 2;
                                while cdepth > 0
                                    && let Some(&cur) = bytes.get(i)
                                {
                                    if cur == b'/' && bytes.get(i + 1) == Some(&b'*') {
                                        cdepth += 1;
                                        i += 2;
                                    } else if cur == b'*' && bytes.get(i + 1) == Some(&b'/') {
                                        cdepth -= 1;
                                        i += 2;
                                    } else {
                                        if cur == b'\n' {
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
                                bytes.get(body_start_byte..body_end).unwrap_or(&[]),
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
        if let Some(tok) = bytes.get(p_start..i) {
            push_interface_token(&mut interface_tokens, tok);
        }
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
                    diag.line.saturating_sub(owner.start_line),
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
                d.line.saturating_sub(non_fn_header_lines),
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
    pub(super) documents: BTreeMap<String, DocumentQueryState>,
    /// Bounded per-document revision history (`<= MAX_REVISION_HISTORY` entries per URI).
    pub(super) revision_history: BTreeMap<String, Vec<RevisionSnapshot>>,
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
    pub(super) config: LspServerConfig,
    pub(super) metrics: IncrementalMetrics,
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
            let excess = history
                .len()
                .saturating_sub(self.config.max_revision_history);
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

        // Manifest document path: validate `gift.toml` directly via `WorkspaceManifest` Class 1 laws.
        if is_gift_toml_uri(uri) {
            let manifest_diags = validate_gift_toml_diagnostics(text);
            let next_revision = self
                .documents
                .get(uri)
                .map(|d| d.revision.saturating_add(1))
                .unwrap_or(1);
            self.metrics.full_rechecks += 1;
            self.documents.insert(
                uri.to_string(),
                DocumentQueryState {
                    uri: uri.to_string(),
                    revision: next_revision,
                    content_digest,
                    interface_digest: content_digest,
                    fn_body_digests: BTreeMap::new(),
                    cached_diagnostics: manifest_diags.clone(),
                    fn_diagnostics: BTreeMap::new(),
                    top_level_diagnostics: manifest_diags.clone(),
                    source: text.to_string(),
                    structure_balanced: true,
                },
            );
            self.touch_lru(uri);
            self.record_revision(uri, next_revision, content_digest, content_digest);
            let _ = self.evict_lru_if_needed();
            return IncrementalUpdateOutcome {
                uri: uri.to_string(),
                revision: next_revision,
                interface_digest: content_digest,
                early_cutoff: false,
                cache_hit: false,
                changed_functions: Vec::new(),
                rechecked_dependents: Vec::new(),
                diagnostics: manifest_diags,
            };
        }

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

            let mut top_level_diagnostics: Vec<LspDiagnostic> = prev
                .top_level_diagnostics
                .into_iter()
                .filter(|d| !is_manifest_diag_code(&d.code))
                .collect();
            for mdiag in validate_workspace_manifest_for_uri(uri) {
                push_unique_diag(&mut top_level_diagnostics, mdiag);
            }

            let cached_diagnostics = materialize_diagnostics(
                &top_level_diagnostics,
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
                    top_level_diagnostics,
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

        let (mut top_level_diagnostics, fn_diagnostics) =
            partition_diagnostics(full_diags, &structure.functions);
        for mdiag in validate_workspace_manifest_for_uri(uri) {
            push_unique_diag(&mut top_level_diagnostics, mdiag);
        }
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

// ============================================================================
// Gift v1 Document Diagnostics & Formatting
// ============================================================================

pub(super) fn parse_p1_diag_line(raw: &str) -> (String, String, usize, usize) {
    let trimmed = raw.trim();
    let mut line = 0usize;
    let mut col = 0usize;
    let (code, rest) = if let Some(after_open) = trimmed.strip_prefix('[') {
        if let Some((c, msg)) = after_open.split_once("] ") {
            (c.to_string(), msg.to_string())
        } else {
            (ERR_P1_CHECK.to_string(), trimmed.to_string())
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
            (ERR_P1_CHECK.to_string(), trimmed.to_string())
        }
    } else {
        (ERR_P1_CHECK.to_string(), trimmed.to_string())
    };
    if let Some(open_paren) = rest.rfind('(')
        && let Some(inner) = rest.get(open_paren + 1..).and_then(|s| s.strip_suffix(')'))
        && let Some((l_str, c_str)) = inner.split_once(':')
        && let (Ok(l), Ok(c)) = (l_str.parse::<usize>(), c_str.parse::<usize>())
    {
        line = l.saturating_sub(1);
        col = c.saturating_sub(1);
    }
    (code, rest, line, col)
}

const MAX_LSP_MANIFEST_ANCESTOR_DEPTH: usize = 64;

fn is_gift_toml_uri(uri: &str) -> bool {
    uri == MANIFEST_GIFT_TOML || uri.ends_with("/gift.toml") || uri.ends_with("\\gift.toml")
}

fn is_manifest_diag_code(code: &str) -> bool {
    code.starts_with("E-LIMIT-") || code == ERR_PKG_PARSE
}

fn local_path_from_uri(uri: &str) -> Option<std::path::PathBuf> {
    let raw = uri.strip_prefix("file://")?;
    let stripped = raw.strip_prefix("localhost").unwrap_or(raw);
    if stripped.is_empty() {
        return None;
    }
    let decoded = stripped.replace("%20", " ");
    Some(std::path::PathBuf::from(decoded))
}

fn find_nearest_gift_toml_for_uri(uri: &str) -> Option<std::path::PathBuf> {
    let path = local_path_from_uri(uri)?;
    if path.file_name().and_then(|n| n.to_str()) == Some(MANIFEST_GIFT_TOML) && path.is_file() {
        return Some(path);
    }
    let mut dir_opt = if path.is_dir() {
        Some(path.as_path())
    } else {
        path.parent()
    };
    let mut depth = 0usize;
    while let Some(dir) = dir_opt {
        if depth >= MAX_LSP_MANIFEST_ANCESTOR_DEPTH {
            break;
        }
        let candidate = dir.join(MANIFEST_GIFT_TOML);
        if candidate.is_file() {
            return Some(candidate);
        }
        dir_opt = dir.parent();
        depth += 1;
    }
    None
}

/// Validates a `gift.toml` manifest string via `gift_v1_frontend::workspace_manifest::parse_gift_toml`
/// and `LimitsConfig::validate_class1_laws()`, converting any parse or Class 1 limit violations
/// into deterministic `LspDiagnostic` entries.
pub fn validate_gift_toml_diagnostics(toml_src: &str) -> Vec<LspDiagnostic> {
    let mut diags = Vec::new();
    match gift_v1_frontend::workspace_manifest::parse_gift_toml(toml_src) {
        Ok(manifest) => {
            if let Err(violations) = manifest.limits.validate_class1_laws() {
                for violation in violations {
                    let (code, msg, line, col) = parse_p1_diag_line(&violation);
                    push_unique_diag(&mut diags, LspDiagnostic::new(line, col, code, msg));
                }
            }
        }
        Err(err) => {
            let line = err.line.unwrap_or(1).saturating_sub(1);
            push_unique_diag(
                &mut diags,
                LspDiagnostic::new(line, 0, err.code, err.message),
            );
        }
    }
    diags
}

/// Discovers the nearest `gift.toml` for a `file://` document URI (if present on disk)
/// and validates its `[limits.*]` Class 1 laws.
pub fn validate_workspace_manifest_for_uri(uri: &str) -> Vec<LspDiagnostic> {
    let Some(manifest_path) = find_nearest_gift_toml_for_uri(uri) else {
        return Vec::new();
    };
    match std::fs::read_to_string(&manifest_path) {
        Ok(raw) => validate_gift_toml_diagnostics(&raw),
        Err(err) => vec![LspDiagnostic::new(
            0,
            0,
            ERR_E_IO_READ,
            format!("failed to read `{}`: {err}", manifest_path.display()),
        )],
    }
}

/// Default Gift document checker routing non-legacy documents directly through
/// `gift_v1_frontend::canonical_ir::P1CanonicalFrontend` without shelling out.
pub fn check_gift_document(src: &str) -> Vec<LspDiagnostic> {
    if crate::detect_surface(src) != crate::Surface::Legacy {
        let frontend = gift_v1_frontend::canonical_ir::P1CanonicalFrontend::new();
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

    while let Some(&ch) = bytes.get(i) {
        if block_comment_depth > 0 {
            if ch == b'/' && bytes.get(i + 1) == Some(&b'*') {
                block_comment_depth += 1;
                i += 2;
                col += 2;
            } else if ch == b'*' && bytes.get(i + 1) == Some(&b'/') {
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
        if ch == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while bytes.get(i).is_some_and(|&b| b != b'\n') {
                i += 1;
                col += 1;
            }
            continue;
        }

        // Block comment: /* ... */
        if ch == b'/' && bytes.get(i + 1) == Some(&b'*') {
            block_comment_depth = 1;
            i += 2;
            col += 2;
            continue;
        }

        // String literal: skip contents safely
        if ch == b'\x22' {
            i += 1;
            col += 1;
            while let Some(&c) = bytes.get(i) {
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
                ERR_E_SYN_NO_AT_ATTR,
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
                    ERR_SYN_UNBALANCED_BRACE,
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
            while bytes
                .get(i)
                .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b'_')
            {
                i += 1;
                col += 1;
            }
            let ident = src.get(start..i).unwrap_or("");
            if ident == "HashMap" || ident == "HashSet" {
                diags.push(LspDiagnostic::new(
                    line,
                    start_col,
                    ERR_E_COL_NONDETERMINISTIC,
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
            while bytes
                .get(i)
                .is_some_and(|&b| b.is_ascii_digit() || b == b'_')
            {
                i += 1;
                col += 1;
            }
            if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
                // Decimal literal (e.g. `10.50d`): consume fractional digits & suffix
                i += 1;
                col += 1;
                while bytes
                    .get(i)
                    .is_some_and(|&b| b.is_ascii_digit() || b == b'_')
                {
                    i += 1;
                    col += 1;
                }
                while bytes.get(i).is_some_and(u8::is_ascii_alphabetic) {
                    i += 1;
                    col += 1;
                }
                continue;
            }
            if bytes.get(i).is_some_and(u8::is_ascii_alphabetic) {
                let suffix_start = i;
                while bytes.get(i).is_some_and(u8::is_ascii_alphabetic) {
                    i += 1;
                    col += 1;
                }
                let suffix = src.get(suffix_start..i).unwrap_or("");
                if suffix == "d" {
                    let raw = src.get(start..i).unwrap_or("");
                    diags.push(LspDiagnostic::new(
                        line,
                        start_col,
                        ERR_E_LIT_DURATION_NO_DAYS,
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
            ERR_SYN_UNBALANCED_BRACE,
            "unclosed opening brace `{`",
        ));
    }

    diags
}

fn push_unique_diag(diags: &mut Vec<LspDiagnostic>, candidate: LspDiagnostic) {
    let exists = diags.iter().any(|d| {
        d.line == candidate.line
            && d.code == candidate.code
            && (!is_manifest_diag_code(&candidate.code) || d.message == candidate.message)
    });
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

pub(super) fn count_code_braces(line: &str) -> (usize, usize) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut opens = 0;
    let mut closes = 0;
    let mut in_string = false;

    while let Some(&c) = bytes.get(i) {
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
        if c == b'/' && bytes.get(i + 1) == Some(&b'/') {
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
