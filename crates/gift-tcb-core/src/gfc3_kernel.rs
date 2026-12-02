// SPDX-License-Identifier: MPL-2.0
//! Aeneas-friendly pure `#![no_std]` verification kernel for `GFC3-v1 Raw` (`T2.5` extraction unit).
//!
//! Structured strictly without function pointers (`ExtCheckerFn`), const-generic byte readers,
//! lifetime-nested cursor structs, capturing closures, iterator adapters, `unreachable!()`, or
//! unchecked slice indexing so Charon/Aeneas extracts `verify_gfc3_core` directly to Lean 4.

use crate::gfc3::{
    CLAUSE_FLAG_IS_PREMISE, GFC3_ALLOWED_FLAGS_MASK, GFC3_FLAG_REQ_ANTI_TAUT, GFC3_HEADER_LEN,
    GFC3_MAGIC, GFC3_MAX_EXT_SLOTS, GFC3_MAX_PAYLOAD_LEN, GFC3_VERSION, Gfc3Error, Gfc3Header,
    Gfc3Verdict, OP_ADT_RULE, OP_ANTI_TAUT, OP_DEL, OP_EQ_CHAIN, OP_EXT_CALL, OP_FARKAS_I256,
    OP_RES_CONS, OP_RUP_ADD, TERM_ADD, TERM_ADT_CTOR, TERM_ADT_PROJ, TERM_APP, TERM_BOOL_CONST,
    TERM_EQ, TERM_I64_CONST, TERM_I256_CONST, TERM_LE, TERM_MUL_CONST, TERM_NOT, TERM_VAR,
    compute_cert_sha256, compute_vc_sha256,
};
use crate::i256::I256;

const CAP_TERMS: usize = 512;
const CAP_CONSTS: usize = 256;
const CAP_ARGS: usize = 1024;
const CAP_CLAUSES: usize = 512;
const CAP_LITS: usize = 4096;
const CAP_LIN_VARS: usize = 64;
const CAP_LIN_STACK: usize = 128;
pub(crate) const CAP_STEP_LITS: usize = 128;

