#![cfg_attr(not(target_arch = "wasm32"), forbid(unsafe_code))]
#![cfg_attr(target_arch = "wasm32", deny(unsafe_code))]

//! Browser WebWorker WASM bridge for the Gift Release Gate G1 Playground.
//!
//! Exposes a zero-OS, JSON/UTF-8 boundary (`check_and_compile_json`) and ABI
//! version query (`wasm_abi_version`) intended for `wasm32-unknown-unknown`
//! inside a dedicated Web Worker (`connect-src 'none'`, `64 MiB` linear memory
//! ceiling).
//!
//! ## Wired Compiler & Wall 2 TCB Pipeline
//! - `check` / `verify_run`: Lexes, parses (`gift_syntax::parse`), and lowers
//!   (`gift_syntax::lower::lower_source_file`) Gift source into UPQ IR, returning
//!   token/function/type/node counts and structured diagnostics.
//! - `emit_rust0` / `format`: Runs the canonical Wadler-Lindig formatter
//!   (`gift_syntax::fmt::format_source`) and returns formatted Gift source or
//!   structured syntax diagnostics.
//! - `verify_gfc3_raw`: Decodes hex-encoded `GFC3-v1 Raw` certificate bytes and
//!   verifies them against the SHA-256 artifact digest via the Wall 2 TCB
//!   (`gift_tcb_core::gfc3::verify_gfc3` and `gift_tcb_core::sha256::Sha256`).
//!
//! ## Safe Core & Quarantined Wasm32 C-ABI (Rust 2024)
//! Host builds enforce `#![forbid(unsafe_code)]` across the entire crate. On
//! `wasm32`, `src/lib.rs` remains `#![deny(unsafe_code)]` while the thin
//! `#[cfg(target_arch = "wasm32")] mod wasm_abi` shim exports five `u32`-only
//! linear-memory C-ABI symbols (`gift_abi_version`, `gift_alloc`,
//! `gift_dealloc`, `gift_eval_json`, `gift_out_ptr`).
//!
//! ## WebWorker RPC Contract (`docs/architecture/WASM_PLAYGROUND_G1_SPEC.md`)
//! - Input JSON:
//!   `{"cmd":"check"|"verify_run"|"emit_rust0"|"format"|"verify_gfc3_raw","source":"...","certBytesHex":"...","artifactHex":"..."}`
//! - Output JSON:
//!   `{"ok":bool,"proofTier":"L2-VC-GFC3","elapsedMs":number,"diagnostics":[...],...}`

#[cfg(target_arch = "wasm32")]
mod wasm_abi;

use core::fmt::Write as _;

use gift_syntax::fmt::{FormatConfig, format_source};
use gift_syntax::lexer::lex;
use gift_syntax::lower::lower_source_file;
use gift_syntax::parse;
use gift_tcb_core::gfc3::verify_gfc3;
use gift_tcb_core::sha256::Sha256;

/// Current proof-tier honesty label emitted by the G1 WASM client.
pub const PROOF_TIER_LABEL: &str = "L2-VC-GFC3";

/// Default deterministic `UpqVm` fuel cap for browser execution (100,000 steps).
pub const DEFAULT_WASM_FUEL_CAP: u32 = 100_000;

/// Browser linear-memory ceiling in 64 KiB Wasm pages (`1,024` pages = `64 MiB`).
pub const WASM_PLAYGROUND_MAX_PAGES: u32 = 1_024;

/// Wire ABI version for the Playground WebWorker JSON bridge.
pub const WASM_ABI_VERSION: u32 = 1;

/// Supported Playground WebWorker RPC commands.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PlaygroundCmd {
    /// Parse and lower Gift source into UPQ IR, returning counts and diagnostics.
    Check,
    /// Parse and lower Gift source for browser verification/execution.
    VerifyRun,
    /// Format canonical Gift source for downstream Rust-0 emission.
    EmitRust0,
    /// Format Gift source using the canonical Wadler-Lindig formatter.
    Format,
    /// Verify a raw `GFC3-v1 Raw` certificate payload via Wall 2 TCB.
    VerifyGfc3Raw,
}

impl PlaygroundCmd {
    /// Parses the `"cmd"` field from an incoming WebWorker JSON payload.
    #[must_use]
    pub fn from_wire(cmd: &str) -> Option<Self> {
        match cmd {
            "check" => Some(Self::Check),
            "verify_run" => Some(Self::VerifyRun),
            "emit_rust0" => Some(Self::EmitRust0),
            "format" => Some(Self::Format),
            "verify_gfc3_raw" => Some(Self::VerifyGfc3Raw),
            _ => None,
        }
    }
}

