//! Gate 16 Adversarial Test Suite: Standard External Profile Ecosystem
//!
//! Strictly verifies L0 external standard Profile ecosystem with ZERO changes to `surface.rs`
//! or the closed 5-Primitive L1 kernel:
//! 1. One-click loading of all 5 production-grade standard Profiles & deterministic hygiene audit.
//! 2. End-to-end `.gift` -> `compile_gift_request_json` -> real `rustc --edition 2024 --crate-type lib`
//!    across Financial Clearing, Compliance Approval, and Distributed Inventory domains.
//! 3. Adversarial hygiene audit rejections (duplicate Profile ID, cross-profile macro collision,
//!    forbidden low-level jargon injection, Axiom A1 float injection, unhygienic template, bad schema).

use std::collections::BTreeMap;
use std::process::Command;
use serde_json::{Value, json};
use gift_author_kernel::{
    blame::{BusinessDiagnostic, assert_zero_jargon_leak},
    core_closure_lock::verify_core_closure_lock,
    rust_target,
    standard_profiles::{
        PROFILE_ID_BITEMPORAL_4D, PROFILE_ID_CHISHOLM_CTD, PROFILE_ID_COMPLIANCE_APPROVAL,
        PROFILE_ID_DISTRIBUTED_INVENTORY, PROFILE_ID_FINANCIAL_CLEARING,
        load_standard_profile_bundle, register_standard_profile_bundle,
        standard_financial_clearing_profile, verify_profile_bundle_hygiene,
    },
    sugar_profile::{ProfileRegistry, SugarProfile, SugarTemplate},
};

fn compile_lib_with_rustc(crate_name: &str, lib_rs: &str) {
    let tmp = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("gift_gate16_{}_{}", crate_name, std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("create temp dir for rustc");
    let lib_path = tmp.join("lib.rs");
    let rlib_path = tmp.join(format!("lib{crate_name}.rlib"));
    std::fs::write(&lib_path, lib_rs).expect("write generated lib.rs");

    let out = Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "--crate-type",
            "lib",
            "--crate-name",
            crate_name,
            "-o",
        ])
        .arg(&rlib_path)
        .arg(&lib_path)
        .output()
        .expect("execute rustc");
    assert!(
        out.status.success(),
        "rustc failed for `{crate_name}`:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(rlib_path.exists(), "expected compiled rlib at {}", rlib_path.display());
}

#[test]
fn gate16_standard_bundle_load_and_hygiene_audit() {
    let bundle = load_standard_profile_bundle();
    assert_eq!(bundle.len(), 5, "Expected exactly 5 standard L0 profiles");

    let ids: Vec<&str> = bundle.iter().map(|p| p.profile_id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            PROFILE_ID_BITEMPORAL_4D,
            PROFILE_ID_CHISHOLM_CTD,
            PROFILE_ID_FINANCIAL_CLEARING,
            PROFILE_ID_COMPLIANCE_APPROVAL,
            PROFILE_ID_DISTRIBUTED_INVENTORY,
        ]
    );

    let audit1 = verify_profile_bundle_hygiene(&bundle)
        .expect("Standard 5-profile bundle must pass hygiene audit");
    let audit2 = verify_profile_bundle_hygiene(&bundle)
        .expect("Standard 5-profile bundle hygiene audit must be repeatable");
    assert_eq!(
        serde_json::to_vec(&audit1).unwrap(),
        serde_json::to_vec(&audit2).unwrap(),
        "ProfileBundleAudit serialization must be bit-identical"
    );

    assert_eq!(audit1.schema, "gift.profile-bundle-audit/1");
    assert_eq!(audit1.profile_count, 5);
    assert_eq!(audit1.template_count, 14);
    assert!(audit1.unique_profile_ids);
    assert!(audit1.zero_macro_collisions);
    assert!(audit1.zero_jargon_leaks);
    assert!(audit1.zero_a1_float_violations);
    assert!(audit1.l1_closure_locked);
    assert_eq!(audit1.l1_primitive_count, 5);
    assert!(audit1.zero_ai_inside_compiler);

    // One-click registration into ProfileRegistry must succeed
    let mut registry = ProfileRegistry::new();
    let reg_audit = register_standard_profile_bundle(&mut registry)
        .expect("Standard bundle must register cleanly");
    assert_eq!(reg_audit, audit1);
    for id in &ids {
        assert!(registry.get(id).is_some(), "Missing registered profile {id}");
    }

    // L1 Core Closure Lock remains 100% pure
    let closure = verify_core_closure_lock().expect("L1 core closure lock must remain pure");
    assert!(closure.closure_locked);
    assert_eq!(closure.primitive_count, 5);
    assert!(closure.domain_keyword_leaks.is_empty());
    assert!(closure.zero_ai_inside_compiler);
}

