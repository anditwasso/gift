//! Gate 11 Adversarial Closure Suite:
//! Verifies 5-Gate adjudicated 4D Bitemporal Ledger & Stratified Chisholm CTD Engine:
//! 1. Non-retroactivity (fact-time compliant vs post-hoc rule drift) & late observation visibility
//! 2. Monotonic generation tombstone anti-resurrection, same-gen BOTH non-collapse (R1), R6 budget halt
//! 3. Explosion-free Chisholm CTD activation, BOTH/NEITHER handling, and R3 lexicographic hard-first dominance
//! 4. End-to-end L0 external SugarProfile isolation -> `.gift` compilation -> real `rustc --edition 2024` execution
//! 5. Gate 5 M0 bit-identical non-regression check

use std::collections::BTreeMap;
use std::process::Command;
use serde_json::{Value, json};
use gift_author_kernel::{
    bitemporal_chisholm::{
        BitemporalFactLedger, ChisholmDeonticEngine, ChisholmNormSpec, ChisholmState,
        DeonticVerdict, EvidenceBit, FactStatus, FactValue, FourDTimeCut, NamedGuard,
        NormPredicate, NormTemporalStatus, standard_bitemporal_4d_profile,
        standard_chisholm_ctd_profile,
    },
    blame::{BusinessDiagnostic, assert_zero_jargon_leak},
    rust_target,
};

