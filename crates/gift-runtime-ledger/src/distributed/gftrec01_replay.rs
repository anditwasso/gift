// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

//! Gift v1.0 `GFTREC01` Production Incident Redacting Flight Recorder &
//! Local Deterministic Time-Travel Replay Engine.
//!
//! Aligned with Gift v1.0 Vol. 4 (`SPEC-M4`):
//! - Zero `unsafe`, zero floating-point arithmetic, strictly `BTreeMap`/`BTreeSet`
//!   (no unordered hash-based collections).
//! - `GftRec01Trace`: canonical `"GFTREC01"` trace container with version, seed,
//!   redaction policy, monotonically ordered `RecordedPortFrame` stream, and
//!   tamper-evident chained SHA-256 + FNV-1a integrity digests.
//! - `GftRec01Recorder`: captures Zone C `port` inbound/outbound events and
//!   automatically scrubs sensitive keys (`secret`, `token`, `password`,
//!   `authorization`) and inline credential tokens to `"[REDACTED]"`, ensuring
//!   zero secret leakage in recordings and audit logs.
//! - `TimeTravelReplayer`: single-threaded, 100% bit-exact deterministic replay
//!   with `step_forward()`, `step_backward()`, `seek(seq)`, and `run_until_fault()`
//!   for reproducing distributed timeout, disconnect, and out-of-order faults.
//! - Self-contained deterministic JSON serialization/deserialization and full
//!   chain integrity verification (`verify_chain_integrity()`).

use crate::zone_c_host_adapters::HostPortKind;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// Canonical wire magic header for `GFTREC01` flight-recorder traces.
pub const GFTREC01_MAGIC: &str = "GFTREC01";
/// Canonical 8-byte binary wire magic header for `GFTREC01` binary frames/traces.
pub const GFTREC01_BINARY_MAGIC: [u8; 8] = *b"GFTREC01";
/// Current trace schema version.
pub const GFTREC01_VERSION: u32 = 1;
/// Canonical redaction sentinel replacing all scrubbed secret values.
pub const REDACTED_SENTINEL: &str = "[REDACTED]";

const FNV1A_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
const FNV1A_PRIME: u64 = 0x0000_0100_0000_01B3;

const SHA256_H0: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

const SHA256_K: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

// ============================================================================
// 1. Cryptographic & Deterministic Hashing Primitives (Pure Rust, Zero Unsafe)
// ============================================================================

/// Computes a FIPS 180-4 SHA-256 digest of `data`.
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let bit_len: u64 = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut h = SHA256_H0;

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (word, four) in w.iter_mut().zip(chunk.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(*four);
        }
        for i in 16..64 {
            let w15 = w.get(i - 15).copied().unwrap_or(0);
            let w2 = w.get(i - 2).copied().unwrap_or(0);
            let w16 = w.get(i - 16).copied().unwrap_or(0);
            let w7 = w.get(i - 7).copied().unwrap_or(0);
            let s0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
            let s1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
            if let Some(slot) = w.get_mut(i) {
                *slot = w16
                    .wrapping_add(s0)
                    .wrapping_add(w7)
                    .wrapping_add(s1);
            }
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;

        for (&k, &wi) in SHA256_K.iter().zip(w.iter()) {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k)
                .wrapping_add(wi);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }

    let mut out = [0u8; 32];
    for (chunk, word) in out.chunks_exact_mut(4).zip(h) {
        chunk.copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Computes lowercase hexadecimal SHA-256 digest of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    bytes_to_hex(&sha256_bytes(data))
}

/// Computes a domain-separated 32-byte BLAKE3 digest of `data`.
pub fn blake3_bytes(domain: &str, data: &[u8]) -> [u8; 32] {
    let mut hasher = if domain.is_empty() {
        blake3::Hasher::new()
    } else {
        blake3::Hasher::new_derive_key(domain)
    };
    hasher.update(data);
    *hasher.finalize().as_bytes()
}

/// Computes lowercase hexadecimal BLAKE3 digest of `data`.
pub fn blake3_hex(domain: &str, data: &[u8]) -> String {
    bytes_to_hex(&blake3_bytes(domain, data))
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        if let Some(&hi) = HEX.get(usize::from(b >> 4)) {
            out.push(char::from(hi));
        }
        if let Some(&lo) = HEX.get(usize::from(b & 0x0f)) {
            out.push(char::from(lo));
        }
    }
    out
}

/// Incremental 64-bit FNV-1a hash update.
pub fn fnv1a_64_update(state: u64, bytes: &[u8]) -> u64 {
    let mut acc = state;
    for &b in bytes {
        acc ^= u64::from(b);
        acc = acc.wrapping_mul(FNV1A_PRIME);
    }
    acc
}

/// Computes a 64-bit FNV-1a digest of `bytes`.
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    fnv1a_64_update(FNV1A_OFFSET_BASIS, bytes)
}

// ============================================================================
// 2. Core Data Types, Redaction Policy & Errors
// ============================================================================

/// Direction of a Zone C host port event relative to the Gift runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PortDirection {
    Inbound,
    Outbound,
}

impl fmt::Display for PortDirection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inbound => f.write_str("Inbound"),
            Self::Outbound => f.write_str("Outbound"),
        }
    }
}

/// Distributed fault classification captured by the flight recorder and
/// deterministically reproduced by `TimeTravelReplayer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PortFaultKind {
    /// Remote host call exceeded its deadline.
    Timeout,
    /// Transport connection severed mid-flight (Belnap `UnknownDisconnect`).
    Disconnect,
    /// Message arrived out of expected causal/wire sequence order.
    OutOfOrder {
        expected_seq: u64,
        observed_seq: u64,
    },
    /// Zone C host adapter panic contained by the panic firewall.
    HostPanic,
    /// Malformed or checksum-mismatched ingress payload.
    CorruptPayload,
}

impl fmt::Display for PortFaultKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeout => f.write_str("Timeout"),
            Self::Disconnect => f.write_str("Disconnect"),
            Self::OutOfOrder {
                expected_seq,
                observed_seq,
            } => write!(
                f,
                "OutOfOrder(expected={expected_seq}, observed={observed_seq})"
            ),
            Self::HostPanic => f.write_str("HostPanic"),
            Self::CorruptPayload => f.write_str("CorruptPayload"),
        }
    }
}

/// Outcome recorded for a Zone C port frame.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PortOutcome {
    Ok,
    Err { code: String, message: String },
    Fault(PortFaultKind),
}

impl PortOutcome {
    /// Returns the fault kind if this outcome represents a distributed fault.
    pub fn fault_kind(&self) -> Option<PortFaultKind> {
        match self {
            Self::Fault(kind) => Some(*kind),
            _ => None,
        }
    }

    pub fn is_fault(&self) -> bool {
        matches!(self, Self::Fault(_))
    }
}

/// Deterministic redaction policy applied before any payload or log entry is stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionPolicy {
    /// Lowercased key substrings that trigger full value erasure.
    pub sensitive_keys: BTreeSet<String>,
    /// Replacement token inserted for every redacted value (default: `"[REDACTED]"`).
    pub replacement: String,
    /// When true, scrubs inline `Bearer <token>` and `key=value` secret fragments in text.
    pub redact_inline_credentials: bool,
}

impl Default for RedactionPolicy {
    fn default() -> Self {
        let mut sensitive_keys = BTreeSet::new();
        sensitive_keys.insert("authorization".to_string());
        sensitive_keys.insert("password".to_string());
        sensitive_keys.insert("secret".to_string());
        sensitive_keys.insert("token".to_string());
        Self {
            sensitive_keys,
            replacement: REDACTED_SENTINEL.to_string(),
            redact_inline_credentials: true,
        }
    }
}

impl RedactionPolicy {
    /// Returns `true` if `key` matches any configured sensitive key substring (case-insensitive).
    pub fn is_sensitive_key(&self, key: &str) -> bool {
        let lower = key.to_ascii_lowercase();
        self.sensitive_keys
            .iter()
            .any(|pattern| !pattern.is_empty() && lower.contains(pattern.as_str()))
    }

    /// Scrubs a key-value payload map, returning `(redacted_map, redacted_count)`.
    pub fn scrub_payload(&self, raw: &BTreeMap<String, String>) -> (BTreeMap<String, String>, u64) {
        let mut out = BTreeMap::new();
        let mut redacted_count: u64 = 0;

        for (key, value) in raw {
            if self.is_sensitive_key(key) {
                out.insert(key.clone(), self.replacement.clone());
                redacted_count = redacted_count.saturating_add(1);
            } else if self.redact_inline_credentials {
                let (scrubbed, hits) = self.scrub_inline_text(value);
                out.insert(key.clone(), scrubbed);
                redacted_count = redacted_count.saturating_add(hits);
            } else {
                out.insert(key.clone(), value.clone());
            }
        }

        (out, redacted_count)
    }

    /// Scrubs inline `Bearer <credential>` and `<sensitive_key>=<val>` / `<sensitive_key>:<val>`
    /// fragments inside free-form strings (such as error messages or header values).
    pub fn scrub_inline_text(&self, text: &str) -> (String, u64) {
        if !self.redact_inline_credentials || text.is_empty() {
            return (text.to_string(), 0);
        }

        let mut hits: u64 = 0;
        let mut out = String::with_capacity(text.len());
        let mut expect_bearer_credential = false;

        let mut segment_start = 0usize;
        let bytes = text.as_bytes();

        while let Some(&curr) = bytes.get(segment_start) {
            if curr.is_ascii_whitespace() {
                let ws_start = segment_start;
                while bytes
                    .get(segment_start)
                    .is_some_and(u8::is_ascii_whitespace)
                {
                    segment_start += 1;
                }
                if let Some(ws) = text.get(ws_start..segment_start) {
                    out.push_str(ws);
                }
                continue;
            }

            let tok_start = segment_start;
            while bytes
                .get(segment_start)
                .is_some_and(|b| !b.is_ascii_whitespace())
            {
                segment_start += 1;
            }
            let Some(token) = text.get(tok_start..segment_start) else {
                break;
            };

            if expect_bearer_credential {
                out.push_str(&self.replacement);
                hits = hits.saturating_add(1);
                expect_bearer_credential = false;
                continue;
            }

            if token.eq_ignore_ascii_case("bearer") {
                out.push_str(token);
                expect_bearer_credential = true;
                continue;
            }

            if let Some(sep_idx) = token.find('=').or_else(|| token.find(':'))
                && let (Some(lhs), Some(sep)) =
                    (token.get(..sep_idx), token.get(sep_idx..sep_idx + 1))
                && self.is_sensitive_key(lhs)
            {
                out.push_str(lhs);
                out.push_str(sep);
                out.push_str(&self.replacement);
                hits = hits.saturating_add(1);
                continue;
            }

            out.push_str(token);
        }

        (out, hits)
    }

    /// Scrubs any sensitive fragments inside a `PortOutcome`.
    pub fn scrub_outcome(&self, outcome: PortOutcome) -> (PortOutcome, u64) {
        match outcome {
            PortOutcome::Err { code, message } => {
                let (scrubbed_msg, hits) = self.scrub_inline_text(&message);
                (
                    PortOutcome::Err {
                        code,
                        message: scrubbed_msg,
                    },
                    hits,
                )
            }
            other => (other, 0),
        }
    }
}

