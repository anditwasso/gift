// SPDX-License-Identifier: MPL-2.0
//! Panic-free `#![no_std]` verifier for the `GFC3-v1 Raw` proof certificate format.
//!
//! Parses the 48-byte container header, canonical `PrefixVarint-4` integers, Section 1
//! acyclic Term DAG, Section 2 CNF clauses, and Section 3 proof steps (`RUP_ADD`,
//! `EQ_CHAIN`, `ADT_RULE`, `FARKAS_I256`, `ANTI_TAUT`, `DEL`, `EXT_CALL`, `RES_CONS`)
//! by delegating all core verification logic to the single-spine Aeneas kernel in
//! [`crate::gfc3_kernel`] with zero heap allocation and zero panicking index operations.

use crate::gfc3_kernel::{
    CAP_STEP_LITS, ExtSlotDispatch, KernelState, charge_fuel, decode_prefix_varint4_core,
    digests_equal_core, parse_header_core, read_u8_at, verify_gfc3_core,
};
use crate::sha256::Sha256;

/// Fixed byte length of the `GFC3-v1 Raw` little-endian container header (`48` bytes).
pub const GFC3_HEADER_LEN: usize = 48;
/// 8-byte ASCII magic prefix identifying a `GFC3-v1 Raw` certificate.
pub const GFC3_MAGIC: [u8; 8] = *b"GFC3RAW\0";
/// Wire format version number (`1`).
pub const GFC3_VERSION: u16 = 1;
/// Header flag bit requiring at least one verified `OP_ANTI_TAUT` witness step.
pub const GFC3_FLAG_REQ_ANTI_TAUT: u16 = 0x0001;
/// Mask of all non-reserved header flag bits; any bit outside this mask fails closed.
pub const GFC3_ALLOWED_FLAGS_MASK: u16 = GFC3_FLAG_REQ_ANTI_TAUT;
/// Maximum allowed `GFC3-v1` payload length (`64 MiB`).
pub const GFC3_MAX_PAYLOAD_LEN: u32 = 67_108_864;
/// Maximum representable 28-bit unsigned integer in canonical `PrefixVarint-4` encoding.
pub const PREFIX_VARINT4_MAX: u32 = (1u32 << 28) - 1;
/// Section 2 clause flag marking an input premise clause (checked by `OP_ANTI_TAUT`).
pub const CLAUSE_FLAG_IS_PREMISE: u8 = 0x01;
/// Maximum valid `ABI-S3` extension slot count (`0..=3`, aligned with `EXT_VALID_MASK = 0x000F`).
pub const GFC3_MAX_EXT_SLOTS: u8 = 4;

// Section 1 Term DAG tags (`0x00..=0x0B`).
/// Section 1 term tag: boolean constant (`0` or `1`).
pub const TERM_BOOL_CONST: u8 = 0x00;
/// Section 1 term tag: 256-bit signed two's-complement integer constant.
pub const TERM_I256_CONST: u8 = 0x01;
/// Section 1 term tag: 64-bit signed little-endian integer constant.
pub const TERM_I64_CONST: u8 = 0x02;
/// Section 1 term tag: sorted symbolic variable (`sort: u8`, `sym_id: pv4`).
pub const TERM_VAR: u8 = 0x03;
/// Section 1 term tag: boolean negation.
pub const TERM_NOT: u8 = 0x04;
/// Section 1 term tag: sorted equality predicate.
pub const TERM_EQ: u8 = 0x05;
/// Section 1 term tag: integer less-than-or-equal predicate (`a <= b`).
pub const TERM_LE: u8 = 0x06;
/// Section 1 term tag: integer addition (`a + b`).
pub const TERM_ADD: u8 = 0x07;
/// Section 1 term tag: integer multiplication by a constant (`c * a`).
pub const TERM_MUL_CONST: u8 = 0x08;
/// Section 1 term tag: uninterpreted function application.
pub const TERM_APP: u8 = 0x09;
/// Section 1 term tag: algebraic data type constructor application.
pub const TERM_ADT_CTOR: u8 = 0x0A;
/// Section 1 term tag: algebraic data type field projection.
pub const TERM_ADT_PROJ: u8 = 0x0B;

