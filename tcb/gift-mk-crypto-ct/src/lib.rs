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
    match (phase, op) {
        (EpiloguePhase::Active, EpilogueOp::ZeroSimdAndFlags) => Some(EpiloguePhase::SimdAndFlagsZeroed),
        (EpiloguePhase::SimdAndFlagsZeroed, EpilogueOp::ZeroCallerSaved) => Some(EpiloguePhase::CallerSavedZeroed),
        (EpiloguePhase::CallerSavedZeroed, EpilogueOp::ZeroLocalSlots) => Some(EpiloguePhase::LocalsZeroed),
        (EpiloguePhase::LocalsZeroed, EpilogueOp::RestoreCalleeSaved) => Some(EpiloguePhase::CalleeRestored),
        (EpiloguePhase::CalleeRestored, EpilogueOp::ZeroCalleeSaveSlots) => Some(EpiloguePhase::CalleeSlotsZeroed),
        (EpiloguePhase::CalleeSlotsZeroed, EpilogueOp::PopStackFrame) => Some(EpiloguePhase::StackPopped),
        (EpiloguePhase::StackPopped, EpilogueOp::RetInstr) => Some(EpiloguePhase::Returned),
        _ => None,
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
    ConstTimeAlu { dst: Reg, lhs: Reg, rhs: Reg },
    ConstTimeUnary { dst: Reg, src: Reg },
    LoadImm { dst: Reg },
    MarkSecret { dst: Reg },
    Branch { cond: Reg },
    MemLoad { dst: Reg, base: Reg, index: Option<Reg>, loads_secret: bool },
    MemStore { base: Reg, index: Option<Reg>, val: Reg },
    VarLatencyOp { kind: VarLatencyKind, dst: Reg, lhs: Reg, rhs: Reg },
    DirectCall { callee_id: u32, dst: Option<Reg>, returns_secret: bool },
    IndirectCall,
    PortDispatch { port_id: u32 },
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
    DuplicateFunctionId { func_id: u32 },
    NotInGiftCtSection { func_id: u32 },
    InvalidRegister { func_id: u32, instr_idx: usize, reg: Reg },
    SecretTaintedBranch { func_id: u32, instr_idx: usize, reg: Reg },
    SecretTaintedMemAddr { func_id: u32, instr_idx: usize, reg: Reg },
    SecretVarLatencyOp { func_id: u32, instr_idx: usize, kind: VarLatencyKind, reg: Reg },
    InvalidEpilogueOrder { func_id: u32 },
    NonCtCallee { func_id: u32, instr_idx: usize, callee_id: u32 },
    IndirectOrPortDispatch { func_id: u32, instr_idx: usize },
}

/// Attested verdict produced when a `.text.gift_ct` module passes `G-CT-1..4`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct CtVerdict {
    pub receipt: CoreReceipt,
    pub evidence: EvidenceLevel,
    pub functions_verified: usize,
    pub instrs_verified: usize,
}

fn check_reg(func_id: u32, instr_idx: usize, reg: Reg) -> Result<u64, CtViolation> {
    if reg.0 < MAX_REGS {
        Ok(1u64 << reg.0)
    } else {
        Err(CtViolation::InvalidRegister { func_id, instr_idx, reg })
    }
}

fn check_mem_addr(
    taint: u64,
    func_id: u32,
    instr_idx: usize,
    base: Reg,
    index: Option<Reg>,
) -> Result<(), CtViolation> {
    if (taint & check_reg(func_id, instr_idx, base)?) != 0 {
        return Err(CtViolation::SecretTaintedMemAddr { func_id, instr_idx, reg: base });
    }
    if let Some(ix) = index
        && (taint & check_reg(func_id, instr_idx, ix)?) != 0
    {
        return Err(CtViolation::SecretTaintedMemAddr { func_id, instr_idx, reg: ix });
    }
    Ok(())
}

fn set_taint(taint: &mut u64, bit: u64, is_secret: bool) {
    if is_secret { *taint |= bit; } else { *taint &= !bit; }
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
        if module.functions.iter().skip(i + 1).any(|o| o.id == f.id) {
            return Err(CtViolation::DuplicateFunctionId { func_id: f.id });
        }
    }

    let mut total_instrs = 0usize;
    for func in module.functions {
        verify_ct_function(func, module.functions)?;
        total_instrs += func.instrs.len();
    }

    let binding = compute_binding(module, total_instrs);
    let receipt = CoreReceipt::seal(MK_ID, EvidenceLevel::Proven, &binding);
    Ok(CtVerdict {
        receipt,
        evidence: EvidenceLevel::Proven,
        functions_verified: module.functions.len(),
        instrs_verified: total_instrs,
    })
}

