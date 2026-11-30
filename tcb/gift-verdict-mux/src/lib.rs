#![no_std]
#![forbid(unsafe_code)]

pub use gift_tcb_core::EvidenceLevel;
use gift_tcb_core::sha256::Sha256;

pub const MK_VALID_MASK: u16 = 0x1FFF;
pub const MK_RESV_MASK: u16 = 0xE000;
pub const EXT_VALID_MASK: u16 = 0x000F;
pub const EXT_RESV_MASK: u16 = 0xFFF0;
pub const CORE_BIT: u16 = 0x0001;
pub const ALL_GATES_MASK: u8 = 0x0F;
const MAX_REPORTS: usize = 16;
const MUX_DOMAIN_TAG: &[u8] = b"GIFT-VERDICT-MUX-V1\0";

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct VerdictState {
    pub mk_mask: u16,
    pub invoked_ext_mask: u16,
    pub required_mk_mask: u16,
    pub allowed_ext_mask: u16,
}

/// Five necessary and sufficient fail-closed checks (matches Lean `verdictMuxAccept_iff`).
#[must_use]
pub const fn verdict_mux_accept(v: VerdictState) -> bool {
    (v.mk_mask & MK_RESV_MASK) == 0
        && (v.invoked_ext_mask & EXT_RESV_MASK) == 0
        && (v.mk_mask & CORE_BIT) == CORE_BIT
        && (v.mk_mask & v.required_mk_mask) == v.required_mk_mask
        && (v.invoked_ext_mask & !v.allowed_ext_mask) == 0
}

/// Fail-closed infimum aggregation over `Trust < Dst < Proven` (anti-laundering).
#[must_use]
pub const fn aggregate_evidence(levels: &[EvidenceLevel]) -> EvidenceLevel {
    if levels.is_empty() { return EvidenceLevel::Trust; }
    let (mut acc, mut i) = (levels[0], 1);
    while i < levels.len() {
        if levels[i].as_u8() < acc.as_u8() { acc = levels[i]; }
        i += 1;
    }
    acc
}

/// Four-gate TCB pipeline identifier (`Gate1..Gate4`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum GateId { Gate1Gfc3 = 0, Gate2SrcMem = 1, Gate3MachSec = 2, Gate4Domain = 3 }