/// A single redacted Zone C port event frame in a `GFTREC01` trace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedPortFrame {
    /// Zero-based contiguous frame sequence number.
    pub seq: u64,
    /// Monotonically non-decreasing logical clock tick.
    pub logical_clock: u64,
    /// Deterministic scheduler priority level (`0..=255`).
    #[serde(default)]
    pub prio: u8,
    /// Originating cluster node identifier (`0..=65535`).
    #[serde(default)]
    pub node: u16,
    /// Canonical Zone C host port identifier.
    pub port: HostPortKind,
    /// Operation name (e.g., `"POST /v1/charge"`, `"db.tx.commit"`).
    pub operation: String,
    /// Event direction (`Inbound` or `Outbound`).
    pub direction: PortDirection,
    /// Request/response correlation identifier.
    pub correlation_id: String,
    /// Deterministically ordered, redacted key-value payload.
    pub payload: BTreeMap<String, String>,
    /// Recorded outcome (including distributed fault classifications).
    pub outcome: PortOutcome,
    /// Number of sensitive fields/fragments redacted in this frame.
    pub redacted_field_count: u64,
    /// Previous frame's chained SHA-256 digest (or genesis digest for `seq == 0`).
    pub prev_chain_sha256: String,
    /// Chained SHA-256 digest covering `prev_chain_sha256` and canonical frame contents.
    pub frame_sha256: String,
    /// Chained 64-bit FNV-1a digest covering previous FNV-1a and canonical frame contents.
    pub frame_fnv1a: u64,
}

/// Complete `GFTREC01` production incident flight-recorder trace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GftRec01Trace {
    /// Wire magic header (must equal `"GFTREC01"`).
    pub magic: String,
    /// Schema version (must equal `1`).
    pub version: u32,
    /// Deterministic simulation/replay seed.
    pub seed: u64,
    /// Redaction policy applied during recording.
    pub redaction_policy: RedactionPolicy,
    /// Monotonically ordered sequence of recorded Zone C port frames.
    pub frames: Vec<RecordedPortFrame>,
    /// Final chained SHA-256 integrity digest across header + all frames.
    pub chain_sha256: String,
    /// Final chained FNV-1a 64-bit integrity digest across header + all frames.
    pub chain_fnv1a: u64,
}

/// Errors produced by `GftRec01Trace` verification, JSON parsing, or `TimeTravelReplayer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReplayError {
    InvalidMagic {
        expected: String,
        found: String,
    },
    UnsupportedVersion {
        expected: u32,
        found: u32,
    },
    NonContiguousSequence {
        expected: u64,
        found: u64,
    },
    NonMonotonicLogicalClock {
        seq: u64,
        previous_clock: u64,
        observed_clock: u64,
    },
    PrevDigestMismatch {
        seq: u64,
        expected: String,
        found: String,
    },
    FrameSha256Mismatch {
        seq: u64,
        expected: String,
        found: String,
    },
    FrameFnv1aMismatch {
        seq: u64,
        expected: u64,
        found: u64,
    },
    TraceChainSha256Mismatch {
        expected: String,
        found: String,
    },
    TraceChainFnv1aMismatch {
        expected: u64,
        found: u64,
    },
    SequenceOutOfBounds {
        requested: u64,
        total_frames: usize,
    },
    JsonParseError {
        offset: usize,
        message: String,
    },
    BinaryDecodeError {
        offset: usize,
        message: String,
    },
    Blake3DigestMismatch {
        expected: String,
        found: String,
    },
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic { expected, found } => {
                write!(
                    f,
                    "invalid GFTREC01 magic: expected '{expected}', found '{found}'"
                )
            }
            Self::UnsupportedVersion { expected, found } => {
                write!(
                    f,
                    "unsupported GFTREC01 version: expected {expected}, found {found}"
                )
            }
            Self::NonContiguousSequence { expected, found } => {
                write!(
                    f,
                    "non-contiguous frame sequence: expected {expected}, found {found}"
                )
            }
            Self::NonMonotonicLogicalClock {
                seq,
                previous_clock,
                observed_clock,
            } => write!(
                f,
                "non-monotonic logical clock at seq {seq}: previous={previous_clock}, observed={observed_clock}"
            ),
            Self::PrevDigestMismatch {
                seq,
                expected,
                found,
            } => write!(
                f,
                "previous chain SHA-256 mismatch at seq {seq}: expected {expected}, found {found}"
            ),
            Self::FrameSha256Mismatch {
                seq,
                expected,
                found,
            } => write!(
                f,
                "frame SHA-256 mismatch at seq {seq}: expected {expected}, found {found}"
            ),
            Self::FrameFnv1aMismatch {
                seq,
                expected,
                found,
            } => write!(
                f,
                "frame FNV-1a mismatch at seq {seq}: expected {expected:#018x}, found {found:#018x}"
            ),
            Self::TraceChainSha256Mismatch { expected, found } => write!(
                f,
                "trace chain SHA-256 mismatch: expected {expected}, found {found}"
            ),
            Self::TraceChainFnv1aMismatch { expected, found } => write!(
                f,
                "trace chain FNV-1a mismatch: expected {expected:#018x}, found {found:#018x}"
            ),
            Self::SequenceOutOfBounds {
                requested,
                total_frames,
            } => write!(
                f,
                "seek sequence {requested} out of bounds (total_frames={total_frames})"
            ),
            Self::JsonParseError { offset, message } => {
                write!(
                    f,
                    "deterministic JSON parse error at byte {offset}: {message}"
                )
            }
            Self::BinaryDecodeError { offset, message } => {
                write!(
                    f,
                    "GFTREC01 binary decode error at byte {offset}: {message}"
                )
            }
            Self::Blake3DigestMismatch { expected, found } => {
                write!(
                    f,
                    "GFTREC01 BLAKE3 digest mismatch: expected {expected}, found {found}"
                )
            }
        }
    }
}

impl Error for ReplayError {}

// ============================================================================
// 3. Canonical Integrity Digest Computation
// ============================================================================

fn encode_len_prefixed_str(buf: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    buf.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
    buf.extend_from_slice(bytes);
}

fn encode_port_kind(port: HostPortKind) -> &'static str {
    match port {
        HostPortKind::Http => "Http",
        HostPortKind::Db => "Db",
        HostPortKind::EventBus => "EventBus",
        HostPortKind::MonotonicClock => "MonotonicClock",
        HostPortKind::Decimal => "Decimal",
        HostPortKind::Crypto => "Crypto",
        HostPortKind::Auth => "Auth",
    }
}

fn decode_port_kind(label: &str) -> Option<HostPortKind> {
    match label {
        "Http" => Some(HostPortKind::Http),
        "Db" => Some(HostPortKind::Db),
        "EventBus" => Some(HostPortKind::EventBus),
        "MonotonicClock" => Some(HostPortKind::MonotonicClock),
        "Decimal" => Some(HostPortKind::Decimal),
        "Crypto" => Some(HostPortKind::Crypto),
        "Auth" => Some(HostPortKind::Auth),
        _ => None,
    }
}

fn encode_direction(dir: PortDirection) -> &'static str {
    match dir {
        PortDirection::Inbound => "Inbound",
        PortDirection::Outbound => "Outbound",
    }
}

fn compute_genesis_digests(
    magic: &str,
    version: u32,
    seed: u64,
    policy: &RedactionPolicy,
) -> (String, u64) {
    let mut buf = Vec::new();
    encode_len_prefixed_str(&mut buf, magic);
    buf.extend_from_slice(&version.to_be_bytes());
    buf.extend_from_slice(&seed.to_be_bytes());
    encode_len_prefixed_str(&mut buf, &policy.replacement);
    buf.push(u8::from(policy.redact_inline_credentials));
    buf.extend_from_slice(&(policy.sensitive_keys.len() as u64).to_be_bytes());
    for key in &policy.sensitive_keys {
        encode_len_prefixed_str(&mut buf, key);
    }
    (sha256_hex(&buf), fnv1a_64(&buf))
}

struct FrameDigestInput<'a> {
    prev_sha256: &'a str,
    prev_fnv1a: u64,
    seq: u64,
    logical_clock: u64,
    prio: u8,
    node: u16,
    port: HostPortKind,
    operation: &'a str,
    direction: PortDirection,
    correlation_id: &'a str,
    payload: &'a BTreeMap<String, String>,
    outcome: &'a PortOutcome,
    redacted_field_count: u64,
}

fn compute_frame_digests(input: &FrameDigestInput<'_>) -> (String, u64) {
    let mut buf = Vec::new();
    encode_len_prefixed_str(&mut buf, input.prev_sha256);
    buf.extend_from_slice(&input.prev_fnv1a.to_be_bytes());
    buf.extend_from_slice(&input.seq.to_be_bytes());
    buf.extend_from_slice(&input.logical_clock.to_be_bytes());
    buf.push(input.prio);
    buf.extend_from_slice(&input.node.to_be_bytes());
    encode_len_prefixed_str(&mut buf, encode_port_kind(input.port));
    encode_len_prefixed_str(&mut buf, input.operation);
    encode_len_prefixed_str(&mut buf, encode_direction(input.direction));
    encode_len_prefixed_str(&mut buf, input.correlation_id);
    buf.extend_from_slice(&(input.payload.len() as u64).to_be_bytes());
    for (k, v) in input.payload {
        encode_len_prefixed_str(&mut buf, k);
        encode_len_prefixed_str(&mut buf, v);
    }
    match input.outcome {
        PortOutcome::Ok => buf.push(0),
        PortOutcome::Err { code, message } => {
            buf.push(1);
            encode_len_prefixed_str(&mut buf, code);
            encode_len_prefixed_str(&mut buf, message);
        }
        PortOutcome::Fault(fault) => {
            buf.push(2);
            match fault {
                PortFaultKind::Timeout => buf.push(0),
                PortFaultKind::Disconnect => buf.push(1),
                PortFaultKind::OutOfOrder {
                    expected_seq,
                    observed_seq,
                } => {
                    buf.push(2);
                    buf.extend_from_slice(&expected_seq.to_be_bytes());
                    buf.extend_from_slice(&observed_seq.to_be_bytes());
                }
                PortFaultKind::HostPanic => buf.push(3),
                PortFaultKind::CorruptPayload => buf.push(4),
            }
        }
    }
    buf.extend_from_slice(&input.redacted_field_count.to_be_bytes());

    let frame_sha256 = sha256_hex(&buf);
    let frame_fnv1a = fnv1a_64_update(input.prev_fnv1a, &buf);
    (frame_sha256, frame_fnv1a)
}