fn verify_ct_function(
    func: &CtFunction<'_>,
    all_ct_funcs: &[CtFunction<'_>],
) -> Result<(), CtViolation> {
    let mut taint = func.secret_param_mask;
    for (idx, &instr) in func.instrs.iter().enumerate() {
        match instr {
            CtInstr::ConstTimeAlu { dst, lhs, rhs } => {
                let (d, l, r) = (check_reg(func.id, idx, dst)?, check_reg(func.id, idx, lhs)?, check_reg(func.id, idx, rhs)?);
                { let t = (taint & (l | r)) != 0; set_taint(&mut taint, d, t); }
            }
            CtInstr::ConstTimeUnary { dst, src } => {
                let (d, s) = (check_reg(func.id, idx, dst)?, check_reg(func.id, idx, src)?);
                { let t = (taint & s) != 0; set_taint(&mut taint, d, t); }
            }
            CtInstr::LoadImm { dst } => set_taint(&mut taint, check_reg(func.id, idx, dst)?, false),
            CtInstr::MarkSecret { dst } => set_taint(&mut taint, check_reg(func.id, idx, dst)?, true),
            CtInstr::Branch { cond } => {
                if (taint & check_reg(func.id, idx, cond)?) != 0 {
                    return Err(CtViolation::SecretTaintedBranch { func_id: func.id, instr_idx: idx, reg: cond });
                }
            }
            CtInstr::MemLoad { dst, base, index, loads_secret } => {
                let d = check_reg(func.id, idx, dst)?;
                check_mem_addr(taint, func.id, idx, base, index)?;
                set_taint(&mut taint, d, loads_secret);
            }
            CtInstr::MemStore { base, index, val } => {
                let _ = check_reg(func.id, idx, val)?;
                check_mem_addr(taint, func.id, idx, base, index)?;
            }
            CtInstr::VarLatencyOp { kind, dst, lhs, rhs } => {
                let (d, l, r) = (check_reg(func.id, idx, dst)?, check_reg(func.id, idx, lhs)?, check_reg(func.id, idx, rhs)?);
                if (taint & l) != 0 {
                    return Err(CtViolation::SecretVarLatencyOp { func_id: func.id, instr_idx: idx, kind, reg: lhs });
                }
                if (taint & r) != 0 {
                    return Err(CtViolation::SecretVarLatencyOp { func_id: func.id, instr_idx: idx, kind, reg: rhs });
                }
                set_taint(&mut taint, d, false);
            }
            CtInstr::DirectCall { callee_id, dst, returns_secret } => {
                if !all_ct_funcs.iter().any(|f| f.id == callee_id && f.in_gift_ct_section) {
                    return Err(CtViolation::NonCtCallee { func_id: func.id, instr_idx: idx, callee_id });
                }
                if let Some(dst_reg) = dst {
                    set_taint(&mut taint, check_reg(func.id, idx, dst_reg)?, returns_secret);
                }
            }
            CtInstr::IndirectCall | CtInstr::PortDispatch { .. } => {
                return Err(CtViolation::IndirectOrPortDispatch { func_id: func.id, instr_idx: idx });
            }
        }
    }

    let mut phase = EpiloguePhase::Active;
    for &op in func.epilogue {
        phase = step_epilogue(phase, op).ok_or(CtViolation::InvalidEpilogueOrder { func_id: func.id })?;
    }
    if phase != EpiloguePhase::Returned {
        return Err(CtViolation::InvalidEpilogueOrder { func_id: func.id });
    }
    Ok(())
}

fn compute_binding(module: &CtModule<'_>, total_instrs: usize) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(ATTEST_DOMAIN);
    h.update(&module.ct_abi_taint_sha256);
    h.update(&(module.functions.len() as u64).to_le_bytes());
    h.update(&(total_instrs as u64).to_le_bytes());
    for f in module.functions {
        h.update(&f.id.to_le_bytes());
        h.update(&f.secret_param_mask.to_le_bytes());
        h.update(&(f.instrs.len() as u64).to_le_bytes());
        for &instr in f.instrs {
            match instr {
                CtInstr::ConstTimeAlu { dst, lhs, rhs } => h.update(&[1, dst.0, lhs.0, rhs.0]),
                CtInstr::ConstTimeUnary { dst, src } => h.update(&[2, dst.0, src.0]),
                CtInstr::LoadImm { dst } => h.update(&[3, dst.0]),
                CtInstr::MarkSecret { dst } => h.update(&[4, dst.0]),
                CtInstr::Branch { cond } => h.update(&[5, cond.0]),
                CtInstr::MemLoad { dst, base, index, loads_secret } => {
                    h.update(&[6, dst.0, base.0, index.map_or(0xFF, |r| r.0), u8::from(loads_secret)]);
                }
                CtInstr::MemStore { base, index, val } => {
                    h.update(&[7, base.0, index.map_or(0xFF, |r| r.0), val.0]);
                }
                CtInstr::VarLatencyOp { kind, dst, lhs, rhs } => h.update(&[8, kind as u8, dst.0, lhs.0, rhs.0]),
                CtInstr::DirectCall { callee_id, dst, returns_secret } => {
                    h.update(&[9, dst.map_or(0xFF, |r| r.0), u8::from(returns_secret)]);
                    h.update(&callee_id.to_le_bytes());
                }
                CtInstr::IndirectCall => h.update(&[10]),
                CtInstr::PortDispatch { port_id } => { h.update(&[11]); h.update(&port_id.to_le_bytes()); }
            }
        }
        h.update(&(f.epilogue.len() as u64).to_le_bytes());
        for &op in f.epilogue { h.update(&[op as u8]); }
    }
    h.finalize()
}

/// Wave 0 fail-closed verification stub; returns `EvidenceLevel::Trust`.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID_EPILOGUE: [EpilogueOp; 7] = [
        EpilogueOp::ZeroSimdAndFlags,
        EpilogueOp::ZeroCallerSaved,
        EpilogueOp::ZeroLocalSlots,
        EpilogueOp::RestoreCalleeSaved,
        EpilogueOp::ZeroCalleeSaveSlots,
        EpilogueOp::PopStackFrame,
        EpilogueOp::RetInstr,
    ];

    #[test]
    fn mk_id_and_epilogue_pre_pop_order() {
        assert_eq!(MK_ID.get(), 12);
        assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
        let mut phase = EpiloguePhase::Active;
        for op in VALID_EPILOGUE {
            phase = step_epilogue(phase, op).expect("valid G-CT-3 transition");
        }
        assert_eq!(phase, EpiloguePhase::Returned);
        assert_eq!(step_epilogue(EpiloguePhase::LocalsZeroed, EpilogueOp::PopStackFrame), None);
        assert_eq!(step_epilogue(EpiloguePhase::StackPopped, EpilogueOp::ZeroLocalSlots), None);
    }

    #[test]
    fn valid_ct_routine_passes_all_rules() {
        let helper = CtFunction {
            id: 2, in_gift_ct_section: true, secret_param_mask: 0b01,
            instrs: &[CtInstr::ConstTimeUnary { dst: Reg(0), src: Reg(0) }],
            epilogue: &VALID_EPILOGUE,
        };
        let main_ct = CtFunction {
            id: 1, in_gift_ct_section: true, secret_param_mask: 0b01,
            instrs: &[
                CtInstr::LoadImm { dst: Reg(2) },
                CtInstr::Branch { cond: Reg(2) },
                CtInstr::MemLoad { dst: Reg(3), base: Reg(1), index: Some(Reg(2)), loads_secret: true },
                CtInstr::ConstTimeAlu { dst: Reg(4), lhs: Reg(0), rhs: Reg(3) },
                CtInstr::MemStore { base: Reg(1), index: Some(Reg(2)), val: Reg(4) },
                CtInstr::VarLatencyOp { kind: VarLatencyKind::Div, dst: Reg(5), lhs: Reg(1), rhs: Reg(2) },
                CtInstr::DirectCall { callee_id: 2, dst: Some(Reg(6)), returns_secret: true },
            ],
            epilogue: &VALID_EPILOGUE,
        };
        let v = verify_ct_module(&CtModule { functions: &[main_ct, helper], ct_abi_taint_sha256: [0xAB; 32] })
            .expect("valid CT module should pass");
        assert_eq!(v.evidence, EvidenceLevel::Proven);
        assert_eq!(v.receipt.mk_id(), MK_ID);
        assert_eq!(v.functions_verified, 2);
        assert_eq!(v.instrs_verified, 8);
    }

    #[test]
    fn g_ct_1_and_2_reject_secret_branch_and_mem_addr() {
        let bad_branch = CtFunction {
            id: 1, in_gift_ct_section: true, secret_param_mask: 0b01,
            instrs: &[
                CtInstr::ConstTimeAlu { dst: Reg(2), lhs: Reg(0), rhs: Reg(1) },
                CtInstr::Branch { cond: Reg(2) },
            ],
            epilogue: &[],
        };
        assert_eq!(
            verify_ct_module(&CtModule { functions: &[bad_branch], ct_abi_taint_sha256: [0; 32] }),
            Err(CtViolation::SecretTaintedBranch { func_id: 1, instr_idx: 1, reg: Reg(2) })
        );

        let bad_addr = CtFunction {
            id: 1, in_gift_ct_section: true, secret_param_mask: 0b10,
            instrs: &[CtInstr::MemLoad { dst: Reg(3), base: Reg(0), index: Some(Reg(1)), loads_secret: false }],
            epilogue: &[],
        };
        assert_eq!(
            verify_ct_module(&CtModule { functions: &[bad_addr], ct_abi_taint_sha256: [0; 32] }),
            Err(CtViolation::SecretTaintedMemAddr { func_id: 1, instr_idx: 0, reg: Reg(1) })
        );
    }

    #[test]
    fn g_ct_3_and_4_reject_var_latency_and_non_ct_or_indirect_calls() {
        for kind in [VarLatencyKind::Div, VarLatencyKind::Rem, VarLatencyKind::Fdiv] {
            let f = CtFunction {
                id: 1, in_gift_ct_section: true, secret_param_mask: 0b01,
                instrs: &[CtInstr::VarLatencyOp { kind, dst: Reg(2), lhs: Reg(1), rhs: Reg(0) }],
                epilogue: &[],
            };
            assert_eq!(
                verify_ct_module(&CtModule { functions: &[f], ct_abi_taint_sha256: [0; 32] }),
                Err(CtViolation::SecretVarLatencyOp { func_id: 1, instr_idx: 0, kind, reg: Reg(0) })
            );
        }

        let non_ct = CtFunction {
            id: 1, in_gift_ct_section: true, secret_param_mask: 0,
            instrs: &[CtInstr::DirectCall { callee_id: 99, dst: None, returns_secret: false }],
            epilogue: &[],
        };
        assert_eq!(
            verify_ct_module(&CtModule { functions: &[non_ct], ct_abi_taint_sha256: [0; 32] }),
            Err(CtViolation::NonCtCallee { func_id: 1, instr_idx: 0, callee_id: 99 })
        );

        for instr in [CtInstr::IndirectCall, CtInstr::PortDispatch { port_id: 7 }] {
            let f = CtFunction {
                id: 1, in_gift_ct_section: true, secret_param_mask: 0,
                instrs: &[instr], epilogue: &[],
            };
            assert_eq!(
                verify_ct_module(&CtModule { functions: &[f], ct_abi_taint_sha256: [0; 32] }),
                Err(CtViolation::IndirectOrPortDispatch { func_id: 1, instr_idx: 0 })
            );
        }
    }

    #[test]
    fn rejects_empty_epilogue_and_binds_instrs_to_receipt() {
        let empty_epi = CtFunction {
            id: 1, in_gift_ct_section: true, secret_param_mask: 0,
            instrs: &[CtInstr::LoadImm { dst: Reg(0) }], epilogue: &[],
        };
        assert_eq!(
            verify_ct_module(&CtModule { functions: &[empty_epi], ct_abi_taint_sha256: [0; 32] }),
            Err(CtViolation::InvalidEpilogueOrder { func_id: 1 })
        );
        let f1 = CtFunction {
            id: 1, in_gift_ct_section: true, secret_param_mask: 0,
            instrs: &[CtInstr::LoadImm { dst: Reg(0) }], epilogue: &VALID_EPILOGUE,
        };
        let f2 = CtFunction {
            id: 1, in_gift_ct_section: true, secret_param_mask: 0,
            instrs: &[CtInstr::LoadImm { dst: Reg(1) }], epilogue: &VALID_EPILOGUE,
        };
        let v1 = verify_ct_module(&CtModule { functions: &[f1], ct_abi_taint_sha256: [0; 32] }).unwrap();
        let v2 = verify_ct_module(&CtModule { functions: &[f2], ct_abi_taint_sha256: [0; 32] }).unwrap();
        assert_ne!(v1.receipt.digest(), v2.receipt.digest());
    }
}
