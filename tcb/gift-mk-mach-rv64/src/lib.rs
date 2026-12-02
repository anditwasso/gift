#![no_std]
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::indexing_slicing))]
#![allow(clippy::manual_is_multiple_of)]

//! Gate 3: RV64IMAC machine-code instruction stream verifier micro-kernel.

use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 3 in `mk_mask`).
#[allow(clippy::empty_loop)]
pub const MK_ID: MkId = match MkId::new(3) {
    Some(id) => id,
    None => loop {},
};

/// RV64 `ecall` instruction encoding.
pub const INSN_ECALL: u32 = 0x0000_0073;
/// RV64 `ebreak` instruction encoding.
pub const INSN_EBREAK: u32 = 0x0010_0073;
/// RVC `c.ebreak` 16-bit instruction encoding.
pub const INSN_C_EBREAK: u16 = 0x9002;

const OPCODE_OP: u32 = 0x33;
const OPCODE_OP_32: u32 = 0x3B;
const OPCODE_BRANCH: u32 = 0x63;
const OPCODE_JAL: u32 = 0x6F;
const OPCODE_SYSTEM: u32 = 0x73;
const FUNCT7_MULDIV: u32 = 0x01;

/// Policy knobs governing RV64IMAC instruction stream verification.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Rv64Policy {
    /// Enforce Wall 2C v2 constant-time ban on variable-latency division/remainder.
    pub ct_mode: bool,
    /// Permit 16-bit RVC compressed instructions (2-byte alignment).
    pub allow_compressed: bool,
}

impl Rv64Policy {
    /// Standard RV64IMAC verification policy (compressed allowed, non-CT).
    pub const STANDARD: Self = Self {
        ct_mode: false,
        allow_compressed: true,
    };
    /// Constant-time RV64IMAC verification policy (`profile-crypto-ct`).
    pub const CONSTANT_TIME: Self = Self {
        ct_mode: true,
        allow_compressed: true,
    };
}

impl Default for Rv64Policy {
    fn default() -> Self {
        Self::STANDARD
    }
}

/// Reason a decoded RV64IMAC instruction stream failed verification.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Rv64RejectReason {
    EmptyCode,
    MisalignedLength,
    TruncatedInstruction,
    CompressedNotAllowed,
    IllegalEncoding,
    ForbiddenTrap,
    ForbiddenSystemOp,
    CtVariableLatencyDiv,
    BranchTargetOutOfBounds,
    BranchTargetMisaligned,
}

/// Diagnostic payload describing the first rejected instruction or boundary.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Rv64Reject {
    pub offset: usize,
    pub raw: u32,
    pub reason: Rv64RejectReason,
}

/// Attested verification verdict sealed by `gift_tcb_core::CoreReceipt`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Rv64Verdict {
    pub receipt: CoreReceipt,
    pub instruction_count: usize,
    pub compressed_count: usize,
}

/// Baseline fail-closed verification stub retained for compatibility.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