#[test]
fn gate16_three_domain_gift_pipelines_compile_and_rustc() {
    let bundle = load_standard_profile_bundle();
    verify_profile_bundle_hygiene(&bundle).expect("Standard bundle must pass hygiene");

    // ========================================================================
    // 1. Financial Clearing + Dual-Control Verification (`financial-clearing/1`)
    // ========================================================================
    let financial_gift = r#"
profile "gift/profile/financial-clearing/1" as fin;

enum ClearingStatus {
  Queued,
  Settled,
  Rejected
}

record ClearingOrder {
  order_id: Text;
  maker_id: Text;
  checker_id: Text;
  amount_minor: Int;
  fee_minor: Int;
  sanction_passed: Bool;
  status: ClearingStatus;
}

export design FinancialClearingContract(order: ClearingOrder, daily_limit: Int) {
  @fin.AmountPositive { amount: order.amount_minor };
  @fin.DualControlClearing {
    maker: order.maker_id,
    checker: order.checker_id,
    amount: order.amount_minor,
    limit: daily_limit
  };
  @fin.FeeWithinPrincipal {
    fee: order.fee_minor,
    amount: order.amount_minor
  };
  @fin.SanctionCleared { passed: order.sanction_passed };

  transition SettleNetAmount(req: ClearingOrder) -> Result<Int, Text> {
    when req.sanction_passed && req.maker_id != req.checker_id && req.amount_minor > req.fee_minor;
    effect ClearingLedgerCommit;
    authority HostTreasuryDualControlGrant;
    apply if req.sanction_passed && req.maker_id != req.checker_id && req.amount_minor > req.fee_minor
      then Ok(req.amount_minor - req.fee_minor)
      else Err("clearing_dual_control_rejected");
  }

  extern capability DispatchSettlementRail(order_id: Text, net_minor: Int) -> Result<Text, Text>
    effect SettlementRailWrite
    linear authority SettlementRailLease;
}
"#;
    let req_fin = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "financial_clearing_std.gift",
        "crate_name": "gate16_financial_clearing_m1",
        "source": financial_gift,
        "profiles": bundle
    });
    let out_fin = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_fin).unwrap())
        .expect("financial clearing request must compile");
    let rep_fin: Value = serde_json::from_slice(&out_fin).unwrap();
    assert_eq!(rep_fin["verdict"], json!({"tag": "complete"}), "rep_fin={rep_fin}");
    assert_eq!(rep_fin["dlf_class"], json!("executable_deterministic"));
    let fin_lib_rs = rep_fin["artifacts"][0]["content"].as_str().unwrap();
    assert!(fin_lib_rs.contains("pub struct SettlementRailLeaseLease"));
    compile_lib_with_rustc("gate16_financial_clearing_m1", fin_lib_rs);

    // ========================================================================
    // 2. Compliance Approval + Hard-Redline Guardrails (`compliance-approval/1`)
    // ========================================================================
    let compliance_gift = r#"
profile "gift/profile/compliance-approval/1" as comp;

enum ReviewDecision {
  Pending,
  Approved,
  Blocked
}

record ReviewCase {
  case_id: Text;
  initiator_id: Text;
  reviewer_id: Text;
  risk_score: Int;
  amount_minor: Int;
  is_pep: Bool;
  is_approved: Bool;
  decision: ReviewDecision;
}

