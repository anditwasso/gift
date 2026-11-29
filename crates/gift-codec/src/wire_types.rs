// SPDX-License-Identifier: MPL-2.0
//! @spec(MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md)
//!
//! Single-source-of-truth, zero-dependency shared wire primitives for the Gift
//! workspace:
//! - All 9 frozen binary wire-format magic constants and [`WireFormatKind`].
//! - All 22 cryptographic domain-separation tags (`GIFT:<X>:V1\0`) and the
//!   injective length-prefixed [`encode_domain_separated_frame`] encoder.
//! - Shared canonical protocol enums: [`CanonicalWireError`],
//!   [`CanonicalHashAlgorithm`], [`CanonicalEvidenceLevel`], and
//!   [`CanonicalSchemaVersion`].

use crate::protocol_constants::WIRE_MAGIC_GFC1;
use crate::protocol_constants::WIRE_MAGIC_GFCBOR1;
use crate::protocol_constants::WIRE_MAGIC_GFI1;
use crate::protocol_constants::WIRE_MAGIC_GFTREC01;
use crate::protocol_constants::WIRE_MAGIC_GFTSPAN2;
use crate::protocol_constants::WIRE_MAGIC_GFVM1;
use std::error::Error;
use std::fmt;

// ============================================================================
// 1. Frozen Wire Magic Constants (9 Canonical Binary Wire Formats)
// ============================================================================

/// Wire magic for Wall 2 independent proof DAG certificates (`GFC1 v2`).
pub const MAGIC_GFC1: &[u8; 4] = b"GFC1";

/// Wire magic for Salsa incremental module interface summaries (`GFI1 v2`).
pub const MAGIC_GFI1: &[u8; 4] = b"GFI1";

/// Wire magic for bidirectional source-map span tables (`GFTSPAN2`).
pub const MAGIC_GFTSPAN2: &[u8; 8] = b"GFTSPAN2";

/// Legacy wire magic for deprecated `GFTSPAN1` source-map span tables (inbound compatibility only).
pub const MAGIC_GFTSPAN1_LEGACY: &[u8; 8] = b"GFTSPAN1";

/// Compatibility alias pointing to [`MAGIC_GFTSPAN2`] for downstream callers not yet migrated.
pub const MAGIC_GFTSPAN1: &[u8; 8] = MAGIC_GFTSPAN2;

/// Wire magic for deterministic canonical CBOR envelopes (`GFCBOR1\0`).
pub const MAGIC_GFCBOR1: &[u8; 8] = b"GFCBOR1\0";

/// Wire magic for deterministic shadow-replay and DST event journals (`GFTREC01`).
pub const MAGIC_GFTREC01: &[u8; 8] = b"GFTREC01";

/// Wire magic for `PersistedCps` 24-byte W3C TraceContext propagation frames (`GFCP`).
pub const MAGIC_GFCP: &[u8; 4] = b"GFCP";

/// Wire magic for post-quantum crypto-agile versioned wire envelopes (`GFTAGL01`).
pub const MAGIC_GFTAGL01: &[u8; 8] = b"GFTAGL01";

/// Wire magic for `gift-vm` 16-byte register bytecode modules (`GFVM1`).
pub const MAGIC_GFVM1: &[u8; 5] = b"GFVM1";

/// Wire magic for Merkle/SLSA content-addressed artifact store bindings (`GFCAS2`).
pub const MAGIC_GFCAS2: &[u8; 6] = b"GFCAS2";

/// Complete ordered array of all 9 frozen canonical binary wire-format magics.
pub const ALL_WIRE_MAGICS: [&[u8]; 9] = [
    MAGIC_GFC1,
    MAGIC_GFI1,
    MAGIC_GFTSPAN2,
    MAGIC_GFCBOR1,
    MAGIC_GFTREC01,
    MAGIC_GFCP,
    MAGIC_GFTAGL01,
    MAGIC_GFVM1,
    MAGIC_GFCAS2,
];

/// Enumeration of all 9 frozen canonical Gift binary wire formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WireFormatKind {
    /// Wall 2 proof DAG certificate (`GFC1`).
    Gfc1,
    /// Salsa incremental module interface (`GFI1`).
    Gfi1,
    /// Bidirectional source-map span table (`GFTSPAN2`; variant `GftSpan1` retained for compatibility).
    GftSpan1,
    /// Deterministic canonical CBOR envelope (`GFCBOR1\0`).
    Gfcbor1,
    /// Deterministic shadow-replay and DST journal (`GFTREC01`).
    GftRec01,
    /// `PersistedCps` TraceContext propagation frame (`GFCP`).
    Gfcp,
    /// Post-quantum crypto-agile versioned envelope (`GFTAGL01`).
    GftAgl01,
    /// `gift-vm` register bytecode module (`GFVM1`).
    Gfvm1,
    /// Merkle/SLSA content-addressed artifact binding (`GFCAS2`).
    Gfcas2,
}