impl GftRec01Trace {
    /// Verifies header magic/version, contiguous sequences, monotonic logical clocks,
    /// per-frame SHA-256 & FNV-1a chaining, and final trace digests.
    pub fn verify_chain_integrity(&self) -> Result<(), ReplayError> {
        if self.magic != GFTREC01_MAGIC {
            return Err(ReplayError::InvalidMagic {
                expected: GFTREC01_MAGIC.to_string(),
                found: self.magic.clone(),
            });
        }
        if self.version != GFTREC01_VERSION {
            return Err(ReplayError::UnsupportedVersion {
                expected: GFTREC01_VERSION,
                found: self.version,
            });
        }

        let (mut expected_prev_sha, mut running_fnv) =
            compute_genesis_digests(&self.magic, self.version, self.seed, &self.redaction_policy);
        let mut last_clock: u64 = 0;

        for (idx, frame) in self.frames.iter().enumerate() {
            let expected_seq = idx as u64;
            if frame.seq != expected_seq {
                return Err(ReplayError::NonContiguousSequence {
                    expected: expected_seq,
                    found: frame.seq,
                });
            }
            if idx > 0 && frame.logical_clock < last_clock {
                return Err(ReplayError::NonMonotonicLogicalClock {
                    seq: frame.seq,
                    previous_clock: last_clock,
                    observed_clock: frame.logical_clock,
                });
            }
            last_clock = frame.logical_clock;

            if frame.prev_chain_sha256 != expected_prev_sha {
                return Err(ReplayError::PrevDigestMismatch {
                    seq: frame.seq,
                    expected: expected_prev_sha,
                    found: frame.prev_chain_sha256.clone(),
                });
            }

            let (recomputed_sha, recomputed_fnv) = compute_frame_digests(&FrameDigestInput {
                prev_sha256: &expected_prev_sha,
                prev_fnv1a: running_fnv,
                seq: frame.seq,
                logical_clock: frame.logical_clock,
                prio: frame.prio,
                node: frame.node,
                port: frame.port,
                operation: &frame.operation,
                direction: frame.direction,
                correlation_id: &frame.correlation_id,
                payload: &frame.payload,
                outcome: &frame.outcome,
                redacted_field_count: frame.redacted_field_count,
            });

            if frame.frame_sha256 != recomputed_sha {
                return Err(ReplayError::FrameSha256Mismatch {
                    seq: frame.seq,
                    expected: recomputed_sha,
                    found: frame.frame_sha256.clone(),
                });
            }
            if frame.frame_fnv1a != recomputed_fnv {
                return Err(ReplayError::FrameFnv1aMismatch {
                    seq: frame.seq,
                    expected: recomputed_fnv,
                    found: frame.frame_fnv1a,
                });
            }

            expected_prev_sha = recomputed_sha;
            running_fnv = recomputed_fnv;
        }

        if self.chain_sha256 != expected_prev_sha {
            return Err(ReplayError::TraceChainSha256Mismatch {
                expected: expected_prev_sha,
                found: self.chain_sha256.clone(),
            });
        }
        if self.chain_fnv1a != running_fnv {
            return Err(ReplayError::TraceChainFnv1aMismatch {
                expected: running_fnv,
                found: self.chain_fnv1a,
            });
        }

        Ok(())
    }

    /// Serializes the trace to canonical deterministic JSON (fixed field order,
    /// `BTreeMap`/`BTreeSet` lexicographical ordering, RFC 8259 escaping).
    pub fn to_deterministic_json(&self) -> String {
        let value = trace_to_json_value(self);
        let mut out = String::new();
        write_json_value(&mut out, &value);
        out
    }

    /// Deserializes a `GftRec01Trace` from deterministic JSON without yet running
    /// `verify_chain_integrity()`.
    pub fn from_deterministic_json(input: &str) -> Result<Self, ReplayError> {
        let mut parser = JsonParser::new(input);
        let value = parser.parse_value()?;
        parser.skip_whitespace();
        if !parser.is_eof() {
            return Err(ReplayError::JsonParseError {
                offset: parser.pos,
                message: "unexpected trailing characters after JSON value".to_string(),
            });
        }
        trace_from_json_value(&value)
    }

    /// Deserializes a `GftRec01Trace` from deterministic JSON and immediately
    /// verifies full hash-chain integrity.
    pub fn from_deterministic_json_verified(input: &str) -> Result<Self, ReplayError> {
        let trace = Self::from_deterministic_json(input)?;
        trace.verify_chain_integrity()?;
        Ok(trace)
    }

    /// Encodes the full `GftRec01Trace` into canonical `GFTREC01` binary wire format
    /// containing per-frame `prio`/`node` metadata, chained BLAKE3 frame digests,
    /// and a trailing BLAKE3 trace integrity digest.
    pub fn to_binary_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&GFTREC01_BINARY_MAGIC);
        out.extend_from_slice(&self.version.to_be_bytes());
        out.extend_from_slice(&self.seed.to_be_bytes());
        encode_bin_str(&mut out, &self.redaction_policy.replacement);
        out.push(u8::from(self.redaction_policy.redact_inline_credentials));
        out.extend_from_slice(&(self.redaction_policy.sensitive_keys.len() as u32).to_be_bytes());
        for key in &self.redaction_policy.sensitive_keys {
            encode_bin_str(&mut out, key);
        }
        out.extend_from_slice(&(self.frames.len() as u32).to_be_bytes());

        let mut prev_blake3 = blake3_bytes("gift.gftrec01.genesis.v1", &out);
        for frame in &self.frames {
            let encoded = encode_binary_frame(frame, &prev_blake3);
            prev_blake3 = encoded.frame_blake3;
            out.extend_from_slice(&encoded.wire_bytes);
        }

        encode_bin_str(&mut out, &self.chain_sha256);
        out.extend_from_slice(&self.chain_fnv1a.to_be_bytes());
        let trace_blake3 = blake3_bytes("gift.gftrec01.trace.v1", &out);
        out.extend_from_slice(&trace_blake3);
        out
    }

    /// Decodes a `GftRec01Trace` from canonical `GFTREC01` binary wire bytes,
    /// verifying all frame-level and trace-level BLAKE3 digests.
    pub fn from_binary_bytes(bytes: &[u8]) -> Result<Self, ReplayError> {
        if bytes.len() < 32 {
            return Err(ReplayError::BinaryDecodeError {
                offset: 0,
                message: "truncated GFTREC01 binary trace (missing trailer)".to_string(),
            });
        }
        let body_len = bytes.len() - 32;
        let body = bytes
            .get(..body_len)
            .ok_or_else(|| ReplayError::BinaryDecodeError {
                offset: 0,
                message: "invalid GFTREC01 binary body slice".to_string(),
            })?;
        let trailer_slice =
            bytes
                .get(body_len..)
                .ok_or_else(|| ReplayError::BinaryDecodeError {
                    offset: body_len,
                    message: "missing GFTREC01 BLAKE3 trailer".to_string(),
                })?;
        let expected_trace_b3 = blake3_bytes("gift.gftrec01.trace.v1", body);
        if trailer_slice != expected_trace_b3.as_slice() {
            return Err(ReplayError::Blake3DigestMismatch {
                expected: bytes_to_hex(&expected_trace_b3),
                found: bytes_to_hex(trailer_slice),
            });
        }

        let mut reader = BinaryReader::new(body);
        let magic_bytes = reader.read_exact_array::<8>()?;
        if magic_bytes != GFTREC01_BINARY_MAGIC {
            return Err(ReplayError::InvalidMagic {
                expected: GFTREC01_MAGIC.to_string(),
                found: String::from_utf8_lossy(&magic_bytes).into_owned(),
            });
        }
        let version = reader.read_u32()?;
        let seed = reader.read_u64()?;
        let replacement = reader.read_str()?;
        let redact_inline_credentials = reader.read_u8()? != 0;
        let key_count = reader.read_u32()? as usize;
        let mut sensitive_keys = BTreeSet::new();
        for _ in 0..key_count {
            sensitive_keys.insert(reader.read_str()?);
        }
        let frame_count = reader.read_u32()? as usize;

        let header_slice =
            body.get(..reader.pos)
                .ok_or_else(|| ReplayError::BinaryDecodeError {
                    offset: reader.pos,
                    message: "invalid GFTREC01 header slice".to_string(),
                })?;
        let mut prev_blake3 = blake3_bytes("gift.gftrec01.genesis.v1", header_slice);

        let mut frames = Vec::with_capacity(frame_count.min(4096));
        for _ in 0..frame_count {
            let decoded = decode_binary_frame_from_reader(&mut reader, &prev_blake3)?;
            prev_blake3 = decoded.frame_blake3;
            frames.push(decoded.frame);
        }

        let chain_sha256 = reader.read_str()?;
        let chain_fnv1a = reader.read_u64()?;
        if !reader.is_eof() {
            return Err(ReplayError::BinaryDecodeError {
                offset: reader.pos,
                message: "unexpected trailing bytes in GFTREC01 binary trace".to_string(),
            });
        }

        Ok(Self {
            magic: GFTREC01_MAGIC.to_string(),
            version,
            seed,
            redaction_policy: RedactionPolicy {
                sensitive_keys,
                replacement,
                redact_inline_credentials,
            },
            frames,
            chain_sha256,
            chain_fnv1a,
        })
    }

    /// Decodes a `GftRec01Trace` from canonical `GFTREC01` binary wire bytes
    /// and verifies both BLAKE3 binary integrity and full SHA-256/FNV-1a chain integrity.
    pub fn from_binary_bytes_verified(bytes: &[u8]) -> Result<Self, ReplayError> {
        let trace = Self::from_binary_bytes(bytes)?;
        trace.verify_chain_integrity()?;
        Ok(trace)
    }
}

/// Encoded canonical `GFTREC01` binary frame with its chained 32-byte BLAKE3 digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedBinaryFrame {
    pub wire_bytes: Vec<u8>,
    pub frame_blake3: [u8; 32],
}

/// Decoded `GFTREC01` binary frame paired with its verified 32-byte BLAKE3 digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedBinaryFrame {
    pub frame: RecordedPortFrame,
    pub frame_blake3: [u8; 32],
}

fn encode_bin_str(buf: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    buf.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    buf.extend_from_slice(bytes);
}

fn port_kind_to_u8(port: HostPortKind) -> u8 {
    match port {
        HostPortKind::Http => 0,
        HostPortKind::Db => 1,
        HostPortKind::EventBus => 2,
        HostPortKind::MonotonicClock => 3,
        HostPortKind::Decimal => 4,
        HostPortKind::Crypto => 5,
        HostPortKind::Auth => 6,
    }
}

fn port_kind_from_u8(tag: u8) -> Option<HostPortKind> {
    match tag {
        0 => Some(HostPortKind::Http),
        1 => Some(HostPortKind::Db),
        2 => Some(HostPortKind::EventBus),
        3 => Some(HostPortKind::MonotonicClock),
        4 => Some(HostPortKind::Decimal),
        5 => Some(HostPortKind::Crypto),
        6 => Some(HostPortKind::Auth),
        _ => None,
    }
}

/// Encodes a single `RecordedPortFrame` (including `prio`, `node`, and chained BLAKE3 digest)
/// into canonical `GFTREC01` binary wire bytes.
pub fn encode_binary_frame(
    frame: &RecordedPortFrame,
    prev_blake3: &[u8; 32],
) -> EncodedBinaryFrame {
    let mut body = Vec::new();
    body.extend_from_slice(&frame.seq.to_be_bytes());
    body.extend_from_slice(&frame.logical_clock.to_be_bytes());
    body.push(frame.prio);
    body.extend_from_slice(&frame.node.to_be_bytes());
    body.push(port_kind_to_u8(frame.port));
    body.push(match frame.direction {
        PortDirection::Inbound => 0,
        PortDirection::Outbound => 1,
    });
    encode_bin_str(&mut body, &frame.operation);
    encode_bin_str(&mut body, &frame.correlation_id);
    body.extend_from_slice(&(frame.payload.len() as u32).to_be_bytes());
    for (k, v) in &frame.payload {
        encode_bin_str(&mut body, k);
        encode_bin_str(&mut body, v);
    }
    match &frame.outcome {
        PortOutcome::Ok => body.push(0),
        PortOutcome::Err { code, message } => {
            body.push(1);
            encode_bin_str(&mut body, code);
            encode_bin_str(&mut body, message);
        }
        PortOutcome::Fault(fault) => {
            body.push(2);
            match fault {
                PortFaultKind::Timeout => body.push(0),
                PortFaultKind::Disconnect => body.push(1),
                PortFaultKind::OutOfOrder {
                    expected_seq,
                    observed_seq,
                } => {
                    body.push(2);
                    body.extend_from_slice(&expected_seq.to_be_bytes());
                    body.extend_from_slice(&observed_seq.to_be_bytes());
                }
                PortFaultKind::HostPanic => body.push(3),
                PortFaultKind::CorruptPayload => body.push(4),
            }
        }
    }
    body.extend_from_slice(&frame.redacted_field_count.to_be_bytes());
    encode_bin_str(&mut body, &frame.prev_chain_sha256);
    encode_bin_str(&mut body, &frame.frame_sha256);
    body.extend_from_slice(&frame.frame_fnv1a.to_be_bytes());

    let mut hasher = blake3::Hasher::new_derive_key("gift.gftrec01.frame.v1");
    hasher.update(prev_blake3);
    hasher.update(&body);
    let frame_blake3 = *hasher.finalize().as_bytes();

    body.extend_from_slice(&frame_blake3);
    EncodedBinaryFrame {
        wire_bytes: body,
        frame_blake3,
    }
}