/// Verifies an RV64IMAC instruction stream and seals an attested `CoreReceipt` on success.
///
/// # Errors
/// Returns [`Rv64Reject`] if the stream is empty, misaligned, truncated, or violates instruction/branch policies.
pub fn verify_rv64_stream(code: &[u8], policy: Rv64Policy) -> Result<Rv64Verdict, Rv64Reject> {
    if code.is_empty() {
        return Err(Rv64Reject {
            offset: 0,
            raw: 0,
            reason: Rv64RejectReason::EmptyCode,
        });
    }
    let align: usize = if policy.allow_compressed { 2 } else { 4 };
    if code.len().checked_rem(align) != Some(0) {
        return Err(Rv64Reject {
            offset: code.len(),
            raw: 0,
            reason: Rv64RejectReason::MisalignedLength,
        });
    }

    let mut pc: usize = 0;
    let mut instruction_count: usize = 0;
    let mut compressed_count: usize = 0;

    while pc < code.len() {
        let hw = read_u16_le(code, pc).ok_or(Rv64Reject {
            offset: pc,
            raw: 0,
            reason: Rv64RejectReason::TruncatedInstruction,
        })?;
        if (hw & 0b11) != 0b11 {
            verify_compressed(hw, pc, code.len(), policy)?;
            compressed_count = compressed_count.checked_add(1).ok_or(Rv64Reject {
                offset: pc,
                raw: u32::from(hw),
                reason: Rv64RejectReason::TruncatedInstruction,
            })?;
            instruction_count = instruction_count.checked_add(1).ok_or(Rv64Reject {
                offset: pc,
                raw: u32::from(hw),
                reason: Rv64RejectReason::TruncatedInstruction,
            })?;
            pc = pc.checked_add(2).ok_or(Rv64Reject {
                offset: pc,
                raw: u32::from(hw),
                reason: Rv64RejectReason::TruncatedInstruction,
            })?;
            continue;
        }

        if (hw & 0x1F) == 0x1F {
            return Err(Rv64Reject {
                offset: pc,
                raw: u32::from(hw),
                reason: Rv64RejectReason::IllegalEncoding,
            });
        }
        let next_pc = pc.checked_add(4).ok_or(Rv64Reject {
            offset: pc,
            raw: u32::from(hw),
            reason: Rv64RejectReason::TruncatedInstruction,
        })?;
        if next_pc > code.len() {
            return Err(Rv64Reject {
                offset: pc,
                raw: u32::from(hw),
                reason: Rv64RejectReason::TruncatedInstruction,
            });
        }

        let insn = read_u32_le(code, pc).ok_or(Rv64Reject {
            offset: pc,
            raw: u32::from(hw),
            reason: Rv64RejectReason::TruncatedInstruction,
        })?;
        verify_word(insn, pc, code.len(), policy)?;
        instruction_count = instruction_count.checked_add(1).ok_or(Rv64Reject {
            offset: pc,
            raw: insn,
            reason: Rv64RejectReason::TruncatedInstruction,
        })?;
        pc = next_pc;
    }

    let receipt = CoreReceipt::seal(MK_ID, EvidenceLevel::Proven, code);
    Ok(Rv64Verdict {
        receipt,
        instruction_count,
        compressed_count,
    })
}

fn verify_compressed(
    hw: u16,
    pc: usize,
    code_len: usize,
    policy: Rv64Policy,
) -> Result<(), Rv64Reject> {
    if !policy.allow_compressed {
        return Err(Rv64Reject {
            offset: pc,
            raw: u32::from(hw),
            reason: Rv64RejectReason::CompressedNotAllowed,
        });
    }
    if hw == 0 {
        return Err(Rv64Reject {
            offset: pc,
            raw: 0,
            reason: Rv64RejectReason::IllegalEncoding,
        });
    }
    if hw == INSN_C_EBREAK {
        return Err(Rv64Reject {
            offset: pc,
            raw: u32::from(hw),
            reason: Rv64RejectReason::ForbiddenTrap,
        });
    }

    let op = hw & 0b11;
    let funct3 = (hw >> 13) & 0b111;
    if op == 0b01 {
        if funct3 == 0b101 {
            check_target(pc, decode_cj_imm(hw), code_len, 2, u32::from(hw))?;
        } else if funct3 == 0b110 || funct3 == 0b111 {
            check_target(pc, decode_cb_imm(hw), code_len, 2, u32::from(hw))?;
        }
    }
    Ok(())
}

fn verify_word(
    insn: u32,
    pc: usize,
    code_len: usize,
    policy: Rv64Policy,
) -> Result<(), Rv64Reject> {
    if insn == u32::MAX {
        return Err(Rv64Reject {
            offset: pc,
            raw: insn,
            reason: Rv64RejectReason::IllegalEncoding,
        });
    }

    if insn == INSN_ECALL || insn == INSN_EBREAK {
        return Err(Rv64Reject {
            offset: pc,
            raw: insn,
            reason: Rv64RejectReason::ForbiddenTrap,
        });
    }

    let opcode = insn & 0x7F;
    if opcode == OPCODE_SYSTEM {
        return Err(Rv64Reject {
            offset: pc,
            raw: insn,
            reason: Rv64RejectReason::ForbiddenSystemOp,
        });
    }

    if policy.ct_mode && (opcode == OPCODE_OP || opcode == OPCODE_OP_32) {
        let funct7 = (insn >> 25) & 0x7F;
        let funct3 = (insn >> 12) & 0x7;
        if funct7 == FUNCT7_MULDIV && funct3 >= 4 {
            return Err(Rv64Reject {
                offset: pc,
                raw: insn,
                reason: Rv64RejectReason::CtVariableLatencyDiv,
            });
        }
    }

    let align = if policy.allow_compressed { 2 } else { 4 };
    if opcode == OPCODE_BRANCH {
        check_target(pc, decode_b_imm(insn), code_len, align, insn)?;
    } else if opcode == OPCODE_JAL {
        check_target(pc, decode_j_imm(insn), code_len, align, insn)?;
    }

    Ok(())
}