/// Closed `ABI-S3` dispatch tag replacing open `ExtCheckerFn` function pointers in the pure kernel.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ExtSlotDispatch {
    DenyAll,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum KernelTerm {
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
struct KernelClauseMeta {
    start: u16,
    len: u16,
    flags: u8,
    alive: bool,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum EvalVal {
    Unset,
    Bool(bool),
    Int(I256),
    AdtVar(u32),
    AdtCtor(u32),
}

pub(crate) fn digests_equal_core(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    let mut i = 0usize;
    while i < 32 {
        let ax = match a.get(i) {
            Some(&v) => v,
            None => return false,
        };
        let bx = match b.get(i) {
            Some(&v) => v,
            None => return false,
        };
        diff |= ax ^ bx;
        i += 1;
    }
    diff == 0
}

pub(crate) fn read_u8_at(data: &[u8], pos: &mut usize) -> Result<u8, Gfc3Error> {
    let b = match data.get(*pos) {
        Some(&v) => v,
        None => return Err(Gfc3Error::TruncatedPayload),
    };
    *pos = match pos.checked_add(1) {
        Some(next) => next,
        None => return Err(Gfc3Error::TruncatedPayload),
    };
    Ok(b)
}

fn read_bytes2(data: &[u8], off: usize, err: Gfc3Error) -> Result<[u8; 2], Gfc3Error> {
    let b0 = match data.get(off) {
        Some(&v) => v,
        None => return Err(err),
    };
    let o1 = match off.checked_add(1) {
        Some(v) => v,
        None => return Err(err),
    };
    let b1 = match data.get(o1) {
        Some(&v) => v,
        None => return Err(err),
    };
    Ok([b0, b1])
}

fn read_bytes4(data: &[u8], off: usize, err: Gfc3Error) -> Result<[u8; 4], Gfc3Error> {
    let lo = read_bytes2(data, off, err)?;
    let o2 = match off.checked_add(2) {
        Some(v) => v,
        None => return Err(err),
    };
    let hi = read_bytes2(data, o2, err)?;
    let [l0, l1] = lo;
    let [h0, h1] = hi;
    Ok([l0, l1, h0, h1])
}

fn read_bytes8(data: &[u8], off: usize, err: Gfc3Error) -> Result<[u8; 8], Gfc3Error> {
    let a = read_bytes4(data, off, err)?;
    let o4 = match off.checked_add(4) {
        Some(v) => v,
        None => return Err(err),
    };
    let b = read_bytes4(data, o4, err)?;
    let [a0, a1, a2, a3] = a;
    let [b0, b1, b2, b3] = b;
    Ok([a0, a1, a2, a3, b0, b1, b2, b3])
}

fn read_bytes32(data: &[u8], off: usize, err: Gfc3Error) -> Result<[u8; 32], Gfc3Error> {
    let mut out = [0u8; 32];
    let mut i = 0usize;
    while i < 32 {
        let idx = match off.checked_add(i) {
            Some(v) => v,
            None => return Err(err),
        };
        let b = match data.get(idx) {
            Some(&v) => v,
            None => return Err(err),
        };
        if let Some(slot) = out.get_mut(i) {
            *slot = b;
        }
        i += 1;
    }
    Ok(out)
}

fn read_bytes8_cur(data: &[u8], pos: &mut usize) -> Result<[u8; 8], Gfc3Error> {
    let out = read_bytes8(data, *pos, Gfc3Error::TruncatedPayload)?;
    *pos = match pos.checked_add(8) {
        Some(v) => v,
        None => return Err(Gfc3Error::TruncatedPayload),
    };
    Ok(out)
}

fn read_bytes32_cur(data: &[u8], pos: &mut usize) -> Result<[u8; 32], Gfc3Error> {
    let out = read_bytes32(data, *pos, Gfc3Error::TruncatedPayload)?;
    *pos = match pos.checked_add(32) {
        Some(v) => v,
        None => return Err(Gfc3Error::TruncatedPayload),
    };
    Ok(out)
}

/// Decodes a canonical `PrefixVarint-4` integer from `data` starting at `*pos`.
///
/// # Errors
/// Returns [`Gfc3Error`] if truncated, invalid tag (`0x00`), or overlong.
pub fn decode_prefix_varint4_core(data: &[u8], pos: &mut usize) -> Result<u32, Gfc3Error> {
    let p = *pos;
    let b0 = match data.get(p) {
        Some(&v) => v,
        None => return Err(Gfc3Error::TruncatedVarint),
    };
    if (b0 & 0x0F) == 0 {
        return Err(Gfc3Error::InvalidVarintTag);
    }
    let width = (b0.trailing_zeros() as usize) + 1;
    let (val, min_val) = if width == 1 {
        (u32::from(b0 >> 1), 0u32)
    } else if width == 2 {
        let p1 = p.checked_add(1).ok_or(Gfc3Error::TruncatedVarint)?;
        let b1 = *data.get(p1).ok_or(Gfc3Error::TruncatedVarint)?;
        (u32::from(b0 >> 2) | (u32::from(b1) << 6), 1u32 << 7)
    } else if width == 3 {
        let p1 = p.checked_add(1).ok_or(Gfc3Error::TruncatedVarint)?;
        let p2 = p.checked_add(2).ok_or(Gfc3Error::TruncatedVarint)?;
        let b1 = *data.get(p1).ok_or(Gfc3Error::TruncatedVarint)?;
        let b2 = *data.get(p2).ok_or(Gfc3Error::TruncatedVarint)?;
        (
            u32::from(b0 >> 3) | (u32::from(b1) << 5) | (u32::from(b2) << 13),
            1u32 << 14,
        )
    } else if width == 4 {
        let p1 = p.checked_add(1).ok_or(Gfc3Error::TruncatedVarint)?;
        let p2 = p.checked_add(2).ok_or(Gfc3Error::TruncatedVarint)?;
        let p3 = p.checked_add(3).ok_or(Gfc3Error::TruncatedVarint)?;
        let b1 = *data.get(p1).ok_or(Gfc3Error::TruncatedVarint)?;
        let b2 = *data.get(p2).ok_or(Gfc3Error::TruncatedVarint)?;
        let b3 = *data.get(p3).ok_or(Gfc3Error::TruncatedVarint)?;
        (
            u32::from(b0 >> 4)
                | (u32::from(b1) << 4)
                | (u32::from(b2) << 12)
                | (u32::from(b3) << 20),
            1u32 << 21,
        )
    } else {
        return Err(Gfc3Error::InvalidVarintTag);
    };
    if val < min_val {
        return Err(Gfc3Error::OverlongVarint);
    }
    *pos = p.checked_add(width).ok_or(Gfc3Error::TruncatedVarint)?;
    Ok(val)
}

pub(crate) fn parse_header_core(input: &[u8]) -> Result<Gfc3Header, Gfc3Error> {
    if input.len() < GFC3_HEADER_LEN {
        return Err(Gfc3Error::TruncatedHeader);
    }
    let magic = read_bytes8(input, 0, Gfc3Error::TruncatedHeader)?;
    let mut i = 0usize;
    while i < 8 {
        let mb = *magic.get(i).ok_or(Gfc3Error::TruncatedHeader)?;
        let eb = *GFC3_MAGIC.get(i).ok_or(Gfc3Error::TruncatedHeader)?;
        if mb != eb {
            return Err(Gfc3Error::InvalidMagic);
        }
        i += 1;
    }
    let version = u16::from_le_bytes(read_bytes2(input, 8, Gfc3Error::TruncatedHeader)?);
    if version != GFC3_VERSION {
        return Err(Gfc3Error::UnsupportedVersion(version));
    }
    let flags = u16::from_le_bytes(read_bytes2(input, 10, Gfc3Error::TruncatedHeader)?);
    if (flags & !GFC3_ALLOWED_FLAGS_MASK) != 0 {
        return Err(Gfc3Error::ReservedFlagsSet(flags));
    }
    let payload_len = u32::from_le_bytes(read_bytes4(input, 12, Gfc3Error::TruncatedHeader)?);
    if payload_len > GFC3_MAX_PAYLOAD_LEN {
        return Err(Gfc3Error::PayloadTooLarge(payload_len));
    }
    let payload_sha256 = read_bytes32(input, 16, Gfc3Error::TruncatedHeader)?;
    Ok(Gfc3Header {
        version,
        flags,
        payload_len,
        payload_sha256,
    })
}

pub(crate) fn charge_fuel(fuel: &mut u64, cost: u64) -> Result<(), Gfc3Error> {
    if *fuel < cost {
        return Err(Gfc3Error::QuotaExceeded);
    }
    *fuel -= cost;
    Ok(())
}

struct KernelLinearForm {
    constant: I256,
    vars: [(u32, I256); CAP_LIN_VARS],
    len: usize,
}

impl KernelLinearForm {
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
        let mut i = 0usize;
        while i < self.len {
            let entry = self.vars.get_mut(i).ok_or(Gfc3Error::CapacityExceeded)?;
            if entry.0 == tid {
                entry.1 = entry
                    .1
                    .checked_add(delta)
                    .ok_or(Gfc3Error::ArithmeticOverflow)?;
                return Ok(());
            }
            i += 1;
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
        let mut i = 0usize;
        while i < self.len {
            match self.vars.get(i) {
                Some((_, c)) => {
                    if !c.is_zero() {
                        return false;
                    }
                }
                None => return false,
            }
            i += 1;
        }
        true
    }
}

pub(crate) struct KernelState {
    terms: [KernelTerm; CAP_TERMS],
    inferred_sorts: [u8; CAP_TERMS],
    term_count: usize,
    consts: [I256; CAP_CONSTS],
    const_count: usize,
    term_args: [u32; CAP_ARGS],
    arg_count: usize,
    clauses: [KernelClauseMeta; CAP_CLAUSES],
    clause_count: usize,
    input_clause_count: usize,
    clause_lits: [u32; CAP_LITS],
    lit_count: usize,
}

impl KernelState {
    pub(crate) const fn new() -> Self {
        Self {
            terms: [KernelTerm::BoolConst(false); CAP_TERMS],
            inferred_sorts: [0xFF; CAP_TERMS],
            term_count: 0,
            consts: [I256::ZERO; CAP_CONSTS],
            const_count: 0,
            term_args: [0; CAP_ARGS],
            arg_count: 0,
            clauses: [KernelClauseMeta {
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

    fn get_term(&self, tid: u32) -> Result<KernelTerm, Gfc3Error> {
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

    fn read_child_tid(
        &self,
        data: &[u8],
        pos: &mut usize,
        parent_tid: u32,
    ) -> Result<u32, Gfc3Error> {
        let ch = decode_prefix_varint4_core(data, pos)?;
        if ch >= parent_tid {
            return Err(Gfc3Error::TermCycleOrOob);
        }
        Ok(ch)
    }

    fn read_arg_children(
        &mut self,
        data: &[u8],
        pos: &mut usize,
        tid_u32: u32,
        fuel: &mut u64,
    ) -> Result<(u16, u16), Gfc3Error> {
        let arity = decode_prefix_varint4_core(data, pos)? as usize;
        let end = self
            .arg_count
            .checked_add(arity)
            .ok_or(Gfc3Error::CapacityExceeded)?;
        if end > CAP_ARGS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let start = self.arg_count as u16;
        let mut k = 0usize;
        while k < arity {
            charge_fuel(fuel, 1)?;
            let ch = self.read_child_tid(data, pos, tid_u32)?;
            let slot = self
                .term_args
                .get_mut(self.arg_count)
                .ok_or(Gfc3Error::CapacityExceeded)?;
            *slot = ch;
            self.arg_count += 1;
            k += 1;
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

    pub(crate) fn push_clause(
        &mut self,
        lits: &[u32],
        len: usize,
        flags: u8,
    ) -> Result<(), Gfc3Error> {
        let end = self
            .lit_count
            .checked_add(len)
            .ok_or(Gfc3Error::CapacityExceeded)?;
        if end > CAP_LITS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let clause_slot = self
            .clauses
            .get_mut(self.clause_count)
            .ok_or(Gfc3Error::CapacityExceeded)?;
        let start = self.lit_count as u16;
        let mut i = 0usize;
        while i < len {
            let v = *lits.get(i).ok_or(Gfc3Error::CapacityExceeded)?;
            let dst_idx = self
                .lit_count
                .checked_add(i)
                .ok_or(Gfc3Error::CapacityExceeded)?;
            let dst = self
                .clause_lits
                .get_mut(dst_idx)
                .ok_or(Gfc3Error::CapacityExceeded)?;
            *dst = v;
            i += 1;
        }
        self.lit_count = end;
        *clause_slot = KernelClauseMeta {
            start,
            len: len as u16,
            flags,
            alive: true,
        };
        self.clause_count += 1;
        Ok(())
    }

    fn get_clause_meta(&self, cid: u32) -> Result<KernelClauseMeta, Gfc3Error> {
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
        Ok(meta)
    }

    fn get_clause_lit(&self, meta: KernelClauseMeta, offset: usize) -> Result<u32, Gfc3Error> {
        if offset >= meta.len as usize {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let idx = (meta.start as usize)
            .checked_add(offset)
            .ok_or(Gfc3Error::CapacityExceeded)?;
        self.clause_lits
            .get(idx)
            .copied()
            .ok_or(Gfc3Error::CapacityExceeded)
    }

    pub(crate) fn check_lit(&mut self, lit: u32) -> Result<(), Gfc3Error> {
        let tid = lit >> 1;
        if (tid as usize) >= self.term_count {
            return Err(Gfc3Error::TermCycleOrOob);
        }
        self.require_sort(tid, 0)
    }

    fn term_sort(&self, tid: u32) -> Option<u8> {
        let node = *self.terms.get(tid as usize)?;
        match node {
            KernelTerm::BoolConst(_)
            | KernelTerm::Not(_)
            | KernelTerm::Eq(_, _)
            | KernelTerm::Le(_, _) => Some(0),
            KernelTerm::IntConst(_) | KernelTerm::Add(_, _) | KernelTerm::MulConst { .. } => {
                Some(1)
            }
            KernelTerm::AdtCtor { .. } => Some(2),
            KernelTerm::Var { sort, .. } => Some(sort),
            KernelTerm::App { .. } | KernelTerm::AdtProj { .. } => None,
        }
    }

    fn effective_sort(&self, tid: u32) -> Option<u8> {
        if let Some(s) = self.term_sort(tid) {
            return Some(s);
        }
        let s = *self.inferred_sorts.get(tid as usize)?;
        if s == 0xFF { None } else { Some(s) }
    }

    fn require_sort(&mut self, tid: u32, expected: u8) -> Result<(), Gfc3Error> {
        if let Some(s) = self.term_sort(tid) {
            return if s == expected {
                Ok(())
            } else {
                Err(Gfc3Error::InvalidSort(s))
            };
        }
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
        let meta = self.get_clause_meta(cid)?;
        if meta.len != 1 {
            return Err(Gfc3Error::EqChainFailed);
        }
        let lit = self.get_clause_lit(meta, 0)?;
        if (lit & 1) != 0 {
            return Err(Gfc3Error::EqChainFailed);
        }
        match self.get_term(lit >> 1)? {
            KernelTerm::Eq(a, b) => Ok((a, b)),
            _ => Err(Gfc3Error::EqChainFailed),
        }
    }

    fn find_eq_term(&self, a: u32, b: u32) -> Option<u32> {
        let mut i = 0usize;
        while i < self.term_count {
            if let Some(KernelTerm::Eq(x, y)) = self.terms.get(i).copied()
                && ((x == a && y == b) || (x == b && y == a))
            {
                return Some(i as u32);
            }
            i += 1;
        }
        None
    }

    fn accumulate_linear(
        &self,
        root: u32,
        scale: I256,
        lf: &mut KernelLinearForm,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        let mut stack = [(0u32, I256::ZERO); CAP_LIN_STACK];
        *stack.get_mut(0).ok_or(Gfc3Error::CapacityExceeded)? = (root, scale);
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let (tid, sc) = stack.get(sp).copied().ok_or(Gfc3Error::CapacityExceeded)?;
            charge_fuel(fuel, 1)?;
            if sc.is_zero() {
                continue;
            }
            match self.get_term(tid)? {
                KernelTerm::IntConst(ci) => {
                    let prod = self
                        .get_const(ci)?
                        .checked_mul(sc)
                        .ok_or(Gfc3Error::ArithmeticOverflow)?;
                    lf.add_const(prod)?;
                }
                KernelTerm::Add(a, b) => {
                    let sp1 = sp.checked_add(1).ok_or(Gfc3Error::CapacityExceeded)?;
                    let sp2 = sp.checked_add(2).ok_or(Gfc3Error::CapacityExceeded)?;
                    if sp2 > CAP_LIN_STACK {
                        return Err(Gfc3Error::CapacityExceeded);
                    }
                    *stack.get_mut(sp).ok_or(Gfc3Error::CapacityExceeded)? = (a, sc);
                    *stack.get_mut(sp1).ok_or(Gfc3Error::CapacityExceeded)? = (b, sc);
                    sp = sp2;
                }
                KernelTerm::MulConst { coeff_idx, a } => {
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

    pub(crate) fn parse_section1(
        &mut self,
        data: &[u8],
        pos: &mut usize,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        let n = decode_prefix_varint4_core(data, pos)? as usize;
        if n > CAP_TERMS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let mut tid = 0usize;
        while tid < n {
            charge_fuel(fuel, 1)?;
            let tag = read_u8_at(data, pos)?;
            let tid_u32 = tid as u32;
            let node = match tag {
                TERM_BOOL_CONST => match read_u8_at(data, pos)? {
                    0 => KernelTerm::BoolConst(false),
                    1 => KernelTerm::BoolConst(true),
                    v => return Err(Gfc3Error::InvalidBoolConst(v)),
                },
                TERM_I256_CONST => {
                    let idx = self.push_const(I256::from_le_bytes(read_bytes32_cur(data, pos)?))?;
                    KernelTerm::IntConst(idx)
                }
                TERM_I64_CONST => {
                    let v = i64::from_le_bytes(read_bytes8_cur(data, pos)?);
                    let idx = self.push_const(I256::from_i64(v))?;
                    KernelTerm::IntConst(idx)
                }
                TERM_VAR => {
                    let sort = read_u8_at(data, pos)?;
                    if sort > 2 {
                        return Err(Gfc3Error::InvalidSort(sort));
                    }
                    let sym_id = decode_prefix_varint4_core(data, pos)?;
                    let mut prev = 0usize;
                    while prev < tid {
                        if let Some(KernelTerm::Var {
                            sort: ps,
                            sym_id: psym,
                        }) = self.terms.get(prev).copied()
                            && ps == sort
                            && psym == sym_id
                        {
                            return Err(Gfc3Error::TermCycleOrOob);
                        }
                        prev += 1;
                    }
                    KernelTerm::Var { sort, sym_id }
                }
                TERM_NOT => {
                    let a = self.read_child_tid(data, pos, tid_u32)?;
                    self.require_sort(a, 0)?;
                    KernelTerm::Not(a)
                }
                TERM_EQ => {
                    let a = self.read_child_tid(data, pos, tid_u32)?;
                    let b = self.read_child_tid(data, pos, tid_u32)?;
                    if let Some(sa) = self.effective_sort(a) {
                        self.require_sort(b, sa)?;
                    } else if let Some(sb) = self.effective_sort(b) {
                        self.require_sort(a, sb)?;
                    }
                    KernelTerm::Eq(a, b)
                }
                TERM_LE => {
                    let a = self.read_child_tid(data, pos, tid_u32)?;
                    let b = self.read_child_tid(data, pos, tid_u32)?;
                    self.require_sort(a, 1)?;
                    self.require_sort(b, 1)?;
                    KernelTerm::Le(a, b)
                }
                TERM_ADD => {
                    let a = self.read_child_tid(data, pos, tid_u32)?;
                    let b = self.read_child_tid(data, pos, tid_u32)?;
                    self.require_sort(a, 1)?;
                    self.require_sort(b, 1)?;
                    KernelTerm::Add(a, b)
                }
                TERM_MUL_CONST => {
                    let coeff_idx =
                        self.push_const(I256::from_le_bytes(read_bytes32_cur(data, pos)?))?;
                    let a = self.read_child_tid(data, pos, tid_u32)?;
                    self.require_sort(a, 1)?;
                    KernelTerm::MulConst { coeff_idx, a }
                }
                TERM_APP => {
                    let fn_id = decode_prefix_varint4_core(data, pos)?;
                    let (start, len) = self.read_arg_children(data, pos, tid_u32, fuel)?;
                    KernelTerm::App { fn_id, start, len }
                }
                TERM_ADT_CTOR => {
                    let type_id = decode_prefix_varint4_core(data, pos)?;
                    let ctor_tag = decode_prefix_varint4_core(data, pos)?;
                    let (start, len) = self.read_arg_children(data, pos, tid_u32, fuel)?;
                    KernelTerm::AdtCtor {
                        type_id,
                        ctor_tag,
                        start,
                        len,
                    }
                }
                TERM_ADT_PROJ => {
                    let ctor_tag = decode_prefix_varint4_core(data, pos)?;
                    let field_idx = decode_prefix_varint4_core(data, pos)?;
                    let arg = self.read_child_tid(data, pos, tid_u32)?;
                    self.require_sort(arg, 2)?;
                    KernelTerm::AdtProj {
                        ctor_tag,
                        field_idx,
                        arg,
                    }
                }
                t => return Err(Gfc3Error::InvalidTermTag(t)),
            };
            let slot = self.terms.get_mut(tid).ok_or(Gfc3Error::CapacityExceeded)?;
            *slot = node;
            tid += 1;
        }
        self.term_count = n;
        Ok(())
    }

    pub(crate) fn parse_section2(
        &mut self,
        data: &[u8],
        pos: &mut usize,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        let n = decode_prefix_varint4_core(data, pos)? as usize;
        if n > CAP_CLAUSES {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let mut buf = [0u32; CAP_STEP_LITS];
        let mut c = 0usize;
        while c < n {
            charge_fuel(fuel, 1)?;
            let flags = read_u8_at(data, pos)?;
            if (flags & !CLAUSE_FLAG_IS_PREMISE) != 0 {
                return Err(Gfc3Error::InvalidClauseFlags(flags));
            }
            let lc = decode_prefix_varint4_core(data, pos)? as usize;
            if lc > CAP_STEP_LITS {
                return Err(Gfc3Error::CapacityExceeded);
            }
            let mut k = 0usize;
            while k < lc {
                charge_fuel(fuel, 1)?;
                let lit = decode_prefix_varint4_core(data, pos)?;
                self.check_lit(lit)?;
                let slot = buf.get_mut(k).ok_or(Gfc3Error::CapacityExceeded)?;
                *slot = lit;
                k += 1;
            }
            self.push_clause(&buf, lc, flags)?;
            c += 1;
        }
        self.input_clause_count = n;
        Ok(())
    }

    pub(crate) fn exec_rup(
        &mut self,
        data: &[u8],
        pos: &mut usize,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<bool, Gfc3Error> {
        if sub5 != 0 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let lc = decode_prefix_varint4_core(data, pos)? as usize;
        if lc > CAP_STEP_LITS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let mut lits = [0u32; CAP_STEP_LITS];
        let mut assign = [0u8; CAP_TERMS];
        let mut conflict = false;
        let mut k = 0usize;
        while k < lc {
            charge_fuel(fuel, 1)?;
            let lit = decode_prefix_varint4_core(data, pos)?;
            self.check_lit(lit)?;
            let slot = lits.get_mut(k).ok_or(Gfc3Error::CapacityExceeded)?;
            *slot = lit;
            let tid = (lit >> 1) as usize;
            let want_false = if (lit & 1) == 0 { 2u8 } else { 1u8 };
            let cell = assign.get_mut(tid).ok_or(Gfc3Error::TermCycleOrOob)?;
            if *cell == 0 {
                *cell = want_false;
            } else if *cell != want_false {
                conflict = true;
            }
            k += 1;
        }
        let hc = decode_prefix_varint4_core(data, pos)? as usize;
        let mut h_idx = 0usize;
        while h_idx < hc {
            charge_fuel(fuel, 1)?;
            let cid = decode_prefix_varint4_core(data, pos)?;
            if conflict {
                return Err(Gfc3Error::RupCheckFailed);
            }
            let meta = self.get_clause_meta(cid)?;
            let cl_len = meta.len as usize;
            let mut unit_lit: Option<u32> = None;
            let mut unassigned = 0u32;
            let mut li = 0usize;
            while li < cl_len {
                charge_fuel(fuel, 1)?;
                let lit = self.get_clause_lit(meta, li)?;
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
                li += 1;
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
            h_idx += 1;
        }
        if !conflict {
            return Err(Gfc3Error::RupCheckFailed);
        }
        self.push_clause(&lits, lc, 0)?;
        Ok(lc == 0)
    }

    pub(crate) fn exec_eq_chain(
        &mut self,
        data: &[u8],
        pos: &mut usize,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        if sub5 > 1 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let target_tid = decode_prefix_varint4_core(data, pos)?;
        let KernelTerm::Eq(lhs, rhs) = self.get_term(target_tid)? else {
            return Err(Gfc3Error::EqChainFailed);
        };
        let hops = decode_prefix_varint4_core(data, pos)? as usize;
        if sub5 == 0 {
            let mut cur_t = lhs;
            let mut h = 0usize;
            while h < hops {
                charge_fuel(fuel, 1)?;
                let cid = decode_prefix_varint4_core(data, pos)?;
                let (a, b) = self.unit_eq(cid)?;
                if cur_t == a {
                    cur_t = b;
                } else if cur_t == b {
                    cur_t = a;
                } else {
                    return Err(Gfc3Error::EqChainFailed);
                }
                h += 1;
            }
            if cur_t != rhs {
                return Err(Gfc3Error::EqChainFailed);
            }
        } else {
            let mut pairs = [(0u32, 0u32); CAP_STEP_LITS];
            let pair_len = match (self.get_term(lhs)?, self.get_term(rhs)?) {
                (KernelTerm::Not(a), KernelTerm::Not(b)) => {
                    *pairs.get_mut(0).ok_or(Gfc3Error::CapacityExceeded)? = (a, b);
                    1usize
                }
                (KernelTerm::Eq(a1, a2), KernelTerm::Eq(b1, b2))
                | (KernelTerm::Le(a1, a2), KernelTerm::Le(b1, b2))
                | (KernelTerm::Add(a1, a2), KernelTerm::Add(b1, b2)) => {
                    *pairs.get_mut(0).ok_or(Gfc3Error::CapacityExceeded)? = (a1, b1);
                    *pairs.get_mut(1).ok_or(Gfc3Error::CapacityExceeded)? = (a2, b2);
                    2usize
                }
                (
                    KernelTerm::MulConst {
                        coeff_idx: c1,
                        a: a1,
                    },
                    KernelTerm::MulConst {
                        coeff_idx: c2,
                        a: a2,
                    },
                ) => {
                    if self.get_const(c1)? != self.get_const(c2)? {
                        return Err(Gfc3Error::EqChainFailed);
                    }
                    *pairs.get_mut(0).ok_or(Gfc3Error::CapacityExceeded)? = (a1, a2);
                    1usize
                }
                (
                    KernelTerm::AdtProj {
                        ctor_tag: t1,
                        field_idx: f1,
                        arg: a1,
                    },
                    KernelTerm::AdtProj {
                        ctor_tag: t2,
                        field_idx: f2,
                        arg: a2,
                    },
                ) if t1 == t2 && f1 == f2 => {
                    *pairs.get_mut(0).ok_or(Gfc3Error::CapacityExceeded)? = (a1, a2);
                    1usize
                }
                (
                    KernelTerm::App {
                        fn_id: f1,
                        start: s1,
                        len: l1,
                    },
                    KernelTerm::App {
                        fn_id: f2,
                        start: s2,
                        len: l2,
                    },
                ) if f1 == f2 && l1 == l2 && (l1 as usize) <= CAP_STEP_LITS => {
                    let mut i = 0usize;
                    while i < l1 as usize {
                        let idx1 = (s1 as usize)
                            .checked_add(i)
                            .ok_or(Gfc3Error::CapacityExceeded)?;
                        let idx2 = (s2 as usize)
                            .checked_add(i)
                            .ok_or(Gfc3Error::CapacityExceeded)?;
                        let x = self.get_arg(idx1)?;
                        let y = self.get_arg(idx2)?;
                        *pairs.get_mut(i).ok_or(Gfc3Error::CapacityExceeded)? = (x, y);
                        i += 1;
                    }
                    l1 as usize
                }
                (
                    KernelTerm::AdtCtor {
                        type_id: ty1,
                        ctor_tag: c1,
                        start: s1,
                        len: l1,
                    },
                    KernelTerm::AdtCtor {
                        type_id: ty2,
                        ctor_tag: c2,
                        start: s2,
                        len: l2,
                    },
                ) if ty1 == ty2 && c1 == c2 && l1 == l2 && (l1 as usize) <= CAP_STEP_LITS => {
                    let mut i = 0usize;
                    while i < l1 as usize {
                        let idx1 = (s1 as usize)
                            .checked_add(i)
                            .ok_or(Gfc3Error::CapacityExceeded)?;
                        let idx2 = (s2 as usize)
                            .checked_add(i)
                            .ok_or(Gfc3Error::CapacityExceeded)?;
                        let x = self.get_arg(idx1)?;
                        let y = self.get_arg(idx2)?;
                        *pairs.get_mut(i).ok_or(Gfc3Error::CapacityExceeded)? = (x, y);
                        i += 1;
                    }
                    l1 as usize
                }
                _ => return Err(Gfc3Error::EqChainFailed),
            };
            if hops != pair_len {
                return Err(Gfc3Error::EqChainFailed);
            }
            let mut p_idx = 0usize;
            while p_idx < pair_len {
                charge_fuel(fuel, 1)?;
                let (al, ar) = pairs
                    .get(p_idx)
                    .copied()
                    .ok_or(Gfc3Error::CapacityExceeded)?;
                let cid = decode_prefix_varint4_core(data, pos)?;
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
                p_idx += 1;
            }
        }
        let out = [target_tid << 1];
        self.push_clause(&out, 1, 0)
    }

    pub(crate) fn exec_adt_rule(
        &mut self,
        data: &[u8],
        pos: &mut usize,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        if sub5 > 1 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let lhs = decode_prefix_varint4_core(data, pos)?;
        let rhs = decode_prefix_varint4_core(data, pos)?;
        let lhs_node = self.get_term(lhs)?;
        let rhs_node = self.get_term(rhs)?;
        charge_fuel(fuel, 1)?;
        let (
            KernelTerm::AdtCtor {
                type_id: ty1,
                ctor_tag: c1,
                start: s1,
                len: l1,
            },
            KernelTerm::AdtCtor {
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
            let out = [(eq_parent << 1) | 1];
            self.push_clause(&out, 1, 0)
        } else {
            let field_idx = decode_prefix_varint4_core(data, pos)? as usize;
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
            let out = [(eq_parent << 1) | 1, eq_field << 1];
            self.push_clause(&out, 2, 0)
        }
    }

    pub(crate) fn exec_farkas(
        &mut self,
        data: &[u8],
        pos: &mut usize,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<bool, Gfc3Error> {
        if sub5 > 1 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let pair_count = decode_prefix_varint4_core(data, pos)? as usize;
        if pair_count == 0 {
            return Err(Gfc3Error::FarkasFailed);
        }
        let mut lf = KernelLinearForm::new();
        let mut p = 0usize;
        while p < pair_count {
            charge_fuel(fuel, 1)?;
            let cid = decode_prefix_varint4_core(data, pos)?;
            let coeff = I256::from_le_bytes(read_bytes32_cur(data, pos)?);
            if !coeff.is_pos() {
                return Err(Gfc3Error::FarkasNonPositiveCoeff);
            }
            let neg_coeff = coeff.checked_neg().ok_or(Gfc3Error::ArithmeticOverflow)?;
            let meta = self.get_clause_meta(cid)?;
            if meta.len != 1 {
                return Err(Gfc3Error::FarkasFailed);
            }
            let lit = self.get_clause_lit(meta, 0)?;
            let neg = (lit & 1) == 1;
            match self.get_term(lit >> 1)? {
                KernelTerm::Le(a, b) if !neg => {
                    self.accumulate_linear(a, coeff, &mut lf, fuel)?;
                    self.accumulate_linear(b, neg_coeff, &mut lf, fuel)?;
                }
                KernelTerm::Le(a, b) => {
                    self.accumulate_linear(b, coeff, &mut lf, fuel)?;
                    self.accumulate_linear(a, neg_coeff, &mut lf, fuel)?;
                    lf.add_const(coeff)?;
                }
                KernelTerm::Eq(a, b) if !neg => {
                    self.require_sort(a, 1)?;
                    self.require_sort(b, 1)?;
                    self.accumulate_linear(a, coeff, &mut lf, fuel)?;
                    self.accumulate_linear(b, neg_coeff, &mut lf, fuel)?;
                }
                _ => return Err(Gfc3Error::FarkasFailed),
            }
            p += 1;
        }
        if sub5 == 0 {
            if !lf.all_vars_zero() || !lf.constant.is_pos() {
                return Err(Gfc3Error::FarkasFailed);
            }
            let empty = [0u32; 1];
            self.push_clause(&empty, 0, 0)?;
            Ok(true)
        } else {
            let out_tid = decode_prefix_varint4_core(data, pos)?;
            let KernelTerm::Le(oa, ob) = self.get_term(out_tid)? else {
                return Err(Gfc3Error::FarkasFailed);
            };
            self.accumulate_linear(oa, I256::NEG_ONE, &mut lf, fuel)?;
            self.accumulate_linear(ob, I256::ONE, &mut lf, fuel)?;
            if !lf.all_vars_zero() || lf.constant.is_neg() {
                return Err(Gfc3Error::FarkasFailed);
            }
            let out = [out_tid << 1];
            self.push_clause(&out, 1, 0)?;
            Ok(false)
        }
    }

    fn eval_eq_values(
        &self,
        va: EvalVal,
        vb: EvalVal,
        vals: &[EvalVal; CAP_TERMS],
        fuel: &mut u64,
    ) -> Result<EvalVal, Gfc3Error> {
        let mut stack = [(va, vb); CAP_LIN_STACK];
        let mut sp = 1usize;
        let mut res = Some(true);
        while sp > 0 {
            sp -= 1;
            charge_fuel(fuel, 1)?;
            let pair = stack.get(sp).copied().ok_or(Gfc3Error::CapacityExceeded)?;
            match pair {
                (EvalVal::Unset, _)
                | (_, EvalVal::Unset)
                | (EvalVal::AdtVar(_), EvalVal::AdtCtor(_))
                | (EvalVal::AdtCtor(_), EvalVal::AdtVar(_)) => {
                    res = None;
                    break;
                }
                (EvalVal::Bool(x), EvalVal::Bool(y)) => {
                    if x != y {
                        res = Some(false);
                        break;
                    }
                }
                (EvalVal::Int(x), EvalVal::Int(y)) => {
                    if x != y {
                        res = Some(false);
                        break;
                    }
                }
                (EvalVal::AdtVar(x), EvalVal::AdtVar(y)) => {
                    if x != y {
                        res = Some(false);
                        break;
                    }
                }
                (EvalVal::AdtCtor(t1), EvalVal::AdtCtor(t2)) if t1 == t2 => {}
                (EvalVal::AdtCtor(t1), EvalVal::AdtCtor(t2)) => {
                    let (
                        KernelTerm::AdtCtor {
                            type_id: ty1,
                            ctor_tag: c1,
                            start: s1,
                            len: l1,
                        },
                        KernelTerm::AdtCtor {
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
                    let mut idx = 0usize;
                    while idx < l1 as usize {
                        let i1 = (s1 as usize)
                            .checked_add(idx)
                            .ok_or(Gfc3Error::CapacityExceeded)?;
                        let i2 = (s2 as usize)
                            .checked_add(idx)
                            .ok_or(Gfc3Error::CapacityExceeded)?;
                        let x = self.get_arg(i1)?;
                        let y = self.get_arg(i2)?;
                        let slot = stack.get_mut(sp).ok_or(Gfc3Error::CapacityExceeded)?;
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
                        idx += 1;
                    }
                }
                _ => {
                    res = Some(false);
                    break;
                }
            }
        }
        Ok(match res {
            Some(b) => EvalVal::Bool(b),
            None => EvalVal::Unset,
        })
    }

    fn eval_anti_taut_witness(
        &self,
        data: &[u8],
        pos: &mut usize,
        require_premise: bool,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        let mut vals = [EvalVal::Unset; CAP_TERMS];
        let assign_count = decode_prefix_varint4_core(data, pos)? as usize;
        let mut a_idx = 0usize;
        while a_idx < assign_count {
            charge_fuel(fuel, 1)?;
            let var_tid = decode_prefix_varint4_core(data, pos)?;
            let KernelTerm::Var { sort, .. } = self.get_term(var_tid)? else {
                return Err(Gfc3Error::AntiTautFailed);
            };
            let kind = read_u8_at(data, pos)?;
            let existing = *vals
                .get(var_tid as usize)
                .ok_or(Gfc3Error::TermCycleOrOob)?;
            if kind != sort || existing != EvalVal::Unset {
                return Err(Gfc3Error::AntiTautFailed);
            }
            let assigned = match kind {
                0 => match read_u8_at(data, pos)? {
                    0 => EvalVal::Bool(false),
                    1 => EvalVal::Bool(true),
                    v => return Err(Gfc3Error::InvalidBoolConst(v)),
                },
                1 => EvalVal::Int(I256::from_le_bytes(read_bytes32_cur(data, pos)?)),
                2 => EvalVal::AdtVar(decode_prefix_varint4_core(data, pos)?),
                k => return Err(Gfc3Error::InvalidSort(k)),
            };
            let slot = vals
                .get_mut(var_tid as usize)
                .ok_or(Gfc3Error::TermCycleOrOob)?;
            *slot = assigned;
            a_idx += 1;
        }
        let mut i = 0usize;
        while i < self.term_count {
            charge_fuel(fuel, 1)?;
            let node = self.get_term(i as u32)?;
            let computed = match node {
                KernelTerm::BoolConst(b) => EvalVal::Bool(b),
                KernelTerm::IntConst(ci) => EvalVal::Int(self.get_const(ci)?),
                KernelTerm::Var { .. } => vals.get(i).copied().ok_or(Gfc3Error::TermCycleOrOob)?,
                KernelTerm::Not(a) => match vals.get(a as usize).copied() {
                    Some(EvalVal::Bool(b)) => EvalVal::Bool(!b),
                    _ => EvalVal::Unset,
                },
                KernelTerm::Eq(a, b) => {
                    let va = vals
                        .get(a as usize)
                        .copied()
                        .ok_or(Gfc3Error::TermCycleOrOob)?;
                    let vb = vals
                        .get(b as usize)
                        .copied()
                        .ok_or(Gfc3Error::TermCycleOrOob)?;
                    self.eval_eq_values(va, vb, &vals, fuel)?
                }
                KernelTerm::Le(a, b) => {
                    match (vals.get(a as usize).copied(), vals.get(b as usize).copied()) {
                        (Some(EvalVal::Int(x)), Some(EvalVal::Int(y))) => EvalVal::Bool(x <= y),
                        _ => EvalVal::Unset,
                    }
                }
                KernelTerm::Add(a, b) => {
                    match (vals.get(a as usize).copied(), vals.get(b as usize).copied()) {
                        (Some(EvalVal::Int(x)), Some(EvalVal::Int(y))) => {
                            EvalVal::Int(x.checked_add(y).ok_or(Gfc3Error::ArithmeticOverflow)?)
                        }
                        _ => EvalVal::Unset,
                    }
                }
                KernelTerm::MulConst { coeff_idx, a } => match vals.get(a as usize).copied() {
                    Some(EvalVal::Int(x)) => EvalVal::Int(
                        self.get_const(coeff_idx)?
                            .checked_mul(x)
                            .ok_or(Gfc3Error::ArithmeticOverflow)?,
                    ),
                    _ => EvalVal::Unset,
                },
                KernelTerm::AdtCtor { start, len, .. } => {
                    let mut all_set = true;
                    let mut k = 0usize;
                    while k < len as usize {
                        let aidx = (start as usize)
                            .checked_add(k)
                            .ok_or(Gfc3Error::CapacityExceeded)?;
                        let arg_tid = self.get_arg(aidx)?;
                        let arg_val = vals
                            .get(arg_tid as usize)
                            .copied()
                            .unwrap_or(EvalVal::Unset);
                        if arg_val == EvalVal::Unset {
                            all_set = false;
                            break;
                        }
                        k += 1;
                    }
                    if all_set {
                        EvalVal::AdtCtor(i as u32)
                    } else {
                        EvalVal::Unset
                    }
                }
                KernelTerm::App { .. } | KernelTerm::AdtProj { .. } => EvalVal::Unset,
            };
            let slot = vals.get_mut(i).ok_or(Gfc3Error::TermCycleOrOob)?;
            *slot = computed;
            i += 1;
        }
        let mut checked_clauses = 0usize;
        let mut ci = 0usize;
        while ci < self.input_clause_count {
            let meta = *self.clauses.get(ci).ok_or(Gfc3Error::AntiTautFailed)?;
            let is_premise = (meta.flags & CLAUSE_FLAG_IS_PREMISE) != 0;
            if is_premise == require_premise {
                checked_clauses += 1;
                let mut sat = false;
                let mut li = 0usize;
                while li < meta.len as usize {
                    let lit = self.get_clause_lit(meta, li)?;
                    let want = (lit & 1) == 0;
                    if vals.get((lit >> 1) as usize).copied() == Some(EvalVal::Bool(want)) {
                        sat = true;
                        break;
                    }
                    li += 1;
                }
                if !sat {
                    return Err(Gfc3Error::AntiTautFailed);
                }
            }
            ci += 1;
        }
        if checked_clauses == 0 {
            return Err(Gfc3Error::AntiTautFailed);
        }
        Ok(())
    }

    pub(crate) fn exec_anti_taut(
        &self,
        data: &[u8],
        pos: &mut usize,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        if sub5 == 0 {
            self.eval_anti_taut_witness(data, pos, true, fuel)
        } else if sub5 == 1 {
            // Dual-witness mode: w_sat satisfies all premise clauses (P),
            // and w_viol satisfies all non-premise / negated-goal clauses (!G).
            self.eval_anti_taut_witness(data, pos, true, fuel)?;
            self.eval_anti_taut_witness(data, pos, false, fuel)
        } else {
            Err(Gfc3Error::InvalidStepSub5(sub5))
        }
    }

    pub(crate) fn exec_del(
        &mut self,
        data: &[u8],
        pos: &mut usize,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        if sub5 != 0 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let n = decode_prefix_varint4_core(data, pos)? as usize;
        let mut i = 0usize;
        while i < n {
            charge_fuel(fuel, 1)?;
            let cid = decode_prefix_varint4_core(data, pos)?;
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
            i += 1;
        }
        Ok(())
    }

    fn read_term_list(
        &mut self,
        data: &[u8],
        pos: &mut usize,
        out: &mut [u32; CAP_STEP_LITS],
        fuel: &mut u64,
    ) -> Result<usize, Gfc3Error> {
        let count = decode_prefix_varint4_core(data, pos)? as usize;
        if count > CAP_STEP_LITS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let mut i = 0usize;
        while i < count {
            charge_fuel(fuel, 1)?;
            let t = decode_prefix_varint4_core(data, pos)?;
            if (t as usize) >= self.term_count {
                return Err(Gfc3Error::TermCycleOrOob);
            }
            self.require_sort(t, 1)?;
            let slot = out.get_mut(i).ok_or(Gfc3Error::CapacityExceeded)?;
            *slot = t;
            i += 1;
        }
        Ok(count)
    }

    pub(crate) fn exec_res_cons(
        &mut self,
        data: &[u8],
        pos: &mut usize,
        sub5: u8,
        fuel: &mut u64,
        res_cons_mask: &mut u8,
    ) -> Result<(), Gfc3Error> {
        if sub5 != 0x01 && sub5 != 0x02 && sub5 != 0x04 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let mut in_terms = [0u32; CAP_STEP_LITS];
        let in_count = self.read_term_list(data, pos, &mut in_terms, fuel)?;
        let mut out_terms = [0u32; CAP_STEP_LITS];
        let out_count = self.read_term_list(data, pos, &mut out_terms, fuel)?;
        let budget_term = decode_prefix_varint4_core(data, pos)?;
        if (budget_term as usize) >= self.term_count {
            return Err(Gfc3Error::TermCycleOrOob);
        }
        self.require_sort(budget_term, 1)?;
        let proof_cid = decode_prefix_varint4_core(data, pos)?;
        let meta = self.get_clause_meta(proof_cid)?;
        if meta.len != 1 {
            return Err(Gfc3Error::ResConsFailed);
        }
        let lit = self.get_clause_lit(meta, 0)?;
        if (lit & 1) != 0 {
            return Err(Gfc3Error::ResConsFailed);
        }
        let (lhs, rhs) = match self.get_term(lit >> 1)? {
            KernelTerm::Le(a, b) => (a, b),
            KernelTerm::Eq(a, b) => {
                self.require_sort(a, 1)?;
                self.require_sort(b, 1)?;
                (a, b)
            }
            _ => return Err(Gfc3Error::ResConsFailed),
        };
        let mut lf = KernelLinearForm::new();
        self.accumulate_linear(lhs, I256::ONE, &mut lf, fuel)?;
        self.accumulate_linear(rhs, I256::NEG_ONE, &mut lf, fuel)?;
        if sub5 == 0x01 {
            self.accumulate_linear(budget_term, I256::ONE, &mut lf, fuel)?;
        } else if sub5 == 0x02 {
            let mut oi = 0usize;
            while oi < out_count {
                let t = *out_terms.get(oi).ok_or(Gfc3Error::CapacityExceeded)?;
                self.accumulate_linear(t, I256::NEG_ONE, &mut lf, fuel)?;
                oi += 1;
            }
            let mut ii = 0usize;
            while ii < in_count {
                let t = *in_terms.get(ii).ok_or(Gfc3Error::CapacityExceeded)?;
                self.accumulate_linear(t, I256::ONE, &mut lf, fuel)?;
                ii += 1;
            }
            self.accumulate_linear(budget_term, I256::ONE, &mut lf, fuel)?;
        } else {
            let mut oi = 0usize;
            while oi < out_count {
                let t = *out_terms.get(oi).ok_or(Gfc3Error::CapacityExceeded)?;
                self.accumulate_linear(t, I256::NEG_ONE, &mut lf, fuel)?;
                oi += 1;
            }
            self.accumulate_linear(budget_term, I256::ONE, &mut lf, fuel)?;
        }
        if !lf.all_vars_zero() || lf.constant.is_neg() {
            return Err(Gfc3Error::ResConsFailed);
        }
        *res_cons_mask |= sub5;
        let out = [lit];
        self.push_clause(&out, 1, 0)
    }
}

/// Pure Aeneas-friendly `GFC3-v1 Raw` verification kernel (`T2.5` extraction entrypoint).
///
/// # Errors
/// Returns [`Gfc3Error`] on any header, digest, quota, syntax, or proof step violation.
pub fn verify_gfc3_core(
    input: &[u8],
    artifact_sha256: &[u8; 32],
    _ext_dispatch: ExtSlotDispatch,
) -> Result<Gfc3Verdict, Gfc3Error> {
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
    let mut res_cons_mask = 0u8;
    let mut steps_executed = 0u32;

    while pos < payload.len() {
        charge_fuel(&mut fuel, 1)?;
        steps_executed = steps_executed.saturating_add(1);
        let tag = read_u8_at(payload, &mut pos)?;
        let op = tag >> 5;
        let sub5 = tag & 0x1F;
        if op == OP_RUP_ADD {
            if st.exec_rup(payload, &mut pos, sub5, &mut fuel)? {
                derived_empty = true;
            }
        } else if op == OP_EQ_CHAIN {
            st.exec_eq_chain(payload, &mut pos, sub5, &mut fuel)?;
        } else if op == OP_ADT_RULE {
            st.exec_adt_rule(payload, &mut pos, sub5, &mut fuel)?;
        } else if op == OP_FARKAS_I256 {
            if st.exec_farkas(payload, &mut pos, sub5, &mut fuel)? {
                derived_empty = true;
            }
        } else if op == OP_ANTI_TAUT {
            st.exec_anti_taut(payload, &mut pos, sub5, &mut fuel)?;
            seen_anti_taut = true;
        } else if op == OP_DEL {
            st.exec_del(payload, &mut pos, sub5, &mut fuel)?;
        } else if op == OP_EXT_CALL {
            if sub5 >= GFC3_MAX_EXT_SLOTS {
                return Err(Gfc3Error::InvalidExtSlot(sub5));
            }
            return Err(Gfc3Error::ExtCheckerMissing(sub5));
        } else if op == OP_RES_CONS {
            st.exec_res_cons(payload, &mut pos, sub5, &mut fuel, &mut res_cons_mask)?;
        } else {
            return Err(Gfc3Error::InvalidStepSub5(op));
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
        invoked_ext_mask: 0,
        res_cons_mask,
        steps_executed,
        fuel_remaining: fuel,
    })
}
