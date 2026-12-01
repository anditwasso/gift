#![no_std]
#![forbid(unsafe_code)]

//! Tier 2 Profile: lock-anchored SVD digest MMIO address/width/permission audit micro-kernel.

use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 9 in `mk_mask`).
pub const MK_ID: MkId = match MkId::new(9) {
    Some(id) => id,
    None => panic!("invalid MkId"),
};

const SVD_MAP_DOMAIN_TAG: &[u8] = b"GIFT-MK-MMIO-SVD-MAP-V1\0";
const VERDICT_DOMAIN_TAG: &[u8] = b"GIFT-MK-MMIO-VERDICT-V1\0";

/// Permitted access policy for an SVD-declared MMIO register.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum RegAccess {
    ReadOnly = 0,
    WriteOnly = 1,
    ReadWrite = 2,
}

impl RegAccess {
    /// Returns whether `kind` is permitted by this register access policy.
    #[must_use]
    pub const fn allows(self, kind: AccessKind) -> bool {
        matches!(
            (self, kind),
            (Self::ReadOnly, AccessKind::Read)
                | (Self::WriteOnly, AccessKind::Write)
                | (Self::ReadWrite, AccessKind::Read | AccessKind::Write)
        )
    }

    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Direction of an observed MMIO bus transaction.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum AccessKind {
    Read = 0,
    Write = 1,
}

impl AccessKind {
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// SVD register descriptor covering `[base + offset, base + offset + width)`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SvdRegister {
    pub base: u64,
    pub offset: u64,
    pub width: u8,
    pub access: RegAccess,
}

/// Single MMIO transaction recorded in the access log.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MmioAccess {
    pub addr: u64,
    pub width: u8,
    pub kind: AccessKind,
}

/// Fail-closed rejection reason produced by MMIO/SVD verification.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MmioError {
    EmptyRegisterMap,
    SvdDigestMismatch,
    InvalidRegisterWidth {
        reg_index: usize,
        width: u8,
    },
    AddressOverflow {
        reg_index: usize,
    },
    UnalignedRegister {
        reg_index: usize,
        addr: u64,
        width: u8,
    },
    OverlappingRegisters {
        first_index: usize,
        second_index: usize,
    },
    InvalidAccessWidth {
        access_index: usize,
        width: u8,
    },
    UnalignedAccess {
        access_index: usize,
        addr: u64,
        width: u8,
    },
    OutOfRangeAccess {
        access_index: usize,
        addr: u64,
        width: u8,
    },
    WidthMismatch {
        access_index: usize,
        reg_index: usize,
        expected: u8,
        actual: u8,
    },
    PermissionDenied {
        access_index: usize,
        reg_index: usize,
        kind: AccessKind,
        allowed: RegAccess,
    },
}

/// Attested verdict returned when all MMIO/SVD safety invariants hold.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MmioVerdict {
    pub evidence: EvidenceLevel,
    pub receipt: CoreReceipt,
    pub register_count: usize,
    pub access_count: usize,
    pub map_digest: [u8; 32],
}

/// Wave 0 fail-closed verification stub; returns `EvidenceLevel::Trust`.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

/// Computes the canonical SHA-256 digest of an SVD register map for `gift.lock` anchoring.
#[must_use]
pub fn svd_map_digest(registers: &[SvdRegister]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(SVD_MAP_DOMAIN_TAG);
    h.update(&(registers.len() as u64).to_le_bytes());
    for r in registers {
        h.update(&r.base.to_le_bytes());
        h.update(&r.offset.to_le_bytes());
        h.update(&[r.width, r.access.as_u8()]);
    }
    h.finalize()
}

/// Verifies MMIO/SVD register safety against a `gift.lock`-anchored SVD map digest.
pub fn verify_mmio_locked(
    lock_svd_digest: [u8; 32],
    registers: &[SvdRegister],
    accesses: &[MmioAccess],
) -> Result<MmioVerdict, MmioError> {
    if svd_map_digest(registers) != lock_svd_digest {
        return Err(MmioError::SvdDigestMismatch);
    }
    verify_mmio(registers, accesses)
}

