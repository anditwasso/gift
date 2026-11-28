//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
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

mod binary_codec;
mod crypto;
mod json_codec;
mod recorder;
mod replayer;
mod trace;
mod types;
#[cfg(test)]
mod tests;

pub use binary_codec::{
    decode_binary_frame, encode_binary_frame, DecodedBinaryFrame, EncodedBinaryFrame,
};
pub use crypto::{
    blake3_bytes, blake3_hex, fnv1a_64, fnv1a_64_update, sha256_bytes, sha256_hex,
};
pub use recorder::{GftRec01Recorder, PortEventInput};
pub use replayer::{ReplayStateSnapshot, ReplayedFault, TimeTravelReplayer};
pub use types::{
    GftRec01Trace, PortDirection, PortFaultKind, PortOutcome, RecordedPortFrame, RedactionPolicy,
    ReplayError,
};

/// Canonical wire magic header for `GFTREC01` flight-recorder traces.
pub const GFTREC01_MAGIC: &str = "GFTREC01";
/// Canonical 8-byte binary wire magic header for `GFTREC01` binary frames/traces.
pub const GFTREC01_BINARY_MAGIC: [u8; 8] = *b"GFTREC01";
/// Current trace schema version.
pub const GFTREC01_VERSION: u32 = 1;
/// Canonical redaction sentinel replacing all scrubbed secret values.
pub const REDACTED_SENTINEL: &str = "[REDACTED]";
