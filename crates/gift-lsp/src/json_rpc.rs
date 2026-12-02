// SPDX-License-Identifier: MPL-2.0
//! Zero-dependency JSON parser/serializer and JSON-RPC 2.0 `Content-Length` framing,
//! with optional typed `serde_json` + `lsp-types` helpers under the `industrial-lsp` feature.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, BufRead, Write};

const MAX_JSON_DEPTH: usize = 128;

/// Compact zero-dependency JSON value representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonVal {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Array(Vec<JsonVal>),
    Object(BTreeMap<String, JsonVal>),
}

impl JsonVal {
    /// Returns the inner string slice if this value is [`JsonVal::Str`].
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// Returns the inner 64-bit integer if this value is [`JsonVal::Int`].
    #[must_use]
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(*n),
            _ => None,
        }
    }

    /// Returns the inner boolean if this value is [`JsonVal::Bool`].
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Returns the inner element slice if this value is [`JsonVal::Array`].
    #[must_use]
    pub fn as_array(&self) -> Option<&[JsonVal]> {
        match self {
            Self::Array(v) => Some(v.as_slice()),
            _ => None,
        }
    }

    /// Returns the inner key-value map if this value is [`JsonVal::Object`].
    #[must_use]
    pub fn as_object(&self) -> Option<&BTreeMap<String, JsonVal>> {
        match self {
            Self::Object(m) => Some(m),
            _ => None,
        }
    }

    /// Looks up `key` if this value is [`JsonVal::Object`], returning `None` otherwise.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&JsonVal> {
        self.as_object().and_then(|m| m.get(key))
    }

    /// Serializes this value into canonical compact JSON text.
    #[must_use]
    pub fn to_json_string(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }

    fn write_json(&self, out: &mut String) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Self::Int(n) => {
                let _ = write!(out, "{n}");
            }
            Self::Str(s) => write_escaped_str(out, s),
            Self::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_json(out);
                }
                out.push(']');
            }
            Self::Object(map) => {
                out.push('{');
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_escaped_str(out, k);
                    out.push(':');
                    v.write_json(out);
                }
                out.push('}');
            }
        }
    }
}

