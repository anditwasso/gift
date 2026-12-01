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
pub const fn verdict_mux_accept(v: VerdictState) -> bool {
    (v.mk_mask & MK_RESV_MASK) == 0
        && (v.invoked_ext_mask & EXT_RESV_MASK) == 0
        && (v.mk_mask & CORE_BIT) == CORE_BIT
        && (v.mk_mask & v.required_mk_mask) == v.required_mk_mask
        && (v.invoked_ext_mask & !v.allowed_ext_mask) == 0
}

/// Fail-closed infimum aggregation over `Trust < Dst < Proven` (anti-laundering).
pub const fn aggregate_evidence(levels: &[EvidenceLevel]) -> EvidenceLevel {
    if levels.is_empty() {
        return EvidenceLevel::Trust;
    }
    let (mut acc, mut i) = (levels[0], 1);
    while i < levels.len() {
        if levels[i].as_u8() < acc.as_u8() {
            acc = levels[i];
        }
        i += 1;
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
    pub const ALL: [Self; 4] = [
        Self::Gate1Gfc3,
        Self::Gate2SrcMem,
        Self::Gate3MachSec,
        Self::Gate4Domain,
    ];
    pub const fn bit(self) -> u8 {
        1u8 << (self as u8)
    }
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
pub enum GateVerdict {
    Proven = 1,
    Refuted = 2,
    Malformed = 3,
}

impl GateVerdict {
    pub const fn code(self) -> u8 {
        self as u8
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum OverallVerdict {
    Accepted,
    Rejected,
}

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
    pub const fn new(required_gates: u8, required_mk_mask: u16, allowed_ext_mask: u16) -> Self {
        Self {
            required_gates,
            required_mk_mask,
            allowed_ext_mask,
            reports: [None; MAX_REPORTS],
            count: 0,
            overflow: false,
        }
    }
    pub const fn strict_all_gates(required_mk_mask: u16, allowed_ext_mask: u16) -> Self {
        Self::new(ALL_GATES_MASK, required_mk_mask, allowed_ext_mask)
    }
    pub fn record(&mut self, report: GateReport) -> bool {
        if self.count >= MAX_REPORTS {
            self.overflow = true;
            return false;
        }
        self.reports[self.count] = Some(report);
        self.count += 1;
        true
    }
    pub fn finalize(&self) -> MuxAttestation {
        let n = self.count;
        let mut reps = self.reports;
        let k =
            |r: Option<GateReport>| r.map(|r| (r.domain_tag, r.verdict.code(), r.witness_digest));
        for i in 1..n {
            let mut j = i;
            while j > 0 && k(reps[j - 1]) > k(reps[j]) {
                reps.swap(j - 1, j);
                j -= 1;
            }
        }
        let mut h = Sha256::new();
        h.update(MUX_DOMAIN_TAG);
        h.update(&[self.required_gates]);
        h.update(&self.required_mk_mask.to_le_bytes());
        h.update(&self.allowed_ext_mask.to_le_bytes());
        let (mut gate_mask, mut mk_mask, mut ext_mask) = (0u8, 0u16, 0u16);
        let mut ok = n > 0 && !self.overflow && (self.required_gates & !ALL_GATES_MASK) == 0;
        let mut levels = [EvidenceLevel::Trust; MAX_REPORTS];
        for (pos, &slot) in reps[..n].iter().enumerate() {
            let Some(r) = slot else {
                ok = false;
                continue;
            };
            h.update(&(r.domain_tag.len() as u32).to_le_bytes());
            h.update(r.domain_tag);
            h.update(&[r.verdict.code()]);
            h.update(&r.witness_digest);
            gate_mask |= r.gate.bit();
            mk_mask |= r.mk_mask;
            ext_mask |= r.invoked_ext_mask;
            levels[pos] = r.evidence;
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
            (OverallVerdict::Accepted, aggregate_evidence(&levels[..n]))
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