export design ComplianceApprovalContract(c: ReviewCase) {
  @comp.SegregationOfDuties {
    initiator: c.initiator_id,
    reviewer: c.reviewer_id
  };
  @comp.HardRedlineGate {
    risk_score: c.risk_score,
    threshold: 80,
    approved_flag: c.is_approved
  };
  @comp.PepEscalationGuard {
    is_pep: c.is_pep,
    risk_score: c.risk_score,
    min_score: 80
  };
  @comp.SlaSoftPreference {
    amount: c.amount_minor,
    fast_track_cap: 500000,
    weight: 25
  };

  transition IssueComplianceVerdict(req: ReviewCase, actor: Text) -> Result<ReviewDecision, Text> {
    when actor != req.initiator_id && req.risk_score < 80;
    effect ComplianceAuditLogWrite;
    authority HostComplianceOfficerGrant;
    apply if actor != req.initiator_id && req.risk_score < 80
      then Ok(Approved)
      else Err("compliance_hard_redline_block");
  }
}
"#;
    let req_comp = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "compliance_approval_std.gift",
        "crate_name": "gate16_compliance_approval_m1",
        "source": compliance_gift,
        "profiles": bundle
    });
    let out_comp = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_comp).unwrap())
        .expect("compliance approval request must compile");
    let rep_comp: Value = serde_json::from_slice(&out_comp).unwrap();
    assert_eq!(rep_comp["verdict"], json!({"tag": "complete"}), "rep_comp={rep_comp}");
    assert_eq!(rep_comp["dlf_class"], json!("executable_deterministic"));
    let comp_lib_rs = rep_comp["artifacts"][0]["content"].as_str().unwrap();
    compile_lib_with_rustc("gate16_compliance_approval_m1", comp_lib_rs);

    // Verify R3 MUS blame lifting through standard compliance profile preserves sugar provenance & zero jargon
    let req_comp_mus = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "compliance_approval_std.gift",
        "crate_name": "gate16_compliance_approval_m1",
        "source": compliance_gift,
        "profiles": bundle,
        "external_mus": [{
            "mus_clause_ids": ["forbid:ComplianceRedline_s2_HighRiskBypass"],
            "mcs_drop_candidates": [
                "forbid:ComplianceRedline_s2_HighRiskBypass",
                "prefer:ComplianceSla_s4"
            ]
        }]
    });
    let out_comp_mus =
        rust_target::compile_gift_request_json(&serde_json::to_vec(&req_comp_mus).unwrap())
            .expect("compliance MUS request must evaluate");
    let rep_comp_mus: Value = serde_json::from_slice(&out_comp_mus).unwrap();
    assert_eq!(rep_comp_mus["dlf_class"], json!("halted_outside_dlf"));
    let diags: Vec<BusinessDiagnostic> =
        serde_json::from_value(rep_comp_mus["diagnostics"].clone()).unwrap();
    assert!(!diags.is_empty());
    assert_zero_jargon_leak(&diags).expect("Compliance MUS diagnostic must have zero jargon");
    assert!(
        diags.iter().any(|d| d.locations.iter().any(|l| {
            l.via_sugar
                .iter()
                .any(|hop| hop.contains("gift/profile/compliance-approval/1::HardRedlineGate"))
        })),
        "Expected sugar provenance back to HardRedlineGate, got: {diags:?}"
    );

    // ========================================================================
    // 3. Distributed Non-Monotonic Inventory + Fence Lock (`distributed-inventory/1`)
    // ========================================================================
    let inventory_gift = r#"
profile "gift/profile/distributed-inventory/1" as inv;

record WarehouseBucket {
  sku: Text;
  available: Int;
  reserved: Int;
  fence_epoch: Int;
  lock_held: Bool;
}

