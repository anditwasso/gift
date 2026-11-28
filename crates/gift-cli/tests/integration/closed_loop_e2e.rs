// SPDX-License-Identifier: MPL-2.0
//! @spec(CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)
//!
//! End-to-end integration tests for the Gift v1.0 four-stage closed-loop
//! engineering workflow:
//! - Stage 1: Specification traceability matrix (`build_spec_trace_matrix`)
//! - Stage 2: Zone A (`Proven`) evidence gate (`evaluate_evidence_gate`)
//! - Stage 4 -> Stage 1 -> Stage 2: Production feedback ingestion across all
//!   five `FeedbackEventKind` variants (`ingest_feedback_event`) feeding back
//!   into traceability scanning and release gating.

use std::collections::BTreeSet;

use gift_v1_frontend::p1_closed_loop_feedback::{
    ConstraintKind, DeclKind, ERR_GATE_COVERAGE_LOW, ERR_GATE_EVIDENCE_INSUFFICIENT,
    ERR_GATE_INCIDENT_HOLE_OPEN, ERR_GATE_OPEN_DECIDE_HOLE, ERR_GATE_UNVERIFIED_COMMENT,
    ERR_LOOP_CONTRACT_DRIFT, ERR_LOOP_INCIDENT_REPLAY, ERR_LOOP_ROLLBACK_TRIGGER,
    ERR_LOOP_SHADOW_DIVERGENCE, ERR_LOOP_SLO_BREACH, EvidenceGatePolicy, EvidenceLevel,
    ExecutionZone, FeedbackEvent, FeedbackEventKind, GateDecision, build_spec_trace_matrix,
    evaluate_evidence_gate, ingest_feedback_event,
};

fn is_valid_sha256_hex(digest: &str) -> bool {
    digest.len() == 64 && digest.chars().all(|ch| matches!(ch, '0'..='9' | 'a'..='f'))
}

fn assert_no_forbidden_gift_chars(gift_src: &str, context: &str) {
    assert!(
        !gift_src.trim().is_empty(),
        "{context}: generated .gift source must not be empty"
    );
    assert!(
        gift_src.is_ascii(),
        "{context}: generated .gift source must be pure ASCII without invisible/bidi characters"
    );
    assert!(
        !gift_src.contains('\0') && !gift_src.contains('\r'),
        "{context}: generated .gift source must not contain NUL or CR characters"
    );
    assert!(
        gift_src
            .chars()
            .all(|ch| !ch.is_control() || ch == '\n' || ch == '\t'),
        "{context}: generated .gift source contains forbidden control characters"
    );
    assert!(
        !gift_src.contains(';'),
        "{context}: generated .gift source must not contain semicolons"
    );

    for (idx, line) in gift_src.lines().enumerate() {
        let code_segment = line.split("//").next().unwrap_or("");
        assert!(
            !code_segment.contains('@'),
            "{context}: line {} contains forbidden `@` attribute in code segment",
            idx + 1
        );
        assert!(
            !code_segment.contains("?."),
            "{context}: line {} contains forbidden `?.` operator in code segment",
            idx + 1
        );
    }
}

