// SPDX-License-Identifier: MPL-2.0
//! Fail-closed 4-gate Wall 2 Verdict Multiplexer (`#![no_std]`, zero external dependencies).
//!
//! Aggregates independent [`GateReport`] receipts across `Gate1Gfc3..Gate4Domain`,
//! enforces microkernel bitmask (`0x1FFF`) and extension bitmask (`0x000F`) invariants,
//! prevents cross-gate artifact mix-and-match and evidence laundering, and provides
//! domain-separated SHA-256 report sealing over `MUX_DOMAIN_TAG`.

#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)
)]

pub use gift_tcb_core::EvidenceLevel;
use gift_tcb_core::sha256::Sha256;

/// Bitmask of all 13 valid Wall-2 micro-kernel bits (`bits 0..=12`).
pub const MK_VALID_MASK: u16 = 0x1FFF;
/// Bitmask of reserved Wall-2 micro-kernel bits (`bits 13..=15`); must be zero.
pub const MK_RESV_MASK: u16 = 0xE000;
/// Bitmask of valid `ABI-S3` extension slots (`bits 0..=3`, aligned with `GFC3_MAX_EXT_SLOTS`).
pub const EXT_VALID_MASK: u16 = 0x000F;
/// Bitmask of reserved `ABI-S3` extension slots (`bits 4..=15`); must be zero.
pub const EXT_RESV_MASK: u16 = 0xFFF0;
/// Mandatory `gift-tcb-core` (`GFC3`) micro-kernel bit (`bit 0`).
pub const CORE_BIT: u16 = 0x0001;
/// Bitmask covering all four verification gates (`Gate1Gfc3..Gate4Domain`).
pub const ALL_GATES_MASK: u8 = 0x0F;
const MAX_REPORTS: usize = 16;
const MUX_DOMAIN_TAG: &[u8] = b"GIFT-VERDICT-MUX-V1\0";

/// Returns `true` iff every byte of `digest` is `0x00`.
const fn is_zero_digest(digest: &[u8; 32]) -> bool {
    let mut rest: &[u8] = digest.as_slice();
    let mut acc = 0u8;
    while let Some((&b, tail)) = rest.split_first() {
        acc |= b;
        rest = tail;
    }
    acc == 0
}

/// Constant-time 32-byte digest equality without bare indexing.
fn digests_equal(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Computes a domain-separated SHA-256 seal over `(gate_bit, evidence, payload_digest)`
/// bound to `MUX_DOMAIN_TAG`.
#[must_use]
pub fn seal_gate_report_digest(
    gate_bit: u8,
    evidence: EvidenceLevel,
    payload_digest: &[u8; 32],
) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(MUX_DOMAIN_TAG);
    h.update(&[gate_bit, evidence.as_u8()]);
    h.update(payload_digest);
    h.finalize()
}

/// Verifies `expected_seal` against `(gate_bit, evidence, payload_digest)` in constant time.
///
/// Fails closed if `gate_bit` is zero or sets reserved bits outside `ALL_GATES_MASK`,
/// or if `payload_digest` or `expected_seal` is all-zero.
#[must_use]
pub fn verify_gate_report_seal(
    gate_bit: u8,
    evidence: EvidenceLevel,
    payload_digest: &[u8; 32],
    expected_seal: &[u8; 32],
) -> bool {
    if gate_bit == 0
        || (gate_bit & !ALL_GATES_MASK) != 0
        || is_zero_digest(payload_digest)
        || is_zero_digest(expected_seal)
    {
        return false;
    }
    let computed = seal_gate_report_digest(gate_bit, evidence, payload_digest);
    digests_equal(&computed, expected_seal)
}

/// Returns `true` iff `ext_slot` falls within `EXT_VALID_MASK` (`0..=3`).
#[must_use]
pub const fn is_valid_ext_slot(ext_slot: u8) -> bool {
    ext_slot < 4 && ((1u16 << ext_slot) & EXT_VALID_MASK) != 0
}