fn check_target(
    pc: usize,
    offset: i64,
    code_len: usize,
    align: i64,
    raw: u32,
) -> Result<(), Rv64Reject> {
    let pc_i64 = i64::try_from(pc).map_err(|_| Rv64Reject {
        offset: pc,
        raw,
        reason: Rv64RejectReason::BranchTargetOutOfBounds,
    })?;
    let len_i64 = i64::try_from(code_len).map_err(|_| Rv64Reject {
        offset: pc,
        raw,
        reason: Rv64RejectReason::BranchTargetOutOfBounds,
    })?;
    let target = pc_i64.checked_add(offset).ok_or(Rv64Reject {
        offset: pc,
        raw,
        reason: Rv64RejectReason::BranchTargetOutOfBounds,
    })?;
    if target < 0 || target >= len_i64 {
        return Err(Rv64Reject {
            offset: pc,
            raw,
            reason: Rv64RejectReason::BranchTargetOutOfBounds,
        });
    }
    if align <= 0 || target.checked_rem(align) != Some(0) {
        return Err(Rv64Reject {
            offset: pc,
            raw,
            reason: Rv64RejectReason::BranchTargetMisaligned,
        });
    }
    Ok(())
}

const fn decode_b_imm(insn: u32) -> i64 {
    let imm12 = (insn >> 31) & 1;
    let imm11 = (insn >> 7) & 1;
    let imm10_5 = (insn >> 25) & 0x3F;
    let imm4_1 = (insn >> 8) & 0xF;
    let raw = (imm12 << 12) | (imm11 << 11) | (imm10_5 << 5) | (imm4_1 << 1);
    (((raw as i32) << 19) >> 19) as i64
}

const fn decode_j_imm(insn: u32) -> i64 {
    let imm20 = (insn >> 31) & 1;
    let imm19_12 = (insn >> 12) & 0xFF;
    let imm11 = (insn >> 20) & 1;
    let imm10_1 = (insn >> 21) & 0x3FF;
    let raw = (imm20 << 20) | (imm19_12 << 12) | (imm11 << 11) | (imm10_1 << 1);
    (((raw as i32) << 11) >> 11) as i64
}

const fn decode_cj_imm(hw: u16) -> i64 {
    let v = hw as u32;
    let imm11 = (v >> 12) & 1;
    let imm4 = (v >> 11) & 1;
    let imm9_8 = (v >> 9) & 0x3;
    let imm10 = (v >> 8) & 1;
    let imm6 = (v >> 7) & 1;
    let imm7 = (v >> 6) & 1;
    let imm3_1 = (v >> 3) & 0x7;
    let imm5 = (v >> 2) & 1;
    let raw = (imm11 << 11)
        | (imm10 << 10)
        | (imm9_8 << 8)
        | (imm7 << 7)
        | (imm6 << 6)
        | (imm5 << 5)
        | (imm4 << 4)
        | (imm3_1 << 1);
    (((raw as i32) << 20) >> 20) as i64
}

const fn decode_cb_imm(hw: u16) -> i64 {
    let v = hw as u32;
    let imm8 = (v >> 12) & 1;
    let imm4_3 = (v >> 10) & 0x3;
    let imm7_6 = (v >> 5) & 0x3;
    let imm2_1 = (v >> 3) & 0x3;
    let imm5 = (v >> 2) & 1;
    let raw = (imm8 << 8) | (imm7_6 << 6) | (imm5 << 5) | (imm4_3 << 3) | (imm2_1 << 1);
    (((raw as i32) << 23) >> 23) as i64
}

fn read_u16_le(code: &[u8], offset: usize) -> Option<u16> {
    let b0 = *code.get(offset)?;
    let b1 = *code.get(offset.checked_add(1)?)?;
    Some(u16::from_le_bytes([b0, b1]))
}

fn read_u32_le(code: &[u8], offset: usize) -> Option<u32> {
    let b0 = *code.get(offset)?;
    let b1 = *code.get(offset.checked_add(1)?)?;
    let b2 = *code.get(offset.checked_add(2)?)?;
    let b3 = *code.get(offset.checked_add(3)?)?;
    Some(u32::from_le_bytes([b0, b1, b2, b3]))
}
