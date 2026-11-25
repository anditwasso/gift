#![forbid(unsafe_code)]

//! Stage 8 Real LSP 3.17 `Content-Length` JSON-RPC Framing & UTF-16 Coordinator
//! (`src/lsp_stdio.rs`).
//!
//! Enforces Gift M0/M1 iron laws:
//! - `#![forbid(unsafe_code)]`
//! - Strictly deterministic `BTreeMap` state (zero `HashMap`/`HashSet`)
//! - Zero `.unwrap()` calls anywhere in framing, UTF-16 conversion, or session dispatch
//! - Strict LSP 3.17 `Content-Length` framing with 16 MiB DoS cap
//! - Reuses `crate::lsp_bridge::lsp_diagnostics_notification` with UTF-16 coordinate normalization

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

use serde_json::{Value, json};

use crate::lsp_bridge::lsp_diagnostics_notification;

/// Maximum permitted LSP JSON-RPC payload size (16 MiB) to prevent OOM/DoS.
pub const MAX_LSP_FRAME_BYTES: usize = 16 * 1024 * 1024;

/// Maximum number of header lines permitted before the `\r\n\r\n` separator.
const MAX_LSP_HEADER_LINES: usize = 64;

/// Maximum length of any single LSP header line in bytes.
const MAX_LSP_HEADER_LINE_BYTES: usize = 8192;

/// Tracks an open `.gift` document and its latest LSP document version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenDocument {
    pub text: String,
    pub version: i64,
}

/// Stateful LSP 3.17 stdio session over in-memory `.gift` documents.
#[derive(Clone, Debug, Default)]
pub struct LspSession {
    pub initialized: bool,
    pub shutdown_requested: bool,
    pub exited: bool,
    pub exit_code: i32,
    /// Document URI -> latest source text and LSP version.
    pub documents: BTreeMap<String, OpenDocument>,
    /// Document URI -> latest published LSP diagnostics (UTF-16 normalized).
    pub diagnostics_cache: BTreeMap<String, Vec<Value>>,
}

/// Reads a single LSP 3.17 JSON-RPC message framed with `Content-Length: <bytes>\r\n\r\n<payload>`.
///
/// Returns:
/// - `Ok(None)` on clean EOF before any header bytes are read.
/// - `Ok(Some(value))` on a valid JSON-RPC frame.
/// - `Err(reason)` on malformed headers, negative or oversized `Content-Length` (> 16 MiB),
///   premature EOF, or invalid JSON payload.
pub fn read_lsp_frame<R: BufRead>(reader: &mut R) -> Result<Option<Value>, String> {
    let mut content_length: Option<usize> = None;
    let mut header_count: usize = 0;

    loop {
        let mut line = String::new();
        let bytes_read = reader
            .read_line(&mut line)
            .map_err(|e| format!("failed to read LSP header line: {e}"))?;

        if bytes_read == 0 {
            if header_count == 0 {
                return Ok(None);
            }
            return Err("unexpected EOF while reading LSP headers".to_owned());
        }

        if line.len() > MAX_LSP_HEADER_LINE_BYTES {
            return Err(format!(
                "LSP header line exceeds maximum length ({} > {MAX_LSP_HEADER_LINE_BYTES} bytes)",
                line.len()
            ));
        }

        if line == "\r\n" || line == "\n" {
            break;
        }

        header_count = header_count.saturating_add(1);
        if header_count > MAX_LSP_HEADER_LINES {
            return Err(format!(
                "LSP header count exceeds maximum limit ({MAX_LSP_HEADER_LINES})"
            ));
        }

        let trimmed = line.trim_end_matches(['\r', '\n']);
        let Some((raw_key, raw_val)) = trimmed.split_once(':') else {
            return Err(format!("malformed LSP header line: {trimmed:?}"));
        };

        let key = raw_key.trim();
        let val = raw_val.trim();

        if key.eq_ignore_ascii_case("content-length") {
            let signed_len: i128 = val
                .parse()
                .map_err(|_| format!("invalid Content-Length value: {val:?}"))?;
            if signed_len < 0 {
                return Err(format!("negative Content-Length rejected: {signed_len}"));
            }
            let len = usize::try_from(signed_len)
                .map_err(|_| format!("Content-Length overflows usize: {signed_len}"))?;
            if len > MAX_LSP_FRAME_BYTES {
                return Err(format!(
                    "oversized LSP frame rejected ({len} > {MAX_LSP_FRAME_BYTES} bytes)"
                ));
            }
            content_length = Some(len);
        }
    }

    let Some(len) = content_length else {
        return Err("missing Content-Length header in LSP frame".to_owned());
    };

    let mut payload = vec![0u8; len];
    reader
        .read_exact(&mut payload)
        .map_err(|e| format!("failed to read LSP payload ({len} bytes): {e}"))?;

    serde_json::from_slice::<Value>(&payload)
        .map(Some)
        .map_err(|e| format!("invalid LSP JSON-RPC payload: {e}"))
}