impl GateId {
    pub const ALL: [Self; 4] = [Self::Gate1Gfc3, Self::Gate2SrcMem, Self::Gate3MachSec, Self::Gate4Domain];
    #[must_use]
    pub const fn bit(self) -> u8 { 1u8 << (self as u8) }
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

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum GateVerdict { Proven = 1, Refuted = 2, Malformed = 3 }

impl GateVerdict {
    #[must_use]
    pub const fn code(self) -> u8 { self as u8 }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum OverallVerdict { Accepted, Rejected }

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
    reports: [Option<GateReport>; MAX_REPORTS],
    count: usize,
    overflow: bool,
}

impl VerdictMux {
    #[must_use]
    pub const fn new(required_gates: u8, required_mk_mask: u16, allowed_ext_mask: u16) -> Self {
        Self { required_gates, required_mk_mask, allowed_ext_mask, reports: [None; MAX_REPORTS], count: 0, overflow: false }
    }
    #[must_use]
    pub const fn strict_all_gates(required_mk_mask: u16, allowed_ext_mask: u16) -> Self {
        Self::new(ALL_GATES_MASK, required_mk_mask, allowed_ext_mask)
    }
    pub fn record(&mut self, report: GateReport) -> bool {
        if self.count >= MAX_REPORTS { self.overflow = true; return false; }
        self.reports[self.count] = Some(report);
        self.count += 1;
        true
    }
    #[must_use]
    pub fn finalize(&self) -> MuxAttestation {
        let mut order = [0usize; MAX_REPORTS];
        for (i, slot) in order.iter_mut().take(self.count).enumerate() { *slot = i; }
        for i in 1..self.count {
            let key = order[i];
            let Some(kr) = self.reports[key] else { continue };
            let mut j = i;
            while j > 0 {
                let Some(pr) = self.reports[order[j - 1]] else { break };
                if (pr.domain_tag, pr.verdict.code(), pr.witness_digest)
                    <= (kr.domain_tag, kr.verdict.code(), kr.witness_digest) { break; }
                order[j] = order[j - 1];
                j -= 1;
            }
            order[j] = key;
        }
        let mut h = Sha256::new();
        h.update(MUX_DOMAIN_TAG);
        h.update(&[self.required_gates]);
        h.update(&self.required_mk_mask.to_le_bytes());
        h.update(&self.allowed_ext_mask.to_le_bytes());
        let (mut gate_mask, mut mk_mask, mut ext_mask) = (0u8, 0u16, 0u16);
        let mut ok = self.count > 0 && !self.overflow && (self.required_gates & !ALL_GATES_MASK) == 0;
        let mut levels = [EvidenceLevel::Trust; MAX_REPORTS];
        for (pos, &idx) in order.iter().take(self.count).enumerate() {
            let Some(r) = self.reports[idx] else { ok = false; continue };
            h.update(&(r.domain_tag.len() as u32).to_le_bytes());
            h.update(r.domain_tag);
            h.update(&[r.verdict.code()]);
            h.update(&r.witness_digest);
            gate_mask |= r.gate.bit();
            mk_mask |= r.mk_mask;
            ext_mask |= r.invoked_ext_mask;
            levels[pos] = r.evidence;
            if r.verdict != GateVerdict::Proven { ok = false; }
        }
        let accepted = ok
            && (gate_mask & self.required_gates) == self.required_gates
            && verdict_mux_accept(VerdictState {
                mk_mask, invoked_ext_mask: ext_mask,
                required_mk_mask: self.required_mk_mask, allowed_ext_mask: self.allowed_ext_mask,
            });
        MuxAttestation {
            overall: if accepted { OverallVerdict::Accepted } else { OverallVerdict::Rejected },
            evidence: if accepted { aggregate_evidence(&levels[..self.count]) } else { EvidenceLevel::Trust },
            gate_mask, mk_mask, invoked_ext_mask: ext_mask,
            verified_count: self.count as u8, attestation_sha256: h.finalize(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rep(gate: GateId, verdict: GateVerdict, mk_mask: u16, d: u8) -> GateReport {
        GateReport { gate, domain_tag: gate.domain_tag(), verdict, evidence: EvidenceLevel::Proven, witness_digest: [d; 32], mk_mask, invoked_ext_mask: 0 }
    }
    #[test]
    fn four_gate_mux_and_fail_closed_invariants() {
        assert_eq!(MK_VALID_MASK | MK_RESV_MASK, 0xFFFF);
        assert!(verdict_mux_accept(VerdictState { mk_mask: 7, invoked_ext_mask: 3, required_mk_mask: 5, allowed_ext_mask: 7 }));
        assert!(!verdict_mux_accept(VerdictState { mk_mask: 0x2001, invoked_ext_mask: 0, required_mk_mask: 1, allowed_ext_mask: 0 }));
        assert_eq!(aggregate_evidence(&[EvidenceLevel::Proven, EvidenceLevel::Dst]), EvidenceLevel::Dst);
        let rs = [
            rep(GateId::Gate1Gfc3, GateVerdict::Proven, CORE_BIT, 1),
            rep(GateId::Gate2SrcMem, GateVerdict::Proven, 2, 2),
            rep(GateId::Gate3MachSec, GateVerdict::Proven, 4, 3),
            rep(GateId::Gate4Domain, GateVerdict::Proven, 8, 4),
        ];
        let (mut a, mut b) = (VerdictMux::strict_all_gates(0x0F, 0), VerdictMux::strict_all_gates(0x0F, 0));
        for r in rs { assert!(a.record(r)); }
        for r in rs.into_iter().rev() { assert!(b.record(r)); }
        let (aa, ab) = (a.finalize(), b.finalize());
        assert_eq!(aa.overall, OverallVerdict::Accepted);
        assert_eq!(aa.attestation_sha256, ab.attestation_sha256);
        let mut miss = VerdictMux::strict_all_gates(CORE_BIT, 0);
        miss.record(rs[0]);
        assert_eq!(miss.finalize().overall, OverallVerdict::Rejected);
        for bad in [GateVerdict::Refuted, GateVerdict::Malformed] {
            let mut m = VerdictMux::strict_all_gates(CORE_BIT, 0);
            for r in [rs[0], rep(GateId::Gate2SrcMem, bad, 2, 2), rs[2], rs[3]] { m.record(r); }
            assert_eq!(m.finalize().overall, OverallVerdict::Rejected);
        }
    }
}
