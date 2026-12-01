#![no_std]
#![forbid(unsafe_code)]

//! Gate 0: independent Zone A UTF-8 source micro-kernel verifier.
//!
//! Checks:
//! 1. Valid non-empty UTF-8 source bytes.
//! 2. Pure/total function flags (zero heap allocation, zero panicking or
//!    unguarded div-by-zero operations, zero IO/network effects).
//! 3. Conservation law balance (`sum(inputs) == sum(outputs)`) in exact `I256`.
//! 4. Strictly decreasing well-founded termination measures on recursion/loops.

use gift_tcb_core::i256::I256;
use gift_tcb_core::mux_types::{MuxChannelId, MuxFrameKind, MuxHeader};
use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 1 in `mk_mask`).
pub const MK_ID: MkId = match MkId::new(1) {
    Some(id) => id,
    None => panic!("invalid MkId"),
};

/// Dedicated Layer 0 multiplexer channel for Gate 0 (`gift-mk-src-za`).
pub const MUX_CHANNEL: MuxChannelId = match MuxChannelId::new(1) {
    Some(ch) => ch,
    None => panic!("invalid MuxChannelId"),
};

const WITNESS_DOMAIN_TAG: &[u8] = b"GIFT-MK-SRC-ZA-V1\0";

/// Zone A purity and totality flags audited by Gate 0.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct ZoneAPurityFlags {
    pub uses_heap_alloc: bool,
    pub has_panicking_or_unguarded_div: bool,
    pub has_io_or_net_effects: bool,
}

impl ZoneAPurityFlags {
    /// Pure, total, allocation-free, effect-free Zone A profile.
    pub const PURE_TOTAL: Self = Self {
        uses_heap_alloc: false,
        has_panicking_or_unguarded_div: false,
        has_io_or_net_effects: false,
    };

    #[must_use]
    pub const fn is_pure_total(self) -> bool {
        !self.uses_heap_alloc && !self.has_panicking_or_unguarded_div && !self.has_io_or_net_effects
    }
}

/// Well-founded natural-number measure transition for a loop or recursive edge.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TerminationStep {
    pub site_id: u32,
    pub measure_before: u64,
    pub measure_after: u64,
}

/// Canonical Zone A transition certificate submitted to Gate 0.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ZoneATransition<'a> {
    pub source_bytes: &'a [u8],
    pub purity: ZoneAPurityFlags,
    pub inputs: &'a [u64],
    pub outputs: &'a [u64],
    pub termination_steps: &'a [TerminationStep],
}

/// Fail-closed rejection reason emitted by `verify_zone_a`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ZoneARejectReason {
    EmptySource,
    InvalidUtf8Source,
    ForbiddenHeapAlloc,
    ForbiddenPanickingOrUnguardedDiv,
    ForbiddenIoOrNetEffect,
    ConservationOverflow,
    ConservationViolation,
    NonDecreasingMeasure { site_id: u32 },
}

/// Attested Gate 0 verification verdict with SHA-256 witness digest and Layer 0 mux header.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MicrokernelVerdict {
    pub mk_id: MkId,
    pub evidence: EvidenceLevel,
    pub accepted: bool,
    pub reject_reason: Option<ZoneARejectReason>,
    pub witness_digest: [u8; 32],
    pub receipt: CoreReceipt,
    pub mux_header: MuxHeader,
}

impl MicrokernelVerdict {
    #[must_use]
    pub const fn is_accepted(&self) -> bool {
        self.accepted
    }

    #[must_use]
    pub const fn with_seq(mut self, seq: u64) -> Self {
        self.mux_header.seq = seq;
        self
    }
}

/// Computes the deterministic SHA-256 witness digest over a `ZoneATransition`.
#[must_use]
pub fn compute_witness_digest(transition: &ZoneATransition<'_>) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(WITNESS_DOMAIN_TAG);
    h.update(&(transition.source_bytes.len() as u64).to_le_bytes());
    h.update(transition.source_bytes);
    h.update(&[
        u8::from(transition.purity.uses_heap_alloc),
        u8::from(transition.purity.has_panicking_or_unguarded_div),
        u8::from(transition.purity.has_io_or_net_effects),
    ]);
    h.update(&(transition.inputs.len() as u64).to_le_bytes());
    for &val in transition.inputs {
        h.update(&val.to_le_bytes());
    }
    h.update(&(transition.outputs.len() as u64).to_le_bytes());
    for &val in transition.outputs {
        h.update(&val.to_le_bytes());
    }
    h.update(&(transition.termination_steps.len() as u64).to_le_bytes());
    for step in transition.termination_steps {
        h.update(&step.site_id.to_le_bytes());
        h.update(&step.measure_before.to_le_bytes());
        h.update(&step.measure_after.to_le_bytes());
    }
    h.finalize()
}

fn sum_exact_i256(values: &[u64]) -> Option<I256> {
    let mut acc = I256::ZERO;
    for &v in values {
        acc = acc.checked_add(I256::from_u64(v))?;
    }
    Some(acc)
}

