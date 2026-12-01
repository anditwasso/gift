#![no_std]
#![forbid(unsafe_code)]
#![allow(clippy::manual_is_multiple_of)]

//! Gate 3: RV64IMAC machine-code instruction stream verifier micro-kernel.

use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 3 in `mk_mask`).
pub const MK_ID: MkId = match MkId::new(3) {
    Some(id) => id,
    None => panic!("invalid MkId"),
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

/// Wave 0 fail-closed verification stub retained for compatibility.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

/// Verifies an RV64IMAC instruction stream and seals an attested `CoreReceipt` on success.
pub fn verify_rv64_stream(code: &[u8], policy: Rv64Policy) -> Result<Rv64Verdict, Rv64Reject> {
    if code.is_empty() {
        return Err(Rv64Reject {
            offset: 0,
            raw: 0,
            reason: Rv64RejectReason::EmptyCode,
        });
    }
    let align = if policy.allow_compressed { 2 } else { 4 };
    if code.len() % align != 0 {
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
        let hw = u16::from_le_bytes([code[pc], code[pc + 1]]);
        if (hw & 0b11) != 0b11 {
            verify_compressed(hw, pc, code.len(), policy)?;
            compressed_count += 1;
            instruction_count += 1;
            pc += 2;
            continue;
        }

        if (hw & 0x1F) == 0x1F {
            return Err(Rv64Reject {
                offset: pc,
                raw: u32::from(hw),
                reason: Rv64RejectReason::IllegalEncoding,
            });
        }
        if pc + 4 > code.len() {
            return Err(Rv64Reject {
                offset: pc,
                raw: u32::from(hw),
                reason: Rv64RejectReason::TruncatedInstruction,
            });
        }

        let insn = u32::from_le_bytes([code[pc], code[pc + 1], code[pc + 2], code[pc + 3]]);
        verify_word(insn, pc, code.len(), policy)?;
        instruction_count += 1;
        pc += 4;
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
    let target = (pc as i64).checked_add(offset).ok_or(Rv64Reject {
        offset: pc,
        raw,
        reason: Rv64RejectReason::BranchTargetOutOfBounds,
    })?;
    if target < 0 || target >= code_len as i64 {
        return Err(Rv64Reject {
            offset: pc,
            raw,
            reason: Rv64RejectReason::BranchTargetOutOfBounds,
        });
    }
    if target % align != 0 {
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
        assert_eq!(MK_ID.get(), 3);
        assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
    }

    #[test]
    fn accepts_clean_rv64_stream_and_seals_receipt() {
        // add x1, x2, x3; beq x0, x0, +8; addi x0, x0, 0; ret
        let code: [u8; 16] = pack(&[0x0031_00B3, 0x0000_0463, 0x0000_0013, 0x0000_8067]);
        let verdict = verify_rv64_stream(&code, Rv64Policy::CONSTANT_TIME)
            .expect("clean RV64 stream must pass");
        assert_eq!(verdict.instruction_count, 4);
        assert_eq!(verdict.compressed_count, 0);
        assert_eq!(verdict.receipt.mk_id(), MK_ID);
        assert_eq!(verdict.receipt.evidence(), EvidenceLevel::Proven);
        assert!(verdict.receipt.verify_payload(&code));

        // 16-bit RVC c.nop (0x0001) followed by 32-bit ret
        let mut mixed = [0u8; 6];
        mixed[0..2].copy_from_slice(&0x0001u16.to_le_bytes());
        mixed[2..6].copy_from_slice(&0x0000_8067u32.to_le_bytes());
        let v2 = verify_rv64_stream(&mixed, Rv64Policy::STANDARD)
            .expect("mixed 16/32-bit RV64IMAC stream must pass");
        assert_eq!(v2.instruction_count, 2);
        assert_eq!(v2.compressed_count, 1);
    }

    #[test]
    fn rejects_ecall_ebreak_and_csr_ops() {
        let ecall: [u8; 8] = pack(&[0x0000_0013, INSN_ECALL]);
        let err = verify_rv64_stream(&ecall, Rv64Policy::STANDARD).unwrap_err();
        assert_eq!(err.offset, 4);
        assert_eq!(err.reason, Rv64RejectReason::ForbiddenTrap);

        // csrrs x1, cycle, x0
        let csr: [u8; 4] = pack(&[0xC000_20F3]);
        let err = verify_rv64_stream(&csr, Rv64Policy::STANDARD).unwrap_err();
        assert_eq!(err.reason, Rv64RejectReason::ForbiddenSystemOp);

        let c_ebreak = INSN_C_EBREAK.to_le_bytes();
        let err = verify_rv64_stream(&c_ebreak, Rv64Policy::STANDARD).unwrap_err();
        assert_eq!(err.reason, Rv64RejectReason::ForbiddenTrap);
    }

    #[test]
    fn rejects_div_in_ct_mode_only() {
        // div x1, x2, x3 (opcode=0x33, funct7=0x01, funct3=4)
        let code: [u8; 8] = pack(&[0x0231_40B3, 0x0000_8067]);
        let err = verify_rv64_stream(&code, Rv64Policy::CONSTANT_TIME).unwrap_err();
        assert_eq!(err.offset, 0);
        assert_eq!(err.reason, Rv64RejectReason::CtVariableLatencyDiv);

        let ok = verify_rv64_stream(&code, Rv64Policy::STANDARD)
            .expect("div is permitted outside CT mode");
        assert_eq!(ok.receipt.evidence(), EvidenceLevel::Proven);
    }

    #[test]
    fn rejects_out_of_bounds_branch_and_misalignment() {
        // beq x0, x0, +8 at offset 0 inside an 8-byte segment -> target 8 == len (OOB)
        let oob: [u8; 8] = pack(&[0x0000_0463, 0x0000_8067]);
        let err = verify_rv64_stream(&oob, Rv64Policy::STANDARD).unwrap_err();
        assert_eq!(err.reason, Rv64RejectReason::BranchTargetOutOfBounds);

        let odd = [0x01u8, 0x00, 0x13];
        let err = verify_rv64_stream(&odd, Rv64Policy::STANDARD).unwrap_err();
        assert_eq!(err.reason, Rv64RejectReason::MisalignedLength);
    }
}