#[test]
fn stage1_spec_trace_matrix_parses_req_always_decide_and_coverage() {
    let open_source = r#"
// @req(REQ-01)
// @evidence(proven)
unit LedgerCore {
    always balance >= 0
    fn settle(amount: Int) {
        decide("REQ-01-APPROVAL: confirm fee cap")
    }
}

// @req(REQ-02)
// @evidence(proven)
unit AuditGuard {
    always audit_count >= 0
}
"#;

    let open_matrix = build_spec_trace_matrix("ledger_open.gift", open_source);
    assert_eq!(open_matrix.source_name, "ledger_open.gift");
    assert_eq!(open_matrix.coverage.total_decls, 3);
    assert_eq!(open_matrix.coverage.total_constraints, 2);
    assert_eq!(open_matrix.coverage.total_open_holes, 1);
    assert_eq!(open_matrix.coverage.total_requirements, 2);
    assert_eq!(open_matrix.coverage.covered_requirements, 1);
    assert_eq!(open_matrix.coverage.requirements_with_open_holes, 1);
    assert_eq!(open_matrix.coverage.constraint_coverage_bps, 5_000);
    assert_eq!(open_matrix.achieved_evidence, EvidenceLevel::Draft);
    assert!(is_valid_sha256_hex(&open_matrix.matrix_sha256));

    assert!(
        open_matrix
            .declarations
            .iter()
            .any(|d| d.kind == DeclKind::Unit && d.name == "LedgerCore")
    );
    assert!(
        open_matrix
            .declarations
            .iter()
            .any(|d| d.kind == DeclKind::Fn && d.name == "settle")
    );
    assert!(
        open_matrix
            .constraints
            .iter()
            .all(|c| c.kind == ConstraintKind::Always)
    );
    assert_eq!(open_matrix.holes.len(), 1);
    assert_eq!(
        open_matrix.holes[0].label,
        "REQ-01-APPROVAL: confirm fee cap"
    );
    assert!(!open_matrix.holes[0].is_incident_hole);

    let req_01 = open_matrix
        .rows
        .iter()
        .find(|row| row.requirement_id == "REQ-01")
        .expect("REQ-01 must be present in trace matrix");
    assert!(!req_01.covered);
    assert_eq!(req_01.constraint_lines.len(), 1);
    assert_eq!(req_01.open_holes.len(), 1);
    assert_eq!(req_01.evidence_level, EvidenceLevel::Draft);

    let req_02 = open_matrix
        .rows
        .iter()
        .find(|row| row.requirement_id == "REQ-02")
        .expect("REQ-02 must be present in trace matrix");
    assert!(req_02.covered);
    assert_eq!(req_02.constraint_lines.len(), 1);
    assert!(req_02.open_holes.is_empty());
    // Plain `// @evidence(proven)` comments cannot self-certify above `Draft`
    // without an independent verification digest or proof certificate binding.
    assert_eq!(req_02.evidence_level, EvidenceLevel::Draft);
    assert_eq!(open_matrix.claimed_evidence, Some(EvidenceLevel::Proven));
    assert!(open_matrix.has_unverified_evidence_comment);

    let closed_source = r#"
// @req(REQ-01)
// @evidence(proven)
unit LedgerCore {
    always balance >= 0
    fn settle(amount: Int) {
        never amount < 0
    }
}

// @req(REQ-02)
// @evidence(proven)
unit AuditGuard {
    always audit_count >= 0
}
"#;

    let closed_matrix = build_spec_trace_matrix("ledger_closed.gift", closed_source);
    assert_eq!(closed_matrix.coverage.total_requirements, 2);
    assert_eq!(closed_matrix.coverage.covered_requirements, 2);
    assert_eq!(closed_matrix.coverage.requirements_with_open_holes, 0);
    assert_eq!(closed_matrix.coverage.total_open_holes, 0);
    assert_eq!(closed_matrix.coverage.constraint_coverage_bps, 10_000);
    assert_eq!(closed_matrix.achieved_evidence, EvidenceLevel::Draft);
    assert_eq!(closed_matrix.claimed_evidence, Some(EvidenceLevel::Proven));
    assert!(closed_matrix.has_unverified_evidence_comment);
    assert!(is_valid_sha256_hex(&closed_matrix.matrix_sha256));
    assert_ne!(open_matrix.matrix_sha256, closed_matrix.matrix_sha256);
}

