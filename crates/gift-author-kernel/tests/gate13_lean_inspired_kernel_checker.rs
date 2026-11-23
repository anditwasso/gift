//! Gate 13: Lean 4 First-Principles Independent Kernel Checker (de Bruijn Criterion)
//! & Non-Vacuity Witness Adversarial Suite.

use std::collections::BTreeMap;
use serde_json::{Value, json};

use gift_author_kernel::{
    core_closure_lock,
    kernel_checker::{
        KERNEL_CHECK_ERROR_SCHEMA, KERNEL_CHECK_VERDICT_SCHEMA, NON_VACUITY_REPORT_SCHEMA,
        VacuityFindingKind, check_non_vacuity, verify_compile_report_independently,
    },
    rust_target,
    sugar_profile::ProfileRegistry,
    surface::{DlfClass, parse_and_desugar},
};

const VALID_EXECUTABLE_GIFT: &str = r#"
record PayoutSpec {
  amount_cents: Int;
  fee_cents: Int;
}

export design TreasuryKernel(spec: PayoutSpec) {
  must PositiveAmount: spec.amount_cents > 0;
  forbid FeeExceedsAmount: spec.fee_cents >= spec.amount_cents;

  transition SettlePayout(s: PayoutSpec) -> Int {
    when s.amount_cents > s.fee_cents;
    effect TreasuryLedgerWrite;
    authority HostTreasuryGrant;
    apply s.amount_cents - s.fee_cents;
  }

  extern capability EmitReceipt(net_cents: Int) -> Result<Int, Text>
    effect AuditLogWrite
    linear authority ReceiptOnceGrant;
}
"#;

const VALID_DECLARATIVE_GIFT: &str = r#"
enum CustodyMode {
  Active,
  Frozen
}

record CustodyAccount {
  id: Text;
  mode: CustodyMode;
}

export design CustodyContract {
  state CustodyLedger {
    account_count: Int;
  }

  transition FreezeCustody(a: CustodyAccount) -> Result<CustodyLedger, Text> {
    effect CustodyWrite;
    authority HostCustodyGrant;
  }

  extern capability SealAudit(a: CustodyAccount) -> Bool
    effect AuditSeal
    linear authority SealOnceGrant;
}
"#;

fn compile_gift(source: &str, locator: &str, crate_name: &str) -> Vec<u8> {
    let req = json!({
        "schema": "gift.m1-compile-request/1",
        "locator": locator,
        "crate_name": crate_name,
        "source": source
    });
    rust_target::compile_gift_request_json(&serde_json::to_vec(&req).unwrap())
        .expect("compile_gift_request_json must succeed")
}

#[test]
fn gate13_valid_executable_and_declarative_reports_pass_independent_checker() {
    // 1. Valid ExecutableDeterministic report
    let exec_bytes = compile_gift(VALID_EXECUTABLE_GIFT, "treasury.gift", "treasury_gate13");
    let exec_verdict = verify_compile_report_independently(&exec_bytes)
        .expect("valid executable report must pass independent kernel checker");
    assert_eq!(exec_verdict.schema, KERNEL_CHECK_VERDICT_SCHEMA);
    assert_eq!(exec_verdict.dlf_class, DlfClass::ExecutableDeterministic);
    assert!(!exec_verdict.is_halted);
    assert_eq!(exec_verdict.verified_invariants_count, 10);
    assert!(exec_verdict.artifact_count >= 1);
    assert!(exec_verdict.calm_entries_checked >= 2);
    assert!(exec_verdict.r6_budget_verified);
    assert!(exec_verdict.report_sha256.starts_with("sha256:"));

    // Bit-identical determinism check
    let exec_verdict_2 = verify_compile_report_independently(&exec_bytes).unwrap();
    assert_eq!(exec_verdict, exec_verdict_2);

    // Non-vacuity check on valid executable module
    let reg = ProfileRegistry::new();
    let ds_exec = parse_and_desugar(VALID_EXECUTABLE_GIFT, "treasury.gift", &reg, &BTreeMap::new()).unwrap();
    let nv_exec = check_non_vacuity(&ds_exec);
    assert_eq!(nv_exec.schema, NON_VACUITY_REPORT_SCHEMA);
    assert!(nv_exec.is_non_vacuous, "valid executable module must be non-vacuous: {nv_exec:?}");
    assert_eq!(nv_exec.guards_checked, 1);
    assert_eq!(nv_exec.obligations_checked, 2);
    assert!(nv_exec.findings.is_empty());

    // 2. Valid PureDeclarativeContract report
    let decl_bytes = compile_gift(VALID_DECLARATIVE_GIFT, "custody.gift", "custody_gate13");
    let decl_verdict = verify_compile_report_independently(&decl_bytes)
        .expect("valid pure-declarative report must pass independent kernel checker");
    assert_eq!(decl_verdict.dlf_class, DlfClass::PureDeclarativeContract);
    assert!(!decl_verdict.is_halted);
    assert_eq!(decl_verdict.verified_invariants_count, 10);
    assert_eq!(decl_verdict.artifact_count, 1);
    assert!(decl_verdict.r6_budget_verified);

    let ds_decl = parse_and_desugar(VALID_DECLARATIVE_GIFT, "custody.gift", &reg, &BTreeMap::new()).unwrap();
    let nv_decl = check_non_vacuity(&ds_decl);
    assert!(nv_decl.is_non_vacuous, "valid declarative module must be non-vacuous: {nv_decl:?}");
    assert!(nv_decl.findings.is_empty());

    // 3. Honest HaltedOutsideDlf report (unresolved decide hole) also passes independent consistency verification
    let halted_src = r#"
export design PendingPolicy(x: Int) {
  must Pos: x > 0;
  decide Threshold: Int options [10, 20] because "待业务确认";
}
"#;
    let halted_bytes = compile_gift(halted_src, "pending.gift", "pending_gate13");
    let halted_verdict = verify_compile_report_independently(&halted_bytes)
        .expect("honestly halted report must pass independent consistency check");
    assert_eq!(halted_verdict.dlf_class, DlfClass::HaltedOutsideDlf);
    assert!(halted_verdict.is_halted);
    assert_eq!(halted_verdict.artifact_count, 0);
}

