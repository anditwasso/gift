// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
const BUF_CAP_4K: usize = 4_096;
use sha2::{Digest, Sha256};

pub const GFC1_MAGIC: [u8; 4] = *b"GFC1";
pub const GFC1_VERSION_V2: u16 = 2;
pub const GFC1_HEADER_LEN: usize = 144;
pub const GFC1_SECTION_ENTRY_LEN: usize = 16;
pub const GFC1_TRAILER_LEN: usize = 32;

pub const MAX_GFC1_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_SECTIONS: usize = 16;
pub const MAX_PROOF_STEPS: usize = 524_288;
pub const MAX_STEP_PREMISES: usize = 64;
pub const MAX_STEP_PAYLOAD_BYTES: usize = 1024;
pub const MAX_STR_LEN: usize = 4_096;

pub const FLAG_STRICT_NO_ASSUMED: u16 = 0x0001;
pub const FLAG_HAS_WITNESS: u16 = 0x0002;
pub const FLAGS_KNOWN_MASK: u16 = FLAG_STRICT_NO_ASSUMED | FLAG_HAS_WITNESS;

pub const SEC_META: u16 = 0x0001;
pub const SEC_PROOF_STEPS: u16 = 0x0002;
pub const SEC_WITNESS: u16 = 0x0003;
pub const SEC_PROOF_DAG_V2: u16 = 0x0004;

// Legacy flat-opcode constants retained for backward compatibility with
// `alethe_to_gfc1` and existing v2 flat proof-stream callers.
pub const OPCODE_EMPTY_CLAUSE: u8 = 0x00;
pub const OPCODE_RUP: u8 = 0x01;
pub const OPCODE_EQ_CHAIN: u8 = 0x02;
pub const OPCODE_FARKAS: u8 = 0x03;
pub const OPCODE_ASSUMED_TRUSTED: u8 = 0xFF;

const DOMAIN_CERT_V2: &[u8] = b"GIFT:GFC1:V2:CERT\0";
const DOMAIN_RAW_CERT_V2: &[u8] = b"GIFT:GFC1:V2:RAW_CERT\0";
const DOMAIN_GIFT_SRC_V2: &[u8] = b"GIFT:SRC:V2\0";
const DOMAIN_RUST0_V2: &[u8] = b"GIFT:RUST0:V2\0";
const DOMAIN_VC_V2: &[u8] = b"GIFT:VC:V2\0";
const DOMAIN_BIN_V2: &[u8] = b"GIFT:BIN:V2\0";

/// Canonical 22-opcode set for `GFC1 v2` structured proof DAG verification.
///
/// `0x00` and all undefined byte values are unconditionally rejected fail-closed
/// by [`Gfc1Opcode::from_u8`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Gfc1Opcode {
    // Core rules (0x01..=0x09)
    Input = 0x01,
    Rup = 0x02,
    Congruence = 0x03,
    Transitivity = 0x04,
    Symmetry = 0x05,
    Farkas = 0x06,
    OptExhaust = 0x07,
    CollBounds = 0x08,
    ArithChecked = 0x09,
    // Nonlinear / interval arithmetic rules (0x0A..=0x0B)
    PolyCone = 0x0A,
    IntervalCert = 0x0B,
    // Ground collection axioms (0x10..=0x19)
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
    // Dev-only hole (unconditionally rejected in strict mode)
    DevHole = 0xFF,
}

impl Gfc1Opcode {
    /// Complete list of all 22 canonical `GFC1 v2` opcodes in ascending byte order.
    pub const ALL_22: [Self; 22] = [
        Self::Input,
        Self::Rup,
        Self::Congruence,
        Self::Transitivity,
        Self::Symmetry,
        Self::Farkas,
        Self::OptExhaust,
        Self::CollBounds,
        Self::ArithChecked,
        Self::PolyCone,
        Self::IntervalCert,
        Self::MapEmpty,
        Self::MapRoW,
        Self::MapDel,
        Self::MapDelta,
        Self::SetAx,
        Self::VecPushPop,
        Self::VecSet,
        Self::SliceBound,
        Self::DetOrder,
        Self::SlabUndoInv,
        Self::DevHole,
    ];

    /// Strict fail-closed byte decoder: rejects `0x00` and every undefined opcode byte.
    #[inline]
    pub const fn from_u8(byte: u8) -> Result<Self, CertError> {
        match byte {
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
            other => Err(CertError::InvalidOpcode(other)),
        }
    }

    #[inline]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// Inclusive `(min, max)` premise reference arity for this opcode.
    #[inline]
    pub const fn premise_arity(self) -> (usize, usize) {
        match self {
            Self::Input => (0, 0),
            Self::Symmetry => (1, 1),
            Self::Transitivity => (2, MAX_STEP_PREMISES),
            Self::Rup
            | Self::Congruence
            | Self::Farkas
            | Self::OptExhaust
            | Self::CollBounds
            | Self::ArithChecked
            | Self::PolyCone
            | Self::IntervalCert => (1, MAX_STEP_PREMISES),
            Self::MapEmpty
            | Self::MapRoW
            | Self::MapDel
            | Self::MapDelta
            | Self::SetAx
            | Self::VecPushPop
            | Self::VecSet
            | Self::SliceBound
            | Self::DetOrder
            | Self::SlabUndoInv
            | Self::DevHole => (0, MAX_STEP_PREMISES),
        }
    }

    /// Inclusive `(min, max)` payload byte bounds for this opcode.
    #[inline]
    pub const fn payload_bounds(self) -> (usize, usize) {
        match self {
            Self::Input
            | Self::Rup
            | Self::Congruence
            | Self::Transitivity
            | Self::Symmetry
            | Self::Farkas
            | Self::OptExhaust
            | Self::CollBounds
            | Self::ArithChecked
            | Self::PolyCone
            | Self::IntervalCert
            | Self::MapEmpty
            | Self::MapRoW
            | Self::MapDel
            | Self::MapDelta
            | Self::SetAx
            | Self::VecPushPop
            | Self::VecSet
            | Self::SliceBound
            | Self::DetOrder
            | Self::SlabUndoInv
            | Self::DevHole => (0, MAX_STEP_PAYLOAD_BYTES),
        }
    }
}