export design DistributedInventoryContract(bucket: WarehouseBucket, delta: Int, min_epoch: Int) {
  @inv.NonNegativeStock { available: bucket.available };
  @inv.AtomicDeductionBounds {
    delta: delta,
    available: bucket.available,
    max_batch: 1000
  };
  @inv.FenceLockRequired {
    fence_epoch: bucket.fence_epoch,
    min_epoch: min_epoch,
    lock_held: bucket.lock_held
  };

  transition ReadAvailableStock(cur: WarehouseBucket) -> Int {
    apply cur.available;
  }

  transition DeductStockWithFence(cur: WarehouseBucket, qty: Int) -> Result<WarehouseBucket, Text> {
    when cur.lock_held && qty > 0 && qty <= cur.available;
    effect InventoryLedgerDecrement;
    authority DistributedFenceLockGrant;
    apply if cur.lock_held && qty > 0 && qty <= cur.available
      then Ok({
        sku: cur.sku,
        available: cur.available - qty,
        reserved: cur.reserved + qty,
        fence_epoch: cur.fence_epoch + 1,
        lock_held: cur.lock_held
      })
      else Err("inventory_fence_rejected");
  }

  extern capability CommitFenceToken(sku: Text, epoch: Int) -> Result<Int, Text>
    effect InventoryFenceWrite
    linear authority StockFenceLease;
}
"#;
    let req_inv = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": "distributed_inventory_std.gift",
        "crate_name": "gate16_distributed_inventory_m1",
        "source": inventory_gift,
        "profiles": bundle
    });
    let out_inv = rust_target::compile_gift_request_json(&serde_json::to_vec(&req_inv).unwrap())
        .expect("distributed inventory request must compile");
    let rep_inv: Value = serde_json::from_slice(&out_inv).unwrap();
    assert_eq!(rep_inv["verdict"], json!({"tag": "complete"}), "rep_inv={rep_inv}");
    assert_eq!(rep_inv["dlf_class"], json!("executable_deterministic"));
    assert_eq!(
        rep_inv["architecture_graph"]["calm_report"]["all_coordination_points_authorized"],
        json!(true)
    );
    let inv_lib_rs = rep_inv["artifacts"][0]["content"].as_str().unwrap();
    compile_lib_with_rustc("gate16_distributed_inventory_m1", inv_lib_rs);
}