// Section 3 3-bit opcodes (`tag[7:5]`).
/// Section 3 opcode `0b000`: Reverse Unit Propagation (RUP) clause addition.
pub const OP_RUP_ADD: u8 = 0b000;
/// Section 3 opcode `0b001`: EUF equality chain (reflexivity, symmetry, transitivity, congruence).
pub const OP_EQ_CHAIN: u8 = 0b001;
/// Section 3 opcode `0b010`: ADT constructor disjointness, injectivity, and projection rules.
pub const OP_ADT_RULE: u8 = 0b010;
/// Section 3 opcode `0b011`: Exact `I256` Farkas linear-inequality refutation.
pub const OP_FARKAS_I256: u8 = 0b011;
/// Section 3 opcode `0b100`: Premise-satisfiability / dual-witness anti-tautology check.
pub const OP_ANTI_TAUT: u8 = 0b100;
/// Section 3 opcode `0b101`: Clause deletion.
pub const OP_DEL: u8 = 0b101;
/// Section 3 opcode `0b110`: Dependency-injected `ABI-S3` extension checker invocation.
pub const OP_EXT_CALL: u8 = 0b110;
/// Section 3 opcode `0b111`: Resource-conservation inequality check.
pub const OP_RES_CONS: u8 = 0b111;

/// Packs a 3-bit Section 3 opcode (`op`) and 5-bit sub-tag (`sub5`) into one step tag byte.
#[must_use]
pub const fn step_tag(op: u8, sub5: u8) -> u8 {
    (op << 5) | (sub5 & 0x1F)
}

/// Fail-closed verification and decoding errors returned by the `GFC3-v1 Raw` checker.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Gfc3Error {
    TruncatedHeader,
    InvalidMagic,
    UnsupportedVersion(u16),
    ReservedFlagsSet(u16),
    PayloadTooLarge(u32),
    TruncatedVarint,
    InvalidVarintTag,
    OverlongVarint,
    VarintOverflow,
    EmptyPayload,
    TruncatedPayload,
    TrailingBytes,
    TargetDigestMismatch,
    QuotaExceeded,
    CapacityExceeded,
    InvalidTermTag(u8),
    InvalidBoolConst(u8),
    InvalidSort(u8),
    TermCycleOrOob,
    InvalidClauseFlags(u8),
    InvalidStepSub5(u8),
    InvalidClauseRef(u32),
    RupCheckFailed,
    EqChainFailed,
    AdtRuleFailed,
    FarkasNonPositiveCoeff,
    FarkasFailed,
    ArithmeticOverflow,
    AntiTautFailed,
    MissingAntiTaut,
    InvalidExtSlot(u8),
    ExtCheckerMissing(u8),
    ExtCheckFailed(u8),
    ResConsFailed,
    EmptyClauseNotDerived,
}

/// `GFC3-v1 Raw` 48-byte little-endian container header.
/// Layout: `magic[8] | version: u16 | flags: u16 | payload_len: u32 | payload_sha256[32]`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Gfc3Header {
    pub version: u16,
    pub flags: u16,
    pub payload_len: u32,
    pub payload_sha256: [u8; 32],
}

impl Gfc3Header {
    /// Parses and validates a 48-byte `GFC3-v1 Raw` little-endian container header.
    ///
    /// # Errors
    ///
    /// Returns [`Gfc3Error::TruncatedHeader`], [`Gfc3Error::InvalidMagic`],
    /// [`Gfc3Error::UnsupportedVersion`], [`Gfc3Error::ReservedFlagsSet`], or
    /// [`Gfc3Error::PayloadTooLarge`] if header framing or bounds checks fail.
    pub fn parse(input: &[u8]) -> Result<Self, Gfc3Error> {
        parse_header_core(input)
    }

    /// Returns the deterministic verification fuel quota `16 * (48 + payload_len)`.
    #[must_use]
    pub const fn quota(&self) -> u64 {
        16u64 * (GFC3_HEADER_LEN as u64 + self.payload_len as u64)
    }

    /// Serializes the 16-byte header prefix (`magic || version || flags || payload_len`).
    #[must_use]
    pub fn prefix_bytes(&self) -> [u8; 16] {
        let [m0, m1, m2, m3, m4, m5, m6, m7] = GFC3_MAGIC;
        let [v0, v1] = self.version.to_le_bytes();
        let [f0, f1] = self.flags.to_le_bytes();
        let [l0, l1, l2, l3] = self.payload_len.to_le_bytes();
        [
            m0, m1, m2, m3, m4, m5, m6, m7, v0, v1, f0, f1, l0, l1, l2, l3,
        ]
    }

