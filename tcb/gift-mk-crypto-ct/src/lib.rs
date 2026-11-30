#![no_std]
#![forbid(unsafe_code)]

//! Tier 2 Profile: Wall 2C v2 (`G-CT-1..4`) constant-time machine-code audit micro-kernel.

use gift_tcb_core::{EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 12 in `mk_mask`).
pub const MK_ID: MkId = match MkId::new(12) {
    Some(id) => id,
    None => panic!("invalid MkId"),
};

/// `G-CT-3` strict pre-pop epilogue zeroization phase state machine.
///
/// Enforces clearing SIMD/flags, caller-saved registers, local stack slots,
/// callee-saved restoration, and callee-save slot zeroization strictly before
/// popping the stack frame and executing `ret`.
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
        (EpiloguePhase::Active, EpilogueOp::ZeroSimdAndFlags) => {
            Some(EpiloguePhase::SimdAndFlagsZeroed)
        }
        (EpiloguePhase::SimdAndFlagsZeroed, EpilogueOp::ZeroCallerSaved) => {
            Some(EpiloguePhase::CallerSavedZeroed)
        }
        (EpiloguePhase::CallerSavedZeroed, EpilogueOp::ZeroLocalSlots) => {
            Some(EpiloguePhase::LocalsZeroed)
        }
        (EpiloguePhase::LocalsZeroed, EpilogueOp::RestoreCalleeSaved) => {
            Some(EpiloguePhase::CalleeRestored)
        }
        (EpiloguePhase::CalleeRestored, EpilogueOp::ZeroCalleeSaveSlots) => {
            Some(EpiloguePhase::CalleeSlotsZeroed)
        }
        (EpiloguePhase::CalleeSlotsZeroed, EpilogueOp::PopStackFrame) => {
            Some(EpiloguePhase::StackPopped)
        }
        (EpiloguePhase::StackPopped, EpilogueOp::RetInstr) => Some(EpiloguePhase::Returned),
        _ => None,
    }
}

/// Wave 0 fail-closed verification stub; returns `EvidenceLevel::Trust` until full CT audit lands.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mk_id_and_epilogue_pre_pop_order() {
        assert_eq!(MK_ID.get(), 12);
        assert_eq!(verify_stub(b""), EvidenceLevel::Trust);

        let ops = [
            EpilogueOp::ZeroSimdAndFlags,
            EpilogueOp::ZeroCallerSaved,
            EpilogueOp::ZeroLocalSlots,
            EpilogueOp::RestoreCalleeSaved,
            EpilogueOp::ZeroCalleeSaveSlots,
            EpilogueOp::PopStackFrame,
            EpilogueOp::RetInstr,
        ];
        let mut phase = EpiloguePhase::Active;
        for op in ops {
            phase = step_epilogue(phase, op).expect("valid G-CT-3 transition");
        }
        assert_eq!(phase, EpiloguePhase::Returned);

        // Reject premature pop and post-pop stack writes.
        assert_eq!(step_epilogue(EpiloguePhase::LocalsZeroed, EpilogueOp::PopStackFrame), None);
        assert_eq!(step_epilogue(EpiloguePhase::StackPopped, EpilogueOp::ZeroLocalSlots), None);
        assert_eq!(step_epilogue(EpiloguePhase::StackPopped, EpilogueOp::ZeroCalleeSaveSlots), None);
    }
}