/// Bitmask inputs evaluated by [`verdict_mux_accept`] for fail-closed policy enforcement.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct VerdictState {
    pub mk_mask: u16,
    pub invoked_ext_mask: u16,
    pub required_mk_mask: u16,
    pub allowed_ext_mask: u16,
}

/// Evaluates the five necessary and sufficient fail-closed checks (matches Lean `verdictMuxAccept_iff`).
#[must_use]
pub const fn verdict_mux_accept(v: VerdictState) -> bool {
    (v.mk_mask & MK_RESV_MASK) == 0
        && (v.invoked_ext_mask & EXT_RESV_MASK) == 0
        && (v.mk_mask & CORE_BIT) == CORE_BIT
        && (v.mk_mask & v.required_mk_mask) == v.required_mk_mask
        && (v.invoked_ext_mask & !v.allowed_ext_mask) == 0
}

/// Computes fail-closed infimum aggregation over `Trust < Dst < Proven` (anti-laundering).
#[must_use]
pub const fn aggregate_evidence(levels: &[EvidenceLevel]) -> EvidenceLevel {
    let Some((&first, mut rest)) = levels.split_first() else {
        return EvidenceLevel::Trust;
    };
    let mut acc = first;
    while let Some((&next, tail)) = rest.split_first() {
        if next.as_u8() < acc.as_u8() {
            acc = next;
        }
        rest = tail;
    }
    acc
}

/// Four-gate TCB pipeline identifier (`Gate1..Gate4`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum GateId {
    Gate1Gfc3 = 0,
    Gate2SrcMem = 1,
    Gate3MachSec = 2,
    Gate4Domain = 3,
}

impl GateId {
    /// Canonical ordered array of all four verification gates.
    pub const ALL: [Self; 4] = [
        Self::Gate1Gfc3,
        Self::Gate2SrcMem,
        Self::Gate3MachSec,
        Self::Gate4Domain,
    ];

    /// Returns the single-bit mask (`0x01..=0x08`) for this gate.
    #[must_use]
    pub const fn bit(self) -> u8 {
        1u8 << (self as u8)
    }

    /// Returns the static domain-separation tag for this gate.
    #[must_use]
    pub const fn domain_tag(self) -> &'static [u8] {
        match self {
            Self::Gate1Gfc3 => b"GATE1-GFC3-V1",
            Self::Gate2SrcMem => b"GATE2-SRC-MEM",
            Self::Gate3MachSec => b"GATE3-MACH-SEC",
            Self::Gate4Domain => b"GATE4-DOMAIN",
        }
    }
}

/// Per-gate verification outcome (`Proven`, `Refuted`, or `Malformed`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum GateVerdict {
    Proven = 1,
    Refuted = 2,
    Malformed = 3,
}

impl GateVerdict {
    /// Returns the wire-stable numeric code (`1..=3`) for this gate verdict.
    #[must_use]
    pub const fn code(self) -> u8 {
        self as u8
    }
}

/// Top-level fail-closed decision emitted by [`VerdictMux::finalize`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum OverallVerdict {
    Accepted,
    Rejected,
}

/// Signed per-gate verification receipt submitted to [`VerdictMux`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct GateReport {
    pub gate: GateId,
    pub domain_tag: &'static [u8],
    pub verdict: GateVerdict,
    pub evidence: EvidenceLevel,
    pub witness_digest: [u8; 32],
    pub mk_mask: u16,
    pub invoked_ext_mask: u16,
}

/// Canonical domain-separated SHA-256 attestation produced by [`VerdictMux::finalize`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct MuxAttestation {
    pub overall: OverallVerdict,
    pub evidence: EvidenceLevel,
    pub gate_mask: u8,
    pub mk_mask: u16,
    pub invoked_ext_mask: u16,
    pub verified_count: u8,
    pub attestation_sha256: [u8; 32],
}