/// A single structured `GFC1 v2` proof DAG step verified in O(|P|) linear time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfc1ProofStep {
    pub step_id: u32,
    pub opcode: Gfc1Opcode,
    pub premises: Vec<u32>,
    pub payload: Vec<u8>,
}

/// Summary statistics returned by the O(|P|) `GFC1 v2` linear proof verifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gfc1ProofStats {
    pub step_count: usize,
    pub total_premises: usize,
    pub total_payload_bytes: usize,
    pub dev_hole_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CertError {
    TooShort,
    TooLarge,
    BadMagic,
    UnsupportedVersion(u16),
    NonZeroReservedBits,
    TotalLenMismatch {
        header: usize,
        actual: usize,
    },
    InvalidSectionCount(usize),
    SectionNotAscending,
    SectionNotContiguous,
    MissingRequiredSection(u16),
    TrailingBytes,
    InvalidUtf8OrNul,
    BadCertDigest,
    InvalidOpcode(u8),
    NonMonotonicStepId {
        expected: u32,
        actual: u32,
    },
    CyclicOrForwardPremise {
        step_id: u32,
        premise_id: u32,
    },
    InvalidPremiseArity {
        step_id: u32,
        opcode: u8,
        count: usize,
        min: usize,
        max: usize,
    },
    InvalidStepPayload {
        step_id: u32,
        opcode: u8,
        len: usize,
    },
    AssumedStepRejectedInStrictMode,
    ProofMissingEmptyClause,
    HollowProofCertificate,
    TooManyProofSteps(usize),
    GiftSourceHashMismatch,
    Rust0ArtifactHashMismatch,
    VcHashMismatch,
    TargetBinaryHashMismatch,
    StackBudgetExceeded {
        claimed: usize,
        limit: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfc1Header {
    pub version: u16,
    pub flags: u16,
    pub total_len: u32,
    pub section_count: u32,
    pub gift_src_sha256: [u8; 32],
    pub rust0_ast_sha256: [u8; 32],
    pub vc_sha256: [u8; 32],
    pub target_bin_sha256: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfc1Meta {
    pub module_name: String,
    pub fn_symbol: String,
    pub compiler_version: String,
    pub max_stack_bytes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfc1V2Cert {
    pub header: Gfc1Header,
    pub meta: Gfc1Meta,
    pub proof_opcodes: Vec<u8>,
    pub witness_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BindingInputs<'a> {
    pub gift_src: Option<&'a [u8]>,
    pub rust0_src: Option<&'a [u8]>,
    pub target_bin: Option<&'a [u8]>,
}

/// Domain-separated SHA-256 digest for `.gift` source binding.
#[inline]
pub fn hash_gift_source_sha256(src: &[u8]) -> [u8; 32] {
    domain_sha256(DOMAIN_GIFT_SRC_V2, src)
}

/// Domain-separated SHA-256 digest for Rust-0 `.rs` artifact binding.
#[inline]
pub fn hash_rust0_artifact_sha256(rs: &[u8]) -> [u8; 32] {
    domain_sha256(DOMAIN_RUST0_V2, rs)
}

/// Domain-separated SHA-256 digest for verification condition (VC) binding.
#[inline]
pub fn hash_vc_sha256(vc: &[u8]) -> [u8; 32] {
    domain_sha256(DOMAIN_VC_V2, vc)
}

/// Domain-separated SHA-256 digest for compiled binary artifact binding.
#[inline]
pub fn hash_binary_artifact_sha256(bin: &[u8]) -> [u8; 32] {
    domain_sha256(DOMAIN_BIN_V2, bin)
}

/// Domain-separated SHA-256 trailer digest over a `GFC1 v2` certificate body.
#[inline]
pub fn compute_cert_digest_sha256(body: &[u8]) -> [u8; 32] {
    domain_sha256(DOMAIN_CERT_V2, body)
}

/// Domain-separated SHA-256 digest over a complete serialized `GFC1 v2` certificate.
#[inline]
pub fn hash_cert_bytes_sha256(raw_cert: &[u8]) -> [u8; 32] {
    domain_sha256(DOMAIN_RAW_CERT_V2, raw_cert)
}

/// O(|P|) linear-time verification kernel for structured `GFC1 v2` proof steps.
///
/// Enforces:
/// - non-empty proof stream bounded by `MAX_PROOF_STEPS`;
/// - strictly monotonic canonical step IDs (`0, 1, ..., N - 1`);
/// - strictly acyclic premise monotonicity (`premise_id < step_id`);
/// - per-opcode premise arity and payload byte bounds;
/// - unconditional rejection of `Gfc1Opcode::DevHole` (`0xFF`) in strict mode.
pub fn verify_gfc1_v2_steps(
    steps: &[Gfc1ProofStep],
    strict: bool,
) -> Result<Gfc1ProofStats, CertError> {
    if steps.is_empty() {
        return Err(CertError::HollowProofCertificate);
    }
    if steps.len() > MAX_PROOF_STEPS {
        return Err(CertError::TooManyProofSteps(steps.len()));
    }

    let mut total_premises = 0usize;
    let mut total_payload_bytes = 0usize;
    let mut dev_hole_count = 0usize;

    for (idx, step) in steps.iter().enumerate() {
        let expected_id =
            u32::try_from(idx).map_err(|_| CertError::TooManyProofSteps(steps.len()))?;
        if step.step_id != expected_id {
            return Err(CertError::NonMonotonicStepId {
                expected: expected_id,
                actual: step.step_id,
            });
        }

        if step.opcode == Gfc1Opcode::DevHole {
            if strict {
                return Err(CertError::AssumedStepRejectedInStrictMode);
            }
            dev_hole_count = dev_hole_count.saturating_add(1);
        }

        let (min_arity, max_arity) = step.opcode.premise_arity();
        if step.premises.len() < min_arity || step.premises.len() > max_arity {
            return Err(CertError::InvalidPremiseArity {
                step_id: step.step_id,
                opcode: step.opcode.as_u8(),
                count: step.premises.len(),
                min: min_arity,
                max: max_arity,
            });
        }

        for &premise_id in &step.premises {
            if premise_id >= step.step_id {
                return Err(CertError::CyclicOrForwardPremise {
                    step_id: step.step_id,
                    premise_id,
                });
            }
        }

        let (min_payload, max_payload) = step.opcode.payload_bounds();
        if step.payload.len() < min_payload || step.payload.len() > max_payload {
            return Err(CertError::InvalidStepPayload {
                step_id: step.step_id,
                opcode: step.opcode.as_u8(),
                len: step.payload.len(),
            });
        }

        total_premises = total_premises.saturating_add(step.premises.len());
        total_payload_bytes = total_payload_bytes.saturating_add(step.payload.len());
    }

    Ok(Gfc1ProofStats {
        step_count: steps.len(),
        total_premises,
        total_payload_bytes,
        dev_hole_count,
    })
}

impl Gfc1V2Cert {
    /// Strictly parses and verifies byte-level `GFC1 v2` certificate integrity and proof rules.
    ///
    /// Supports both the canonical 22-opcode structured proof DAG section (`SEC_PROOF_DAG_V2`)
    /// and the legacy flat opcode stream (`SEC_PROOF_STEPS`) for backward compatibility.
    pub fn parse_and_verify(bytes: &[u8], strict: bool) -> Result<Self, CertError> {
        let (cert, _) = parse_and_verify_internal(bytes, strict)?;
        Ok(cert)
    }

    /// Parses and verifies a structured `GFC1 v2` certificate containing `SEC_PROOF_DAG_V2`,
    /// returning both the certificate metadata and the O(|P|)-verified proof steps.
    pub fn parse_and_verify_structured(
        bytes: &[u8],
        strict: bool,
    ) -> Result<(Self, Vec<Gfc1ProofStep>), CertError> {
        let (cert, steps) = parse_and_verify_internal(bytes, strict)?;
        let steps = steps.ok_or(CertError::MissingRequiredSection(SEC_PROOF_DAG_V2))?;
        Ok((cert, steps))
    }

    /// Verifies bindings to `.gift` source (SHA-256), Rust-0 source (SHA-256), non-zero VC digest (SHA-256), and optional compiled binary (SHA-256).
    pub fn verify_bindings(&self, inputs: &BindingInputs<'_>) -> Result<(), CertError> {
        if ct_eq_32(&self.header.vc_sha256, &[0u8; 32]) {
            return Err(CertError::VcHashMismatch);
        }
        if let Some(src) = inputs.gift_src {
            let actual = hash_gift_source_sha256(src);
            if !ct_eq_32(&actual, &self.header.gift_src_sha256) {
                return Err(CertError::GiftSourceHashMismatch);
            }
        }
        if let Some(rs) = inputs.rust0_src {
            let actual = hash_rust0_artifact_sha256(rs);
            if !ct_eq_32(&actual, &self.header.rust0_ast_sha256) {
                return Err(CertError::Rust0ArtifactHashMismatch);
            }
        }
        if let Some(bin) = inputs.target_bin {
            let actual = hash_binary_artifact_sha256(bin);
            if !ct_eq_32(&actual, &self.header.target_bin_sha256) {
                return Err(CertError::TargetBinaryHashMismatch);
            }
        }
        Ok(())
    }

    /// Verifies the domain-separated SHA-256 binding against the concrete verification condition (VC) payload.
    pub fn verify_vc_binding(&self, vc_bytes: &[u8]) -> Result<(), CertError> {
        if ct_eq_32(&self.header.vc_sha256, &[0u8; 32]) {
            return Err(CertError::VcHashMismatch);
        }
        let actual = hash_vc_sha256(vc_bytes);
        if !ct_eq_32(&actual, &self.header.vc_sha256) {
            return Err(CertError::VcHashMismatch);
        }
        Ok(())
    }

    /// Verifies all artifact bindings including an optional verification condition (VC) payload.
    pub fn verify_bindings_with_vc(
        &self,
        inputs: &BindingInputs<'_>,
        vc_bytes: Option<&[u8]>,
    ) -> Result<(), CertError> {
        self.verify_bindings(inputs)?;
        if let Some(vc) = vc_bytes {
            self.verify_vc_binding(vc)?;
        }
        Ok(())
    }

    /// Canonical encoder used by `giftc` artifact generation and unit tests to construct byte-exact `GFC1 v2` certificates.
    pub fn encode(&self) -> Result<Vec<u8>, CertError> {
        let meta_buf = encode_meta(&self.meta)?;

        // SEC_PROOF_STEPS
        if self.proof_opcodes.len() > MAX_PROOF_STEPS {
            return Err(CertError::TooManyProofSteps(self.proof_opcodes.len()));
        }
        let mut step_buf = Vec::with_capacity(4 + self.proof_opcodes.len());
        step_buf.extend_from_slice(&(self.proof_opcodes.len() as u32).to_le_bytes());
        step_buf.extend_from_slice(&self.proof_opcodes);

        let mut sections: Vec<(u16, &[u8])> = Vec::with_capacity(3);
        sections.push((SEC_META, &meta_buf));
        sections.push((SEC_PROOF_STEPS, &step_buf));
        if let Some(w) = &self.witness_bytes {
            sections.push((SEC_WITNESS, w.as_slice()));
        }

        assemble_gfc1_v2_envelope(&self.header, self.witness_bytes.is_some(), &sections)
    }

    /// Encodes a canonical `GFC1 v2` certificate carrying the structured 22-opcode
    /// `SEC_PROOF_DAG_V2` section with strictly ascending section tags and a
    /// domain-separated `SHA-256` trailer digest.
    pub fn encode_structured(&self, steps: &[Gfc1ProofStep]) -> Result<Vec<u8>, CertError> {
        let meta_buf = encode_meta(&self.meta)?;
        let dag_buf = encode_proof_dag_v2(steps)?;

        let mut sections: Vec<(u16, &[u8])> = Vec::with_capacity(3);
        sections.push((SEC_META, &meta_buf));
        if let Some(w) = &self.witness_bytes {
            sections.push((SEC_WITNESS, w.as_slice()));
        }
        sections.push((SEC_PROOF_DAG_V2, &dag_buf));

        assemble_gfc1_v2_envelope(&self.header, self.witness_bytes.is_some(), &sections)
    }
}

fn parse_and_verify_internal(
    bytes: &[u8],
    strict: bool,
) -> Result<(Gfc1V2Cert, Option<Vec<Gfc1ProofStep>>), CertError> {
    if bytes.len() < GFC1_HEADER_LEN + GFC1_TRAILER_LEN {
        return Err(CertError::TooShort);
    }
    if bytes.len() > MAX_GFC1_BYTES {
        return Err(CertError::TooLarge);
    }

    // 1. Verify trailing 32-byte domain-separated SHA-256 integrity digest (constant-time comparison).
    let body_end = bytes
        .len()
        .checked_sub(GFC1_TRAILER_LEN)
        .ok_or(CertError::TooShort)?;
    let body = bytes.get(..body_end).ok_or(CertError::TooShort)?;
    let trailer = bytes.get(body_end..).ok_or(CertError::TooShort)?;
    let expected_digest = domain_sha256(DOMAIN_CERT_V2, body);
    if !ct_eq_32(&expected_digest, trailer) {
        return Err(CertError::BadCertDigest);
    }

    // 2. Parse the fixed 144-byte little-endian header.
    let mut cur = Cursor::new(body);
    let magic = cur.read_bytes::<4>()?;
    if magic != GFC1_MAGIC {
        return Err(CertError::BadMagic);
    }
    let version = cur.read_u16()?;
    if version != GFC1_VERSION_V2 {
        return Err(CertError::UnsupportedVersion(version));
    }
    let flags = cur.read_u16()?;
    if (flags & !FLAGS_KNOWN_MASK) != 0 {
        return Err(CertError::NonZeroReservedBits);
    }
    let total_len = cur.read_u32()?;
    if total_len as usize != bytes.len() {
        return Err(CertError::TotalLenMismatch {
            header: total_len as usize,
            actual: bytes.len(),
        });
    }
    let section_count = cur.read_u32()?;
    let sec_n = section_count as usize;
    if sec_n == 0 || sec_n > MAX_SECTIONS {
        return Err(CertError::InvalidSectionCount(sec_n));
    }

    let header = Gfc1Header {
        version,
        flags,
        total_len,
        section_count,
        gift_src_sha256: cur.read_bytes::<32>()?,
        rust0_ast_sha256: cur.read_bytes::<32>()?,
        vc_sha256: cur.read_bytes::<32>()?,
        target_bin_sha256: cur.read_bytes::<32>()?,
    };

    // 3. Parse and validate the strictly ascending, contiguous, non-overlapping section directory.
    let dir_bytes = sec_n
        .checked_mul(GFC1_SECTION_ENTRY_LEN)
        .ok_or(CertError::TooLarge)?;
    let mut expected_off = GFC1_HEADER_LEN
        .checked_add(dir_bytes)
        .ok_or(CertError::TooLarge)?;

    let mut prev_tag: Option<u16> = None;
    let mut sec_slices: Vec<(u16, &[u8])> = Vec::with_capacity(sec_n);

    for _ in 0..sec_n {
        let tag = cur.read_u16()?;
        let reserved = cur.read_u16()?;
        let offset = cur.read_u32()? as usize;
        let len = cur.read_u32()? as usize;
        let reserved_flags = cur.read_u32()?;

        if reserved != 0 || reserved_flags != 0 {
            return Err(CertError::NonZeroReservedBits);
        }
        if let Some(pt) = prev_tag
            && tag <= pt
        {
            return Err(CertError::SectionNotAscending);
        }
        prev_tag = Some(tag);

        if offset != expected_off {
            return Err(CertError::SectionNotContiguous);
        }
        let end = offset
            .checked_add(len)
            .ok_or(CertError::SectionNotContiguous)?;
        let slice = body
            .get(offset..end)
            .ok_or(CertError::SectionNotContiguous)?;
        expected_off = end;
        sec_slices.push((tag, slice));
    }

    if expected_off != body.len() {
        return Err(CertError::TrailingBytes);
    }

    // 4. Decode each section.
    let mut meta: Option<Gfc1Meta> = None;
    let mut legacy_proof_opcodes: Option<Vec<u8>> = None;
    let mut structured_steps: Option<Vec<Gfc1ProofStep>> = None;
    let mut witness_bytes: Option<Vec<u8>> = None;

    for (tag, payload) in sec_slices {
        match tag {
            SEC_META => meta = Some(decode_meta(payload)?),
            SEC_PROOF_STEPS => legacy_proof_opcodes = Some(decode_proof_steps(payload)?),
            SEC_WITNESS => witness_bytes = Some(payload.to_vec()),
            SEC_PROOF_DAG_V2 => structured_steps = Some(decode_proof_dag_v2(payload)?),
            _ => return Err(CertError::NonZeroReservedBits),
        }
    }

    let has_witness_flag = (header.flags & FLAG_HAS_WITNESS) != 0;
    if has_witness_flag != witness_bytes.is_some() {
        return Err(CertError::NonZeroReservedBits);
    }
    let meta = meta.ok_or(CertError::MissingRequiredSection(SEC_META))?;
    let enforce_strict = strict || (header.flags & FLAG_STRICT_NO_ASSUMED) != 0;

    if let Some(steps) = structured_steps {
        verify_gfc1_v2_steps(&steps, enforce_strict)?;
        if let Some(ref legacy) = legacy_proof_opcodes {
            verify_legacy_proof_opcodes(legacy, enforce_strict)?;
        }
        let proof_opcodes = steps.iter().map(|s| s.opcode.as_u8()).collect();
        return Ok((
            Gfc1V2Cert {
                header,
                meta,
                proof_opcodes,
                witness_bytes,
            },
            Some(steps),
        ));
    }

    let proof_opcodes =
        legacy_proof_opcodes.ok_or(CertError::MissingRequiredSection(SEC_PROOF_STEPS))?;
    verify_legacy_proof_opcodes(&proof_opcodes, enforce_strict)?;

    Ok((
        Gfc1V2Cert {
            header,
            meta,
            proof_opcodes,
            witness_bytes,
        },
        None,
    ))
}

fn verify_legacy_proof_opcodes(
    proof_opcodes: &[u8],
    enforce_strict: bool,
) -> Result<(), CertError> {
    let last_idx = proof_opcodes.len().saturating_sub(1);
    let mut has_assumed = false;
    let mut all_strict_real_prefix = true;
    let mut any_real_prefix = false;
    for (idx, &op) in proof_opcodes.iter().enumerate() {
        if op == OPCODE_ASSUMED_TRUSTED {
            has_assumed = true;
        }
        if idx < last_idx {
            match op {
                OPCODE_RUP | OPCODE_EQ_CHAIN | OPCODE_FARKAS => {
                    any_real_prefix = true;
                }
                OPCODE_ASSUMED_TRUSTED => {
                    any_real_prefix = true;
                    all_strict_real_prefix = false;
                }
                _ => {
                    all_strict_real_prefix = false;
                }
            }
        }
    }
    if enforce_strict && has_assumed {
        return Err(CertError::AssumedStepRejectedInStrictMode);
    }
    if proof_opcodes.last().copied() != Some(OPCODE_EMPTY_CLAUSE) {
        return Err(CertError::ProofMissingEmptyClause);
    }

    // Reject hollow certificates such as `[0x00]` that lack any real inference step before the terminal empty clause.
    let has_real_step = if enforce_strict {
        last_idx > 0 && all_strict_real_prefix
    } else {
        last_idx > 0 && any_real_prefix
    };
    if !has_real_step {
        return Err(CertError::HollowProofCertificate);
    }
    Ok(())
}

fn encode_meta(meta: &Gfc1Meta) -> Result<Vec<u8>, CertError> {
    let meta_cap = 10usize
        .saturating_add(meta.module_name.len())
        .saturating_add(meta.fn_symbol.len())
        .saturating_add(meta.compiler_version.len());
    let mut meta_buf = Vec::with_capacity(meta_cap);
    write_str(&mut meta_buf, &meta.module_name)?;
    write_str(&mut meta_buf, &meta.fn_symbol)?;
    write_str(&mut meta_buf, &meta.compiler_version)?;
    meta_buf.extend_from_slice(&meta.max_stack_bytes.to_le_bytes());
    Ok(meta_buf)
}

fn encode_proof_dag_v2(steps: &[Gfc1ProofStep]) -> Result<Vec<u8>, CertError> {
    if steps.len() > MAX_PROOF_STEPS {
        return Err(CertError::TooManyProofSteps(steps.len()));
    }
    let count_u32 =
        u32::try_from(steps.len()).map_err(|_| CertError::TooManyProofSteps(steps.len()))?;
    let mut out = Vec::with_capacity(4usize.saturating_add(steps.len().saturating_mul(16)));
    out.extend_from_slice(&count_u32.to_le_bytes());
    for step in steps {
        let premise_count = u16::try_from(step.premises.len()).map_err(|_| {
            let (min, max) = step.opcode.premise_arity();
            CertError::InvalidPremiseArity {
                step_id: step.step_id,
                opcode: step.opcode.as_u8(),
                count: step.premises.len(),
                min,
                max,
            }
        })?;
        let payload_len =
            u16::try_from(step.payload.len()).map_err(|_| CertError::InvalidStepPayload {
                step_id: step.step_id,
                opcode: step.opcode.as_u8(),
                len: step.payload.len(),
            })?;
        out.extend_from_slice(&step.step_id.to_le_bytes());
        out.push(step.opcode.as_u8());
        out.extend_from_slice(&premise_count.to_le_bytes());
        for &p in &step.premises {
            out.extend_from_slice(&p.to_le_bytes());
        }
        out.extend_from_slice(&payload_len.to_le_bytes());
        out.extend_from_slice(&step.payload);
    }
    Ok(out)
}

fn assemble_gfc1_v2_envelope(
    header: &Gfc1Header,
    has_witness: bool,
    sections: &[(u16, &[u8])],
) -> Result<Vec<u8>, CertError> {
    let sec_count = sections.len() as u32;
    let dir_len = sections.len().saturating_mul(GFC1_SECTION_ENTRY_LEN);
    let payload_len: usize = sections.iter().map(|(_, p)| p.len()).sum();
    let total_len = GFC1_HEADER_LEN
        .saturating_add(dir_len)
        .saturating_add(payload_len)
        .saturating_add(GFC1_TRAILER_LEN);
    if total_len > MAX_GFC1_BYTES {
        return Err(CertError::TooLarge);
    }

    let mut flags = header.flags & FLAGS_KNOWN_MASK;
    if has_witness {
        flags |= FLAG_HAS_WITNESS;
    } else {
        flags &= !FLAG_HAS_WITNESS;
    }

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&GFC1_MAGIC);
    out.extend_from_slice(&GFC1_VERSION_V2.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&(total_len as u32).to_le_bytes());
    out.extend_from_slice(&sec_count.to_le_bytes());
    out.extend_from_slice(&header.gift_src_sha256);
    out.extend_from_slice(&header.rust0_ast_sha256);
    out.extend_from_slice(&header.vc_sha256);
    out.extend_from_slice(&header.target_bin_sha256);

    let mut offset = (GFC1_HEADER_LEN + dir_len) as u32;
    for (tag, payload) in sections {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        offset = offset.saturating_add(payload.len() as u32);
    }
    for (_, payload) in sections {
        out.extend_from_slice(payload);
    }

    let digest = domain_sha256(DOMAIN_CERT_V2, &out);
    out.extend_from_slice(&digest);
    Ok(out)
}

fn decode_meta(payload: &[u8]) -> Result<Gfc1Meta, CertError> {
    let mut cur = Cursor::new(payload);
    let module_name = cur.read_str()?;
    let fn_symbol = cur.read_str()?;
    let compiler_version = cur.read_str()?;
    let max_stack_bytes = cur.read_u32()?;
    if cur.remaining() != 0 {
        return Err(CertError::TrailingBytes);
    }
    Ok(Gfc1Meta {
        module_name,
        fn_symbol,
        compiler_version,
        max_stack_bytes,
    })
}

fn decode_proof_steps(payload: &[u8]) -> Result<Vec<u8>, CertError> {
    let mut cur = Cursor::new(payload);
    let count = cur.read_u32()? as usize;
    if count > MAX_PROOF_STEPS {
        return Err(CertError::TooManyProofSteps(count));
    }
    let slice = cur.read_slice(count)?;
    if cur.remaining() != 0 {
        return Err(CertError::TrailingBytes);
    }
    for &op in slice {
        match op {
            OPCODE_EMPTY_CLAUSE
            | OPCODE_RUP
            | OPCODE_EQ_CHAIN
            | OPCODE_FARKAS
            | OPCODE_ASSUMED_TRUSTED => {}
            _ => return Err(CertError::NonZeroReservedBits),
        }
    }
    Ok(slice.to_vec())
}

fn decode_proof_dag_v2(payload: &[u8]) -> Result<Vec<Gfc1ProofStep>, CertError> {
    let mut cur = Cursor::new(payload);
    let count = cur.read_u32()? as usize;
    if count > MAX_PROOF_STEPS {
        return Err(CertError::TooManyProofSteps(count));
    }
    let mut steps = Vec::with_capacity(count.min(BUF_CAP_4K));
    for _ in 0..count {
        let step_id = cur.read_u32()?;
        let raw_opcode = cur.read_u8()?;
        let opcode = Gfc1Opcode::from_u8(raw_opcode)?;
        let premise_count = cur.read_u16()? as usize;
        if premise_count > MAX_STEP_PREMISES {
            let (min, max) = opcode.premise_arity();
            return Err(CertError::InvalidPremiseArity {
                step_id,
                opcode: raw_opcode,
                count: premise_count,
                min,
                max,
            });
        }
        let mut premises = Vec::with_capacity(premise_count);
        for _ in 0..premise_count {
            premises.push(cur.read_u32()?);
        }
        let payload_len = cur.read_u16()? as usize;
        if payload_len > MAX_STEP_PAYLOAD_BYTES {
            return Err(CertError::InvalidStepPayload {
                step_id,
                opcode: raw_opcode,
                len: payload_len,
            });
        }
        let step_payload = cur.read_slice(payload_len)?.to_vec();
        steps.push(Gfc1ProofStep {
            step_id,
            opcode,
            premises,
            payload: step_payload,
        });
    }
    if cur.remaining() != 0 {
        return Err(CertError::TrailingBytes);
    }
    Ok(steps)
}

#[inline]
fn write_str(out: &mut Vec<u8>, s: &str) -> Result<(), CertError> {
    if s.len() > MAX_STR_LEN || s.as_bytes().contains(&0) {
        return Err(CertError::InvalidUtf8OrNul);
    }
    out.extend_from_slice(&(s.len() as u16).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
    Ok(())
}

fn domain_sha256(domain: &[u8], payload: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update((domain.len() as u16).to_le_bytes());
    h.update(domain);
    h.update((payload.len() as u64).to_le_bytes());
    h.update(payload);
    h.finalize().into()
}

#[inline]
fn ct_eq_32(a: &[u8; 32], b: &[u8]) -> bool {
    if b.len() != 32 {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= core::hint::black_box(*x) ^ core::hint::black_box(*y);
    }
    core::hint::black_box(diff) == 0
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    #[inline]
    const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    #[inline]
    const fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    #[inline]
    fn read_slice(&mut self, n: usize) -> Result<&'a [u8], CertError> {
        let end = self.pos.checked_add(n).ok_or(CertError::TooShort)?;
        let s = self.buf.get(self.pos..end).ok_or(CertError::TooShort)?;
        self.pos = end;
        Ok(s)
    }

    #[inline]
    fn read_bytes<const N: usize>(&mut self) -> Result<[u8; N], CertError> {
        let s = self.read_slice(N)?;
        let mut arr = [0u8; N];
        arr.copy_from_slice(s);
        Ok(arr)
    }

    #[inline]
    fn read_u8(&mut self) -> Result<u8, CertError> {
        let [b] = self.read_bytes::<1>()?;
        Ok(b)
    }

    #[inline]
    fn read_u16(&mut self) -> Result<u16, CertError> {
        Ok(u16::from_le_bytes(self.read_bytes::<2>()?))
    }

    #[inline]
    fn read_u32(&mut self) -> Result<u32, CertError> {
        Ok(u32::from_le_bytes(self.read_bytes::<4>()?))
    }

    #[inline]
    fn read_str(&mut self) -> Result<String, CertError> {
        let len = self.read_u16()? as usize;
        if len > MAX_STR_LEN {
            return Err(CertError::InvalidUtf8OrNul);
        }
        let raw = self.read_slice(len)?;
        if raw.contains(&0) {
            return Err(CertError::InvalidUtf8OrNul);
        }
        let s = std::str::from_utf8(raw).map_err(|_| CertError::InvalidUtf8OrNul)?;
        Ok(s.to_owned())
    }
}

#[cfg(test)]
mod gfc1_cert_unit_tests {
    use super::{
        BindingInputs, CertError, DOMAIN_CERT_V2, FLAG_STRICT_NO_ASSUMED, GFC1_HEADER_LEN,
        GFC1_TRAILER_LEN, GFC1_VERSION_V2, Gfc1Header, Gfc1Meta, Gfc1Opcode, Gfc1ProofStep,
        Gfc1V2Cert, MAX_PROOF_STEPS, MAX_STR_LEN, OPCODE_ASSUMED_TRUSTED, OPCODE_EMPTY_CLAUSE,
        OPCODE_EQ_CHAIN, OPCODE_FARKAS, OPCODE_RUP, decode_proof_dag_v2, decode_proof_steps,
        domain_sha256, hash_binary_artifact_sha256, hash_gift_source_sha256,
        hash_rust0_artifact_sha256, hash_vc_sha256, verify_gfc1_v2_steps,
    };

    const SAMPLE_GIFT: &[u8] = b"fn f() -> Int { 1 }";
    const SAMPLE_RUST0: &[u8] = b"pub fn f() -> i64 { 1 }";
    const SAMPLE_VC: &[u8] = b"(assert (not (= (f) 1)))";
    const SAMPLE_BIN: &[u8] = b"GIFT_BIN_M0";

    fn minimal_cert(opcodes: Vec<u8>, flags: u16) -> Gfc1V2Cert {
        Gfc1V2Cert {
            header: Gfc1Header {
                version: GFC1_VERSION_V2,
                flags,
                total_len: 0,
                section_count: 0,
                gift_src_sha256: hash_gift_source_sha256(SAMPLE_GIFT),
                rust0_ast_sha256: hash_rust0_artifact_sha256(SAMPLE_RUST0),
                vc_sha256: hash_vc_sha256(SAMPLE_VC),
                target_bin_sha256: hash_binary_artifact_sha256(SAMPLE_BIN),
            },
            meta: Gfc1Meta {
                module_name: "core_m0".to_owned(),
                fn_symbol: "f".to_owned(),
                compiler_version: "giftc-0.1.0".to_owned(),
                max_stack_bytes: 256,
            },
            proof_opcodes: opcodes,
            witness_bytes: None,
        }
    }

    fn encode_ok(cert: &Gfc1V2Cert) -> Vec<u8> {
        match cert.encode() {
            Ok(bytes) => bytes,
            Err(err) => panic!("expected cert encode to succeed, got {err:?}"),
        }
    }

    fn resign_body(body: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(body.len() + GFC1_TRAILER_LEN);
        out.extend_from_slice(body);
        let digest = domain_sha256(DOMAIN_CERT_V2, body);
        out.extend_from_slice(&digest);
        out
    }

    #[test]
    fn accepts_valid_minimal_proof_and_bindings() {
        let cert = minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        );
        let raw = encode_ok(&cert);
        let parsed = match Gfc1V2Cert::parse_and_verify(&raw, true) {
            Ok(c) => c,
            Err(err) => panic!("valid minimal proof must verify, got {err:?}"),
        };
        assert_eq!(parsed.header.version, GFC1_VERSION_V2);
        assert_eq!(parsed.meta.fn_symbol, "f");
        assert_eq!(parsed.proof_opcodes, vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE]);
        let bindings = BindingInputs {
            gift_src: Some(SAMPLE_GIFT),
            rust0_src: Some(SAMPLE_RUST0),
            target_bin: Some(SAMPLE_BIN),
        };
        assert_eq!(parsed.verify_bindings(&bindings), Ok(()));
        assert_eq!(
            parsed.verify_bindings_with_vc(&bindings, Some(SAMPLE_VC)),
            Ok(())
        );
    }

    #[test]
    fn rejects_hollow_single_empty_clause_certificate() {
        let hollow_strict = encode_ok(&minimal_cert(
            vec![OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&hollow_strict, true),
            Err(CertError::HollowProofCertificate)
        );
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&hollow_strict, false),
            Err(CertError::HollowProofCertificate)
        );

        let hollow_unflagged = encode_ok(&minimal_cert(vec![OPCODE_EMPTY_CLAUSE], 0));
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&hollow_unflagged, true),
            Err(CertError::HollowProofCertificate)
        );
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&hollow_unflagged, false),
            Err(CertError::HollowProofCertificate)
        );

        let double_empty = encode_ok(&minimal_cert(
            vec![OPCODE_EMPTY_CLAUSE, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&double_empty, true),
            Err(CertError::HollowProofCertificate)
        );
    }

    #[test]
    fn rejects_zero_or_mismatched_vc_sha256_binding() {
        let mut zero_vc_cert = minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        );
        zero_vc_cert.header.vc_sha256 = [0u8; 32];
        let raw_zero = encode_ok(&zero_vc_cert);
        let parsed_zero = match Gfc1V2Cert::parse_and_verify(&raw_zero, true) {
            Ok(c) => c,
            Err(err) => panic!("parse should succeed before binding check, got {err:?}"),
        };
        let bindings = BindingInputs {
            gift_src: Some(SAMPLE_GIFT),
            rust0_src: Some(SAMPLE_RUST0),
            target_bin: Some(SAMPLE_BIN),
        };
        assert_eq!(
            parsed_zero.verify_bindings(&bindings),
            Err(CertError::VcHashMismatch)
        );

        let valid_raw = encode_ok(&minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        let parsed_valid = match Gfc1V2Cert::parse_and_verify(&valid_raw, true) {
            Ok(c) => c,
            Err(err) => panic!("expected valid cert, got {err:?}"),
        };
        assert_eq!(
            parsed_valid.verify_vc_binding(b"(assert (not (= (f) 2)))"),
            Err(CertError::VcHashMismatch)
        );
    }

    #[test]
    fn rejects_invalid_magic_even_with_recomputed_digest() {
        let raw = encode_ok(&minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        let body_len = raw.len().saturating_sub(GFC1_TRAILER_LEN);
        let mut body = raw.get(..body_len).unwrap_or_default().to_vec();
        if let Some(prefix) = body.get_mut(..4) {
            prefix.copy_from_slice(b"BAD!");
        }
        let forged = resign_body(&body);
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&forged, true),
            Err(CertError::BadMagic)
        );
    }

    #[test]
    fn rejects_truncated_header_and_empty_input() {
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&[], true),
            Err(CertError::TooShort)
        );
        let just_below_min = vec![0u8; GFC1_HEADER_LEN + GFC1_TRAILER_LEN - 1];
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&just_below_min, true),
            Err(CertError::TooShort)
        );
    }

    #[test]
    fn rejects_assumed_trusted_opcode_in_strict_mode_and_via_header_flag() {
        let unflagged = encode_ok(&minimal_cert(
            vec![OPCODE_FARKAS, OPCODE_ASSUMED_TRUSTED, OPCODE_EMPTY_CLAUSE],
            0,
        ));
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&unflagged, true),
            Err(CertError::AssumedStepRejectedInStrictMode)
        );
        assert!(Gfc1V2Cert::parse_and_verify(&unflagged, false).is_ok());

        let flagged = encode_ok(&minimal_cert(
            vec![OPCODE_ASSUMED_TRUSTED, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&flagged, false),
            Err(CertError::AssumedStepRejectedInStrictMode)
        );
    }

    #[test]
    fn rejects_tampered_sha256_body_or_trailer_digest() {
        let raw = encode_ok(&minimal_cert(
            vec![OPCODE_RUP, OPCODE_EQ_CHAIN, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));

        let mut body_flip = raw.clone();
        if let Some(b) = body_flip.get_mut(24) {
            *b ^= 0x01;
        }
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&body_flip, true),
            Err(CertError::BadCertDigest)
        );

        let mut trailer_flip = raw;
        if let Some(b) = trailer_flip.last_mut() {
            *b ^= 0x80;
        }
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&trailer_flip, true),
            Err(CertError::BadCertDigest)
        );
    }

    #[test]
    fn rejects_proof_missing_empty_clause_termination() {
        let raw = encode_ok(&minimal_cert(
            vec![OPCODE_RUP, OPCODE_EQ_CHAIN],
            FLAG_STRICT_NO_ASSUMED,
        ));
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&raw, true),
            Err(CertError::ProofMissingEmptyClause)
        );
    }

    #[test]
    fn enforces_max_proof_steps_and_string_length_bounds() {
        let over_steps = MAX_PROOF_STEPS + 1;
        let cert_over = minimal_cert(vec![OPCODE_RUP; over_steps], FLAG_STRICT_NO_ASSUMED);
        assert_eq!(
            cert_over.encode(),
            Err(CertError::TooManyProofSteps(over_steps))
        );

        let forged_step_hdr = (over_steps as u32).to_le_bytes();
        assert_eq!(
            decode_proof_steps(&forged_step_hdr),
            Err(CertError::TooManyProofSteps(over_steps))
        );

        let mut cert_long_str = minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        );
        cert_long_str.meta.module_name = "a".repeat(MAX_STR_LEN + 1);
        assert_eq!(cert_long_str.encode(), Err(CertError::InvalidUtf8OrNul));
    }

    #[test]
    fn rejects_unsupported_version_and_nonzero_reserved_flags() {
        let raw = encode_ok(&minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        let body_len = raw.len().saturating_sub(GFC1_TRAILER_LEN);
        let base_body = raw.get(..body_len).unwrap_or_default();

        let mut bad_ver = base_body.to_vec();
        if let Some(ver_slice) = bad_ver.get_mut(4..6) {
            ver_slice.copy_from_slice(&99u16.to_le_bytes());
        }
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&resign_body(&bad_ver), true),
            Err(CertError::UnsupportedVersion(99))
        );

        let mut bad_flags = base_body.to_vec();
        if let Some(flag_slice) = bad_flags.get_mut(6..8) {
            flag_slice.copy_from_slice(&0x8000u16.to_le_bytes());
        }
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&resign_body(&bad_flags), true),
            Err(CertError::NonZeroReservedBits)
        );
    }

    #[test]
    fn rejects_unknown_opcode_and_embedded_nul_in_meta() {
        let mut bad_step_payload = Vec::new();
        bad_step_payload.extend_from_slice(&1u32.to_le_bytes());
        bad_step_payload.push(0x42);
        assert_eq!(
            decode_proof_steps(&bad_step_payload),
            Err(CertError::NonZeroReservedBits)
        );

        let mut nul_cert = minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        );
        nul_cert.meta.fn_symbol = "bad\0sym".to_owned();
        assert_eq!(nul_cert.encode(), Err(CertError::InvalidUtf8OrNul));
    }

    #[test]
    fn rejects_mismatched_source_rust0_and_binary_hash_bindings() {
        let raw = encode_ok(&minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        let parsed = match Gfc1V2Cert::parse_and_verify(&raw, true) {
            Ok(c) => c,
            Err(err) => panic!("expected valid cert, got {err:?}"),
        };

        assert_eq!(
            parsed.verify_bindings(&BindingInputs {
                gift_src: Some(b"fn f() -> Int { 2 }"),
                rust0_src: Some(SAMPLE_RUST0),
                target_bin: Some(SAMPLE_BIN),
            }),
            Err(CertError::GiftSourceHashMismatch)
        );
        assert_eq!(
            parsed.verify_bindings(&BindingInputs {
                gift_src: Some(SAMPLE_GIFT),
                rust0_src: Some(b"pub fn f() -> i64 { 2 }"),
                target_bin: Some(SAMPLE_BIN),
            }),
            Err(CertError::Rust0ArtifactHashMismatch)
        );
        assert_eq!(
            parsed.verify_bindings(&BindingInputs {
                gift_src: Some(SAMPLE_GIFT),
                rust0_src: Some(SAMPLE_RUST0),
                target_bin: Some(b"TAMPERED_BIN"),
            }),
            Err(CertError::TargetBinaryHashMismatch)
        );
    }

    #[test]
    fn structured_22_opcode_table_and_dag_verifier_checks() {
        assert_eq!(Gfc1Opcode::ALL_22.len(), 22);
        for op in Gfc1Opcode::ALL_22 {
            assert_eq!(Gfc1Opcode::from_u8(op.as_u8()), Ok(op));
        }
        assert_eq!(
            Gfc1Opcode::from_u8(0x00),
            Err(CertError::InvalidOpcode(0x00))
        );
        assert_eq!(
            Gfc1Opcode::from_u8(0x0C),
            Err(CertError::InvalidOpcode(0x0C))
        );
        assert_eq!(
            Gfc1Opcode::from_u8(0x1A),
            Err(CertError::InvalidOpcode(0x1A))
        );

        let steps = vec![
            Gfc1ProofStep {
                step_id: 0,
                opcode: Gfc1Opcode::Input,
                premises: vec![],
                payload: b"x>=0".to_vec(),
            },
            Gfc1ProofStep {
                step_id: 1,
                opcode: Gfc1Opcode::Rup,
                premises: vec![0],
                payload: vec![1],
            },
        ];
        assert!(verify_gfc1_v2_steps(&steps, true).is_ok());

        let mut bad_dag_zero_op = Vec::new();
        bad_dag_zero_op.extend_from_slice(&1u32.to_le_bytes());
        bad_dag_zero_op.extend_from_slice(&0u32.to_le_bytes());
        bad_dag_zero_op.push(0x00);
        bad_dag_zero_op.extend_from_slice(&0u16.to_le_bytes());
        bad_dag_zero_op.extend_from_slice(&0u16.to_le_bytes());
        assert_eq!(
            decode_proof_dag_v2(&bad_dag_zero_op),
            Err(CertError::InvalidOpcode(0x00))
        );
    }
}
