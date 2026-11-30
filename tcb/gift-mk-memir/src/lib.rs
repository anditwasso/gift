#![no_std]
#![forbid(unsafe_code)]

//! Gate 2: MemIR linear consumption, Perceus aliasing, and zero-CowFallback audit micro-kernel.

use gift_tcb_core::{EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 2 in `mk_mask`).
pub const MK_ID: MkId = match MkId::new(2) {
    Some(id) => id,
    None => panic!("invalid MkId"),
};

/// Wave 0 fail-closed verification stub; returns `EvidenceLevel::Trust` until full audit lands.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mk_id_and_stub_fail_closed() {
        assert_eq!(MK_ID.get(), 2);
        assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
    }
}
