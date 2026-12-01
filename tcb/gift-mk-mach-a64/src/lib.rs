#![no_std]
#![forbid(unsafe_code)]

//! Gate 3: AArch64 machine-code instruction stream verifier micro-kernel.

use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 4 in `mk_mask`).
pub const MK_ID: MkId = match MkId::new(4) {
    Some(id) => id,
    None => panic!("invalid MkId"),
};

/// AArch64 `bti c` call-target landing pad encoding.
pub const INSN_BTI_C: u32 = 0xD503_245F;
/// AArch64 `bti jc` call-and-jump landing pad encoding.
pub const INSN_BTI_JC: u32 = 0xD503_24DF;

const EXC_MASK: u32 = 0xFFE0_001F;
const EXC_SVC: u32 = 0xD400_0001;
const EXC_HVC: u32 = 0xD400_0002;
const EXC_SMC: u32 = 0xD400_0003;
const EXC_BRK: u32 = 0xD420_0000;
const EXC_HLT: u32 = 0xD440_0000;

/// Matches 32-bit and 64-bit `udiv` (`o1=0`) and `sdiv` (`o1=1`).
const DIV_MASK: u32 = 0x7FE0_F800;
const DIV_PATTERN: u32 = 0x1AC0_0800;
const SYSREG_MASK: u32 = 0xFFD0_0000;
const SYSREG_PATTERN: u32 = 0xD510_0000;
const SCALAR_FDIV_MASK: u32 = 0xFF20_FC00;
const SCALAR_FDIV_PATTERN: u32 = 0x1E20_1800;
const VEC_FDIV_MASK: u32 = 0xBFA0_FC00;
const VEC_FDIV_PATTERN: u32 = 0x2E20_FC00;
const VEC_FDIV16_MASK: u32 = 0xBFE0_FC00;
const VEC_FDIV16_PATTERN: u32 = 0x2E40_3C00;

/// Policy knobs governing AArch64 instruction stream verification.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct A64Policy {
    /// Enforce Wall 2C v2 constant-time ban on variable-latency `udiv`/`sdiv`.
    pub ct_mode: bool,
    /// Require a `bti c` / `bti jc` landing pad at function entry (offset 0).
    pub require_bti: bool,
}

impl A64Policy {
    /// Standard AArch64 verification policy (BTI entry required, non-CT).
    pub const STANDARD: Self = Self {
        ct_mode: false,
        require_bti: true,
    };
    /// Constant-time AArch64 verification policy (`profile-crypto-ct`).
    pub const CONSTANT_TIME: Self = Self {
        ct_mode: true,
        require_bti: true,
    };
}

impl Default for A64Policy {
    fn default() -> Self {
        Self::STANDARD
    }
}

/// Reason a decoded AArch64 instruction stream failed verification.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum A64RejectReason {
    EmptyCode,
    MisalignedLength,
    IllegalEncoding,
    MissingBtiLandingPad,
    ForbiddenSupervisorTrap,
    ForbiddenSystemReg,
    CtVariableLatencyDiv,
}

/// Diagnostic payload describing the first rejected instruction or boundary.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct A64Reject {
    pub offset: usize,
    pub raw: u32,
    pub reason: A64RejectReason,
}

/// Attested verification verdict sealed by `gift_tcb_core::CoreReceipt`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct A64Verdict {
    pub receipt: CoreReceipt,
    pub instruction_count: usize,
    pub has_bti_entry: bool,
}

/// Wave 0 fail-closed verification stub retained for compatibility.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

/// Returns `true` if `insn` is an AArch64 call-target BTI landing pad (`bti c` or `bti jc`).
#[must_use]
pub const fn is_bti_call_pad(insn: u32) -> bool {
    insn == INSN_BTI_C || insn == INSN_BTI_JC
}

/// Returns `true` if `insn` is a supervisor or debug trap (`svc`, `hvc`, `smc`, `brk`, `hlt`).
#[must_use]
pub const fn is_supervisor_trap(insn: u32) -> bool {
    let masked = insn & EXC_MASK;
    masked == EXC_SVC
        || masked == EXC_HVC
        || masked == EXC_SMC
        || masked == EXC_BRK
        || masked == EXC_HLT
}

