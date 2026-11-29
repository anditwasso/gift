// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-RULEBOOK-01, SPEC-M5)
#![forbid(unsafe_code)]

//! Canonical exit codes and JSON output envelope for `giftc` subcommands.
//!
//! Aligns with `CLI_REFERENCE.md` §1.3:
//! - `0` (`GiftExitCode::Ok`): command succeeded, checks/proofs/health passed.
//! - `1` (`GiftExitCode::Failure`): domain/compile/verify/health/SSOT failure.
//! - `2` (`GiftExitCode::UsageOrIo`): CLI usage error or stdout/IO failure.

use std::process::ExitCode;

use serde::{Deserialize, Serialize};

/// Canonical schema identifier for `GiftCliJsonEnvelope`.
pub const CLI_ENVELOPE_SCHEMA: &str = "gift.cli.envelope.v1";

/// Standardized `giftc` process exit codes matching `CLI_REFERENCE.md` §1.3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum GiftExitCode {
    /// Command succeeded (`0`).
    Ok = 0,
    /// Domain, verification, health, SSOT, or runtime failure (`1`).
    Failure = 1,
    /// CLI usage/argument error or I/O failure (`2`).
    UsageOrIo = 2,
}

impl GiftExitCode {
    /// Converts this typed exit code into a `std::process::ExitCode`.
    pub fn to_exit_code(self) -> ExitCode {
        match self {
            Self::Ok => ExitCode::SUCCESS,
            Self::Failure => ExitCode::from(1),
            Self::UsageOrIo => ExitCode::from(2),
        }
    }

    /// Returns the numeric `i32` representation (`0`, `1`, or `2`).
    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

impl From<GiftExitCode> for ExitCode {
    fn from(code: GiftExitCode) -> Self {
        code.to_exit_code()
    }
}

/// Structured source location span attached to CLI diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticSpan {
    pub file_id: String,
    pub byte_start: usize,
    pub byte_end: usize,
    pub line: usize,
    pub col: usize,
}

impl DiagnosticSpan {
    /// Creates a `DiagnosticSpan` with explicit file identifier, byte range, and 1-based `(line, col)`.
    pub fn new(
        file_id: impl Into<String>,
        byte_start: usize,
        byte_end: usize,
        line: usize,
        col: usize,
    ) -> Self {
        let end = byte_end.max(byte_start);
        Self {
            file_id: file_id.into(),
            byte_start,
            byte_end: end,
            line: line.max(1),
            col: col.max(1),
        }
    }

    /// Computes a `DiagnosticSpan` from half-open byte offsets `[byte_start, byte_end)` in `source`,
    /// deriving exact 1-based `(line, col)` coordinates.
    pub fn from_byte_range(
        file_id: impl Into<String>,
        source: &str,
        byte_start: usize,
        byte_end: usize,
    ) -> Self {
        let start = byte_start.min(source.len());
        let end = byte_end.min(source.len()).max(start);
        let mut line: usize = 1;
        let mut col: usize = 1;
        for (idx, ch) in source.char_indices() {
            if idx >= start {
                break;
            }
            if ch == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        Self {
            file_id: file_id.into(),
            byte_start: start,
            byte_end: end,
            line,
            col,
        }
    }
}

/// Structured diagnostic entry embedded inside `GiftCliJsonEnvelope`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliDiagnosticEntry {
    pub code: String,
    pub severity: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<DiagnosticSpan>,
}

impl CliDiagnosticEntry {
    /// Creates a new diagnostic entry with explicit code, severity, and message.
    pub fn new(
        code: impl Into<String>,
        severity: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            severity: severity.into(),
            message: message.into(),
            span: None,
        }
    }

    /// Attaches a structured source span to this diagnostic entry.
    pub fn with_span(mut self, span: DiagnosticSpan) -> Self {
        self.span = Some(span);
        self
    }
}

/// Canonical JSON output envelope shared by `giftc --json` commands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftCliJsonEnvelope<T: Serialize> {
    pub schema: String,
    pub ok: bool,
    pub command: String,
    pub data: T,
    pub diagnostics: Vec<CliDiagnosticEntry>,
}

impl<T: Serialize> GiftCliJsonEnvelope<T> {
    /// Constructs a successful JSON envelope with an empty diagnostics list.
    pub fn ok_json(command: impl Into<String>, data: T) -> Self {
        Self {
            schema: CLI_ENVELOPE_SCHEMA.to_string(),
            ok: true,
            command: command.into(),
            data,
            diagnostics: Vec::new(),
        }
    }

    /// Constructs a failing JSON envelope carrying structured diagnostics.
    pub fn err_json(
        command: impl Into<String>,
        data: T,
        diagnostics: Vec<CliDiagnosticEntry>,
    ) -> Self {
        Self {
            schema: CLI_ENVELOPE_SCHEMA.to_string(),
            ok: false,
            command: command.into(),
            data,
            diagnostics,
        }
    }

    /// Serializes the envelope into compact canonical JSON.
    pub fn to_canonical_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// Serializes the envelope into human-readable pretty JSON.
    pub fn to_pretty_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    struct SamplePayload {
        items: usize,
        status: String,
    }