/// Writes a single LSP 3.17 JSON-RPC message using `Content-Length: <bytes>\r\n\r\n<payload>`.
///
/// Rejects payloads larger than `MAX_LSP_FRAME_BYTES` (16 MiB).
pub fn write_lsp_frame<W: Write>(writer: &mut W, msg: &Value) -> Result<(), String> {
    let payload =
        serde_json::to_vec(msg).map_err(|e| format!("failed to serialize LSP message: {e}"))?;
    if payload.len() > MAX_LSP_FRAME_BYTES {
        return Err(format!(
            "outgoing LSP frame exceeds maximum size ({} > {MAX_LSP_FRAME_BYTES} bytes)",
            payload.len()
        ));
    }

    let header = format!("Content-Length: {}\r\n\r\n", payload.len());
    writer
        .write_all(header.as_bytes())
        .map_err(|e| format!("failed to write LSP header: {e}"))?;
    writer
        .write_all(&payload)
        .map_err(|e| format!("failed to write LSP payload: {e}"))?;
    writer
        .flush()
        .map_err(|e| format!("failed to flush LSP writer: {e}"))?;
    Ok(())
}

/// Converts a 0-based UTF-8 byte column offset within `line` into a 0-based LSP UTF-16 code-unit
/// column offset.
///
/// Accurately handles ASCII (1 unit), multi-byte BMP / CJK characters (1 unit), and supplementary
/// plane characters / emoji encoded as UTF-16 surrogate pairs (2 units). Never panics if
/// `byte_col` lands inside a multi-byte UTF-8 sequence or past the end of `line`.
pub fn utf8_byte_col_to_utf16(line: &str, byte_col: usize) -> usize {
    let mut utf16_col = 0usize;
    for (idx, ch) in line.char_indices() {
        let char_end = idx.saturating_add(ch.len_utf8());
        if char_end > byte_col {
            break;
        }
        utf16_col = utf16_col.saturating_add(ch.len_utf16());
    }
    utf16_col
}

/// Normalizes diagnostic ranges produced by `lsp_diagnostics_notification` into UTF-16 code-unit
/// columns based on the document's line text, and attaches optional document version metadata.
fn normalize_diagnostics_to_utf16(mut notif: Value, source: &str, version: i64) -> Value {
    let lines: Vec<&str> = source.lines().collect();

    if let Some(params) = notif.get_mut("params").and_then(Value::as_object_mut) {
        params.insert("version".to_owned(), json!(version));
        if let Some(diags) = params.get_mut("diagnostics").and_then(Value::as_array_mut) {
            for diag in diags.iter_mut() {
                if let Some(range) = diag.get_mut("range").and_then(Value::as_object_mut) {
                    normalize_position_field(range, "start", &lines);
                    normalize_position_field(range, "end", &lines);
                }
            }
        }
    }

    notif
}

fn normalize_position_field(
    range: &mut serde_json::Map<String, Value>,
    field: &str,
    lines: &[&str],
) {
    let Some(pos) = range.get_mut(field).and_then(Value::as_object_mut) else {
        return;
    };
    let line_idx = pos
        .get("line")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(0);
    let byte_col = pos
        .get("character")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(0);

    if let Some(line_text) = lines.get(line_idx) {
        let utf16_col = utf8_byte_col_to_utf16(line_text, byte_col);
        pos.insert("character".to_owned(), json!(utf16_col));
    }
}

/// Internal representation of a single MCS soft-drop candidate extracted from a diagnostic.
#[derive(Clone, Debug)]
struct McsDropCandidate {
    clause_id: String,
    title: String,
    range: Option<Value>,
    new_text: String,
    source_diagnostic: Value,
}

