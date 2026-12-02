// SPDX-License-Identifier: MPL-2.0
//! Tier 2 Profile: Wall 2C v2 (`G-CT-1..4`) constant-time `.text.gift_ct` micro-kernel.

#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)
)]

use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 12 in `mk_mask`).
pub const MK_ID: MkId = match MkId::new(12) {
    Some(id) => id,
    None => panic!("invalid MkId"),
};

/// Maximum tracked register index (`0..64`, bitmask-backed).
pub const MAX_REGS: u8 = 64;

const ATTEST_DOMAIN: &[u8] = b"GIFT-MK-CRYPTO-CT-V2\0";

/// `G-CT-3` strict pre-pop epilogue zeroization phase state machine.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EpiloguePhase {
    Active,
    SimdAndFlagsZeroed,
    CallerSavedZeroed,
    LocalsZeroed,
    CalleeRestored,
    CalleeSlotsZeroed,
    StackPopped,
    Returned,
}

/// Abstract epilogue instruction events for `G-CT-3` pre-pop ordering checks.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EpilogueOp {
    ZeroSimdAndFlags,
    ZeroCallerSaved,
    ZeroLocalSlots,
    RestoreCalleeSaved,
    ZeroCalleeSaveSlots,
    PopStackFrame,
    RetInstr,
}

/// Advances the `G-CT-3` pre-pop epilogue state machine; rejects out-of-order or post-pop writes.
#[must_use]
pub const fn step_epilogue(phase: EpiloguePhase, op: EpilogueOp) -> Option<EpiloguePhase> {
    use EpilogueOp::*;
    use EpiloguePhase::*;
    match (phase, op) {
        (Active, ZeroSimdAndFlags) => Some(SimdAndFlagsZeroed),
        (SimdAndFlagsZeroed, ZeroCallerSaved) => Some(CallerSavedZeroed),
        (CallerSavedZeroed, ZeroLocalSlots) => Some(LocalsZeroed),
        (LocalsZeroed, RestoreCalleeSaved) => Some(CalleeRestored),
        (CalleeRestored, ZeroCalleeSaveSlots) => Some(CalleeSlotsZeroed),
        (CalleeSlotsZeroed, PopStackFrame) => Some(StackPopped),
        (StackPopped, RetInstr) => Some(Returned),
        _ => None,
    }
}

/// Returns `true` when signed negation of `val` traps on `i64::MIN` overflow (`0 - i64::MIN`).
#[must_use]
pub const fn is_signed_min_neg_trap(val: i64) -> bool {
    val.checked_neg().is_none()
}

/// Returns `true` when signed division or remainder traps (`rhs == 0` or `i64::MIN / -1`).
#[must_use]
pub const fn is_signed_min_div_trap(lhs: i64, rhs: i64) -> bool {
    lhs.checked_div(rhs).is_none()
}

/// Register index (`0..64`) tracked by the constant-time taint verifier.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Reg(pub u8);

/// Variable-latency or trapping arithmetic operations forbidden on secret operands (`G-CT-3`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum VarLatencyKind {
    Div,
    Rem,
    Fdiv,
    SignedMinDiv,
    SignedMinNeg,
}

/// Specific `i64::MIN` signed-overflow trap class rejected in `.text.gift_ct`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SignedMinTrapKind {
    NegOverflow,
    DivMinByNegOne,
}

/// Abstract instruction stream audited in `.text.gift_ct`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CtInstr {
    ConstTimeAlu {
        dst: Reg,
        lhs: Reg,
        rhs: Reg,
    },
    ConstTimeUnary {
        dst: Reg,
        src: Reg,
    },
    SignedNeg {
        dst: Reg,
        src: Reg,
        checked_min_guard: bool,
    },
    LoadImm {
        dst: Reg,
    },
    MarkSecret {
        dst: Reg,
    },
    Branch {
        cond: Reg,
    },
    MemLoad {
        dst: Reg,
        base: Reg,
        index: Option<Reg>,
        loads_secret: bool,
    },
    MemStore {
        base: Reg,
        index: Option<Reg>,
        val: Reg,
    },
    VarLatencyOp {
        kind: VarLatencyKind,
        dst: Reg,
        lhs: Reg,
        rhs: Reg,
    },
    DirectCall {
        callee_id: u32,
        arg_mask: u64,
        dst: Option<Reg>,
        returns_secret: bool,
    },
    IndirectCall,
    PortDispatch {
        port_id: u32,
    },
}

