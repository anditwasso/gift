// SPDX-License-Identifier: MPL-2.0
use gift_verdict_mux::*;

fn sample_report(gate: GateId, mk_mask: u16, digest_byte: u8) -> GateReport {
    GateReport {
        gate,
        domain_tag: gate.domain_tag(),
        verdict: GateVerdict::Proven,
        evidence: EvidenceLevel::Proven,
        witness_digest: [digest_byte; 32],
        mk_mask,
        invoked_ext_mask: 0,
    }
}

#[test]
fn rejects_all_zero_witness_and_empty_domain_tag() {
    let mut zero_mux = VerdictMux::strict_all_gates(0x0F, 0);
    assert!(!zero_mux.record(sample_report(GateId::Gate1Gfc3, CORE_BIT, 0)));
    assert!(zero_mux.record(sample_report(GateId::Gate2SrcMem, 2, 2)));
    assert!(zero_mux.record(sample_report(GateId::Gate3MachSec, 4, 3)));
    assert!(zero_mux.record(sample_report(GateId::Gate4Domain, 8, 4)));
    assert_eq!(zero_mux.finalize().overall, OverallVerdict::Rejected);

    let mut empty_tag = VerdictMux::strict_all_gates(0x0F, 0);
    let mut r1 = sample_report(GateId::Gate1Gfc3, CORE_BIT, 1);
    r1.domain_tag = b"";
    assert!(!empty_tag.record(r1));
    assert_eq!(empty_tag.finalize().overall, OverallVerdict::Rejected);
}

#[test]
fn enforces_cross_gate_artifact_hash_consistency_and_rejects_zero_binding() {
    let art_a = [0xAA; 32];
    let art_b = [0xBB; 32];

    // All-zero artifact hash is rejected fail-closed.
    let mut zero_art = VerdictMux::strict_all_gates_for_artifact(0x0F, 0, [0u8; 32]);
    assert!(!zero_art.record_bound(sample_report(GateId::Gate1Gfc3, CORE_BIT, 1), [0u8; 32]));
    assert_eq!(zero_art.finalize().overall, OverallVerdict::Rejected);

    // Matching non-zero artifact hash across all 4 gates is accepted.
    let mut ok_mux = VerdictMux::strict_all_gates_for_artifact(0x0F, 0, art_a);
    assert!(ok_mux.record_bound(sample_report(GateId::Gate1Gfc3, CORE_BIT, 1), art_a));
    assert!(ok_mux.record_bound(sample_report(GateId::Gate2SrcMem, 2, 2), art_a));
    assert!(ok_mux.record_bound(sample_report(GateId::Gate3MachSec, 4, 3), art_a));
    assert!(ok_mux.record_bound(sample_report(GateId::Gate4Domain, 8, 4), art_a));
    assert_eq!(ok_mux.bound_artifact_sha256(), Some(art_a));
    let att = ok_mux.finalize();
    assert_eq!(att.overall, OverallVerdict::Accepted);
    assert_eq!(att.evidence, EvidenceLevel::Proven);

    // Cross-gate mix-and-match (Gate 3 on art_b) MUST be rejected.
    let mut mixed = VerdictMux::strict_all_gates_for_artifact(0x0F, 0, art_a);
    assert!(mixed.record_bound(sample_report(GateId::Gate1Gfc3, CORE_BIT, 1), art_a));
    assert!(mixed.record_bound(sample_report(GateId::Gate2SrcMem, 2, 2), art_a));
    assert!(!mixed.record_bound(sample_report(GateId::Gate3MachSec, 4, 3), art_b));
    assert!(mixed.record_bound(sample_report(GateId::Gate4Domain, 8, 4), art_a));
    assert_eq!(mixed.finalize().overall, OverallVerdict::Rejected);

    // Duplicate (gate, domain_tag) report is rejected.
    let mut dup = VerdictMux::strict_all_gates(0x0F, 0);
    assert!(dup.record(sample_report(GateId::Gate1Gfc3, CORE_BIT, 1)));
    assert!(dup.record(sample_report(GateId::Gate1Gfc3, CORE_BIT, 9)));
    assert!(dup.record(sample_report(GateId::Gate2SrcMem, 2, 2)));
    assert!(dup.record(sample_report(GateId::Gate3MachSec, 4, 3)));
    assert!(dup.record(sample_report(GateId::Gate4Domain, 8, 4)));
    assert_eq!(dup.finalize().overall, OverallVerdict::Rejected);
}

#[test]
fn gate_report_seal_verifies_valid_and_rejects_tampering() {
    let payload = [0x42u8; 32];
    let gate_bit = GateId::Gate1Gfc3.bit();
    let seal = seal_gate_report_digest(gate_bit, EvidenceLevel::Proven, &payload);

    assert!(verify_gate_report_seal(
        gate_bit,
        EvidenceLevel::Proven,
        &payload,
        &seal
    ));

    // Tampered gate_bit MUST be rejected.
    assert!(!verify_gate_report_seal(
        GateId::Gate2SrcMem.bit(),
        EvidenceLevel::Proven,
        &payload,
        &seal
    ));

    // Tampered evidence level (evidence laundering) MUST be rejected.
    assert!(!verify_gate_report_seal(
        gate_bit,
        EvidenceLevel::Trust,
        &payload,
        &seal
    ));

    // Tampered payload (single bit flip) MUST be rejected.
    let mut bad_payload = payload;
    bad_payload[0] ^= 0x01;
    assert!(!verify_gate_report_seal(
        gate_bit,
        EvidenceLevel::Proven,
        &bad_payload,
        &seal
    ));

    // Tampered seal (single bit flip) MUST be rejected.
    let mut bad_seal = seal;
    bad_seal[31] ^= 0x80;
    assert!(!verify_gate_report_seal(
        gate_bit,
        EvidenceLevel::Proven,
        &payload,
        &bad_seal
    ));

    // Invalid gate bits (0x00 or reserved bits outside ALL_GATES_MASK) and zero digests fail closed.
    assert!(!verify_gate_report_seal(
        0x00,
        EvidenceLevel::Proven,
        &payload,
        &seal
    ));
    let reserved_seal = seal_gate_report_digest(0x10, EvidenceLevel::Proven, &payload);
    assert!(!verify_gate_report_seal(
        0x10,
        EvidenceLevel::Proven,
        &payload,
        &reserved_seal
    ));
    let zero_payload = [0u8; 32];
    let zero_payload_seal = seal_gate_report_digest(gate_bit, EvidenceLevel::Proven, &zero_payload);
    assert!(!verify_gate_report_seal(
        gate_bit,
        EvidenceLevel::Proven,
        &zero_payload,
        &zero_payload_seal
    ));
    assert!(!verify_gate_report_seal(
        gate_bit,
        EvidenceLevel::Proven,
        &payload,
        &[0u8; 32]
    ));
}
