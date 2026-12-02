#![forbid(unsafe_code)]

//! Browser WebWorker WASM bridge for the Gift Release Gate G1 Playground.
//!
//! Exposes a zero-OS, JSON/UTF-8 boundary (`check_and_compile_json`) and ABI
//! version query (`wasm_abi_version`) intended for `wasm32-unknown-unknown`
//! inside a dedicated Web Worker (`connect-src 'none'`, `64 MiB` linear memory
//! ceiling).
//!
//! ## Safe Exported ABI Note (Rust 2024)
//! Because this crate enforces `#![forbid(unsafe_code)]`, Rust 2024's
//! `#[unsafe(no_mangle)]` attribute is intentionally omitted. All public
//! entrypoints (`check_and_compile_json` and `wasm_abi_version`) are pure safe
//! Rust exports that compile cleanly to `wasm32-unknown-unknown` (`cdylib` and
//! `rlib`) with zero external dependencies; host JS/WASM bindings can wrap
//! these safe entrypoints in a dedicated thin adapter crate when required.
//!
//! ## WebWorker RPC Contract (`docs/architecture/WASM_PLAYGROUND_G1_SPEC.md`)
//! - Input JSON:
//!   `{"cmd":"check"|"verify_run"|"emit_rust0"|"verify_gfc3_raw","source":"...","fuelCap":100000}`
//! - Output JSON:
//!   `{"ok":bool,"proofTier":"L2-VC-GFC3","elapsedMs":number,"diagnostics":[...],"wall2Verdict":{...},"rust0Output":{...}}`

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
    /// Parse, type-check, and return diagnostics without executing.
    Check,
    /// Verify and execute the program under the deterministic fuel cap.
    VerifyRun,
    /// Lower verified Gift source into Rust-0 output.
    EmitRust0,
    /// Verify a raw GFC3 certificate payload without requiring Gift source.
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
                use core::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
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

/// Primary WebWorker entrypoint for the G1 browser WASM Playground.
///
/// Accepts a JSON-encoded `WorkerRequest` (`cmd`, `source`, optional `certBytesHex`)
/// and returns a deterministic JSON-encoded `WorkerResponse`.
///
/// Note: In the standalone zero-dependency crate (prior to linking the full
/// compiler and Wall 2 TCB crates), this function validates the RPC envelope
/// fail-closed without simulating Wall 2 verification verdicts.
#[must_use]
pub fn check_and_compile_json(request_json: &str) -> String {
    let raw_cmd = extract_json_string_field(request_json, "cmd").unwrap_or("verify_run");
    let Some(cmd) = PlaygroundCmd::from_wire(raw_cmd) else {
        return format!(
            "{{\"ok\":false,\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
             \"diagnostics\":[{{\"code\":\"E-WASM-RPC\",\"severity\":\"error\",\
             \"line\":1,\"col\":1,\"message\":\"unsupported playground cmd: {}\"}}]}}",
            json_escape(raw_cmd)
        );
    };

    let source = extract_json_string_field(request_json, "source").unwrap_or("");
    if source.trim().is_empty() && cmd != PlaygroundCmd::VerifyGfc3Raw {
        return format!(
            "{{\"ok\":false,\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
             \"diagnostics\":[{{\"code\":\"E-SYN-EMPTY\",\"severity\":\"error\",\
             \"line\":1,\"col\":1,\"message\":\"empty Gift source buffer\"}}]}}"
        );
    }

    // Fail-closed bridge response until `gift-syntax`/`gift-verify`/`gift-tcb-core`
    // are linked into the `wasm32-unknown-unknown` cdylib target.
    format!(
        "{{\"ok\":false,\"proofTier\":\"{PROOF_TIER_LABEL}\",\"elapsedMs\":0,\
         \"fuelCap\":{DEFAULT_WASM_FUEL_CAP},\"maxPages\":{WASM_PLAYGROUND_MAX_PAGES},\
         \"cmd\":\"{}\",\"sourceBytes\":{},\"diagnostics\":[{{\"code\":\"E-WASM-UNLINKED\",\
         \"severity\":\"warning\",\"line\":1,\"col\":1,\
         \"message\":\"gift-wasm-client skeleton active; link compiler crates for live Wall 2 GFC3 verdict\"}}]}}",
        json_escape(raw_cmd),
        source.len()
    )
}
