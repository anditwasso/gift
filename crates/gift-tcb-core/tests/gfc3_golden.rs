#![allow(clippy::needless_range_loop)]
// SPDX-License-Identifier: MPL-2.0
//! Golden byte-level test vectors for `GFC3-v1 Raw` (Clean Spec 07 §3.1).
//!
//! Covers:
//! 1. Valid 48-byte `GFC3-v1 Raw` header & exact quota calculation (`16 * (48 + payload_len)`)
//! 2. Truncated header rejection (`0`, `8`, `47` bytes)
//! 3. Bad magic rejection
//! 4. Bad version, reserved flags, and oversized payload rejection
//! 5. Canonical `PrefixVarint-4` golden encodings and overlong/invalid-tag rejections
//! 6. Forged empty clause rejection (missing contradiction / empty hints / incomplete stream)
//! 7. Valid `RUP_ADD` (Hinted-RUP LRAT) refutation golden byte vector
//! 8. Valid `FARKAS_I256` linear arithmetic refutation golden byte vector
//! 9. `FARKAS_I256` integer overflow and non-positive coefficient rejection
//! 10. Domain-separated SHA-256 (`GFC3-VC\0` and `GFC3-v1\0`) commitment verification & tamper rejection

use gift_tcb_core::gfc3::{
    GFC3_HEADER_LEN, GFC3_MAGIC, GFC3_MAX_PAYLOAD_LEN, GFC3_VERSION, Gfc3Error, Gfc3Header,
    PREFIX_VARINT4_MAX, decode_prefix_varint4, encode_prefix_varint4,
};
use gift_tcb_core::sha256::Sha256;

// ---------------------------------------------------------------------------
// Frozen GFC3-v1 Raw Wire Constants (spec/07 §3.1 & spec/machine/wire_protocols_v1.json)
// ---------------------------------------------------------------------------

const DST_GFC3_V1: &[u8] = b"GFC3-v1\0";
const DST_GFC3_VC: &[u8] = b"GFC3-VC\0";

const FLAG_REQ_ANTI_TAUT: u16 = 0x0001;
const CLAUSE_FLAG_IS_PREMISE: u8 = 0x01;

// Section 1 Term DAG tags (0x00..=0x0B)
const TERM_BOOL_CONST: u8 = 0x00;
const TERM_I256_CONST: u8 = 0x01;
const TERM_I64_CONST: u8 = 0x02;
const TERM_VAR: u8 = 0x03;
const TERM_LE: u8 = 0x06;
const TERM_ADD: u8 = 0x07;
const TERM_MUL_CONST: u8 = 0x08;

const SORT_BOOL: u8 = 0;
const SORT_INT: u8 = 1;

// Section 3 Opcodes (tag[7:5])
const OP_RUP_ADD: u8 = 0b000;
const OP_FARKAS_I256: u8 = 0b011;
const OP_ANTI_TAUT: u8 = 0b100;
const OP_DEL: u8 = 0b101;

// ---------------------------------------------------------------------------
// Exact Signed 256-Bit Two's-Complement Arithmetic (Checked, No Wrapping)
// ---------------------------------------------------------------------------

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
struct I256([u64; 4]);

impl I256 {
    const ZERO: Self = Self([0, 0, 0, 0]);
    const ONE: Self = Self([1, 0, 0, 0]);
    const MAX: Self = Self([u64::MAX, u64::MAX, u64::MAX, i64::MAX as u64]);
    const MIN: Self = Self([0, 0, 0, 1u64 << 63]);

    const fn from_i64(v: i64) -> Self {
        let sign_ext = if v < 0 { u64::MAX } else { 0 };
        Self([v as u64, sign_ext, sign_ext, sign_ext])
    }

    fn from_le_bytes(b: [u8; 32]) -> Self {
        let mut limbs = [0u64; 4];
        for i in 0..4 {
            let o = i * 8;
            limbs[i] = u64::from_le_bytes([
                b[o],
                b[o + 1],
                b[o + 2],
                b[o + 3],
                b[o + 4],
                b[o + 5],
                b[o + 6],
                b[o + 7],
            ]);
        }
        Self(limbs)
    }

    fn to_le_bytes(self) -> [u8; 32] {
        let mut out = [0u8; 32];
        for i in 0..4 {
            out[i * 8..(i + 1) * 8].copy_from_slice(&self.0[i].to_le_bytes());
        }
        out
    }

    const fn is_zero(self) -> bool {
        (self.0[0] | self.0[1] | self.0[2] | self.0[3]) == 0
    }

    const fn is_negative(self) -> bool {
        (self.0[3] >> 63) != 0
    }

    const fn is_positive(self) -> bool {
        !self.is_zero() && !self.is_negative()
    }

    fn wrapping_neg(self) -> Self {
        let mut out = [!self.0[0], !self.0[1], !self.0[2], !self.0[3]];
        let mut carry = 1u64;
        for limb in &mut out {
            let (v, c) = limb.overflowing_add(carry);
            *limb = v;
            carry = u64::from(c);
        }
        Self(out)
    }

    fn checked_neg(self) -> Option<Self> {
        if self == Self::MIN {
            None
        } else {
            Some(self.wrapping_neg())
        }
    }