fn check_transition(transition: &ZoneATransition<'_>) -> Result<(), ZoneARejectReason> {
    if transition.source_bytes.is_empty() {
        return Err(ZoneARejectReason::EmptySource);
    }
    if core::str::from_utf8(transition.source_bytes).is_err() {
        return Err(ZoneARejectReason::InvalidUtf8Source);
    }
    if transition.purity.uses_heap_alloc {
        return Err(ZoneARejectReason::ForbiddenHeapAlloc);
    }
    if transition.purity.has_panicking_or_unguarded_div {
        return Err(ZoneARejectReason::ForbiddenPanickingOrUnguardedDiv);
    }
    if transition.purity.has_io_or_net_effects {
        return Err(ZoneARejectReason::ForbiddenIoOrNetEffect);
    }

    let in_sum =
        sum_exact_i256(transition.inputs).ok_or(ZoneARejectReason::ConservationOverflow)?;
    let out_sum =
        sum_exact_i256(transition.outputs).ok_or(ZoneARejectReason::ConservationOverflow)?;
    if in_sum != out_sum {
        return Err(ZoneARejectReason::ConservationViolation);
    }

    for step in transition.termination_steps {
        if step.measure_after >= step.measure_before {
            return Err(ZoneARejectReason::NonDecreasingMeasure {
                site_id: step.site_id,
            });
        }
    }
    Ok(())
}

/// Verifies a Zone A transition and returns an attested `MicrokernelVerdict`.
#[must_use]
pub fn verify_zone_a(transition: &ZoneATransition<'_>) -> MicrokernelVerdict {
    let witness_digest = compute_witness_digest(transition);
    let (evidence, accepted, reject_reason) = match check_transition(transition) {
        Ok(()) => (EvidenceLevel::Proven, true, None),
        Err(reason) => (EvidenceLevel::Trust, false, Some(reason)),
    };
    let receipt = CoreReceipt::seal(MK_ID, evidence, &witness_digest);
    let mux_header = MuxHeader {
        channel: MUX_CHANNEL,
        kind: MuxFrameKind::Receipt,
        seq: 0,
        payload_len: 32,
    };
    MicrokernelVerdict {
        mk_id: MK_ID,
        evidence,
        accepted,
        reject_reason,
        witness_digest,
        receipt,
        mux_header,
    }
}

/// Fail-closed legacy byte-slice entry point; returns `EvidenceLevel::Trust`.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_transition() -> ZoneATransition<'static> {
        ZoneATransition {
            source_bytes: b"fn transfer(a: u64, b: u64) -> (u64, u64) { (a - 10, b + 10) }",
            purity: ZoneAPurityFlags::PURE_TOTAL,
            inputs: &[100, 50],
            outputs: &[90, 60],
            termination_steps: &[
                TerminationStep {
                    site_id: 1,
                    measure_before: 10,
                    measure_after: 9,
                },
                TerminationStep {
                    site_id: 2,
                    measure_before: 1,
                    measure_after: 0,
                },
            ],
        }
    }

    #[test]
    fn valid_zone_a_transition_produces_proven_verdict() {
        let tx = valid_transition();
        let verdict = verify_zone_a(&tx).with_seq(7);
        assert!(verdict.is_accepted());
        assert_eq!(verdict.mk_id, MK_ID);
        assert_eq!(verdict.mk_id.get(), 1);
        assert_eq!(verdict.evidence, EvidenceLevel::Proven);
        assert_eq!(verdict.reject_reason, None);
        assert!(verdict.receipt.verify_payload(&verdict.witness_digest));
        assert_eq!(verdict.mux_header.channel, MUX_CHANNEL);
        assert_eq!(verdict.mux_header.kind, MuxFrameKind::Receipt);
        assert_eq!(verdict.mux_header.seq, 7);
        assert_eq!(verdict.mux_header.payload_len, 32);
        assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
    }

    #[test]
    fn rejects_conservation_violation() {
        let mut tx = valid_transition();
        tx.outputs = &[90, 61];
        let verdict = verify_zone_a(&tx);
        assert!(!verdict.is_accepted());
        assert_eq!(verdict.evidence, EvidenceLevel::Trust);
        assert_eq!(
            verdict.reject_reason,
            Some(ZoneARejectReason::ConservationViolation)
        );
        assert!(verdict.receipt.verify_payload(&verdict.witness_digest));
    }

    #[test]
    fn rejects_non_decreasing_termination_measure() {
        let mut tx = valid_transition();
        tx.termination_steps = &[TerminationStep {
            site_id: 42,
            measure_before: 5,
            measure_after: 5,
        }];
        let verdict = verify_zone_a(&tx);
        assert!(!verdict.is_accepted());
        assert_eq!(verdict.evidence, EvidenceLevel::Trust);
        assert_eq!(
            verdict.reject_reason,
            Some(ZoneARejectReason::NonDecreasingMeasure { site_id: 42 })
        );
    }

    #[test]
    fn rejects_forbidden_io_alloc_and_panicking_ops() {
        let mut tx_io = valid_transition();
        tx_io.purity.has_io_or_net_effects = true;
        assert_eq!(
            verify_zone_a(&tx_io).reject_reason,
            Some(ZoneARejectReason::ForbiddenIoOrNetEffect)
        );

        let mut tx_alloc = valid_transition();
        tx_alloc.purity.uses_heap_alloc = true;
        assert_eq!(
            verify_zone_a(&tx_alloc).reject_reason,
            Some(ZoneARejectReason::ForbiddenHeapAlloc)
        );

        let mut tx_div = valid_transition();
        tx_div.purity.has_panicking_or_unguarded_div = true;
        assert_eq!(
            verify_zone_a(&tx_div).reject_reason,
            Some(ZoneARejectReason::ForbiddenPanickingOrUnguardedDiv)
        );
    }
}
