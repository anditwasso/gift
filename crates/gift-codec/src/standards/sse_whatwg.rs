// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! WHATWG HTML Living Standard Section 9.2 Server-Sent Events (SSE) streaming
//! parser and serializer (`event:`, `data:`, `id:`, `retry:`, `Last-Event-ID`).

use std::error::Error;
use std::fmt::{self, Write as _};

use crate::protocol_constants::BUF_CAP_64K;

const ERR_SSE_INJECTION: &str = "E-CODEC-SSE-INJECTION";
const ERR_SSE_LIMIT_EXCEEDED: &str = "E-CODEC-SSE-LIMIT-EXCEEDED";

/// Structured error returned by SSE serialization or header formatting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseError {
    pub code: &'static str,
    pub message: String,
}

impl SseError {
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for SseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl Error for SseError {}

/// A dispatched WHATWG Server-Sent Event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    pub event_type: String,
    pub data: String,
    pub id: Option<String>,
    pub retry_ms: Option<u64>,
}

/// Incremental WHATWG Server-Sent Events stream parser.
#[derive(Debug, Clone)]
pub struct SseParser {
    bom_checked: bool,
    pending_cr: bool,
    line_buf: String,
    data_buf: String,
    event_type_buf: String,
    last_event_id: Option<String>,
    retry_ms: Option<u64>,
    max_buffer_bytes: usize,
}

impl Default for SseParser {
    fn default() -> Self {
        Self::new(BUF_CAP_64K * 16)
    }
}

impl SseParser {
    /// Creates a new incremental [`SseParser`] with a bounded buffer cap.
    #[must_use]
    pub fn new(max_buffer_bytes: usize) -> Self {
        Self {
            bom_checked: false,
            pending_cr: false,
            line_buf: String::new(),
            data_buf: String::new(),
            event_type_buf: String::new(),
            last_event_id: None,
            retry_ms: None,
            max_buffer_bytes,
        }
    }

    /// Returns the parser's persisted `Last-Event-ID` buffer.
    #[must_use]
    pub fn last_event_id(&self) -> Option<&str> {
        self.last_event_id.as_deref()
    }

    /// Returns the most recently accepted `retry:` reconnection interval in milliseconds.
    #[must_use]
    pub const fn retry_ms(&self) -> Option<u64> {
        self.retry_ms
    }

    /// Feeds a UTF-8 SSE stream chunk and returns any events dispatched by blank lines.
    pub fn push_chunk(&mut self, mut chunk: &str) -> Result<Vec<SseEvent>, SseError> {
        if !self.bom_checked {
            self.bom_checked = true;
            if let Some(stripped) = chunk.strip_prefix('\u{FEFF}') {
                chunk = stripped;
            }
        }

        let mut dispatched = Vec::new();
        for ch in chunk.chars() {
            if self.pending_cr {
                self.pending_cr = false;
                if ch == '\n' {
                    continue;
                }
            }
            if ch == '\r' {
                self.pending_cr = true;
                self.process_current_line(&mut dispatched)?;
                continue;
            }
            if ch == '\n' {
                self.process_current_line(&mut dispatched)?;
                continue;
            }
            if self.line_buf.len().saturating_add(ch.len_utf8()) > self.max_buffer_bytes {
                return Err(SseError::new(
                    ERR_SSE_LIMIT_EXCEEDED,
                    "SSE line buffer exceeded max_buffer_bytes",
                ));
            }
            self.line_buf.push(ch);
        }
        Ok(dispatched)
    }