    /// Serializes the complete 48-byte little-endian container header.
    #[must_use]
    pub fn to_bytes(&self) -> [u8; GFC3_HEADER_LEN] {
        let mut out = [0u8; GFC3_HEADER_LEN];
        if let Some(dst) = out.get_mut(0..16) {
            dst.copy_from_slice(&self.prefix_bytes());
        }
        if let Some(dst) = out.get_mut(16..48) {
            dst.copy_from_slice(&self.payload_sha256);
        }
        out
    }
}

/// Decodes a canonical `PrefixVarint-4` integer, returning `(value, bytes_consumed)`.
///
/// Rejects low 4 bits all zero (`b0 & 0x0F == 0`) and any overlong encoding.
///
/// # Errors
///
/// Returns [`Gfc3Error::TruncatedVarint`], [`Gfc3Error::InvalidVarintTag`], or
/// [`Gfc3Error::OverlongVarint`] if `input` is truncated or non-canonical.
pub fn decode_prefix_varint4(input: &[u8]) -> Result<(u32, usize), Gfc3Error> {
    let mut pos = 0usize;
    let val = decode_prefix_varint4_core(input, &mut pos)?;
    Ok((val, pos))
}

/// Encodes `value` in canonical `PrefixVarint-4` form into `out`, returning bytes written.
///
/// # Errors
///
/// Returns [`Gfc3Error::VarintOverflow`] if `value > PREFIX_VARINT4_MAX`.
pub fn encode_prefix_varint4(value: u32, out: &mut [u8; 4]) -> Result<usize, Gfc3Error> {
    let [b0, b1, b2, b3] = out;
    if value < (1 << 7) {
        *b0 = ((value as u8) << 1) | 0b1;
        Ok(1)
    } else if value < (1 << 14) {
        *b0 = (((value & 0x3F) as u8) << 2) | 0b10;
        *b1 = (value >> 6) as u8;
        Ok(2)
    } else if value < (1 << 21) {
        *b0 = (((value & 0x1F) as u8) << 3) | 0b100;
        *b1 = (value >> 5) as u8;
        *b2 = (value >> 13) as u8;
        Ok(3)
    } else if value <= PREFIX_VARINT4_MAX {
        *b0 = (((value & 0x0F) as u8) << 4) | 0b1000;
        *b1 = (value >> 4) as u8;
        *b2 = (value >> 12) as u8;
        *b3 = (value >> 20) as u8;
        Ok(4)
    } else {
        Err(Gfc3Error::VarintOverflow)
    }
}

/// Domain-separated `vc_sha256 = SHA-256("GFC3-VC\0" || u64_le(|sec1|) || sec1 || u64_le(|sec2|) || sec2)`.
#[must_use]
pub fn compute_vc_sha256(sec1: &[u8], sec2: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"GFC3-VC\0");
    h.update(&(sec1.len() as u64).to_le_bytes());
    h.update(sec1);
    h.update(&(sec2.len() as u64).to_le_bytes());
    h.update(sec2);
    h.finalize()
}

/// Domain-separated `target_sha256 = SHA-256("GFC3-v1\0" || artifact_sha256 || vc_sha256)`.
#[must_use]
pub fn compute_target_sha256(artifact_sha256: &[u8; 32], vc_sha256: &[u8; 32]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"GFC3-v1\0");
    h.update(artifact_sha256);
    h.update(vc_sha256);
    h.finalize()
}

/// Domain-separated certificate digest binding artifact, 16-byte header prefix
/// (`magic || version || flags || payload_len`), `vc_sha256`, and Section 3 proof bytes.
#[must_use]
pub fn compute_cert_sha256(
    artifact_sha256: &[u8; 32],
    header_prefix: &[u8; 16],
    vc_sha256: &[u8; 32],
    sec3: &[u8],
) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"GFC3-CERT-v1\0");
    h.update(artifact_sha256);
    h.update(header_prefix);
    h.update(vc_sha256);
    h.update(&(sec3.len() as u64).to_le_bytes());
    h.update(sec3);
    h.finalize()
}

/// Domain-separated witness digest for `S3 EXT_CALL` verification.
#[must_use]
pub fn compute_ext_witness_digest(slot_id: u8, args: &[u8], out_lits: &[u32]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"GFC3-EXT\0");
    h.update(&[slot_id]);
    h.update(&(args.len() as u64).to_le_bytes());
    h.update(args);
    h.update(&(out_lits.len() as u64).to_le_bytes());
    for &lit in out_lits {
        h.update(&lit.to_le_bytes());
    }
    h.finalize()
}