impl WireFormatKind {
    /// Complete ordered list of all 9 frozen wire format kinds.
    pub const ALL: [Self; 9] = [
        Self::Gfc1,
        Self::Gfi1,
        Self::GftSpan1,
        Self::Gfcbor1,
        Self::GftRec01,
        Self::Gfcp,
        Self::GftAgl01,
        Self::Gfvm1,
        Self::Gfcas2,
    ];

    /// Returns the canonical byte magic prefix for this wire format.
    #[must_use]
    pub const fn magic(self) -> &'static [u8] {
        match self {
            Self::Gfc1 => MAGIC_GFC1,
            Self::Gfi1 => MAGIC_GFI1,
            Self::GftSpan1 => MAGIC_GFTSPAN2,
            Self::Gfcbor1 => MAGIC_GFCBOR1,
            Self::GftRec01 => MAGIC_GFTREC01,
            Self::Gfcp => MAGIC_GFCP,
            Self::GftAgl01 => MAGIC_GFTAGL01,
            Self::Gfvm1 => MAGIC_GFVM1,
            Self::Gfcas2 => MAGIC_GFCAS2,
        }
    }

    /// Returns the canonical ASCII identifier of this wire format.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gfc1 => WIRE_MAGIC_GFC1,
            Self::Gfi1 => WIRE_MAGIC_GFI1,
            Self::GftSpan1 => WIRE_MAGIC_GFTSPAN2,
            Self::Gfcbor1 => WIRE_MAGIC_GFCBOR1,
            Self::GftRec01 => WIRE_MAGIC_GFTREC01,
            Self::Gfcp => "GFCP",
            Self::GftAgl01 => "GFTAGL01",
            Self::Gfvm1 => WIRE_MAGIC_GFVM1,
            Self::Gfcas2 => "GFCAS2",
        }
    }

    /// Returns the canonical catalog `id` in `docs/spec/ref/wire_formats.schema.json`.
    #[must_use]
    pub const fn schema_id(self) -> &'static str {
        match self {
            Self::Gfc1 => "GFC1_V2",
            Self::Gfi1 => "GFI1_V2",
            Self::GftSpan1 => WIRE_MAGIC_GFTSPAN2,
            Self::Gfcbor1 => WIRE_MAGIC_GFCBOR1,
            Self::GftRec01 => WIRE_MAGIC_GFTREC01,
            Self::Gfcp => "GFCP",
            Self::GftAgl01 => "GFTAGL01",
            Self::Gfvm1 => WIRE_MAGIC_GFVM1,
            Self::Gfcas2 => "GFCAS2",
        }
    }

    /// Returns the primary integrity hash algorithm mandated by the rulebook,
    /// or `None` for header-only propagation frames (`GFCP`).
    #[must_use]
    pub const fn integrity_hash(self) -> Option<CanonicalHashAlgorithm> {
        match self {
            Self::Gfc1 | Self::Gfi1 | Self::GftSpan1 | Self::GftAgl01 => {
                Some(CanonicalHashAlgorithm::Sha256)
            }
            Self::Gfcbor1 | Self::GftRec01 | Self::Gfvm1 | Self::Gfcas2 => {
                Some(CanonicalHashAlgorithm::Blake3)
            }
            Self::Gfcp => None,
        }
    }

    /// Detects the wire format kind from the leading magic bytes of `input`.
    #[must_use]
    pub fn detect_magic(input: &[u8]) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|&kind| input.starts_with(kind.magic()))
    }
}

impl fmt::Display for WireFormatKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

// ============================================================================
// 2. Cryptographic Domain Separation Tags (22 Frozen `GIFT:<X>:V1\0` Tags)
// ============================================================================

// Wall 2 TCB domain tags (01..11, SHA-256).
/// Domain 01: `core_m0_surface_hash` / seam freeze digest.
pub const DOMAIN_TAG_01: &[u8] = b"GIFT:SEAM:V1\0";
/// Domain 02: `ast_fn_sha256`.
pub const DOMAIN_TAG_02: &[u8] = b"GIFT:FN:V1\0";
/// Domain 03: `vc_sha256`.
pub const DOMAIN_TAG_03: &[u8] = b"GIFT:VC:V1\0";
/// Domain 04: `pred_ast_sha256` (`AntiTautologyWitness`).
pub const DOMAIN_TAG_04: &[u8] = b"GIFT:PRED:V1\0";
/// Domain 05: `GFI1` `type_effect_hash`.
pub const DOMAIN_TAG_05: &[u8] = b"GIFT:IFACE:TYPE_EFF:V1\0";
/// Domain 06: `GFI1` `zone_seam_hash`.
pub const DOMAIN_TAG_06: &[u8] = b"GIFT:IFACE:ZONE_SEAM:V1\0";
/// Domain 07: `GFI1` `memir_contract_hash`.
pub const DOMAIN_TAG_07: &[u8] = b"GIFT:IFACE:MEMIR:V1\0";
/// Domain 08: `GFI1` `spec_summary_hash`.
pub const DOMAIN_TAG_08: &[u8] = b"GIFT:IFACE:SPEC:V1\0";
/// Domain 09: `GFC1` `file_sha256`.
pub const DOMAIN_TAG_09: &[u8] = b"GIFT:GFC1:FILE:V1\0";
/// Domain 10: `GFI1` `file_sha256`.
pub const DOMAIN_TAG_10: &[u8] = b"GIFT:GFI1:FILE:V1\0";
/// Domain 11: offline sysroot manifest digest.
pub const DOMAIN_TAG_11: &[u8] = b"GIFT:SYSROOT:V1\0";

