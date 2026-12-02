#![no_std]
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::indexing_slicing))]

//! Gate 3: AArch64 machine-code instruction stream verifier micro-kernel.

use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 4 in `mk_mask`).
#[allow(clippy::empty_loop)]
pub const MK_ID: MkId = match MkId::new(4) {
    Some(id) => id,
    None => loop {},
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

/// Baseline fail-closed verification stub retained for compatibility.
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
///
/// # Errors
/// Returns [`A64Reject`] if the stream is empty, misaligned, lacks BTI entry, or contains forbidden instructions.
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

    let entry = read_u32_le(code, 0).ok_or(A64Reject {
        offset: 0,
        raw: 0,
        reason: A64RejectReason::MisalignedLength,
    })?;
    let has_bti_entry = is_bti_call_pad(entry);
    if policy.require_bti && !has_bti_entry {
        return Err(A64Reject {
            offset: 0,
            raw: entry,
            reason: A64RejectReason::MissingBtiLandingPad,
        });
    }

    let mut pc: usize = 0;
    let mut instruction_count: usize = 0;
    while pc < code.len() {
        let insn = read_u32_le(code, pc).ok_or(A64Reject {
            offset: pc,
            raw: 0,
            reason: A64RejectReason::MisalignedLength,
        })?;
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
        instruction_count = instruction_count.checked_add(1).ok_or(A64Reject {
            offset: pc,
            raw: insn,
            reason: A64RejectReason::MisalignedLength,
        })?;
        pc = pc.checked_add(4).ok_or(A64Reject {
            offset: pc,
            raw: insn,
            reason: A64RejectReason::MisalignedLength,
        })?;
    }

    let receipt = CoreReceipt::seal(MK_ID, EvidenceLevel::Proven, code);
    Ok(A64Verdict {
        receipt,
        instruction_count,
        has_bti_entry,
    })
}

fn read_u32_le(code: &[u8], offset: usize) -> Option<u32> {
    let b0 = *code.get(offset)?;
    let b1 = *code.get(offset.checked_add(1)?)?;
    let b2 = *code.get(offset.checked_add(2)?)?;
    let b3 = *code.get(offset.checked_add(3)?)?;
    Some(u32::from_le_bytes([b0, b1, b2, b3]))
}