/// Returns `true` if `insn` is a system register access (`mrs`/`msr`).
#[must_use]
pub const fn is_sysreg_instruction(insn: u32) -> bool {
    (insn & SYSREG_MASK) == SYSREG_PATTERN
}

/// Returns `true` if `insn` is a variable-latency integer or FP divide (`udiv`/`sdiv`/`fdiv`).
#[must_use]
pub const fn is_div_instruction(insn: u32) -> bool {
    (insn & DIV_MASK) == DIV_PATTERN
        || (insn & SCALAR_FDIV_MASK) == SCALAR_FDIV_PATTERN
        || (insn & VEC_FDIV_MASK) == VEC_FDIV_PATTERN
        || (insn & VEC_FDIV16_MASK) == VEC_FDIV16_PATTERN
}

/// Verifies an AArch64 32-bit instruction stream and seals an attested `CoreReceipt` on success.
pub fn verify_a64_stream(code: &[u8], policy: A64Policy) -> Result<A64Verdict, A64Reject> {
    if code.is_empty() {
        return Err(A64Reject {
            offset: 0,
            raw: 0,
            reason: A64RejectReason::EmptyCode,
        });
    }
    if !code.len().is_multiple_of(4) {
        return Err(A64Reject {
            offset: code.len(),
            raw: 0,
            reason: A64RejectReason::MisalignedLength,
        });
    }

    let entry = u32::from_le_bytes([code[0], code[1], code[2], code[3]]);
    let has_bti_entry = is_bti_call_pad(entry);
    if policy.require_bti && !has_bti_entry {
        return Err(A64Reject {
            offset: 0,
            raw: entry,
            reason: A64RejectReason::MissingBtiLandingPad,
        });
    }

    let mut pc: usize = 0;
    while pc < code.len() {
        let insn = u32::from_le_bytes([code[pc], code[pc + 1], code[pc + 2], code[pc + 3]]);
        if (insn & 0xFFFF_0000) == 0 {
            return Err(A64Reject {
                offset: pc,
                raw: insn,
                reason: A64RejectReason::IllegalEncoding,
            });
        }
        if is_supervisor_trap(insn) {
            return Err(A64Reject {
                offset: pc,
                raw: insn,
                reason: A64RejectReason::ForbiddenSupervisorTrap,
            });
        }
        if is_sysreg_instruction(insn) {
            return Err(A64Reject {
                offset: pc,
                raw: insn,
                reason: A64RejectReason::ForbiddenSystemReg,
            });
        }
        if policy.ct_mode && is_div_instruction(insn) {
            return Err(A64Reject {
                offset: pc,
                raw: insn,
                reason: A64RejectReason::CtVariableLatencyDiv,
            });
        }
        pc += 4;
    }

    let receipt = CoreReceipt::seal(MK_ID, EvidenceLevel::Proven, code);
    Ok(A64Verdict {
        receipt,
        instruction_count: code.len() / 4,
        has_bti_entry,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack<const B: usize>(words: &[u32]) -> [u8; B] {
        assert_eq!(words.len() * 4, B);
        let mut out = [0u8; B];
        for (i, w) in words.iter().enumerate() {
            out[i * 4..(i + 1) * 4].copy_from_slice(&w.to_le_bytes());
        }
        out
    }

    #[test]
    fn mk_id_and_stub_fail_closed() {
        assert_eq!(MK_ID.get(), 4);
        assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
    }

    #[test]
    fn accepts_valid_a64_function_with_bti() {
        // bti c; add x0, x0, x1; ret
        let code: [u8; 12] = pack(&[INSN_BTI_C, 0x8B01_0000, 0xD65F_03C0]);
        let verdict = verify_a64_stream(&code, A64Policy::CONSTANT_TIME)
            .expect("valid AArch64 function with BTI must pass");
        assert_eq!(verdict.instruction_count, 3);
        assert!(verdict.has_bti_entry);
        assert_eq!(verdict.receipt.mk_id(), MK_ID);
        assert_eq!(verdict.receipt.evidence(), EvidenceLevel::Proven);
        assert!(verdict.receipt.verify_payload(&code));
    }

    #[test]
    fn rejects_missing_bti_landing_pad_and_misalignment() {
        // add x0, x0, x1; ret (no bti c at offset 0)
        let code: [u8; 8] = pack(&[0x8B01_0000, 0xD65F_03C0]);
        let err = verify_a64_stream(&code, A64Policy::STANDARD).unwrap_err();
        assert_eq!(err.offset, 0);
        assert_eq!(err.reason, A64RejectReason::MissingBtiLandingPad);

        let err = verify_a64_stream(&[0x5F, 0x24], A64Policy::STANDARD).unwrap_err();
        assert_eq!(err.reason, A64RejectReason::MisalignedLength);
    }

    #[test]
    fn rejects_svc_and_supervisor_traps() {
        // bti c; svc #0; ret
        let svc: [u8; 12] = pack(&[INSN_BTI_C, 0xD400_0001, 0xD65F_03C0]);
        let err = verify_a64_stream(&svc, A64Policy::STANDARD).unwrap_err();
        assert_eq!(err.offset, 4);
        assert_eq!(err.reason, A64RejectReason::ForbiddenSupervisorTrap);

        // bti c; brk #0
        let brk: [u8; 8] = pack(&[INSN_BTI_C, 0xD420_0000]);
        let err = verify_a64_stream(&brk, A64Policy::STANDARD).unwrap_err();
        assert_eq!(err.reason, A64RejectReason::ForbiddenSupervisorTrap);
    }

    #[test]
    fn rejects_udiv_and_sdiv_in_ct_mode() {
        // bti c; udiv x0, x1, x2; ret
        let udiv: [u8; 12] = pack(&[INSN_BTI_C, 0x9AC2_0820, 0xD65F_03C0]);
        let err = verify_a64_stream(&udiv, A64Policy::CONSTANT_TIME).unwrap_err();
        assert_eq!(err.offset, 4);
        assert_eq!(err.reason, A64RejectReason::CtVariableLatencyDiv);

        // udiv is allowed in non-CT mode
        let ok = verify_a64_stream(&udiv, A64Policy::STANDARD)
            .expect("udiv is permitted outside CT mode");
        assert_eq!(ok.receipt.evidence(), EvidenceLevel::Proven);

        // bti c; sdiv x0, x1, x2; ret
        let sdiv: [u8; 12] = pack(&[INSN_BTI_C, 0x9AC2_0C20, 0xD65F_03C0]);
        let err = verify_a64_stream(&sdiv, A64Policy::CONSTANT_TIME).unwrap_err();
        assert_eq!(err.reason, A64RejectReason::CtVariableLatencyDiv);

        // bti c; fdiv d0, d1, d2; ret
        let fdiv: [u8; 12] = pack(&[INSN_BTI_C, 0x1E62_1820, 0xD65F_03C0]);
        assert_eq!(
            verify_a64_stream(&fdiv, A64Policy::CONSTANT_TIME)
                .unwrap_err()
                .reason,
            A64RejectReason::CtVariableLatencyDiv
        );

        // bti c; udf #7; ret
        let udf: [u8; 12] = pack(&[INSN_BTI_C, 0x0000_0007, 0xD65F_03C0]);
        assert_eq!(
            verify_a64_stream(&udf, A64Policy::STANDARD)
                .unwrap_err()
                .reason,
            A64RejectReason::IllegalEncoding
        );

        // bti c; mrs x0, cntvct_el0 (0xD53B_E040); ret
        let mrs: [u8; 12] = pack(&[INSN_BTI_C, 0xD53B_E040, 0xD65F_03C0]);
        assert_eq!(
            verify_a64_stream(&mrs, A64Policy::STANDARD)
                .unwrap_err()
                .reason,
            A64RejectReason::ForbiddenSystemReg
        );
    }
}