#[test]
fn gate13_forged_non_halted_certificate_with_empty_artifacts_is_caught() {
    let exec_bytes = compile_gift(VALID_EXECUTABLE_GIFT, "treasury.gift", "treasury_gate13");
    let mut tampered: Value = serde_json::from_slice(&exec_bytes).unwrap();

    // Attack A: Certificate claims is_halted = false & verdict = complete, but artifacts array is empty!
    tampered["artifacts"] = json!([]);
    let tampered_bytes = serde_json::to_vec(&tampered).unwrap();
    let err = verify_compile_report_independently(&tampered_bytes)
        .expect_err("forged is_halted=false with empty artifacts MUST be rejected");
    assert_eq!(err.schema, KERNEL_CHECK_ERROR_SCHEMA);
    assert!(
        err.has_code("MissingArtifactsOnNonHalted"),
        "expected MissingArtifactsOnNonHalted, got: {err}"
    );

    // Attack B: Flip a genuinely halted report to is_halted = false while leaving artifacts empty
    let halted_src = r#"
export design UnresolvedHoleDesign(x: Int) {
  must Pos: x > 0;
  decide Cap: Int options [100, 200] because "unresolved";
}
"#;
    let halted_bytes = compile_gift(halted_src, "hole.gift", "hole_gate13");
    let mut forged: Value = serde_json::from_slice(&halted_bytes).unwrap();
    forged["dlf_class"] = json!("executable_deterministic");
    forged["verdict"] = json!({"tag": "complete"});
    forged["dlf_certificate"]["dlf_class"] = json!("executable_deterministic");
    forged["dlf_certificate"]["is_halted"] = json!(false);
    forged["dlf_certificate"]["is_executable"] = json!(true);
    forged["dlf_certificate"]["halt_reasons"] = json!([]);
    let forged_bytes = serde_json::to_vec(&forged).unwrap();
    let err_b = verify_compile_report_independently(&forged_bytes)
        .expect_err("forging halted report into is_halted=false MUST be rejected");
    assert!(err_b.has_code("MissingArtifactsOnNonHalted"), "got: {err_b}");
    assert!(err_b.has_code("NonHaltedWithFailedInvariants"), "got: {err_b}");

    // Attack C: Halted report leaking an artifact MUST also be rejected
    let mut leaked: Value = serde_json::from_slice(&halted_bytes).unwrap();
    leaked["artifacts"] = json!([{"path": "lib.rs", "content": "pub fn leaked() {}"}]);
    let err_c = verify_compile_report_independently(&serde_json::to_vec(&leaked).unwrap())
        .expect_err("halted report with leaked artifact MUST be rejected");
    assert!(err_c.has_code("ArtifactLeakOnHalted"), "got: {err_c}");
}