/// Decodes a single standalone `GFTREC01` binary frame and verifies its chained BLAKE3 digest.
pub fn decode_binary_frame(
    bytes: &[u8],
    prev_blake3: &[u8; 32],
) -> Result<DecodedBinaryFrame, ReplayError> {
    let mut reader = BinaryReader::new(bytes);
    let decoded = decode_binary_frame_from_reader(&mut reader, prev_blake3)?;
    if !reader.is_eof() {
        return Err(ReplayError::BinaryDecodeError {
            offset: reader.pos,
            message: "unexpected trailing bytes after binary frame".to_string(),
        });
    }
    Ok(decoded)
}

struct BinaryReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> BinaryReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], ReplayError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| ReplayError::BinaryDecodeError {
                offset: self.pos,
                message: "binary reader offset overflow".to_string(),
            })?;
        let slice =
            self.bytes
                .get(self.pos..end)
                .ok_or_else(|| ReplayError::BinaryDecodeError {
                    offset: self.pos,
                    message: format!("unexpected EOF reading {len} bytes"),
                })?;
        self.pos = end;
        Ok(slice)
    }

    fn read_exact_array<const N: usize>(&mut self) -> Result<[u8; N], ReplayError> {
        let slice = self.read_slice(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(slice);
        Ok(out)
    }

    fn read_u8(&mut self) -> Result<u8, ReplayError> {
        let [byte] = self.read_exact_array::<1>()?;
        Ok(byte)
    }

    fn read_u16(&mut self) -> Result<u16, ReplayError> {
        Ok(u16::from_be_bytes(self.read_exact_array::<2>()?))
    }

    fn read_u32(&mut self) -> Result<u32, ReplayError> {
        Ok(u32::from_be_bytes(self.read_exact_array::<4>()?))
    }

    fn read_u64(&mut self) -> Result<u64, ReplayError> {
        Ok(u64::from_be_bytes(self.read_exact_array::<8>()?))
    }

    fn read_str(&mut self) -> Result<String, ReplayError> {
        let len = self.read_u32()? as usize;
        let start = self.pos;
        let raw = self.read_slice(len)?;
        std::str::from_utf8(raw)
            .map(str::to_owned)
            .map_err(|_| ReplayError::BinaryDecodeError {
                offset: start,
                message: "invalid UTF-8 string in binary frame".to_string(),
            })
    }
}

fn decode_binary_frame_from_reader(
    reader: &mut BinaryReader<'_>,
    prev_blake3: &[u8; 32],
) -> Result<DecodedBinaryFrame, ReplayError> {
    let body_start = reader.pos;
    let seq = reader.read_u64()?;
    let logical_clock = reader.read_u64()?;
    let prio = reader.read_u8()?;
    let node = reader.read_u16()?;
    let port_tag = reader.read_u8()?;
    let port = port_kind_from_u8(port_tag).ok_or_else(|| ReplayError::BinaryDecodeError {
        offset: reader.pos.saturating_sub(1),
        message: format!("unknown HostPortKind tag {port_tag}"),
    })?;
    let dir_tag = reader.read_u8()?;
    let direction = match dir_tag {
        0 => PortDirection::Inbound,
        1 => PortDirection::Outbound,
        other => {
            return Err(ReplayError::BinaryDecodeError {
                offset: reader.pos.saturating_sub(1),
                message: format!("unknown PortDirection tag {other}"),
            });
        }
    };
    let operation = reader.read_str()?;
    let correlation_id = reader.read_str()?;
    let payload_len = reader.read_u32()? as usize;
    let mut payload = BTreeMap::new();
    for _ in 0..payload_len {
        let k = reader.read_str()?;
        let v = reader.read_str()?;
        payload.insert(k, v);
    }
    let outcome_tag = reader.read_u8()?;
    let outcome = match outcome_tag {
        0 => PortOutcome::Ok,
        1 => {
            let code = reader.read_str()?;
            let message = reader.read_str()?;
            PortOutcome::Err { code, message }
        }
        2 => {
            let fault_tag = reader.read_u8()?;
            let fault = match fault_tag {
                0 => PortFaultKind::Timeout,
                1 => PortFaultKind::Disconnect,
                2 => {
                    let expected_seq = reader.read_u64()?;
                    let observed_seq = reader.read_u64()?;
                    PortFaultKind::OutOfOrder {
                        expected_seq,
                        observed_seq,
                    }
                }
                3 => PortFaultKind::HostPanic,
                4 => PortFaultKind::CorruptPayload,
                other => {
                    return Err(ReplayError::BinaryDecodeError {
                        offset: reader.pos.saturating_sub(1),
                        message: format!("unknown PortFaultKind tag {other}"),
                    });
                }
            };
            PortOutcome::Fault(fault)
        }
        other => {
            return Err(ReplayError::BinaryDecodeError {
                offset: reader.pos.saturating_sub(1),
                message: format!("unknown PortOutcome tag {other}"),
            });
        }
    };
    let redacted_field_count = reader.read_u64()?;
    let prev_chain_sha256 = reader.read_str()?;
    let frame_sha256 = reader.read_str()?;
    let frame_fnv1a = reader.read_u64()?;
    let body_end = reader.pos;

    let frame_body =
        reader
            .bytes
            .get(body_start..body_end)
            .ok_or_else(|| ReplayError::BinaryDecodeError {
                offset: body_start,
                message: "invalid frame body slice".to_string(),
            })?;
    let frame_blake3 = reader.read_exact_array::<32>()?;

    let mut hasher = blake3::Hasher::new_derive_key("gift.gftrec01.frame.v1");
    hasher.update(prev_blake3);
    hasher.update(frame_body);
    let expected_blake3 = *hasher.finalize().as_bytes();
    if frame_blake3 != expected_blake3 {
        return Err(ReplayError::Blake3DigestMismatch {
            expected: bytes_to_hex(&expected_blake3),
            found: bytes_to_hex(&frame_blake3),
        });
    }

    Ok(DecodedBinaryFrame {
        frame: RecordedPortFrame {
            seq,
            logical_clock,
            prio,
            node,
            port,
            operation,
            direction,
            correlation_id,
            payload,
            outcome,
            redacted_field_count,
            prev_chain_sha256,
            frame_sha256,
            frame_fnv1a,
        },
        frame_blake3,
    })
}

// ============================================================================
// 4. GftRec01Recorder — Redacting Zone C Flight Recorder
// ============================================================================

/// Input parameters for [`GftRec01Recorder::record_port_event`].
#[derive(Debug, Clone)]
pub struct PortEventInput<'a> {
    pub logical_clock: u64,
    pub prio: u8,
    pub node: u16,
    pub port: HostPortKind,
    pub operation: String,
    pub direction: PortDirection,
    pub correlation_id: String,
    pub payload: &'a BTreeMap<String, String>,
    pub outcome: PortOutcome,
}

/// Production Zone C flight recorder that captures inbound/outbound port events,
/// enforces monotonic logical clocks, scrubs secrets to `"[REDACTED]"`, and
/// maintains a live chained SHA-256 + FNV-1a integrity digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GftRec01Recorder {
    trace: GftRec01Trace,
    last_logical_clock: u64,
    total_redactions: u64,
}

impl GftRec01Recorder {
    /// Creates a new recorder with the default `RedactionPolicy`
    /// (`secret`, `token`, `password`, `authorization` -> `"[REDACTED]"`).
    pub fn new(seed: u64) -> Self {
        Self::with_policy(seed, RedactionPolicy::default())
    }

    /// Creates a new recorder with a custom `RedactionPolicy`.
    pub fn with_policy(seed: u64, redaction_policy: RedactionPolicy) -> Self {
        let (chain_sha256, chain_fnv1a) =
            compute_genesis_digests(GFTREC01_MAGIC, GFTREC01_VERSION, seed, &redaction_policy);
        Self {
            trace: GftRec01Trace {
                magic: GFTREC01_MAGIC.to_string(),
                version: GFTREC01_VERSION,
                seed,
                redaction_policy,
                frames: Vec::new(),
                chain_sha256,
                chain_fnv1a,
            },
            last_logical_clock: 0,
            total_redactions: 0,
        }
    }

    /// Records a Zone C inbound port event (e.g., HTTP response, DB row/error,
    /// event bus delivery, or transport fault).
    pub fn record_inbound(
        &mut self,
        logical_clock: u64,
        port: HostPortKind,
        operation: impl Into<String>,
        correlation_id: impl Into<String>,
        payload: &BTreeMap<String, String>,
        outcome: PortOutcome,
    ) -> &RecordedPortFrame {
        self.record_port_event(PortEventInput {
            logical_clock,
            prio: 0,
            node: 0,
            port,
            operation: operation.into(),
            direction: PortDirection::Inbound,
            correlation_id: correlation_id.into(),
            payload,
            outcome,
        })
    }

    /// Records a Zone C outbound port event (e.g., HTTP request, DB query,
    /// event publish).
    pub fn record_outbound(
        &mut self,
        logical_clock: u64,
        port: HostPortKind,
        operation: impl Into<String>,
        correlation_id: impl Into<String>,
        payload: &BTreeMap<String, String>,
        outcome: PortOutcome,
    ) -> &RecordedPortFrame {
        self.record_port_event(PortEventInput {
            logical_clock,
            prio: 0,
            node: 0,
            port,
            operation: operation.into(),
            direction: PortDirection::Outbound,
            correlation_id: correlation_id.into(),
            payload,
            outcome,
        })
    }

    /// Records a Zone C port event, clamping `logical_clock` so frames remain
    /// monotonically non-decreasing, scrubbing all sensitive payload keys and
    /// inline credential fragments, and extending the chained SHA-256/FNV-1a digest.
    pub fn record_port_event(&mut self, input: PortEventInput<'_>) -> &RecordedPortFrame {
        let monotonic_clock = if input.logical_clock < self.last_logical_clock {
            self.last_logical_clock
        } else {
            input.logical_clock
        };
        self.last_logical_clock = monotonic_clock;

        let seq = self.trace.frames.len() as u64;
        let (scrubbed_payload, payload_hits) =
            self.trace.redaction_policy.scrub_payload(input.payload);
        let (scrubbed_outcome, outcome_hits) =
            self.trace.redaction_policy.scrub_outcome(input.outcome);
        let redacted_field_count = payload_hits.saturating_add(outcome_hits);
        self.total_redactions = self.total_redactions.saturating_add(redacted_field_count);

        let prev_chain_sha256 = self.trace.chain_sha256.clone();
        let prev_fnv1a = self.trace.chain_fnv1a;

        let (frame_sha256, frame_fnv1a) = compute_frame_digests(&FrameDigestInput {
            prev_sha256: &prev_chain_sha256,
            prev_fnv1a,
            seq,
            logical_clock: monotonic_clock,
            prio: input.prio,
            node: input.node,
            port: input.port,
            operation: &input.operation,
            direction: input.direction,
            correlation_id: &input.correlation_id,
            payload: &scrubbed_payload,
            outcome: &scrubbed_outcome,
            redacted_field_count,
        });

        let frame = RecordedPortFrame {
            seq,
            logical_clock: monotonic_clock,
            prio: input.prio,
            node: input.node,
            port: input.port,
            operation: input.operation,
            direction: input.direction,
            correlation_id: input.correlation_id,
            payload: scrubbed_payload,
            outcome: scrubbed_outcome,
            redacted_field_count,
            prev_chain_sha256,
            frame_sha256: frame_sha256.clone(),
            frame_fnv1a,
        };

        static EMPTY_FRAME: RecordedPortFrame = RecordedPortFrame {
            seq: 0,
            logical_clock: 0,
            prio: 0,
            node: 0,
            port: HostPortKind::Http,
            operation: String::new(),
            direction: PortDirection::Inbound,
            correlation_id: String::new(),
            payload: BTreeMap::new(),
            outcome: PortOutcome::Ok,
            redacted_field_count: 0,
            prev_chain_sha256: String::new(),
            frame_sha256: String::new(),
            frame_fnv1a: 0,
        };
        self.trace.chain_sha256 = frame_sha256;
        self.trace.chain_fnv1a = frame_fnv1a;
        self.trace.frames.push(frame);
        self.trace.frames.last().unwrap_or(&EMPTY_FRAME)
    }

