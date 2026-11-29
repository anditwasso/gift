//! @spec(SPEC-M6)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Microsoft Debug Adapter Protocol (DAP 1.68) message types and hardened
//! `Content-Length` stdio framing with strict header and payload bounds.

use std::io::{self, BufRead, Read, Write};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Maximum allowed byte length of a single DAP header line (`8 KiB`).
pub const MAX_DAP_HEADER_LINE_BYTES: usize = 8 * 1024;

/// Maximum allowed number of header lines before the blank separator line.
pub const MAX_DAP_HEADER_COUNT: usize = 32;

/// Maximum allowed DAP JSON payload size in bytes (`16 MiB`).
pub const MAX_DAP_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// Configurable bounds enforced by [`read_dap_frame_with_limits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DapFrameLimits {
    pub max_header_line_bytes: usize,
    pub max_header_count: usize,
    pub max_message_bytes: usize,
}

impl Default for DapFrameLimits {
    fn default() -> Self {
        Self {
            max_header_line_bytes: MAX_DAP_HEADER_LINE_BYTES,
            max_header_count: MAX_DAP_HEADER_COUNT,
            max_message_bytes: MAX_DAP_MESSAGE_BYTES,
        }
    }
}

/// DAP 1.68 incoming request envelope (`type = "request"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DapRequest {
    pub seq: u64,
    #[serde(rename = "type")]
    pub msg_type: String,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<Value>,
}

/// DAP 1.68 outgoing response envelope (`type = "response"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DapResponse {
    pub seq: u64,
    #[serde(rename = "type")]
    pub msg_type: String,
    pub request_seq: u64,
    pub success: bool,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Value>,
}

impl DapResponse {
    /// Builds a successful DAP 1.68 response envelope.
    #[must_use]
    pub fn ok(seq: u64, request_seq: u64, command: impl Into<String>, body: Option<Value>) -> Self {
        Self {
            seq,
            msg_type: String::from("response"),
            request_seq,
            success: true,
            command: command.into(),
            message: None,
            body,
        }
    }

    /// Builds a failed DAP 1.68 response envelope with a human-readable error message.
    #[must_use]
    pub fn err(
        seq: u64,
        request_seq: u64,
        command: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            seq,
            msg_type: String::from("response"),
            request_seq,
            success: false,
            command: command.into(),
            message: Some(message.into()),
            body: None,
        }
    }
}

/// DAP 1.68 outgoing asynchronous event envelope (`type = "event"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DapEvent {
    pub seq: u64,
    #[serde(rename = "type")]
    pub msg_type: String,
    pub event: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Value>,
}

impl DapEvent {
    /// Builds a DAP 1.68 event envelope.
    #[must_use]
    pub fn new(seq: u64, event: impl Into<String>, body: Option<Value>) -> Self {
        Self {
            seq,
            msg_type: String::from("event"),
            event: event.into(),
            body,
        }
    }
}

/// Tagged union of all DAP 1.68 protocol messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DapMessage {
    Request(DapRequest),
    Response(DapResponse),
    Event(DapEvent),
}

/// Reads a single `Content-Length: N\r\n\r\n<payload>` DAP frame under default limits.
///
/// Returns `Ok(None)` on clean EOF before any header bytes are received.
///
/// # Errors
/// Returns `io::Error` on truncated EOF, malformed headers, oversized header/body,
/// or invalid UTF-8.
pub fn read_dap_frame<R: BufRead>(reader: &mut R) -> io::Result<Option<String>> {
    read_dap_frame_with_limits(reader, DapFrameLimits::default())
}

/// Reads a single `Content-Length: N\r\n\r\n<payload>` DAP frame under explicit [`DapFrameLimits`].
///
/// Returns `Ok(None)` on clean EOF before any header bytes are received.
///
/// # Errors
/// Returns `io::Error` on truncated EOF, malformed headers, oversized header/body,
/// or invalid UTF-8.
pub fn read_dap_frame_with_limits<R: BufRead>(
    reader: &mut R,
    limits: DapFrameLimits,
) -> io::Result<Option<String>> {
    let mut content_length: Option<usize> = None;
    let mut saw_any_header = false;
    let mut header_count: usize = 0;
    let mut line_buf: Vec<u8> = Vec::new();

    loop {
        line_buf.clear();
        let bytes_read = (&mut *reader)
            .take((limits.max_header_line_bytes.saturating_add(1)) as u64)
            .read_until(b'\n', &mut line_buf)?;
        if bytes_read == 0 {
            if !saw_any_header {
                return Ok(None);
            }
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "unexpected EOF while reading DAP headers",
            ));
        }
        if bytes_read > limits.max_header_line_bytes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "DAP header line exceeds max_header_line_bytes",
            ));
        }

        let line = std::str::from_utf8(&line_buf).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidData, "DAP header is not valid UTF-8")
        })?;
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            if saw_any_header {
                break;
            }
            header_count = header_count.saturating_add(1);
            if header_count > limits.max_header_count {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "DAP header count exceeds max_header_count",
                ));
            }
            continue;
        }

        header_count = header_count.saturating_add(1);
        if header_count > limits.max_header_count {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "DAP header count exceeds max_header_count",
            ));
        }

        saw_any_header = true;
        if let Some((name, value)) = trimmed.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
        {
            let parsed_len = value.trim().parse::<usize>().map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid DAP Content-Length header",
                )
            })?;
            if parsed_len > limits.max_message_bytes {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "DAP message exceeds max_message_bytes",
                ));
            }
            content_length = Some(parsed_len);
        }
    }

    let len = content_length.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "missing DAP Content-Length header",
        )
    })?;

    let mut body = vec![0u8; len];
    reader.read_exact(&mut body)?;
    String::from_utf8(body)
        .map(Some)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "DAP payload is not valid UTF-8"))
}

/// Writes a single `Content-Length: N\r\n\r\n<payload>` DAP frame to `writer`.
///
/// # Errors
/// Returns `io::Error` if writing to `writer` fails.
pub fn write_dap_frame<W: Write>(writer: &mut W, json_payload: &str) -> io::Result<()> {
    let bytes = json_payload.as_bytes();
    write!(writer, "Content-Length: {}\r\n\r\n", bytes.len())?;
    writer.write_all(bytes)?;
    Ok(())
}