/// Returns the numeric ABI version of the `gift-wasm-client` WebWorker bridge.
#[must_use]
pub fn wasm_abi_version() -> u32 {
    WASM_ABI_VERSION
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

fn json_unescape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('b') => out.push('\u{0008}'),
                Some('f') => out.push('\u{000C}'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn extract_json_string_field<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let start = json.find(&needle)? + needle.len();
    let rest = json.get(start..)?.trim_start();
    let rest = rest.strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let mut escaped = false;
    for (idx, ch) in rest.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            return rest.get(..idx);
        }
    }
    None
}

fn byte_offset_to_line_col(src: &str, byte_offset: usize) -> (usize, usize) {
    let clamped = byte_offset.min(src.len());
    let mut line = 1usize;
    let mut col = 1usize;
    for (idx, ch) in src.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn format_diag_json(code: &str, severity: &str, line: usize, col: usize, message: &str) -> String {
    format!(
        "{{\"code\":\"{}\",\"severity\":\"{}\",\"line\":{line},\"col\":{col},\"message\":\"{}\"}}",
        json_escape(code),
        json_escape(severity),
        json_escape(message),
    )
}

fn decode_hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn decode_hex(hex: &str) -> Option<Vec<u8>> {
    let trimmed = hex.trim();
    let stripped = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    let bytes = stripped.as_bytes();
    if bytes.is_empty() || bytes.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = decode_hex_nibble(pair[0])?;
        let lo = decode_hex_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn handle_check_or_verify_run(raw_cmd: &str, source: &str) -> String {
    let lex_out = lex(source);
    let token_count = lex_out.tokens.len();
    let parsed = parse(source);
    let lowered = lower_source_file("playground", &parsed.cst, source);

    let ok = !parsed.has_errors() && !lowered.has_errors();
    let fn_count = lowered.module.functions.len();
    let type_count = lowered.module.types.len();
    let node_count: usize = lowered.module.functions.iter().map(|f| f.nodes.len()).sum();

    let mut diags = Vec::new();
    for err in &parsed.lex_errors {
        let (line, col) = byte_offset_to_line_col(source, err.start as usize);
        diags.push(format_diag_json(
            err.kind.code(),
            "error",
            line,
            col,
            &err.message,
        ));
    }
    for diag in &parsed.diagnostics {
        let (line, col) = byte_offset_to_line_col(source, diag.span.start as usize);
        let code = diag
            .code
            .map_or_else(|| String::from("E-SYN-PARSE"), |c| c.to_string());
        let severity = diag.severity.to_string().to_lowercase();
        diags.push(format_diag_json(&code, &severity, line, col, &diag.message));
    }
    for diag in &lowered.diagnostics {
        let (line, col) = byte_offset_to_line_col(source, diag.span.start as usize);
        let code = diag.code.to_string();
        let severity = diag.severity.to_string().to_lowercase();
        diags.push(format_diag_json(&code, &severity, line, col, &diag.message));
    }

    let diags_json = diags.join(",");
    format!(
        "{{\"ok\":{ok},\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
         \"fuelCap\":{DEFAULT_WASM_FUEL_CAP},\"maxPages\":{WASM_PLAYGROUND_MAX_PAGES},\
         \"cmd\":\"{}\",\"sourceBytes\":{},\"tokenCount\":{token_count},\
         \"fnCount\":{fn_count},\"typeCount\":{type_count},\"nodeCount\":{node_count},\
         \"diagnostics\":[{diags_json}]}}",
        json_escape(raw_cmd),
        source.len()
    )
}

fn handle_format_or_emit_rust0(raw_cmd: &str, source: &str) -> String {
    let cfg = FormatConfig::default();
    match format_source(source, &cfg) {
        Ok(formatted) => format!(
            "{{\"ok\":true,\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
             \"cmd\":\"{}\",\"sourceBytes\":{},\"formatted\":\"{}\",\"diagnostics\":[]}}",
            json_escape(raw_cmd),
            source.len(),
            json_escape(&formatted)
        ),
        Err(err) => {
            let diag = format_diag_json("E-FMT-SYNTAX", "error", 1, 1, &err.to_string());
            format!(
                "{{\"ok\":false,\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
                 \"cmd\":\"{}\",\"sourceBytes\":{},\"diagnostics\":[{diag}]}}",
                json_escape(raw_cmd),
                source.len()
            )
        }
    }
}

fn handle_verify_gfc3_raw(request_json: &str, source: &str) -> String {
    let Some(raw_cert_hex) = extract_json_string_field(request_json, "certBytesHex") else {
        let diag = format_diag_json(
            "E-GFC3-MISSING-CERT",
            "error",
            1,
            1,
            "missing certBytesHex field for verify_gfc3_raw",
        );
        return format!(
            "{{\"ok\":false,\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
             \"cmd\":\"verify_gfc3_raw\",\"verdict\":\"REJECTED\",\"steps\":0,\
             \"attestation\":\"\",\"diagnostics\":[{diag}]}}"
        );
    };

    let Some(cert_bytes) = decode_hex(raw_cert_hex) else {
        let diag = format_diag_json(
            "E-GFC3-HEX",
            "error",
            1,
            1,
            "malformed hex encoding in certBytesHex",
        );
        return format!(
            "{{\"ok\":false,\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
             \"cmd\":\"verify_gfc3_raw\",\"verdict\":\"REJECTED\",\"steps\":0,\
             \"attestation\":\"\",\"diagnostics\":[{diag}]}}"
        );
    };

    let artifact_sha256 = if let Some(raw_artifact_hex) =
        extract_json_string_field(request_json, "artifactHex")
    {
        if raw_artifact_hex.trim().is_empty() {
            Sha256::digest(source.as_bytes())
        } else {
            let Some(artifact_bytes) = decode_hex(raw_artifact_hex) else {
                let diag = format_diag_json(
                    "E-GFC3-ARTIFACT-HEX",
                    "error",
                    1,
                    1,
                    "malformed hex encoding in artifactHex",
                );
                return format!(
                    "{{\"ok\":false,\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
                     \"cmd\":\"verify_gfc3_raw\",\"verdict\":\"REJECTED\",\"steps\":0,\
                     \"attestation\":\"\",\"diagnostics\":[{diag}]}}"
                );
            };
            Sha256::digest(&artifact_bytes)
        }
    } else {
        Sha256::digest(source.as_bytes())
    };

    match verify_gfc3(&cert_bytes, &artifact_sha256) {
        Ok(verdict) => {
            let attestation = encode_hex(&verdict.vc_sha256);
            format!(
                "{{\"ok\":true,\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
                 \"cmd\":\"verify_gfc3_raw\",\"verdict\":\"ACCEPTED\",\
                 \"steps\":{},\"fuelRemaining\":{},\"attestation\":\"{attestation}\",\
                 \"diagnostics\":[]}}",
                verdict.steps_executed, verdict.fuel_remaining
            )
        }
        Err(err) => {
            let msg = format!("GFC3 verification rejected: {err:?}");
            let diag = format_diag_json("E-GFC3-VERIFY", "error", 1, 1, &msg);
            format!(
                "{{\"ok\":false,\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
                 \"cmd\":\"verify_gfc3_raw\",\"verdict\":\"REJECTED\",\"steps\":0,\
                 \"attestation\":\"\",\"diagnostics\":[{diag}]}}"
            )
        }
    }
}

/// Primary WebWorker entrypoint for the G1 browser WASM Playground.
///
/// Accepts a JSON-encoded `WorkerRequest` (`cmd`, `source`, optional
/// `certBytesHex` and `artifactHex`) and returns a deterministic JSON-encoded
/// `WorkerResponse` backed by `gift-syntax` and `gift-tcb-core`.
#[must_use]
pub fn check_and_compile_json(request_json: &str) -> String {
    let raw_cmd = extract_json_string_field(request_json, "cmd").unwrap_or("verify_run");
    let Some(cmd) = PlaygroundCmd::from_wire(raw_cmd) else {
        let msg = format!("unsupported playground cmd: {raw_cmd}");
        let diag = format_diag_json("E-WASM-RPC", "error", 1, 1, &msg);
        return format!(
            "{{\"ok\":false,\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
             \"diagnostics\":[{diag}]}}"
        );
    };

    let source = extract_json_string_field(request_json, "source")
        .map(json_unescape)
        .unwrap_or_default();

    if source.trim().is_empty() && cmd != PlaygroundCmd::VerifyGfc3Raw {
        let diag = format_diag_json("E-SYN-EMPTY", "error", 1, 1, "empty Gift source buffer");
        return format!(
            "{{\"ok\":false,\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
             \"diagnostics\":[{diag}]}}"
        );
    }

    match cmd {
        PlaygroundCmd::Check | PlaygroundCmd::VerifyRun => {
            handle_check_or_verify_run(raw_cmd, &source)
        }
        PlaygroundCmd::EmitRust0 | PlaygroundCmd::Format => {
            handle_format_or_emit_rust0(raw_cmd, &source)
        }
        PlaygroundCmd::VerifyGfc3Raw => handle_verify_gfc3_raw(request_json, &source),
    }
}