// Non-TCB runtime, cache, and simulation domain tags (12..22, BLAKE3; except Domain 18 `GFTSPAN2` which is TCB SHA-256).
/// Domain 12: `PersistedCps` `schema_hash`.
pub const DOMAIN_TAG_12: &[u8] = b"GIFT:CPS:SCHEMA:V1\0";
/// Domain 13: `GSP2` `frame_blake3`.
pub const DOMAIN_TAG_13: &[u8] = b"GIFT:GSP2:FRAME:V1\0";
/// Domain 14: DST seed and trace commitment.
pub const DOMAIN_TAG_14: &[u8] = b"GIFT:DST:SEED:V1\0";
/// Domain 15: Causal UI node hash.
pub const DOMAIN_TAG_15: &[u8] = b"GIFT:CAUSAL:NODE:V1\0";
/// Domain 16: Monomorphization span-free `MonoKey`.
pub const DOMAIN_TAG_16: &[u8] = b"GIFT:MONO:KEY:V1\0";
/// Domain 17: Reproducible `build_hash`.
pub const DOMAIN_TAG_17: &[u8] = b"GIFT:BUILD:V1\0";
/// Domain 18: `GFTSPAN2` `file_sha256` (TCB SHA-256).
pub const DOMAIN_TAG_18: &[u8] = b"GIFT:GFTSPAN2:FILE:V1\0";
/// Domain 19: Proof cache lookup key.
pub const DOMAIN_TAG_19: &[u8] = b"GIFT:PCACHE:KEY:V1\0";
/// Domain 20: Proof cache `GFTPC001` header.
pub const DOMAIN_TAG_20: &[u8] = b"GIFT:PCACHE:HDR:V1\0";
/// Domain 21: Proof cache record body.
pub const DOMAIN_TAG_21: &[u8] = b"GIFT:PCACHE:REC:V1\0";
/// Domain 22: `GFCAS2` content-addressed blob.
pub const DOMAIN_TAG_22: &[u8] = b"GIFT:CAS:BLOB:V1\0";

/// Complete ordered array of all 22 frozen cryptographic domain-separation tags.
pub const ALL_DOMAIN_TAGS: [&[u8]; 22] = [
    DOMAIN_TAG_01,
    DOMAIN_TAG_02,
    DOMAIN_TAG_03,
    DOMAIN_TAG_04,
    DOMAIN_TAG_05,
    DOMAIN_TAG_06,
    DOMAIN_TAG_07,
    DOMAIN_TAG_08,
    DOMAIN_TAG_09,
    DOMAIN_TAG_10,
    DOMAIN_TAG_11,
    DOMAIN_TAG_12,
    DOMAIN_TAG_13,
    DOMAIN_TAG_14,
    DOMAIN_TAG_15,
    DOMAIN_TAG_16,
    DOMAIN_TAG_17,
    DOMAIN_TAG_18,
    DOMAIN_TAG_19,
    DOMAIN_TAG_20,
    DOMAIN_TAG_21,
    DOMAIN_TAG_22,
];

/// Metadata record for a registered cryptographic domain-separation tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanonicalDomainTagSpec {
    /// 1-based canonical registry identifier (`1..=22`).
    pub id: u8,
    /// NUL-terminated ASCII domain tag (`GIFT:<X>:V1\0`).
    pub tag: &'static [u8],
    /// Assigned cryptographic hash algorithm.
    pub algorithm: CanonicalHashAlgorithm,
    /// Short purpose description.
    pub purpose: &'static str,
}

