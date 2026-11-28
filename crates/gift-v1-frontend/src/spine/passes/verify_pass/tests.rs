//! @spec(SPEC-M2)
// SPDX-License-Identifier: MPL-2.0

use super::*;

#[test]
fn p1_ledger_conservation_and_evidence_extracts_gfc1_v2_cert() {
    let src = r#"
        // Comment mentioning always keep never check by must be ignored.
        design DoubleEntryLedger {
            state alice: Int = 1000;
            state bob: Int = 0;

            always alice >= 0 && bob >= 0 by ledger_nonneg_witness;
            keep alice + bob by double_entry_conservation;
            never alice < 0 || bob < 0;

            on Transfer(amt: Int) {
                let note = "always keep never check by";
                let _ = ctx.check;
                check amt > 0;
                check alice >= amt;
                alice = alice -? amt;
                bob = bob +? amt;
            }
        }
    "#;

    let cert = verify_p1_source_spine(src)
        .expect("valid P-1 ledger conservation source must verify cleanly");
    assert_eq!(cert.always_obligations, 1);
    assert_eq!(cert.keep_obligations, 1);
    assert_eq!(cert.never_obligations, 1);
    assert_eq!(cert.check_obligations, 2);
    assert_eq!(cert.by_evidence_links, 2);
    assert!(cert.verified);
    assert_eq!(
        cert.wall2_gfc1_tag,
        "GFC1-V2-P1:always=1,keep=1,never=1,check=2,by=2"
    );
}

#[test]
fn p1_risk_control_invariants_extract_deterministically() {
    let src = r#"
        design RiskControlEngine {
            state exposure: Int = 0
            state limit: Int = 100000
            state reserve: Int = 25000

            always (
                exposure >= 0 &&
                reserve >= 0
            ) by balance_bounds
            keep limit + reserve by capital_pool_conservation
            never exposure > limit by hard_risk_cap
            never reserve < 1000

            on Allocate(delta: Int) {
                check delta > 0
                check exposure + delta <= limit
                exposure = exposure + delta
            }
        }
    "#;

    let cert1 = verify_p1_source_spine(src)
        .expect("valid P-1 risk control source must pass Stage 5 verification");
    let cert2 =
        verify_p1_source_spine(src).expect("repeated P-1 verification must be deterministic");

    assert_eq!(cert1, cert2);
    assert_eq!(cert1.always_obligations, 1);
    assert_eq!(cert1.keep_obligations, 1);
    assert_eq!(cert1.never_obligations, 2);
    assert_eq!(cert1.check_obligations, 2);
    assert_eq!(cert1.by_evidence_links, 3);
    assert!(cert1.verified);
    assert_eq!(
        cert1.wall2_gfc1_tag,
        "GFC1-V2-P1:always=1,keep=1,never=2,check=2,by=3"
    );
}

