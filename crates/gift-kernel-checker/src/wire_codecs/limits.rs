//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]

// ============================================================================
// 1. Hard DoS ceiling constants (Wall 2 adversarial fuzzing bounds).
// ============================================================================

/// Class 2 configurable wire limits (`gift.toml [limits.wire]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WireLimits {
    pub max_gfc1_bytes: usize,
    pub max_gfi1_bytes: usize,
    pub max_gftspan2_bytes: usize,
    pub max_gsp2_payload_bytes: usize,
    pub max_proof_steps: usize,
    pub max_sym_len: usize,
    pub prealloc_cap: usize,
}

impl Default for WireLimits {
    fn default() -> Self {
        Self {
            max_gfc1_bytes: MAX_GFC1_BYTES,
            max_gfi1_bytes: MAX_GFI1_BYTES,
            max_gftspan2_bytes: MAX_GFTSPAN1_BYTES,
            max_gsp2_payload_bytes: MAX_GSP2_PAYLOAD_BYTES,
            max_proof_steps: MAX_PROOF_STEPS,
            max_sym_len: MAX_SYM_LEN,
            prealloc_cap: 1_024,
        }
    }
}

/// Canonical `GFTSPAN2` magic, version, and domain separation tag.
pub const GFTSPAN2_MAGIC: &[u8; 8] = b"GFTSPAN2";
pub const GFTSPAN2_VERSION: u16 = 2;
pub const DOMAIN_TAG_GFTSPAN2: &[u8] = b"GIFT:GFTSPAN2:FILE:V1\0";

pub const MAX_GFC1_BYTES: usize = 16 * 1024 * 1024; // 16 MiB
pub const MAX_GFI1_BYTES: usize = 4 * 1024 * 1024; // 4 MiB
pub const MAX_GFTSPAN1_BYTES: usize = 32 * 1024 * 1024; // 32 MiB
pub const MAX_GSP2_PAYLOAD_BYTES: usize = 16 * 1024 * 1024; // 16 MiB

pub const MAX_SECTIONS: usize = 16;
pub const MAX_TERMS: usize = 262_144;
pub const MAX_CLAUSES: usize = 131_072;
pub const MAX_LITS_PER_CLAUSE: usize = 4_096;
pub const MAX_PROOF_STEPS: usize = 524_288;
pub const MAX_SYM_LEN: usize = 4_096;
pub const PREALLOC_CAP: usize = 1_024;

pub const MAX_CBOR_DEPTH_ZONE_C: usize = 64;
pub const MAX_CBOR_DEPTH_ZONE_A: usize = 16;
pub const MAX_CBOR_ITEMS: usize = 65_536;
pub const CBOR_PREALLOC_CAP: usize = 64;