    /// Returns a read-only reference to the accumulated `GftRec01Trace`.
    pub fn trace(&self) -> &GftRec01Trace {
        &self.trace
    }

    /// Consumes the recorder and returns the finalized `GftRec01Trace`.
    pub fn into_trace(self) -> GftRec01Trace {
        self.trace
    }

    /// Total number of sensitive keys/fragments redacted across all frames.
    pub fn total_redactions(&self) -> u64 {
        self.total_redactions
    }

    /// Produces deterministic, secret-free audit log lines for all recorded frames.
    pub fn format_audit_log(&self) -> Vec<String> {
        self.trace
            .frames
            .iter()
            .map(|frame| {
                let mut kv_parts = Vec::with_capacity(frame.payload.len());
                for (k, v) in &frame.payload {
                    kv_parts.push(format!("{k}={v}"));
                }
                let payload_summary = kv_parts.join(",");
                format!(
                    "seq={} tick={} dir={} port={} op={} corr={} outcome={:?} redacted={} payload={{{}}}",
                    frame.seq,
                    frame.logical_clock,
                    frame.direction,
                    frame.port,
                    frame.operation,
                    frame.correlation_id,
                    frame.outcome,
                    frame.redacted_field_count,
                    payload_summary
                )
            })
            .collect()
    }
}

// ============================================================================
// 5. TimeTravelReplayer — Single-Threaded Bit-Exact Deterministic Replay
// ============================================================================

/// Summary of a distributed fault reproduced during replay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayedFault {
    pub seq: u64,
    pub logical_clock: u64,
    pub port: HostPortKind,
    pub operation: String,
    pub correlation_id: String,
    pub fault_kind: PortFaultKind,
}

/// Bit-exact deterministic runtime state snapshot at a given replay cursor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayStateSnapshot {
    /// Number of frames applied (`0` = initial state before any frame).
    pub cursor: usize,
    /// Sequence number of the most recently applied frame (`None` at `cursor == 0`).
    pub current_seq: Option<u64>,
    /// Current logical clock tick.
    pub logical_clock: u64,
    /// Active outbound calls awaiting an inbound completion, keyed by `correlation_id`.
    pub in_flight_calls: BTreeMap<String, RecordedPortFrame>,
    /// Total completed inbound responses observed so far.
    pub completed_calls: u64,
    /// Per-port event counts observed so far.
    pub port_event_counts: BTreeMap<HostPortKind, u64>,
    /// Chronological list of distributed faults reproduced up to `cursor`.
    pub reproduced_faults: Vec<ReplayedFault>,
    /// Outcome of the most recently applied frame.
    pub last_outcome: Option<PortOutcome>,
    /// Bit-exact SHA-256 digest of this deterministic state snapshot.
    pub state_digest_sha256: String,
    /// Bit-exact 64-bit FNV-1a digest of this deterministic state snapshot.
    pub state_digest_fnv1a: u64,
}

impl ReplayStateSnapshot {
    fn initial(seed: u64) -> Self {
        let mut snap = Self {
            cursor: 0,
            current_seq: None,
            logical_clock: 0,
            in_flight_calls: BTreeMap::new(),
            completed_calls: 0,
            port_event_counts: BTreeMap::new(),
            reproduced_faults: Vec::new(),
            last_outcome: None,
            state_digest_sha256: String::new(),
            state_digest_fnv1a: FNV1A_OFFSET_BASIS,
        };
        snap.recompute_state_digests(seed);
        snap
    }

    fn apply_frame(&self, seed: u64, frame: &RecordedPortFrame) -> Self {
        let mut next = self.clone();
        next.cursor = self.cursor + 1;
        next.current_seq = Some(frame.seq);
        next.logical_clock = frame.logical_clock;
        *next.port_event_counts.entry(frame.port).or_insert(0) += 1;

        match frame.direction {
            PortDirection::Outbound => {
                next.in_flight_calls
                    .insert(frame.correlation_id.clone(), frame.clone());
            }
            PortDirection::Inbound => {
                next.in_flight_calls.remove(&frame.correlation_id);
                next.completed_calls = next.completed_calls.saturating_add(1);
            }
        }

        if let Some(fault_kind) = frame.outcome.fault_kind() {
            next.reproduced_faults.push(ReplayedFault {
                seq: frame.seq,
                logical_clock: frame.logical_clock,
                port: frame.port,
                operation: frame.operation.clone(),
                correlation_id: frame.correlation_id.clone(),
                fault_kind,
            });
        }

        next.last_outcome = Some(frame.outcome.clone());
        next.recompute_state_digests(seed);
        next
    }

    fn recompute_state_digests(&mut self, seed: u64) {
        let mut buf = Vec::new();
        buf.extend_from_slice(&seed.to_be_bytes());
        buf.extend_from_slice(&(self.cursor as u64).to_be_bytes());
        match self.current_seq {
            Some(seq) => {
                buf.push(1);
                buf.extend_from_slice(&seq.to_be_bytes());
            }
            None => buf.push(0),
        }
        buf.extend_from_slice(&self.logical_clock.to_be_bytes());
        buf.extend_from_slice(&self.completed_calls.to_be_bytes());

        buf.extend_from_slice(&(self.in_flight_calls.len() as u64).to_be_bytes());
        for (corr_id, frame) in &self.in_flight_calls {
            encode_len_prefixed_str(&mut buf, corr_id);
            buf.extend_from_slice(&frame.seq.to_be_bytes());
            encode_len_prefixed_str(&mut buf, &frame.frame_sha256);
        }

        buf.extend_from_slice(&(self.port_event_counts.len() as u64).to_be_bytes());
        for (&port, &count) in &self.port_event_counts {
            encode_len_prefixed_str(&mut buf, encode_port_kind(port));
            buf.extend_from_slice(&count.to_be_bytes());
        }

        buf.extend_from_slice(&(self.reproduced_faults.len() as u64).to_be_bytes());
        for fault in &self.reproduced_faults {
            buf.extend_from_slice(&fault.seq.to_be_bytes());
            buf.extend_from_slice(&fault.logical_clock.to_be_bytes());
            encode_len_prefixed_str(&mut buf, encode_port_kind(fault.port));
            encode_len_prefixed_str(&mut buf, &fault.operation);
            encode_len_prefixed_str(&mut buf, &fault.correlation_id);
            match fault.fault_kind {
                PortFaultKind::Timeout => buf.push(0),
                PortFaultKind::Disconnect => buf.push(1),
                PortFaultKind::OutOfOrder {
                    expected_seq,
                    observed_seq,
                } => {
                    buf.push(2);
                    buf.extend_from_slice(&expected_seq.to_be_bytes());
                    buf.extend_from_slice(&observed_seq.to_be_bytes());
                }
                PortFaultKind::HostPanic => buf.push(3),
                PortFaultKind::CorruptPayload => buf.push(4),
            }
        }

        self.state_digest_sha256 = sha256_hex(&buf);
        self.state_digest_fnv1a = fnv1a_64(&buf);
    }
}

/// Single-threaded, 100% bit-exact deterministic time-travel replay engine.
///
/// Validates trace chain integrity on construction and pre-computes deterministic
/// state checkpoints so `step_forward()`, `step_backward()`, `seek(seq)`, and
/// `run_until_fault()` are bit-identical across arbitrary forward/rewind traversals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeTravelReplayer {
    trace: GftRec01Trace,
    initial_snapshot: ReplayStateSnapshot,
    snapshots: Vec<ReplayStateSnapshot>,
    cursor: usize,
}

impl TimeTravelReplayer {
    /// Constructs a new `TimeTravelReplayer` after verifying the trace's full
    /// cryptographic and logical-clock chain integrity.
    pub fn new(trace: GftRec01Trace) -> Result<Self, ReplayError> {
        trace.verify_chain_integrity()?;

        let mut snapshots = Vec::with_capacity(trace.frames.len() + 1);
        let initial_snapshot = ReplayStateSnapshot::initial(trace.seed);
        let mut state = initial_snapshot.clone();
        snapshots.push(state.clone());

        for frame in &trace.frames {
            state = state.apply_frame(trace.seed, frame);
            snapshots.push(state.clone());
        }

        Ok(Self {
            trace,
            initial_snapshot,
            snapshots,
            cursor: 0,
        })
    }

    /// Advances replay by one frame and returns the newly applied frame, or
    /// `None` if already at the end of the trace.
    pub fn step_forward(&mut self) -> Option<&RecordedPortFrame> {
        let frame = self.trace.frames.get(self.cursor)?;
        self.cursor += 1;
        Some(frame)
    }

    /// Rewinds replay by one frame, restoring the exact bit-identical state
    /// prior to that frame, and returns the rewound frame (or `None` at `cursor == 0`).
    pub fn step_backward(&mut self) -> Option<&RecordedPortFrame> {
        let prev = self.cursor.checked_sub(1)?;
        let frame = self.trace.frames.get(prev)?;
        self.cursor = prev;
        Some(frame)
    }

    /// Seeks directly (forward or backward) so that frame `seq` is the most
    /// recently applied frame (`current_state().current_seq == Some(seq)`).
    pub fn seek(&mut self, seq: u64) -> Result<&ReplayStateSnapshot, ReplayError> {
        let total = self.trace.frames.len();
        let target_idx = match usize::try_from(seq) {
            Ok(idx) if idx < total => idx,
            _ => {
                return Err(ReplayError::SequenceOutOfBounds {
                    requested: seq,
                    total_frames: total,
                });
            }
        };
        let target_cursor = target_idx + 1;
        let snap = self
            .snapshots
            .get(target_cursor)
            .ok_or(ReplayError::SequenceOutOfBounds {
                requested: seq,
                total_frames: total,
            })?;
        self.cursor = target_cursor;
        Ok(snap)
    }

    /// Resets replay cursor back to the initial pre-frame state (`cursor == 0`).
    pub fn reset(&mut self) {
        self.cursor = 0;
    }

    /// Steps forward deterministically until the next distributed fault frame
    /// (`Timeout`, `Disconnect`, `OutOfOrder`, `HostPanic`, or `CorruptPayload`)
    /// is encountered, pausing at that frame and returning its `ReplayedFault`.
    /// Returns `None` if the end of the trace is reached without hitting a fault.
    pub fn run_until_fault(&mut self) -> Option<ReplayedFault> {
        while let Some(frame) = self.trace.frames.get(self.cursor) {
            self.cursor += 1;
            if let Some(fault_kind) = frame.outcome.fault_kind() {
                return Some(ReplayedFault {
                    seq: frame.seq,
                    logical_clock: frame.logical_clock,
                    port: frame.port,
                    operation: frame.operation.clone(),
                    correlation_id: frame.correlation_id.clone(),
                    fault_kind,
                });
            }
        }
        None
    }

