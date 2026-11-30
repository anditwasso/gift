#![no_std]
#![forbid(unsafe_code)]

pub use gift_tcb_core::EvidenceLevel;

/// Valid micro-kernel bitmask (Bits 0..=12: core + 12 Tier 1 micro-kernels).
pub const MK_VALID_MASK: u16 = 0x1FFF;
/// Reserved-zero micro-kernel bitmask (Bits 13..=15).
pub const MK_RESV_MASK: u16 = 0xE000;
/// Valid S3 extension bitmask (Bits 0..=3).
pub const EXT_VALID_MASK: u16 = 0x000F;
/// Reserved-zero S3 extension bitmask (Bits 4..=15).
pub const EXT_RESV_MASK: u16 = 0xFFF0;
/// Mandatory Tier 0 core bit (Bit 0 = `gift-tcb-core`).
pub const CORE_BIT: u16 = 0x0001;

/// Stateless profile verdict bitmap state audited by `verdict_mux_accept`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct VerdictState {
    pub mk_mask: u16,
    pub invoked_ext_mask: u16,
    pub required_mk_mask: u16,
    pub allowed_ext_mask: u16,
}

/// Five necessary and sufficient fail-closed checks (matches Lean `verdictMuxAccept_iff`):
/// 1. `mk_mask` has no reserved bits (13..=15) set.
/// 2. `invoked_ext_mask` has no reserved bits (4..=15) set.
/// 3. Bit 0 (`gift-tcb-core`) is set in `mk_mask`.
/// 4. Every profile-required micro-kernel bit is set in `mk_mask`.
/// 5. Every invoked S3 extension bit is permitted by `allowed_ext_mask`.
#[must_use]
pub const fn verdict_mux_accept(v: VerdictState) -> bool {
    (v.mk_mask & MK_RESV_MASK) == 0
        && (v.invoked_ext_mask & EXT_RESV_MASK) == 0
        && (v.mk_mask & CORE_BIT) == CORE_BIT
        && (v.mk_mask & v.required_mk_mask) == v.required_mk_mask
        && (v.invoked_ext_mask & !v.allowed_ext_mask) == 0
}

/// Fail-closed infimum aggregation over `Trust < Dst < Proven` (anti-laundering).
/// An empty slice defaults to `EvidenceLevel::Trust`.
#[must_use]
pub const fn aggregate_evidence(levels: &[EvidenceLevel]) -> EvidenceLevel {
    if levels.is_empty() {
        return EvidenceLevel::Trust;
    }
    let mut acc = levels[0];
    let mut i = 1;
    while i < levels.len() {
        if levels[i].as_u8() < acc.as_u8() {
            acc = levels[i];
        }
        i += 1;
    }
    acc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_masks_partition_u16() {
        assert_eq!(MK_VALID_MASK | MK_RESV_MASK, 0xFFFF);
        assert_eq!(MK_VALID_MASK & MK_RESV_MASK, 0);
        assert_eq!(EXT_VALID_MASK | EXT_RESV_MASK, 0xFFFF);
        assert_eq!(EXT_VALID_MASK & EXT_RESV_MASK, 0);
    }

    #[test]
    fn verdict_mux_five_checks() {
        let base = VerdictState {
            mk_mask: 0x0007,
            invoked_ext_mask: 0x0003,
            required_mk_mask: 0x0005,
            allowed_ext_mask: 0x0007,
        };
        assert!(verdict_mux_accept(base));
        assert!(!verdict_mux_accept(VerdictState { mk_mask: base.mk_mask | 0x2000, ..base }));
        assert!(!verdict_mux_accept(VerdictState { invoked_ext_mask: 0x0010, ..base }));
        assert!(!verdict_mux_accept(VerdictState { mk_mask: 0x0006, required_mk_mask: 0x0004, ..base }));
        assert!(!verdict_mux_accept(VerdictState { required_mk_mask: 0x0009, ..base }));
        assert!(!verdict_mux_accept(VerdictState { invoked_ext_mask: 0x0008, ..base }));
    }

    #[test]
    fn aggregate_evidence_prevents_laundering() {
        assert_eq!(aggregate_evidence(&[]), EvidenceLevel::Trust);
        assert_eq!(aggregate_evidence(&[EvidenceLevel::Proven, EvidenceLevel::Proven]), EvidenceLevel::Proven);
        assert_eq!(aggregate_evidence(&[EvidenceLevel::Proven, EvidenceLevel::Dst, EvidenceLevel::Proven]), EvidenceLevel::Dst);
        assert_eq!(aggregate_evidence(&[EvidenceLevel::Proven, EvidenceLevel::Trust]), EvidenceLevel::Trust);
    }
}