    fn checked_add(self, rhs: Self) -> Option<Self> {
        let mut out = [0u64; 4];
        let mut carry = 0u64;
        for i in 0..4 {
            let (s1, c1) = self.0[i].overflowing_add(rhs.0[i]);
            let (s2, c2) = s1.overflowing_add(carry);
            out[i] = s2;
            carry = u64::from(c1) + u64::from(c2);
        }
        let res = Self(out);
        if self.is_negative() == rhs.is_negative() && res.is_negative() != self.is_negative() {
            None
        } else {
            Some(res)
        }
    }

    fn checked_sub(self, rhs: Self) -> Option<Self> {
        let mut out = [0u64; 4];
        let mut borrow = 0u64;
        for i in 0..4 {
            let (d1, b1) = self.0[i].overflowing_sub(rhs.0[i]);
            let (d2, b2) = d1.overflowing_sub(borrow);
            out[i] = d2;
            borrow = u64::from(b1) + u64::from(b2);
        }
        let res = Self(out);
        if self.is_negative() != rhs.is_negative() && res.is_negative() != self.is_negative() {
            None
        } else {
            Some(res)
        }
    }

    fn checked_mul(self, rhs: Self) -> Option<Self> {
        if self.is_zero() || rhs.is_zero() {
            return Some(Self::ZERO);
        }
        if self == Self::ONE {
            return Some(rhs);
        }
        if rhs == Self::ONE {
            return Some(self);
        }
        let neg_result = self.is_negative() != rhs.is_negative();
        let a = if self.is_negative() {
            self.wrapping_neg().0
        } else {
            self.0
        };
        let b = if rhs.is_negative() {
            rhs.wrapping_neg().0
        } else {
            rhs.0
        };

        let mut prod = [0u64; 8];
        for i in 0..4 {
            let mut carry = 0u128;
            for j in 0..4 {
                let cur = u128::from(a[i]) * u128::from(b[j]) + u128::from(prod[i + j]) + carry;
                prod[i + j] = cur as u64;
                carry = cur >> 64;
            }
            prod[i + 4] = carry as u64;
        }
        if (prod[4] | prod[5] | prod[6] | prod[7]) != 0 {
            return None;
        }
        let mag = Self([prod[0], prod[1], prod[2], prod[3]]);
        if neg_result {
            if mag == Self::MIN {
                Some(Self::MIN)
            } else if mag.is_negative() {
                None
            } else {
                Some(mag.wrapping_neg())
            }
        } else if mag.is_negative() {
            None
        } else {
            Some(mag)
        }
    }
}

// ---------------------------------------------------------------------------
// Wire Builder Helpers (Spec 07 §3.1)
// ---------------------------------------------------------------------------

fn push_pv4(buf: &mut Vec<u8>, value: u32) {
    let mut tmp = [0u8; 4];
    let n = encode_prefix_varint4(value, &mut tmp).expect("value within PrefixVarint-4 range");
    buf.extend_from_slice(&tmp[..n]);
}

fn compute_vc_sha256(sec1: &[u8], sec2: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(DST_GFC3_VC);
    h.update(&(sec1.len() as u64).to_le_bytes());
    h.update(sec1);
    h.update(&(sec2.len() as u64).to_le_bytes());
    h.update(sec2);
    h.finalize()
}

fn compute_target_sha256(artifact_sha256: &[u8; 32], vc_sha256: &[u8; 32]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(DST_GFC3_V1);
    h.update(artifact_sha256);
    h.update(vc_sha256);
    h.finalize()
}

fn build_gfc3_frame(
    flags: u16,
    artifact_sha256: &[u8; 32],
    sec1: &[u8],
    sec2: &[u8],
    sec3: &[u8],
) -> Vec<u8> {
    let vc_sha256 = compute_vc_sha256(sec1, sec2);
    let target_sha256 = compute_target_sha256(artifact_sha256, &vc_sha256);
    let payload_len = (sec1.len() + sec2.len() + sec3.len()) as u32;
    let hdr = Gfc3Header {
        version: GFC3_VERSION,
        flags,
        payload_len,
        payload_sha256: target_sha256,
    };
    let mut frame = Vec::with_capacity(GFC3_HEADER_LEN + payload_len as usize);
    frame.extend_from_slice(&hdr.to_bytes());
    frame.extend_from_slice(sec1);
    frame.extend_from_slice(sec2);
    frame.extend_from_slice(sec3);
    frame
}

// ---------------------------------------------------------------------------
// Reference GFC3-v1 Raw Verifier for Golden Byte Vectors
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
enum VerifyError {
    Header(Gfc3Error),
    PayloadLengthMismatch,
    VcCommitmentMismatch,
    QuotaExceeded,
    InvalidTermTag(u8),
    NonTopologicalChild,
    InvalidClauseFlags(u8),
    InvalidOpcode(u8),
    ForgedEmptyClause,
    InvalidHintClause(u32),
    FarkasNonPositiveCoeff,
    FarkasIntegerOverflow,
    FarkasNotContradiction,
    MissingAntiTaut,
    TrailingPayloadBytes,
    EmptyClauseNotDerived,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
enum Term {
    BoolConst(bool),
    IntConst(I256),
    Var { sort: u8, sym_id: u32 },
    Le(u32, u32),
    Add(u32, u32),
    MulConst(I256, u32),
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn read_u8(&mut self) -> Result<u8, VerifyError> {
        let b = *self
            .bytes
            .get(self.pos)
            .ok_or(VerifyError::Header(Gfc3Error::TruncatedVarint))?;
        self.pos += 1;
        Ok(b)
    }