#[test]
fn stage2_evidence_gate_blocks_open_decide_in_zone_a_and_allows_when_closed() {
    let source_with_hole = r#"
// @req(REQ-01)
// @evidence(proven)
unit CustodyVault {
    always balance >= 0
    fn release(amount: Int) {
        decide("REQ-01-HOLE: approve release threshold")
    }
}
"#;

    let source_closed = r#"
// @req(REQ-01)
// @evidence(proven)
unit CustodyVault {
    always balance >= 0
    fn release(amount: Int) {
        never amount < 0
    }
}
"#;

    let mut zone_a_policy = EvidenceGatePolicy::for_zone(ExecutionZone::ZoneA);
    zone_a_policy
        .required_requirement_ids
        .insert("REQ-01".to_string());
    assert_eq!(zone_a_policy.min_evidence, EvidenceLevel::Proven);

    let open_matrix = build_spec_trace_matrix("custody_open.gift", source_with_hole);
    let blocked_report = evaluate_evidence_gate(&open_matrix, &zone_a_policy);
    assert!(!blocked_report.passed);
    assert_eq!(blocked_report.zone, ExecutionZone::ZoneA);
    assert_eq!(blocked_report.decision, GateDecision::RollbackRecommended);
    assert_eq!(blocked_report.achieved_evidence, EvidenceLevel::Draft);
    assert_eq!(blocked_report.required_evidence, EvidenceLevel::Proven);
    assert_eq!(blocked_report.open_hole_count, 1);
    assert!(blocked_report.rollback_advice.should_rollback);
    assert!(
        blocked_report
            .violations
            .iter()
            .any(|v| v.code == ERR_GATE_OPEN_DECIDE_HOLE)
    );
    assert!(
        blocked_report
            .violations
            .iter()
            .any(|v| v.code == ERR_GATE_EVIDENCE_INSUFFICIENT)
    );
    assert!(
        blocked_report
            .violations
            .iter()
            .any(|v| v.code == ERR_GATE_COVERAGE_LOW)
    );

    let closed_matrix = build_spec_trace_matrix("custody_closed.gift", source_closed);
    let spoof_report = evaluate_evidence_gate(&closed_matrix, &zone_a_policy);
    assert!(!spoof_report.passed);
    assert_eq!(spoof_report.achieved_evidence, EvidenceLevel::Draft);
    assert!(
        spoof_report
            .violations
            .iter()
            .any(|v| v.code == ERR_GATE_UNVERIFIED_COMMENT)
    );

    let verified_zone_a_policy = zone_a_policy.with_proof_certificate(
        "gfc1:0123456789abcdef0123456789abcdef",
        Some(EvidenceLevel::Proven),
    );
    let allowed_report = evaluate_evidence_gate(&closed_matrix, &verified_zone_a_policy);
    assert!(allowed_report.passed);
    assert_eq!(allowed_report.zone, ExecutionZone::ZoneA);
    assert_eq!(allowed_report.decision, GateDecision::Allow);
    assert_eq!(allowed_report.achieved_evidence, EvidenceLevel::Proven);
    assert_eq!(allowed_report.required_evidence, EvidenceLevel::Proven);
    assert_eq!(allowed_report.open_hole_count, 0);
    assert_eq!(allowed_report.incident_hole_count, 0);
    assert_eq!(allowed_report.coverage_bps, 10_000);
    assert!(allowed_report.violations.is_empty());
    assert!(!allowed_report.rollback_advice.should_rollback);
}