/// Canonical 22-entry cryptographic domain-separation registry.
pub const CANONICAL_DOMAIN_REGISTRY: [CanonicalDomainTagSpec; 22] = [
    CanonicalDomainTagSpec {
        id: 1,
        tag: DOMAIN_TAG_01,
        algorithm: CanonicalHashAlgorithm::Sha256,
        purpose: "core_m0_surface_hash / seam_freeze",
    },
    CanonicalDomainTagSpec {
        id: 2,
        tag: DOMAIN_TAG_02,
        algorithm: CanonicalHashAlgorithm::Sha256,
        purpose: "ast_fn_sha256",
    },
    CanonicalDomainTagSpec {
        id: 3,
        tag: DOMAIN_TAG_03,
        algorithm: CanonicalHashAlgorithm::Sha256,
        purpose: "vc_sha256",
    },
    CanonicalDomainTagSpec {
        id: 4,
        tag: DOMAIN_TAG_04,
        algorithm: CanonicalHashAlgorithm::Sha256,
        purpose: "pred_ast_sha256 (AntiTautologyWitness)",
    },
    CanonicalDomainTagSpec {
        id: 5,
        tag: DOMAIN_TAG_05,
        algorithm: CanonicalHashAlgorithm::Sha256,
        purpose: "GFI1 type_effect_hash",
    },
    CanonicalDomainTagSpec {
        id: 6,
        tag: DOMAIN_TAG_06,
        algorithm: CanonicalHashAlgorithm::Sha256,
        purpose: "GFI1 zone_seam_hash",
    },
    CanonicalDomainTagSpec {
        id: 7,
        tag: DOMAIN_TAG_07,
        algorithm: CanonicalHashAlgorithm::Sha256,
        purpose: "GFI1 memir_contract_hash",
    },
    CanonicalDomainTagSpec {
        id: 8,
        tag: DOMAIN_TAG_08,
        algorithm: CanonicalHashAlgorithm::Sha256,
        purpose: "GFI1 spec_summary_hash",
    },
    CanonicalDomainTagSpec {
        id: 9,
        tag: DOMAIN_TAG_09,
        algorithm: CanonicalHashAlgorithm::Sha256,
        purpose: "GFC1 file_sha256",
    },
    CanonicalDomainTagSpec {
        id: 10,
        tag: DOMAIN_TAG_10,
        algorithm: CanonicalHashAlgorithm::Sha256,
        purpose: "GFI1 file_sha256",
    },
    CanonicalDomainTagSpec {
        id: 11,
        tag: DOMAIN_TAG_11,
        algorithm: CanonicalHashAlgorithm::Sha256,
        purpose: "offline sysroot manifest digest",
    },
    CanonicalDomainTagSpec {
        id: 12,
        tag: DOMAIN_TAG_12,
        algorithm: CanonicalHashAlgorithm::Blake3,
        purpose: "PersistedCps schema_hash",
    },
    CanonicalDomainTagSpec {
        id: 13,
        tag: DOMAIN_TAG_13,
        algorithm: CanonicalHashAlgorithm::Blake3,
        purpose: "GSP2 frame_blake3",
    },
    CanonicalDomainTagSpec {
        id: 14,
        tag: DOMAIN_TAG_14,
        algorithm: CanonicalHashAlgorithm::Blake3,
        purpose: "DST seed & trace commitment",
    },
    CanonicalDomainTagSpec {
        id: 15,
        tag: DOMAIN_TAG_15,
        algorithm: CanonicalHashAlgorithm::Blake3,
        purpose: "Causal UI node hash",
    },
    CanonicalDomainTagSpec {
        id: 16,
        tag: DOMAIN_TAG_16,
        algorithm: CanonicalHashAlgorithm::Blake3,
        purpose: "Monomorphization span-free MonoKey",
    },
    CanonicalDomainTagSpec {
        id: 17,
        tag: DOMAIN_TAG_17,
        algorithm: CanonicalHashAlgorithm::Blake3,
        purpose: "Reproducible build_hash",
    },
    CanonicalDomainTagSpec {
        id: 18,
        tag: DOMAIN_TAG_18,
        algorithm: CanonicalHashAlgorithm::Sha256,
        purpose: "GFTSPAN2 file_sha256",
    },
    CanonicalDomainTagSpec {
        id: 19,
        tag: DOMAIN_TAG_19,
        algorithm: CanonicalHashAlgorithm::Blake3,
        purpose: "Proof cache lookup key",
    },
    CanonicalDomainTagSpec {
        id: 20,
        tag: DOMAIN_TAG_20,
        algorithm: CanonicalHashAlgorithm::Blake3,
        purpose: "Proof cache GFTPC001 header",
    },
    CanonicalDomainTagSpec {
        id: 21,
        tag: DOMAIN_TAG_21,
        algorithm: CanonicalHashAlgorithm::Blake3,
        purpose: "Proof cache record body",
    },
    CanonicalDomainTagSpec {
        id: 22,
        tag: DOMAIN_TAG_22,
        algorithm: CanonicalHashAlgorithm::Blake3,
        purpose: "GFCAS2 content-addressed blob",
    },
];

/// Validates that `domain` conforms strictly to `GIFT:<X>:V1\0`:
/// - Starts with `b"GIFT:"`
/// - Ends with `b":V1\0"`
/// - Has non-empty `<X>` containing only uppercase ASCII, digits, `_`, or `:`
/// - Contains no interior NUL bytes
#[must_use]
pub fn is_valid_domain_tag(domain: &[u8]) -> bool {
    const PREFIX: &[u8] = b"GIFT:";
    const SUFFIX: &[u8] = b":V1\0";

    let Some(rest) = domain.strip_prefix(PREFIX) else {
        return false;
    };
    let Some(mid) = rest.strip_suffix(SUFFIX) else {
        return false;
    };
    if mid.is_empty() || mid.starts_with(b":") || mid.ends_with(b":") {
        return false;
    }
    for &b in mid {
        let allowed = b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_' || b == b':';
        if !allowed {
            return false;
        }
    }
    true
}

