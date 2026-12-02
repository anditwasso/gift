// SPDX-License-Identifier: MPL-2.0
use gift_mk_mmio_svd::*;
use gift_tcb_core::EvidenceLevel;

const VALID_REGS: [SvdRegister; 4] = [
    SvdRegister {
        base: 0x4000_0000,
        offset: 0x00,
        width: 4,
        access: RegAccess::ReadOnly,
    },
    SvdRegister {
        base: 0x4000_0000,
        offset: 0x04,
        width: 4,
        access: RegAccess::WriteOnly,
    },
    SvdRegister {
        base: 0x4000_0000,
        offset: 0x08,
        width: 2,
        access: RegAccess::ReadWrite,
    },
    SvdRegister {
        base: 0x4000_0000,
        offset: 0x10,
        width: 8,
        access: RegAccess::ReadWrite,
    },
];

#[test]
fn mk_id_and_stub_fail_closed() {
    assert_eq!(MK_ID.get(), 9);
    assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
}

#[test]
fn valid_svd_register_map_attested() {
    let accesses = [
        MmioAccess {
            addr: 0x4000_0000,
            width: 4,
            kind: AccessKind::Read,
        },
        MmioAccess {
            addr: 0x4000_0004,
            width: 4,
            kind: AccessKind::Write,
        },
        MmioAccess {
            addr: 0x4000_0008,
            width: 2,
            kind: AccessKind::Read,
        },
        MmioAccess {
            addr: 0x4000_0008,
            width: 2,
            kind: AccessKind::Write,
        },
        MmioAccess {
            addr: 0x4000_0010,
            width: 8,
            kind: AccessKind::Write,
        },
    ];
    let digest = svd_map_digest(&VALID_REGS);
    let verdict = verify_mmio_locked(digest, &VALID_REGS, &accesses).expect("valid MMIO");
    assert_eq!(verdict.evidence, EvidenceLevel::Proven);
    assert_eq!(verdict.receipt.mk_id(), MK_ID);
    assert_eq!(verdict.receipt.evidence(), EvidenceLevel::Proven);
    assert_eq!(verdict.register_count, 4);
    assert_eq!(verdict.access_count, 5);
    assert_eq!(verdict.map_digest, digest);
}

#[test]
fn rejects_write_to_read_only_register() {
    let accesses = [MmioAccess {
        addr: 0x4000_0000,
        width: 4,
        kind: AccessKind::Write,
    }];
    assert_eq!(
        verify_mmio(&VALID_REGS, &accesses),
        Err(MmioError::PermissionDenied {
            access_index: 0,
            reg_index: 0,
            kind: AccessKind::Write,
            allowed: RegAccess::ReadOnly,
        })
    );
}

#[test]
fn rejects_overlapping_registers() {
    let regs = [
        SvdRegister {
            base: 0x4000_0000,
            offset: 0x00,
            width: 4,
            access: RegAccess::ReadWrite,
        },
        SvdRegister {
            base: 0x4000_0000,
            offset: 0x02,
            width: 2,
            access: RegAccess::ReadOnly,
        },
    ];
    assert_eq!(
        verify_mmio(&regs, &[]),
        Err(MmioError::OverlappingRegisters {
            first_index: 0,
            second_index: 1
        })
    );
}

#[test]
fn rejects_unaligned_access_and_out_of_range() {
    let unaligned = [MmioAccess {
        addr: 0x4000_0002,
        width: 4,
        kind: AccessKind::Read,
    }];
    assert_eq!(
        verify_mmio(&VALID_REGS, &unaligned),
        Err(MmioError::UnalignedAccess {
            access_index: 0,
            addr: 0x4000_0002,
            width: 4
        })
    );
    let oob = [MmioAccess {
        addr: 0x4000_0020,
        width: 4,
        kind: AccessKind::Read,
    }];
    assert_eq!(
        verify_mmio(&VALID_REGS, &oob),
        Err(MmioError::OutOfRangeAccess {
            access_index: 0,
            addr: 0x4000_0020,
            width: 4
        })
    );
}
