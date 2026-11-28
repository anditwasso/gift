// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]

//! Byte-level wire codecs for Gift protocols (zero `unsafe`, DoS-hardened, 22-domain cryptographic separation).
//!
//! Covered formats:
//! - `GFC1 v2` (`FlexCert` proof certificate: 80B LE header + contiguous ascending section table + trailing SHA-256)
//! - `GFI1 v2` (`.gift_iface` module interface: 208B LE header + 5-section directory + trailing SHA-256)
//! - `GFTSPAN1` (`gift_spans.bin` source map: 52B LE header + 36B fixed entries + trailing BLAKE3)
//! - `GSP2` (`PersistedCps<S>` persisted snapshot: 64B LE header + `GFCBOR1` payload + trailing BLAKE3)
//! - `GFCBOR1` (strict RFC 8949 Section 4.2 CDE canonical CBOR, iterative parser, 5 hard DoS limits)

use std::collections::BTreeMap;
use std::fmt;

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

// ============================================================================
// 2. 22-domain cryptographic separation tag registry (11 Wall 2 SHA-256 + 11 non-TCB BLAKE3).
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

// Wall 2 TCB exclusive (SHA-256 only).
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

// Non-TCB runtime/cache/simulation exclusive (BLAKE3 only).
pub const DOMAIN_TAG_12: &[u8] = b"GIFT:CPS:SCHEMA:V1\0";
pub const DOMAIN_TAG_13: &[u8] = b"GIFT:GSP2:FRAME:V1\0";
pub const DOMAIN_TAG_14: &[u8] = b"GIFT:DST:SEED:V1\0";
pub const DOMAIN_TAG_15: &[u8] = b"GIFT:CAUSAL:NODE:V1\0";
pub const DOMAIN_TAG_16: &[u8] = b"GIFT:MONO:KEY:V1\0";
pub const DOMAIN_TAG_17: &[u8] = b"GIFT:BUILD:V1\0";
pub const DOMAIN_TAG_18: &[u8] = b"GIFT:SPAN:FILE:V1\0";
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
        algorithm: HashAlgorithm::Blake3NonTcb,
        purpose: "GFTSPAN1 file_blake3",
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