/// Encodes a prefix-free, injective, length-prefixed domain-separated frame:
///
/// `u16_le(|domain|) || domain || u32_le(fields.len()) || concat_i(tag_i || u32_le(|field_i|) || field_i)`
///
/// Rejects malformed domain tags (anything not matching `GIFT:<X>:V1\0`) and
/// length overflows without panicking.
pub fn encode_domain_separated_frame(
    domain: &[u8],
    fields: &[(u8, &[u8])],
) -> Result<Vec<u8>, CanonicalWireError> {
    if !is_valid_domain_tag(domain) {
        return Err(CanonicalWireError::InvalidDomainTag);
    }

    let domain_len = u16::try_from(domain.len()).map_err(|_| CanonicalWireError::LengthOverflow)?;
    let field_count =
        u32::try_from(fields.len()).map_err(|_| CanonicalWireError::LengthOverflow)?;

    let mut total_len: usize = 2usize
        .checked_add(domain.len())
        .and_then(|n| n.checked_add(4))
        .ok_or(CanonicalWireError::LengthOverflow)?;

    for &(_, data) in fields {
        let _ = u32::try_from(data.len()).map_err(|_| CanonicalWireError::LengthOverflow)?;
        total_len = total_len
            .checked_add(5)
            .and_then(|n| n.checked_add(data.len()))
            .ok_or(CanonicalWireError::LengthOverflow)?;
    }

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&domain_len.to_le_bytes());
    out.extend_from_slice(domain);
    out.extend_from_slice(&field_count.to_le_bytes());

    for &(tag, data) in fields {
        let data_len = u32::try_from(data.len()).map_err(|_| CanonicalWireError::LengthOverflow)?;
        out.push(tag);
        out.extend_from_slice(&data_len.to_le_bytes());
        out.extend_from_slice(data);
    }

    Ok(out)
}

// ============================================================================
// 3. Shared Canonical Protocol Enums
// ============================================================================

/// Canonical cryptographic hash algorithms permitted across Gift wire formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CanonicalHashAlgorithm {
    /// SHA-256 (32-byte digest; Wall 2 TCB and PQC envelopes).
    Sha256,
    /// BLAKE3 (32-byte digest; non-TCB runtime, cache, and build artifacts).
    Blake3,
}

impl CanonicalHashAlgorithm {
    /// Returns the canonical lowercase algorithm name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sha256 => "sha256",
            Self::Blake3 => "blake3",
        }
    }

    /// Returns the fixed digest length in bytes (`32`).
    #[must_use]
    pub const fn digest_len(self) -> usize {
        32
    }
}

impl fmt::Display for CanonicalHashAlgorithm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Four-tier verification evidence lattice with strict total order:
/// `Draft < Guarded < Dst < Proven`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum CanonicalEvidenceLevel {
    /// Exploratory or incomplete artifact (or contains open `decide` holes).
    Draft = 0,
    /// Guarded by static type/effect checks and runtime/invariant assertions.
    Guarded = 1,
    /// Verified under deterministic simulation testing (DST) across seeded traces.
    Dst = 2,
    /// Formally proven with zero open holes and machine-checked proof certificates.
    Proven = 3,
}

impl CanonicalEvidenceLevel {
    /// Returns the canonical lowercase identifier for this evidence level.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Guarded => "guarded",
            Self::Dst => "dst",
            Self::Proven => "proven",
        }
    }

    /// Returns the numeric ordinal rank (`0..=3`).
    #[must_use]
    pub const fn rank(self) -> u8 {
        self as u8
    }

    /// Computes the lattice greatest lower bound (`meet(self, other)`) to prevent
    /// evidence laundering across call chains.
    #[must_use]
    pub const fn meet(self, other: Self) -> Self {
        if (self as u8) <= (other as u8) {
            self
        } else {
            other
        }
    }

    /// Decodes a canonical evidence level from its 1-byte wire discriminant.
    pub const fn from_u8(raw: u8) -> Result<Self, CanonicalWireError> {
        match raw {
            0 => Ok(Self::Draft),
            1 => Ok(Self::Guarded),
            2 => Ok(Self::Dst),
            3 => Ok(Self::Proven),
            other => Err(CanonicalWireError::InvalidTag(other)),
        }
    }
}