#[test]
fn gate13_forged_unauthorized_calm_escape_is_caught() {
    let exec_bytes = compile_gift(VALID_EXECUTABLE_GIFT, "treasury.gift", "treasury_gate13");
    let mut tampered: Value = serde_json::from_slice(&exec_bytes).unwrap();

    // Attack: Strip `authorities` from an effectful non-monotonic transition while
    // keeping all self-reported CALM pass flags (`authority_boundary_satisfied = true`,
    // `all_coordination_points_authorized = true`, `invariants.calm_coordination_closed = true`).
    let entries = tampered["architecture_graph"]["calm_report"]["entries"]
        .as_array_mut()
        .expect("calm entries array");
    let settle_entry = entries
        .iter_mut()
        .find(|e| e["subject_id"] == "transition:SettlePayout")
        .expect("transition:SettlePayout entry");
    settle_entry["authorities"] = json!([]);

    let tampered_bytes = serde_json::to_vec(&tampered).unwrap();
    let err = verify_compile_report_independently(&tampered_bytes)
        .expect_err("tampered unauthorized CALM escape MUST be caught by independent kernel checker");
    assert!(err.has_code("CalmAuthorityBypassDetected"), "got: {err}");
    assert!(err.has_code("CalmAuthorizationFlagTampered"), "got: {err}");
    assert!(err.has_code("CalmInvariantTampered"), "got: {err}");
    assert!(err.has_code("CalmUnprotectedSetTampered"), "got: {err}");
    assert!(err.has_code("AuthorityOrthogonalityTampered"), "got: {err}");
}

#[test]
fn gate13_r6_budget_and_partition_exclusivity_tampering_caught() {
    let exec_bytes = compile_gift(VALID_EXECUTABLE_GIFT, "treasury.gift", "treasury_gate13");

    // Attack 1: Inflate R6 ceiling above locked kernel MAX_SOURCE_BYTES
    let mut ceiling_tampered: Value = serde_json::from_slice(&exec_bytes).unwrap();
    ceiling_tampered["dlf_certificate"]["r6_budget"]["source_bytes_limit"] =
        json!(gift_author_kernel::MAX_SOURCE_BYTES + 1);
    let err_ceil = verify_compile_report_independently(&serde_json::to_vec(&ceiling_tampered).unwrap())
        .expect_err("inflated R6 ceiling MUST be rejected");
    assert!(err_ceil.has_code("R6LimitCeilingTampered"), "got: {err_ceil}");

    // Attack 2: Usage exceeds limit while r6_budget_within_limits claims true
    let mut usage_tampered: Value = serde_json::from_slice(&exec_bytes).unwrap();
    usage_tampered["dlf_certificate"]["r6_budget"]["sugar_expansions_used"] =
        json!(gift_author_kernel::sugar_profile::MAX_SUGAR_EXPANSIONS + 5);
    let err_usage = verify_compile_report_independently(&serde_json::to_vec(&usage_tampered).unwrap())
        .expect_err("R6 budget overflow claiming true MUST be rejected");
    assert!(err_usage.has_code("R6BudgetInvariantTampered"), "got: {err_usage}");

    // Attack 3: Break 3-way partition mutual exclusivity (both is_executable and is_halted true)
    let mut part_tampered: Value = serde_json::from_slice(&exec_bytes).unwrap();
    part_tampered["dlf_certificate"]["is_halted"] = json!(true);
    let err_part = verify_compile_report_independently(&serde_json::to_vec(&part_tampered).unwrap())
        .expect_err("broken 3-way partition exclusivity MUST be rejected");
    assert!(err_part.has_code("PartitionExclusivityViolation"), "got: {err_part}");
}

