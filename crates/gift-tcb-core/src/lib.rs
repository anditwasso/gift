#![no_std]
#![forbid(unsafe_code)]

pub mod gfc3;
pub mod i256;
pub mod mux_types;
pub mod sha256;

use crate::sha256::Sha256;

/// Evidence tier with strict total order: `Trust < Dst < Proven`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum EvidenceLevel {
    Trust = 0,
    Dst = 1,
    Proven = 2,
}

impl EvidenceLevel {
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Trust),
            1 => Some(Self::Dst),
            2 => Some(Self::Proven),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Bounded micro-kernel capability identifier (`0..=12`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct MkId(u8);

impl MkId {
    pub const MAX: u8 = 12;

    #[must_use]
    pub const fn new(raw: u8) -> Option<Self> {
        if raw <= Self::MAX {
            Some(Self(raw))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

const RECEIPT_DOMAIN_TAG: &[u8] = b"GIFT-CORE-RECEIPT-V1\0";

/// Unforgeable sealed receipt committed over `(mk_id, evidence, payload)`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct CoreReceipt {
    mk_id: MkId,
    evidence: EvidenceLevel,
    digest: [u8; 32],
    _sealed: (),
}

impl CoreReceipt {
    #[must_use]
    pub fn seal(mk_id: MkId, evidence: EvidenceLevel, payload: &[u8]) -> Self {
        let digest = Self::compute_digest(mk_id, evidence, payload);
        Self {
            mk_id,
            evidence,
            digest,
            _sealed: (),
        }
    }

    #[must_use]
    pub const fn mk_id(&self) -> MkId {
        self.mk_id
    }

    #[must_use]
    pub const fn evidence(&self) -> EvidenceLevel {
        self.evidence
    }

    #[must_use]
    pub const fn digest(&self) -> &[u8; 32] {
        &self.digest
    }

    #[must_use]
    pub fn verify_payload(&self, payload: &[u8]) -> bool {
        Self::compute_digest(self.mk_id, self.evidence, payload) == self.digest
    }

    fn compute_digest(mk_id: MkId, evidence: EvidenceLevel, payload: &[u8]) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(RECEIPT_DOMAIN_TAG);
        h.update(&[mk_id.get(), evidence.as_u8()]);
        h.update(&(payload.len() as u64).to_le_bytes());
        h.update(payload);
        h.finalize()
    }
}

#[cfg(test)]
mod tests {
    use super::{CoreReceipt, EvidenceLevel, MkId};

    #[test]
    fn evidence_mk_id_and_receipt() {
        assert!(EvidenceLevel::Trust < EvidenceLevel::Dst);
        assert!(EvidenceLevel::Dst < EvidenceLevel::Proven);
        assert_eq!(EvidenceLevel::from_u8(2), Some(EvidenceLevel::Proven));
        assert_eq!(EvidenceLevel::from_u8(3), None);
        assert_eq!(MkId::new(12).map(MkId::get), Some(12));
        assert!(MkId::new(13).is_none());

        let mk = MkId::new(5).expect("valid mk_id");
        let r = CoreReceipt::seal(mk, EvidenceLevel::Proven, b"kernel-proof");
        assert_eq!(r.mk_id(), mk);
        assert_eq!(r.evidence(), EvidenceLevel::Proven);
        assert!(r.verify_payload(b"kernel-proof"));
        assert!(!r.verify_payload(b"tampered"));
    }
}