/// Fail-closed 4-Gate Verdict Multiplexer (`#![no_std]`, zero-alloc).
#[derive(Copy, Clone, Debug)]
pub struct VerdictMux {
    required_gates: u8,
    required_mk_mask: u16,
    allowed_ext_mask: u16,
    bound_artifact_sha256: Option<[u8; 32]>,
    reports: [Option<GateReport>; MAX_REPORTS],
    count: usize,
    overflow: bool,
    binding_conflict: bool,
}

impl VerdictMux {
    /// Creates an unbound multiplexer enforcing `required_gates`, `required_mk_mask`, and `allowed_ext_mask`.
    pub const fn new(required_gates: u8, required_mk_mask: u16, allowed_ext_mask: u16) -> Self {
        Self {
            required_gates,
            required_mk_mask,
            allowed_ext_mask,
            bound_artifact_sha256: None,
            reports: [None; MAX_REPORTS],
            count: 0,
            overflow: false,
            binding_conflict: false,
        }
    }

    /// Creates a strict multiplexer requiring all four gates (`ALL_GATES_MASK`).
    pub const fn strict_all_gates(required_mk_mask: u16, allowed_ext_mask: u16) -> Self {
        Self::new(ALL_GATES_MASK, required_mk_mask, allowed_ext_mask)
    }

    /// Creates a multiplexer bound to a single non-zero `artifact_sha256` across all gates.
    ///
    /// An all-zero `artifact_sha256` poisons the multiplexer fail-closed.
    pub const fn with_artifact_binding(
        required_gates: u8,
        required_mk_mask: u16,
        allowed_ext_mask: u16,
        artifact_sha256: [u8; 32],
    ) -> Self {
        Self {
            required_gates,
            required_mk_mask,
            allowed_ext_mask,
            bound_artifact_sha256: Some(artifact_sha256),
            reports: [None; MAX_REPORTS],
            count: 0,
            overflow: false,
            binding_conflict: is_zero_digest(&artifact_sha256),
        }
    }

    /// Creates a strict 4-gate multiplexer bound to `artifact_sha256`.
    pub const fn strict_all_gates_for_artifact(
        required_mk_mask: u16,
        allowed_ext_mask: u16,
        artifact_sha256: [u8; 32],
    ) -> Self {
        Self::with_artifact_binding(
            ALL_GATES_MASK,
            required_mk_mask,
            allowed_ext_mask,
            artifact_sha256,
        )
    }

    /// Returns the cross-gate bound artifact SHA-256 digest, if configured.
    #[must_use]
    pub const fn bound_artifact_sha256(&self) -> Option<[u8; 32]> {
        self.bound_artifact_sha256
    }

    /// Records a gate report. Rejects empty `domain_tag`, all-zero `witness_digest`,
    /// or unbound recording into an artifact-bound multiplexer.
    pub fn record(&mut self, report: GateReport) -> bool {
        if self.bound_artifact_sha256.is_some()
            || report.domain_tag.is_empty()
            || is_zero_digest(&report.witness_digest)
        {
            self.binding_conflict = true;
            return false;
        }
        let Some(slot) = self.reports.get_mut(self.count) else {
            self.overflow = true;
            return false;
        };
        *slot = Some(report);
        self.count += 1;
        true
    }

    /// Records a gate report bound to `artifact_sha256`, enforcing cross-gate hash
    /// consistency and rejecting all-zero/empty hash bindings or mixed bound/unbound states.
    pub fn record_bound(&mut self, report: GateReport, artifact_sha256: [u8; 32]) -> bool {
        if is_zero_digest(&artifact_sha256)
            || report.domain_tag.is_empty()
            || is_zero_digest(&report.witness_digest)
        {
            self.binding_conflict = true;
            return false;
        }
        match self.bound_artifact_sha256 {
            Some(expected) => {
                if !digests_equal(&expected, &artifact_sha256) {
                    self.binding_conflict = true;
                    return false;
                }
            }
            None => {
                if self.count > 0 {
                    self.binding_conflict = true;
                    return false;
                }
                self.bound_artifact_sha256 = Some(artifact_sha256);
            }
        }
        let Some(slot) = self.reports.get_mut(self.count) else {
            self.overflow = true;
            return false;
        };
        *slot = Some(report);
        self.count += 1;
        true
    }