#[test]
fn stage4_to_stage1_ingest_all_five_feedback_kinds_and_close_loop() {
    let cases: [(FeedbackEvent, &str, EvidenceLevel); 5] = [
        (
            FeedbackEvent {
                event_id: "INC-2026-01".to_string(),
                kind: FeedbackEventKind::IncidentReplay,
                target_unit: "LedgerVault".to_string(),
                target_symbol: "settle_transfer".to_string(),
                trigger_field: "balance".to_string(),
                observed_value: "-50".to_string(),
                expected_predicate: "balance >= 0".to_string(),
                current_evidence: Some(EvidenceLevel::Guarded),
                requirement_id: Some("REQ-01".to_string()),
                trace_seed: Some(1001),
                summary: "negative balance\r\nafter replay".to_string(),
            },
            ERR_LOOP_INCIDENT_REPLAY,
            EvidenceLevel::Dst,
        ),
        (
            FeedbackEvent {
                event_id: "SHD-2026-02".to_string(),
                kind: FeedbackEventKind::ShadowDivergence,
                target_unit: "PricingEngine".to_string(),
                target_symbol: "quote_fee".to_string(),
                trigger_field: "fee_bps".to_string(),
                observed_value: "17".to_string(),
                expected_predicate: "fee_bps <= 10".to_string(),
                current_evidence: Some(EvidenceLevel::Dst),
                requirement_id: Some("REQ-02".to_string()),
                trace_seed: Some(1002),
                summary: "shadow output diverged from primary".to_string(),
            },
            ERR_LOOP_SHADOW_DIVERGENCE,
            EvidenceLevel::Proven,
        ),
        (
            FeedbackEvent {
                event_id: "DRF-2026-03".to_string(),
                kind: FeedbackEventKind::ContractDrift,
                target_unit: "OrderPort".to_string(),
                target_symbol: "decode_frame".to_string(),
                trigger_field: "schema_ver".to_string(),
                observed_value: "v3_unannounced".to_string(),
                expected_predicate: String::new(),
                current_evidence: Some(EvidenceLevel::Draft),
                requirement_id: Some("REQ-03".to_string()),
                trace_seed: None,
                summary: "unexpected wire schema version".to_string(),
            },
            ERR_LOOP_CONTRACT_DRIFT,
            EvidenceLevel::Dst,
        ),
        (
            FeedbackEvent {
                event_id: "SLO-2026-04".to_string(),
                kind: FeedbackEventKind::SloBreach,
                target_unit: "CheckoutApi".to_string(),
                target_symbol: "commit_order".to_string(),
                trigger_field: "p99_ms".to_string(),
                observed_value: "1450".to_string(),
                expected_predicate: "p99_ms <= 250".to_string(),
                current_evidence: None,
                requirement_id: Some("REQ-04".to_string()),
                trace_seed: Some(1004),
                summary: "p99 latency exceeded slo budget".to_string(),
            },
            ERR_LOOP_SLO_BREACH,
            EvidenceLevel::Guarded,
        ),
        (
            FeedbackEvent {
                event_id: "RBK-2026-05".to_string(),
                kind: FeedbackEventKind::RollbackTrigger,
                target_unit: "CustodyCore".to_string(),
                target_symbol: "release_funds".to_string(),
                trigger_field: "quorum_sigs".to_string(),
                observed_value: "1".to_string(),
                expected_predicate: "quorum_sigs >= 3".to_string(),
                current_evidence: Some(EvidenceLevel::Draft),
                requirement_id: Some("REQ-05".to_string()),
                trace_seed: Some(1005),
                summary: "quorum safety threshold triggered rollback".to_string(),
            },
            ERR_LOOP_ROLLBACK_TRIGGER,
            EvidenceLevel::Proven,
        ),
    ];

    let zone_a_policy = EvidenceGatePolicy::for_zone(ExecutionZone::ZoneA);
    let verified_zone_a_policy = EvidenceGatePolicy::for_zone(ExecutionZone::ZoneA)
        .with_proof_certificate(
            "gfc1:0123456789abcdef0123456789abcdef",
            Some(EvidenceLevel::Proven),
        );
    let mut seen_fingerprints: BTreeSet<String> = BTreeSet::new();

    for (event, expected_diag, expected_evidence) in &cases {
        let report = ingest_feedback_event(event)
            .expect("valid production feedback event must ingest cleanly");
        let report_repeat =
            ingest_feedback_event(event).expect("repeat ingestion must succeed deterministically");
        assert_eq!(report, report_repeat);

        assert_eq!(report.kind, event.kind);
        assert_eq!(report.diagnostic_code, *expected_diag);
        assert_eq!(report.required_evidence_level, *expected_evidence);

        // Candidate constraint patch must include both `always` and `never` clauses.
        assert!(
            report.constraint_patch_gift.contains("always "),
            "{}: constraint patch missing `always`",
            event.kind
        );
        assert!(
            report.constraint_patch_gift.contains("never "),
            "{}: constraint patch missing `never`",
            event.kind
        );

        // Approval hole must follow `decide("INCIDENT-...")` and appear in the repro `.gift`.
        assert!(
            report.approval_hole.starts_with("decide(\"INCIDENT-"),
            "{}: approval hole must start with `decide(\"INCIDENT-`",
            event.kind
        );
        assert!(
            report.regression_test_gift.contains(&report.approval_hole),
            "{}: minimal repro .gift must embed the approval hole",
            event.kind
        );
        assert!(
            report.regression_test_gift.contains("type Repro_"),
            "{}: minimal repro .gift must declare a Repro_ type",
            event.kind
        );
        assert!(
            !report.regression_test_gift.contains("unit Repro_"),
            "{}: minimal repro .gift must use P-1 `type` rather than `unit`",
            event.kind
        );
        assert!(
            report.regression_test_gift.contains("always "),
            "{}: minimal repro .gift must carry an `always` invariant",
            event.kind
        );
        assert!(
            report
                .regression_test_gift
                .contains(&format!("//~ ERROR {expected_diag}")),
            "{}: minimal repro .gift must carry the diagnostic expectation",
            event.kind
        );

        // Generated `.gift` artifacts must contain no forbidden characters and valid SHA-256.
        assert_no_forbidden_gift_chars(&report.regression_test_gift, event.kind.as_str());
        assert_no_forbidden_gift_chars(&report.constraint_patch_gift, event.kind.as_str());
        assert!(
            is_valid_sha256_hex(&report.sha256_fingerprint),
            "{}: sha256_fingerprint must be 64 lowercase hex characters",
            event.kind
        );
        assert!(
            seen_fingerprints.insert(report.sha256_fingerprint.clone()),
            "{}: sha256_fingerprint must be unique per distinct event",
            event.kind
        );

        // Stage 4 -> Stage 1: feed generated `.gift` back into `build_spec_trace_matrix`.
        let repro_name = format!("repro_{}.gift", event.kind.as_str());
        let repro_matrix = build_spec_trace_matrix(&repro_name, &report.regression_test_gift);
        assert_eq!(repro_matrix.coverage.total_requirements, 1);
        assert_eq!(repro_matrix.coverage.total_open_holes, 1);
        assert_eq!(repro_matrix.coverage.covered_requirements, 0);
        assert!(repro_matrix.coverage.total_constraints >= 1);
        assert_eq!(repro_matrix.achieved_evidence, EvidenceLevel::Draft);
        assert_eq!(repro_matrix.holes.len(), 1);
        assert!(repro_matrix.holes[0].is_incident_hole);
        assert!(is_valid_sha256_hex(&repro_matrix.matrix_sha256));

        // Stage 2: open `INCIDENT-...` hole must block Zone A release with rollback advice.
        let gate_open = evaluate_evidence_gate(&repro_matrix, &zone_a_policy);
        assert!(!gate_open.passed);
        assert_eq!(gate_open.decision, GateDecision::RollbackRecommended);
        assert_eq!(gate_open.open_hole_count, 1);
        assert_eq!(gate_open.incident_hole_count, 1);
        assert!(gate_open.rollback_advice.should_rollback);
        assert!(
            gate_open
                .violations
                .iter()
                .any(|v| v.code == ERR_GATE_OPEN_DECIDE_HOLE)
        );
        assert!(
            gate_open
                .violations
                .iter()
                .any(|v| v.code == ERR_GATE_INCIDENT_HOLE_OPEN)
        );

        // Close the `INCIDENT-...` hole and elevate evidence to `proven` with certificate binding.
        let ev_tag = format!("// @evidence({})", report.required_evidence_level.as_str());
        let closed_gift = report
            .regression_test_gift
            .replace(&report.approval_hole, "")
            .replace(&ev_tag, "// @evidence(proven)");
        let closed_matrix = build_spec_trace_matrix(&repro_name, &closed_gift);
        assert_eq!(closed_matrix.coverage.total_open_holes, 0);
        assert_eq!(closed_matrix.coverage.covered_requirements, 1);
        assert_eq!(closed_matrix.coverage.constraint_coverage_bps, 10_000);
        assert_eq!(closed_matrix.achieved_evidence, EvidenceLevel::Draft);
        assert_eq!(closed_matrix.claimed_evidence, Some(EvidenceLevel::Proven));
        assert!(closed_matrix.has_unverified_evidence_comment);

        let gate_unverified = evaluate_evidence_gate(&closed_matrix, &zone_a_policy);
        assert!(!gate_unverified.passed);
        assert_eq!(gate_unverified.achieved_evidence, EvidenceLevel::Draft);
        assert!(
            gate_unverified
                .violations
                .iter()
                .any(|v| v.code == ERR_GATE_UNVERIFIED_COMMENT)
        );

        let gate_closed = evaluate_evidence_gate(&closed_matrix, &verified_zone_a_policy);
        assert!(gate_closed.passed);
        assert_eq!(gate_closed.decision, GateDecision::Allow);
        assert_eq!(gate_closed.achieved_evidence, EvidenceLevel::Proven);
        assert_eq!(gate_closed.open_hole_count, 0);
        assert_eq!(gate_closed.incident_hole_count, 0);
        assert_eq!(gate_closed.coverage_bps, 10_000);
        assert!(gate_closed.violations.is_empty());
        assert!(!gate_closed.rollback_advice.should_rollback);
    }

    assert_eq!(seen_fingerprints.len(), 5);
}
