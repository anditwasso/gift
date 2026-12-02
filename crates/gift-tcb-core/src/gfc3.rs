// SPDX-License-Identifier: MPL-2.0
//! Panic-free `#![no_std]` verifier for the `GFC3-v1 Raw` proof certificate format.
//!
//! Parses the 48-byte container header, canonical `PrefixVarint-4` integers, Section 1
//! acyclic Term DAG, Section 2 CNF clauses, and Section 3 proof steps (`RUP_ADD`,
//! `EQ_CHAIN`, `ADT_RULE`, `FARKAS_I256`, `ANTI_TAUT`, `DEL`, `EXT_CALL`, `RES_CONS`)
//! using fixed-capacity stack arenas, checked slice accessors, and structured
//! `Gfc3Error` returns with zero heap allocation and zero panicking index operations.

use crate::i256::I256;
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
/// Section 3 opcode `0b100`: Premise-satisfiability anti-tautology witness check.
pub const OP_ANTI_TAUT: u8 = 0b100;
/// Section 3 opcode `0b101`: Clause deletion.
pub const OP_DEL: u8 = 0b101;
/// Section 3 opcode `0b110`: Dependency-injected `ABI-S3` extension checker invocation.
pub const OP_EXT_CALL: u8 = 0b110;
/// Section 3 opcode `0b111`: Resource-conservation inequality check.
pub const OP_RES_CONS: u8 = 0b111;

const CAP_TERMS: usize = 512;
const CAP_CONSTS: usize = 256;
const CAP_ARGS: usize = 1024;
const CAP_CLAUSES: usize = 512;
const CAP_LITS: usize = 4096;
const CAP_LIN_VARS: usize = 64;
const CAP_LIN_STACK: usize = 128;
const CAP_STEP_LITS: usize = 128;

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

/// Constant-time 32-byte digest comparison without bare indexing.
fn digests_equal(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn read_array<const N: usize>(s: &[u8], off: usize, err: Gfc3Error) -> Result<[u8; N], Gfc3Error> {
    let end = off.checked_add(N).ok_or(err)?;
    s.get(off..end)
        .and_then(|sub| sub.try_into().ok())
        .ok_or(err)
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
        if input.len() < GFC3_HEADER_LEN {
            return Err(Gfc3Error::TruncatedHeader);
        }
        if read_array::<8>(input, 0, Gfc3Error::TruncatedHeader)? != GFC3_MAGIC {
            return Err(Gfc3Error::InvalidMagic);
        }
        let version = u16::from_le_bytes(read_array(input, 8, Gfc3Error::TruncatedHeader)?);
        if version != GFC3_VERSION {
            return Err(Gfc3Error::UnsupportedVersion(version));
        }
        let flags = u16::from_le_bytes(read_array(input, 10, Gfc3Error::TruncatedHeader)?);
        if flags & !GFC3_ALLOWED_FLAGS_MASK != 0 {
            return Err(Gfc3Error::ReservedFlagsSet(flags));
        }
        let payload_len = u32::from_le_bytes(read_array(input, 12, Gfc3Error::TruncatedHeader)?);
        if payload_len > GFC3_MAX_PAYLOAD_LEN {
            return Err(Gfc3Error::PayloadTooLarge(payload_len));
        }
        let payload_sha256 = read_array(input, 16, Gfc3Error::TruncatedHeader)?;
        Ok(Self {
            version,
            flags,
            payload_len,
            payload_sha256,
        })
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
    let b0 = *input.first().ok_or(Gfc3Error::TruncatedVarint)?;
    if b0 & 0x0F == 0 {
        return Err(Gfc3Error::InvalidVarintTag);
    }
    let width = (b0.trailing_zeros() as usize) + 1;
    let (val, min_val) = match width {
        1 => (u32::from(b0 >> 1), 0u32),
        2 => {
            let b1 = *input.get(1).ok_or(Gfc3Error::TruncatedVarint)?;
            (u32::from(b0 >> 2) | (u32::from(b1) << 6), 1u32 << 7)
        }
        3 => {
            let b1 = *input.get(1).ok_or(Gfc3Error::TruncatedVarint)?;
            let b2 = *input.get(2).ok_or(Gfc3Error::TruncatedVarint)?;
            (
                u32::from(b0 >> 3) | (u32::from(b1) << 5) | (u32::from(b2) << 13),
                1u32 << 14,
            )
        }
        4 => {
            let b1 = *input.get(1).ok_or(Gfc3Error::TruncatedVarint)?;
            let b2 = *input.get(2).ok_or(Gfc3Error::TruncatedVarint)?;
            let b3 = *input.get(3).ok_or(Gfc3Error::TruncatedVarint)?;
            (
                u32::from(b0 >> 4)
                    | (u32::from(b1) << 4)
                    | (u32::from(b2) << 12)
                    | (u32::from(b3) << 20),
                1u32 << 21,
            )
        }
        _ => return Err(Gfc3Error::InvalidVarintTag),
    };
    if val < min_val {
        return Err(Gfc3Error::OverlongVarint);
    }
    Ok((val, width))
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

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum TermNode {
    BoolConst(bool),
    IntConst(u16),
    Var {
        sort: u8,
        sym_id: u32,
    },
    Not(u32),
    Eq(u32, u32),
    Le(u32, u32),
    Add(u32, u32),
    MulConst {
        coeff_idx: u16,
        a: u32,
    },
    App {
        fn_id: u32,
        start: u16,
        len: u16,
    },
    AdtCtor {
        type_id: u32,
        ctor_tag: u32,
        start: u16,
        len: u16,
    },
    AdtProj {
        ctor_tag: u32,
        field_idx: u32,
        arg: u32,
    },
}

#[derive(Copy, Clone, Debug, Default)]
struct ClauseMeta {
    start: u16,
    len: u16,
    flags: u8,
    alive: bool,
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    const fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    const fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn read_u8(&mut self) -> Result<u8, Gfc3Error> {
        let b = *self.data.get(self.pos).ok_or(Gfc3Error::TruncatedPayload)?;
        self.pos += 1;
        Ok(b)
    }

    fn read_pv4(&mut self) -> Result<u32, Gfc3Error> {
        let rest = self
            .data
            .get(self.pos..)
            .ok_or(Gfc3Error::TruncatedVarint)?;
        let (v, n) = decode_prefix_varint4(rest)?;
        self.pos = self.pos.checked_add(n).ok_or(Gfc3Error::TruncatedVarint)?;
        Ok(v)
    }

    fn read_bytes<const N: usize>(&mut self) -> Result<[u8; N], Gfc3Error> {
        let end = self.pos.checked_add(N).ok_or(Gfc3Error::TruncatedPayload)?;
        let out = read_array(self.data, self.pos, Gfc3Error::TruncatedPayload)?;
        self.pos = end;
        Ok(out)
    }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], Gfc3Error> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or(Gfc3Error::TruncatedPayload)?;
        let s = self
            .data
            .get(self.pos..end)
            .ok_or(Gfc3Error::TruncatedPayload)?;
        self.pos = end;
        Ok(s)
    }
}