    /// Returns the deterministic state snapshot at the current cursor.
    pub fn current_state(&self) -> &ReplayStateSnapshot {
        self.snapshots
            .get(self.cursor)
            .unwrap_or(&self.initial_snapshot)
    }

    /// Returns the current cursor (`0..=total_frames()`).
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Returns total number of recorded frames in the trace.
    pub fn total_frames(&self) -> usize {
        self.trace.frames.len()
    }

    /// Returns a read-only reference to the verified trace.
    pub fn trace(&self) -> &GftRec01Trace {
        &self.trace
    }

    /// Recomputes state strictly from scratch up to `target_cursor` (clamped to
    /// `total_frames()`) for independent bit-exact equivalence verification.
    pub fn recompute_state_from_scratch(&self, target_cursor: usize) -> ReplayStateSnapshot {
        let limit = target_cursor.min(self.trace.frames.len());
        let mut state = ReplayStateSnapshot::initial(self.trace.seed);
        for frame in self.trace.frames.iter().take(limit) {
            state = state.apply_frame(self.trace.seed, frame);
        }
        state
    }
}

// ============================================================================
// 6. Self-Contained Deterministic JSON Codec (Zero External Dependencies)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum JsonValue {
    Null,
    Bool(bool),
    U64(u64),
    Str(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

fn write_json_string(out: &mut String, s: &str) {
    out.push('\u{22}');
    for ch in s.chars() {
        match ch {
            '\u{22}' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let code = c as u32;
                let _ = fmt::write(out, format_args!("\\u{code:04x}"));
            }
            c => out.push(c),
        }
    }
    out.push('\u{22}');
}

fn write_json_value(out: &mut String, value: &JsonValue) {
    match value {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonValue::U64(n) => {
            let _ = fmt::write(out, format_args!("{n}"));
        }
        JsonValue::Str(s) => write_json_string(out, s),
        JsonValue::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_json_value(out, item);
            }
            out.push(']');
        }
        JsonValue::Object(map) => {
            out.push('{');
            for (idx, (k, v)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_json_string(out, k);
                out.push(':');
                write_json_value(out, v);
            }
            out.push('}');
        }
    }
}

fn outcome_to_json_value(outcome: &PortOutcome) -> JsonValue {
    match outcome {
        PortOutcome::Ok => JsonValue::Str("Ok".to_string()),
        PortOutcome::Err { code, message } => {
            let mut inner = BTreeMap::new();
            inner.insert("code".to_string(), JsonValue::Str(code.clone()));
            inner.insert("message".to_string(), JsonValue::Str(message.clone()));
            let mut outer = BTreeMap::new();
            outer.insert("Err".to_string(), JsonValue::Object(inner));
            JsonValue::Object(outer)
        }
        PortOutcome::Fault(fault) => {
            let fault_val = match fault {
                PortFaultKind::Timeout => JsonValue::Str("Timeout".to_string()),
                PortFaultKind::Disconnect => JsonValue::Str("Disconnect".to_string()),
                PortFaultKind::OutOfOrder {
                    expected_seq,
                    observed_seq,
                } => {
                    let mut inner = BTreeMap::new();
                    inner.insert("expected_seq".to_string(), JsonValue::U64(*expected_seq));
                    inner.insert("observed_seq".to_string(), JsonValue::U64(*observed_seq));
                    let mut wrapper = BTreeMap::new();
                    wrapper.insert("OutOfOrder".to_string(), JsonValue::Object(inner));
                    JsonValue::Object(wrapper)
                }
                PortFaultKind::HostPanic => JsonValue::Str("HostPanic".to_string()),
                PortFaultKind::CorruptPayload => JsonValue::Str("CorruptPayload".to_string()),
            };
            let mut outer = BTreeMap::new();
            outer.insert("Fault".to_string(), fault_val);
            JsonValue::Object(outer)
        }
    }
}

fn trace_to_json_value(trace: &GftRec01Trace) -> JsonValue {
    let mut policy_obj = BTreeMap::new();
    policy_obj.insert(
        "redact_inline_credentials".to_string(),
        JsonValue::Bool(trace.redaction_policy.redact_inline_credentials),
    );
    policy_obj.insert(
        "replacement".to_string(),
        JsonValue::Str(trace.redaction_policy.replacement.clone()),
    );
    policy_obj.insert(
        "sensitive_keys".to_string(),
        JsonValue::Array(
            trace
                .redaction_policy
                .sensitive_keys
                .iter()
                .cloned()
                .map(JsonValue::Str)
                .collect(),
        ),
    );

    let mut frames_arr = Vec::with_capacity(trace.frames.len());
    for frame in &trace.frames {
        let mut payload_obj = BTreeMap::new();
        for (k, v) in &frame.payload {
            payload_obj.insert(k.clone(), JsonValue::Str(v.clone()));
        }

        let mut frame_obj = BTreeMap::new();
        frame_obj.insert(
            "correlation_id".to_string(),
            JsonValue::Str(frame.correlation_id.clone()),
        );
        frame_obj.insert(
            "direction".to_string(),
            JsonValue::Str(encode_direction(frame.direction).to_string()),
        );
        frame_obj.insert("frame_fnv1a".to_string(), JsonValue::U64(frame.frame_fnv1a));
        frame_obj.insert(
            "frame_sha256".to_string(),
            JsonValue::Str(frame.frame_sha256.clone()),
        );
        frame_obj.insert(
            "logical_clock".to_string(),
            JsonValue::U64(frame.logical_clock),
        );
        frame_obj.insert("node".to_string(), JsonValue::U64(u64::from(frame.node)));
        frame_obj.insert("prio".to_string(), JsonValue::U64(u64::from(frame.prio)));
        frame_obj.insert(
            "operation".to_string(),
            JsonValue::Str(frame.operation.clone()),
        );
        frame_obj.insert("outcome".to_string(), outcome_to_json_value(&frame.outcome));
        frame_obj.insert("payload".to_string(), JsonValue::Object(payload_obj));
        frame_obj.insert(
            "port".to_string(),
            JsonValue::Str(encode_port_kind(frame.port).to_string()),
        );
        frame_obj.insert(
            "prev_chain_sha256".to_string(),
            JsonValue::Str(frame.prev_chain_sha256.clone()),
        );
        frame_obj.insert(
            "redacted_field_count".to_string(),
            JsonValue::U64(frame.redacted_field_count),
        );
        frame_obj.insert("seq".to_string(), JsonValue::U64(frame.seq));
        frames_arr.push(JsonValue::Object(frame_obj));
    }

    let mut root = BTreeMap::new();
    root.insert("chain_fnv1a".to_string(), JsonValue::U64(trace.chain_fnv1a));
    root.insert(
        "chain_sha256".to_string(),
        JsonValue::Str(trace.chain_sha256.clone()),
    );
    root.insert("frames".to_string(), JsonValue::Array(frames_arr));
    root.insert("magic".to_string(), JsonValue::Str(trace.magic.clone()));
    root.insert(
        "redaction_policy".to_string(),
        JsonValue::Object(policy_obj),
    );
    root.insert("seed".to_string(), JsonValue::U64(trace.seed));
    root.insert(
        "version".to_string(),
        JsonValue::U64(u64::from(trace.version)),
    );
    JsonValue::Object(root)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\n' | b'\r' | b'\t') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn err(&self, message: impl Into<String>) -> ReplayError {
        ReplayError::JsonParseError {
            offset: self.pos,
            message: message.into(),
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, ReplayError> {
        self.skip_whitespace();
        let Some(b) = self.peek() else {
            return Err(self.err("unexpected end of JSON input"));
        };
        match b {
            b'\x22' => self.parse_string().map(JsonValue::Str),
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b't' => self.expect_literal(b"true", JsonValue::Bool(true)),
            b'f' => self.expect_literal(b"false", JsonValue::Bool(false)),
            b'n' => self.expect_literal(b"null", JsonValue::Null),
            b'0'..=b'9' => self.parse_u64().map(JsonValue::U64),
            other => Err(self.err(format!("unexpected byte 0x{other:02x}"))),
        }
    }

    fn expect_literal(&mut self, lit: &[u8], val: JsonValue) -> Result<JsonValue, ReplayError> {
        if self
            .bytes
            .get(self.pos..)
            .is_some_and(|rest| rest.starts_with(lit))
        {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(self.err("invalid JSON literal"))
        }
    }

    fn parse_u64(&mut self) -> Result<u64, ReplayError> {
        let start = self.pos;
        let mut acc: u64 = 0;
        let mut saw_digit = false;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                saw_digit = true;
                let digit = u64::from(b - b'0');
                acc = acc
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(digit))
                    .ok_or_else(|| self.err("u64 integer overflow"))?;
                self.pos += 1;
            } else {
                break;
            }
        }
        if !saw_digit {
            return Err(ReplayError::JsonParseError {
                offset: start,
                message: "expected unsigned integer".to_string(),
            });
        }
        Ok(acc)
    }

    fn parse_hex4(&mut self) -> Result<u16, ReplayError> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let Some(b) = self.peek() else {
                return Err(self.err("incomplete \\uXXXX escape"));
            };
            let nibble = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => return Err(self.err("invalid hex digit in \\uXXXX escape")),
            };
            value = (value << 4) | nibble;
            self.pos += 1;
        }
        Ok(value)
    }

    fn parse_string(&mut self) -> Result<String, ReplayError> {
        if self.peek() != Some(b'\x22') {
            return Err(self.err("expected '\"'"));
        }
        self.pos += 1;
        let mut out = String::new();

        while let Some(b) = self.peek() {
            match b {
                b'\x22' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let Some(esc) = self.peek() else {
                        return Err(self.err("unterminated escape sequence"));
                    };
                    self.pos += 1;
                    match esc {
                        b'\x22' => out.push('\u{22}'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{08}'),
                        b'f' => out.push('\u{0C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            let ch = char::from_u32(u32::from(code))
                                .ok_or_else(|| self.err("invalid unicode scalar in \\uXXXX"))?;
                            out.push(ch);
                        }
                        _ => return Err(self.err("unsupported string escape")),
                    }
                }
                _ => {
                    let slice = self
                        .bytes
                        .get(self.pos..)
                        .ok_or_else(|| self.err("unexpected end of JSON string"))?;
                    let rest = std::str::from_utf8(slice)
                        .map_err(|_| self.err("invalid UTF-8 in JSON string"))?;
                    let Some(ch) = rest.chars().next() else {
                        return Err(self.err("unexpected end of JSON string"));
                    };
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }

        Err(self.err("unterminated JSON string"))
    }

    fn parse_array(&mut self) -> Result<JsonValue, ReplayError> {
        self.pos += 1; // skip '['
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            let item = self.parse_value()?;
            items.push(item);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return Err(self.err("expected ',' or ']' in JSON array")),
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, ReplayError> {
        self.pos += 1; // skip '{'
        let mut map = BTreeMap::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_whitespace();
            let key = self.parse_string()?;
            self.skip_whitespace();
            if self.peek() != Some(b':') {
                return Err(self.err("expected ':' after object key"));
            }
            self.pos += 1;
            let value = self.parse_value()?;
            map.insert(key, value);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(map));
                }
                _ => return Err(self.err("expected ',' or '}' in JSON object")),
            }
        }
    }
}

fn json_err(message: impl Into<String>) -> ReplayError {
    ReplayError::JsonParseError {
        offset: 0,
        message: message.into(),
    }
}

fn expect_obj<'a>(
    val: &'a JsonValue,
    ctx: &str,
) -> Result<&'a BTreeMap<String, JsonValue>, ReplayError> {
    match val {
        JsonValue::Object(map) => Ok(map),
        _ => Err(json_err(format!("expected JSON object for {ctx}"))),
    }
}