fn extract_mcs_candidates(diag: &Value) -> Vec<McsDropCandidate> {
    let mut out = Vec::new();
    let Some(data) = diag.get("data") else {
        return out;
    };

    let raw_list = data
        .get("mcs_drop_candidates")
        .or_else(|| data.get("mcs_candidates"))
        .or_else(|| data.get("candidates"))
        .and_then(Value::as_array);

    let Some(items) = raw_list else {
        return out;
    };

    for item in items {
        if let Some(clause_id) = item.as_str() {
            out.push(McsDropCandidate {
                clause_id: clause_id.to_owned(),
                title: format!("Soft-drop preference `{clause_id}`"),
                range: None,
                new_text: String::new(),
                source_diagnostic: diag.clone(),
            });
        } else if let Some(obj) = item.as_object() {
            let clause_id = obj
                .get("clause_id")
                .or_else(|| obj.get("id"))
                .or_else(|| obj.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("preference")
                .to_owned();
            let title = obj
                .get("title")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Soft-drop preference `{clause_id}`"));
            let range = obj.get("range").cloned();
            let new_text = obj
                .get("newText")
                .or_else(|| obj.get("new_text"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            out.push(McsDropCandidate {
                clause_id,
                title,
                range,
                new_text,
                source_diagnostic: diag.clone(),
            });
        }
    }

    out
}

/// Resolves the UTF-16 LSP range for a soft-drop candidate against the open document text.
fn resolve_candidate_range(
    candidate: &McsDropCandidate,
    doc_text: Option<&str>,
    fallback_range: &Value,
) -> Value {
    if let Some(explicit) = &candidate.range {
        return explicit.clone();
    }

    if let Some(text) = doc_text {
        for (line_idx, line) in text.lines().enumerate() {
            if line.contains(&candidate.clause_id) {
                let end_utf16 = utf8_byte_col_to_utf16(line, line.len());
                return json!({
                    "start": { "line": line_idx, "character": 0 },
                    "end": { "line": line_idx, "character": end_utf16 }
                });
            }
        }
    }

    if let Some(diag_range) = candidate.source_diagnostic.get("range") {
        return diag_range.clone();
    }

    fallback_range.clone()
}

impl LspSession {
    pub fn new() -> Self {
        Self::default()
    }

    /// Dispatches a single LSP 3.17 JSON-RPC 2.0 request or notification and returns
    /// zero or more JSON-RPC responses/notifications in deterministic order.
    pub fn handle_message(&mut self, msg: &Value) -> Vec<Value> {
        let method = msg
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("");
        let id = msg.get("id").cloned();

        match method {
            "initialize" => {
                self.initialized = true;
                vec![json!({
                    "jsonrpc": "2.0",
                    "id": id.unwrap_or(Value::Null),
                    "result": {
                        "capabilities": {
                            "positionEncoding": "utf-16",
                            "textDocumentSync": {
                                "openClose": true,
                                "change": 1
                            },
                            "codeActionProvider": {
                                "codeActionKinds": ["quickfix"]
                            },
                            "documentSymbolProvider": true,
                            "hoverProvider": true
                        },
                        "serverInfo": {
                            "name": "gift-author-kernel-lsp",
                            "version": "0.1.0"
                        }
                    }
                })]
            }
            "initialized" => Vec::new(),
            "textDocument/didOpen" => {
                let uri = msg
                    .pointer("/params/textDocument/uri")
                    .and_then(Value::as_str)
                    .unwrap_or("untitled.gift")
                    .to_owned();
                let text = msg
                    .pointer("/params/textDocument/text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let version = msg
                    .pointer("/params/textDocument/version")
                    .and_then(Value::as_i64)
                    .unwrap_or(1);

                self.documents.insert(
                    uri.clone(),
                    OpenDocument {
                        text: text.clone(),
                        version,
                    },
                );

                let raw_notif = lsp_diagnostics_notification(&uri, &text);
                let notif = normalize_diagnostics_to_utf16(raw_notif, &text, version);
                if let Some(diags) = notif
                    .pointer("/params/diagnostics")
                    .and_then(Value::as_array)
                {
                    self.diagnostics_cache.insert(uri, diags.clone());
                }
                vec![notif]
            }
            "textDocument/didChange" => {
                let uri = msg
                    .pointer("/params/textDocument/uri")
                    .and_then(Value::as_str)
                    .unwrap_or("untitled.gift")
                    .to_owned();
                let next_version = msg
                    .pointer("/params/textDocument/version")
                    .and_then(Value::as_i64)
                    .unwrap_or_else(|| {
                        self.documents
                            .get(&uri)
                            .map(|d| d.version.saturating_add(1))
                            .unwrap_or(1)
                    });

                let new_text = msg
                    .pointer("/params/contentChanges")
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.last())
                    .and_then(|c| c.get("text"))
                    .and_then(Value::as_str);

                let Some(text) = new_text else {
                    return Vec::new();
                };

                self.documents.insert(
                    uri.clone(),
                    OpenDocument {
                        text: text.to_owned(),
                        version: next_version,
                    },
                );

                let raw_notif = lsp_diagnostics_notification(&uri, text);
                let notif = normalize_diagnostics_to_utf16(raw_notif, text, next_version);
                if let Some(diags) = notif
                    .pointer("/params/diagnostics")
                    .and_then(Value::as_array)
                {
                    self.diagnostics_cache.insert(uri, diags.clone());
                }
                vec![notif]
            }
            "textDocument/didClose" => {
                let uri = msg
                    .pointer("/params/textDocument/uri")
                    .and_then(Value::as_str)
                    .unwrap_or("untitled.gift")
                    .to_owned();
                self.documents.remove(&uri);
                self.diagnostics_cache.remove(&uri);
                vec![json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/publishDiagnostics",
                    "params": {
                        "uri": uri,
                        "diagnostics": []
                    }
                })]
            }
            "textDocument/codeAction" => {
                let uri = msg
                    .pointer("/params/textDocument/uri")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let request_range = msg
                    .pointer("/params/range")
                    .cloned()
                    .unwrap_or_else(|| {
                        json!({
                            "start": { "line": 0, "character": 0 },
                            "end": { "line": 0, "character": 0 }
                        })
                    });

                let doc = self.documents.get(uri);
                let doc_text = doc.map(|d| d.text.as_str());
                let doc_version = doc
                    .map(|d| json!(d.version))
                    .unwrap_or(Value::Null);

                let mut candidates: Vec<McsDropCandidate> = Vec::new();
                if let Some(ctx_diags) = msg
                    .pointer("/params/context/diagnostics")
                    .and_then(Value::as_array)
                {
                    for diag in ctx_diags {
                        candidates.extend(extract_mcs_candidates(diag));
                    }
                }

                if candidates.is_empty() {
                    if let Some(cached_diags) = self.diagnostics_cache.get(uri) {
                        for diag in cached_diags {
                            candidates.extend(extract_mcs_candidates(diag));
                        }
                    }
                }

                let is_preferred = candidates.len() == 1;
                let mut actions: Vec<Value> = Vec::with_capacity(candidates.len());

                for cand in &candidates {
                    let edit_range = resolve_candidate_range(cand, doc_text, &request_range);
                    actions.push(json!({
                        "title": cand.title,
                        "kind": "quickfix",
                        "isPreferred": is_preferred,
                        "diagnostics": [cand.source_diagnostic],
                        "edit": {
                            "documentChanges": [
                                {
                                    "textDocument": {
                                        "uri": uri,
                                        "version": doc_version
                                    },
                                    "edits": [
                                        {
                                            "range": edit_range,
                                            "newText": cand.new_text
                                        }
                                    ]
                                }
                            ]
                        }
                    }));
                }

                vec![json!({
                    "jsonrpc": "2.0",
                    "id": id.unwrap_or(Value::Null),
                    "result": actions
                })]
            }
            "shutdown" => {
                self.shutdown_requested = true;
                vec![json!({
                    "jsonrpc": "2.0",
                    "id": id.unwrap_or(Value::Null),
                    "result": Value::Null
                })]
            }
            "exit" => {
                self.exited = true;
                self.exit_code = if self.shutdown_requested { 0 } else { 1 };
                Vec::new()
            }
            _ => {
                if let Some(req_id) = id {
                    vec![json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "error": {
                            "code": -32601,
                            "message": format!("Method not found: {method}")
                        }
                    })]
                } else {
                    Vec::new()
                }
            }
        }
    }
}

/// Runs the synchronous LSP 3.17 stdio framing loop until `exit` or clean EOF.
///
/// Returns `Ok(session.exit_code)` (`0` when `shutdown` preceded `exit`, `1` otherwise).
pub fn run_lsp_loop<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    session: &mut LspSession,
) -> Result<i32, String> {
    while let Some(msg) = read_lsp_frame(reader)? {
        let outgoing = session.handle_message(&msg);
        for resp in outgoing {
            write_lsp_frame(writer, &resp)?;
        }
        if session.exited {
            break;
        }
    }
    Ok(session.exit_code)
}