fn charge(fuel: &mut u64, cost: u64) -> Result<(), Gfc3Error> {
    if *fuel < cost {
        return Err(Gfc3Error::QuotaExceeded);
    }
    *fuel -= cost;
    Ok(())
}

struct LinearForm {
    constant: I256,
    vars: [(u32, I256); CAP_LIN_VARS],
    len: usize,
}

impl LinearForm {
    const fn new() -> Self {
        Self {
            constant: I256::ZERO,
            vars: [(0, I256::ZERO); CAP_LIN_VARS],
            len: 0,
        }
    }

    fn add_const(&mut self, delta: I256) -> Result<(), Gfc3Error> {
        self.constant = self
            .constant
            .checked_add(delta)
            .ok_or(Gfc3Error::ArithmeticOverflow)?;
        Ok(())
    }

    fn add_var(&mut self, tid: u32, delta: I256) -> Result<(), Gfc3Error> {
        if delta.is_zero() {
            return Ok(());
        }
        for entry in self.vars.iter_mut().take(self.len) {
            if entry.0 == tid {
                entry.1 = entry
                    .1
                    .checked_add(delta)
                    .ok_or(Gfc3Error::ArithmeticOverflow)?;
                return Ok(());
            }
        }
        let slot = self
            .vars
            .get_mut(self.len)
            .ok_or(Gfc3Error::CapacityExceeded)?;
        *slot = (tid, delta);
        self.len += 1;
        Ok(())
    }

    fn all_vars_zero(&self) -> bool {
        self.vars.iter().take(self.len).all(|(_, c)| c.is_zero())
    }
}

struct State {
    terms: [TermNode; CAP_TERMS],
    inferred_sorts: [u8; CAP_TERMS],
    term_count: usize,
    consts: [I256; CAP_CONSTS],
    const_count: usize,
    term_args: [u32; CAP_ARGS],
    arg_count: usize,
    clauses: [ClauseMeta; CAP_CLAUSES],
    clause_count: usize,
    input_clause_count: usize,
    clause_lits: [u32; CAP_LITS],
    lit_count: usize,
}

impl State {
    const fn new() -> Self {
        Self {
            terms: [TermNode::BoolConst(false); CAP_TERMS],
            inferred_sorts: [0xFF; CAP_TERMS],
            term_count: 0,
            consts: [I256::ZERO; CAP_CONSTS],
            const_count: 0,
            term_args: [0; CAP_ARGS],
            arg_count: 0,
            clauses: [ClauseMeta {
                start: 0,
                len: 0,
                flags: 0,
                alive: false,
            }; CAP_CLAUSES],
            clause_count: 0,
            input_clause_count: 0,
            clause_lits: [0; CAP_LITS],
            lit_count: 0,
        }
    }

    fn get_term(&self, tid: u32) -> Result<TermNode, Gfc3Error> {
        let idx = tid as usize;
        if idx >= self.term_count {
            return Err(Gfc3Error::TermCycleOrOob);
        }
        self.terms
            .get(idx)
            .copied()
            .ok_or(Gfc3Error::TermCycleOrOob)
    }

    fn get_const(&self, ci: u16) -> Result<I256, Gfc3Error> {
        self.consts
            .get(ci as usize)
            .copied()
            .ok_or(Gfc3Error::CapacityExceeded)
    }

    fn get_arg(&self, idx: usize) -> Result<u32, Gfc3Error> {
        self.term_args
            .get(idx)
            .copied()
            .ok_or(Gfc3Error::CapacityExceeded)
    }

    fn get_arg_slice(&self, start: u16, len: u16) -> Result<&[u32], Gfc3Error> {
        let s = start as usize;
        let e = s
            .checked_add(len as usize)
            .ok_or(Gfc3Error::CapacityExceeded)?;
        self.term_args.get(s..e).ok_or(Gfc3Error::CapacityExceeded)
    }

    fn read_arg_children(
        &mut self,
        cur: &mut Cursor<'_>,
        tid_u32: u32,
        fuel: &mut u64,
    ) -> Result<(u16, u16), Gfc3Error> {
        let arity = cur.read_pv4()? as usize;
        let end = self
            .arg_count
            .checked_add(arity)
            .ok_or(Gfc3Error::CapacityExceeded)?;
        if end > CAP_ARGS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let start = self.arg_count as u16;
        for _ in 0..arity {
            charge(fuel, 1)?;
            let ch = cur.read_pv4()?;
            if ch >= tid_u32 {
                return Err(Gfc3Error::TermCycleOrOob);
            }
            let slot = self
                .term_args
                .get_mut(self.arg_count)
                .ok_or(Gfc3Error::CapacityExceeded)?;
            *slot = ch;
            self.arg_count += 1;
        }
        Ok((start, arity as u16))
    }

    fn push_const(&mut self, v: I256) -> Result<u16, Gfc3Error> {
        let slot = self
            .consts
            .get_mut(self.const_count)
            .ok_or(Gfc3Error::CapacityExceeded)?;
        let idx = self.const_count as u16;
        *slot = v;
        self.const_count += 1;
        Ok(idx)
    }

    fn push_clause(&mut self, lits: &[u32], flags: u8) -> Result<(), Gfc3Error> {
        let end = self
            .lit_count
            .checked_add(lits.len())
            .ok_or(Gfc3Error::CapacityExceeded)?;
        let clause_slot = self
            .clauses
            .get_mut(self.clause_count)
            .ok_or(Gfc3Error::CapacityExceeded)?;
        let lit_slot = self
            .clause_lits
            .get_mut(self.lit_count..end)
            .ok_or(Gfc3Error::CapacityExceeded)?;
        let start = self.lit_count as u16;
        lit_slot.copy_from_slice(lits);
        self.lit_count = end;
        *clause_slot = ClauseMeta {
            start,
            len: lits.len() as u16,
            flags,
            alive: true,
        };
        self.clause_count += 1;
        Ok(())
    }