fn expect_str<'a>(val: &'a JsonValue, ctx: &str) -> Result<&'a str, ReplayError> {
    match val {
        JsonValue::Str(s) => Ok(s.as_str()),
        _ => Err(json_err(format!("expected JSON string for {ctx}"))),
    }
}

fn expect_u64(val: &JsonValue, ctx: &str) -> Result<u64, ReplayError> {
    match val {
        JsonValue::U64(n) => Ok(*n),
        _ => Err(json_err(format!("expected JSON u64 for {ctx}"))),
    }
}

fn expect_bool(val: &JsonValue, ctx: &str) -> Result<bool, ReplayError> {
    match val {
        JsonValue::Bool(b) => Ok(*b),
        _ => Err(json_err(format!("expected JSON bool for {ctx}"))),
    }
}

fn expect_arr<'a>(val: &'a JsonValue, ctx: &str) -> Result<&'a [JsonValue], ReplayError> {
    match val {
        JsonValue::Array(arr) => Ok(arr.as_slice()),
        _ => Err(json_err(format!("expected JSON array for {ctx}"))),
    }
}

fn get_field<'a>(
    obj: &'a BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<&'a JsonValue, ReplayError> {
    obj.get(key)
        .ok_or_else(|| json_err(format!("missing required JSON field '{key}'")))
}

fn outcome_from_json_value(val: &JsonValue) -> Result<PortOutcome, ReplayError> {
    match val {
        JsonValue::Str(s) if s == "Ok" => Ok(PortOutcome::Ok),
        JsonValue::Object(map) => {
            if let Some(err_val) = map.get("Err") {
                let err_obj = expect_obj(err_val, "outcome.Err")?;
                let code = expect_str(get_field(err_obj, "code")?, "outcome.Err.code")?.to_string();
                let message =
                    expect_str(get_field(err_obj, "message")?, "outcome.Err.message")?.to_string();
                Ok(PortOutcome::Err { code, message })
            } else if let Some(fault_val) = map.get("Fault") {
                let fault = match fault_val {
                    JsonValue::Str(s) => match s.as_str() {
                        "Timeout" => PortFaultKind::Timeout,
                        "Disconnect" => PortFaultKind::Disconnect,
                        "HostPanic" => PortFaultKind::HostPanic,
                        "CorruptPayload" => PortFaultKind::CorruptPayload,
                        other => {
                            return Err(json_err(format!("unknown fault kind '{other}'")));
                        }
                    },
                    JsonValue::Object(fmap) => {
                        let ooo_val = fmap
                            .get("OutOfOrder")
                            .ok_or_else(|| json_err("expected OutOfOrder fault object"))?;
                        let ooo_obj = expect_obj(ooo_val, "Fault.OutOfOrder")?;
                        let expected_seq = expect_u64(
                            get_field(ooo_obj, "expected_seq")?,
                            "Fault.OutOfOrder.expected_seq",
                        )?;
                        let observed_seq = expect_u64(
                            get_field(ooo_obj, "observed_seq")?,
                            "Fault.OutOfOrder.observed_seq",
                        )?;
                        PortFaultKind::OutOfOrder {
                            expected_seq,
                            observed_seq,
                        }
                    }
                    _ => return Err(json_err("invalid Fault variant encoding")),
                };
                Ok(PortOutcome::Fault(fault))
            } else {
                Err(json_err("unknown PortOutcome object variant"))
            }
        }
        _ => Err(json_err("invalid PortOutcome JSON encoding")),
    }
}

fn trace_from_json_value(val: &JsonValue) -> Result<GftRec01Trace, ReplayError> {
    let root = expect_obj(val, "GftRec01Trace")?;
    let magic = expect_str(get_field(root, "magic")?, "magic")?.to_string();
    let version_u64 = expect_u64(get_field(root, "version")?, "version")?;
    let version = u32::try_from(version_u64).map_err(|_| json_err("version exceeds u32"))?;
    let seed = expect_u64(get_field(root, "seed")?, "seed")?;
    let chain_sha256 = expect_str(get_field(root, "chain_sha256")?, "chain_sha256")?.to_string();
    let chain_fnv1a = expect_u64(get_field(root, "chain_fnv1a")?, "chain_fnv1a")?;

    let policy_obj = expect_obj(get_field(root, "redaction_policy")?, "redaction_policy")?;
    let replacement = expect_str(
        get_field(policy_obj, "replacement")?,
        "redaction_policy.replacement",
    )?
    .to_string();
    let redact_inline_credentials = expect_bool(
        get_field(policy_obj, "redact_inline_credentials")?,
        "redaction_policy.redact_inline_credentials",
    )?;
    let keys_arr = expect_arr(
        get_field(policy_obj, "sensitive_keys")?,
        "redaction_policy.sensitive_keys",
    )?;
    let mut sensitive_keys = BTreeSet::new();
    for item in keys_arr {
        sensitive_keys.insert(expect_str(item, "sensitive_keys[]")?.to_string());
    }

    let frames_arr = expect_arr(get_field(root, "frames")?, "frames")?;
    let mut frames = Vec::with_capacity(frames_arr.len());
    for item in frames_arr {
        let fobj = expect_obj(item, "frames[]")?;
        let seq = expect_u64(get_field(fobj, "seq")?, "frame.seq")?;
        let logical_clock = expect_u64(get_field(fobj, "logical_clock")?, "frame.logical_clock")?;
        let prio = match fobj.get("prio") {
            Some(v) => u8::try_from(expect_u64(v, "frame.prio")?)
                .map_err(|_| json_err("frame.prio exceeds u8"))?,
            None => 0,
        };
        let node = match fobj.get("node") {
            Some(v) => u16::try_from(expect_u64(v, "frame.node")?)
                .map_err(|_| json_err("frame.node exceeds u16"))?,
            None => 0,
        };
        let port_str = expect_str(get_field(fobj, "port")?, "frame.port")?;
        let port = decode_port_kind(port_str)
            .ok_or_else(|| json_err(format!("unknown HostPortKind '{port_str}'")))?;
        let operation = expect_str(get_field(fobj, "operation")?, "frame.operation")?.to_string();
        let dir_str = expect_str(get_field(fobj, "direction")?, "frame.direction")?;
        let direction = match dir_str {
            "Inbound" => PortDirection::Inbound,
            "Outbound" => PortDirection::Outbound,
            other => return Err(json_err(format!("unknown PortDirection '{other}'"))),
        };
        let correlation_id =
            expect_str(get_field(fobj, "correlation_id")?, "frame.correlation_id")?.to_string();

        let payload_obj = expect_obj(get_field(fobj, "payload")?, "frame.payload")?;
        let mut payload = BTreeMap::new();
        for (k, v) in payload_obj {
            payload.insert(k.clone(), expect_str(v, "frame.payload[]")?.to_string());
        }

        let outcome = outcome_from_json_value(get_field(fobj, "outcome")?)?;
        let redacted_field_count = expect_u64(
            get_field(fobj, "redacted_field_count")?,
            "frame.redacted_field_count",
        )?;
        let prev_chain_sha256 = expect_str(
            get_field(fobj, "prev_chain_sha256")?,
            "frame.prev_chain_sha256",
        )?
        .to_string();
        let frame_sha256 =
            expect_str(get_field(fobj, "frame_sha256")?, "frame.frame_sha256")?.to_string();
        let frame_fnv1a = expect_u64(get_field(fobj, "frame_fnv1a")?, "frame.frame_fnv1a")?;

        frames.push(RecordedPortFrame {
            seq,
            logical_clock,
            prio,
            node,
            port,
            operation,
            direction,
            correlation_id,
            payload,
            outcome,
            redacted_field_count,
            prev_chain_sha256,
            frame_sha256,
            frame_fnv1a,
        });
    }

    Ok(GftRec01Trace {
        magic,
        version,
        seed,
        redaction_policy: RedactionPolicy {
            sensitive_keys,
            replacement,
            redact_inline_credentials,
        },
        frames,
        chain_sha256,
        chain_fnv1a,
    })
}