impl fmt::Display for CanonicalEvidenceLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Canonical wire schema version identifiers shared across Gift binary protocols.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum CanonicalSchemaVersion {
    /// Schema version 1 (`GFCBOR1`, `GFTREC01`, `GFCP`, `GFTAGL01`, `GFVM1`).
    V1 = 1,
    /// Schema version 2 (`GFC1 v2`, `GFI1 v2`, `GFTSPAN2`, `GFCAS2`).
    V2 = 2,
}

impl CanonicalSchemaVersion {
    /// Returns the numeric wire version (`1` or `2`).
    #[must_use]
    pub const fn as_u16(self) -> u16 {
        self as u16
    }

    /// Returns the canonical version label (`"v1"` or `"v2"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V1 => "v1",
            Self::V2 => "v2",
        }
    }

    /// Decodes a canonical schema version from its `u16` wire discriminant.
    pub const fn from_u16(raw: u16) -> Result<Self, CanonicalWireError> {
        match raw {
            1 => Ok(Self::V1),
            2 => Ok(Self::V2),
            other => Err(CanonicalWireError::UnsupportedSchemaVersion(other)),
        }
    }
}

impl fmt::Display for CanonicalSchemaVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Unified canonical error enum shared across Gift binary wire protocols.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanonicalWireError {
    /// Input ended before a complete wire frame or field could be read.
    UnexpectedEof,
    /// Unconsumed trailing bytes remained after decoding a complete frame.
    TrailingBytes { remaining: usize },
    /// Wire magic prefix did not match any expected frozen format.
    InvalidMagic,
    /// Domain-separation tag violated the `GIFT:<X>:V1\0` syntax contract.
    InvalidDomainTag,
    /// Unsupported wire schema version number.
    UnsupportedSchemaVersion(u16),
    /// Non-zero byte encountered in a reserved header field.
    NonZeroReserved,
    /// Cryptographic integrity digest (SHA-256 or BLAKE3) mismatch.
    DigestMismatch,
    /// CRC-32C checksum mismatch.
    Crc32cMismatch { expected: u32, actual: u32 },
    /// Declared byte length did not match actual payload length.
    LengthMismatch { expected: usize, actual: usize },
    /// Length or element count exceeded wire integer bounds.
    LengthOverflow,
    /// Entries were not in strictly canonical ascending order.
    NonCanonicalOrder(&'static str),
    /// Field encoding violated canonical minimal representation.
    NonCanonicalEncoding(&'static str),
    /// Duplicate key or identifier encountered in a canonical map/table.
    DuplicateKey,
    /// Hard DoS ceiling was exceeded.
    LimitExceeded(&'static str),
    /// Nesting depth exceeded the hard ceiling.
    MaxDepthExceeded { depth: usize, max_depth: usize },
    /// Invalid UTF-8 sequence or unexpected interior NUL byte.
    InvalidUtf8OrNul,
    /// Unknown or invalid discriminant/tag byte.
    InvalidTag(u8),
}

impl fmt::Display for CanonicalWireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of canonical wire input"),
            Self::TrailingBytes { remaining } => {
                write!(f, "trailing bytes after canonical wire frame: {remaining}")
            }
            Self::InvalidMagic => write!(f, "invalid canonical wire magic header"),
            Self::InvalidDomainTag => {
                write!(
                    f,
                    "invalid cryptographic domain separation tag (expected GIFT:<X>:V1\\0)"
                )
            }
            Self::UnsupportedSchemaVersion(v) => {
                write!(f, "unsupported canonical schema version: {v}")
            }
            Self::NonZeroReserved => write!(f, "non-zero reserved field in canonical wire header"),
            Self::DigestMismatch => write!(f, "canonical wire integrity digest mismatch"),
            Self::Crc32cMismatch { expected, actual } => {
                write!(
                    f,
                    "canonical wire CRC-32C mismatch: expected 0x{expected:08x}, actual 0x{actual:08x}"
                )
            }
            Self::LengthMismatch { expected, actual } => {
                write!(
                    f,
                    "canonical wire length mismatch: expected {expected} bytes, got {actual}"
                )
            }
            Self::LengthOverflow => write!(f, "canonical wire length prefix overflow"),
            Self::NonCanonicalOrder(ctx) => write!(f, "non-canonical ordering in {ctx}"),
            Self::NonCanonicalEncoding(ctx) => write!(f, "non-canonical encoding in {ctx}"),
            Self::DuplicateKey => write!(f, "duplicate key in canonical wire map"),
            Self::LimitExceeded(ctx) => write!(f, "canonical wire DoS limit exceeded: {ctx}"),
            Self::MaxDepthExceeded { depth, max_depth } => {
                write!(
                    f,
                    "canonical wire max depth exceeded: {depth} > {max_depth}"
                )
            }
            Self::InvalidUtf8OrNul => {
                write!(f, "invalid UTF-8 or interior NUL byte in wire string")
            }
            Self::InvalidTag(tag) => write!(f, "invalid canonical wire tag byte: 0x{tag:02x}"),
        }
    }
}

impl Error for CanonicalWireError {}