    fn get_clause(&self, cid: u32) -> Result<&[u32], Gfc3Error> {
        let idx = cid.checked_sub(1).ok_or(Gfc3Error::InvalidClauseRef(cid))? as usize;
        if idx >= self.clause_count {
            return Err(Gfc3Error::InvalidClauseRef(cid));
        }
        let meta = self
            .clauses
            .get(idx)
            .copied()
            .ok_or(Gfc3Error::InvalidClauseRef(cid))?;
        if !meta.alive {
            return Err(Gfc3Error::InvalidClauseRef(cid));
        }
        let s = meta.start as usize;
        let e = s
            .checked_add(meta.len as usize)
            .ok_or(Gfc3Error::InvalidClauseRef(cid))?;
        self.clause_lits
            .get(s..e)
            .ok_or(Gfc3Error::InvalidClauseRef(cid))
    }

    fn check_lit(&self, lit: u32) -> Result<(), Gfc3Error> {
        if ((lit >> 1) as usize) >= self.term_count {
            return Err(Gfc3Error::TermCycleOrOob);
        }
        Ok(())
    }

    fn term_sort(&self, tid: u32) -> Option<u8> {
        match *self.terms.get(tid as usize)? {
            TermNode::BoolConst(_) | TermNode::Not(_) | TermNode::Eq(_, _) | TermNode::Le(_, _) => {
                Some(0)
            }
            TermNode::IntConst(_) | TermNode::Add(_, _) | TermNode::MulConst { .. } => Some(1),
            TermNode::AdtCtor { .. } => Some(2),
            TermNode::Var { sort, .. } => Some(sort),
            TermNode::App { .. } | TermNode::AdtProj { .. } => None,
        }
    }

    fn effective_sort(&self, tid: u32) -> Option<u8> {
        if let Some(s) = self.term_sort(tid) {
            return Some(s);
        }
        self.inferred_sorts
            .get(tid as usize)
            .copied()
            .filter(|&s| s != 0xFF)
    }

    fn require_sort(&mut self, tid: u32, expected: u8) -> Result<(), Gfc3Error> {
        if let Some(s) = self.term_sort(tid) {
            return if s == expected {
                Ok(())
            } else {
                Err(Gfc3Error::InvalidSort(s))
            };
        }
        // `App` and `AdtProj` lack inline sort tags in Section 1; latch their
        // first constrained sort and fail closed on any conflicting sort use.
        let slot = self
            .inferred_sorts
            .get_mut(tid as usize)
            .ok_or(Gfc3Error::TermCycleOrOob)?;
        if *slot == 0xFF {
            *slot = expected;
            Ok(())
        } else if *slot == expected {
            Ok(())
        } else {
            Err(Gfc3Error::InvalidSort(*slot))
        }
    }

    fn unit_eq(&self, cid: u32) -> Result<(u32, u32), Gfc3Error> {
        let lits = self.get_clause(cid)?;
        let [lit] = *lits else {
            return Err(Gfc3Error::EqChainFailed);
        };
        if (lit & 1) != 0 {
            return Err(Gfc3Error::EqChainFailed);
        }
        match self.get_term(lit >> 1)? {
            TermNode::Eq(a, b) => Ok((a, b)),
            _ => Err(Gfc3Error::EqChainFailed),
        }
    }

    fn find_eq_term(&self, a: u32, b: u32) -> Option<u32> {
        for (i, &node) in self.terms.iter().enumerate().take(self.term_count) {
            if let TermNode::Eq(x, y) = node
                && ((x == a && y == b) || (x == b && y == a))
            {
                return Some(i as u32);
            }
        }
        None
    }