    fn process_current_line(&mut self, dispatched: &mut Vec<SseEvent>) -> Result<(), SseError> {
        let line = std::mem::take(&mut self.line_buf);
        if line.is_empty() {
            if let Some(event) = self.dispatch_event() {
                dispatched.push(event);
            }
            return Ok(());
        }
        if line.starts_with(':') {
            return Ok(());
        }

        let (field, value) = match line.split_once(':') {
            Some((name, raw_val)) => (name, raw_val.strip_prefix(' ').unwrap_or(raw_val)),
            None => (line.as_str(), ""),
        };

        match field {
            "event" => {
                self.event_type_buf.clear();
                self.event_type_buf.push_str(value);
            }
            "data" => {
                let needed = self
                    .data_buf
                    .len()
                    .saturating_add(value.len())
                    .saturating_add(1);
                if needed > self.max_buffer_bytes {
                    return Err(SseError::new(
                        ERR_SSE_LIMIT_EXCEEDED,
                        "SSE data buffer exceeded max_buffer_bytes",
                    ));
                }
                self.data_buf.push_str(value);
                self.data_buf.push('\n');
            }
            "id" => {
                if !value.contains('\0') {
                    self.last_event_id = Some(value.to_string());
                }
            }
            "retry" => {
                if !value.is_empty()
                    && value.bytes().all(|b| b.is_ascii_digit())
                    && let Ok(ms) = value.parse::<u64>()
                {
                    self.retry_ms = Some(ms);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn dispatch_event(&mut self) -> Option<SseEvent> {
        if self.data_buf.is_empty() {
            self.event_type_buf.clear();
            return None;
        }
        if self.data_buf.ends_with('\n') {
            self.data_buf.pop();
        }
        let data = std::mem::take(&mut self.data_buf);
        let event_type = if self.event_type_buf.is_empty() {
            "message".to_string()
        } else {
            std::mem::take(&mut self.event_type_buf)
        };
        self.event_type_buf.clear();
        Some(SseEvent {
            event_type,
            data,
            id: self.last_event_id.clone(),
            retry_ms: self.retry_ms,
        })
    }
}

/// Parses a complete WHATWG Server-Sent Events stream into dispatched [`SseEvent`]s.
pub fn parse_sse_stream(input: &str) -> Result<Vec<SseEvent>, SseError> {
    let mut parser = SseParser::default();
    parser.push_chunk(input)
}

/// Validates and formats a `Last-Event-ID` HTTP request header value.
pub fn format_last_event_id_header(id: &str) -> Result<String, SseError> {
    if id.bytes().any(|b| matches!(b, b'\r' | b'\n' | 0)) {
        return Err(SseError::new(
            ERR_SSE_INJECTION,
            "Last-Event-ID cannot contain CR, LF, or NUL",
        ));
    }
    Ok(format!("Last-Event-ID: {id}\r\n"))
}

/// Serializes an [`SseEvent`] into canonical WHATWG SSE wire format ending in `\n\n`.
pub fn serialize_sse_event(event: &SseEvent) -> Result<String, SseError> {
    if event.event_type.contains(['\r', '\n', '\0']) {
        return Err(SseError::new(
            ERR_SSE_INJECTION,
            "SSE event_type cannot contain CR, LF, or NUL",
        ));
    }
    if let Some(ref id) = event.id
        && id.contains(['\r', '\n', '\0'])
    {
        return Err(SseError::new(
            ERR_SSE_INJECTION,
            "SSE event id cannot contain CR, LF, or NUL",
        ));
    }

    let mut out = String::new();
    if !event.event_type.is_empty() && event.event_type != "message" {
        let _ = writeln!(out, "event: {}", event.event_type);
    }
    if let Some(ref id) = event.id {
        let _ = writeln!(out, "id: {id}");
    }
    if let Some(retry) = event.retry_ms {
        let _ = writeln!(out, "retry: {retry}");
    }
    if event.data.contains('\r') {
        return Err(SseError::new(
            ERR_SSE_INJECTION,
            "SSE data cannot contain bare CR; normalize line breaks to LF",
        ));
    }
    if event.data.is_empty() {
        out.push_str("data:\n");
    } else {
        for line in event.data.split('\n') {
            if line.is_empty() {
                out.push_str("data:\n");
            } else {
                let _ = writeln!(out, "data: {line}");
            }
        }
    }
    out.push('\n');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_whatwg_sse_with_bom_crlf_multiline_data_and_last_event_id() {
        let stream = "\u{FEFF}: keepalive comment\r\n\
            event: update\r\n\
            id: evt-42\r\n\
            retry: 1500\r\n\
            data: line one\r\n\
            data:  leading space kept\r\n\
            \r\n\
            id: bad\0ignored\n\
            data: second\n\
            \n";
        let events = parse_sse_stream(stream).expect("parse stream");
        assert_eq!(events.len(), 2);
        assert_eq!(
            events.first(),
            Some(&SseEvent {
                event_type: "update".to_string(),
                data: "line one\n leading space kept".to_string(),
                id: Some("evt-42".to_string()),
                retry_ms: Some(1500),
            })
        );
        assert_eq!(
            events.get(1),
            Some(&SseEvent {
                event_type: "message".to_string(),
                data: "second".to_string(),
                id: Some("evt-42".to_string()),
                retry_ms: Some(1500),
            })
        );
    }

    #[test]
    fn streaming_chunk_split_across_crlf_and_roundtrip_serialize() {
        let mut parser = SseParser::default();
        assert_eq!(parser.push_chunk("id: 9\r").expect("chunk 1"), vec![]);
        let evts = parser.push_chunk("\ndata: hello\r\n\r\n").expect("chunk 2");
        assert_eq!(evts.len(), 1);
        assert_eq!(parser.last_event_id(), Some("9"));
        assert_eq!(
            format_last_event_id_header("9").expect("header"),
            "Last-Event-ID: 9\r\n"
        );

        let serialized = serialize_sse_event(&evts[0]).expect("serialize");
        let reparsed = parse_sse_stream(&serialized).expect("reparse");
        assert_eq!(reparsed, evts);
    }

    #[test]
    fn rejects_crlf_injection_on_serialize() {
        let bad = SseEvent {
            event_type: "ping\ndata: spoof".to_string(),
            data: "ok".to_string(),
            id: None,
            retry_ms: None,
        };
        assert_eq!(
            serialize_sse_event(&bad).unwrap_err().code,
            ERR_SSE_INJECTION
        );
    }
}
