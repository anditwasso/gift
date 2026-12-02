#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0

use gift_verdict_mux::{
    CORE_BIT, EvidenceLevel, GateId, GateReport, GateVerdict, MK_RESV_MASK, MK_VALID_MASK,
    OverallVerdict, VerdictMux, VerdictState, aggregate_evidence, verdict_mux_accept,
};

fn rep(gate: GateId, verdict: GateVerdict, mk_mask: u16, d: u8) -> GateReport {
    GateReport {
        gate,
        domain_tag: gate.domain_tag(),
        verdict,
        evidence: EvidenceLevel::Proven,
        witness_digest: [d; 32],
        mk_mask,
        invoked_ext_mask: 0,
    }
}

#[test]
fn four_gate_mux_and_fail_closed_invariants() {
    assert_eq!(MK_VALID_MASK | MK_RESV_MASK, 0xFFFF);
    assert!(verdict_mux_accept(VerdictState {
        mk_mask: 7,
        invoked_ext_mask: 3,
        required_mk_mask: 5,
        allowed_ext_mask: 7,
    }));
    assert!(!verdict_mux_accept(VerdictState {
        mk_mask: 0x2001,
        invoked_ext_mask: 0,
        required_mk_mask: 1,
        allowed_ext_mask: 0,
    }));
    assert_eq!(
        aggregate_evidence(&[EvidenceLevel::Proven, EvidenceLevel::Dst]),
        EvidenceLevel::Dst
    );
    let rs = [
        rep(GateId::Gate1Gfc3, GateVerdict::Proven, CORE_BIT, 1),
        rep(GateId::Gate2SrcMem, GateVerdict::Proven, 2, 2),
        rep(GateId::Gate3MachSec, GateVerdict::Proven, 4, 3),
        rep(GateId::Gate4Domain, GateVerdict::Proven, 8, 4),
    ];
    let (mut a, mut b) = (
        VerdictMux::strict_all_gates(0x0F, 0),
        VerdictMux::strict_all_gates(0x0F, 0),
    );
    for r in rs {
        assert!(a.record(r));
    }
    for r in rs.into_iter().rev() {
        assert!(b.record(r));
    }
    let (aa, ab) = (a.finalize(), b.finalize());
    assert_eq!(aa.overall, OverallVerdict::Accepted);
    assert_eq!(aa.attestation_sha256, ab.attestation_sha256);
    let mut miss = VerdictMux::strict_all_gates(CORE_BIT, 0);
    miss.record(rs[0]);
    assert_eq!(miss.finalize().overall, OverallVerdict::Rejected);
    for bad in [GateVerdict::Refuted, GateVerdict::Malformed] {
        let mut m = VerdictMux::strict_all_gates(CORE_BIT, 0);
        for r in [rs[0], rep(GateId::Gate2SrcMem, bad, 2, 2), rs[2], rs[3]] {
            m.record(r);
        }
        assert_eq!(m.finalize().overall, OverallVerdict::Rejected);
    }
}