/// A single function in a `.text.gift_ct` audit unit.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct CtFunction<'a> {
    pub id: u32,
    pub in_gift_ct_section: bool,
    pub secret_param_mask: u64,
    pub instrs: &'a [CtInstr],
    pub epilogue: &'a [EpilogueOp],
}

/// A `.text.gift_ct` module anchored to Gate 0's `ct_abi_taint_sha256`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct CtModule<'a> {
    pub functions: &'a [CtFunction<'a>],
    pub ct_abi_taint_sha256: [u8; 32],
}

/// Fail-closed violation reported by [`verify_ct_module`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CtViolation {
    EmptyModule,
    InstructionCountOverflow,
    DuplicateFunctionId {
        func_id: u32,
    },
    NotInGiftCtSection {
        func_id: u32,
    },
    InvalidRegister {
        func_id: u32,
        instr_idx: usize,
        reg: Reg,
    },
    SecretTaintedBranch {
        func_id: u32,
        instr_idx: usize,
        reg: Reg,
    },
    SecretTaintedMemAddr {
        func_id: u32,
        instr_idx: usize,
        reg: Reg,
    },
    SecretVarLatencyOp {
        func_id: u32,
        instr_idx: usize,
        kind: VarLatencyKind,
        reg: Reg,
    },
    SecretSignedMinTrap {
        func_id: u32,
        instr_idx: usize,
        kind: SignedMinTrapKind,
        reg: Reg,
    },
    InvalidEpilogueOrder {
        func_id: u32,
    },
    NonCtCallee {
        func_id: u32,
        instr_idx: usize,
        callee_id: u32,
    },
    SecretArgMismatch {
        func_id: u32,
        instr_idx: usize,
        callee_id: u32,
        leaked_arg_mask: u64,
    },
    IndirectOrPortDispatch {
        func_id: u32,
        instr_idx: usize,
    },
}

/// Attested verdict produced when a `.text.gift_ct` module passes `G-CT-1..4`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct CtVerdict {
    pub receipt: CoreReceipt,
    pub evidence: EvidenceLevel,
    pub functions_verified: usize,
    pub instrs_verified: usize,
}

fn reg_bit(func_id: u32, instr_idx: usize, reg: Reg) -> Result<u64, CtViolation> {
    if reg.0 < MAX_REGS {
        Ok(1u64 << reg.0)
    } else {
        Err(CtViolation::InvalidRegister {
            func_id,
            instr_idx,
            reg,
        })
    }
}

fn set_bit(taint: &mut u64, bit: u64, secret: bool) {
    if secret {
        *taint |= bit;
    } else {
        *taint &= !bit;
    }
}

fn check_addr(
    taint: u64,
    fid: u32,
    idx: usize,
    b: Reg,
    ix: Option<Reg>,
) -> Result<(), CtViolation> {
    for reg in [Some(b), ix].into_iter().flatten() {
        if (taint & reg_bit(fid, idx, reg)?) != 0 {
            return Err(CtViolation::SecretTaintedMemAddr {
                func_id: fid,
                instr_idx: idx,
                reg,
            });
        }
    }
    Ok(())
}