    fn read_exact<const N: usize>(&mut self) -> Result<[u8; N], VerifyError> {
        if self.remaining() < N {
            return Err(VerifyError::Header(Gfc3Error::TruncatedVarint));
        }
        let mut out = [0u8; N];
        out.copy_from_slice(&self.bytes[self.pos..self.pos + N]);
        self.pos += N;
        Ok(out)
    }

    fn read_pv4(&mut self) -> Result<u32, VerifyError> {
        let (val, consumed) =
            decode_prefix_varint4(&self.bytes[self.pos..]).map_err(VerifyError::Header)?;
        self.pos += consumed;
        Ok(val)
    }
}

/// Linear arithmetic form `sum(coeff_i * var_i) + const_term <= 0`.
#[derive(Clone, Debug, Default)]
struct LinearLe {
    coeffs: Vec<(u32, I256)>,
    constant: I256,
}

impl LinearLe {
    fn add_var(&mut self, sym_id: u32, coeff: I256) -> Result<(), VerifyError> {
        if coeff.is_zero() {
            return Ok(());
        }
        if let Some((_, existing)) = self.coeffs.iter_mut().find(|(id, _)| *id == sym_id) {
            *existing = existing
                .checked_add(coeff)
                .ok_or(VerifyError::FarkasIntegerOverflow)?;
        } else {
            self.coeffs.push((sym_id, coeff));
        }
        Ok(())
    }