    fn accumulate_linear(
        &self,
        root: u32,
        scale: I256,
        lf: &mut LinearForm,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        let mut stack = [(0u32, I256::ZERO); CAP_LIN_STACK];
        *stack.get_mut(0).ok_or(Gfc3Error::CapacityExceeded)? = (root, scale);
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let (tid, sc) = stack.get(sp).copied().ok_or(Gfc3Error::CapacityExceeded)?;
            charge(fuel, 1)?;
            if sc.is_zero() {
                continue;
            }
            match self.get_term(tid)? {
                TermNode::IntConst(ci) => {
                    let prod = self
                        .get_const(ci)?
                        .checked_mul(sc)
                        .ok_or(Gfc3Error::ArithmeticOverflow)?;
                    lf.add_const(prod)?;
                }
                TermNode::Add(a, b) => {
                    let sp1 = sp.checked_add(1).ok_or(Gfc3Error::CapacityExceeded)?;
                    let sp2 = sp.checked_add(2).ok_or(Gfc3Error::CapacityExceeded)?;
                    if sp2 > CAP_LIN_STACK {
                        return Err(Gfc3Error::CapacityExceeded);
                    }
                    *stack.get_mut(sp).ok_or(Gfc3Error::CapacityExceeded)? = (a, sc);
                    *stack.get_mut(sp1).ok_or(Gfc3Error::CapacityExceeded)? = (b, sc);
                    sp = sp2;
                }
                TermNode::MulConst { coeff_idx, a } => {
                    let nsc = self
                        .get_const(coeff_idx)?
                        .checked_mul(sc)
                        .ok_or(Gfc3Error::ArithmeticOverflow)?;
                    let sp1 = sp.checked_add(1).ok_or(Gfc3Error::CapacityExceeded)?;
                    if sp1 > CAP_LIN_STACK {
                        return Err(Gfc3Error::CapacityExceeded);
                    }
                    *stack.get_mut(sp).ok_or(Gfc3Error::CapacityExceeded)? = (a, nsc);
                    sp = sp1;
                }
                _ => lf.add_var(tid, sc)?,
            }
        }
        Ok(())
    }

    fn parse_section1(&mut self, cur: &mut Cursor<'_>, fuel: &mut u64) -> Result<(), Gfc3Error> {
        let n = cur.read_pv4()? as usize;
        if n > CAP_TERMS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        for tid in 0..n {
            charge(fuel, 1)?;
            let tag = cur.read_u8()?;
            let tid_u32 = tid as u32;
            let read_child = |c: &mut Cursor<'_>| -> Result<u32, Gfc3Error> {
                let ch = c.read_pv4()?;
                if ch >= tid_u32 {
                    return Err(Gfc3Error::TermCycleOrOob);
                }
                Ok(ch)
            };
            let node = match tag {
                TERM_BOOL_CONST => match cur.read_u8()? {
                    0 => TermNode::BoolConst(false),
                    1 => TermNode::BoolConst(true),
                    v => return Err(Gfc3Error::InvalidBoolConst(v)),
                },
                TERM_I256_CONST => {
                    let idx = self.push_const(I256::from_le_bytes(cur.read_bytes::<32>()?))?;
                    TermNode::IntConst(idx)
                }
                TERM_I64_CONST => {
                    let v = i64::from_le_bytes(cur.read_bytes::<8>()?);
                    let idx = self.push_const(I256::from_i64(v))?;
                    TermNode::IntConst(idx)
                }
                TERM_VAR => {
                    let sort = cur.read_u8()?;
                    if sort > 2 {
                        return Err(Gfc3Error::InvalidSort(sort));
                    }
                    let sym_id = cur.read_pv4()?;
                    TermNode::Var { sort, sym_id }
                }
                TERM_NOT => {
                    let a = read_child(cur)?;
                    self.require_sort(a, 0)?;
                    TermNode::Not(a)
                }
                TERM_EQ => {
                    let (a, b) = (read_child(cur)?, read_child(cur)?);
                    if let Some(sa) = self.effective_sort(a) {
                        self.require_sort(b, sa)?;
                    } else if let Some(sb) = self.effective_sort(b) {
                        self.require_sort(a, sb)?;
                    }
                    TermNode::Eq(a, b)
                }
                TERM_LE => {
                    let (a, b) = (read_child(cur)?, read_child(cur)?);
                    self.require_sort(a, 1)?;
                    self.require_sort(b, 1)?;
                    TermNode::Le(a, b)
                }
                TERM_ADD => {
                    let (a, b) = (read_child(cur)?, read_child(cur)?);
                    self.require_sort(a, 1)?;
                    self.require_sort(b, 1)?;
                    TermNode::Add(a, b)
                }
                TERM_MUL_CONST => {
                    let coeff_idx =
                        self.push_const(I256::from_le_bytes(cur.read_bytes::<32>()?))?;
                    let a = read_child(cur)?;
                    self.require_sort(a, 1)?;
                    TermNode::MulConst { coeff_idx, a }
                }
                TERM_APP => {
                    let fn_id = cur.read_pv4()?;
                    let (start, len) = self.read_arg_children(cur, tid_u32, fuel)?;
                    TermNode::App { fn_id, start, len }
                }
                TERM_ADT_CTOR => {
                    let type_id = cur.read_pv4()?;
                    let ctor_tag = cur.read_pv4()?;
                    let (start, len) = self.read_arg_children(cur, tid_u32, fuel)?;
                    TermNode::AdtCtor {
                        type_id,
                        ctor_tag,
                        start,
                        len,
                    }
                }
                TERM_ADT_PROJ => {
                    let ctor_tag = cur.read_pv4()?;
                    let field_idx = cur.read_pv4()?;
                    TermNode::AdtProj {
                        ctor_tag,
                        field_idx,
                        arg: read_child(cur)?,
                    }
                }
                t => return Err(Gfc3Error::InvalidTermTag(t)),
            };
            *self.terms.get_mut(tid).ok_or(Gfc3Error::CapacityExceeded)? = node;
        }
        self.term_count = n;
        Ok(())
    }

    fn parse_section2(&mut self, cur: &mut Cursor<'_>, fuel: &mut u64) -> Result<(), Gfc3Error> {
        let n = cur.read_pv4()? as usize;
        if n > CAP_CLAUSES {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let mut buf = [0u32; CAP_STEP_LITS];
        for _ in 0..n {
            charge(fuel, 1)?;
            let flags = cur.read_u8()?;
            if flags & !CLAUSE_FLAG_IS_PREMISE != 0 {
                return Err(Gfc3Error::InvalidClauseFlags(flags));
            }
            let lc = cur.read_pv4()? as usize;
            if lc > CAP_STEP_LITS {
                return Err(Gfc3Error::CapacityExceeded);
            }
            for slot in buf.iter_mut().take(lc) {
                charge(fuel, 1)?;
                let lit = cur.read_pv4()?;
                self.check_lit(lit)?;
                *slot = lit;
            }
            let slice = buf.get(..lc).ok_or(Gfc3Error::CapacityExceeded)?;
            self.push_clause(slice, flags)?;
        }
        self.input_clause_count = n;
        Ok(())
    }

    fn exec_rup(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<bool, Gfc3Error> {
        if sub5 != 0 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let lc = cur.read_pv4()? as usize;
        if lc > CAP_STEP_LITS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let mut lits = [0u32; CAP_STEP_LITS];
        let mut assign = [0u8; CAP_TERMS]; // 0=unset, 1=pos true, 2=neg true
        let mut conflict = false;
        for slot in lits.iter_mut().take(lc) {
            charge(fuel, 1)?;
            let lit = cur.read_pv4()?;
            self.check_lit(lit)?;
            *slot = lit;
            let tid = (lit >> 1) as usize;
            let want_false = if (lit & 1) == 0 { 2u8 } else { 1u8 };
            let cell = assign.get_mut(tid).ok_or(Gfc3Error::TermCycleOrOob)?;
            if *cell == 0 {
                *cell = want_false;
            } else if *cell != want_false {
                conflict = true;
            }
        }
        let hc = cur.read_pv4()? as usize;
        for h_idx in 0..hc {
            charge(fuel, 1)?;
            let cid = cur.read_pv4()?;
            if conflict {
                return Err(Gfc3Error::RupCheckFailed);
            }
            let cl = self.get_clause(cid)?;
            let mut unit_lit: Option<u32> = None;
            let mut unassigned = 0u32;
            for &lit in cl {
                charge(fuel, 1)?;
                let tid = (lit >> 1) as usize;
                let true_val = if (lit & 1) == 0 { 1u8 } else { 2u8 };
                let cur_val = *assign.get(tid).ok_or(Gfc3Error::TermCycleOrOob)?;
                if cur_val == true_val {
                    return Err(Gfc3Error::RupCheckFailed);
                } else if cur_val == 0 {
                    unit_lit = Some(lit);
                    unassigned += 1;
                    if unassigned > 1 {
                        return Err(Gfc3Error::RupCheckFailed);
                    }
                }
            }
            match unit_lit {
                None => {
                    if h_idx + 1 != hc {
                        return Err(Gfc3Error::RupCheckFailed);
                    }
                    conflict = true;
                }
                Some(u) => {
                    let slot = assign
                        .get_mut((u >> 1) as usize)
                        .ok_or(Gfc3Error::TermCycleOrOob)?;
                    *slot = if (u & 1) == 0 { 1 } else { 2 };
                }
            }
        }
        if !conflict {
            return Err(Gfc3Error::RupCheckFailed);
        }
        let slice = lits.get(..lc).ok_or(Gfc3Error::CapacityExceeded)?;
        self.push_clause(slice, 0)?;
        Ok(lc == 0)
    }

    fn exec_eq_chain(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        if sub5 > 1 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let target_tid = cur.read_pv4()?;
        let TermNode::Eq(lhs, rhs) = self.get_term(target_tid)? else {
            return Err(Gfc3Error::EqChainFailed);
        };
        let hops = cur.read_pv4()? as usize;
        if sub5 == 0 {
            let mut cur_t = lhs;
            for _ in 0..hops {
                charge(fuel, 1)?;
                let (a, b) = self.unit_eq(cur.read_pv4()?)?;
                if cur_t == a {
                    cur_t = b;
                } else if cur_t == b {
                    cur_t = a;
                } else {
                    return Err(Gfc3Error::EqChainFailed);
                }
            }
            if cur_t != rhs {
                return Err(Gfc3Error::EqChainFailed);
            }
        } else {
            let mut pairs = [(0u32, 0u32); CAP_STEP_LITS];
            let pair_len = match (self.get_term(lhs)?, self.get_term(rhs)?) {
                (TermNode::Not(a), TermNode::Not(b)) => {
                    *pairs.get_mut(0).ok_or(Gfc3Error::CapacityExceeded)? = (a, b);
                    1
                }
                (TermNode::Eq(a1, a2), TermNode::Eq(b1, b2))
                | (TermNode::Le(a1, a2), TermNode::Le(b1, b2))
                | (TermNode::Add(a1, a2), TermNode::Add(b1, b2)) => {
                    *pairs.get_mut(0).ok_or(Gfc3Error::CapacityExceeded)? = (a1, b1);
                    *pairs.get_mut(1).ok_or(Gfc3Error::CapacityExceeded)? = (a2, b2);
                    2
                }
                (
                    TermNode::MulConst {
                        coeff_idx: c1,
                        a: a1,
                    },
                    TermNode::MulConst {
                        coeff_idx: c2,
                        a: a2,
                    },
                ) => {
                    if self.get_const(c1)? != self.get_const(c2)? {
                        return Err(Gfc3Error::EqChainFailed);
                    }
                    *pairs.get_mut(0).ok_or(Gfc3Error::CapacityExceeded)? = (a1, a2);
                    1
                }
                (
                    TermNode::AdtProj {
                        ctor_tag: t1,
                        field_idx: f1,
                        arg: a1,
                    },
                    TermNode::AdtProj {
                        ctor_tag: t2,
                        field_idx: f2,
                        arg: a2,
                    },
                ) if t1 == t2 && f1 == f2 => {
                    *pairs.get_mut(0).ok_or(Gfc3Error::CapacityExceeded)? = (a1, a2);
                    1
                }
                (
                    TermNode::App {
                        fn_id: f1,
                        start: s1,
                        len: l1,
                    },
                    TermNode::App {
                        fn_id: f2,
                        start: s2,
                        len: l2,
                    },
                ) if f1 == f2 && l1 == l2 && (l1 as usize) <= CAP_STEP_LITS => {
                    let a1 = self.get_arg_slice(s1, l1)?;
                    let a2 = self.get_arg_slice(s2, l2)?;
                    for (dst, (&x, &y)) in pairs.iter_mut().zip(a1.iter().zip(a2.iter())) {
                        *dst = (x, y);
                    }
                    l1 as usize
                }
                (
                    TermNode::AdtCtor {
                        type_id: ty1,
                        ctor_tag: c1,
                        start: s1,
                        len: l1,
                    },
                    TermNode::AdtCtor {
                        type_id: ty2,
                        ctor_tag: c2,
                        start: s2,
                        len: l2,
                    },
                ) if ty1 == ty2 && c1 == c2 && l1 == l2 && (l1 as usize) <= CAP_STEP_LITS => {
                    let a1 = self.get_arg_slice(s1, l1)?;
                    let a2 = self.get_arg_slice(s2, l2)?;
                    for (dst, (&x, &y)) in pairs.iter_mut().zip(a1.iter().zip(a2.iter())) {
                        *dst = (x, y);
                    }
                    l1 as usize
                }
                _ => return Err(Gfc3Error::EqChainFailed),
            };
            if hops != pair_len {
                return Err(Gfc3Error::EqChainFailed);
            }
            for &(al, ar) in pairs.iter().take(pair_len) {
                charge(fuel, 1)?;
                let cid = cur.read_pv4()?;
                if cid == 0 {
                    if al != ar {
                        return Err(Gfc3Error::EqChainFailed);
                    }
                } else {
                    let (a, b) = self.unit_eq(cid)?;
                    if !((a == al && b == ar) || (a == ar && b == al)) {
                        return Err(Gfc3Error::EqChainFailed);
                    }
                }
            }
        }
        self.push_clause(&[target_tid << 1], 0)
    }

    fn exec_adt_rule(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        if sub5 > 1 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let lhs = cur.read_pv4()?;
        let rhs = cur.read_pv4()?;
        let lhs_node = self.get_term(lhs)?;
        let rhs_node = self.get_term(rhs)?;
        charge(fuel, 1)?;
        let (
            TermNode::AdtCtor {
                type_id: ty1,
                ctor_tag: c1,
                start: s1,
                len: l1,
            },
            TermNode::AdtCtor {
                type_id: ty2,
                ctor_tag: c2,
                start: s2,
                len: l2,
            },
        ) = (lhs_node, rhs_node)
        else {
            return Err(Gfc3Error::AdtRuleFailed);
        };
        if ty1 != ty2 {
            return Err(Gfc3Error::AdtRuleFailed);
        }
        let eq_parent = self
            .find_eq_term(lhs, rhs)
            .ok_or(Gfc3Error::AdtRuleFailed)?;
        if sub5 == 0 {
            if c1 == c2 {
                return Err(Gfc3Error::AdtRuleFailed);
            }
            self.push_clause(&[(eq_parent << 1) | 1], 0)
        } else {
            let field_idx = cur.read_pv4()? as usize;
            if c1 != c2 || l1 != l2 || field_idx >= l1 as usize {
                return Err(Gfc3Error::AdtRuleFailed);
            }
            let fl = self.get_arg(
                (s1 as usize)
                    .checked_add(field_idx)
                    .ok_or(Gfc3Error::AdtRuleFailed)?,
            )?;
            let fr = self.get_arg(
                (s2 as usize)
                    .checked_add(field_idx)
                    .ok_or(Gfc3Error::AdtRuleFailed)?,
            )?;
            let eq_field = self.find_eq_term(fl, fr).ok_or(Gfc3Error::AdtRuleFailed)?;
            self.push_clause(&[(eq_parent << 1) | 1, eq_field << 1], 0)
        }
    }

    fn exec_farkas(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<bool, Gfc3Error> {
        if sub5 > 1 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let pair_count = cur.read_pv4()? as usize;
        if pair_count == 0 {
            return Err(Gfc3Error::FarkasFailed);
        }
        let mut lf = LinearForm::new();
        for _ in 0..pair_count {
            charge(fuel, 1)?;
            let cid = cur.read_pv4()?;
            let coeff = I256::from_le_bytes(cur.read_bytes::<32>()?);
            if !coeff.is_pos() {
                return Err(Gfc3Error::FarkasNonPositiveCoeff);
            }
            let neg_coeff = coeff.checked_neg().ok_or(Gfc3Error::ArithmeticOverflow)?;
            let cl = self.get_clause(cid)?;
            let [lit] = *cl else {
                return Err(Gfc3Error::FarkasFailed);
            };
            let neg = (lit & 1) == 1;
            match self.get_term(lit >> 1)? {
                TermNode::Le(a, b) if !neg => {
                    self.accumulate_linear(a, coeff, &mut lf, fuel)?;
                    self.accumulate_linear(b, neg_coeff, &mut lf, fuel)?;
                }
                TermNode::Le(a, b) => {
                    self.accumulate_linear(b, coeff, &mut lf, fuel)?;
                    self.accumulate_linear(a, neg_coeff, &mut lf, fuel)?;
                    lf.add_const(coeff)?;
                }
                TermNode::Eq(a, b) if !neg => {
                    self.accumulate_linear(a, coeff, &mut lf, fuel)?;
                    self.accumulate_linear(b, neg_coeff, &mut lf, fuel)?;
                }
                _ => return Err(Gfc3Error::FarkasFailed),
            }
        }
        if sub5 == 0 {
            if !lf.all_vars_zero() || !lf.constant.is_pos() {
                return Err(Gfc3Error::FarkasFailed);
            }
            self.push_clause(&[], 0)?;
            Ok(true)
        } else {
            let out_tid = cur.read_pv4()?;
            let TermNode::Le(oa, ob) = self.get_term(out_tid)? else {
                return Err(Gfc3Error::FarkasFailed);
            };
            self.accumulate_linear(oa, I256::NEG_ONE, &mut lf, fuel)?;
            self.accumulate_linear(ob, I256::ONE, &mut lf, fuel)?;
            if !lf.all_vars_zero() || lf.constant.is_neg() {
                return Err(Gfc3Error::FarkasFailed);
            }
            self.push_clause(&[out_tid << 1], 0)?;
            Ok(false)
        }
    }

    fn exec_anti_taut(
        &self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        if sub5 != 0 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        #[derive(Copy, Clone, PartialEq, Eq)]
        enum Val {
            Unset,
            Bool(bool),
            Int(I256),
            AdtVar(u32),
            AdtCtor(u32),
        }
        let mut vals = [Val::Unset; CAP_TERMS];
        let assign_count = cur.read_pv4()? as usize;
        for _ in 0..assign_count {
            charge(fuel, 1)?;
            let var_tid = cur.read_pv4()?;
            let TermNode::Var { sort, .. } = self.get_term(var_tid)? else {
                return Err(Gfc3Error::AntiTautFailed);
            };
            let kind = cur.read_u8()?;
            let slot = vals
                .get_mut(var_tid as usize)
                .ok_or(Gfc3Error::TermCycleOrOob)?;
            if kind != sort || *slot != Val::Unset {
                return Err(Gfc3Error::AntiTautFailed);
            }
            *slot = match kind {
                0 => match cur.read_u8()? {
                    0 => Val::Bool(false),
                    1 => Val::Bool(true),
                    v => return Err(Gfc3Error::InvalidBoolConst(v)),
                },
                1 => Val::Int(I256::from_le_bytes(cur.read_bytes::<32>()?)),
                2 => Val::AdtVar(cur.read_pv4()?),
                k => return Err(Gfc3Error::InvalidSort(k)),
            };
        }
        for i in 0..self.term_count {
            charge(fuel, 1)?;
            let node = self.get_term(i as u32)?;
            let computed = match node {
                TermNode::BoolConst(b) => Val::Bool(b),
                TermNode::IntConst(ci) => Val::Int(self.get_const(ci)?),
                TermNode::Var { .. } => vals.get(i).copied().ok_or(Gfc3Error::TermCycleOrOob)?,
                TermNode::Not(a) => match vals.get(a as usize).copied() {
                    Some(Val::Bool(b)) => Val::Bool(!b),
                    _ => Val::Unset,
                },
                TermNode::Eq(a, b) => {
                    let va = vals
                        .get(a as usize)
                        .copied()
                        .ok_or(Gfc3Error::TermCycleOrOob)?;
                    let vb = vals
                        .get(b as usize)
                        .copied()
                        .ok_or(Gfc3Error::TermCycleOrOob)?;
                    let mut stack = [(va, vb); CAP_LIN_STACK];
                    let mut sp = 1usize;
                    let mut res = Some(true);
                    while sp > 0 {
                        sp -= 1;
                        charge(fuel, 1)?;
                        let pair = stack.get(sp).copied().ok_or(Gfc3Error::CapacityExceeded)?;
                        match pair {
                            (Val::Unset, _)
                            | (_, Val::Unset)
                            | (Val::AdtVar(_), Val::AdtCtor(_))
                            | (Val::AdtCtor(_), Val::AdtVar(_)) => {
                                res = None;
                                break;
                            }
                            (Val::Bool(x), Val::Bool(y)) => {
                                if x != y {
                                    res = Some(false);
                                    break;
                                }
                            }
                            (Val::Int(x), Val::Int(y)) => {
                                if x != y {
                                    res = Some(false);
                                    break;
                                }
                            }
                            (Val::AdtVar(x), Val::AdtVar(y)) => {
                                if x != y {
                                    res = Some(false);
                                    break;
                                }
                            }
                            (Val::AdtCtor(t1), Val::AdtCtor(t2)) if t1 == t2 => {}
                            (Val::AdtCtor(t1), Val::AdtCtor(t2)) => {
                                let (
                                    TermNode::AdtCtor {
                                        type_id: ty1,
                                        ctor_tag: c1,
                                        start: s1,
                                        len: l1,
                                    },
                                    TermNode::AdtCtor {
                                        type_id: ty2,
                                        ctor_tag: c2,
                                        start: s2,
                                        len: l2,
                                    },
                                ) = (self.get_term(t1)?, self.get_term(t2)?)
                                else {
                                    res = None;
                                    break;
                                };
                                if ty1 != ty2 || c1 != c2 || l1 != l2 {
                                    res = Some(false);
                                    break;
                                }
                                let a1 = self.get_arg_slice(s1, l1)?;
                                let a2 = self.get_arg_slice(s2, l2)?;
                                for (&x, &y) in a1.iter().zip(a2.iter()) {
                                    let slot =
                                        stack.get_mut(sp).ok_or(Gfc3Error::CapacityExceeded)?;
                                    let vx = vals
                                        .get(x as usize)
                                        .copied()
                                        .ok_or(Gfc3Error::TermCycleOrOob)?;
                                    let vy = vals
                                        .get(y as usize)
                                        .copied()
                                        .ok_or(Gfc3Error::TermCycleOrOob)?;
                                    *slot = (vx, vy);
                                    sp += 1;
                                }
                            }
                            _ => {
                                res = Some(false);
                                break;
                            }
                        }
                    }
                    res.map_or(Val::Unset, Val::Bool)
                }
                TermNode::Le(a, b) => {
                    match (vals.get(a as usize).copied(), vals.get(b as usize).copied()) {
                        (Some(Val::Int(x)), Some(Val::Int(y))) => Val::Bool(x <= y),
                        _ => Val::Unset,
                    }
                }
                TermNode::Add(a, b) => {
                    match (vals.get(a as usize).copied(), vals.get(b as usize).copied()) {
                        (Some(Val::Int(x)), Some(Val::Int(y))) => {
                            Val::Int(x.checked_add(y).ok_or(Gfc3Error::ArithmeticOverflow)?)
                        }
                        _ => Val::Unset,
                    }
                }
                TermNode::MulConst { coeff_idx, a } => match vals.get(a as usize).copied() {
                    Some(Val::Int(x)) => Val::Int(
                        self.get_const(coeff_idx)?
                            .checked_mul(x)
                            .ok_or(Gfc3Error::ArithmeticOverflow)?,
                    ),
                    _ => Val::Unset,
                },
                TermNode::AdtCtor { start, len, .. } => {
                    let args = self.get_arg_slice(start, len)?;
                    if args
                        .iter()
                        .all(|&a| vals.get(a as usize).copied().unwrap_or(Val::Unset) != Val::Unset)
                    {
                        Val::AdtCtor(i as u32)
                    } else {
                        Val::Unset
                    }
                }
                TermNode::App { .. } | TermNode::AdtProj { .. } => Val::Unset,
            };
            *vals.get_mut(i).ok_or(Gfc3Error::TermCycleOrOob)? = computed;
        }
        for meta in self.clauses.iter().take(self.input_clause_count) {
            if (meta.flags & CLAUSE_FLAG_IS_PREMISE) == 0 {
                continue;
            }
            let s = meta.start as usize;
            let e = s
                .checked_add(meta.len as usize)
                .ok_or(Gfc3Error::AntiTautFailed)?;
            let lits = self
                .clause_lits
                .get(s..e)
                .ok_or(Gfc3Error::AntiTautFailed)?;
            let sat = lits.iter().any(|&lit| {
                let want = (lit & 1) == 0;
                vals.get((lit >> 1) as usize).copied() == Some(Val::Bool(want))
            });
            if !sat {
                return Err(Gfc3Error::AntiTautFailed);
            }
        }
        Ok(())
    }

    fn exec_del(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        if sub5 != 0 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let n = cur.read_pv4()? as usize;
        for _ in 0..n {
            charge(fuel, 1)?;
            let cid = cur.read_pv4()?;
            let idx = cid.checked_sub(1).ok_or(Gfc3Error::InvalidClauseRef(cid))? as usize;
            if idx >= self.clause_count {
                return Err(Gfc3Error::InvalidClauseRef(cid));
            }
            let meta = self
                .clauses
                .get_mut(idx)
                .ok_or(Gfc3Error::InvalidClauseRef(cid))?;
            if !meta.alive {
                return Err(Gfc3Error::InvalidClauseRef(cid));
            }
            meta.alive = false;
        }
        Ok(())
    }

    fn exec_ext_call(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
        exts: &[ExtChecker],
        invoked_ext_mask: &mut u16,
    ) -> Result<bool, Gfc3Error> {
        if sub5 >= GFC3_MAX_EXT_SLOTS {
            return Err(Gfc3Error::InvalidExtSlot(sub5));
        }
        let arg_len = cur.read_pv4()? as usize;
        let args = cur.read_slice(arg_len)?;
        let out_lc = cur.read_pv4()? as usize;
        if out_lc > CAP_STEP_LITS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let mut out_lits = [0u32; CAP_STEP_LITS];
        for slot in out_lits.iter_mut().take(out_lc) {
            charge(fuel, 1)?;
            let lit = cur.read_pv4()?;
            self.check_lit(lit)?;
            *slot = lit;
        }
        let ext = exts
            .iter()
            .find(|e| e.slot_id == sub5)
            .ok_or(Gfc3Error::ExtCheckerMissing(sub5))?;
        let out_slice = out_lits.get(..out_lc).ok_or(Gfc3Error::CapacityExceeded)?;
        let digest = compute_ext_witness_digest(sub5, args, out_slice);
        charge(fuel, 1)?;
        if !(ext.checker)(fuel, sub5, &digest, args, out_slice) {
            return Err(Gfc3Error::ExtCheckFailed(sub5));
        }
        *invoked_ext_mask |= 1u16 << sub5;
        self.push_clause(out_slice, 0)?;
        Ok(out_lc == 0)
    }

    fn read_term_list(
        &self,
        cur: &mut Cursor<'_>,
        out: &mut [u32; CAP_STEP_LITS],
    ) -> Result<usize, Gfc3Error> {
        let count = cur.read_pv4()? as usize;
        if count > CAP_STEP_LITS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        for slot in out.iter_mut().take(count) {
            let t = cur.read_pv4()?;
            if (t as usize) >= self.term_count {
                return Err(Gfc3Error::TermCycleOrOob);
            }
            *slot = t;
        }
        Ok(count)
    }

    fn exec_res_cons(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
        res_cons_mask: &mut u8,
    ) -> Result<(), Gfc3Error> {
        if !matches!(sub5, 0x01 | 0x02 | 0x04) {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let mut in_terms = [0u32; CAP_STEP_LITS];
        let in_count = self.read_term_list(cur, &mut in_terms)?;
        let mut out_terms = [0u32; CAP_STEP_LITS];
        let out_count = self.read_term_list(cur, &mut out_terms)?;
        let budget_term = cur.read_pv4()?;
        if (budget_term as usize) >= self.term_count {
            return Err(Gfc3Error::TermCycleOrOob);
        }
        let proof_cid = cur.read_pv4()?;
        let cl = self.get_clause(proof_cid)?;
        let [lit] = *cl else {
            return Err(Gfc3Error::ResConsFailed);
        };
        if (lit & 1) != 0 {
            return Err(Gfc3Error::ResConsFailed);
        }
        let (lhs, rhs) = match self.get_term(lit >> 1)? {
            TermNode::Le(a, b) | TermNode::Eq(a, b) => (a, b),
            _ => return Err(Gfc3Error::ResConsFailed),
        };
        let mut lf = LinearForm::new();
        self.accumulate_linear(lhs, I256::ONE, &mut lf, fuel)?;
        self.accumulate_linear(rhs, I256::NEG_ONE, &mut lf, fuel)?;
        // Subtract expected obligation so `lf - target == const >= 0` proves `target <= lf <= 0`.
        match sub5 {
            0x01 => {
                self.accumulate_linear(budget_term, I256::ONE, &mut lf, fuel)?;
            }
            0x02 => {
                for &t in out_terms.iter().take(out_count) {
                    self.accumulate_linear(t, I256::NEG_ONE, &mut lf, fuel)?;
                }
                for &t in in_terms.iter().take(in_count) {
                    self.accumulate_linear(t, I256::ONE, &mut lf, fuel)?;
                }
                self.accumulate_linear(budget_term, I256::ONE, &mut lf, fuel)?;
            }
            0x04 => {
                for &t in out_terms.iter().take(out_count) {
                    self.accumulate_linear(t, I256::NEG_ONE, &mut lf, fuel)?;
                }
                self.accumulate_linear(budget_term, I256::ONE, &mut lf, fuel)?;
            }
            _ => return Err(Gfc3Error::InvalidStepSub5(sub5)),
        }
        if !lf.all_vars_zero() || lf.constant.is_neg() {
            return Err(Gfc3Error::ResConsFailed);
        }
        *res_cons_mask |= sub5;
        self.push_clause(&[lit], 0)
    }
}

/// Verifies a `GFC3-v1 Raw` proof with zero extensions registered (fail-closed on `EXT_CALL`).
///
/// # Errors
///
/// Returns a [`Gfc3Error`] if header parsing, digest commitment, fuel quota, term/clause
/// well-formedness, step verification, empty-clause derivation, or anti-tautology checks fail.
pub fn verify_gfc3(input: &[u8], artifact_sha256: &[u8; 32]) -> Result<Gfc3Verdict, Gfc3Error> {
    crate::gfc3_kernel::verify_gfc3_core(
        input,
        artifact_sha256,
        crate::gfc3_kernel::ExtSlotDispatch::DenyAll,
    )
}

/// Verifies a `GFC3-v1 Raw` proof with optional `ABI-S3` extension checkers injected.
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
    let hdr = Gfc3Header::parse(input)?;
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
    let mut cur = Cursor::new(payload);
    let mut st = State::new();

    st.parse_section1(&mut cur, &mut fuel)?;
    let sec1_end = cur.pos;
    st.parse_section2(&mut cur, &mut fuel)?;
    let sec2_end = cur.pos;

    let sec1 = payload.get(..sec1_end).ok_or(Gfc3Error::TruncatedPayload)?;
    let sec2 = payload
        .get(sec1_end..sec2_end)
        .ok_or(Gfc3Error::TruncatedPayload)?;
    let sec3 = payload.get(sec2_end..).ok_or(Gfc3Error::TruncatedPayload)?;

    let vc_sha256 = compute_vc_sha256(sec1, sec2);
    let header_prefix = hdr.prefix_bytes();
    let computed_cert_sha256 =
        compute_cert_sha256(artifact_sha256, &header_prefix, &vc_sha256, sec3);
    if !digests_equal(&computed_cert_sha256, &hdr.payload_sha256) {
        return Err(Gfc3Error::TargetDigestMismatch);
    }

    let mut derived_empty = false;
    let mut seen_anti_taut = false;
    let mut invoked_ext_mask = 0u16;
    let mut res_cons_mask = 0u8;
    let mut steps_executed = 0u32;

    while cur.remaining() > 0 {
        charge(&mut fuel, 1)?;
        steps_executed = steps_executed.saturating_add(1);
        let tag = cur.read_u8()?;
        let op = tag >> 5;
        let sub5 = tag & 0x1F;
        match op {
            OP_RUP_ADD => {
                if st.exec_rup(&mut cur, sub5, &mut fuel)? {
                    derived_empty = true;
                }
            }
            OP_EQ_CHAIN => st.exec_eq_chain(&mut cur, sub5, &mut fuel)?,
            OP_ADT_RULE => st.exec_adt_rule(&mut cur, sub5, &mut fuel)?,
            OP_FARKAS_I256 => {
                if st.exec_farkas(&mut cur, sub5, &mut fuel)? {
                    derived_empty = true;
                }
            }
            OP_ANTI_TAUT => {
                st.exec_anti_taut(&mut cur, sub5, &mut fuel)?;
                seen_anti_taut = true;
            }
            OP_DEL => st.exec_del(&mut cur, sub5, &mut fuel)?,
            OP_EXT_CALL => {
                if st.exec_ext_call(&mut cur, sub5, &mut fuel, exts, &mut invoked_ext_mask)? {
                    derived_empty = true;
                }
            }
            OP_RES_CONS => st.exec_res_cons(&mut cur, sub5, &mut fuel, &mut res_cons_mask)?,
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