    #[test]
    fn exit_code_numeric_and_process_values_match_spec() {
        assert_eq!(GiftExitCode::Ok.as_i32(), 0);
        assert_eq!(GiftExitCode::Failure.as_i32(), 1);
        assert_eq!(GiftExitCode::UsageOrIo.as_i32(), 2);

        assert_eq!(GiftExitCode::Ok.to_exit_code(), ExitCode::SUCCESS);
        assert_eq!(GiftExitCode::Failure.to_exit_code(), ExitCode::from(1));
        assert_eq!(GiftExitCode::Failure.to_exit_code(), ExitCode::FAILURE);
        assert_eq!(GiftExitCode::UsageOrIo.to_exit_code(), ExitCode::from(2));

        assert_eq!(ExitCode::from(GiftExitCode::Ok), ExitCode::SUCCESS);
        assert_eq!(ExitCode::from(GiftExitCode::Failure), ExitCode::from(1));
        assert_eq!(ExitCode::from(GiftExitCode::UsageOrIo), ExitCode::from(2));
    }

    #[test]
    fn ok_json_envelope_serializes_canonically() {
        let payload = SamplePayload {
            items: 7,
            status: "healthy".to_string(),
        };
        let env = GiftCliJsonEnvelope::ok_json("doctor", payload.clone());
        assert_eq!(env.schema, CLI_ENVELOPE_SCHEMA);
        assert!(env.ok);
        assert_eq!(env.command, "doctor");
        assert_eq!(env.data, payload);
        assert!(env.diagnostics.is_empty());

        let json = env
            .to_canonical_json()
            .expect("ok envelope must serialize to canonical JSON");
        assert_eq!(
            json,
            r#"{"schema":"gift.cli.envelope.v1","ok":true,"command":"doctor","data":{"items":7,"status":"healthy"},"diagnostics":[]}"#
        );

        let decoded: GiftCliJsonEnvelope<SamplePayload> =
            serde_json::from_str(&json).expect("ok envelope JSON must roundtrip");
        assert_eq!(decoded, env);
    }

    use gift_v1_frontend::diagnostic_catalog_ssot::ERR_E_SSOT_LOCK_001;

    #[test]
    fn err_json_envelope_serializes_diagnostics_canonically() {
        let payload = SamplePayload {
            items: 0,
            status: "failed".to_string(),
        };
        let diags = vec![
            CliDiagnosticEntry::new(ERR_E_SSOT_LOCK_001, "error", "lockfile out of sync"),
            CliDiagnosticEntry::new("W-CLI-DEP-001", "warning", "optional tool missing"),
        ];
        let env = GiftCliJsonEnvelope::err_json("docs-sync", payload.clone(), diags.clone());
        assert_eq!(env.schema, CLI_ENVELOPE_SCHEMA);
        assert!(!env.ok);
        assert_eq!(env.command, "docs-sync");
        assert_eq!(env.data, payload);
        assert_eq!(env.diagnostics, diags);

        let json = env
            .to_canonical_json()
            .expect("err envelope must serialize to canonical JSON");
        assert_eq!(
            json,
            format!(
                r#"{{"schema":"gift.cli.envelope.v1","ok":false,"command":"docs-sync","data":{{"items":0,"status":"failed"}},"diagnostics":[{{"code":"{code}","severity":"error","message":"lockfile out of sync"}},{{"code":"W-CLI-DEP-001","severity":"warning","message":"optional tool missing"}}]}}"#,
                code = ERR_E_SSOT_LOCK_001
            )
        );

        let decoded: GiftCliJsonEnvelope<SamplePayload> =
            serde_json::from_str(&json).expect("err envelope JSON must roundtrip");
        assert_eq!(decoded, env);

        let pretty = env
            .to_pretty_json()
            .expect("err envelope must serialize to pretty JSON");
        assert!(pretty.contains("\"schema\": \"gift.cli.envelope.v1\""));
        assert!(pretty.contains("\"ok\": false"));
    }

    #[test]
    fn err_json_envelope_serializes_structured_span_canonically() {
        let src = "fn bad(flag: Bool) -> Int {\n    flag\n}\n";
        let start = src.find("    flag").expect("flag line") + 4;
        let span = DiagnosticSpan::from_byte_range("bad.gift", src, start, start + 4);
        assert_eq!(span.file_id, "bad.gift");
        assert_eq!(span.byte_start, start);
        assert_eq!(span.byte_end, start + 4);
        assert_eq!(span.line, 2);
        assert_eq!(span.col, 5);

        let entry = CliDiagnosticEntry::new("E-TYP-RET-MISMATCH", "error", "type mismatch")
            .with_span(span);
        let payload = SamplePayload {
            items: 1,
            status: "failed".to_string(),
        };
        let env = GiftCliJsonEnvelope::err_json("check", payload, vec![entry]);
        let json = env
            .to_canonical_json()
            .expect("span envelope must serialize");
        assert!(json.contains("\"span\":{"));
        assert!(json.contains("\"file_id\":\"bad.gift\""));
        assert!(json.contains("\"line\":2"));
        assert!(json.contains("\"col\":5"));

        let decoded: GiftCliJsonEnvelope<SamplePayload> =
            serde_json::from_str(&json).expect("span envelope JSON must roundtrip");
        assert_eq!(decoded, env);
    }
}
