//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Canonical integrity digest computation and `GftRec01Trace` chain verification.

use super::crypto::{fnv1a_64, fnv1a_64_update, sha256_hex};
use super::types::{
    GftRec01Trace, PortDirection, PortFaultKind, PortOutcome, RedactionPolicy, ReplayError,
};
use super::{GFTREC01_MAGIC, GFTREC01_VERSION};
use crate::zone_c_host_adapters::HostPortKind;
use std::collections::BTreeMap;

// ============================================================================
// 3. Canonical Integrity Digest Computation
// ============================================================================

pub(super) fn encode_len_prefixed_str(buf: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    buf.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
    buf.extend_from_slice(bytes);
}

pub(super) fn encode_port_kind(port: HostPortKind) -> &'static str {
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

pub(super) fn decode_port_kind(label: &str) -> Option<HostPortKind> {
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

pub(super) fn encode_direction(dir: PortDirection) -> &'static str {
    match dir {
        PortDirection::Inbound => "Inbound",
        PortDirection::Outbound => "Outbound",
    }
}

pub(super) fn compute_genesis_digests(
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

pub(super) struct FrameDigestInput<'a> {
    pub(super) prev_sha256: &'a str,
    pub(super) prev_fnv1a: u64,
    pub(super) seq: u64,
    pub(super) logical_clock: u64,
    pub(super) prio: u8,
    pub(super) node: u16,
    pub(super) port: HostPortKind,
    pub(super) operation: &'a str,
    pub(super) direction: PortDirection,
    pub(super) correlation_id: &'a str,
    pub(super) payload: &'a BTreeMap<String, String>,
    pub(super) outcome: &'a PortOutcome,
    pub(super) redacted_field_count: u64,
}

pub(super) fn compute_frame_digests(input: &FrameDigestInput<'_>) -> (String, u64) {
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
}
