// SPDX-License-Identifier: MPL-2.0
use gift_mk_mpk_x86::*;
use gift_tcb_core::EvidenceLevel;

fn build_clean_image() -> [u8; 64] {
    let mut img = [0x90u8; 64];
    // Trampoline [16, 20): WRPKRU (0F 01 EF) + NOP
    img[16..19].copy_from_slice(&WRPKRU_BYTES);
    // Immediate PKRU check at 20..27: CMP EAX, 0x55555550 + JNE +4
    img[20..27].copy_from_slice(&[0x3D, 0x50, 0x55, 0x55, 0x55, 0x75, 0x04]);
    // LFENCE (0F AE E8) must not trigger false-positive XRSTOR
    img[32..35].copy_from_slice(&[0x0F, 0xAE, 0xE8]);
    // Trusted XRSTOR [RDI] (0F AE 2F) at 48..51
    img[48..51].copy_from_slice(&[0x0F, 0xAE, 0x2F]);
    img
}

#[test]
fn mk_id_is_bound() {
    assert_eq!(MK_ID.get(), 11);
}

#[test]
fn clean_binary_with_whitelisted_trampoline_passes() {
    let img = build_clean_image();
    let cfg = MpkScanConfig {
        trampolines: &[ByteRange::new(16, 20)],
        trusted_ctx_switch: Some(ByteRange::new(48, 56)),
    };
    let v = verify_mpk_binary(&img, &cfg).expect("clean binary should pass");
    assert_eq!(v.evidence, EvidenceLevel::Proven);
    assert_eq!(v.receipt.mk_id(), MK_ID);
    assert_eq!(v.whitelisted_wrpkru, 1);
    assert_eq!(v.whitelisted_xrstor, 1);
}

#[test]
fn rogue_wrpkru_and_xrstor_gadgets_rejected() {
    let mut img = build_clean_image();
    img[5..8].copy_from_slice(&WRPKRU_BYTES);
    let cfg = MpkScanConfig {
        trampolines: &[ByteRange::new(16, 20)],
        trusted_ctx_switch: Some(ByteRange::new(48, 56)),
    };
    assert_eq!(
        verify_mpk_binary(&img, &cfg),
        Err(MpkViolation::RogueWrpkru { offset: 5 })
    );

    let clean = build_clean_image();
    let no_ctx = MpkScanConfig {
        trampolines: &[ByteRange::new(16, 20)],
        trusted_ctx_switch: None,
    };
    assert_eq!(
        verify_mpk_binary(&clean, &no_ctx),
        Err(MpkViolation::RogueXrstor { offset: 48 })
    );
}

#[test]
fn p0_09_rejects_syscall_sysenter_and_int80() {
    let cfg = MpkScanConfig {
        trampolines: &[ByteRange::new(16, 20)],
        trusted_ctx_switch: Some(ByteRange::new(48, 56)),
    };

    let mut with_syscall = build_clean_image();
    with_syscall[8..10].copy_from_slice(&SYSCALL_BYTES);
    assert_eq!(
        verify_mpk_binary(&with_syscall, &cfg),
        Err(MpkViolation::RogueSyscall {
            offset: 8,
            kind: ForbiddenSyscallKind::Syscall,
        })
    );

    let mut with_sysenter = build_clean_image();
    with_sysenter[10..12].copy_from_slice(&SYSENTER_BYTES);
    assert_eq!(
        verify_mpk_binary(&with_sysenter, &cfg),
        Err(MpkViolation::RogueSyscall {
            offset: 10,
            kind: ForbiddenSyscallKind::Sysenter,
        })
    );

    let mut with_int80 = build_clean_image();
    with_int80[12..14].copy_from_slice(&INT80_BYTES);
    assert_eq!(
        verify_mpk_binary(&with_int80, &cfg),
        Err(MpkViolation::RogueSyscall {
            offset: 12,
            kind: ForbiddenSyscallKind::Int80,
        })
    );

    // Trailing 2-byte boundary check (offset == len - 2).
    let mut trailing_syscall = build_clean_image();
    trailing_syscall[62..64].copy_from_slice(&SYSCALL_BYTES);
    assert_eq!(
        verify_mpk_binary(&trailing_syscall, &cfg),
        Err(MpkViolation::RogueSyscall {
            offset: 62,
            kind: ForbiddenSyscallKind::Syscall,
        })
    );

    // Minimal 2-byte section containing INT 0x80.
    let empty_cfg = MpkScanConfig {
        trampolines: &[],
        trusted_ctx_switch: None,
    };
    assert_eq!(
        verify_mpk_binary(&INT80_BYTES, &empty_cfg),
        Err(MpkViolation::RogueSyscall {
            offset: 0,
            kind: ForbiddenSyscallKind::Int80,
        })
    );
}

#[test]
fn unaligned_overlapping_and_unchecked_trampolines_rejected() {
    let img = build_clean_image();
    let unaligned = MpkScanConfig {
        trampolines: &[ByteRange::new(17, 20)],
        trusted_ctx_switch: Some(ByteRange::new(48, 56)),
    };
    assert_eq!(
        verify_mpk_binary(&img, &unaligned),
        Err(MpkViolation::UnalignedTrampoline {
            index: 0,
            start: 17
        })
    );

    let overlapping = MpkScanConfig {
        trampolines: &[ByteRange::new(16, 20), ByteRange::new(16, 20)],
        trusted_ctx_switch: Some(ByteRange::new(48, 56)),
    };
    assert_eq!(
        verify_mpk_binary(&img, &overlapping),
        Err(MpkViolation::OverlappingTrampolines {
            first: 0,
            second: 1
        })
    );

    let mut no_check = build_clean_image();
    no_check[20] = 0x90;
    let cfg = MpkScanConfig {
        trampolines: &[ByteRange::new(16, 20)],
        trusted_ctx_switch: Some(ByteRange::new(48, 56)),
    };
    assert_eq!(
        verify_mpk_binary(&no_check, &cfg),
        Err(MpkViolation::MissingPkruCheck {
            index: 0,
            offset: 20
        })
    );

    let mut jne_zero = build_clean_image();
    jne_zero[26] = 0x00; // JNE +0 bypass
    assert_eq!(
        verify_mpk_binary(&jne_zero, &cfg),
        Err(MpkViolation::MissingPkruCheck {
            index: 0,
            offset: 20
        })
    );

    let mut xrstors = build_clean_image();
    xrstors[36..39].copy_from_slice(&[0x0F, 0xC7, 0x1F]); // XRSTORS [RDI]
    assert_eq!(
        verify_mpk_binary(&xrstors, &cfg),
        Err(MpkViolation::RogueXrstor { offset: 36 })
    );
}