#[test]
fn p1_rejects_unclosed_and_incomplete_contract_syntax() {
    let unclosed_delim = r#"
        design BrokenLedger {
            keep (alice + bob
        }
    "#;
    let errs_delim = verify_p1_source_spine(unclosed_delim)
        .expect_err("unclosed parenthesis in `keep` clause must fail");
    assert!(!errs_delim.is_empty());

    let empty_clauses = r#"
        design EmptySpec {
            always ;
            never
        }
    "#;
    let errs_empty = verify_p1_source_spine(empty_clauses)
        .expect_err("empty `always`/`never` clauses must fail");
    assert!(errs_empty.len() >= 2);

    let dangling_op = r#"
        design DanglingRisk {
            never exposure >
        }
    "#;
    let errs_dangling = verify_p1_source_spine(dangling_op)
        .expect_err("contract clause ending with dangling operator must fail");
    assert!(
        errs_dangling
            .iter()
            .any(|e| e.contains("incomplete `never`"))
    );

    let unclosed_comment = "/* unclosed\nalways x >= 0";
    let errs_comment =
        verify_p1_source_spine(unclosed_comment).expect_err("unclosed block comment must fail");
    assert!(
        errs_comment
            .iter()
            .any(|e| e.contains("unclosed block comment"))
    );
}

#[test]
fn p1_program_ir_spine_combines_ast_invariants_and_live_wall2_cert() {
    let src = r#"
        spec conserves ledger_total(alice: Int, bob: Int, amt: Int);

        design Vault {
            state alice: Int = 1000;
            state bob: Int = 500;
            on Transfer(amt: Int) when alice >= 100 {
                alice = alice -? 100;
                bob = bob +? 100;
            }
            spec must alice >= 0;
            spec must bob >= 0;
            spec conserves alice + bob;
        }
    "#;

    let program = crate::parse(src).expect("valid Gift v1 vault must parse");
    let ir_cert = verify_p1_program_ir_spine(&program, src)
        .expect("typed Program IR Wall 2 verification must succeed");
    let src_cert = verify_p1_source_spine(src)
        .expect("verify_p1_source_spine should route through typed Program IR");

    assert_eq!(ir_cert, src_cert);
    assert_eq!(ir_cert.always_obligations, 2);
    assert_eq!(ir_cert.keep_obligations, 2);
    assert_eq!(ir_cert.never_obligations, 0);
    assert_eq!(ir_cert.check_obligations, 1);
    assert_eq!(ir_cert.by_evidence_links, 2);
    assert!(ir_cert.verified);
    assert_eq!(
        ir_cert.wall2_gfc1_tag,
        "GFC1-V2-P1:always=2,keep=2,never=0,check=1,by=2"
    );

    let leaking_src = r#"
        design LeakingVault {
            state alice: Int = 1000;
            state bob: Int = 0;
            on Leak(amt: Int) when alice >= 100 {
                alice = alice -? 100;
                bob = bob +? 95;
            }
            spec must alice >= 0;
            spec must bob >= 0;
            spec conserves alice + bob;
        }
    "#;
    let leaking_prog = crate::parse(leaking_src).expect("leaking vault must parse");
    let leak_errs = verify_p1_program_ir_spine(&leaking_prog, leaking_src)
        .expect_err("leaking design must fail typed Program IR Wall 2 verification");
    assert!(!leak_errs.is_empty());
}

fn empty_test_program() -> Program {
    Program {
        module: None,
        uses: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        specs: Vec::new(),
        effects: Vec::new(),
        designs: Vec::new(),
        functions: Vec::new(),
    }
}

#[test]
fn p1_portfolio_tier1_qf_idl_discharges_bounds_and_caches_ag_summary() {
    let src = r#"
        module risk.bounds;
        design RiskBounds {
            state exposure: Int = 100;
            state limit: Int = 1000;
            always exposure >= 0;
            always exposure <= limit;
            never exposure > limit;
        }
    "#;
    let prog = crate::parse(src).unwrap_or_else(|_| empty_test_program());
    let mut cache = AssumeGuaranteeCache::new();

    let report1 = verify_p1_program_with_portfolio(&prog, src, &mut cache)
        .expect("valid QF_IDL bounds must verify cleanly");
    assert!(report1.verified);
    assert!(!report1.cache_hit);
    assert_eq!(report1.module_name, "risk.bounds");
    assert_eq!(report1.tier1_discharged.len(), 3);
    assert!(report1.tier3_rescues.is_empty());
    assert_eq!(cache.len(), 1);
    assert_eq!(cache.misses, 1);

    // Second run on identical source hits AssumeGuaranteeCache directly.
    let report2 = verify_p1_program_with_portfolio(&prog, src, &mut cache)
        .expect("cached module verification must succeed");
    assert!(report2.verified);
    assert!(report2.cache_hit);
    assert_eq!(cache.hits, 1);
    assert_eq!(report2.ag_summary, report1.ag_summary);
}

#[test]
fn p1_portfolio_cross_module_assume_guarantee_reuses_cached_summary() {
    let mut cache = AssumeGuaranteeCache::new();

    // 1. Verify callee module `ledger.core` and populate AG cache.
    let callee_src = r#"
        module ledger.core;
        design CoreLedger {
            state vault_balance: Int = 5000;
            always vault_balance >= 0 by nonneg_vault;
            never vault_balance < 0;
        }
    "#;
    let callee_prog = crate::parse(callee_src).unwrap_or_else(|_| empty_test_program());
    let callee_report = verify_p1_program_with_portfolio(&callee_prog, callee_src, &mut cache)
        .expect("callee module must verify and cache summary");
    assert!(callee_report.verified);
    assert!(cache.entries.contains_key("ledger.core"));

    // 2. Verify caller module `settlement.router` importing `ledger.core`:
    // it reuses `ledger.core`'s proven `vault_balance >= 0` contract directly
    // without re-expanding `CoreLedger`'s internal implementation.
    let caller_src = r#"
        module settlement.router;
        use ledger.core;
        design Router {
            state pending: Int = 0;
            always vault_balance >= 0;
            always pending >= 0;
        }
    "#;
    let caller_prog = crate::parse(caller_src).unwrap_or_else(|_| empty_test_program());
    let caller_report = verify_p1_program_with_portfolio(&caller_prog, caller_src, &mut cache)
        .expect("caller module must verify using cached AG summary");
    assert!(caller_report.verified);
    assert!(!caller_report.cache_hit);
    assert!(
        caller_report
            .reused_module_summaries
            .contains(&"ledger.core".to_string())
    );
    assert!(cache.hits >= 1);
    assert_eq!(cache.len(), 2);
}

#[test]
fn p1_portfolio_tier2_z3_cvc5_race_binds_alethe_handle_and_gfc1_v2_digest() {
    let src = r#"
        module treasury.pool;
        design TreasuryPool {
            state alice: Int = 1000;
            state bob: Int = 500;
            state reserve: Int = 250;
            always alice + bob + reserve <= 2000;
            keep alice + bob by conservation_law;
        }
    "#;
    let prog = crate::parse(src).unwrap_or_else(|_| empty_test_program());
    let mut cache = AssumeGuaranteeCache::new();

    let report = verify_p1_program_with_portfolio(&prog, src, &mut cache)
        .expect("multi-variable linear obligations must pass via Tier 2 portfolio");
    assert!(report.verified);
    assert!(!report.tier2_discharged.is_empty());
    assert!(!report.alethe_handles.is_empty());
    assert!(report.tier3_rescues.is_empty());

    for handle in &report.alethe_handles {
        assert!(matches!(
            handle.winner_backend,
            SmtBackend::Z3 | SmtBackend::Cvc5
        ));
        assert!(handle.alethe_digest.starts_with("alethe:sha256:"));
        assert!(handle.gfc1_v2_cert_digest.starts_with("GFC1-V2-ALETHE:"));
    }
    assert!(
        report
            .gfc1_v2_portfolio_digest
            .starts_with("GFC1-V2-PORTFOLIO:")
    );
}

#[test]
fn p1_portfolio_tier3_marco_mus_locates_conflict_and_emits_rescue_advice() {
    // Case A: Contradictory `always`/`never` contracts with unrelated noise clause.
    let conflict_src = r#"
        module conflict.demo;
        design ConflictEngine {
            always balance >= 100;
            always unrelated_quota >= 0;
            never balance >= 50;
        }
    "#;
    let conflict_prog = crate::parse(conflict_src).unwrap_or_else(|_| empty_test_program());
    let mut cache = AssumeGuaranteeCache::new();

    let conflict_report =
        verify_p1_program_with_portfolio(&conflict_prog, conflict_src, &mut cache)
            .expect("conflict should produce structured Tier 3 MARCO MUS rescue report");
    assert!(!conflict_report.verified);
    assert!(cache.is_empty(), "unverified module must not be cached");
    assert_eq!(conflict_report.tier3_rescues.len(), 1);
    let rescue = &conflict_report.tier3_rescues[0];
    assert!(!rescue.mus_cores.is_empty());
    // Minimal core must have exactly the 2 conflicting clauses, excluding `unrelated_quota >= 0`.
    assert_eq!(rescue.mus_cores[0].len(), 2);
    assert!(
        rescue
            .recommendations
            .iter()
            .any(|r| matches!(r, RescueRecommendation::ByLemmaDecomposition { .. }))
    );

    // Case B: Nonlinear `QF_NIA` obligation triggers Tier 3 Lean 4 offload suggestion.
    let nonlinear_src = r#"
        module pricing.nonlinear;
        design PricingEngine {
            state price: Int = 20;
            state qty: Int = 5;
            always price * qty >= 100;
        }
    "#;
    let nonlinear_prog = crate::parse(nonlinear_src).unwrap_or_else(|_| empty_test_program());
    let nonlinear_report =
        verify_p1_program_with_portfolio(&nonlinear_prog, nonlinear_src, &mut cache)
            .expect("nonlinear QF_NIA obligation should trigger Tier 3 rescue");
    assert!(!nonlinear_report.verified);
    assert!(!nonlinear_report.tier3_rescues.is_empty());
    assert!(
        nonlinear_report.tier3_rescues[0]
            .recommendations
            .iter()
            .any(|r| matches!(
                r,
                RescueRecommendation::Lean4OffloadSuggestion { theorem_stub, .. }
                    if theorem_stub.contains("theorem ")
            ))
    );
}

#[test]
fn p1_portfolio_cache_invalidates_on_source_digest_change() {
    let mut cache = AssumeGuaranteeCache::new();
    let src_v1 = r#"
        module cache.versioned;
        design Counter {
            state n: Int = 1;
            always n >= 0;
        }
    "#;
    let src_v2 = r#"
        module cache.versioned;
        design Counter {
            state n: Int = 2;
            always n >= 0;
        }
    "#;
    let p1 = crate::parse(src_v1).unwrap_or_else(|_| empty_test_program());
    let p2 = crate::parse(src_v2).unwrap_or_else(|_| empty_test_program());

    let r1 = verify_p1_program_with_portfolio(&p1, src_v1, &mut cache).expect("v1 must verify");
    assert!(!r1.cache_hit);

    let r2 = verify_p1_program_with_portfolio(&p2, src_v2, &mut cache)
        .expect("v2 with different source digest must miss cache and re-verify");
    assert!(!r2.cache_hit);
    assert_ne!(r1.source_digest, r2.source_digest);
    assert_eq!(cache.len(), 1);
    assert_eq!(
        cache
            .entries
            .get("cache.versioned")
            .map(|s| s.source_digest.as_str()),
        Some(r2.source_digest.as_str())
    );
}
