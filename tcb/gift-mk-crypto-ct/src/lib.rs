#![no_std]
#![forbid(unsafe_code)]

//! Tier 2 Profile: Wall 2C v2 (`G-CT-1..4`) constant-time `.text.gift_ct` micro-kernel.

use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 12 in `mk_mask`).
pub const MK_ID: MkId = match MkId::new(12) {
    Some(id) => id,
    None => panic!("invalid MkId"),
};

/// Maximum tracked register index (`0..64`, bitmask-backed).
pub const MAX_REGS: u8 = 64;

const ATTEST_DOMAIN: &[u8] = b"GIFT-MK-CRYPTO-CT-V1\0";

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
    const NEXT: [EpiloguePhase; 7] = [
        EpiloguePhase::SimdAndFlagsZeroed,
        EpiloguePhase::CallerSavedZeroed,
        EpiloguePhase::LocalsZeroed,
        EpiloguePhase::CalleeRestored,
        EpiloguePhase::CalleeSlotsZeroed,
        EpiloguePhase::StackPopped,
        EpiloguePhase::Returned,
    ];
    let idx = phase as usize;
    if idx < 7 && idx == op as usize {
        Some(NEXT[idx])
    } else {
        None
    }
}

/// Register index (`0..64`) tracked by the constant-time taint verifier.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Reg(pub u8);