fn write_escaped_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Parses a JSON string into a [`JsonVal`].
///
/// # Errors
///
/// Returns an error string if `input` exceeds the maximum nesting depth, terminates
/// unexpectedly, contains invalid JSON syntax, literals, numbers, string escapes, or UTF-8,
/// or has trailing non-whitespace characters.
pub fn parse_json(input: &str) -> Result<JsonVal, String> {
    let mut parser = JsonParser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    let val = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(format!("trailing characters at byte {}", parser.pos));
    }
    Ok(val)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while self
            .peek()
            .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
        {
            self.pos += 1;
        }
    }

    fn eat_digits(&mut self) -> usize {
        let start = self.pos;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.pos += 1;
        }
        self.pos - start
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonVal, String> {
        if depth > MAX_JSON_DEPTH {
            return Err("JSON nesting depth exceeded".to_string());
        }
        self.skip_ws();
        match self
            .peek()
            .ok_or_else(|| "unexpected end of JSON input".to_string())?
        {
            b'n' => self.parse_literal(b"null", JsonVal::Null),
            b't' => self.parse_literal(b"true", JsonVal::Bool(true)),
            b'f' => self.parse_literal(b"false", JsonVal::Bool(false)),
            b'"' => self.parse_string().map(JsonVal::Str),
            b'[' => self.parse_array(depth + 1),
            b'{' => self.parse_object(depth + 1),
            b'-' | b'0'..=b'9' => self.parse_number(),
            other => Err(format!(
                "unexpected byte '{}' at offset {}",
                other as char, self.pos
            )),
        }
    }

    fn parse_literal(&mut self, expected: &[u8], val: JsonVal) -> Result<JsonVal, String> {
        if self.bytes.get(self.pos..self.pos + expected.len()) == Some(expected) {
            self.pos += expected.len();
            Ok(val)
        } else {
            Err(format!("invalid literal at byte {}", self.pos))
        }
    }

    fn parse_number(&mut self) -> Result<JsonVal, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.pos += 1;
                self.eat_digits();
            }
            _ => return Err(format!("invalid number at byte {start}")),
        }
        let int_end = self.pos;
        let mut is_float = false;
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            if self.eat_digits() == 0 {
                return Err(format!("invalid fractional number at byte {start}"));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if self.eat_digits() == 0 {
                return Err(format!("invalid exponent at byte {start}"));
            }
        }
        if self.pos == digits_start {
            return Err(format!("empty number at byte {start}"));
        }

        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| format!("invalid UTF-8 in number at byte {start}"))?;
        if !is_float {
            slice
                .parse::<i64>()
                .map(JsonVal::Int)
                .map_err(|_| format!("integer out of range at byte {start}"))
        } else {
            let int_slice = std::str::from_utf8(&self.bytes[start..int_end])
                .map_err(|_| format!("invalid UTF-8 in number at byte {start}"))?;
            slice
                .parse::<f64>()
                .ok()
                .filter(|f| f.is_finite())
                .map(|f| f as i64)
                .or_else(|| int_slice.parse::<i64>().ok())
                .map(JsonVal::Int)
                .ok_or_else(|| format!("number out of range at byte {start}"))
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err(format!("expected '\"' at byte {}", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let esc = *self
                        .bytes
                        .get(self.pos)
                        .ok_or_else(|| "unterminated string escape".to_string())?;
                    self.pos += 1;
                    out.push(match esc {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{08}',
                        b'f' => '\u{0C}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => self.parse_unicode_escape()?,
                        other => return Err(format!("invalid escape '\\{}'", other as char)),
                    });
                }
                b if b < 0x20 => {
                    return Err(format!("unescaped control byte at offset {}", self.pos));
                }
                _ => {
                    let tail = std::str::from_utf8(&self.bytes[self.pos..])
                        .map_err(|_| format!("invalid UTF-8 in string at byte {}", self.pos))?;
                    let ch = tail
                        .chars()
                        .next()
                        .ok_or_else(|| "unexpected end of string".to_string())?;
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
        Err("unterminated JSON string".to_string())
    }

    fn parse_unicode_escape(&mut self) -> Result<char, String> {
        let code = self.parse_hex4()?;
        if (0xD800..=0xDBFF).contains(&code) {
            if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                return Err("unpaired high surrogate in JSON string".to_string());
            }
            self.pos += 2;
            let low = self.parse_hex4()?;
            if !(0xDC00..=0xDFFF).contains(&low) {
                return Err("invalid low surrogate in JSON string".to_string());
            }
            let combined = 0x10000 + ((u32::from(code) - 0xD800) << 10) + (u32::from(low) - 0xDC00);
            char::from_u32(combined).ok_or_else(|| "invalid Unicode scalar".to_string())
        } else {
            char::from_u32(u32::from(code)).ok_or_else(|| "invalid Unicode escape".to_string())
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        let slice = self
            .bytes
            .get(self.pos..self.pos + 4)
            .ok_or_else(|| "truncated \\uXXXX escape".to_string())?;
        let text = std::str::from_utf8(slice).map_err(|_| "invalid \\uXXXX escape".to_string())?;
        let val =
            u16::from_str_radix(text, 16).map_err(|_| format!("invalid hex escape '\\u{text}'"))?;
        self.pos += 4;
        Ok(val)
    }

    fn parse_delimited(
        &mut self,
        close: u8,
        mut step: impl FnMut(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.pos += 1;
        self.skip_ws();
        if self.peek() == Some(close) {
            self.pos += 1;
            return Ok(());
        }
        loop {
            step(self)?;
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b) if b == close => {
                    self.pos += 1;
                    return Ok(());
                }
                _ => {
                    return Err(format!(
                        "expected ',' or '{}' at byte {}",
                        close as char, self.pos
                    ));
                }
            }
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonVal, String> {
        let mut items = Vec::new();
        self.parse_delimited(b']', |p| {
            items.push(p.parse_value(depth)?);
            Ok(())
        })?;
        Ok(JsonVal::Array(items))
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonVal, String> {
        let mut map = BTreeMap::new();
        self.parse_delimited(b'}', |p| {
            p.skip_ws();
            let key = p.parse_string()?;
            p.skip_ws();
            if p.peek() != Some(b':') {
                return Err(format!("expected ':' at byte {}", p.pos));
            }
            p.pos += 1;
            map.insert(key, p.parse_value(depth)?);
            Ok(())
        })?;
        Ok(JsonVal::Object(map))
    }
}

/// Reads a single JSON-RPC 2.0 `Content-Length` framed payload (`Ok(None)` on clean EOF).
///
/// # Errors
///
/// Returns an [`io::Error`] if reading from `reader` fails, EOF occurs mid-header or mid-body,
/// the `Content-Length` header is missing or malformed, or the payload is not valid UTF-8.
pub fn read_lsp_frame<R: BufRead>(reader: &mut R) -> io::Result<Option<String>> {
    let (mut content_length, mut line, mut saw_any_header) = (None, String::new(), false);
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return if !saw_any_header {
                Ok(None)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "EOF while reading LSP headers",
                ))
            };
        }
        saw_any_header = true;
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            content_length = Some(value.trim().parse::<usize>().map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "invalid Content-Length value")
            })?);
        }
    }
    let len = content_length.ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "missing Content-Length header")
    })?;
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    String::from_utf8(buf)
        .map(Some)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid UTF-8 in LSP frame"))
}