#[cfg(test)]
mod wire_types_unit_tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn nine_wire_magics_are_distinct_and_prefix_free() {
        let magics: [&[u8]; 9] = [
            MAGIC_GFC1,
            MAGIC_GFI1,
            MAGIC_GFTSPAN2,
            MAGIC_GFCBOR1,
            MAGIC_GFTREC01,
            MAGIC_GFCP,
            MAGIC_GFTAGL01,
            MAGIC_GFVM1,
            MAGIC_GFCAS2,
        ];

        assert_eq!(WireFormatKind::ALL.len(), 9);
        assert_eq!(ALL_WIRE_MAGICS.len(), 9);

        let mut unique: BTreeSet<&[u8]> = BTreeSet::new();
        for (i, &m_i) in magics.iter().enumerate() {
            assert!(!m_i.is_empty());
            assert!(unique.insert(m_i), "duplicate wire magic at index {i}");
            assert_eq!(ALL_WIRE_MAGICS[i], m_i);
            assert_eq!(WireFormatKind::ALL[i].magic(), m_i);
            assert_eq!(
                WireFormatKind::detect_magic(m_i),
                Some(WireFormatKind::ALL[i])
            );

            for (j, &m_j) in magics.iter().enumerate() {
                if i != j {
                    assert_ne!(m_i, m_j);
                    assert!(
                        !m_i.starts_with(m_j),
                        "wire magic at index {j} is a prefix of magic at index {i}"
                    );
                }
            }
        }
        assert_eq!(unique.len(), 9);
        assert_eq!(WireFormatKind::detect_magic(b"UNKNOWN!"), None);
        assert_eq!(WireFormatKind::detect_magic(b""), None);
        assert_eq!(MAGIC_GFTSPAN2, b"GFTSPAN2");
        assert_eq!(MAGIC_GFTSPAN1_LEGACY, b"GFTSPAN1");
        assert_ne!(MAGIC_GFTSPAN2, MAGIC_GFTSPAN1_LEGACY);
        assert_eq!(MAGIC_GFTSPAN1, MAGIC_GFTSPAN2);
    }

    #[test]
    fn twenty_two_domain_tags_are_unique_nul_terminated_and_conformant() {
        assert_eq!(ALL_DOMAIN_TAGS.len(), 22);
        assert_eq!(CANONICAL_DOMAIN_REGISTRY.len(), 22);

        let mut unique: BTreeSet<&[u8]> = BTreeSet::new();
        let mut sha256_count = 0usize;
        let mut blake3_count = 0usize;

        for (idx, &tag) in ALL_DOMAIN_TAGS.iter().enumerate() {
            assert!(
                tag.ends_with(b"\0"),
                "domain tag {} must end with NUL byte",
                idx + 1
            );
            assert!(
                tag.starts_with(b"GIFT:"),
                "domain tag {} must start with GIFT:",
                idx + 1
            );
            assert!(
                tag.ends_with(b":V1\0"),
                "domain tag {} must end with :V1\\0",
                idx + 1
            );
            assert!(
                !tag[..tag.len() - 1].contains(&0u8),
                "domain tag {} must not contain interior NUL bytes",
                idx + 1
            );
            assert!(
                is_valid_domain_tag(tag),
                "domain tag {} failed canonical syntax check",
                idx + 1
            );
            assert!(
                unique.insert(tag),
                "duplicate domain tag at index {}",
                idx + 1
            );

            let spec = CANONICAL_DOMAIN_REGISTRY[idx];
            assert_eq!(usize::from(spec.id), idx + 1);
            assert_eq!(spec.tag, tag);
            match spec.algorithm {
                CanonicalHashAlgorithm::Sha256 => sha256_count += 1,
                CanonicalHashAlgorithm::Blake3 => blake3_count += 1,
            }
        }

        assert_eq!(unique.len(), 22);
        assert_eq!(sha256_count, 12);
        assert_eq!(blake3_count, 10);

        // Domain 18 (GFTSPAN2) and WireFormatKind::integrity_hash() parity checks.
        let dom18 = CANONICAL_DOMAIN_REGISTRY[17];
        assert_eq!(dom18.id, 18);
        assert_eq!(dom18.tag, DOMAIN_TAG_18);
        assert_eq!(dom18.tag, b"GIFT:GFTSPAN2:FILE:V1\0");
        assert_eq!(dom18.algorithm, CanonicalHashAlgorithm::Sha256);
        assert_eq!(dom18.purpose, "GFTSPAN2 file_sha256");

        assert_eq!(
            WireFormatKind::Gfc1.integrity_hash(),
            Some(CanonicalHashAlgorithm::Sha256)
        );
        assert_eq!(
            WireFormatKind::Gfi1.integrity_hash(),
            Some(CanonicalHashAlgorithm::Sha256)
        );
        assert_eq!(
            WireFormatKind::GftSpan1.integrity_hash(),
            Some(CanonicalHashAlgorithm::Sha256)
        );
        assert_eq!(
            WireFormatKind::GftAgl01.integrity_hash(),
            Some(CanonicalHashAlgorithm::Sha256)
        );
        assert_eq!(
            WireFormatKind::Gfcbor1.integrity_hash(),
            Some(CanonicalHashAlgorithm::Blake3)
        );
        assert_eq!(
            WireFormatKind::GftRec01.integrity_hash(),
            Some(CanonicalHashAlgorithm::Blake3)
        );
        assert_eq!(
            WireFormatKind::Gfvm1.integrity_hash(),
            Some(CanonicalHashAlgorithm::Blake3)
        );
        assert_eq!(
            WireFormatKind::Gfcas2.integrity_hash(),
            Some(CanonicalHashAlgorithm::Blake3)
        );
        assert_eq!(WireFormatKind::Gfcp.integrity_hash(), None);
    }

    #[test]
    fn domain_separated_frame_is_injective_and_rejects_malformed_tags() {
        let frame_a = encode_domain_separated_frame(DOMAIN_TAG_01, &[(1, b"ab"), (2, b"c")]);
        let frame_b = encode_domain_separated_frame(DOMAIN_TAG_01, &[(1, b"a"), (2, b"bc")]);
        let frame_other_domain =
            encode_domain_separated_frame(DOMAIN_TAG_02, &[(1, b"ab"), (2, b"c")]);

        assert!(frame_a.is_ok());
        assert!(frame_b.is_ok());
        assert!(frame_other_domain.is_ok());
        assert_ne!(frame_a, frame_b);
        assert_ne!(frame_a, frame_other_domain);

        // Verify exact little-endian framing layout for an empty field list.
        let d_len: u16 = 13;
        assert_eq!(DOMAIN_TAG_01.len(), usize::from(d_len));
        let mut expected = Vec::new();
        expected.extend_from_slice(&d_len.to_le_bytes());
        expected.extend_from_slice(DOMAIN_TAG_01);
        expected.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            encode_domain_separated_frame(DOMAIN_TAG_01, &[]),
            Ok(expected)
        );

        // Reject malformed domain tags.
        assert_eq!(
            encode_domain_separated_frame(b"GIFT:SEAM:V1", &[]),
            Err(CanonicalWireError::InvalidDomainTag)
        );
        assert_eq!(
            encode_domain_separated_frame(b"OTHER:SEAM:V1\0", &[]),
            Err(CanonicalWireError::InvalidDomainTag)
        );
        assert_eq!(
            encode_domain_separated_frame(b"GIFT::V1\0", &[]),
            Err(CanonicalWireError::InvalidDomainTag)
        );
        assert_eq!(
            encode_domain_separated_frame(b"GIFT:SE\0AM:V1\0", &[]),
            Err(CanonicalWireError::InvalidDomainTag)
        );
    }

    #[test]
    fn canonical_enums_satisfy_ordering_and_lattice_laws() {
        assert!(CanonicalEvidenceLevel::Draft < CanonicalEvidenceLevel::Guarded);
        assert!(CanonicalEvidenceLevel::Guarded < CanonicalEvidenceLevel::Dst);
        assert!(CanonicalEvidenceLevel::Dst < CanonicalEvidenceLevel::Proven);

        assert_eq!(
            CanonicalEvidenceLevel::Proven.meet(CanonicalEvidenceLevel::Dst),
            CanonicalEvidenceLevel::Dst
        );
        assert_eq!(
            CanonicalEvidenceLevel::Guarded.meet(CanonicalEvidenceLevel::Draft),
            CanonicalEvidenceLevel::Draft
        );
        assert_eq!(
            CanonicalEvidenceLevel::from_u8(0),
            Ok(CanonicalEvidenceLevel::Draft)
        );
        assert_eq!(
            CanonicalEvidenceLevel::from_u8(3),
            Ok(CanonicalEvidenceLevel::Proven)
        );
        assert_eq!(
            CanonicalEvidenceLevel::from_u8(9),
            Err(CanonicalWireError::InvalidTag(9))
        );

        assert!(CanonicalSchemaVersion::V1 < CanonicalSchemaVersion::V2);
        assert_eq!(
            CanonicalSchemaVersion::from_u16(1),
            Ok(CanonicalSchemaVersion::V1)
        );
        assert_eq!(
            CanonicalSchemaVersion::from_u16(2),
            Ok(CanonicalSchemaVersion::V2)
        );
        assert_eq!(
            CanonicalSchemaVersion::from_u16(99),
            Err(CanonicalWireError::UnsupportedSchemaVersion(99))
        );

        assert_eq!(CanonicalHashAlgorithm::Sha256.digest_len(), 32);
        assert_eq!(CanonicalHashAlgorithm::Blake3.digest_len(), 32);
        assert_ne!(
            CanonicalHashAlgorithm::Sha256,
            CanonicalHashAlgorithm::Blake3
        );
    }
}