/// Variable-latency arithmetic operations forbidden on secret operands (`G-CT-3`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum VarLatencyKind {
    Div,
    Rem,
    Fdiv,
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
    InvalidEpilogueOrder {
        func_id: u32,
    },
    NonCtCallee {
        func_id: u32,
        instr_idx: usize,
        callee_id: u32,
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
pub fn verify_ct_module(module: &CtModule<'_>) -> Result<CtVerdict, CtViolation> {
    if module.functions.is_empty() {
        return Err(CtViolation::EmptyModule);
    }
    for (i, f) in module.functions.iter().enumerate() {
        if !f.in_gift_ct_section {
            return Err(CtViolation::NotInGiftCtSection { func_id: f.id });
        }
        if module.functions[i + 1..].iter().any(|o| o.id == f.id) {
            return Err(CtViolation::DuplicateFunctionId { func_id: f.id });
        }
    }
    let total_instrs: usize = module.functions.iter().map(|f| f.instrs.len()).sum();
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
                set_bit(&mut taint, d, s);
            }
            MemStore {
                base,
                index: ix,
                val,
            } => {
                h.update(&[7, base.0, opt(ix), val.0]);
                rb(val)?;
                check_addr(taint, fid, idx, base, ix)?;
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
                        return Err(SecretVarLatencyOp {
                            func_id: fid,
                            instr_idx: idx,
                            kind,
                            reg,
                        });
                    }
                }
                set_bit(&mut taint, d, false);
            }
            DirectCall {
                callee_id: id,
                dst,
                returns_secret: s,
            } => {
                h.update(&[9, opt(dst), s as u8]);
                h.update(&id.to_le_bytes());
                if !funcs.iter().any(|f| f.id == id && f.in_gift_ct_section) {
                    return Err(NonCtCallee {
                        func_id: fid,
                        instr_idx: idx,
                        callee_id: id,
                    });
                }
                if let Some(r) = dst {
                    set_bit(&mut taint, rb(r)?, s);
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

/// Wave 0 fail-closed verification stub; returns `EvidenceLevel::Trust`.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

#[cfg(test)]
mod tests {
    use super::*;
    use CtInstr::*;
    use CtViolation::*;
    use EpilogueOp::*;
    use VarLatencyKind::*;

    const VALID_EPILOGUE: [EpilogueOp; 7] = [
        ZeroSimdAndFlags,
        ZeroCallerSaved,
        ZeroLocalSlots,
        RestoreCalleeSaved,
        ZeroCalleeSaveSlots,
        PopStackFrame,
        RetInstr,
    ];

    fn ct_fn<'a>(
        id: u32,
        mask: u64,
        instrs: &'a [CtInstr],
        epi: &'a [EpilogueOp],
    ) -> CtFunction<'a> {
        CtFunction {
            id,
            in_gift_ct_section: true,
            secret_param_mask: mask,
            instrs,
            epilogue: epi,
        }
    }
    fn run(mask: u64, instrs: &[CtInstr], epi: &[EpilogueOp]) -> Result<CtVerdict, CtViolation> {
        let functions = &[ct_fn(1, mask, instrs, epi)];
        verify_ct_module(&CtModule {
            functions,
            ct_abi_taint_sha256: [0; 32],
        })
    }

    #[test]
    fn mk_id_and_epilogue_pre_pop_order() {
        assert_eq!(MK_ID.get(), 12);
        assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
        let ph = VALID_EPILOGUE
            .iter()
            .try_fold(EpiloguePhase::Active, |p, &o| step_epilogue(p, o));
        assert_eq!(ph, Some(EpiloguePhase::Returned));
        assert_eq!(
            step_epilogue(EpiloguePhase::LocalsZeroed, PopStackFrame),
            None
        );
        assert_eq!(
            step_epilogue(EpiloguePhase::StackPopped, ZeroLocalSlots),
            None
        );
    }

    #[test]
    fn valid_ct_routine_passes_all_rules() {
        let (r0, r1, r2, r3, r4, r5, r6) = (Reg(0), Reg(1), Reg(2), Reg(3), Reg(4), Reg(5), Reg(6));
        let hi = &[ConstTimeUnary { dst: r0, src: r0 }];
        let helper = ct_fn(2, 0b01, hi, &VALID_EPILOGUE);
        let instrs = [
            LoadImm { dst: r2 },
            Branch { cond: r2 },
            MemLoad {
                dst: r3,
                base: r1,
                index: Some(r2),
                loads_secret: true,
            },
            ConstTimeAlu {
                dst: r4,
                lhs: r0,
                rhs: r3,
            },
            MemStore {
                base: r1,
                index: Some(r2),
                val: r4,
            },
            VarLatencyOp {
                kind: Div,
                dst: r5,
                lhs: r1,
                rhs: r2,
            },
            DirectCall {
                callee_id: 2,
                dst: Some(r6),
                returns_secret: true,
            },
        ];
        let functions = &[ct_fn(1, 0b01, &instrs, &VALID_EPILOGUE), helper];
        let v = verify_ct_module(&CtModule {
            functions,
            ct_abi_taint_sha256: [0xAB; 32],
        })
        .unwrap();
        assert_eq!(
            (v.evidence, v.receipt.mk_id()),
            (EvidenceLevel::Proven, MK_ID)
        );
        assert_eq!((v.functions_verified, v.instrs_verified), (2, 8));
    }

    #[test]
    fn g_ct_1_and_2_reject_secret_branch_and_mem_addr() {
        let (r0, r1, r2, r3) = (Reg(0), Reg(1), Reg(2), Reg(3));
        let i1 = &[
            ConstTimeAlu {
                dst: r2,
                lhs: r0,
                rhs: r1,
            },
            Branch { cond: r2 },
        ];
        let e1 = SecretTaintedBranch {
            func_id: 1,
            instr_idx: 1,
            reg: r2,
        };
        assert_eq!(run(0b01, i1, &[]), Err(e1));
        let i2 = &[MemLoad {
            dst: r3,
            base: r0,
            index: Some(r1),
            loads_secret: false,
        }];
        let e2 = SecretTaintedMemAddr {
            func_id: 1,
            instr_idx: 0,
            reg: r1,
        };
        assert_eq!(run(0b10, i2, &[]), Err(e2));
    }

    #[test]
    fn g_ct_3_and_4_reject_var_latency_and_non_ct_or_indirect_calls() {
        let (r0, r1, r2) = (Reg(0), Reg(1), Reg(2));
        for kind in [Div, Rem, Fdiv] {
            let i = &[VarLatencyOp {
                kind,
                dst: r2,
                lhs: r1,
                rhs: r0,
            }];
            let e = SecretVarLatencyOp {
                func_id: 1,
                instr_idx: 0,
                kind,
                reg: r0,
            };
            assert_eq!(run(0b01, i, &[]), Err(e));
        }
        let i = &[DirectCall {
            callee_id: 99,
            dst: None,
            returns_secret: false,
        }];
        let e = NonCtCallee {
            func_id: 1,
            instr_idx: 0,
            callee_id: 99,
        };
        assert_eq!(run(0, i, &[]), Err(e));
        let ei = IndirectOrPortDispatch {
            func_id: 1,
            instr_idx: 0,
        };
        for instr in [IndirectCall, PortDispatch { port_id: 7 }] {
            assert_eq!(run(0, &[instr], &[]), Err(ei));
        }
    }

    #[test]
    fn rejects_empty_epilogue_and_binds_instrs_to_receipt() {
        let e = InvalidEpilogueOrder { func_id: 1 };
        assert_eq!(run(0, &[LoadImm { dst: Reg(0) }], &[]), Err(e));
        let v1 = run(0, &[LoadImm { dst: Reg(0) }], &VALID_EPILOGUE).unwrap();
        let v2 = run(0, &[LoadImm { dst: Reg(1) }], &VALID_EPILOGUE).unwrap();
        assert_ne!(v1.receipt.digest(), v2.receipt.digest());
    }
}