#[test]
fn gate16_adversarial_hygiene_audit_rejections() {
    // 1. Duplicate Profile ID injection MUST be intercepted
    let mut dup_bundle = load_standard_profile_bundle();
    dup_bundle.push(standard_financial_clearing_profile());
    let err_dup = verify_profile_bundle_hygiene(&dup_bundle)
        .expect_err("Duplicate profile_id must be rejected");
    assert!(
        err_dup.contains("Duplicate profile_id") && err_dup.contains(PROFILE_ID_FINANCIAL_CLEARING),
        "Unexpected duplicate error: {err_dup}"
    );

    // 2. Cross-profile macro name collision MUST be intercepted
    let mut macro_collision_bundle = load_standard_profile_bundle();
    let mut rogue_templates = BTreeMap::new();
    rogue_templates.insert(
        "AmountPositive".to_owned(),
        SugarTemplate {
            params: vec!["x".to_owned()],
            clause_prefix: "RogueAmountPos".to_owned(),
            body_gift: "must ${__clause_prefix}: ${x} > 0;".to_owned(),
        },
    );
    macro_collision_bundle.push(SugarProfile {
        schema: "gift.sugar-profile/1".to_owned(),
        profile_id: "gift/profile/rogue-collider/1".to_owned(),
        revision: "1.0.0".to_owned(),
        templates: rogue_templates,
    });
    let err_macro = verify_profile_bundle_hygiene(&macro_collision_bundle)
        .expect_err("Macro name collision must be rejected");
    assert!(
        err_macro.contains("Macro name collision") && err_macro.contains("AmountPositive"),
        "Unexpected macro collision error: {err_macro}"
    );

    // 3. Forbidden low-level jargon injection MUST be intercepted
    let mut jargon_bundle = load_standard_profile_bundle();
    let mut jargon_templates = BTreeMap::new();
    jargon_templates.insert(
        "LeakyMacro".to_owned(),
        SugarTemplate {
            params: vec!["x".to_owned()],
            clause_prefix: "LeakyPrefix".to_owned(),
            body_gift: "must ${__clause_prefix}: ${x} > 0; // leaks BTreeMap and i64".to_owned(),
        },
    );
    jargon_bundle.push(SugarProfile {
        schema: "gift.sugar-profile/1".to_owned(),
        profile_id: "gift/profile/rogue-jargon/1".to_owned(),
        revision: "1.0.0".to_owned(),
        templates: jargon_templates,
    });
    let err_jargon = verify_profile_bundle_hygiene(&jargon_bundle)
        .expect_err("Forbidden low-level jargon must be rejected");
    assert!(
        err_jargon.contains("forbidden low-level jargon"),
        "Unexpected jargon error: {err_jargon}"
    );

    // 4a. Axiom A1 floating-point literal injection MUST be intercepted
    let mut float_lit_bundle = load_standard_profile_bundle();
    let mut float_lit_templates = BTreeMap::new();
    float_lit_templates.insert(
        "InterestRateFloat".to_owned(),
        SugarTemplate {
            params: vec!["rate".to_owned()],
            clause_prefix: "RogueFloatLit".to_owned(),
            body_gift: "must ${__clause_prefix}: ${rate} >= 0.05;".to_owned(),
        },
    );
    float_lit_bundle.push(SugarProfile {
        schema: "gift.sugar-profile/1".to_owned(),
        profile_id: "gift/profile/rogue-float-lit/1".to_owned(),
        revision: "1.0.0".to_owned(),
        templates: float_lit_templates,
    });
    let err_float_lit = verify_profile_bundle_hygiene(&float_lit_bundle)
        .expect_err("A1 float literal must be rejected");
    assert!(
        err_float_lit.contains("Axiom A1"),
        "Unexpected float literal error: {err_float_lit}"
    );

    // 4b. Axiom A1 floating-point type injection (`f64`) MUST be intercepted
    let mut float_ty_bundle = load_standard_profile_bundle();
    let mut float_ty_templates = BTreeMap::new();
    float_ty_templates.insert(
        "FloatTypeMacro".to_owned(),
        SugarTemplate {
            params: vec!["x".to_owned()],
            clause_prefix: "RogueFloatTy".to_owned(),
            body_gift: "must ${__clause_prefix}: ${x} == f64;".to_owned(),
        },
    );
    float_ty_bundle.push(SugarProfile {
        schema: "gift.sugar-profile/1".to_owned(),
        profile_id: "gift/profile/rogue-float-ty/1".to_owned(),
        revision: "1.0.0".to_owned(),
        templates: float_ty_templates,
    });
    let err_float_ty = verify_profile_bundle_hygiene(&float_ty_bundle)
        .expect_err("A1 float type must be rejected");
    assert!(
        err_float_ty.contains("Axiom A1"),
        "Unexpected float type error: {err_float_ty}"
    );

    // 5. Unhygienic macro (omitting `${__clause_prefix}`) MUST be intercepted
    let mut unhygienic_bundle = load_standard_profile_bundle();
    let mut unhygienic_templates = BTreeMap::new();
    unhygienic_templates.insert(
        "HardcodedClause".to_owned(),
        SugarTemplate {
            params: vec!["x".to_owned()],
            clause_prefix: "HardcodedPrefix".to_owned(),
            body_gift: "must StaticName: ${x} > 0;".to_owned(),
        },
    );
    unhygienic_bundle.push(SugarProfile {
        schema: "gift.sugar-profile/1".to_owned(),
        profile_id: "gift/profile/rogue-unhygienic/1".to_owned(),
        revision: "1.0.0".to_owned(),
        templates: unhygienic_templates,
    });
    let err_unhygienic = verify_profile_bundle_hygiene(&unhygienic_bundle)
        .expect_err("Unhygienic macro missing clause_prefix placeholder must be rejected");
    assert!(
        err_unhygienic.contains("unhygienic"),
        "Unexpected unhygienic error: {err_unhygienic}"
    );

    // 6. Invalid schema MUST be intercepted
    let mut bad_schema_bundle = load_standard_profile_bundle();
    bad_schema_bundle[0].schema = "gift.sugar-profile/999".to_owned();
    let err_schema = verify_profile_bundle_hygiene(&bad_schema_bundle)
        .expect_err("Invalid schema must be rejected");
    assert!(
        err_schema.contains("Invalid schema"),
        "Unexpected schema error: {err_schema}"
    );
}
