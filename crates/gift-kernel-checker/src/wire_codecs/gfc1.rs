//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]

use super::cursor::{
    Cursor, WireError, bounded_cap, decode_sleb128_canonical, decode_uleb128_canonical,
    encode_sleb128, encode_uleb128,
};
use super::domains::{DOMAIN_TAG_09, ct_eq_bytes, domain_sha256};
use super::limits::{
    MAX_CLAUSES, MAX_GFC1_BYTES, MAX_LITS_PER_CLAUSE, MAX_PROOF_STEPS, MAX_SECTIONS,
    MAX_SYM_LEN, MAX_TERMS, PREALLOC_CAP,
};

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
