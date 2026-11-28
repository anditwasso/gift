// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M5)
//! JSON-RPC 2.0 `Content-Length` stdio transport, parameter extractors,
//! diagnostic/response serializers, and P-1 stdio JSON-RPC handler.

use std::io::{self, BufRead, Read, Write};
use std::sync::{Mutex, OnceLock};

use lsp_types::{Diagnostic, DiagnosticSeverity, NumberOrString, PublishDiagnosticsParams};

use super::diagnostics::{is_scan_ident_continue, is_scan_ident_start};
use super::navigation::compute_hover_from_db;
use super::*;

const ERR_P1_CHECK: &str = "E-P1-CHECK";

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

fn p1_lsp_db() -> &'static Mutex<IncrementalLspDb> {
    static P1_DB: OnceLock<Mutex<IncrementalLspDb>> = OnceLock::new();
    P1_DB.get_or_init(|| Mutex::new(IncrementalLspDb::new()))
}

pub(super) fn extract_text_document_uri(params: Option<&Value>) -> Option<String> {
    params?
        .get("textDocument")?
        .get("uri")?
        .as_str()
        .map(str::to_string)
}

pub(super) fn extract_did_open(params: Option<&Value>) -> Option<(String, String)> {
    let td = params?.get("textDocument")?;
    let uri = td.get("uri")?.as_str()?.to_string();
    let text = td.get("text")?.as_str()?.to_string();
    Some((uri, text))
}

pub(super) fn extract_did_change_events(params: Option<&Value>) -> Option<(String, Vec<Value>)> {
    let uri = extract_text_document_uri(params)?;
    let changes = params?.get("contentChanges")?.as_array()?;
    if changes.is_empty() {
        return None;
    }
    Some((uri, changes.clone()))
}

pub(super) fn extract_text_document_position(
    params: Option<&Value>,
) -> Option<(String, usize, usize)> {
    let uri = extract_text_document_uri(params)?;
    let pos = params?.get("position")?;
    let line = usize::try_from(pos.get("line")?.as_u64()?).ok()?;
    let character = usize::try_from(pos.get("character")?.as_u64()?).ok()?;
    Some((uri, line, character))
}

pub(super) fn format_result<T: Serialize>(id: Option<&Value>, result: &T) -> String {
    let env = JsonRpcResponse {
        jsonrpc: "2.0",
        id: id.unwrap_or(&Value::Null),
        result,
    };
    serde_json::to_string(&env)
        .unwrap_or_else(|_| r#"{"jsonrpc":"2.0","id":null,"result":null}"#.to_string())
}

pub(super) fn format_error_response(id: Option<&Value>, code: i64, message: &str) -> String {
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
        let end_byte = if let Some(&b) = bytes.get(start_byte) {
            if is_scan_ident_start(b) {
                let mut e = start_byte + 1;
                while bytes.get(e).is_some_and(|&c| is_scan_ident_continue(c)) {
                    e += 1;
                }
                e
            } else if b.is_ascii_digit() {
                let mut e = start_byte + 1;
                while bytes
                    .get(e)
                    .is_some_and(|&c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.')
                {
                    e += 1;
                }
                e
            } else if b == b'@' {
                let mut e = start_byte + 1;
                while bytes.get(e).is_some_and(|&c| is_scan_ident_continue(c)) {
                    e += 1;
                }
                e
            } else if b == b'\x22' {
                let mut e = start_byte + 1;
                while let Some(&c) = bytes.get(e) {
                    if c == b'\\' {
                        e = (e + 2).min(bytes.len());
                        continue;
                    }
                    if c == b'\x22' {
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

pub(super) fn format_publish_diagnostics(
    uri: &str,
    source: Option<&str>,
    diags: &[LspDiagnostic],
) -> String {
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
        Ok(quoted) if quoted.len() >= 2 => {
            quoted.get(1..quoted.len() - 1).unwrap_or("").to_string()
        }
        _ => String::new(),
    }
}

// ============================================================================
// P-1 Zero-Dependency JSON-RPC 2.0 Stdio LSP Loop (E-03 / ADR-072 / ADR-073)
// ============================================================================

pub(super) fn p1_escape_json(input: &str) -> String {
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
    while bytes.get(idx).is_some_and(u8::is_ascii_whitespace) {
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
    while let Some(&b) = bytes.get(i) {
        match b {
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
            while let Some(&b) = bytes.get(i) {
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
            while bytes
                .get(i)
                .is_some_and(|&b| !b.is_ascii_whitespace() && !matches!(b, b',' | b'}' | b']'))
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

pub(super) fn p1_module_name_from_uri(uri: &str) -> String {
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

    (0, 0, ERR_P1_CHECK.to_string(), raw.trim().to_string())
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