// ============================================================================
// 3. Unified error type and bounds-checked zero-index cursor.
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireError {
    UnexpectedEof,
    TrailingBytes(usize),
    InvalidMagic,
    UnsupportedVersion(u16),
    NonZeroReserved,
    DigestMismatch,
    LengthMismatch { expected: usize, actual: usize },
    NonCanonicalOrder(&'static str),
    NonCanonicalVarint,
    NonContiguousSection,
    DuplicateKey,
    LimitExceeded(&'static str),
    MaxDepthExceeded(usize),
    InvalidUtf8OrNul,
    InvalidOpcode(u8),
    DevHoleForbiddenInStrictMode,
    InvalidDagTopology { idx: u32, child: u32 },
    MissingMandatorySection(&'static str),
    IndexOutOfBounds(&'static str),
    UnsupportedCborFeature(&'static str),
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for WireError {}

pub struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn read_bytes(&mut self, len: usize) -> Result<&'a [u8], WireError> {
        let end = self.pos.checked_add(len).ok_or(WireError::UnexpectedEof)?;
        let slice = self
            .buf
            .get(self.pos..end)
            .ok_or(WireError::UnexpectedEof)?;
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, WireError> {
        let b = self.read_bytes(1)?;
        b.first().copied().ok_or(WireError::UnexpectedEof)
    }

    fn read_u16_le(&mut self) -> Result<u16, WireError> {
        let b = self.read_bytes(2)?;
        let arr: [u8; 2] = b.try_into().map_err(|_| WireError::UnexpectedEof)?;
        Ok(u16::from_le_bytes(arr))
    }

    fn read_u32_le(&mut self) -> Result<u32, WireError> {
        let b = self.read_bytes(4)?;
        let arr: [u8; 4] = b.try_into().map_err(|_| WireError::UnexpectedEof)?;
        Ok(u32::from_le_bytes(arr))
    }

    fn read_u64_le(&mut self) -> Result<u64, WireError> {
        let b = self.read_bytes(8)?;
        let arr: [u8; 8] = b.try_into().map_err(|_| WireError::UnexpectedEof)?;
        Ok(u64::from_le_bytes(arr))
    }

    fn read_array_32(&mut self) -> Result<[u8; 32], WireError> {
        let b = self.read_bytes(32)?;
        b.try_into().map_err(|_| WireError::UnexpectedEof)
    }

    fn read_utf8_no_nul(&mut self, len: usize) -> Result<String, WireError> {
        if len > MAX_SYM_LEN {
            return Err(WireError::LimitExceeded("symbol len"));
        }
        let raw = self.read_bytes(len)?;
        if raw.contains(&0) {
            return Err(WireError::InvalidUtf8OrNul);
        }
        let s = std::str::from_utf8(raw).map_err(|_| WireError::InvalidUtf8OrNul)?;
        Ok(s.to_owned())
    }

    fn finish_exact(&self) -> Result<(), WireError> {
        let rem = self.remaining();
        if rem != 0 {
            return Err(WireError::TrailingBytes(rem));
        }
        Ok(())
    }
}

/// Strictly minimal ULEB128 encoding (rejects redundant leading zero bytes).
pub fn encode_uleb128(mut val: u64, out: &mut Vec<u8>) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
}

pub fn decode_uleb128_canonical(cur: &mut Cursor<'_>) -> Result<u64, WireError> {
    let mut result: u64 = 0;
    let mut shift: u32 = 0;
    let mut byte_count: usize = 0;
    loop {
        let byte = cur.read_u8()?;
        byte_count += 1;
        if byte_count > 10 {
            return Err(WireError::NonCanonicalVarint);
        }
        if byte_count == 10 && byte > 1 {
            return Err(WireError::NonCanonicalVarint);
        }
        // The final byte of a multi-byte encoding cannot be 0 (otherwise non-minimal).
        if byte_count > 1 && byte == 0 {
            return Err(WireError::NonCanonicalVarint);
        }
        let low = u64::from(byte & 0x7F);
        result |= low << shift;
        if (byte & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
    }
}

/// Strictly minimal SLEB128 encoding.
pub fn encode_sleb128(mut val: i64, out: &mut Vec<u8>) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        let sign_bit = (byte & 0x40) != 0;
        let done = (val == 0 && !sign_bit) || (val == -1 && sign_bit);
        if !done {
            byte |= 0x80;
        }
        out.push(byte);
        if done {
            break;
        }
    }
}

pub fn decode_sleb128_canonical(cur: &mut Cursor<'_>) -> Result<i64, WireError> {
    let start_pos = cur.pos;
    let mut result: i64 = 0;
    let mut shift: u32 = 0;
    let mut byte_count: usize = 0;
    let last_byte: u8;
    loop {
        let byte = cur.read_u8()?;
        byte_count += 1;
        if byte_count > 10 {
            return Err(WireError::NonCanonicalVarint);
        }
        let low = i64::from(byte & 0x7F);
        if shift < 64 {
            result |= low.wrapping_shl(shift);
        }
        shift += 7;
        if (byte & 0x80) == 0 {
            last_byte = byte;
            break;
        }
    }
    if shift < 64 && (last_byte & 0x40) != 0 {
        result |= !0i64 << shift;
    }
    // Round-trip length check guarantees strictly minimal SLEB128.
    let mut re = Vec::with_capacity(10);
    encode_sleb128(result, &mut re);
    let consumed = cur.pos.saturating_sub(start_pos);
    if re.len() != consumed {
        return Err(WireError::NonCanonicalVarint);
    }
    Ok(result)
}

fn bounded_cap(count: usize, cap: usize, rem: usize, min_elem: usize) -> usize {
    let max_by_rem = if min_elem == 0 {
        count
    } else {
        match rem.checked_div(min_elem) {
            Some(value) => value,
            None => count,
        }
    };
    count.min(cap).min(max_by_rem)
}

// ============================================================================
// 4. GFC1 v2 (`FlexCert` proof certificate codec).
// ============================================================================

pub const GFC1_MAGIC: &[u8; 4] = b"GFC1";
pub const GFC1_VERSION_V2: u16 = 2;
pub const GFC1_HEADER_LEN: usize = 80;
pub const GFC1_FLAG_HAS_WITNESS: u16 = 1 << 0;

pub const GFC1_SEC_META: u16 = 0x0001;
pub const GFC1_SEC_TERMS: u16 = 0x0002;
pub const GFC1_SEC_CLAUSES: u16 = 0x0003;
pub const GFC1_SEC_STEPS: u16 = 0x0004;
pub const GFC1_SEC_WITNESS: u16 = 0x0005;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Gfc1Opcode {
    // Core rules (0x01..0x09)
    Input = 0x01,
    Rup = 0x02,
    Congruence = 0x03,
    Transitivity = 0x04,
    Symmetry = 0x05,
    Farkas = 0x06,
    OptExhaust = 0x07,
    CollBounds = 0x08,
    ArithChecked = 0x09,
    // Nonlinear / interval arithmetic rules
    PolyCone = 0x0A,
    IntervalCert = 0x0B,
    // Ground collection axioms (0x10..0x19)
    MapEmpty = 0x10,
    MapRoW = 0x11,
    MapDel = 0x12,
    MapDelta = 0x13,
    SetAx = 0x14,
    VecPushPop = 0x15,
    VecSet = 0x16,
    SliceBound = 0x17,
    DetOrder = 0x18,
    SlabUndoInv = 0x19,
    // Dev-only hole (must be rejected in strict mode)
    DevHole = 0xFF,
}

impl Gfc1Opcode {
    pub fn from_u8(v: u8) -> Result<Self, WireError> {
        match v {
            0x01 => Ok(Self::Input),
            0x02 => Ok(Self::Rup),
            0x03 => Ok(Self::Congruence),
            0x04 => Ok(Self::Transitivity),
            0x05 => Ok(Self::Symmetry),
            0x06 => Ok(Self::Farkas),
            0x07 => Ok(Self::OptExhaust),
            0x08 => Ok(Self::CollBounds),
            0x09 => Ok(Self::ArithChecked),
            0x0A => Ok(Self::PolyCone),
            0x0B => Ok(Self::IntervalCert),
            0x10 => Ok(Self::MapEmpty),
            0x11 => Ok(Self::MapRoW),
            0x12 => Ok(Self::MapDel),
            0x13 => Ok(Self::MapDelta),
            0x14 => Ok(Self::SetAx),
            0x15 => Ok(Self::VecPushPop),
            0x16 => Ok(Self::VecSet),
            0x17 => Ok(Self::SliceBound),
            0x18 => Ok(Self::DetOrder),
            0x19 => Ok(Self::SlabUndoInv),
            0xFF => Ok(Self::DevHole),
            other => Err(WireError::InvalidOpcode(other)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfc1Term {
    pub kind: u8,
    pub lhs: u32,
    pub rhs: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfc1Step {
    pub opcode: Gfc1Opcode,
    pub clause_id: u32,
    pub hints: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfc1Certificate {
    pub flags: u16,
    pub ast_fn_sha256: [u8; 32],
    pub vc_sha256: [u8; 32],
    pub fn_symbol: String,
    pub terms: Vec<Gfc1Term>,
    pub clauses: Vec<Vec<i64>>,
    pub steps: Vec<Gfc1Step>,
    pub witness_pred_sha256: Option<[u8; 32]>,
}

impl Gfc1Certificate {
    pub fn encode(&self, strict_mode: bool) -> Result<Vec<u8>, WireError> {
        if self.terms.len() > MAX_TERMS
            || self.clauses.len() > MAX_CLAUSES
            || self.steps.len() > MAX_PROOF_STEPS
        {
            return Err(WireError::LimitExceeded("GFC1 table cap"));
        }
        if self.fn_symbol.len() > MAX_SYM_LEN || self.fn_symbol.as_bytes().contains(&0) {
            return Err(WireError::InvalidUtf8OrNul);
        }

        // 1. META section
        let mut sec_meta = Vec::new();
        let sym_len =
            u32::try_from(self.fn_symbol.len()).map_err(|_| WireError::LimitExceeded("sym"))?;
        sec_meta.extend_from_slice(&sym_len.to_le_bytes());
        sec_meta.extend_from_slice(self.fn_symbol.as_bytes());

        // 2. TERMS section (enforces DAG topological order: non-leaf child < idx)
        let mut sec_terms = Vec::with_capacity(self.terms.len().saturating_mul(9));
        for (idx, t) in self.terms.iter().enumerate() {
            let idx_u32 = u32::try_from(idx).map_err(|_| WireError::LimitExceeded("term idx"))?;
            if t.kind != 0 {
                if t.lhs >= idx_u32 {
                    return Err(WireError::InvalidDagTopology {
                        idx: idx_u32,
                        child: t.lhs,
                    });
                }
                if t.rhs >= idx_u32 {
                    return Err(WireError::InvalidDagTopology {
                        idx: idx_u32,
                        child: t.rhs,
                    });
                }
            }
            sec_terms.push(t.kind);
            sec_terms.extend_from_slice(&t.lhs.to_le_bytes());
            sec_terms.extend_from_slice(&t.rhs.to_le_bytes());
        }

        // 3. CLAUSES section (strictly ascending unique literals + canonical ULEB128/SLEB128)
        let mut sec_clauses = Vec::new();
        for clause in &self.clauses {
            if clause.len() > MAX_LITS_PER_CLAUSE {
                return Err(WireError::LimitExceeded("clause lits"));
            }
            encode_uleb128(clause.len() as u64, &mut sec_clauses);
            let mut prev: Option<i64> = None;
            for &lit in clause {
                match prev {
                    Some(p) if lit <= p => {
                        return Err(WireError::NonCanonicalOrder("GFC1 clause literals"));
                    }
                    _ => {}
                }
                prev = Some(lit);
                encode_sleb128(lit, &mut sec_clauses);
            }
        }

        // 4. STEPS section
        let mut sec_steps = Vec::new();
        for step in &self.steps {
            if strict_mode && step.opcode == Gfc1Opcode::DevHole {
                return Err(WireError::DevHoleForbiddenInStrictMode);
            }
            sec_steps.push(step.opcode as u8);
            encode_uleb128(u64::from(step.clause_id), &mut sec_steps);
            encode_uleb128(step.hints.len() as u64, &mut sec_steps);
            for &h in &step.hints {
                encode_uleb128(u64::from(h), &mut sec_steps);
            }
        }

        // 5. Assemble section directory (strictly ascending, contiguous, zero gaps)
        let mut sections: Vec<(u16, u32, Vec<u8>)> = vec![
            (GFC1_SEC_META, 1, sec_meta),
            (GFC1_SEC_TERMS, self.terms.len() as u32, sec_terms),
            (GFC1_SEC_CLAUSES, self.clauses.len() as u32, sec_clauses),
            (GFC1_SEC_STEPS, self.steps.len() as u32, sec_steps),
        ];

        let mut flags = self.flags & !GFC1_FLAG_HAS_WITNESS;
        if let Some(w_hash) = self.witness_pred_sha256 {
            flags |= GFC1_FLAG_HAS_WITNESS;
            sections.push((GFC1_SEC_WITNESS, 1, w_hash.to_vec()));
        }

        let dir_bytes = sections.len() * 16;
        let body_bytes: usize = sections.iter().map(|(_, _, d)| d.len()).sum();
        let total_len = GFC1_HEADER_LEN + dir_bytes + body_bytes + 32;
        if total_len > MAX_GFC1_BYTES {
            return Err(WireError::LimitExceeded("MAX_GFC1_BYTES"));
        }

        let mut out = Vec::with_capacity(total_len);
        // 80B Header
        out.extend_from_slice(GFC1_MAGIC);
        out.extend_from_slice(&GFC1_VERSION_V2.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&(total_len as u32).to_le_bytes());
        out.extend_from_slice(&(sections.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.ast_fn_sha256);
        out.extend_from_slice(&self.vc_sha256);

        let mut cur_offset = (GFC1_HEADER_LEN + dir_bytes) as u32;
        for (tag, elem_count, data) in &sections {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // reserved = 0
            out.extend_from_slice(&cur_offset.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&elem_count.to_le_bytes());
            cur_offset = cur_offset.saturating_add(data.len() as u32);
        }
        for (_, _, data) in &sections {
            out.extend_from_slice(data);
        }

        // Trailing 32B domain-separated SHA-256 digest
        let file_digest = domain_sha256(DOMAIN_TAG_09, &[(1, &out)])?;
        out.extend_from_slice(&file_digest);
        Ok(out)
    }

    pub fn decode(bytes: &[u8], strict_mode: bool) -> Result<Self, WireError> {
        if bytes.len() > MAX_GFC1_BYTES {
            return Err(WireError::LimitExceeded("MAX_GFC1_BYTES"));
        }
        if bytes.len() < GFC1_HEADER_LEN + 32 {
            return Err(WireError::UnexpectedEof);
        }
        let body_end = bytes.len() - 32;
        let payload_part = bytes.get(..body_end).ok_or(WireError::UnexpectedEof)?;
        let trailing_digest = bytes.get(body_end..).ok_or(WireError::UnexpectedEof)?;
        let expected_digest = domain_sha256(DOMAIN_TAG_09, &[(1, payload_part)])?;
        if !ct_eq_bytes(trailing_digest, expected_digest.as_slice()) {
            return Err(WireError::DigestMismatch);
        }

        let mut cur = Cursor::new(payload_part);
        if cur.read_bytes(4)? != GFC1_MAGIC {
            return Err(WireError::InvalidMagic);
        }
        let ver = cur.read_u16_le()?;
        if ver != GFC1_VERSION_V2 {
            return Err(WireError::UnsupportedVersion(ver));
        }
        let flags = cur.read_u16_le()?;
        if (flags & !GFC1_FLAG_HAS_WITNESS) != 0 {
            return Err(WireError::NonZeroReserved);
        }
        let total_len = cur.read_u32_le()? as usize;
        if total_len != bytes.len() {
            return Err(WireError::LengthMismatch {
                expected: total_len,
                actual: bytes.len(),
            });
        }
        let section_count = cur.read_u32_le()? as usize;
        if section_count == 0 || section_count > MAX_SECTIONS {
            return Err(WireError::LimitExceeded("MAX_SECTIONS"));
        }
        let ast_fn_sha256 = cur.read_array_32()?;
        let vc_sha256 = cur.read_array_32()?;

        // Read and strictly validate the ascending contiguous section table
        let mut expected_off = GFC1_HEADER_LEN
            .checked_add(
                section_count
                    .checked_mul(16)
                    .ok_or(WireError::UnexpectedEof)?,
            )
            .ok_or(WireError::UnexpectedEof)?;
        let mut prev_tag: u16 = 0;
        let mut dirs: Vec<(u16, usize, usize, usize)> = Vec::with_capacity(section_count);
        for _ in 0..section_count {
            let tag = cur.read_u16_le()?;
            let reserved = cur.read_u16_le()?;
            if reserved != 0 {
                return Err(WireError::NonZeroReserved);
            }
            if tag <= prev_tag {
                return Err(WireError::NonCanonicalOrder("GFC1 section directory"));
            }
            prev_tag = tag;
            let off = cur.read_u32_le()? as usize;
            let len = cur.read_u32_le()? as usize;
            let elem_count = cur.read_u32_le()? as usize;
            if off != expected_off {
                return Err(WireError::NonContiguousSection);
            }
            expected_off = off.checked_add(len).ok_or(WireError::UnexpectedEof)?;
            dirs.push((tag, off, len, elem_count));
        }
        if expected_off != body_end {
            return Err(WireError::NonContiguousSection);
        }

        let mut fn_symbol = String::new();
        let mut terms = Vec::new();
        let mut clauses = Vec::new();
        let mut steps = Vec::new();
        let mut witness_pred_sha256 = None;
        let mut has_meta = false;
        let mut has_terms = false;
        let mut has_clauses = false;
        let mut has_steps = false;

        for (tag, off, len, elem_count) in dirs {
            let slice = payload_part
                .get(off..off.checked_add(len).ok_or(WireError::UnexpectedEof)?)
                .ok_or(WireError::UnexpectedEof)?;
            let mut sc = Cursor::new(slice);
            match tag {
                GFC1_SEC_META => {
                    let sym_len = sc.read_u32_le()? as usize;
                    fn_symbol = sc.read_utf8_no_nul(sym_len)?;
                    sc.finish_exact()?;
                    has_meta = true;
                }
                GFC1_SEC_TERMS => {
                    if elem_count > MAX_TERMS {
                        return Err(WireError::LimitExceeded("MAX_TERMS"));
                    }
                    terms = Vec::with_capacity(bounded_cap(
                        elem_count,
                        PREALLOC_CAP,
                        sc.remaining(),
                        9,
                    ));
                    for idx in 0..elem_count {
                        let kind = sc.read_u8()?;
                        let lhs = sc.read_u32_le()?;
                        let rhs = sc.read_u32_le()?;
                        let idx_u32 = idx as u32;
                        if kind != 0 {
                            if lhs >= idx_u32 {
                                return Err(WireError::InvalidDagTopology {
                                    idx: idx_u32,
                                    child: lhs,
                                });
                            }
                            if rhs >= idx_u32 {
                                return Err(WireError::InvalidDagTopology {
                                    idx: idx_u32,
                                    child: rhs,
                                });
                            }
                        }
                        terms.push(Gfc1Term { kind, lhs, rhs });
                    }
                    sc.finish_exact()?;
                    has_terms = true;
                }
                GFC1_SEC_CLAUSES => {
                    if elem_count > MAX_CLAUSES {
                        return Err(WireError::LimitExceeded("MAX_CLAUSES"));
                    }
                    clauses = Vec::with_capacity(bounded_cap(
                        elem_count,
                        PREALLOC_CAP,
                        sc.remaining(),
                        1,
                    ));
                    for _ in 0..elem_count {
                        let lit_cnt = decode_uleb128_canonical(&mut sc)? as usize;
                        if lit_cnt > MAX_LITS_PER_CLAUSE {
                            return Err(WireError::LimitExceeded("MAX_LITS_PER_CLAUSE"));
                        }
                        let mut lits = Vec::with_capacity(bounded_cap(
                            lit_cnt,
                            PREALLOC_CAP,
                            sc.remaining(),
                            1,
                        ));
                        let mut prev: Option<i64> = None;
                        for _ in 0..lit_cnt {
                            let lit = decode_sleb128_canonical(&mut sc)?;
                            match prev {
                                Some(p) if lit <= p => {
                                    return Err(WireError::NonCanonicalOrder(
                                        "GFC1 clause literals",
                                    ));
                                }
                                _ => {}
                            }
                            prev = Some(lit);
                            lits.push(lit);
                        }
                        clauses.push(lits);
                    }
                    sc.finish_exact()?;
                    has_clauses = true;
                }
                GFC1_SEC_STEPS => {
                    if elem_count > MAX_PROOF_STEPS {
                        return Err(WireError::LimitExceeded("MAX_PROOF_STEPS"));
                    }
                    steps = Vec::with_capacity(bounded_cap(
                        elem_count,
                        PREALLOC_CAP,
                        sc.remaining(),
                        3,
                    ));
                    for _ in 0..elem_count {
                        let opcode = Gfc1Opcode::from_u8(sc.read_u8()?)?;
                        if strict_mode && opcode == Gfc1Opcode::DevHole {
                            return Err(WireError::DevHoleForbiddenInStrictMode);
                        }
                        let clause_id = u32::try_from(decode_uleb128_canonical(&mut sc)?)
                            .map_err(|_| WireError::LimitExceeded("clause_id"))?;
                        let hint_cnt = decode_uleb128_canonical(&mut sc)? as usize;
                        if hint_cnt > 1_024 {
                            return Err(WireError::LimitExceeded("MAX_HINTS_PER_STEP"));
                        }
                        let mut hints = Vec::with_capacity(bounded_cap(
                            hint_cnt,
                            PREALLOC_CAP,
                            sc.remaining(),
                            1,
                        ));
                        for _ in 0..hint_cnt {
                            let h = u32::try_from(decode_uleb128_canonical(&mut sc)?)
                                .map_err(|_| WireError::LimitExceeded("hint"))?;
                            hints.push(h);
                        }
                        steps.push(Gfc1Step {
                            opcode,
                            clause_id,
                            hints,
                        });
                    }
                    sc.finish_exact()?;
                    has_steps = true;
                }
                GFC1_SEC_WITNESS => {
                    witness_pred_sha256 = Some(sc.read_array_32()?);
                    sc.finish_exact()?;
                }
                _ => return Err(WireError::NonCanonicalOrder("unknown GFC1 section")),
            }
        }

        if !has_meta {
            return Err(WireError::MissingMandatorySection("META"));
        }
        if !has_terms {
            return Err(WireError::MissingMandatorySection("TERMS"));
        }
        if !has_clauses {
            return Err(WireError::MissingMandatorySection("CLAUSES"));
        }
        if !has_steps {
            return Err(WireError::MissingMandatorySection("STEPS"));
        }
        for step in &steps {
            if (step.clause_id as usize) >= clauses.len() {
                return Err(WireError::IndexOutOfBounds("GFC1 step.clause_id"));
            }
            for &hint in &step.hints {
                if (hint as usize) >= clauses.len() {
                    return Err(WireError::IndexOutOfBounds("GFC1 step.hints"));
                }
            }
        }
        if ((flags & GFC1_FLAG_HAS_WITNESS) != 0) != witness_pred_sha256.is_some() {
            return Err(WireError::NonZeroReserved);
        }

        Ok(Self {
            flags,
            ast_fn_sha256,
            vc_sha256,
            fn_symbol,
            terms,
            clauses,
            steps,
            witness_pred_sha256,
        })
    }
}

// ============================================================================
// 5. GFI1 v2 (`.gift_iface` module interface contract: 208B LE header + 5-section directory).
// ============================================================================

pub const GFI1_MAGIC: &[u8; 4] = b"GFI1";
pub const GFI1_VERSION_V2: u16 = 2;
pub const GFI1_HEADER_LEN: usize = 208; // 16B header + 6 * 32B domain-separated hashes

pub const GFI1_SEC_PKG_META: u16 = 0x0001;
pub const GFI1_SEC_EXPORTS: u16 = 0x0002;
pub const GFI1_SEC_SPEC_SUMMARIES: u16 = 0x0003;
pub const GFI1_SEC_M0_SURFACE: u16 = 0x0004;
pub const GFI1_SEC_SCHEMA_WIRE_MANIFEST: u16 = 0x0005;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfi1Interface {
    pub flags: u16,
    pub type_effect_hash: [u8; 32],
    pub zone_seam_hash: [u8; 32],
    pub memir_contract_hash: [u8; 32],
    pub spec_summary_hash: [u8; 32],
    pub core_m0_surface_hash: [u8; 32],
    pub schema_wire_hash: [u8; 32],
    pub sections: BTreeMap<u16, Vec<u8>>,
}

impl Gfi1Interface {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        if self.sections.is_empty() || self.sections.len() > MAX_SECTIONS {
            return Err(WireError::LimitExceeded("GFI1 sections"));
        }
        let dir_bytes = self.sections.len() * 16;
        let body_bytes: usize = self.sections.values().map(|v| v.len()).sum();
        let total_len = GFI1_HEADER_LEN + dir_bytes + body_bytes + 32;
        if total_len > MAX_GFI1_BYTES {
            return Err(WireError::LimitExceeded("MAX_GFI1_BYTES"));
        }

        let mut out = Vec::with_capacity(total_len);
        out.extend_from_slice(GFI1_MAGIC);
        out.extend_from_slice(&GFI1_VERSION_V2.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&(total_len as u32).to_le_bytes());
        out.extend_from_slice(&(self.sections.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.type_effect_hash);
        out.extend_from_slice(&self.zone_seam_hash);
        out.extend_from_slice(&self.memir_contract_hash);
        out.extend_from_slice(&self.spec_summary_hash);
        out.extend_from_slice(&self.core_m0_surface_hash);
        out.extend_from_slice(&self.schema_wire_hash);

        let mut off = (GFI1_HEADER_LEN + dir_bytes) as u32;
        for (&tag, data) in &self.sections {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&off.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&1u32.to_le_bytes());
            off = off.saturating_add(data.len() as u32);
        }
        for data in self.sections.values() {
            out.extend_from_slice(data);
        }

        let digest = domain_sha256(DOMAIN_TAG_10, &[(1, &out)])?;
        out.extend_from_slice(&digest);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        if bytes.len() > MAX_GFI1_BYTES {
            return Err(WireError::LimitExceeded("MAX_GFI1_BYTES"));
        }
        if bytes.len() < GFI1_HEADER_LEN + 32 {
            return Err(WireError::UnexpectedEof);
        }
        let body_end = bytes.len() - 32;
        let payload = bytes.get(..body_end).ok_or(WireError::UnexpectedEof)?;
        let digest = bytes.get(body_end..).ok_or(WireError::UnexpectedEof)?;
        let expected_digest = domain_sha256(DOMAIN_TAG_10, &[(1, payload)])?;
        if !ct_eq_bytes(digest, expected_digest.as_slice()) {
            return Err(WireError::DigestMismatch);
        }

        let mut cur = Cursor::new(payload);
        if cur.read_bytes(4)? != GFI1_MAGIC {
            return Err(WireError::InvalidMagic);
        }
        let ver = cur.read_u16_le()?;
        if ver != GFI1_VERSION_V2 {
            return Err(WireError::UnsupportedVersion(ver));
        }
        let flags = cur.read_u16_le()?;
        let total_len = cur.read_u32_le()? as usize;
        if total_len != bytes.len() {
            return Err(WireError::LengthMismatch {
                expected: total_len,
                actual: bytes.len(),
            });
        }
        let sec_count = cur.read_u32_le()? as usize;
        if sec_count == 0 || sec_count > MAX_SECTIONS {
            return Err(WireError::LimitExceeded("GFI1 sec_count"));
        }
        let type_effect_hash = cur.read_array_32()?;
        let zone_seam_hash = cur.read_array_32()?;
        let memir_contract_hash = cur.read_array_32()?;
        let spec_summary_hash = cur.read_array_32()?;
        let core_m0_surface_hash = cur.read_array_32()?;
        let schema_wire_hash = cur.read_array_32()?;

        let mut expected_off = GFI1_HEADER_LEN + sec_count * 16;
        let mut prev_tag: u16 = 0;
        let mut sections = BTreeMap::new();
        for _ in 0..sec_count {
            let tag = cur.read_u16_le()?;
            if cur.read_u16_le()? != 0 {
                return Err(WireError::NonZeroReserved);
            }
            if tag <= prev_tag {
                return Err(WireError::NonCanonicalOrder("GFI1 section order"));
            }
            prev_tag = tag;
            let off = cur.read_u32_le()? as usize;
            let len = cur.read_u32_le()? as usize;
            let _elems = cur.read_u32_le()?;
            if off != expected_off {
                return Err(WireError::NonContiguousSection);
            }
            expected_off = off.checked_add(len).ok_or(WireError::UnexpectedEof)?;
            let slice = payload
                .get(off..expected_off)
                .ok_or(WireError::UnexpectedEof)?;
            sections.insert(tag, slice.to_vec());
        }
        if expected_off != body_end {
            return Err(WireError::NonContiguousSection);
        }

        Ok(Self {
            flags,
            type_effect_hash,
            zone_seam_hash,
            memir_contract_hash,
            spec_summary_hash,
            core_m0_surface_hash,
            schema_wire_hash,
            sections,
        })
    }
}

// ============================================================================
// 6. GFTSPAN1 (`target/gift_spans.bin` source map table: 52B header + 36B fixed entries).
// ============================================================================

pub const GFTSPAN1_MAGIC: &[u8; 8] = b"GFTSPAN1";
pub const GFTSPAN1_VERSION: u16 = 1;
pub const GFTSPAN1_HEADER_LEN: usize = 52;
pub const GFTSPAN1_FLAG_HAS_DEFSYM: u16 = 1 << 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanFileEntry {
    pub file_id: u32,
    pub kind: u8, // 0=GiftSource, 1=ProfileSugar, 2=GeneratedRust, 3=NativeRustL4
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpanWireEntry {
    pub ir_node_id: u64,
    pub file_id: u32,
    pub byte_start: u32,
    pub byte_end: u32,
    pub sugar_origin: u32,
    pub pass_origin: u32,
    pub zone: u8,
    pub kind: u8,
    pub reserved: u16,
    pub def_sym_id: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GftSpanTable {
    pub flags: u16,
    pub build_hash: [u8; 32],
    pub files: Vec<SpanFileEntry>,
    pub entries: Vec<SpanWireEntry>,
    pub def_syms: Vec<String>,
}

impl GftSpanTable {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let mut flags = self.flags & !GFTSPAN1_FLAG_HAS_DEFSYM;
        if !self.def_syms.is_empty() {
            flags |= GFTSPAN1_FLAG_HAS_DEFSYM;
        }
        let mut out = Vec::new();
        // 52B Header: 8 + 2 + 2 + 4 + 4 + 32 = 52
        out.extend_from_slice(GFTSPAN1_MAGIC);
        out.extend_from_slice(&GFTSPAN1_VERSION.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&(self.files.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.build_hash);

        let mut prev_fid: Option<u32> = None;
        for f in &self.files {
            match prev_fid {
                Some(p) if f.file_id <= p => {
                    return Err(WireError::NonCanonicalOrder("GFTSPAN1 file_id"));
                }
                _ => {}
            }
            prev_fid = Some(f.file_id);
            if f.path.len() > MAX_SYM_LEN || f.path.as_bytes().contains(&0) {
                return Err(WireError::InvalidUtf8OrNul);
            }
            out.extend_from_slice(&f.file_id.to_le_bytes());
            out.push(f.kind);
            out.extend_from_slice(&(f.path.len() as u32).to_le_bytes());
            out.extend_from_slice(f.path.as_bytes());
        }

        // Strictly ascending 36B fixed `SpanWireEntry`
        let mut prev_node: Option<u64> = None;
        for e in &self.entries {
            match prev_node {
                Some(p) if e.ir_node_id <= p => {
                    return Err(WireError::NonCanonicalOrder("GFTSPAN1 ir_node_id"));
                }
                _ => {}
            }
            prev_node = Some(e.ir_node_id);
            if e.reserved != 0 {
                return Err(WireError::NonZeroReserved);
            }
            out.extend_from_slice(&e.ir_node_id.to_le_bytes()); // 8
            out.extend_from_slice(&e.file_id.to_le_bytes()); // 4
            out.extend_from_slice(&e.byte_start.to_le_bytes()); // 4
            out.extend_from_slice(&e.byte_end.to_le_bytes()); // 4
            out.extend_from_slice(&e.sugar_origin.to_le_bytes()); // 4
            out.extend_from_slice(&e.pass_origin.to_le_bytes()); // 4
            out.push(e.zone); // 1
            out.push(e.kind); // 1
            out.extend_from_slice(&0u16.to_le_bytes()); // 2
            out.extend_from_slice(&e.def_sym_id.to_le_bytes()); // 4 => 36B total
        }

        if (flags & GFTSPAN1_FLAG_HAS_DEFSYM) != 0 {
            out.extend_from_slice(&(self.def_syms.len() as u32).to_le_bytes());
            for sym in &self.def_syms {
                if sym.len() > MAX_SYM_LEN || sym.as_bytes().contains(&0) {
                    return Err(WireError::InvalidUtf8OrNul);
                }
                out.extend_from_slice(&(sym.len() as u32).to_le_bytes());
                out.extend_from_slice(sym.as_bytes());
            }
        }

        if out.len() + 32 > MAX_GFTSPAN1_BYTES {
            return Err(WireError::LimitExceeded("MAX_GFTSPAN1_BYTES"));
        }
        let digest = domain_blake3(DOMAIN_TAG_18, &[(1, &out)])?;
        out.extend_from_slice(&digest);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        if bytes.len() > MAX_GFTSPAN1_BYTES {
            return Err(WireError::LimitExceeded("MAX_GFTSPAN1_BYTES"));
        }
        if bytes.len() < GFTSPAN1_HEADER_LEN + 32 {
            return Err(WireError::UnexpectedEof);
        }
        let body_end = bytes.len() - 32;
        let payload = bytes.get(..body_end).ok_or(WireError::UnexpectedEof)?;
        let digest = bytes.get(body_end..).ok_or(WireError::UnexpectedEof)?;
        let expected_digest = domain_blake3(DOMAIN_TAG_18, &[(1, payload)])?;
        if !ct_eq_bytes(digest, expected_digest.as_slice()) {
            return Err(WireError::DigestMismatch);
        }

        let mut cur = Cursor::new(payload);
        if cur.read_bytes(8)? != GFTSPAN1_MAGIC {
            return Err(WireError::InvalidMagic);
        }
        let ver = cur.read_u16_le()?;
        if ver != GFTSPAN1_VERSION {
            return Err(WireError::UnsupportedVersion(ver));
        }
        let flags = cur.read_u16_le()?;
        if (flags & !GFTSPAN1_FLAG_HAS_DEFSYM) != 0 {
            return Err(WireError::NonZeroReserved);
        }
        let file_count = cur.read_u32_le()? as usize;
        let entry_count = cur.read_u32_le()? as usize;
        let build_hash = cur.read_array_32()?;

        let mut files =
            Vec::with_capacity(bounded_cap(file_count, PREALLOC_CAP, cur.remaining(), 9));
        let mut prev_fid: Option<u32> = None;
        for _ in 0..file_count {
            let file_id = cur.read_u32_le()?;
            match prev_fid {
                Some(p) if file_id <= p => {
                    return Err(WireError::NonCanonicalOrder("GFTSPAN1 file_id"));
                }
                _ => {}
            }
            prev_fid = Some(file_id);
            let kind = cur.read_u8()?;
            let plen = cur.read_u32_le()? as usize;
            let path = cur.read_utf8_no_nul(plen)?;
            files.push(SpanFileEntry {
                file_id,
                kind,
                path,
            });
        }

        let mut entries =
            Vec::with_capacity(bounded_cap(entry_count, PREALLOC_CAP, cur.remaining(), 36));
        let mut prev_node: Option<u64> = None;
        for _ in 0..entry_count {
            let ir_node_id = cur.read_u64_le()?;
            match prev_node {
                Some(p) if ir_node_id <= p => {
                    return Err(WireError::NonCanonicalOrder("GFTSPAN1 ir_node_id"));
                }
                _ => {}
            }
            prev_node = Some(ir_node_id);
            let file_id = cur.read_u32_le()?;
            let byte_start = cur.read_u32_le()?;
            let byte_end = cur.read_u32_le()?;
            let sugar_origin = cur.read_u32_le()?;
            let pass_origin = cur.read_u32_le()?;
            let zone = cur.read_u8()?;
            let kind = cur.read_u8()?;
            let reserved = cur.read_u16_le()?;
            if reserved != 0 {
                return Err(WireError::NonZeroReserved);
            }
            let def_sym_id = cur.read_u32_le()?;
            entries.push(SpanWireEntry {
                ir_node_id,
                file_id,
                byte_start,
                byte_end,
                sugar_origin,
                pass_origin,
                zone,
                kind,
                reserved,
                def_sym_id,
            });
        }

        let mut def_syms = Vec::new();
        if (flags & GFTSPAN1_FLAG_HAS_DEFSYM) != 0 {
            let sym_cnt = cur.read_u32_le()? as usize;
            def_syms = Vec::with_capacity(bounded_cap(sym_cnt, PREALLOC_CAP, cur.remaining(), 4));
            for _ in 0..sym_cnt {
                let slen = cur.read_u32_le()? as usize;
                def_syms.push(cur.read_utf8_no_nul(slen)?);
            }
        }
        cur.finish_exact()?;

        Ok(Self {
            flags,
            build_hash,
            files,
            entries,
            def_syms,
        })
    }
}

// ============================================================================
// 7. GFCBOR1 (strict RFC 8949 Section 4.2 CDE canonical CBOR, iterative parser, DoS-hardened).
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CborValue {
    Unsigned(u64),
    Negative(i128), // Represents -1 - n
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<CborValue>),
    Map(Vec<(CborValue, CborValue)>), // Strictly sorted in RFC 8949 Section 4.2 CDE byte order
    Bool(bool),
    Null,
}

#[derive(Debug, Clone, Copy)]
pub struct CborLimits {
    pub max_depth: usize,
    pub max_bytes: usize,
    pub max_items: usize,
}

impl CborLimits {
    pub const ZONE_A: Self = Self {
        max_depth: MAX_CBOR_DEPTH_ZONE_A,
        max_bytes: 64 * 1024,
        max_items: 4_096,
    };
    pub const ZONE_C: Self = Self {
        max_depth: MAX_CBOR_DEPTH_ZONE_C,
        max_bytes: MAX_GSP2_PAYLOAD_BYTES,
        max_items: MAX_CBOR_ITEMS,
    };
}

fn encode_cbor_head(major: u8, val: u64, out: &mut Vec<u8>) {
    let mt = major << 5;
    if val < 24 {
        out.push(mt | (val as u8));
    } else if val <= u64::from(u8::MAX) {
        out.push(mt | 24);
        out.push(val as u8);
    } else if val <= u64::from(u16::MAX) {
        out.push(mt | 25);
        out.extend_from_slice(&(val as u16).to_be_bytes());
    } else if val <= u64::from(u32::MAX) {
        out.push(mt | 26);
        out.extend_from_slice(&(val as u32).to_be_bytes());
    } else {
        out.push(mt | 27);
        out.extend_from_slice(&val.to_be_bytes());
    }
}

fn decode_cbor_head_canonical(cur: &mut Cursor<'_>) -> Result<(u8, u64), WireError> {
    let ib = cur.read_u8()?;
    let major = ib >> 5;
    let ai = ib & 0x1F;
    let val = match ai {
        0..=23 => u64::from(ai),
        24 => {
            let v = u64::from(cur.read_u8()?);
            if v < 24 {
                return Err(WireError::NonCanonicalVarint);
            }
            v
        }
        25 => {
            let b = cur.read_bytes(2)?;
            let arr: [u8; 2] = b.try_into().map_err(|_| WireError::UnexpectedEof)?;
            let v = u64::from(u16::from_be_bytes(arr));
            if v <= u64::from(u8::MAX) {
                return Err(WireError::NonCanonicalVarint);
            }
            v
        }
        26 => {
            let b = cur.read_bytes(4)?;
            let arr: [u8; 4] = b.try_into().map_err(|_| WireError::UnexpectedEof)?;
            let v = u64::from(u32::from_be_bytes(arr));
            if v <= u64::from(u16::MAX) {
                return Err(WireError::NonCanonicalVarint);
            }
            v
        }
        27 => {
            let b = cur.read_bytes(8)?;
            let arr: [u8; 8] = b.try_into().map_err(|_| WireError::UnexpectedEof)?;
            let v = u64::from_be_bytes(arr);
            if v <= u64::from(u32::MAX) {
                return Err(WireError::NonCanonicalVarint);
            }
            v
        }
        31 => return Err(WireError::UnsupportedCborFeature("indefinite length")),
        _ => {
            return Err(WireError::UnsupportedCborFeature(
                "reserved additional info",
            ));
        }
    };
    Ok((major, val))
}

/// RFC 8949 Section 4.2 CDE key ordering: ascending by canonical byte length, then lexicographically.
fn cde_key_cmp(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

pub fn encode_gfcbor1(val: &CborValue, limits: CborLimits) -> Result<Vec<u8>, WireError> {
    let mut out = Vec::new();
    encode_cbor_inner(val, 0, limits, &mut out)?;
    if out.len() > limits.max_bytes {
        return Err(WireError::LimitExceeded("GFCBOR1 max_bytes"));
    }
    Ok(out)
}

fn encode_cbor_inner(
    val: &CborValue,
    depth: usize,
    limits: CborLimits,
    out: &mut Vec<u8>,
) -> Result<(), WireError> {
    if depth > limits.max_depth {
        return Err(WireError::MaxDepthExceeded(depth));
    }
    match val {
        CborValue::Unsigned(n) => encode_cbor_head(0, *n, out),
        CborValue::Negative(n) => {
            if *n >= 0 {
                return Err(WireError::NonCanonicalVarint);
            }
            let enc = (-1i128 - *n) as u64;
            encode_cbor_head(1, enc, out);
        }
        CborValue::Bytes(b) => {
            encode_cbor_head(2, b.len() as u64, out);
            out.extend_from_slice(b);
        }
        CborValue::Text(s) => {
            encode_cbor_head(3, s.len() as u64, out);
            out.extend_from_slice(s.as_bytes());
        }
        CborValue::Array(items) => {
            encode_cbor_head(4, items.len() as u64, out);
            for item in items {
                encode_cbor_inner(item, depth + 1, limits, out)?;
            }
        }
        CborValue::Map(entries) => {
            // Encode all keys, sort per RFC 8949 Section 4.2, and reject duplicates.
            let mut encoded_pairs: Vec<(Vec<u8>, Vec<u8>)> = Vec::with_capacity(entries.len());
            for (k, v) in entries {
                let mut kb = Vec::new();
                let mut vb = Vec::new();
                encode_cbor_inner(k, depth + 1, limits, &mut kb)?;
                encode_cbor_inner(v, depth + 1, limits, &mut vb)?;
                encoded_pairs.push((kb, vb));
            }
            encoded_pairs.sort_by(|(ka, _), (kb, _)| cde_key_cmp(ka, kb));
            for w in encoded_pairs.windows(2) {
                match (w.first(), w.get(1)) {
                    (Some(a), Some(b)) if a.0 == b.0 => {
                        return Err(WireError::DuplicateKey);
                    }
                    _ => {}
                }
            }
            encode_cbor_head(5, encoded_pairs.len() as u64, out);
            for (kb, vb) in encoded_pairs {
                out.extend_from_slice(&kb);
                out.extend_from_slice(&vb);
            }
        }
        CborValue::Bool(false) => out.push(0xF4),
        CborValue::Bool(true) => out.push(0xF5),
        CborValue::Null => out.push(0xF6),
    }
    Ok(())
}

enum CborFrame {
    Array {
        remaining: usize,
        items: Vec<CborValue>,
    },
    Map {
        remaining_pairs: usize,
        entries: Vec<(CborValue, CborValue)>,
        pending_key: Option<(CborValue, Vec<u8>)>,
        prev_key_bytes: Option<Vec<u8>>,
        expecting_key: bool,
    },
}

/// Purely iterative (zero-recursion) `GFCBOR1` decoder guarding against deep-nesting stack overflow and out-of-order key attacks.
pub fn decode_gfcbor1(bytes: &[u8], limits: CborLimits) -> Result<CborValue, WireError> {
    if bytes.len() > limits.max_bytes {
        return Err(WireError::LimitExceeded("GFCBOR1 max_bytes"));
    }
    let mut cur = Cursor::new(bytes);
    let mut stack: Vec<CborFrame> = Vec::new();
    let mut item_count: usize = 0;

    loop {
        item_count = item_count.saturating_add(1);
        if item_count > limits.max_items {
            return Err(WireError::LimitExceeded("GFCBOR1 max_items"));
        }

        let elem_start = cur.pos;
        let (major, arg) = decode_cbor_head_canonical(&mut cur)?;
        let produced: Option<CborValue> = match major {
            0 => Some(CborValue::Unsigned(arg)),
            1 => Some(CborValue::Negative(-1i128 - i128::from(arg))),
            2 => {
                let len =
                    usize::try_from(arg).map_err(|_| WireError::LimitExceeded("cbor bytes"))?;
                if len > limits.max_bytes {
                    return Err(WireError::LimitExceeded("cbor bytes"));
                }
                Some(CborValue::Bytes(cur.read_bytes(len)?.to_vec()))
            }
            3 => {
                let len =
                    usize::try_from(arg).map_err(|_| WireError::LimitExceeded("cbor text"))?;
                if len > limits.max_bytes {
                    return Err(WireError::LimitExceeded("cbor text"));
                }
                let raw = cur.read_bytes(len)?;
                let s = std::str::from_utf8(raw).map_err(|_| WireError::InvalidUtf8OrNul)?;
                Some(CborValue::Text(s.to_owned()))
            }
            4 => {
                let len =
                    usize::try_from(arg).map_err(|_| WireError::LimitExceeded("cbor array"))?;
                if len == 0 {
                    Some(CborValue::Array(Vec::new()))
                } else {
                    let next_depth = stack.len() + 1;
                    if next_depth > limits.max_depth {
                        return Err(WireError::MaxDepthExceeded(next_depth));
                    }
                    let cap = bounded_cap(len, CBOR_PREALLOC_CAP, cur.remaining(), 1);
                    stack.push(CborFrame::Array {
                        remaining: len,
                        items: Vec::with_capacity(cap),
                    });
                    None
                }
            }
            5 => {
                let len = usize::try_from(arg).map_err(|_| WireError::LimitExceeded("cbor map"))?;
                if len == 0 {
                    Some(CborValue::Map(Vec::new()))
                } else {
                    let next_depth = stack.len() + 1;
                    if next_depth > limits.max_depth {
                        return Err(WireError::MaxDepthExceeded(next_depth));
                    }
                    let cap = bounded_cap(len, CBOR_PREALLOC_CAP, cur.remaining(), 2);
                    stack.push(CborFrame::Map {
                        remaining_pairs: len,
                        entries: Vec::with_capacity(cap),
                        pending_key: None,
                        prev_key_bytes: None,
                        expecting_key: true,
                    });
                    None
                }
            }
            7 => match arg {
                20 => Some(CborValue::Bool(false)),
                21 => Some(CborValue::Bool(true)),
                22 => Some(CborValue::Null),
                _ => return Err(WireError::UnsupportedCborFeature("simple/float")),
            },
            _ => return Err(WireError::UnsupportedCborFeature("cbor tag")),
        };

        let Some(mut val) = produced else {
            continue;
        };
        let mut val_raw_end = cur.pos;
        let mut val_raw_start = elem_start;

        // Reduce upward along the explicit stack.
        loop {
            match stack.pop() {
                None => {
                    cur.finish_exact()?;
                    return Ok(val);
                }
                Some(CborFrame::Array {
                    mut remaining,
                    mut items,
                }) => {
                    items.push(val);
                    remaining -= 1;
                    if remaining == 0 {
                        val = CborValue::Array(items);
                        val_raw_start = 0; // Container keys are re-encoded at the parent level to obtain exact canonical bytes
                        val_raw_end = 0;
                    } else {
                        stack.push(CborFrame::Array { remaining, items });
                        break;
                    }
                }
                Some(CborFrame::Map {
                    mut remaining_pairs,
                    mut entries,
                    mut pending_key,
                    mut prev_key_bytes,
                    expecting_key,
                }) => {
                    if expecting_key {
                        let key_bytes = if val_raw_end > val_raw_start {
                            bytes
                                .get(val_raw_start..val_raw_end)
                                .ok_or(WireError::UnexpectedEof)?
                                .to_vec()
                        } else {
                            encode_gfcbor1(&val, limits)?
                        };
                        if let Some(ref prev) = prev_key_bytes {
                            match cde_key_cmp(prev, &key_bytes) {
                                std::cmp::Ordering::Equal => return Err(WireError::DuplicateKey),
                                std::cmp::Ordering::Greater => {
                                    return Err(WireError::NonCanonicalOrder("GFCBOR1 map keys"));
                                }
                                std::cmp::Ordering::Less => {}
                            }
                        }
                        prev_key_bytes = Some(key_bytes.clone());
                        pending_key = Some((val, key_bytes));
                        stack.push(CborFrame::Map {
                            remaining_pairs,
                            entries,
                            pending_key,
                            prev_key_bytes,
                            expecting_key: false,
                        });
                        break;
                    } else {
                        let (k, _) = pending_key.take().ok_or(WireError::UnexpectedEof)?;
                        entries.push((k, val));
                        remaining_pairs -= 1;
                        if remaining_pairs == 0 {
                            val = CborValue::Map(entries);
                            val_raw_start = 0;
                            val_raw_end = 0;
                        } else {
                            stack.push(CborFrame::Map {
                                remaining_pairs,
                                entries,
                                pending_key: None,
                                prev_key_bytes,
                                expecting_key: true,
                            });
                            break;
                        }
                    }
                }
            }
        }
    }
}

// ============================================================================
// 8. GSP2 (`PersistedCps<S>` persisted state-machine snapshot: 64B LE header + GFCBOR1 + BLAKE3).
// ============================================================================

pub const GSP2_MAGIC: &[u8; 4] = b"GSP2";
pub const GSP2_VERSION: u16 = 2;
pub const GSP2_HEADER_LEN: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gsp2Snapshot {
    pub flags: u16,
    pub epoch_id: u64,
    pub schema_hash: [u8; 32],
    pub state_variant: u32,
    pub payload: CborValue,
}

impl Gsp2Snapshot {
    pub fn encode(&self) -> Result<Vec<u8>, WireError> {
        let cbor_bytes = encode_gfcbor1(&self.payload, CborLimits::ZONE_C)?;
        if cbor_bytes.len() > MAX_GSP2_PAYLOAD_BYTES {
            return Err(WireError::LimitExceeded("MAX_GSP2_PAYLOAD_BYTES"));
        }
        let mut out = Vec::with_capacity(GSP2_HEADER_LEN + cbor_bytes.len() + 32);
        // 64B Header: 4 + 2 + 2 + 8 + 32 + 4 + 4 + 8 = 64
        out.extend_from_slice(GSP2_MAGIC);
        out.extend_from_slice(&GSP2_VERSION.to_le_bytes());
        out.extend_from_slice(&self.flags.to_le_bytes());
        out.extend_from_slice(&self.epoch_id.to_le_bytes());
        out.extend_from_slice(&self.schema_hash);
        out.extend_from_slice(&self.state_variant.to_le_bytes());
        out.extend_from_slice(&(cbor_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u64.to_le_bytes()); // reserved = 0
        out.extend_from_slice(&cbor_bytes);

        let digest = domain_blake3(DOMAIN_TAG_13, &[(1, &out)])?;
        out.extend_from_slice(&digest);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, WireError> {
        if bytes.len() < GSP2_HEADER_LEN + 32 {
            return Err(WireError::UnexpectedEof);
        }
        let body_end = bytes.len() - 32;
        let frame_body = bytes.get(..body_end).ok_or(WireError::UnexpectedEof)?;
        let digest = bytes.get(body_end..).ok_or(WireError::UnexpectedEof)?;
        let expected_digest = domain_blake3(DOMAIN_TAG_13, &[(1, frame_body)])?;
        if !ct_eq_bytes(digest, expected_digest.as_slice()) {
            return Err(WireError::DigestMismatch);
        }

        let mut cur = Cursor::new(frame_body);
        if cur.read_bytes(4)? != GSP2_MAGIC {
            return Err(WireError::InvalidMagic);
        }
        let ver = cur.read_u16_le()?;
        if ver != GSP2_VERSION {
            return Err(WireError::UnsupportedVersion(ver));
        }
        let flags = cur.read_u16_le()?;
        let epoch_id = cur.read_u64_le()?;
        let schema_hash = cur.read_array_32()?;
        let state_variant = cur.read_u32_le()?;
        let payload_len = cur.read_u32_le()? as usize;
        let reserved = cur.read_u64_le()?;
        if reserved != 0 {
            return Err(WireError::NonZeroReserved);
        }
        if payload_len > MAX_GSP2_PAYLOAD_BYTES {
            return Err(WireError::LimitExceeded("MAX_GSP2_PAYLOAD_BYTES"));
        }
        let cbor_slice = cur.read_bytes(payload_len)?;
        cur.finish_exact()?;

        let payload = decode_gfcbor1(cbor_slice, CborLimits::ZONE_C)?;
        Ok(Self {
            flags,
            epoch_id,
            schema_hash,
            state_variant,
            payload,
        })
    }
}

// ============================================================================
// 9. Zero-dependency, zero-`unsafe`, zero-indexing pure Rust SHA-256 (FIPS 180-4) and BLAKE3 digest kernels.
// ============================================================================

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256_bytes(input: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(input.len() + 72);
    padded.extend_from_slice(input);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let (blocks, _) = padded.as_chunks::<64>();
    for chunk in blocks {
        let mut w = [0u32; 64];
        for (i, word_bytes) in chunk.as_chunks::<4>().0.iter().enumerate() {
            if let Some(slot) = w.get_mut(i) {
                *slot = u32::from_be_bytes(*word_bytes);
            }
        }
        for i in 16..64 {
            let w15 = w.get(i - 15).copied().unwrap_or(0);
            let w2 = w.get(i - 2).copied().unwrap_or(0);
            let w16 = w.get(i - 16).copied().unwrap_or(0);
            let w7 = w.get(i - 7).copied().unwrap_or(0);
            let s0 = w15.rotate_right(7) ^ w15.rotate_right(18) ^ (w15 >> 3);
            let s1 = w2.rotate_right(17) ^ w2.rotate_right(19) ^ (w2 >> 10);
            if let Some(slot) = w.get_mut(i) {
                *slot = w16.wrapping_add(s0).wrapping_add(w7).wrapping_add(s1);
            }
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let ki = SHA256_K.get(i).copied().unwrap_or(0);
            let wi = w.get(i).copied().unwrap_or(0);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(ki)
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
        let add = [a, b, c, d, e, f, g, hh];
        for (dst, src) in h.iter_mut().zip(add.iter()) {
            *dst = dst.wrapping_add(*src);
        }
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        if let Some(dst) = out.get_mut(i * 4..i * 4 + 4) {
            dst.copy_from_slice(&word.to_be_bytes());
        }
    }
    out
}

const BLAKE3_IV: [u32; 8] = [
    0x6A09E667, 0xBB67AE85, 0x3C6EF372, 0xA54FF53A, 0x510E527F, 0x9B05688C, 0x1F83D9AB, 0x5BE0CD19,
];
const BLAKE3_MSG_PERM: [usize; 16] = [2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8];
const B3_CHUNK_START: u32 = 1 << 0;
const B3_CHUNK_END: u32 = 1 << 1;
const B3_PARENT: u32 = 1 << 2;
const B3_ROOT: u32 = 1 << 3;

fn b3_g(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize, mx: u32, my: u32) {
    let va = s.get(a).copied().unwrap_or(0);
    let vb = s.get(b).copied().unwrap_or(0);
    let vc = s.get(c).copied().unwrap_or(0);
    let vd = s.get(d).copied().unwrap_or(0);

    let va = va.wrapping_add(vb).wrapping_add(mx);
    let vd = (vd ^ va).rotate_right(16);
    let vc = vc.wrapping_add(vd);
    let vb = (vb ^ vc).rotate_right(12);
    let va = va.wrapping_add(vb).wrapping_add(my);
    let vd = (vd ^ va).rotate_right(8);
    let vc = vc.wrapping_add(vd);
    let vb = (vb ^ vc).rotate_right(7);

    if let Some(x) = s.get_mut(a) {
        *x = va;
    }
    if let Some(x) = s.get_mut(b) {
        *x = vb;
    }
    if let Some(x) = s.get_mut(c) {
        *x = vc;
    }
    if let Some(x) = s.get_mut(d) {
        *x = vd;
    }
}

fn b3_round(s: &mut [u32; 16], m: &[u32; 16]) {
    let g = |i: usize| m.get(i).copied().unwrap_or(0);
    b3_g(s, 0, 4, 8, 12, g(0), g(1));
    b3_g(s, 1, 5, 9, 13, g(2), g(3));
    b3_g(s, 2, 6, 10, 14, g(4), g(5));
    b3_g(s, 3, 7, 11, 15, g(6), g(7));
    b3_g(s, 0, 5, 10, 15, g(8), g(9));
    b3_g(s, 1, 6, 11, 12, g(10), g(11));
    b3_g(s, 2, 7, 8, 13, g(12), g(13));
    b3_g(s, 3, 4, 9, 14, g(14), g(15));
}

fn b3_compress(
    cv: &[u32; 8],
    block: &[u32; 16],
    counter: u64,
    block_len: u32,
    flags: u32,
) -> [u32; 16] {
    let [cv0, cv1, cv2, cv3, cv4, cv5, cv6, cv7] = *cv;
    let [iv0, iv1, iv2, iv3, ..] = BLAKE3_IV;
    let mut state = [
        cv0,
        cv1,
        cv2,
        cv3,
        cv4,
        cv5,
        cv6,
        cv7,
        iv0,
        iv1,
        iv2,
        iv3,
        counter as u32,
        (counter >> 32) as u32,
        block_len,
        flags,
    ];
    let mut m = *block;
    for r in 0..7 {
        b3_round(&mut state, &m);
        if r < 6 {
            let mut permuted = [0u32; 16];
            for (i, &p) in BLAKE3_MSG_PERM.iter().enumerate() {
                if let (Some(dst), Some(&src)) = (permuted.get_mut(i), m.get(p)) {
                    *dst = src;
                }
            }
            m = permuted;
        }
    }
    for i in 0..8 {
        let hi_opt = state.get(i + 8).copied();
        if let (Some(lo), Some(hi)) = (state.get_mut(i), hi_opt) {
            *lo ^= hi;
        }
        if let (Some(hi), Some(&c)) = (state.get_mut(i + 8), cv.get(i)) {
            *hi ^= c;
        }
    }
    state
}

fn b3_words_from_le(block: &[u8]) -> [u32; 16] {
    let mut words = [0u32; 16];
    let mut padded = [0u8; 64];
    let copy_len = block.len().min(64);
    if let (Some(dst), Some(src)) = (padded.get_mut(..copy_len), block.get(..copy_len)) {
        dst.copy_from_slice(src);
    }
    for (i, c) in padded.as_chunks::<4>().0.iter().enumerate() {
        if let Some(dst) = words.get_mut(i) {
            *dst = u32::from_le_bytes(*c);
        }
    }
    words
}

/// Full Merkle-tree pure Rust BLAKE3 implementation (zero dependencies, zero `unsafe`).
pub fn blake3_bytes(input: &[u8]) -> [u8; 32] {
    let mut cv_stack: Vec<[u32; 8]> = Vec::new();
    let total_chunks = if input.is_empty() {
        1
    } else {
        input.len().div_ceil(1024)
    };

    for chunk_idx in 0..total_chunks {
        let start = chunk_idx * 1024;
        let end = (start + 1024).min(input.len());
        let chunk = input.get(start..end).unwrap_or(&[]);
        let mut cv = BLAKE3_IV;
        let blocks = if chunk.is_empty() {
            1
        } else {
            chunk.len().div_ceil(64)
        };
        let is_single_chunk = total_chunks == 1;

        for b_idx in 0..blocks {
            let b_start = b_idx * 64;
            let b_end = (b_start + 64).min(chunk.len());
            let b_slice = chunk.get(b_start..b_end).unwrap_or(&[]);
            let mut flags = 0u32;
            if b_idx == 0 {
                flags |= B3_CHUNK_START;
            }
            if b_idx + 1 == blocks {
                flags |= B3_CHUNK_END;
                if is_single_chunk {
                    flags |= B3_ROOT;
                }
            }
            let words = b3_words_from_le(b_slice);
            let out16 = b3_compress(&cv, &words, chunk_idx as u64, b_slice.len() as u32, flags);
            let mut next_cv = [0u32; 8];
            if let Some(lo) = out16.get(..8) {
                next_cv.copy_from_slice(lo);
            }
            cv = next_cv;
        }

        if is_single_chunk {
            return words_to_le_32(&cv);
        }

        cv_stack.push(cv);
        let mut total = (chunk_idx + 1) as u64;
        while (total & 1) == 0 {
            let right = cv_stack.pop().unwrap_or(BLAKE3_IV);
            let left = cv_stack.pop().unwrap_or(BLAKE3_IV);
            let mut parent_block = [0u32; 16];
            if let Some(l) = parent_block.get_mut(..8) {
                l.copy_from_slice(&left);
            }
            if let Some(r) = parent_block.get_mut(8..16) {
                r.copy_from_slice(&right);
            }
            let is_root = (chunk_idx + 1 == total_chunks) && cv_stack.is_empty();
            let flags = B3_PARENT | if is_root { B3_ROOT } else { 0 };
            let out16 = b3_compress(&BLAKE3_IV, &parent_block, 0, 64, flags);
            let mut pcv = [0u32; 8];
            if let Some(lo) = out16.get(..8) {
                pcv.copy_from_slice(lo);
            }
            if is_root {
                return words_to_le_32(&pcv);
            }
            cv_stack.push(pcv);
            total >>= 1;
        }
    }

    while cv_stack.len() > 1 {
        let right = cv_stack.pop().unwrap_or(BLAKE3_IV);
        let left = cv_stack.pop().unwrap_or(BLAKE3_IV);
        let mut parent_block = [0u32; 16];
        if let Some(l) = parent_block.get_mut(..8) {
            l.copy_from_slice(&left);
        }
        if let Some(r) = parent_block.get_mut(8..16) {
            r.copy_from_slice(&right);
        }
        let is_root = cv_stack.is_empty();
        let flags = B3_PARENT | if is_root { B3_ROOT } else { 0 };
        let out16 = b3_compress(&BLAKE3_IV, &parent_block, 0, 64, flags);
        let mut pcv = [0u32; 8];
        if let Some(lo) = out16.get(..8) {
            pcv.copy_from_slice(lo);
        }
        cv_stack.push(pcv);
    }

    let root = cv_stack.pop().unwrap_or(BLAKE3_IV);
    words_to_le_32(&root)
}

fn words_to_le_32(w: &[u32; 8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (i, word) in w.iter().enumerate() {
        if let Some(dst) = out.get_mut(i * 4..i * 4 + 4) {
            dst.copy_from_slice(&word.to_le_bytes());
        }
    }
    out
}

// ============================================================================
// 10. Binary test vectors (round-trip + adversarial mutation rejection + 22-domain registry checks).
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn test_22_domain_registry_uniqueness_and_isolation() {
        assert_eq!(DOMAIN_REGISTRY.len(), 22);
        let mut seen_tags: BTreeSet<&'static [u8]> = BTreeSet::new();
        let mut tcb_count = 0usize;
        let mut non_tcb_count = 0usize;

        for (idx, spec) in DOMAIN_REGISTRY.iter().enumerate() {
            assert_eq!(spec.id as usize, idx + 1);
            assert!(
                spec.tag.ends_with(b"\0"),
                "domain tag must be NUL-terminated"
            );
            assert!(seen_tags.insert(spec.tag), "duplicate domain tag detected");
            match spec.algorithm {
                HashAlgorithm::Sha256Tcb => tcb_count += 1,
                HashAlgorithm::Blake3NonTcb => non_tcb_count += 1,
            }
        }
        assert_eq!(tcb_count, 11);
        assert_eq!(non_tcb_count, 11);

        // Identical input under different domains must produce distinct digests (cross-domain collision resistance).
        let h1 = domain_sha256(DOMAIN_TAG_01, &[(1, b"payload")]).unwrap();
        let h2 = domain_sha256(DOMAIN_TAG_02, &[(1, b"payload")]).unwrap();
        assert_ne!(h1, h2);
    }

    #[test]
    fn test_standard_sha256_and_blake3_vectors() {
        // FIPS 180-4 SHA-256("abc")
        let sha_abc = sha256_bytes(b"abc");
        let expected_sha = [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad,
        ];
        assert_eq!(sha_abc, expected_sha);

        // Official BLAKE3("")
        let b3_empty = blake3_bytes(b"");
        let expected_b3 = [
            0xaf, 0x13, 0x49, 0xb9, 0xf5, 0xf9, 0xa1, 0xa6, 0xa0, 0x40, 0x4d, 0xea, 0x36, 0xdc,
            0xc9, 0x49, 0x9b, 0xcb, 0x25, 0xc9, 0xad, 0xc1, 0x12, 0xb7, 0xcc, 0x9a, 0x93, 0xca,
            0xe4, 0x1f, 0x32, 0x62,
        ];
        assert_eq!(b3_empty, expected_b3);
    }

    #[test]
    fn test_gfc1_v2_roundtrip_and_strict_rejection() {
        let cert = Gfc1Certificate {
            flags: GFC1_FLAG_HAS_WITNESS,
            ast_fn_sha256: [0x11; 32],
            vc_sha256: [0x22; 32],
            fn_symbol: "ledger::transfer".to_owned(),
            terms: vec![
                Gfc1Term {
                    kind: 0,
                    lhs: 0,
                    rhs: 0,
                },
                Gfc1Term {
                    kind: 0,
                    lhs: 1,
                    rhs: 0,
                },
                Gfc1Term {
                    kind: 1,
                    lhs: 0,
                    rhs: 1,
                },
            ],
            clauses: vec![vec![-3, 1, 2], vec![-1, 4]],
            steps: vec![
                Gfc1Step {
                    opcode: Gfc1Opcode::Farkas,
                    clause_id: 0,
                    hints: vec![1, 1],
                },
                Gfc1Step {
                    opcode: Gfc1Opcode::MapDelta,
                    clause_id: 1,
                    hints: vec![0],
                },
                Gfc1Step {
                    opcode: Gfc1Opcode::SlabUndoInv,
                    clause_id: 1,
                    hints: vec![],
                },
            ],
            witness_pred_sha256: Some([0x33; 32]),
        };

        let bytes = cert.encode(true).expect("strict encode must succeed");
        assert_eq!(bytes.get(..4), Some(GFC1_MAGIC.as_slice()));
        let decoded = Gfc1Certificate::decode(&bytes, true).expect("strict decode must succeed");
        assert_eq!(cert, decoded);

        // Flipping a single bit must trigger `DigestMismatch`.
        let mut tampered = bytes.clone();
        if let Some(b) = tampered.get_mut(82) {
            *b ^= 0x01;
        }
        assert_eq!(
            Gfc1Certificate::decode(&tampered, true),
            Err(WireError::DigestMismatch)
        );

        // `0xFF` DevHole must be rejected in strict mode and permitted in non-strict mode.
        let mut hole_cert = cert;
        hole_cert.steps.push(Gfc1Step {
            opcode: Gfc1Opcode::DevHole,
            clause_id: 0,
            hints: vec![],
        });
        assert_eq!(
            hole_cert.encode(true),
            Err(WireError::DevHoleForbiddenInStrictMode)
        );
        let dev_bytes = hole_cert.encode(false).expect("dev mode allows 0xFF");
        assert_eq!(
            Gfc1Certificate::decode(&dev_bytes, true),
            Err(WireError::DevHoleForbiddenInStrictMode)
        );
    }

    #[test]
    fn test_gfi1_gftspan1_gsp2_roundtrip() {
        // GFI1 v2
        let mut sections = BTreeMap::new();
        sections.insert(GFI1_SEC_PKG_META, b"pkg=gift-ledger@1.0.0".to_vec());
        sections.insert(GFI1_SEC_SCHEMA_WIRE_MANIFEST, b"schema_v2".to_vec());
        let iface = Gfi1Interface {
            flags: 0x0002,
            type_effect_hash: [0xA1; 32],
            zone_seam_hash: [0xA2; 32],
            memir_contract_hash: [0xA3; 32],
            spec_summary_hash: [0xA4; 32],
            core_m0_surface_hash: [0xA5; 32],
            schema_wire_hash: [0xA6; 32],
            sections,
        };
        let iface_bytes = iface.encode().unwrap();
        assert_eq!(Gfi1Interface::decode(&iface_bytes).unwrap(), iface);

        // GFTSPAN1
        let span_tbl = GftSpanTable {
            flags: GFTSPAN1_FLAG_HAS_DEFSYM,
            build_hash: [0xB1; 32],
            files: vec![SpanFileEntry {
                file_id: 1,
                kind: 0,
                path: "src/ledger.gift".to_owned(),
            }],
            entries: vec![SpanWireEntry {
                ir_node_id: 100,
                file_id: 1,
                byte_start: 12,
                byte_end: 48,
                sugar_origin: 0,
                pass_origin: 2,
                zone: 0,
                kind: 1,
                reserved: 0,
                def_sym_id: 0,
            }],
            def_syms: vec!["ledger::transfer".to_owned()],
        };
        let span_bytes = span_tbl.encode().unwrap();
        assert_eq!(GftSpanTable::decode(&span_bytes).unwrap(), span_tbl);

        // GSP2 + GFCBOR1
        let snap = Gsp2Snapshot {
            flags: 0,
            epoch_id: 42,
            schema_hash: [0xC1; 32],
            state_variant: 3,
            payload: CborValue::Map(vec![
                (CborValue::Text("zz".to_owned()), CborValue::Unsigned(99)),
                (CborValue::Text("a".to_owned()), CborValue::Bool(true)),
            ]),
        };
        let snap_bytes = snap.encode().unwrap();
        let dec = Gsp2Snapshot::decode(&snap_bytes).unwrap();
        // RFC 8949 Section 4.2 ordering: `"a"` (len 1) must precede `"zz"` (len 2).
        if let CborValue::Map(ref pairs) = dec.payload {
            assert_eq!(
                pairs.first().map(|(k, _)| k),
                Some(&CborValue::Text("a".to_owned()))
            );
            assert_eq!(
                pairs.get(1).map(|(k, _)| k),
                Some(&CborValue::Text("zz".to_owned()))
            );
        } else {
            panic!("expected CBOR map");
        }
    }

    #[test]
    fn test_gfcbor1_dos_depth_and_canonical_rejection() {
        // 1. Construct a depth-18 nested array; Zone A (limit 16) must reject it.
        let mut deep_bytes = vec![0x81u8; 18];
        deep_bytes.push(0x00);
        assert!(matches!(
            decode_gfcbor1(&deep_bytes, CborLimits::ZONE_A),
            Err(WireError::MaxDepthExceeded(_))
        ));

        // 2. Non-minimal integer encoding (`0x18 0x05` for 5 instead of canonical `0x05`) must be rejected.
        assert_eq!(
            decode_gfcbor1(&[0x18, 0x05], CborLimits::ZONE_C),
            Err(WireError::NonCanonicalVarint)
        );

        // 3. Out-of-order map keys (`"bb"` before `"a"`) must be rejected.
        let bad_map = [0xA2, 0x62, b'b', b'b', 0x01, 0x61, b'a', 0x02];
        assert_eq!(
            decode_gfcbor1(&bad_map, CborLimits::ZONE_C),
            Err(WireError::NonCanonicalOrder("GFCBOR1 map keys"))
        );

        // 4. Duplicate map keys must be rejected.
        let dup_map = [0xA2, 0x61, b'a', 0x01, 0x61, b'a', 0x02];
        assert_eq!(
            decode_gfcbor1(&dup_map, CborLimits::ZONE_C),
            Err(WireError::DuplicateKey)
        );
    }

    #[test]
    fn test_ct_eq_bytes_and_gfc1_section_and_step_bounds() {
        assert!(ct_eq_bytes(b"digest-32-bytes", b"digest-32-bytes"));
        assert!(!ct_eq_bytes(b"digest-32-bytes", b"digest-32-byteX"));
        assert!(!ct_eq_bytes(b"short", b"longer"));

        // Out-of-bounds step.clause_id must be rejected on decode.
        let bad_clause_cert = Gfc1Certificate {
            flags: 0,
            ast_fn_sha256: [0x11; 32],
            vc_sha256: [0x22; 32],
            fn_symbol: "m::f".to_owned(),
            terms: vec![],
            clauses: vec![vec![1]],
            steps: vec![Gfc1Step {
                opcode: Gfc1Opcode::Input,
                clause_id: 1,
                hints: vec![],
            }],
            witness_pred_sha256: None,
        };
        let encoded_bad_clause = bad_clause_cert.encode(true).expect("encode succeeds");
        assert_eq!(
            Gfc1Certificate::decode(&encoded_bad_clause, true),
            Err(WireError::IndexOutOfBounds("GFC1 step.clause_id"))
        );

        // Out-of-bounds step.hints must be rejected on decode.
        let bad_hint_cert = Gfc1Certificate {
            flags: 0,
            ast_fn_sha256: [0x11; 32],
            vc_sha256: [0x22; 32],
            fn_symbol: "m::f".to_owned(),
            terms: vec![],
            clauses: vec![vec![1]],
            steps: vec![Gfc1Step {
                opcode: Gfc1Opcode::Rup,
                clause_id: 0,
                hints: vec![2],
            }],
            witness_pred_sha256: None,
        };
        let encoded_bad_hint = bad_hint_cert.encode(true).expect("encode succeeds");
        assert_eq!(
            Gfc1Certificate::decode(&encoded_bad_hint, true),
            Err(WireError::IndexOutOfBounds("GFC1 step.hints"))
        );

        // Missing mandatory STEPS section must be rejected on decode.
        let mut sec_meta = Vec::new();
        sec_meta.extend_from_slice(&1u32.to_le_bytes());
        sec_meta.push(b'f');
        let sections: [(u16, u32, &[u8]); 3] = [
            (GFC1_SEC_META, 1, &sec_meta),
            (GFC1_SEC_TERMS, 0, &[]),
            (GFC1_SEC_CLAUSES, 0, &[]),
        ];
        let dir_bytes = sections.len() * 16;
        let body_bytes: usize = sections.iter().map(|(_, _, d)| d.len()).sum();
        let total_len = GFC1_HEADER_LEN + dir_bytes + body_bytes + 32;
        let mut raw = Vec::with_capacity(total_len);
        raw.extend_from_slice(GFC1_MAGIC);
        raw.extend_from_slice(&GFC1_VERSION_V2.to_le_bytes());
        raw.extend_from_slice(&0u16.to_le_bytes());
        raw.extend_from_slice(&(total_len as u32).to_le_bytes());
        raw.extend_from_slice(&(sections.len() as u32).to_le_bytes());
        raw.extend_from_slice(&[0x11; 32]);
        raw.extend_from_slice(&[0x22; 32]);
        let mut off = (GFC1_HEADER_LEN + dir_bytes) as u32;
        for (tag, cnt, data) in &sections {
            raw.extend_from_slice(&tag.to_le_bytes());
            raw.extend_from_slice(&0u16.to_le_bytes());
            raw.extend_from_slice(&off.to_le_bytes());
            raw.extend_from_slice(&(data.len() as u32).to_le_bytes());
            raw.extend_from_slice(&cnt.to_le_bytes());
            off = off.saturating_add(data.len() as u32);
        }
        for (_, _, data) in &sections {
            raw.extend_from_slice(data);
        }
        let digest = domain_sha256(DOMAIN_TAG_09, &[(1, &raw)]).expect("hash");
        raw.extend_from_slice(&digest);
        assert_eq!(
            Gfc1Certificate::decode(&raw, true),
            Err(WireError::MissingMandatorySection("STEPS"))
        );
    }
}
