// SPDX-License-Identifier: MPL-2.0
use gift_mk_mach_x86::*;
use gift_tcb_core::EvidenceLevel;

#[test]
fn valid_endbr64_and_ret_attests_proven() {
    let code = [0xF3, 0x0F, 0x1E, 0xFA, 0xC3];
    let verdict = verify_x86_64(&code, X86VerifyPolicy::standard()).expect("valid x86-64");
    assert_eq!(verdict.receipt.mk_id(), MK_ID);
    assert_eq!(verdict.receipt.evidence(), EvidenceLevel::Proven);
    assert!(verdict.receipt.verify_payload(&code));
    assert!(verdict.cet_verified);
    assert!(!verdict.ct_mode);
    assert_eq!(verdict.instructions_checked, 2);
}

#[test]
fn rejects_syscall_sysenter_int80() {
    let syscall = [0xF3, 0x0F, 0x1E, 0xFA, 0x0F, 0x05, 0xC3];
    assert_eq!(
        verify_x86_64(&syscall, X86VerifyPolicy::standard()),
        Err(X86VerifyError::ForbiddenSyscall { offset: 4 })
    );

    let sysenter = [0xF3, 0x0F, 0x1E, 0xFA, 0x0F, 0x34, 0xC3];
    assert_eq!(
        verify_x86_64(&sysenter, X86VerifyPolicy::standard()),
        Err(X86VerifyError::ForbiddenSysenter { offset: 4 })
    );

    let int80 = [0xF3, 0x0F, 0x1E, 0xFA, 0xCD, 0x80, 0xC3];
    assert_eq!(
        verify_x86_64(&int80, X86VerifyPolicy::standard()),
        Err(X86VerifyError::ForbiddenInt80 { offset: 4 })
    );
}

#[test]
fn rejects_rdtsc_and_rdtscp() {
    let rdtsc = [0xF3, 0x0F, 0x1E, 0xFA, 0x0F, 0x31, 0xC3];
    assert_eq!(
        verify_x86_64(&rdtsc, X86VerifyPolicy::standard()),
        Err(X86VerifyError::ForbiddenRdtsc { offset: 4 })
    );

    let rdtscp = [0xF3, 0x0F, 0x1E, 0xFA, 0x0F, 0x01, 0xF9, 0xC3];
    assert_eq!(
        verify_x86_64(&rdtscp, X86VerifyPolicy::standard()),
        Err(X86VerifyError::ForbiddenRdtscp { offset: 4 })
    );
}

#[test]
fn rejects_div_and_idiv_in_ct_mode_only() {
    // endbr64; div rcx (48 F7 F1, reg_ext = 6); ret
    let ct_div = [0xF3, 0x0F, 0x1E, 0xFA, 0x48, 0xF7, 0xF1, 0xC3];
    assert_eq!(
        verify_x86_64(&ct_div, X86VerifyPolicy::constant_time()),
        Err(X86VerifyError::ForbiddenCtDiv {
            offset: 4,
            opcode: 0xF7,
            reg_ext: 6
        })
    );
    assert!(verify_x86_64(&ct_div, X86VerifyPolicy::standard()).is_ok());

    // endbr64; idiv ecx (F7 F9, reg_ext = 7); ret
    let ct_idiv = [0xF3, 0x0F, 0x1E, 0xFA, 0xF7, 0xF9, 0xC3];
    assert_eq!(
        verify_x86_64(&ct_idiv, X86VerifyPolicy::constant_time()),
        Err(X86VerifyError::ForbiddenCtDiv {
            offset: 4,
            opcode: 0xF7,
            reg_ext: 7
        })
    );

    // endbr64; neg rcx (48 F7 D9, reg_ext = 3); ret -> allowed in CT mode
    let ct_neg = [0xF3, 0x0F, 0x1E, 0xFA, 0x48, 0xF7, 0xD9, 0xC3];
    assert!(verify_x86_64(&ct_neg, X86VerifyPolicy::constant_time()).is_ok());
}

#[test]
fn rejects_missing_cet_and_empty_code() {
    assert_eq!(
        verify_x86_64(&[0xC3], X86VerifyPolicy::standard()),
        Err(X86VerifyError::MissingCetEndbr64)
    );
    assert_eq!(
        verify_x86_64(&[], X86VerifyPolicy::standard()),
        Err(X86VerifyError::EmptyCode)
    );
    assert_eq!(MK_ID.get(), 5);
    assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
}

#[test]
fn rejects_excessive_prefixes_traps_and_unknown_ct_opcodes() {
    let pfx = [
        0xF3, 0x0F, 0x1E, 0xFA, 0x66, 0x66, 0x66, 0x66, 0x66, 0x90, 0xC3,
    ];
    assert_eq!(
        verify_x86_64(&pfx, X86VerifyPolicy::standard()),
        Err(X86VerifyError::ExcessivePrefixes { offset: 4 })
    );
    let int3 = [0xF3, 0x0F, 0x1E, 0xFA, 0xCC, 0xC3];
    assert_eq!(
        verify_x86_64(&int3, X86VerifyPolicy::constant_time()),
        Err(X86VerifyError::ForbiddenCtTrap { offset: 4 })
    );
    let ud2 = [0xF3, 0x0F, 0x1E, 0xFA, 0x0F, 0x0B, 0xC3];
    assert_eq!(
        verify_x86_64(&ud2, X86VerifyPolicy::constant_time()),
        Err(X86VerifyError::ForbiddenCtTrap { offset: 4 })
    );
    let unk2 = [0xF3, 0x0F, 0x1E, 0xFA, 0x0F, 0x77, 0xC3];
    assert_eq!(
        verify_x86_64(&unk2, X86VerifyPolicy::constant_time()),
        Err(X86VerifyError::UnsupportedCtOpcode {
            offset: 4,
            opcode: 0x77
        })
    );
    let unk1 = [0xF3, 0x0F, 0x1E, 0xFA, 0xF1, 0xC3];
    assert_eq!(
        verify_x86_64(&unk1, X86VerifyPolicy::constant_time()),
        Err(X86VerifyError::UnsupportedCtOpcode {
            offset: 4,
            opcode: 0xF1
        })
    );
}