/// S3 dependency-injected extension checker callback (zero reverse Cargo dependencies).
pub type ExtCheckerFn = fn(
    fuel: &mut u64,
    slot_id: u8,
    witness_digest: &[u8; 32],
    args: &[u8],
    out_lits: &[u32],
) -> bool;

/// Registered `ABI-S3` extension checker binding a `slot_id` (`0..=3`, `< GFC3_MAX_EXT_SLOTS`) to its callback.
#[derive(Copy, Clone)]
pub struct ExtChecker {
    pub slot_id: u8,
    pub checker: ExtCheckerFn,
}

/// Deterministic acceptance summary returned when a `GFC3-v1 Raw` certificate verifies.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Gfc3Verdict {
    pub vc_sha256: [u8; 32],
    pub invoked_ext_mask: u16,
    pub res_cons_mask: u8,
    pub steps_executed: u32,
    pub fuel_remaining: u64,
}

fn exec_ext_call_with_exts(
    st: &mut KernelState,
    data: &[u8],
    pos: &mut usize,
    sub5: u8,
    fuel: &mut u64,
    exts: &[ExtChecker],
    invoked_ext_mask: &mut u16,
) -> Result<bool, Gfc3Error> {
    if sub5 >= GFC3_MAX_EXT_SLOTS {
        return Err(Gfc3Error::InvalidExtSlot(sub5));
    }
    let arg_len = decode_prefix_varint4_core(data, pos)? as usize;
    let arg_end = pos
        .checked_add(arg_len)
        .ok_or(Gfc3Error::TruncatedPayload)?;
    let args = data.get(*pos..arg_end).ok_or(Gfc3Error::TruncatedPayload)?;
    *pos = arg_end;
    let out_lc = decode_prefix_varint4_core(data, pos)? as usize;
    if out_lc > CAP_STEP_LITS {
        return Err(Gfc3Error::CapacityExceeded);
    }
    let mut out_lits = [0u32; CAP_STEP_LITS];
    let mut k = 0usize;
    while k < out_lc {
        charge_fuel(fuel, 1)?;
        let lit = decode_prefix_varint4_core(data, pos)?;
        st.check_lit(lit)?;
        let slot = out_lits.get_mut(k).ok_or(Gfc3Error::CapacityExceeded)?;
        *slot = lit;
        k += 1;
    }
    let ext = exts
        .iter()
        .find(|e| e.slot_id == sub5)
        .ok_or(Gfc3Error::ExtCheckerMissing(sub5))?;
    let out_slice = out_lits.get(..out_lc).ok_or(Gfc3Error::CapacityExceeded)?;
    let digest = compute_ext_witness_digest(sub5, args, out_slice);
    charge_fuel(fuel, 1)?;
    if !(ext.checker)(fuel, sub5, &digest, args, out_slice) {
        return Err(Gfc3Error::ExtCheckFailed(sub5));
    }
    *invoked_ext_mask |= 1u16 << sub5;
    st.push_clause(&out_lits, out_lc, 0)?;
    Ok(out_lc == 0)
}

/// Verifies a `GFC3-v1 Raw` proof with zero extensions registered (fail-closed on `EXT_CALL`).
///
/// # Errors
///
/// Returns a [`Gfc3Error`] if header parsing, digest commitment, fuel quota, term/clause
/// well-formedness, step verification, empty-clause derivation, or anti-tautology checks fail.
pub fn verify_gfc3(input: &[u8], artifact_sha256: &[u8; 32]) -> Result<Gfc3Verdict, Gfc3Error> {
    verify_gfc3_core(input, artifact_sha256, ExtSlotDispatch::DenyAll)
}