/// Verifies MMIO/SVD register map disjointness, alignment, width, permission, and range invariants.
pub fn verify_mmio(
    registers: &[SvdRegister],
    accesses: &[MmioAccess],
) -> Result<MmioVerdict, MmioError> {
    if registers.is_empty() {
        return Err(MmioError::EmptyRegisterMap);
    }

    for (i, reg) in registers.iter().enumerate() {
        let (start, _) = validate_register(i, reg)?;
        if start % u64::from(reg.width) != 0 {
            return Err(MmioError::UnalignedRegister {
                reg_index: i,
                addr: start,
                width: reg.width,
            });
        }
    }

    for (i, reg_i) in registers.iter().enumerate() {
        let (s1, e1) = validate_register(i, reg_i)?;
        for (j, reg_j) in registers.iter().enumerate().skip(i + 1) {
            let (s2, e2) = validate_register(j, reg_j)?;
            if s1 < e2 && s2 < e1 {
                return Err(MmioError::OverlappingRegisters {
                    first_index: i,
                    second_index: j,
                });
            }
        }
    }

    for (idx, acc) in accesses.iter().enumerate() {
        if !is_valid_width(acc.width) {
            return Err(MmioError::InvalidAccessWidth {
                access_index: idx,
                width: acc.width,
            });
        }
        if acc.addr % u64::from(acc.width) != 0 {
            return Err(MmioError::UnalignedAccess {
                access_index: idx,
                addr: acc.addr,
                width: acc.width,
            });
        }
        let acc_end =
            acc.addr
                .checked_add(u64::from(acc.width))
                .ok_or(MmioError::OutOfRangeAccess {
                    access_index: idx,
                    addr: acc.addr,
                    width: acc.width,
                })?;

        let mut matched = false;
        for (reg_index, reg) in registers.iter().enumerate() {
            let (reg_start, reg_end) = validate_register(reg_index, reg)?;
            if acc.addr < reg_end && reg_start < acc_end {
                if acc.addr != reg_start || acc.width != reg.width {
                    return Err(MmioError::WidthMismatch {
                        access_index: idx,
                        reg_index,
                        expected: reg.width,
                        actual: acc.width,
                    });
                }
                if !reg.access.allows(acc.kind) {
                    return Err(MmioError::PermissionDenied {
                        access_index: idx,
                        reg_index,
                        kind: acc.kind,
                        allowed: reg.access,
                    });
                }
                matched = true;
                break;
            }
        }
        if !matched {
            return Err(MmioError::OutOfRangeAccess {
                access_index: idx,
                addr: acc.addr,
                width: acc.width,
            });
        }
    }

    let map_digest = svd_map_digest(registers);
    let mut h = Sha256::new();
    h.update(VERDICT_DOMAIN_TAG);
    h.update(&map_digest);
    h.update(&(accesses.len() as u64).to_le_bytes());
    for acc in accesses {
        h.update(&acc.addr.to_le_bytes());
        h.update(&[acc.width, acc.kind.as_u8()]);
    }
    let receipt = CoreReceipt::seal(MK_ID, EvidenceLevel::Proven, &h.finalize());

    Ok(MmioVerdict {
        evidence: EvidenceLevel::Proven,
        receipt,
        register_count: registers.len(),
        access_count: accesses.len(),
        map_digest,
    })
}

const fn is_valid_width(width: u8) -> bool {
    matches!(width, 1 | 2 | 4 | 8)
}

const fn validate_register(reg_index: usize, reg: &SvdRegister) -> Result<(u64, u64), MmioError> {
    if !is_valid_width(reg.width) {
        return Err(MmioError::InvalidRegisterWidth {
            reg_index,
            width: reg.width,
        });
    }
    let Some(start) = reg.base.checked_add(reg.offset) else {
        return Err(MmioError::AddressOverflow { reg_index });
    };
    let Some(end) = start.checked_add(reg.width as u64) else {
        return Err(MmioError::AddressOverflow { reg_index });
    };
    Ok((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