/// Verifies a `.text.gift_ct` module against `G-CT-1..4` and seals a [`CtVerdict`].
///
/// # Errors
///
/// Returns [`CtViolation`] fail-closed if the module is empty, contains duplicate or non-CT
/// functions, exhibits secret-dependent branches/addresses/variable-latency ops/`i64::MIN` traps,
/// violates epilogue zeroization order, or invokes indirect/port dispatch.
pub fn verify_ct_module(module: &CtModule<'_>) -> Result<CtVerdict, CtViolation> {
    if module.functions.is_empty() {
        return Err(CtViolation::EmptyModule);
    }
    for (i, f) in module.functions.iter().enumerate() {
        if !f.in_gift_ct_section {
            return Err(CtViolation::NotInGiftCtSection { func_id: f.id });
        }
        if module
            .functions
            .iter()
            .skip(i.saturating_add(1))
            .any(|o| o.id == f.id)
        {
            return Err(CtViolation::DuplicateFunctionId { func_id: f.id });
        }
    }
    let total_instrs = module
        .functions
        .iter()
        .try_fold(0usize, |acc, f| acc.checked_add(f.instrs.len()))
        .ok_or(CtViolation::InstructionCountOverflow)?;
    let mut h = Sha256::new();
    h.update(ATTEST_DOMAIN);
    h.update(&module.ct_abi_taint_sha256);
    h.update(&(module.functions.len() as u64).to_le_bytes());
    h.update(&(total_instrs as u64).to_le_bytes());
    for func in module.functions {
        verify_and_hash_fn(func, module.functions, &mut h)?;
    }
    Ok(CtVerdict {
        receipt: CoreReceipt::seal(MK_ID, EvidenceLevel::Proven, &h.finalize()),
        evidence: EvidenceLevel::Proven,
        functions_verified: module.functions.len(),
        instrs_verified: total_instrs,
    })
}