/// Verifies a `GFC3-v1 Raw` proof with optional `ABI-S3` extension checkers injected.
///
/// Delegates all header, Section 1/2, commitment, and core Section 3 proof rules to
/// `crate::gfc3_kernel::KernelState` so `verify_gfc3` and `verify_gfc3_with_ext` share a
/// single verification spine with zero logic duplication.
///
/// # Errors
///
/// Returns a [`Gfc3Error`] if header parsing, digest commitment, fuel quota, term/clause
/// well-formedness, step verification, extension dispatch, empty-clause derivation, or
/// anti-tautology checks fail.
pub fn verify_gfc3_with_ext(
    input: &[u8],
    artifact_sha256: &[u8; 32],
    exts: &[ExtChecker],
) -> Result<Gfc3Verdict, Gfc3Error> {
    if exts.is_empty() {
        return verify_gfc3_core(input, artifact_sha256, ExtSlotDispatch::DenyAll);
    }

    let hdr = parse_header_core(input)?;
    if hdr.payload_len == 0 {
        return Err(Gfc3Error::EmptyPayload);
    }
    let expected_len = GFC3_HEADER_LEN
        .checked_add(hdr.payload_len as usize)
        .ok_or(Gfc3Error::PayloadTooLarge(hdr.payload_len))?;
    if input.len() < expected_len {
        return Err(Gfc3Error::TruncatedPayload);
    }
    if input.len() > expected_len {
        return Err(Gfc3Error::TrailingBytes);
    }

    let payload = input
        .get(GFC3_HEADER_LEN..)
        .ok_or(Gfc3Error::TruncatedPayload)?;
    let mut fuel = hdr.quota();
    let mut pos = 0usize;
    let mut st = KernelState::new();

    st.parse_section1(payload, &mut pos, &mut fuel)?;
    let sec1_end = pos;
    st.parse_section2(payload, &mut pos, &mut fuel)?;
    let sec2_end = pos;

    let sec1 = payload.get(..sec1_end).ok_or(Gfc3Error::TruncatedPayload)?;
    let sec2 = payload
        .get(sec1_end..sec2_end)
        .ok_or(Gfc3Error::TruncatedPayload)?;
    let sec3 = payload.get(sec2_end..).ok_or(Gfc3Error::TruncatedPayload)?;

    let vc_sha256 = compute_vc_sha256(sec1, sec2);
    let header_prefix = hdr.prefix_bytes();
    let computed_cert_sha256 =
        compute_cert_sha256(artifact_sha256, &header_prefix, &vc_sha256, sec3);
    if !digests_equal_core(&computed_cert_sha256, &hdr.payload_sha256) {
        return Err(Gfc3Error::TargetDigestMismatch);
    }

    let mut derived_empty = false;
    let mut seen_anti_taut = false;
    let mut invoked_ext_mask = 0u16;
    let mut res_cons_mask = 0u8;
    let mut steps_executed = 0u32;

    while pos < payload.len() {
        charge_fuel(&mut fuel, 1)?;
        steps_executed = steps_executed.saturating_add(1);
        let tag = read_u8_at(payload, &mut pos)?;
        let op = tag >> 5;
        let sub5 = tag & 0x1F;
        match op {
            OP_RUP_ADD => {
                if st.exec_rup(payload, &mut pos, sub5, &mut fuel)? {
                    derived_empty = true;
                }
            }
            OP_EQ_CHAIN => st.exec_eq_chain(payload, &mut pos, sub5, &mut fuel)?,
            OP_ADT_RULE => st.exec_adt_rule(payload, &mut pos, sub5, &mut fuel)?,
            OP_FARKAS_I256 => {
                if st.exec_farkas(payload, &mut pos, sub5, &mut fuel)? {
                    derived_empty = true;
                }
            }
            OP_ANTI_TAUT => {
                st.exec_anti_taut(payload, &mut pos, sub5, &mut fuel)?;
                seen_anti_taut = true;
            }
            OP_DEL => st.exec_del(payload, &mut pos, sub5, &mut fuel)?,
            OP_EXT_CALL => {
                if exec_ext_call_with_exts(
                    &mut st,
                    payload,
                    &mut pos,
                    sub5,
                    &mut fuel,
                    exts,
                    &mut invoked_ext_mask,
                )? {
                    derived_empty = true;
                }
            }
            OP_RES_CONS => {
                st.exec_res_cons(payload, &mut pos, sub5, &mut fuel, &mut res_cons_mask)?;
            }
            _ => return Err(Gfc3Error::InvalidStepSub5(op)),
        }
    }

    if !derived_empty {
        return Err(Gfc3Error::EmptyClauseNotDerived);
    }
    if (hdr.flags & GFC3_FLAG_REQ_ANTI_TAUT) != 0 && !seen_anti_taut {
        return Err(Gfc3Error::MissingAntiTaut);
    }

    Ok(Gfc3Verdict {
        vc_sha256,
        invoked_ext_mask,
        res_cons_mask,
        steps_executed,
        fuel_remaining: fuel,
    })
}