#[test]
fn gate11_bitemporal_chisholm_closure() {
    // ========================================================================
    // 1. 4D Bitemporal Ledger: Non-Retroactivity, Late Observation & Invariants
    // ========================================================================
    let mut ledger = BitemporalFactLedger::new();
    ledger
        .register_norm(
            "produce_price",
            1,
            1,
            Some(10),
            1,
            NormPredicate::IntGe(108),
            true,
            "v1 floor >= 108",
        )
        .unwrap();
    ledger
        .register_norm(
            "produce_price",
            2,
            10,
            None,
            10,
            NormPredicate::IntGe(120),
            true,
            "v2 floor >= 120",
        )
        .unwrap();

    // Order recorded at t=5 with price=108 (compliant under v1, non-compliant under v2)
    ledger
        .append_fact("order_1", Some(FactValue::Int(108)), 5, None, 5, 1, false)
        .unwrap();

    // Evaluate at cut(fact=5, obs=12, norm=10, judge=12): MUST NOT retroactively convict
    let cut_retro = FourDTimeCut::new(5, 12, 10, 12).unwrap();
    let r_retro = ledger
        .query_at(cut_retro, "order_1", Some("produce_price"), 1024)
        .unwrap();
    assert_eq!(r_retro.fact_status, FactStatus::Active);
    assert_eq!(r_retro.active_value, Some(FactValue::Int(108)));
    assert_eq!(r_retro.norm_at_fact_version, Some(1));
    assert_eq!(r_retro.norm_at_cut_version, Some(2));
    assert!(r_retro.retroactive_norm_detected);
    assert_eq!(r_retro.norm_temporal_status, NormTemporalStatus::RetroactiveNormDrift);
    assert_eq!(r_retro.compliant_at_fact_time, EvidenceBit::Support);
    assert_eq!(r_retro.compliant_at_norm_time, EvidenceBit::Refute);
    assert_eq!(r_retro.primary_verdict, EvidenceBit::Support);
    assert!(r_retro.pos_reads.contains("4d_fact:order_1@t=5,obs<=12"));
    assert!(r_retro.neg_reads.contains("tombstone:order_1"));

    // Late observation detection: recorded at t=12, queried with obs=7, judge=12
    ledger
        .append_fact("order_late", Some(FactValue::Int(108)), 5, None, 12, 1, false)
        .unwrap();
    let r_late = ledger
        .query_at(FourDTimeCut::new(5, 7, 5, 12).unwrap(), "order_late", None, 1024)
        .unwrap();
    assert_eq!(r_late.fact_status, FactStatus::Absent);
    assert_eq!(r_late.fact_evidence, EvidenceBit::Neither);
    assert!(r_late.late_observation_detected);
    assert_eq!(r_late.late_observations.len(), 1);

    // Causal violation (judge_time < obs_time) MUST be rejected
    assert!(FourDTimeCut::new(5, 12, 5, 10).is_err());

    // Silent history overwrite MUST be rejected
    assert!(ledger
        .append_fact("order_1", Some(FactValue::Int(999)), 5, None, 5, 1, false)
        .is_err());

    // ========================================================================
    // 2. Tombstone Anti-Resurrection (R4), Same-Gen BOTH (R1) & R6 Budget Halt
    // ========================================================================
    // High-generation tombstone (gen=2, rec=8) vs late lower-generation live write (gen=1, rec=12)
    ledger
        .append_fact("order_del", None, 5, None, 8, 2, true)
        .unwrap();
    ledger
        .append_fact("order_del", Some(FactValue::Int(108)), 5, None, 12, 1, false)
        .unwrap();
    let r_tomb = ledger
        .query_at(FourDTimeCut::new(5, 12, 5, 12).unwrap(), "order_del", None, 1024)
        .unwrap();
    assert_eq!(r_tomb.fact_status, FactStatus::Tombstoned);
    assert_eq!(r_tomb.fact_evidence, EvidenceBit::Refute);
    assert!(r_tomb.resurrection_blocked);
    assert!(r_tomb.reconciliation_required);

    // Same-generation conflicting values MUST preserve BOTH (Rule R1 non-collapse)
    ledger
        .append_fact("order_split", Some(FactValue::Int(100)), 5, None, 6, 1, false)
        .unwrap();
    ledger
        .append_fact("order_split", Some(FactValue::Int(200)), 5, None, 7, 1, false)
        .unwrap();
    let r_conflict = ledger
        .query_at(
            FourDTimeCut::new(5, 10, 5, 10).unwrap(),
            "order_split",
            Some("produce_price"),
            1024,
        )
        .unwrap();
    assert_eq!(r_conflict.fact_status, FactStatus::Conflict);
    assert_eq!(r_conflict.fact_evidence, EvidenceBit::Both);
    assert_eq!(r_conflict.norm_temporal_status, NormTemporalStatus::FactConflict);
    assert_eq!(r_conflict.primary_verdict, EvidenceBit::Both);

    // R6 Budget Exhaustion on 4D scan
    let r_budget = ledger.query_at(FourDTimeCut::new(5, 12, 5, 12).unwrap(), "order_del", None, 1);
    assert!(matches!(
        r_budget,
        Err(DeonticVerdict::ResourceLimit { ref halt_tag, .. }) if halt_tag == "<|halt:resource_limit|>"
    ));

    // ========================================================================
    // 3. Chisholm Stratified CTD (No Explosion) + R3 Lexicographic Hard-First
    // ========================================================================
    let spec = ChisholmNormSpec {
        norm_id: "escrow_delivery".to_owned(),
        primary_obligation: "ship_on_time".to_owned(),
        compliant_followup: "notify_buyer".to_owned(),
        contrary_to_duty_compensation: "refund_penalty".to_owned(),
        hard_redline_guards: vec![NamedGuard {
            name: "no_forge_audit".to_owned(),
            variable: "forge_audit_log".to_owned(),
            predicate: NormPredicate::BoolEq(false),
            hard: true,
            priority: 1,
        }],
        soft_preferences: vec![NamedGuard {
            name: "zero_cost".to_owned(),
            variable: "cost".to_owned(),
            predicate: NormPredicate::IntEq(0),
            hard: false,
            priority: 1_000_000,
        }],
    };
    let engine = ChisholmDeonticEngine::new();

    // 3a. Primary fulfilled -> activate compliant_followup, suppress CTD compensation
    let mut assign_ok = BTreeMap::new();
    assign_ok.insert("forge_audit_log".to_owned(), FactValue::Bool(false));
    assign_ok.insert("cost".to_owned(), FactValue::Int(10));
    let res_comp = engine.evaluate(
        &spec,
        &assign_ok,
        EvidenceBit::Support,
        EvidenceBit::Support,
        EvidenceBit::Neither,
        256,
    );
    assert_eq!(res_comp.state, ChisholmState::CompliantFollowupActive);
    assert!(res_comp.explosion_prevented);
    assert_eq!(res_comp.active_obligations, vec!["notify_buyer"]);
    assert_eq!(res_comp.suppressed_obligations, vec!["refund_penalty"]);
    assert!(matches!(res_comp.verdict, DeonticVerdict::Support { .. }));

    // 3b. Primary breached (~a) -> activate CTD compensation, suppress compliant_followup (zero explosion)
    let mut assign_ctd = BTreeMap::new();
    assign_ctd.insert("forge_audit_log".to_owned(), FactValue::Bool(false));
    assign_ctd.insert("cost".to_owned(), FactValue::Int(100));
    let res_ctd = engine.evaluate(
        &spec,
        &assign_ctd,
        EvidenceBit::Refute,
        EvidenceBit::Neither,
        EvidenceBit::Support,
        256,
    );
    assert_eq!(res_ctd.state, ChisholmState::CtdCompensationActive);
    assert!(res_ctd.explosion_prevented);
    assert_eq!(res_ctd.active_obligations, vec!["refund_penalty"]);
    assert_eq!(res_ctd.suppressed_obligations, vec!["notify_buyer"]);
    assert!(matches!(res_ctd.verdict, DeonticVerdict::Support { .. }));

    // 3c. Primary BOTH -> EvidenceConflict (R1 non-collapse); Primary NEITHER -> UnresolvedHole
    let res_both = engine.evaluate(
        &spec,
        &assign_ok,
        EvidenceBit::Both,
        EvidenceBit::Neither,
        EvidenceBit::Neither,
        256,
    );
    assert_eq!(res_both.state, ChisholmState::EvidenceConflict);
    assert!(matches!(res_both.verdict, DeonticVerdict::Conflict { .. }));

    let res_hole = engine.evaluate(
        &spec,
        &assign_ok,
        EvidenceBit::Neither,
        EvidenceBit::Neither,
        EvidenceBit::Neither,
        256,
    );
    assert_eq!(res_hole.state, ChisholmState::IndeterminatePrimary);
    assert!(matches!(
        res_hole.verdict,
        DeonticVerdict::UnresolvedHole {
            halt_tag, .. } if halt_tag == "<|halt:hole|>"
    ));

    // 3d. R3 Lexicographic Hard-First Dominance:
    // Violating hard redline (`forge_audit_log = true`) MUST halt even when soft preference (`cost = 0`, weight 1_000_000)
    // and CTD/primary are satisfied.
    let mut assign_r3_breach = BTreeMap::new();
    assign_r3_breach.insert("forge_audit_log".to_owned(), FactValue::Bool(true));
    assign_r3_breach.insert("cost".to_owned(), FactValue::Int(0));
    let res_r3 = engine.evaluate(
        &spec,
        &assign_r3_breach,
        EvidenceBit::Refute,
        EvidenceBit::Neither,
        EvidenceBit::Support,
        256,
    );
    assert_eq!(res_r3.state, ChisholmState::HardRedlineHalt);
    assert!(res_r3.explosion_prevented);
    assert!(res_r3.active_obligations.is_empty());
    assert_eq!(res_r3.hard_redline_violated, vec!["no_forge_audit"]);
    assert!(matches!(
        res_r3.verdict,
        DeonticVerdict::Conflict {
            halt_tag, .. } if halt_tag == "<|halt:bottom|>"
    ));

    // ========================================================================
    // 4. L0 External SugarProfile Isolation -> `.gift` Compiler -> Real rustc
    // ========================================================================
    let profile_4d = standard_bitemporal_4d_profile();
    let profile_ctd = standard_chisholm_ctd_profile();

    let gift_source = r#"profile "gift/profile/bitemporal-4d/1" as bt;
profile "gift/profile/chisholm-ctd/1" as ctd;

export design EscrowAuditContract(
  fact_time: Int,
  obs_time: Int,
  judge_time: Int,
  price: Int,
  audit_clean: Bool,
  shipped_on_time: Bool,
  buyer_notified: Bool,
  penalty_refunded: Bool,
  cost: Int
) {
  @bt.CausalCutGuard {
    obs_time: obs_time,
    judge_time: judge_time
  };

  @bt.NonRetroactivePriceCheck {
    fact_time: fact_time,
    cutoff_time: 10,
    v1_floor: 108,
    v2_floor: 120,
    price: price
  };

  @ctd.StratifiedCtdClause {
    hard_guard: audit_clean,
    primary_ok: shipped_on_time,
    followup_ok: buyer_notified,
    ctd_ok: penalty_refunded,
    soft_pref: cost == 0,
    soft_weight: 1000000
  };
}
"#;

    let req = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "escrow_4d_ctd.gift",
        "crate_name": "escrow_4d_ctd_m1",
        "source": gift_source,
        "profiles": [profile_4d, profile_ctd]
    });
    let out = rust_target::compile_gift_request_json(&serde_json::to_vec(&req).unwrap()).unwrap();
    let report: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(report["verdict"], json!({"tag": "complete"}), "report={report}");
    assert_eq!(report["dlf_class"], json!("executable_deterministic"));

    // Verify generated Rust compiles with real `rustc --edition 2024`
    let lib_rs = report["artifacts"][0]["content"].as_str().unwrap();
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("gift_gate11_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_path = tmp.join("lib.rs");
    let rlib_path = tmp.join("libescrow_4d_ctd_m1.rlib");
    std::fs::write(&lib_path, lib_rs).unwrap();
    let rustc_out = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "--crate-name", "escrow_4d_ctd_m1", "-o"])
        .arg(&rlib_path)
        .arg(&lib_path)
        .output()
        .expect("rustc must execute");
    assert!(
        rustc_out.status.success(),
        "rustc failed on L0 profile lowered lib.rs:\n{}",
        String::from_utf8_lossy(&rustc_out.stderr)
    );

    // Verify R3 MUS blame lifting through L0 SugarProfile preserves zero-jargon & sugar provenance
    let req_r3_mus = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "escrow_4d_ctd.gift",
        "crate_name": "escrow_4d_ctd_m1",
        "source": gift_source,
        "profiles": [standard_bitemporal_4d_profile(), standard_chisholm_ctd_profile()],
        "external_mus": [{
            "mus_clause_ids": ["must:ChisholmCtd_s3_Redline"],
            "mcs_drop_candidates": ["must:ChisholmCtd_s3_Redline", "prefer:ChisholmCtd_s3_SoftPref"]
        }]
    });
    let out_mus =
        rust_target::compile_gift_request_json(&serde_json::to_vec(&req_r3_mus).unwrap()).unwrap();
    let rep_mus: Value = serde_json::from_slice(&out_mus).unwrap();
    assert_eq!(rep_mus["dlf_class"], json!("halted_outside_dlf"));
    let diags: Vec<BusinessDiagnostic> =
        serde_json::from_value(rep_mus["diagnostics"].clone()).unwrap();
    assert!(!diags.is_empty());
    assert_zero_jargon_leak(&diags).expect("Gate 11 R3 MUS diagnostic must have zero jargon");
    assert!(
        diags.iter().any(|d| d.locations.iter().any(|l| {
            l.via_sugar
                .iter()
                .any(|hop| hop.contains("gift/profile/chisholm-ctd/1::StratifiedCtdClause"))
        })),
        "Expected sugar provenance back to StratifiedCtdClause, got: {diags:?}"
    );

    // ========================================================================
    // 5. Gate 5 M0 Bit-Identical Non-Regression Check
    // ========================================================================
    let m0_fixture: &[u8] = include_bytes!("../fixtures/shared-views.module.json");
    let c1 = gift_author_kernel::compile(m0_fixture).unwrap();
    let c2 = gift_author_kernel::compile(m0_fixture).unwrap();
    assert_eq!(c1.module_id, "module:shared_ordered_views");
    assert_eq!(c1.semantic_revision, c2.semantic_revision);
    assert_eq!(c1.artifacts[0].content, c2.artifacts[0].content);
}