#[test]
fn gate13_non_vacuity_witness_catches_when_false_and_vacuity_traps() {
    let reg = ProfileRegistry::new();

    // 1. Direct `when false;` dead transition guard
    let dead_when_false = r#"
export design DeadTransitionDesign(x: Int) {
  must Pos: x > 0;
  transition NeverRuns(v: Int) -> Int {
    when false;
    apply v + 1;
  }
}
"#;
    let ds1 = parse_and_desugar(dead_when_false, "dead_when_false.gift", &reg, &BTreeMap::new()).unwrap();
    let rep1 = check_non_vacuity(&ds1);
    assert!(!rep1.is_non_vacuous, "`when false;` must fail non-vacuity check");
    assert!(
        rep1.findings
            .iter()
            .any(|f| f.kind == VacuityFindingKind::DeadTransitionGuard && f.subject == "transition:NeverRuns"),
        "expected DeadTransitionGuard for transition:NeverRuns, got: {rep1:?}"
    );

    // 2. Folded dead guards: `when !true;`, `when (v > 0) && !(v > 0);`, `when 1 == 2;`
    let dead_folded = r#"
export design FoldedDeadGuards(x: Int) {
  must Pos: x > 0;
  transition NotTrueGuard(v: Int) -> Int {
    when !true;
    apply v;
  }
  transition ContradictionGuard(v: Int) -> Int {
    when (v > 0) && !(v > 0);
    apply v;
  }
  transition ArithFalseGuard(v: Int) -> Int {
    when 1 == 2;
    apply v;
  }
}
"#;
    let ds2 = parse_and_desugar(dead_folded, "dead_folded.gift", &reg, &BTreeMap::new()).unwrap();
    let rep2 = check_non_vacuity(&ds2);
    assert!(!rep2.is_non_vacuous);
    let dead_subjects: Vec<&str> = rep2
        .findings
        .iter()
        .filter(|f| f.kind == VacuityFindingKind::DeadTransitionGuard)
        .map(|f| f.subject.as_str())
        .collect();
    assert!(dead_subjects.contains(&"transition:NotTrueGuard"), "got: {rep2:?}");
    assert!(dead_subjects.contains(&"transition:ContradictionGuard"), "got: {rep2:?}");
    assert!(dead_subjects.contains(&"transition:ArithFalseGuard"), "got: {rep2:?}");

    // 3. Contradictory premise pair (`must P` + `forbid P`) and tautological/contradictory single obligations
    let contradictory_premises = r#"
export design SelfContradictingDesign(x: Int) {
  must RequirePositive: x > 0;
  forbid ForbidPositive: x > 0;
  must VacuousTautology: true;
  must ImpossibleRule: false;
}
"#;
    let ds3 = parse_and_desugar(contradictory_premises, "contradict.gift", &reg, &BTreeMap::new()).unwrap();
    let rep3 = check_non_vacuity(&ds3);
    assert!(!rep3.is_non_vacuous);
    assert!(
        rep3.findings.iter().any(|f| f.kind == VacuityFindingKind::ContradictoryPremisePair),
        "expected ContradictoryPremisePair, got: {rep3:?}"
    );
    assert!(
        rep3.findings.iter().any(|f| f.kind == VacuityFindingKind::TautologicalObligation),
        "expected TautologicalObligation, got: {rep3:?}"
    );
    assert!(
        rep3.findings.iter().any(|f| f.kind == VacuityFindingKind::ContradictoryObligation),
        "expected ContradictoryObligation, got: {rep3:?}"
    );

    // 4. Hollow contract shell (no obligations, no transitions, no capabilities)
    let hollow_src = r#"
record PassiveData {
  id: Int;
}
export design HollowShell {}
"#;
    let ds4 = parse_and_desugar(hollow_src, "hollow.gift", &reg, &BTreeMap::new()).unwrap();
    let rep4 = check_non_vacuity(&ds4);
    assert!(!rep4.is_non_vacuous);
    assert!(
        rep4.findings.iter().any(|f| f.kind == VacuityFindingKind::HollowContractShell),
        "expected HollowContractShell, got: {rep4:?}"
    );
}

#[test]
fn gate13_kernel_checker_obeys_iron_laws_and_core_closure_lock() {
    let lock = core_closure_lock::verify_core_closure_lock()
        .expect("5-primitive core closure lock must remain intact");
    assert!(lock.closure_locked);
    assert!(lock.zero_ai_inside_compiler);
    assert_eq!(lock.primitive_count, 5);

    let checker_src = include_str!("../src/kernel_checker.rs");
    for line in checker_src.lines() {
        let code = line.split("//").next().unwrap_or("");
        assert!(!code.contains("HashMap"), "HashMap is strictly forbidden in kernel_checker.rs: {line}");
        assert!(!code.contains("HashSet"), "HashSet is strictly forbidden in kernel_checker.rs: {line}");
        assert!(!code.contains("f32"), "f32 is strictly forbidden (Axiom A1) in kernel_checker.rs: {line}");
        assert!(!code.contains("f64"), "f64 is strictly forbidden (Axiom A1) in kernel_checker.rs: {line}");
    }
}
