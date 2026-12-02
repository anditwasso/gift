// SPDX-License-Identifier: MPL-2.0
//! Zero-dependency `#![no_std]` Wall 2 Trusted Computing Base (TCB) core library.
//!
//! Provides the canonical evidence-level lattice, bounded micro-kernel identifiers,
//! SHA-256 receipt sealing, exact 256-bit signed arithmetic, Layer 0 multiplexer
//! header types, and the panic-free `GFC3-v1 Raw` proof-certificate verifier.

#![no_std]
#![forbid(unsafe_code)]

pub mod gfc3;
pub mod gfc3_kernel;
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
    /// Decodes a raw `u8` tag into an [`EvidenceLevel`], returning `None` if out of range.
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Trust),
            1 => Some(Self::Dst),
            2 => Some(Self::Proven),
            _ => None,
        }
    }

    /// Returns the canonical `u8` wire discriminant for this evidence tier.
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
    /// Maximum valid micro-kernel identifier (`12`).
    pub const MAX: u8 = 12;

    /// Constructs a bounded [`MkId`] when `raw <= MkId::MAX`, otherwise returns `None`.
    #[must_use]
    pub const fn new(raw: u8) -> Option<Self> {
        if raw <= Self::MAX {
            Some(Self(raw))
        } else {
            None
        }
    }

    /// Returns the underlying micro-kernel index (`0..=12`).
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
    /// Seals a domain-separated SHA-256 receipt over `(mk_id, evidence, payload)`.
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

    /// Returns the micro-kernel identifier bound to this receipt.
    #[must_use]
    pub const fn mk_id(&self) -> MkId {
        self.mk_id
    }

    /// Returns the evidence tier committed in this receipt.
    #[must_use]
    pub const fn evidence(&self) -> EvidenceLevel {
        self.evidence
    }

    /// Returns the 32-byte SHA-256 commitment digest of this receipt.
    #[must_use]
    pub const fn digest(&self) -> &[u8; 32] {
        &self.digest
    }

    /// Verifies that `payload` reproduces this receipt's SHA-256 commitment digest.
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
