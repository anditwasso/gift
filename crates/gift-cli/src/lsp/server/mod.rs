// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M5)
//! Pure safe Rust 2024 JSON-RPC 2.0 stdio Language Server (`gift lsp`) wired to
//! `gift_v1_frontend` (Unified Gift FE-07 + legacy IR compatibility).
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`-clean (zero `unsafe` blocks)
//! - Zero external crates beyond `std` and `gift_v1_frontend`
//! - Strictly deterministic `BTreeMap` document store (zero `HashMap`)
//! - Real `Content-Length: N\r\n\r\n` LSP framing over any `BufRead`/`Write`

mod completion;
mod diagnostics;
mod navigation;
mod protocol;
#[cfg(test)]
mod tests;

pub use diagnostics::{
    IncrementalLspDb, check_gift_document, format_gift_source, format_gift_source_with_indent,
};
pub use navigation::{
    GiftCodeAction, GiftDocumentSymbol, GiftLocation, GiftPrepareRenameResult, GiftWorkspaceEdit,
    apply_incremental_content_changes, byte_offset_to_utf16_col, compute_code_actions,
    compute_document_symbols, compute_prepare_rename, compute_references, compute_rename,
    compute_signature_help, utf16_col_to_byte_offset,
};
pub use protocol::{
    escape_json_string, handle_p1_jsonrpc_message, read_lsp_frame, read_lsp_frame_with_config,
    run_p1_stdio_loop_io, run_stdio_loop, run_stdio_loop_with_server, run_stdio_lsp_loop,
    write_lsp_frame,
};
#[cfg(feature = "sota-wheels")]
pub use protocol::{run_sota_stdio_loop, run_sota_stdio_loop_with_server};

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use gift_v1_frontend::wire_contracts::{
    GftSpanTable, SpanWireDiagnostic, SpanWireFormat, WireError as SpanWireError, decode_gftspan,
};

use lsp_types::{
    CodeActionProviderCapability, CompletionItem, CompletionItemKind, CompletionOptions,
    Documentation, Hover, HoverContents, HoverProviderCapability, InitializeResult, InlayHint,
    InlayHintKind, InlayHintLabel, InlayHintTooltip, Location, MarkupContent, MarkupKind, OneOf,
    Position, Range, RenameOptions, ServerCapabilities, ServerInfo, SignatureHelp,
    SignatureHelpOptions, TextDocumentSyncCapability, TextDocumentSyncKind, TextEdit, Uri,
};
use serde::Serialize;
use serde_json::{Value, json};

use completion::{
    find_omega_field_hint_position, lookup_hover_markdown, lookup_local_symbol_hover,
    lookup_unified_dynamic_hover,
};
use navigation::{
    compute_code_actions_from_db, compute_document_symbols_from_db, compute_prepare_rename_from_db,
    compute_references_from_db, compute_rename_from_db, compute_signature_help_from_db,
    document_end_position, extract_word_at, find_local_definition,
};
use protocol::{
    extract_did_change_events, extract_did_open, extract_text_document_position,
    extract_text_document_uri, format_error_response, format_publish_diagnostics, format_result,
};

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

/// Stateful JSON-RPC 2.0 Language Server for Gift v1 backed by `IncrementalLspDb`.
pub struct LspServer {
    documents: BTreeMap<String, String>,
    db: IncrementalLspDb,
    config: LspServerConfig,
    span_table: Option<GftSpanTable>,
    span_wire_format: Option<SpanWireFormat>,
    span_wire_diagnostics: Vec<SpanWireDiagnostic>,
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
            span_table: None,
            span_wire_format: None,
            span_wire_diagnostics: Vec::new(),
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

    /// Loads a `GFTSPAN2` (primary) or legacy `GFTSPAN1` (compatibility) binary span table
    /// into this LSP server for cross-module definition and source-map queries.
    pub fn load_gftspan_bytes(&mut self, bytes: &[u8]) -> Result<SpanWireFormat, SpanWireError> {
        let decoded = decode_gftspan(bytes)?;
        self.span_wire_format = Some(decoded.format);
        self.span_wire_diagnostics = decoded.diagnostics;
        self.span_table = decoded.gftspan2;
        Ok(decoded.format)
    }

    /// Loads `target/gift_spans.bin` from an explicit filesystem path into this LSP server.
    pub fn load_spans_bin(&mut self, path: &Path) -> Result<SpanWireFormat, String> {
        let bytes = fs::read(path).map_err(|err| {
            format!(
                "failed to read GFTSPAN2 source map '{}': {err}",
                path.display()
            )
        })?;
        self.load_gftspan_bytes(&bytes).map_err(|err| {
            format!(
                "failed to decode GFTSPAN2 source map '{}': {err}",
                path.display()
            )
        })
    }

    /// Prefers `workspace_root/target/gift_spans.bin` (`GFTSPAN2`) when present on disk,
    /// safely degrading (returning `false`) when the artifact is absent or unreadable.
    pub fn try_load_workspace_spans(&mut self, workspace_root: &Path) -> bool {
        let candidate = workspace_root.join("target").join("gift_spans.bin");
        candidate.is_file() && self.load_spans_bin(&candidate).is_ok()
    }

    /// Returns the loaded canonical `GFTSPAN2` span table, if available.
    pub fn span_table(&self) -> Option<&GftSpanTable> {
        self.span_table.as_ref()
    }

    /// Returns the wire format decoded from the active `gift_spans.bin` contract, if loaded.
    pub fn span_wire_format(&self) -> Option<SpanWireFormat> {
        self.span_wire_format
    }

    /// Returns any observable deprecation diagnostics emitted when decoding a legacy `GFTSPAN1` contract.
    pub fn span_wire_diagnostics(&self) -> &[SpanWireDiagnostic] {
        &self.span_wire_diagnostics
    }

    /// Looks up a workspace definition `(file_path, line_0based, col_0based)` by symbol name
    /// in the loaded canonical `GFTSPAN2` table.
    pub fn lookup_gftspan2_definition(&self, symbol: &str) -> Option<(String, u32, u32)> {
        let table = self.span_table.as_ref()?;
        let suffix = format!("::{symbol}");
        let sym_id = table
            .def_syms
            .iter()
            .position(|s| s == symbol || s.ends_with(&suffix))
            .and_then(|idx| u32::try_from(idx).ok())?;

        let entry = table
            .entries
            .iter()
            .find(|e| e.kind == 1 && e.def_sym_id == sym_id)
            .or_else(|| table.entries.iter().find(|e| e.def_sym_id == sym_id))?;
        let file = table
            .files
            .binary_search_by_key(&entry.file_id, |f| f.file_id)
            .ok()
            .and_then(|idx| table.files.get(idx))?;
        Some((file.path.clone(), entry.sugar_origin.saturating_sub(1), 0))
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
                if let Some(root_path) = extract_workspace_root_path(params) {
                    let _ = self.try_load_workspace_spans(&root_path);
                }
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
            if let Some((file_path, gft_line, gft_col)) = self.lookup_gftspan2_definition(&word) {
                let target_uri = if file_path.starts_with("file://") {
                    file_path
                } else {
                    format!("file:///{}", file_path.trim_start_matches('/'))
                };
                let end_utf16 =
                    gft_col.saturating_add(u32::try_from(word.encode_utf16().count()).unwrap_or(0));
                let range = Range::new(
                    Position::new(gft_line, gft_col),
                    Position::new(gft_line, end_utf16),
                );
                if let Ok(parsed_uri) = Uri::from_str(&target_uri) {
                    return format_result(id, &Location::new(parsed_uri, range));
                }
                return format_result(id, &json!({ "uri": target_uri, "range": range }));
            }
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
            let frontend = gift_v1_frontend::canonical_ir::P1CanonicalFrontend::new();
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
            gift_v1_frontend::stage6_bitwidth_bridge::parse_omega_entity_intervals(src)
        {
            let wall2_ok =
                gift_v1_frontend::stage6_bitwidth_bridge::emit_stage6_bitwidth_rust(src).is_ok();
            return entity
                .fields
                .iter()
                .map(|f| {
                    let (hint_line, hint_col) = find_omega_field_hint_position(src, &f.name);
                    let opt = gift_v1_frontend::bitwidth_synth::synthesize_optimal_int(f.interval);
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
        let frontend = gift_v1_frontend::canonical_ir::P1CanonicalFrontend::new();
        if let Ok(cst) = frontend.parse_p1_cst(src) {
            let mut hints = Vec::new();
            for item in &cst.items {
                match item {
                    gift_v1_frontend::unified_cst::CstItem::Unit(u) => {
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
                    gift_v1_frontend::unified_cst::CstItem::Decide(d) => {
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
                    gift_v1_frontend::unified_cst::CstItem::Fn(f) => {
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

fn extract_workspace_root_path(params: Option<&Value>) -> Option<PathBuf> {
    let params = params?;
    if let Some(root_uri) = params.get("rootUri").and_then(Value::as_str)
        && let Some(stripped) = root_uri.strip_prefix("file://")
    {
        return Some(PathBuf::from(stripped));
    }
    params
        .get("rootPath")
        .and_then(Value::as_str)
        .map(PathBuf::from)
}