// ============================================================================
// 7. Comprehensive Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_payload(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        for (k, v) in entries {
            map.insert((*k).to_string(), (*v).to_string());
        }
        map
    }

    #[test]
    fn sha256_matches_nist_test_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn recorder_redacts_all_sensitive_keys_and_inline_secrets_zero_leak() {
        let mut recorder = GftRec01Recorder::new(0xDEAD_BEEF_CAFE_0001);

        let raw_outbound = sample_payload(&[
            ("Authorization", "Bearer eyJhbGciOiJIUzI1NiJ9.supersecret"),
            ("client_secret", "sk_live_99999999"),
            ("access_token", "tok_live_abcdef"),
            ("db_password", "hunter2_ultra_secret"),
            ("order_id", "ord-42"),
            (
                "debug_note",
                "auth header Bearer topsecret_inline token=inline_tok_123",
            ),
        ]);

        recorder.record_outbound(
            10,
            HostPortKind::Http,
            "POST /v1/payments/charge",
            "corr-001",
            &raw_outbound,
            PortOutcome::Ok,
        );

        let raw_inbound = sample_payload(&[("status", "500")]);
        recorder.record_inbound(
            15,
            HostPortKind::Http,
            "POST /v1/payments/charge",
            "corr-001",
            &raw_inbound,
            PortOutcome::Err {
                code: "UPSTREAM_AUTH".to_string(),
                message: "rejected password=raw_pw_leak secret:raw_sec_leak".to_string(),
            },
        );

        let trace = recorder.trace();
        assert_eq!(trace.magic, GFTREC01_MAGIC);
        assert_eq!(trace.version, GFTREC01_VERSION);
        assert!(trace.verify_chain_integrity().is_ok());

        // Verify redacted payload values.
        let f0 = &trace.frames[0];
        assert_eq!(
            f0.payload.get("Authorization").map(String::as_str),
            Some(REDACTED_SENTINEL)
        );
        assert_eq!(
            f0.payload.get("client_secret").map(String::as_str),
            Some(REDACTED_SENTINEL)
        );
        assert_eq!(
            f0.payload.get("access_token").map(String::as_str),
            Some(REDACTED_SENTINEL)
        );
        assert_eq!(
            f0.payload.get("db_password").map(String::as_str),
            Some(REDACTED_SENTINEL)
        );
        assert_eq!(
            f0.payload.get("order_id").map(String::as_str),
            Some("ord-42")
        );
        assert!(f0.redacted_field_count >= 6);

        // Verify zero secret leakage in both serialized JSON and formatted audit logs.
        let serialized = trace.to_deterministic_json();
        let audit_logs = recorder.format_audit_log().join("\n");
        for leaked in [
            "eyJhbGciOiJIUzI1NiJ9.supersecret",
            "sk_live_99999999",
            "tok_live_abcdef",
            "hunter2_ultra_secret",
            "topsecret_inline",
            "inline_tok_123",
            "raw_pw_leak",
            "raw_sec_leak",
        ] {
            assert!(
                !serialized.contains(leaked),
                "trace JSON leaked secret material: {leaked}"
            );
            assert!(
                !audit_logs.contains(leaked),
                "audit log leaked secret material: {leaked}"
            );
        }
    }

    #[test]
    fn time_travel_replayer_forward_backward_seek_and_run_until_fault_bit_exact() {
        let mut recorder = GftRec01Recorder::new(0x1234_5678_9ABC_DEF0);

        // seq 0: outbound DB write
        recorder.record_outbound(
            100,
            HostPortKind::Db,
            "db.tx.begin",
            "tx-1",
            &sample_payload(&[("shard", "s0")]),
            PortOutcome::Ok,
        );
        // seq 1: inbound DB ok
        recorder.record_inbound(
            105,
            HostPortKind::Db,
            "db.tx.begin",
            "tx-1",
            &sample_payload(&[("tx_id", "9001")]),
            PortOutcome::Ok,
        );
        // seq 2: outbound HTTP payment call
        recorder.record_outbound(
            110,
            HostPortKind::Http,
            "POST /v1/wire",
            "wire-7",
            &sample_payload(&[("amount", "5000")]),
            PortOutcome::Ok,
        );
        // seq 3: inbound Timeout fault
        recorder.record_inbound(
            140,
            HostPortKind::Http,
            "POST /v1/wire",
            "wire-7",
            &sample_payload(&[("elapsed_ms", "30000")]),
            PortOutcome::Fault(PortFaultKind::Timeout),
        );
        // seq 4: outbound EventBus publish
        recorder.record_outbound(
            145,
            HostPortKind::EventBus,
            "events.publish",
            "evt-9",
            &sample_payload(&[("topic", "settlement")]),
            PortOutcome::Ok,
        );
        // seq 5: inbound Disconnect fault
        recorder.record_inbound(
            150,
            HostPortKind::EventBus,
            "events.publish",
            "evt-9",
            &sample_payload(&[("broker", "b2")]),
            PortOutcome::Fault(PortFaultKind::Disconnect),
        );
        // seq 6: inbound OutOfOrder fault
        recorder.record_inbound(
            160,
            HostPortKind::EventBus,
            "events.consume",
            "evt-10",
            &sample_payload(&[("partition", "3")]),
            PortOutcome::Fault(PortFaultKind::OutOfOrder {
                expected_seq: 42,
                observed_seq: 44,
            }),
        );

        let trace = recorder.into_trace();
        let mut replayer = TimeTravelReplayer::new(trace).expect("valid trace must load");
        assert_eq!(replayer.cursor(), 0);
        assert_eq!(replayer.total_frames(), 7);

        // Run until first fault (Timeout at seq 3).
        let fault1 = replayer.run_until_fault().expect("must hit Timeout fault");
        assert_eq!(fault1.seq, 3);
        assert_eq!(fault1.fault_kind, PortFaultKind::Timeout);
        assert_eq!(replayer.cursor(), 4);
        let state_at_fault1 = replayer.current_state().clone();

        // Continue to second fault (Disconnect at seq 5).
        let fault2 = replayer
            .run_until_fault()
            .expect("must hit Disconnect fault");
        assert_eq!(fault2.seq, 5);
        assert_eq!(fault2.fault_kind, PortFaultKind::Disconnect);
        assert_eq!(replayer.cursor(), 6);

        // Continue to third fault (OutOfOrder at seq 6).
        let fault3 = replayer
            .run_until_fault()
            .expect("must hit OutOfOrder fault");
        assert_eq!(fault3.seq, 6);
        assert_eq!(
            fault3.fault_kind,
            PortFaultKind::OutOfOrder {
                expected_seq: 42,
                observed_seq: 44,
            }
        );
        assert_eq!(replayer.cursor(), 7);
        assert!(replayer.run_until_fault().is_none());

        // Step backward 3 times back to cursor 4 (seq 3) and assert 100% bit-exact state.
        let rewound_6 = replayer.step_backward().expect("rewind seq 6");
        assert_eq!(rewound_6.seq, 6);
        let rewound_5 = replayer.step_backward().expect("rewind seq 5");
        assert_eq!(rewound_5.seq, 5);
        let rewound_4 = replayer.step_backward().expect("rewind seq 4");
        assert_eq!(rewound_4.seq, 4);

        assert_eq!(replayer.cursor(), 4);
        assert_eq!(replayer.current_state(), &state_at_fault1);
        assert_eq!(
            replayer.current_state(),
            &replayer.recompute_state_from_scratch(4)
        );

        // Seek backward to seq 0, then forward to seq 2, verifying in-flight call tracking.
        let s0 = replayer.seek(0).expect("seek seq 0").clone();
        assert_eq!(s0.current_seq, Some(0));
        assert!(s0.in_flight_calls.contains_key("tx-1"));
        assert_eq!(s0, replayer.recompute_state_from_scratch(1));

        let s2 = replayer.seek(2).expect("seek seq 2").clone();
        assert_eq!(s2.current_seq, Some(2));
        assert!(!s2.in_flight_calls.contains_key("tx-1"));
        assert!(s2.in_flight_calls.contains_key("wire-7"));

        // Step forward one step from seq 2 -> seq 3 and confirm bit-exact equality with initial run.
        let stepped = replayer.step_forward().expect("step to seq 3");
        assert_eq!(stepped.seq, 3);
        assert_eq!(replayer.current_state(), &state_at_fault1);

        // Out-of-bounds seek must return SequenceOutOfBounds.
        assert_eq!(
            replayer.seek(99),
            Err(ReplayError::SequenceOutOfBounds {
                requested: 99,
                total_frames: 7,
            })
        );
    }

    #[test]
    fn deterministic_json_roundtrip_and_serde_interop() {
        let mut recorder = GftRec01Recorder::new(777);
        recorder.record_outbound(
            1,
            HostPortKind::Auth,
            "auth.verify",
            "auth-1",
            &sample_payload(&[
                ("authorization", "Bearer secret-jwt"),
                ("tenant", "acme\"corp\\01\nline2"),
            ]),
            PortOutcome::Ok,
        );
        recorder.record_inbound(
            2,
            HostPortKind::Auth,
            "auth.verify",
            "auth-1",
            &sample_payload(&[("subject", "user-7")]),
            PortOutcome::Fault(PortFaultKind::OutOfOrder {
                expected_seq: 1,
                observed_seq: 3,
            }),
        );

        let trace = recorder.into_trace();
        let json_a = trace.to_deterministic_json();
        let json_b = trace.to_deterministic_json();
        assert_eq!(json_a, json_b, "deterministic JSON must be byte-identical");

        let parsed = GftRec01Trace::from_deterministic_json_verified(&json_a)
            .expect("verified JSON round-trip must succeed");
        assert_eq!(parsed, trace);

        // Verify 100% interoperability with serde_json.
        let serde_parsed: GftRec01Trace =
            serde_json::from_str(&json_a).expect("serde_json must parse deterministic JSON");
        assert_eq!(serde_parsed, trace);
    }

    #[test]
    fn verify_chain_integrity_detects_tampering_and_clock_regression() {
        let mut recorder = GftRec01Recorder::new(42);
        recorder.record_outbound(
            10,
            HostPortKind::Http,
            "GET /health",
            "c-1",
            &sample_payload(&[("host", "api.internal")]),
            PortOutcome::Ok,
        );
        recorder.record_inbound(
            20,
            HostPortKind::Http,
            "GET /health",
            "c-1",
            &sample_payload(&[("status", "200")]),
            PortOutcome::Ok,
        );

        let valid_trace = recorder.into_trace();
        assert!(valid_trace.verify_chain_integrity().is_ok());

        // 1. Tamper with magic header.
        let mut bad_magic = valid_trace.clone();
        bad_magic.magic = "TAMPERED".to_string();
        assert!(matches!(
            bad_magic.verify_chain_integrity(),
            Err(ReplayError::InvalidMagic { .. })
        ));

        // 2. Tamper with payload inside frame 0.
        let mut bad_payload = valid_trace.clone();
        bad_payload.frames[0]
            .payload
            .insert("host".to_string(), "evil.example".to_string());
        assert!(matches!(
            bad_payload.verify_chain_integrity(),
            Err(ReplayError::FrameSha256Mismatch { seq: 0, .. })
        ));
        assert!(TimeTravelReplayer::new(bad_payload).is_err());

        // 3. Tamper with logical clock monotonicity.
        let mut bad_clock = valid_trace.clone();
        bad_clock.frames[1].logical_clock = 5;
        assert!(matches!(
            bad_clock.verify_chain_integrity(),
            Err(ReplayError::NonMonotonicLogicalClock {
                seq: 1,
                previous_clock: 10,
                observed_clock: 5,
            })
        ));

        // 4. Tamper with final FNV-1a chain digest.
        let mut bad_fnv = valid_trace;
        bad_fnv.chain_fnv1a ^= 1;
        assert!(matches!(
            bad_fnv.verify_chain_integrity(),
            Err(ReplayError::TraceChainFnv1aMismatch { .. })
        ));
    }

    #[test]
    fn recorder_clamps_regressing_logical_clocks_monotonically() {
        let mut recorder = GftRec01Recorder::new(99);
        recorder.record_outbound(
            50,
            HostPortKind::MonotonicClock,
            "time.now",
            "clk-1",
            &BTreeMap::new(),
            PortOutcome::Ok,
        );
        recorder.record_inbound(
            30, // regressing clock must be clamped to 50
            HostPortKind::MonotonicClock,
            "time.now",
            "clk-1",
            &BTreeMap::new(),
            PortOutcome::Ok,
        );

        let trace = recorder.into_trace();
        assert_eq!(trace.frames[0].logical_clock, 50);
        assert_eq!(trace.frames[1].logical_clock, 50);
        assert!(trace.verify_chain_integrity().is_ok());
    }

    #[test]
    fn binary_frame_codec_roundtrip_preserves_prio_node_and_detects_blake3_tampering() {
        let mut recorder = GftRec01Recorder::new(0x55AA_1234);
        let payload = sample_payload(&[("order_id", "ord-99"), ("token", "secret-val")]);
        recorder.record_port_event(PortEventInput {
            logical_clock: 100,
            prio: 3,
            node: 7,
            port: HostPortKind::Http,
            operation: "POST /v1/settle".to_string(),
            direction: PortDirection::Outbound,
            correlation_id: "corr-bin-1".to_string(),
            payload: &payload,
            outcome: PortOutcome::Ok,
        });
        recorder.record_port_event(PortEventInput {
            logical_clock: 120,
            prio: 1,
            node: 12,
            port: HostPortKind::EventBus,
            operation: "events.consume".to_string(),
            direction: PortDirection::Inbound,
            correlation_id: "corr-bin-1".to_string(),
            payload: &sample_payload(&[("partition", "2")]),
            outcome: PortOutcome::Fault(PortFaultKind::OutOfOrder {
                expected_seq: 10,
                observed_seq: 11,
            }),
        });

        let trace = recorder.into_trace();
        let bin = trace.to_binary_bytes();
        assert_eq!(&bin[..8], &GFTREC01_BINARY_MAGIC);

        let decoded = GftRec01Trace::from_binary_bytes_verified(&bin)
            .expect("binary GFTREC01 round-trip must succeed");
        assert_eq!(decoded, trace);
        assert_eq!(decoded.frames[0].prio, 3);
        assert_eq!(decoded.frames[0].node, 7);
        assert_eq!(decoded.frames[1].prio, 1);
        assert_eq!(decoded.frames[1].node, 12);

        // Standalone binary frame round-trip
        let prev = [0xABu8; 32];
        let enc_frame = encode_binary_frame(&trace.frames[0], &prev);
        let dec_frame = decode_binary_frame(&enc_frame.wire_bytes, &prev)
            .expect("standalone frame decode must succeed");
        assert_eq!(dec_frame.frame, trace.frames[0]);
        assert_eq!(dec_frame.frame_blake3, enc_frame.frame_blake3);

        // Tamper with a byte -> BLAKE3 mismatch
        let mut tampered = bin.clone();
        let mid = tampered.len() / 2;
        tampered[mid] ^= 0xFF;
        assert!(matches!(
            GftRec01Trace::from_binary_bytes(&tampered),
            Err(ReplayError::Blake3DigestMismatch { .. })
        ));

        // Truncated input -> clean BinaryDecodeError (never panics)
        assert!(matches!(
            GftRec01Trace::from_binary_bytes(&bin[..16]),
            Err(ReplayError::BinaryDecodeError { .. })
        ));
    }
}