fn verify_and_hash_fn(
    func: &CtFunction<'_>,
    funcs: &[CtFunction<'_>],
    h: &mut Sha256,
) -> Result<(), CtViolation> {
    use CtInstr::*;
    use CtViolation::*;
    let fid = func.id;
    h.update(&fid.to_le_bytes());
    h.update(&func.secret_param_mask.to_le_bytes());
    h.update(&(func.instrs.len() as u64).to_le_bytes());
    let mut taint = func.secret_param_mask;
    // Conservative memory-taint lattice bit: once any secret value is spilled to memory,
    // all subsequent loads inherit secret taint to prevent stack/alias taint laundering.
    let mut mem_tainted = false;
    let opt = |r: Option<Reg>| r.map_or(0xFF, |x| x.0);
    for (idx, &instr) in func.instrs.iter().enumerate() {
        let rb = |r| reg_bit(fid, idx, r);
        match instr {
            ConstTimeAlu { dst, lhs, rhs } => {
                h.update(&[1, dst.0, lhs.0, rhs.0]);
                let (d, m) = (rb(dst)?, rb(lhs)? | rb(rhs)?);
                let t = (taint & m) != 0;
                set_bit(&mut taint, d, t);
            }
            ConstTimeUnary { dst, src } => {
                h.update(&[2, dst.0, src.0]);
                let (d, s) = (rb(dst)?, rb(src)?);
                let t = (taint & s) != 0;
                set_bit(&mut taint, d, t);
            }
            SignedNeg {
                dst,
                src,
                checked_min_guard,
            } => {
                h.update(&[10, dst.0, src.0, u8::from(checked_min_guard)]);
                let (d, s) = (rb(dst)?, rb(src)?);
                let secret = (taint & s) != 0;
                if secret && !checked_min_guard {
                    return Err(SecretSignedMinTrap {
                        func_id: fid,
                        instr_idx: idx,
                        kind: SignedMinTrapKind::NegOverflow,
                        reg: src,
                    });
                }
                set_bit(&mut taint, d, secret);
            }
            LoadImm { dst } => {
                h.update(&[3, dst.0]);
                set_bit(&mut taint, rb(dst)?, false);
            }
            MarkSecret { dst } => {
                h.update(&[4, dst.0]);
                set_bit(&mut taint, rb(dst)?, true);
            }
            Branch { cond } => {
                h.update(&[5, cond.0]);
                if (taint & rb(cond)?) != 0 {
                    return Err(SecretTaintedBranch {
                        func_id: fid,
                        instr_idx: idx,
                        reg: cond,
                    });
                }
            }
            MemLoad {
                dst,
                base,
                index: ix,
                loads_secret: s,
            } => {
                h.update(&[6, dst.0, base.0, opt(ix), s as u8]);
                let d = rb(dst)?;
                check_addr(taint, fid, idx, base, ix)?;
                set_bit(&mut taint, d, s || mem_tainted);
            }
            MemStore {
                base,
                index: ix,
                val,
            } => {
                h.update(&[7, base.0, opt(ix), val.0]);
                let v = rb(val)?;
                check_addr(taint, fid, idx, base, ix)?;
                if (taint & v) != 0 {
                    mem_tainted = true;
                }
            }
            VarLatencyOp {
                kind,
                dst,
                lhs,
                rhs,
            } => {
                h.update(&[8, kind as u8, dst.0, lhs.0, rhs.0]);
                let (d, l, r) = (rb(dst)?, rb(lhs)?, rb(rhs)?);
                for (b, reg) in [(l, lhs), (r, rhs)] {
                    if (taint & b) != 0 {
                        return Err(match kind {
                            VarLatencyKind::SignedMinDiv => SecretSignedMinTrap {
                                func_id: fid,
                                instr_idx: idx,
                                kind: SignedMinTrapKind::DivMinByNegOne,
                                reg,
                            },
                            VarLatencyKind::SignedMinNeg => SecretSignedMinTrap {
                                func_id: fid,
                                instr_idx: idx,
                                kind: SignedMinTrapKind::NegOverflow,
                                reg,
                            },
                            VarLatencyKind::Div | VarLatencyKind::Rem | VarLatencyKind::Fdiv => {
                                SecretVarLatencyOp {
                                    func_id: fid,
                                    instr_idx: idx,
                                    kind,
                                    reg,
                                }
                            }
                        });
                    }
                }
                set_bit(&mut taint, d, false);
            }
            DirectCall {
                callee_id: id,
                arg_mask,
                dst,
                returns_secret: s,
            } => {
                h.update(&[9, opt(dst), s as u8]);
                h.update(&id.to_le_bytes());
                h.update(&arg_mask.to_le_bytes());
                let Some(callee) = funcs.iter().find(|f| f.id == id && f.in_gift_ct_section) else {
                    return Err(NonCtCallee {
                        func_id: fid,
                        instr_idx: idx,
                        callee_id: id,
                    });
                };
                let secret_args = taint & arg_mask;
                let leaked_arg_mask = secret_args & !callee.secret_param_mask;
                if leaked_arg_mask != 0 {
                    return Err(SecretArgMismatch {
                        func_id: fid,
                        instr_idx: idx,
                        callee_id: id,
                        leaked_arg_mask,
                    });
                }
                if secret_args != 0 {
                    mem_tainted = true;
                }
                if let Some(r) = dst {
                    set_bit(&mut taint, rb(r)?, s || secret_args != 0 || mem_tainted);
                }
            }
            IndirectCall | PortDispatch { .. } => {
                return Err(IndirectOrPortDispatch {
                    func_id: fid,
                    instr_idx: idx,
                });
            }
        }
    }
    h.update(&(func.epilogue.len() as u64).to_le_bytes());
    let mut phase = EpiloguePhase::Active;
    for &op in func.epilogue {
        h.update(&[op as u8]);
        phase = step_epilogue(phase, op).ok_or(InvalidEpilogueOrder { func_id: fid })?;
    }
    (phase == EpiloguePhase::Returned)
        .then_some(())
        .ok_or(InvalidEpilogueOrder { func_id: fid })
}