/// Writes a single JSON-RPC 2.0 `Content-Length` framed payload and flushes the stream.
///
/// # Errors
///
/// Returns an [`io::Error`] if writing the header or payload or flushing `writer` fails.
pub fn write_lsp_frame<W: Write>(writer: &mut W, payload: &str) -> io::Result<()> {
    write!(
        writer,
        "Content-Length: {}\r\n\r\n{}",
        payload.len(),
        payload
    )?;
    writer.flush()
}

fn rpc_obj<const N: usize>(entries: [(&str, JsonVal); N]) -> JsonVal {
    JsonVal::Object(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

/// Builds a JSON-RPC 2.0 success response object.
#[must_use]
pub fn json_rpc_result(id: JsonVal, result: JsonVal) -> JsonVal {
    rpc_obj([
        ("jsonrpc", JsonVal::Str("2.0".into())),
        ("id", id),
        ("result", result),
    ])
}

/// Builds a JSON-RPC 2.0 error response object.
#[must_use]
pub fn json_rpc_error(id: JsonVal, code: i64, message: impl Into<String>) -> JsonVal {
    let err = rpc_obj([
        ("code", JsonVal::Int(code)),
        ("message", JsonVal::Str(message.into())),
    ]);
    rpc_obj([
        ("jsonrpc", JsonVal::Str("2.0".into())),
        ("id", id),
        ("error", err),
    ])
}

/// Builds a JSON-RPC 2.0 notification object.
#[must_use]
pub fn json_rpc_notification(method: impl Into<String>, params: JsonVal) -> JsonVal {
    rpc_obj([
        ("jsonrpc", JsonVal::Str("2.0".into())),
        ("method", JsonVal::Str(method.into())),
        ("params", params),
    ])
}

/// Constructs a typed `lsp_types::InitializeResult` with full LSP 3.17 IDE capabilities
/// and serializes it to JSON via `serde_json`.
///
/// # Errors
///
/// Returns an error string if `serde_json` fails to serialize the initialize result.
#[cfg(feature = "industrial-lsp")]
pub fn build_initialize_result_json(
    server_name: &str,
    server_version: &str,
) -> Result<String, String> {
    use lsp_types::{
        CodeActionKind, CodeActionOptions, CodeActionProviderCapability, CompletionOptions,
        HoverProviderCapability, InitializeResult, OneOf, RenameOptions, SemanticTokensFullOptions,
        SemanticTokensOptions, SemanticTokensServerCapabilities, ServerCapabilities, ServerInfo,
        SignatureHelpOptions, TextDocumentSyncCapability, TextDocumentSyncKind,
        WorkDoneProgressOptions,
    };

    let result = InitializeResult {
        capabilities: ServerCapabilities {
            text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
            hover_provider: Some(HoverProviderCapability::Simple(true)),
            definition_provider: Some(OneOf::Left(true)),
            document_symbol_provider: Some(OneOf::Left(true)),
            signature_help_provider: Some(SignatureHelpOptions {
                trigger_characters: Some(vec!["(".to_string(), ",".to_string()]),
                retrigger_characters: Some(vec![",".to_string()]),
                work_done_progress_options: WorkDoneProgressOptions::default(),
            }),
            inlay_hint_provider: Some(OneOf::Left(true)),
            document_formatting_provider: Some(OneOf::Left(true)),
            completion_provider: Some(CompletionOptions {
                trigger_characters: Some(vec![".".to_string()]),
                ..CompletionOptions::default()
            }),
            references_provider: Some(OneOf::Left(true)),
            rename_provider: Some(OneOf::Right(RenameOptions {
                prepare_provider: Some(true),
                work_done_progress_options: WorkDoneProgressOptions::default(),
            })),
            code_action_provider: Some(CodeActionProviderCapability::Options(CodeActionOptions {
                code_action_kinds: Some(vec![
                    CodeActionKind::QUICKFIX,
                    CodeActionKind::REFACTOR_REWRITE,
                    CodeActionKind::SOURCE_FIX_ALL,
                ]),
                ..CodeActionOptions::default()
            })),
            semantic_tokens_provider: Some(
                SemanticTokensServerCapabilities::SemanticTokensOptions(SemanticTokensOptions {
                    legend: crate::ide_features::semantic_tokens_legend(),
                    full: Some(SemanticTokensFullOptions::Bool(true)),
                    range: Some(false),
                    ..SemanticTokensOptions::default()
                }),
            ),
            ..ServerCapabilities::default()
        },
        server_info: Some(ServerInfo {
            name: server_name.to_string(),
            version: Some(server_version.to_string()),
        }),
    };
    serde_json::to_string(&result).map_err(|err| err.to_string())
}

/// Parses a JSON-RPC payload into a `serde_json::Value`.
///
/// # Errors
///
/// Returns an error string if `payload` is not valid JSON.
#[cfg(feature = "industrial-lsp")]
pub fn parse_jsonrpc_value(payload: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(payload).map_err(|err| err.to_string())
}

/// Constructs a typed `lsp_types::Diagnostic` and serializes it to JSON via `serde_json`.
///
/// # Errors
///
/// Returns an error string if `serde_json` fails to serialize the diagnostic.
#[cfg(feature = "industrial-lsp")]
pub fn encode_lsp_diagnostic_json(
    line: u32,
    col: u32,
    message: &str,
    code: &str,
) -> Result<String, String> {
    encode_lsp_diagnostic_range_json(line, col, line, col, 1, message, code)
}

/// Constructs a typed `lsp_types::Diagnostic` with full UTF-16 range and severity (`1..=4`)
/// and serializes it to JSON via `serde_json`.
///
/// # Errors
///
/// Returns an error string if `serde_json` fails to serialize the diagnostic.
#[cfg(feature = "industrial-lsp")]
pub fn encode_lsp_diagnostic_range_json(
    start_line: u32,
    start_col_utf16: u32,
    end_line: u32,
    end_col_utf16: u32,
    severity: u8,
    message: &str,
    code: &str,
) -> Result<String, String> {
    use lsp_types::{Diagnostic, DiagnosticSeverity, NumberOrString, Position, Range};

    let sev = match severity {
        1 => DiagnosticSeverity::ERROR,
        2 => DiagnosticSeverity::WARNING,
        3 => DiagnosticSeverity::INFORMATION,
        _ => DiagnosticSeverity::HINT,
    };
    let diagnostic = Diagnostic {
        range: Range::new(
            Position::new(start_line, start_col_utf16),
            Position::new(end_line, end_col_utf16),
        ),
        severity: Some(sev),
        code: Some(NumberOrString::String(code.to_string())),
        source: Some("gift-lsp".to_string()),
        message: message.to_string(),
        ..Diagnostic::default()
    };
    serde_json::to_string(&diagnostic).map_err(|err| err.to_string())
}

#[cfg(test)]
#[path = "json_rpc_tests.rs"]
mod tests;
