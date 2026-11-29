//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]

use super::cursor::WireError;
use super::digest::{blake3_bytes, sha256_bytes};
use super::limits::DOMAIN_TAG_GFTSPAN2;

// ============================================================================
// 2. 22-domain cryptographic separation tag registry (12 TCB SHA-256 + 10 non-TCB BLAKE3).
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashAlgorithm {
    Sha256Tcb,
    Blake3NonTcb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DomainTagSpec {
    pub id: u8,
    pub tag: &'static [u8],
    pub algorithm: HashAlgorithm,
    pub purpose: &'static str,
}

// TCB domains (SHA-256 only).
pub const DOMAIN_TAG_01: &[u8] = b"GIFT:SEAM:V1\0";
pub const DOMAIN_TAG_02: &[u8] = b"GIFT:FN:V1\0";
pub const DOMAIN_TAG_03: &[u8] = b"GIFT:VC:V1\0";
pub const DOMAIN_TAG_04: &[u8] = b"GIFT:PRED:V1\0";
pub const DOMAIN_TAG_05: &[u8] = b"GIFT:IFACE:TYPE_EFF:V1\0";
pub const DOMAIN_TAG_06: &[u8] = b"GIFT:IFACE:ZONE_SEAM:V1\0";
pub const DOMAIN_TAG_07: &[u8] = b"GIFT:IFACE:MEMIR:V1\0";
pub const DOMAIN_TAG_08: &[u8] = b"GIFT:IFACE:SPEC:V1\0";
pub const DOMAIN_TAG_09: &[u8] = b"GIFT:GFC1:FILE:V1\0";
pub const DOMAIN_TAG_10: &[u8] = b"GIFT:GFI1:FILE:V1\0";
pub const DOMAIN_TAG_11: &[u8] = b"GIFT:SYSROOT:V1\0";
pub const DOMAIN_TAG_18: &[u8] = DOMAIN_TAG_GFTSPAN2;

// Non-TCB runtime/cache/simulation exclusive (BLAKE3 only).
pub const DOMAIN_TAG_12: &[u8] = b"GIFT:CPS:SCHEMA:V1\0";
pub const DOMAIN_TAG_13: &[u8] = b"GIFT:GSP2:FRAME:V1\0";
pub const DOMAIN_TAG_14: &[u8] = b"GIFT:DST:SEED:V1\0";
pub const DOMAIN_TAG_15: &[u8] = b"GIFT:CAUSAL:NODE:V1\0";
pub const DOMAIN_TAG_16: &[u8] = b"GIFT:MONO:KEY:V1\0";
pub const DOMAIN_TAG_17: &[u8] = b"GIFT:BUILD:V1\0";
pub const DOMAIN_TAG_19: &[u8] = b"GIFT:PCACHE:KEY:V1\0";
pub const DOMAIN_TAG_20: &[u8] = b"GIFT:PCACHE:HDR:V1\0";
pub const DOMAIN_TAG_21: &[u8] = b"GIFT:PCACHE:REC:V1\0";
pub const DOMAIN_TAG_22: &[u8] = b"GIFT:CAS:BLOB:V1\0";

pub const DOMAIN_REGISTRY: [DomainTagSpec; 22] = [
    DomainTagSpec {
        id: 1,
        tag: DOMAIN_TAG_01,
        algorithm: HashAlgorithm::Sha256Tcb,
        purpose: "core_m0_surface_hash / seam_freeze",
    },
    DomainTagSpec {
        id: 2,
        tag: DOMAIN_TAG_02,
        algorithm: HashAlgorithm::Sha256Tcb,
        purpose: "ast_fn_sha256",
    },
    DomainTagSpec {
        id: 3,
        tag: DOMAIN_TAG_03,
        algorithm: HashAlgorithm::Sha256Tcb,
        purpose: "vc_sha256",
    },
    DomainTagSpec {
        id: 4,
        tag: DOMAIN_TAG_04,
        algorithm: HashAlgorithm::Sha256Tcb,
        purpose: "pred_ast_sha256 (AntiTautologyWitness)",
    },
    DomainTagSpec {
        id: 5,
        tag: DOMAIN_TAG_05,
        algorithm: HashAlgorithm::Sha256Tcb,
        purpose: "GFI1 type_effect_hash",
    },
    DomainTagSpec {
        id: 6,
        tag: DOMAIN_TAG_06,
        algorithm: HashAlgorithm::Sha256Tcb,
        purpose: "GFI1 zone_seam_hash",
    },
    DomainTagSpec {
        id: 7,
        tag: DOMAIN_TAG_07,
        algorithm: HashAlgorithm::Sha256Tcb,
        purpose: "GFI1 memir_contract_hash",
    },
    DomainTagSpec {
        id: 8,
        tag: DOMAIN_TAG_08,
        algorithm: HashAlgorithm::Sha256Tcb,
        purpose: "GFI1 spec_summary_hash",
    },
    DomainTagSpec {
        id: 9,
        tag: DOMAIN_TAG_09,
        algorithm: HashAlgorithm::Sha256Tcb,
        purpose: "GFC1 file_sha256",
    },
    DomainTagSpec {
        id: 10,
        tag: DOMAIN_TAG_10,
        algorithm: HashAlgorithm::Sha256Tcb,
        purpose: "GFI1 file_sha256",
    },
    DomainTagSpec {
        id: 11,
        tag: DOMAIN_TAG_11,
        algorithm: HashAlgorithm::Sha256Tcb,
        purpose: "offline sysroot manifest digest",
    },
    DomainTagSpec {
        id: 12,
        tag: DOMAIN_TAG_12,
        algorithm: HashAlgorithm::Blake3NonTcb,
        purpose: "PersistedCps schema_hash",
    },
    DomainTagSpec {
        id: 13,
        tag: DOMAIN_TAG_13,
        algorithm: HashAlgorithm::Blake3NonTcb,
        purpose: "GSP2 frame_blake3",
    },
    DomainTagSpec {
        id: 14,
        tag: DOMAIN_TAG_14,
        algorithm: HashAlgorithm::Blake3NonTcb,
        purpose: "DST seed & trace commitment",
    },
    DomainTagSpec {
        id: 15,
        tag: DOMAIN_TAG_15,
        algorithm: HashAlgorithm::Blake3NonTcb,
        purpose: "Causal UI node hash",
    },
    DomainTagSpec {
        id: 16,
        tag: DOMAIN_TAG_16,
        algorithm: HashAlgorithm::Blake3NonTcb,
        purpose: "Monomorphization span-free MonoKey",
    },
    DomainTagSpec {
        id: 17,
        tag: DOMAIN_TAG_17,
        algorithm: HashAlgorithm::Blake3NonTcb,
        purpose: "Reproducible build_hash",
    },
    DomainTagSpec {
        id: 18,
        tag: DOMAIN_TAG_18,
        algorithm: HashAlgorithm::Sha256Tcb,
        purpose: "GFTSPAN2 file_sha256",
    },
    DomainTagSpec {
        id: 19,
        tag: DOMAIN_TAG_19,
        algorithm: HashAlgorithm::Blake3NonTcb,
        purpose: "Proof cache lookup key",
    },
    DomainTagSpec {
        id: 20,
        tag: DOMAIN_TAG_20,
        algorithm: HashAlgorithm::Blake3NonTcb,
        purpose: "Proof cache GFTPC001 header",
    },
    DomainTagSpec {
        id: 21,
        tag: DOMAIN_TAG_21,
        algorithm: HashAlgorithm::Blake3NonTcb,
        purpose: "Proof cache record body",
    },
    DomainTagSpec {
        id: 22,
        tag: DOMAIN_TAG_22,
        algorithm: HashAlgorithm::Blake3NonTcb,
        purpose: "GFCAS2 content-addressed blob",
    },
];

/// Prefix-free injective length-prefixed framing:
/// `u16_le(|D|) || D || u32_le(k) || concat_i(tag_i || u32_le(|f_i|) || f_i)`
pub fn frame_domain_fields(domain: &[u8], fields: &[(u8, &[u8])]) -> Result<Vec<u8>, WireError> {
    let d_len =
        u16::try_from(domain.len()).map_err(|_| WireError::LimitExceeded("domain tag len"))?;
    let k_len = u32::try_from(fields.len()).map_err(|_| WireError::LimitExceeded("field count"))?;
    let mut out = Vec::with_capacity(6 + domain.len() + fields.len() * 8);
    out.extend_from_slice(&d_len.to_le_bytes());
    out.extend_from_slice(domain);
    out.extend_from_slice(&k_len.to_le_bytes());
    for &(tag, data) in fields {
        let f_len = u32::try_from(data.len()).map_err(|_| WireError::LimitExceeded("field len"))?;
        out.push(tag);
        out.extend_from_slice(&f_len.to_le_bytes());
        out.extend_from_slice(data);
    }
    Ok(out)
}

pub fn domain_sha256(domain: &[u8], fields: &[(u8, &[u8])]) -> Result<[u8; 32], WireError> {
    let framed = frame_domain_fields(domain, fields)?;
    Ok(sha256_bytes(&framed))
}

pub fn domain_blake3(domain: &[u8], fields: &[(u8, &[u8])]) -> Result<[u8; 32], WireError> {
    let framed = frame_domain_fields(domain, fields)?;
    Ok(blake3_bytes(&framed))
}

/// Constant-time byte-slice equality comparison hardened with `core::hint::black_box`.
pub fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= core::hint::black_box(x ^ y);
    }
    core::hint::black_box(diff) == 0
}
