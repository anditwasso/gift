// SPDX-License-Identifier: MPL-2.0
//! Integration tests for `gift-mk-mach-a64` (separated from `src/` per Wall 2 hygiene).

use gift_mk_mach_a64::{
    A64Policy, A64RejectReason, INSN_BTI_C, MK_ID, verify_a64_stream, verify_stub,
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
    let ok =
        verify_a64_stream(&udiv, A64Policy::STANDARD).expect("udiv is permitted outside CT mode");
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
