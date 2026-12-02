// SPDX-License-Identifier: MPL-2.0
//! Integration tests for `gift-mk-mach-rv64` (separated from `src/` per Wall 2 hygiene).

use gift_mk_mach_rv64::{
    INSN_C_EBREAK, INSN_ECALL, MK_ID, Rv64Policy, Rv64RejectReason, verify_rv64_stream, verify_stub,
};
use gift_tcb_core::EvidenceLevel;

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
    let verdict =
        verify_rv64_stream(&code, Rv64Policy::CONSTANT_TIME).expect("clean RV64 stream must pass");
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

    let ok =
        verify_rv64_stream(&code, Rv64Policy::STANDARD).expect("div is permitted outside CT mode");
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