    /// Sorts recorded reports canonically, verifies all fail-closed invariants, and emits a [`MuxAttestation`].
    pub fn finalize(&self) -> MuxAttestation {
        let n = self.count.min(MAX_REPORTS);
        let mut reps = self.reports;
        let k = |r: Option<GateReport>| {
            r.map(|r| {
                (
                    r.gate as u8,
                    r.domain_tag,
                    r.verdict.code(),
                    r.witness_digest,
                )
            })
        };
        for i in 1..n {
            let mut j = i;
            while j > 0 {
                let prev = reps.get(j - 1).copied().flatten();
                let curr = reps.get(j).copied().flatten();
                if k(prev) > k(curr) {
                    reps.swap(j - 1, j);
                    j -= 1;
                } else {
                    break;
                }
            }
        }
        let mut h = Sha256::new();
        h.update(MUX_DOMAIN_TAG);
        h.update(&[self.required_gates]);
        h.update(&self.required_mk_mask.to_le_bytes());
        h.update(&self.allowed_ext_mask.to_le_bytes());
        if let Some(artifact) = self.bound_artifact_sha256 {
            h.update(&[1u8]);
            h.update(&artifact);
        } else {
            h.update(&[0u8]);
        }

        let (mut gate_mask, mut mk_mask, mut ext_mask) = (0u8, 0u16, 0u16);
        let mut ok = n > 0
            && !self.overflow
            && !self.binding_conflict
            && (self.required_gates & !ALL_GATES_MASK) == 0
            && (self.required_mk_mask & MK_RESV_MASK) == 0
            && (self.allowed_ext_mask & EXT_RESV_MASK) == 0;
        if let Some(artifact) = self.bound_artifact_sha256 {
            ok &= !is_zero_digest(&artifact);
        }

        let mut levels = [EvidenceLevel::Trust; MAX_REPORTS];
        let mut prev_key: Option<(GateId, &[u8])> = None;
        for (pos, &slot) in reps.iter().take(n).enumerate() {
            let Some(r) = slot else {
                ok = false;
                continue;
            };
            if r.domain_tag.is_empty() || is_zero_digest(&r.witness_digest) {
                ok = false;
            }
            if let Some((pg, pt)) = prev_key
                && pg == r.gate
                && pt == r.domain_tag
            {
                ok = false;
            }
            prev_key = Some((r.gate, r.domain_tag));

            h.update(&(r.domain_tag.len() as u32).to_le_bytes());
            h.update(r.domain_tag);
            h.update(&[r.verdict.code()]);
            h.update(&r.witness_digest);
            gate_mask |= r.gate.bit();
            mk_mask |= r.mk_mask;
            ext_mask |= r.invoked_ext_mask;
            if let Some(level_slot) = levels.get_mut(pos) {
                *level_slot = r.evidence;
            } else {
                ok = false;
            }
            ok &= r.verdict == GateVerdict::Proven;
        }
        let accepted = ok
            && (gate_mask & self.required_gates) == self.required_gates
            && verdict_mux_accept(VerdictState {
                mk_mask,
                invoked_ext_mask: ext_mask,
                required_mk_mask: self.required_mk_mask,
                allowed_ext_mask: self.allowed_ext_mask,
            });
        let (overall, evidence) = if accepted {
            let agg = levels
                .get(..n)
                .map_or(EvidenceLevel::Trust, aggregate_evidence);
            (OverallVerdict::Accepted, agg)
        } else {
            (OverallVerdict::Rejected, EvidenceLevel::Trust)
        };
        MuxAttestation {
            overall,
            evidence,
            gate_mask,
            mk_mask,
            invoked_ext_mask: ext_mask,
            verified_count: n as u8,
            attestation_sha256: h.finalize(),
        }
    }
}
