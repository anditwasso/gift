//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Core `GFTREC01` data types, redaction policy, and replay error definitions.

use super::REDACTED_SENTINEL;
use crate::zone_c_host_adapters::HostPortKind;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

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