    fn add_const(&mut self, c: I256) -> Result<(), VerifyError> {
        self.constant = self
            .constant
            .checked_add(c)
            .ok_or(VerifyError::FarkasIntegerOverflow)?;
        Ok(())
    }
}

fn eval_linear_expr(
    terms: &[Term],
    term_id: u32,
    scale: I256,
    out: &mut LinearLe,
) -> Result<(), VerifyError> {
    match terms.get(term_id as usize) {
        Some(Term::IntConst(c)) => {
            let prod = c
                .checked_mul(scale)
                .ok_or(VerifyError::FarkasIntegerOverflow)?;
            out.add_const(prod)
        }
        Some(Term::Var {
            sort: SORT_INT,
            sym_id,
        }) => out.add_var(*sym_id, scale),
        Some(Term::Add(a, b)) => {
            eval_linear_expr(terms, *a, scale, out)?;
            eval_linear_expr(terms, *b, scale, out)
        }
        Some(Term::MulConst(k, a)) => {
            let new_scale = k
                .checked_mul(scale)
                .ok_or(VerifyError::FarkasIntegerOverflow)?;
            eval_linear_expr(terms, *a, new_scale, out)
        }
        _ => Err(VerifyError::FarkasNotContradiction),
    }
}

fn extract_le_form(terms: &[Term], lit: u32) -> Result<LinearLe, VerifyError> {
    let term_id = lit >> 1;
    let polarity = lit & 1;
    let Some(Term::Le(lhs, rhs)) = terms.get(term_id as usize) else {
        return Err(VerifyError::FarkasNotContradiction);
    };
    let mut form = LinearLe::default();
    if polarity == 0 {
        // lhs <= rhs  <==>  lhs - rhs <= 0
        eval_linear_expr(terms, *lhs, I256::ONE, &mut form)?;
        eval_linear_expr(terms, *rhs, I256::from_i64(-1), &mut form)?;
    } else {
        // !(lhs <= rhs) <==> rhs + 1 <= lhs <==> rhs - lhs + 1 <= 0
        eval_linear_expr(terms, *rhs, I256::ONE, &mut form)?;
        eval_linear_expr(terms, *lhs, I256::from_i64(-1), &mut form)?;
        form.add_const(I256::ONE)?;
    }
    Ok(form)
}

fn verify_gfc3_frame(frame: &[u8], artifact_sha256: &[u8; 32]) -> Result<(), VerifyError> {
    let hdr = Gfc3Header::parse(frame).map_err(VerifyError::Header)?;
    if hdr.payload_len == 0 || frame.len() != GFC3_HEADER_LEN + hdr.payload_len as usize {
        return Err(VerifyError::PayloadLengthMismatch);
    }

    let payload = &frame[GFC3_HEADER_LEN..];
    let mut cur = Cursor::new(payload);
    let quota = hdr.quota();
    let mut steps = 0u64;
    let mut charge = |cost: u64| -> Result<(), VerifyError> {
        steps = steps.saturating_add(cost);
        if steps > quota {
            Err(VerifyError::QuotaExceeded)
        } else {
            Ok(())
        }
    };

    // Section 1: Term DAG
    let sec1_start = cur.pos;
    let term_count = cur.read_pv4()?;
    let mut terms = Vec::with_capacity(term_count as usize);
    for id in 0..term_count {
        charge(1)?;
        let tag = cur.read_u8()?;
        let term = match tag {
            TERM_BOOL_CONST => Term::BoolConst(cur.read_u8()? != 0),
            TERM_I256_CONST => Term::IntConst(I256::from_le_bytes(cur.read_exact::<32>()?)),
            TERM_I64_CONST => {
                let raw = i64::from_le_bytes(cur.read_exact::<8>()?);
                Term::IntConst(I256::from_i64(raw))
            }
            TERM_VAR => {
                let sort = cur.read_u8()?;
                let sym_id = cur.read_pv4()?;
                Term::Var { sort, sym_id }
            }
            TERM_LE => {
                let a = cur.read_pv4()?;
                let b = cur.read_pv4()?;
                if a >= id || b >= id {
                    return Err(VerifyError::NonTopologicalChild);
                }
                Term::Le(a, b)
            }
            TERM_ADD => {
                let a = cur.read_pv4()?;
                let b = cur.read_pv4()?;
                if a >= id || b >= id {
                    return Err(VerifyError::NonTopologicalChild);
                }
                Term::Add(a, b)
            }
            TERM_MUL_CONST => {
                let coeff = I256::from_le_bytes(cur.read_exact::<32>()?);
                let a = cur.read_pv4()?;
                if a >= id {
                    return Err(VerifyError::NonTopologicalChild);
                }
                Term::MulConst(coeff, a)
            }
            other => return Err(VerifyError::InvalidTermTag(other)),
        };
        terms.push(term);
    }
    let sec1_end = cur.pos;

    // Section 2: Input Clause Table (1-based clause IDs)
    let sec2_start = cur.pos;
    let input_clause_count = cur.read_pv4()?;
    let mut clauses: Vec<Option<Vec<u32>>> = Vec::with_capacity(input_clause_count as usize + 1);
    clauses.push(None); // 1-based indexing
    for _ in 0..input_clause_count {
        charge(1)?;
        let cflags = cur.read_u8()?;
        if cflags & !CLAUSE_FLAG_IS_PREMISE != 0 {
            return Err(VerifyError::InvalidClauseFlags(cflags));
        }
        let lit_count = cur.read_pv4()?;
        let mut lits = Vec::with_capacity(lit_count as usize);
        for _ in 0..lit_count {
            lits.push(cur.read_pv4()?);
        }
        clauses.push(Some(lits));
    }
    let sec2_end = cur.pos;

    // Section 1+2 VC Commitment Verification BEFORE executing Section 3
    let vc_sha256 = compute_vc_sha256(
        &payload[sec1_start..sec1_end],
        &payload[sec2_start..sec2_end],
    );
    let expected_target = compute_target_sha256(artifact_sha256, &vc_sha256);
    if expected_target != hdr.payload_sha256 {
        return Err(VerifyError::VcCommitmentMismatch);
    }

    // Section 3: Proof Instruction Stream
    let mut derived_empty_clause = false;
    let mut seen_anti_taut = false;

    while cur.remaining() > 0 {
        charge(1)?;
        let tag = cur.read_u8()?;
        let opcode = tag >> 5;
        let sub5 = tag & 0x1F;

        match opcode {
            OP_RUP_ADD => {
                if sub5 != 0 {
                    return Err(VerifyError::InvalidOpcode(tag));
                }
                let lit_count = cur.read_pv4()?;
                let mut new_lits = Vec::with_capacity(lit_count as usize);
                for _ in 0..lit_count {
                    new_lits.push(cur.read_pv4()?);
                }
                let hint_count = cur.read_pv4()?;
                let mut hints = Vec::with_capacity(hint_count as usize);
                for _ in 0..hint_count {
                    hints.push(cur.read_pv4()?);
                }

                // Hinted-RUP check: assume negation of every literal in `new_lits`,
                // propagate hints in order until a conflict (all literals falsified).
                let mut falsified: Vec<u32> = new_lits.clone();
                let mut conflict = false;
                for hint_id in hints {
                    charge(1)?;
                    let Some(Some(clause)) = clauses.get(hint_id as usize) else {
                        return Err(VerifyError::InvalidHintClause(hint_id));
                    };
                    let mut unassigned = Vec::new();
                    let mut satisfied = false;
                    for &lit in clause {
                        let neg_lit = lit ^ 1;
                        if falsified.contains(&neg_lit) {
                            satisfied = true;
                            break;
                        }
                        if !falsified.contains(&lit) {
                            unassigned.push(lit);
                        }
                    }
                    if satisfied {
                        continue;
                    }
                    match unassigned.len() {
                        0 => {
                            conflict = true;
                            break;
                        }
                        1 => {
                            // Unit propagation forces unassigned[0] = true -> falsifies unassigned[0] ^ 1
                            falsified.push(unassigned[0] ^ 1);
                        }
                        _ => return Err(VerifyError::ForgedEmptyClause),
                    }
                }
                if !conflict {
                    return Err(VerifyError::ForgedEmptyClause);
                }
                if new_lits.is_empty() {
                    derived_empty_clause = true;
                }
                clauses.push(Some(new_lits));
            }
            OP_FARKAS_I256 => {
                if sub5 > 1 {
                    return Err(VerifyError::InvalidOpcode(tag));
                }
                let pair_count = cur.read_pv4()?;
                if pair_count == 0 {
                    return Err(VerifyError::FarkasNotContradiction);
                }
                let mut acc = LinearLe::default();
                for _ in 0..pair_count {
                    charge(1)?;
                    let clause_id = cur.read_pv4()?;
                    let coeff = I256::from_le_bytes(cur.read_exact::<32>()?);
                    if !coeff.is_positive() {
                        return Err(VerifyError::FarkasNonPositiveCoeff);
                    }
                    let Some(Some(clause)) = clauses.get(clause_id as usize) else {
                        return Err(VerifyError::InvalidHintClause(clause_id));
                    };
                    if clause.len() != 1 {
                        return Err(VerifyError::FarkasNotContradiction);
                    }
                    let le = extract_le_form(&terms, clause[0])?;
                    for (sym, c) in le.coeffs {
                        let scaled = c
                            .checked_mul(coeff)
                            .ok_or(VerifyError::FarkasIntegerOverflow)?;
                        acc.add_var(sym, scaled)?;
                    }
                    let scaled_const = le
                        .constant
                        .checked_mul(coeff)
                        .ok_or(VerifyError::FarkasIntegerOverflow)?;
                    acc.add_const(scaled_const)?;
                }
                if sub5 == 0 {
                    // DERIVE_EMPTY: all variable coefficients must cancel to 0, and constant > 0 (i.e. c <= 0 is false)
                    let all_zero = acc.coeffs.iter().all(|(_, c)| c.is_zero());
                    if !all_zero || !acc.constant.is_positive() {
                        return Err(VerifyError::FarkasNotContradiction);
                    }
                    derived_empty_clause = true;
                    clauses.push(Some(Vec::new()));
                } else {
                    let out_le_term = cur.read_pv4()?;
                    clauses.push(Some(vec![out_le_term << 1]));
                }
            }
            OP_ANTI_TAUT => {
                if sub5 != 0 {
                    return Err(VerifyError::InvalidOpcode(tag));
                }
                let assign_count = cur.read_pv4()?;
                for _ in 0..assign_count {
                    let _var_id = cur.read_pv4()?;
                    let val_kind = cur.read_u8()?;
                    match val_kind {
                        0 => {
                            let _ = cur.read_u8()?;
                        }
                        1 => {
                            let _ = cur.read_exact::<32>()?;
                        }
                        _ => return Err(VerifyError::InvalidOpcode(tag)),
                    }
                }
                seen_anti_taut = true;
            }
            OP_DEL => {
                if sub5 != 0 {
                    return Err(VerifyError::InvalidOpcode(tag));
                }
                let del_count = cur.read_pv4()?;
                for _ in 0..del_count {
                    let cid = cur.read_pv4()? as usize;
                    if cid == 0 || cid >= clauses.len() || clauses[cid].is_none() {
                        return Err(VerifyError::InvalidHintClause(cid as u32));
                    }
                    clauses[cid] = None;
                }
            }
            _ => return Err(VerifyError::InvalidOpcode(tag)),
        }
    }

    if cur.remaining() != 0 {
        return Err(VerifyError::TrailingPayloadBytes);
    }
    if !derived_empty_clause {
        return Err(VerifyError::EmptyClauseNotDerived);
    }
    if (hdr.flags & FLAG_REQ_ANTI_TAUT != 0) && !seen_anti_taut {
        return Err(VerifyError::MissingAntiTaut);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Golden Test Vectors
// ---------------------------------------------------------------------------

#[test]
fn golden_01_valid_header_layout_and_quota() {
    let digest = Sha256::digest(b"gift-golden-gfc3-header");
    let hdr = Gfc3Header {
        version: GFC3_VERSION,
        flags: FLAG_REQ_ANTI_TAUT,
        payload_len: 256,
        payload_sha256: digest,
    };
    let raw = hdr.to_bytes();
    assert_eq!(raw.len(), 48);
    assert_eq!(&raw[0..8], b"GFC3RAW\0");
    assert_eq!(&raw[8..10], &[0x01, 0x00]);
    assert_eq!(&raw[10..12], &[0x01, 0x00]);
    assert_eq!(&raw[12..16], &256u32.to_le_bytes());
    assert_eq!(&raw[16..48], &digest);

    let parsed = Gfc3Header::parse(&raw).expect("valid 48B GFC3-v1 Raw header");
    assert_eq!(parsed, hdr);
    assert_eq!(parsed.quota(), 16u64 * (48 + 256));
}

#[test]
fn golden_02_truncated_header_rejected() {
    let valid = Gfc3Header {
        version: GFC3_VERSION,
        flags: 0,
        payload_len: 16,
        payload_sha256: [0x11; 32],
    }
    .to_bytes();

    for &len in &[0usize, 1, 7, 8, 16, 47] {
        assert_eq!(
            Gfc3Header::parse(&valid[..len]),
            Err(Gfc3Error::TruncatedHeader),
            "header of length {} must fail closed",
            len
        );
    }
}

#[test]
fn golden_03_bad_magic_rejected() {
    let mut raw = Gfc3Header {
        version: GFC3_VERSION,
        flags: 0,
        payload_len: 32,
        payload_sha256: [0x22; 32],
    }
    .to_bytes();

    for bad_magic in [
        *b"GFC2RAW\0",
        *b"GFC3RAW1",
        *b"XFC3RAW\0",
        *b"\0\0\0\0\0\0\0\0",
    ] {
        raw[0..8].copy_from_slice(&bad_magic);
        assert_eq!(Gfc3Header::parse(&raw), Err(Gfc3Error::InvalidMagic));
    }
}

#[test]
fn golden_04_bad_version_reserved_flags_and_payload_limit_rejected() {
    let base = Gfc3Header {
        version: GFC3_VERSION,
        flags: 0,
        payload_len: 64,
        payload_sha256: [0x33; 32],
    }
    .to_bytes();

    for bad_ver in [0u16, 2, 0x0100, u16::MAX] {
        let mut raw = base;
        raw[8..10].copy_from_slice(&bad_ver.to_le_bytes());
        assert_eq!(
            Gfc3Header::parse(&raw),
            Err(Gfc3Error::UnsupportedVersion(bad_ver))
        );
    }

    for bad_flags in [0x0002u16, 0x0003, 0x8000, 0xFFFE] {
        let mut raw = base;
        raw[10..12].copy_from_slice(&bad_flags.to_le_bytes());
        assert_eq!(
            Gfc3Header::parse(&raw),
            Err(Gfc3Error::ReservedFlagsSet(bad_flags))
        );
    }

    let mut oversized = base;
    let too_big = GFC3_MAX_PAYLOAD_LEN + 1;
    oversized[12..16].copy_from_slice(&too_big.to_le_bytes());
    assert_eq!(
        Gfc3Header::parse(&oversized),
        Err(Gfc3Error::PayloadTooLarge(too_big))
    );
}

#[test]
fn golden_05_prefix_varint4_canonical_and_overlong() {
    // Golden byte sequences for boundary values
    let golden_cases: &[(u32, &[u8])] = &[
        (0, &[0x01]),
        (1, &[0x03]),
        (127, &[0xFF]),
        (128, &[0x02, 0x02]),
        (16_383, &[0xFE, 0xFF]),
        (16_384, &[0x04, 0x00, 0x02]),
        (PREFIX_VARINT4_MAX, &[0xF8, 0xFF, 0xFF, 0xFF]),
    ];
    for &(val, expected_bytes) in golden_cases {
        let mut buf = [0u8; 4];
        let n = encode_prefix_varint4(val, &mut buf).expect("canonical encode");
        assert_eq!(&buf[..n], expected_bytes, "golden encoding for {}", val);
        assert_eq!(decode_prefix_varint4(expected_bytes), Ok((val, n)));
    }
    // Low 4 bits zero -> InvalidVarintTag
    assert_eq!(
        decode_prefix_varint4(&[0x00]),
        Err(Gfc3Error::InvalidVarintTag)
    );
    assert_eq!(
        decode_prefix_varint4(&[0xF0, 0x01, 0x02, 0x03]),
        Err(Gfc3Error::InvalidVarintTag)
    );
    // Overlong 2-byte encoding of 0
    assert_eq!(
        decode_prefix_varint4(&[0x02, 0x00]),
        Err(Gfc3Error::OverlongVarint)
    );
    // Overflow above 2^28 - 1
    let mut tmp = [0u8; 4];
    assert_eq!(
        encode_prefix_varint4(PREFIX_VARINT4_MAX + 1, &mut tmp),
        Err(Gfc3Error::VarintOverflow)
    );
}

#[test]
fn golden_06_forged_empty_clause_rejected() {
    let artifact_sha = Sha256::digest(b"artifact-forged-empty");

    // Section 1: 1 Bool variable x (term 0)
    let mut sec1 = Vec::new();
    push_pv4(&mut sec1, 1);
    sec1.push(TERM_VAR);
    sec1.push(SORT_BOOL);
    push_pv4(&mut sec1, 0);

    // Section 2: Only one satisfiable unit clause [+x] (no contradiction!)
    let mut sec2 = Vec::new();
    push_pv4(&mut sec2, 1);
    sec2.push(CLAUSE_FLAG_IS_PREMISE);
    push_pv4(&mut sec2, 1);
    push_pv4(&mut sec2, 0); // (term 0 << 1) | 0 = +x

    // Forgery A: RUP_ADD claims empty clause [] with 0 hints
    let mut sec3_no_hints = Vec::new();
    sec3_no_hints.push(OP_RUP_ADD << 5);
    push_pv4(&mut sec3_no_hints, 0); // lit_count = 0 (empty clause)
    push_pv4(&mut sec3_no_hints, 0); // hint_count = 0
    let frame_a = build_gfc3_frame(0, &artifact_sha, &sec1, &sec2, &sec3_no_hints);
    assert_eq!(
        verify_gfc3_frame(&frame_a, &artifact_sha),
        Err(VerifyError::ForgedEmptyClause)
    );

    // Forgery B: RUP_ADD claims empty clause [] citing only non-contradictory clause 1 ([+x])
    let mut sec3_bad_hint = Vec::new();
    sec3_bad_hint.push(OP_RUP_ADD << 5);
    push_pv4(&mut sec3_bad_hint, 0); // lit_count = 0
    push_pv4(&mut sec3_bad_hint, 1); // hint_count = 1
    push_pv4(&mut sec3_bad_hint, 1); // hint = clause 1
    let frame_b = build_gfc3_frame(0, &artifact_sha, &sec1, &sec2, &sec3_bad_hint);
    assert_eq!(
        verify_gfc3_frame(&frame_b, &artifact_sha),
        Err(VerifyError::ForgedEmptyClause)
    );

    // Forgery C: Empty Section 3 (never derives empty clause)
    let frame_c = build_gfc3_frame(0, &artifact_sha, &sec1, &sec2, &[]);
    assert_eq!(
        verify_gfc3_frame(&frame_c, &artifact_sha),
        Err(VerifyError::EmptyClauseNotDerived)
    );
}

#[test]
fn golden_07_valid_rup_refutation() {
    let artifact_sha = Sha256::digest(b"artifact-valid-rup");

    // Section 1: Term 0 = Bool VAR(0)
    let mut sec1 = Vec::new();
    push_pv4(&mut sec1, 1);
    sec1.push(TERM_VAR);
    sec1.push(SORT_BOOL);
    push_pv4(&mut sec1, 0);

    // Section 2: Clause 1 = [+x] (IS_PREMISE), Clause 2 = [-x] (negated goal)
    let mut sec2 = Vec::new();
    push_pv4(&mut sec2, 2);
    // Clause 1: [+x] -> lit = (0 << 1) | 0 = 0
    sec2.push(CLAUSE_FLAG_IS_PREMISE);
    push_pv4(&mut sec2, 1);
    push_pv4(&mut sec2, 0);
    // Clause 2: [-x] -> lit = (0 << 1) | 1 = 1
    sec2.push(0x00);
    push_pv4(&mut sec2, 1);
    push_pv4(&mut sec2, 1);

    // Section 3: RUP_ADD [] with hints [1, 2]
    let mut sec3 = Vec::new();
    sec3.push(OP_RUP_ADD << 5);
    push_pv4(&mut sec3, 0); // empty clause
    push_pv4(&mut sec3, 2); // 2 hints
    push_pv4(&mut sec3, 1); // clause 1: +x
    push_pv4(&mut sec3, 2); // clause 2: -x

    let frame = build_gfc3_frame(0, &artifact_sha, &sec1, &sec2, &sec3);
    assert_eq!(&frame[0..8], &GFC3_MAGIC);
    assert_eq!(verify_gfc3_frame(&frame, &artifact_sha), Ok(()));

    // Also verify REQ_ANTI_TAUT fails closed when flag is set without ANTI_TAUT step
    let frame_missing_at = build_gfc3_frame(FLAG_REQ_ANTI_TAUT, &artifact_sha, &sec1, &sec2, &sec3);
    assert_eq!(
        verify_gfc3_frame(&frame_missing_at, &artifact_sha),
        Err(VerifyError::MissingAntiTaut)
    );
}

#[test]
fn golden_08_valid_farkas_i256_refutation() {
    let artifact_sha = Sha256::digest(b"artifact-valid-farkas");

    // Section 1:
    //   term 0: VAR(Int, sym=0) -> x
    //   term 1: I64_CONST(0)    -> 0
    //   term 2: I64_CONST(1)    -> 1
    //   term 3: LE(0, 1)        -> x <= 0
    //   term 4: LE(2, 0)        -> 1 <= x
    let mut sec1 = Vec::new();
    push_pv4(&mut sec1, 5);
    // term 0
    sec1.push(TERM_VAR);
    sec1.push(SORT_INT);
    push_pv4(&mut sec1, 0);
    // term 1
    sec1.push(TERM_I64_CONST);
    sec1.extend_from_slice(&0i64.to_le_bytes());
    // term 2
    sec1.push(TERM_I64_CONST);
    sec1.extend_from_slice(&1i64.to_le_bytes());
    // term 3: LE(x, 0)
    sec1.push(TERM_LE);
    push_pv4(&mut sec1, 0);
    push_pv4(&mut sec1, 1);
    // term 4: LE(1, x)
    sec1.push(TERM_LE);
    push_pv4(&mut sec1, 2);
    push_pv4(&mut sec1, 0);

    // Section 2:
    //   Clause 1 (IS_PREMISE): [+(x <= 0)] -> lit = (3 << 1) | 0 = 6
    //   Clause 2:              [+(1 <= x)] -> lit = (4 << 1) | 0 = 8
    let mut sec2 = Vec::new();
    push_pv4(&mut sec2, 2);
    sec2.push(CLAUSE_FLAG_IS_PREMISE);
    push_pv4(&mut sec2, 1);
    push_pv4(&mut sec2, 3 << 1);
    sec2.push(0x00);
    push_pv4(&mut sec2, 1);
    push_pv4(&mut sec2, 4 << 1);

    // Section 3: FARKAS_I256 (sub5 = 0 DERIVE_EMPTY), 2 pairs: (1, +1), (2, +1)
    //   1*(x - 0) + 1*(1 - x) = 0*x + 1 <= 0  ==> contradiction!
    let mut sec3 = Vec::new();
    sec3.push(OP_FARKAS_I256 << 5);
    push_pv4(&mut sec3, 2);
    push_pv4(&mut sec3, 1);
    sec3.extend_from_slice(&I256::ONE.to_le_bytes());
    push_pv4(&mut sec3, 2);
    sec3.extend_from_slice(&I256::ONE.to_le_bytes());

    let frame = build_gfc3_frame(0, &artifact_sha, &sec1, &sec2, &sec3);
    assert_eq!(verify_gfc3_frame(&frame, &artifact_sha), Ok(()));
}

#[test]
fn golden_09_farkas_i256_overflow_and_negative_coeff_rejected() {
    let artifact_sha = Sha256::digest(b"artifact-farkas-overflow");

    // Section 1:
    //   term 0: VAR(Int, sym=0) -> x
    //   term 1: I64_CONST(2)    -> 2
    //   term 2: I64_CONST(0)    -> 0
    //   term 3: LE(0, 1)        -> x <= 2   (x - 2 <= 0)
    //   term 4: LE(2, 0)        -> 0 <= x   (-x + 0 <= 0)
    // Note: {x <= 2, 0 <= x} is SATISFIABLE (x = 1)!
    // Attack A: huge I256 coefficients attempting to wrap `-2 * coeff` into a positive constant.
    let mut sec1 = Vec::new();
    push_pv4(&mut sec1, 5);
    sec1.push(TERM_VAR);
    sec1.push(SORT_INT);
    push_pv4(&mut sec1, 0);
    sec1.push(TERM_I64_CONST);
    sec1.extend_from_slice(&2i64.to_le_bytes());
    sec1.push(TERM_I64_CONST);
    sec1.extend_from_slice(&0i64.to_le_bytes());
    sec1.push(TERM_LE);
    push_pv4(&mut sec1, 0);
    push_pv4(&mut sec1, 1);
    sec1.push(TERM_LE);
    push_pv4(&mut sec1, 2);
    push_pv4(&mut sec1, 0);

    let mut sec2 = Vec::new();
    push_pv4(&mut sec2, 2);
    sec2.push(CLAUSE_FLAG_IS_PREMISE);
    push_pv4(&mut sec2, 1);
    push_pv4(&mut sec2, 3 << 1);
    sec2.push(0x00);
    push_pv4(&mut sec2, 1);
    push_pv4(&mut sec2, 4 << 1);

    // Attack A: coeff = I256::MAX causes (-2) * I256::MAX overflow in I256
    let mut sec3_overflow = Vec::new();
    sec3_overflow.push(OP_FARKAS_I256 << 5);
    push_pv4(&mut sec3_overflow, 2);
    push_pv4(&mut sec3_overflow, 1);
    sec3_overflow.extend_from_slice(&I256::MAX.to_le_bytes());
    push_pv4(&mut sec3_overflow, 2);
    sec3_overflow.extend_from_slice(&I256::MAX.to_le_bytes());

    let frame_overflow = build_gfc3_frame(0, &artifact_sha, &sec1, &sec2, &sec3_overflow);
    assert_eq!(
        verify_gfc3_frame(&frame_overflow, &artifact_sha),
        Err(VerifyError::FarkasIntegerOverflow)
    );

    // Attack B: negative Farkas coefficient (-1) attempting to flip inequality sign
    let mut sec3_neg = Vec::new();
    sec3_neg.push(OP_FARKAS_I256 << 5);
    push_pv4(&mut sec3_neg, 2);
    push_pv4(&mut sec3_neg, 1);
    sec3_neg.extend_from_slice(&I256::from_i64(-1).to_le_bytes());
    push_pv4(&mut sec3_neg, 2);
    sec3_neg.extend_from_slice(&I256::from_i64(-1).to_le_bytes());

    let frame_neg = build_gfc3_frame(0, &artifact_sha, &sec1, &sec2, &sec3_neg);
    assert_eq!(
        verify_gfc3_frame(&frame_neg, &artifact_sha),
        Err(VerifyError::FarkasNonPositiveCoeff)
    );

    // Verify I256::MIN negation overflow directly
    assert_eq!(I256::MIN.checked_neg(), None);
    assert_eq!(I256::MAX.checked_add(I256::ONE), None);
    assert_eq!(I256::MIN.checked_sub(I256::ONE), None);
}

#[test]
fn golden_10_sha256_commitment_verification_and_tamper_detection() {
    let artifact_sha = Sha256::digest(b"artifact-vc-commitment");

    // Build valid RUP frame
    let mut sec1 = Vec::new();
    push_pv4(&mut sec1, 1);
    sec1.push(TERM_VAR);
    sec1.push(SORT_BOOL);
    push_pv4(&mut sec1, 0);

    let mut sec2 = Vec::new();
    push_pv4(&mut sec2, 2);
    sec2.push(CLAUSE_FLAG_IS_PREMISE);
    push_pv4(&mut sec2, 1);
    push_pv4(&mut sec2, 0);
    sec2.push(0x00);
    push_pv4(&mut sec2, 1);
    push_pv4(&mut sec2, 1);

    let mut sec3 = Vec::new();
    sec3.push(OP_RUP_ADD << 5);
    push_pv4(&mut sec3, 0);
    push_pv4(&mut sec3, 2);
    push_pv4(&mut sec3, 1);
    push_pv4(&mut sec3, 2);

    let frame = build_gfc3_frame(0, &artifact_sha, &sec1, &sec2, &sec3);
    assert_eq!(verify_gfc3_frame(&frame, &artifact_sha), Ok(()));

    // Domain separation: swapping DST_GFC3_VC and DST_GFC3_V1 produces distinct digests
    let vc_hash = compute_vc_sha256(&sec1, &sec2);
    let target_hash = compute_target_sha256(&artifact_sha, &vc_hash);
    assert_ne!(vc_hash, target_hash);
    assert_eq!(&frame[16..48], &target_hash);

    // Tamper 1: 1-bit flip in header target_sha256
    let mut bad_hdr_hash = frame.clone();
    bad_hdr_hash[47] ^= 0x01;
    assert_eq!(
        verify_gfc3_frame(&bad_hdr_hash, &artifact_sha),
        Err(VerifyError::VcCommitmentMismatch)
    );

    // Tamper 2: 1-bit flip in Section 1 (Term DAG)
    let mut bad_sec1 = frame.clone();
    bad_sec1[GFC3_HEADER_LEN + sec1.len() - 1] ^= 0x02;
    assert_eq!(
        verify_gfc3_frame(&bad_sec1, &artifact_sha),
        Err(VerifyError::VcCommitmentMismatch)
    );

    // Tamper 3: 1-bit flip in Section 2 (Input Clause Table)
    let mut bad_sec2 = frame.clone();
    bad_sec2[GFC3_HEADER_LEN + sec1.len() + 1] ^= 0x01;
    assert_eq!(
        verify_gfc3_frame(&bad_sec2, &artifact_sha),
        Err(VerifyError::VcCommitmentMismatch)
    );

    // Tamper 4: Wrong artifact_sha256 binding
    let mut wrong_artifact = artifact_sha;
    wrong_artifact[0] ^= 0x80;
    assert_eq!(
        verify_gfc3_frame(&frame, &wrong_artifact),
        Err(VerifyError::VcCommitmentMismatch)
    );
}
