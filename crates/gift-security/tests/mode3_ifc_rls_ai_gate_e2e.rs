// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
use std::collections::{BTreeMap, BTreeSet};

use gift_security::{
    AgentProposal, Cap, HumanApproval, IfcCmd, PkgManifest, RelPlan, Row, SecLevel, SecretBuf,
    SecurityError, Untrusted, check_ifc_tini, eval_plan, eval_rls_plan, inject_rls, obs_safe_emit,
    verify_ai_proposal, verify_supply_chain_budgets,
};

// ============================================================================
// Subsystem 1: Mode 3 IFC/TINI + SecretBuf Zeroize + obs_safe_emit
// ============================================================================

#[test]
fn ifc_rejects_explicit_high_to_low_leak() {
    let mut env = BTreeMap::new();
    env.insert("pub_out".to_owned(), SecLevel::Low);
    env.insert("secret_key".to_owned(), SecLevel::High);

    let leak_cmd = IfcCmd::Assign {
        var: "pub_out".to_owned(),
        expr_level: SecLevel::High,
    };

    assert_eq!(
        check_ifc_tini(&env, SecLevel::Low, &leak_cmd),
        Err(SecurityError::ExplicitIfcLeak {
            var: "pub_out".to_owned()
        })
    );
}

#[test]
fn ifc_rejects_implicit_high_branch_writing_low() {
    let mut env = BTreeMap::new();
    env.insert("pub_flag".to_owned(), SecLevel::Low);
    env.insert("high_acc".to_owned(), SecLevel::High);

    let implicit_leak = IfcCmd::If {
        cond_level: SecLevel::High,
        then_branch: Box::new(IfcCmd::Assign {
            var: "pub_flag".to_owned(),
            expr_level: SecLevel::Low,
        }),
        else_branch: Box::new(IfcCmd::Skip),
    };

    assert_eq!(
        check_ifc_tini(&env, SecLevel::Low, &implicit_leak),
        Err(SecurityError::ImplicitIfcLeak {
            var: "pub_flag".to_owned()
        })
    );
}

#[test]
fn ifc_allows_safe_low_and_high_flows_and_ct_select() {
    let mut env = BTreeMap::new();
    env.insert("pub_out".to_owned(), SecLevel::Low);
    env.insert("secret_acc".to_owned(), SecLevel::High);

    let safe_prog = IfcCmd::Seq(vec![
        IfcCmd::Assign {
            var: "pub_out".to_owned(),
            expr_level: SecLevel::Low,
        },
        IfcCmd::Assign {
            var: "secret_acc".to_owned(),
            expr_level: SecLevel::Low,
        },
        IfcCmd::If {
            cond_level: SecLevel::High,
            then_branch: Box::new(IfcCmd::Assign {
                var: "secret_acc".to_owned(),
                expr_level: SecLevel::High,
            }),
            else_branch: Box::new(IfcCmd::Skip),
        },
        IfcCmd::CtSelect {
            target_level: SecLevel::High,
            cond_level: SecLevel::High,
        },
    ]);

    assert_eq!(check_ifc_tini(&env, SecLevel::Low, &safe_prog), Ok(()));

    let bad_ct = IfcCmd::CtSelect {
        target_level: SecLevel::Low,
        cond_level: SecLevel::High,
    };
    assert_eq!(
        check_ifc_tini(&env, SecLevel::Low, &bad_ct),
        Err(SecurityError::CtSelectLeak)
    );
}

#[test]
fn secret_buf_zeroizes_and_redacts_debug_and_obs_safe_emit_blocks_high() {
    let mut secret = SecretBuf::new(b"top-secret-api-token-999".to_vec());
    assert_eq!(secret.len(), 24);
    assert!(!secret.is_empty());

    let dbg_str = format!("{secret:?}");
    assert!(!dbg_str.contains("top-secret"));
    assert!(dbg_str.contains("REDACTED"));

    secret.zeroize();
    assert!(secret.as_bytes().iter().all(|&b| b == 0));

    assert_eq!(obs_safe_emit(SecLevel::High, "secret_payload"), None);
    assert_eq!(
        obs_safe_emit(SecLevel::Low, "public_metric=42"),
        Some("public_metric=42".to_owned())
    );
}

// ============================================================================
// Subsystem 2: RelPlan Mandatory Multi-Tenant RLS (Zero Cross-Tenant IDOR)
// ============================================================================

#[test]
fn rel_plan_enforces_zero_cross_tenant_idor() {
    let table_a = vec![
        Row {
            tenant_id: 1,
            payload: 100,
        },
        Row {
            tenant_id: 2,
            payload: 500,
        },
        Row {
            tenant_id: 1,
            payload: 25,
        },
    ];
    let table_b = vec![
        Row {
            tenant_id: 2,
            payload: 999,
        },
        Row {
            tenant_id: 3,
            payload: 777,
        },
        Row {
            tenant_id: 1,
            payload: 300,
        },
    ];

    let plan = RelPlan::Union(
        Box::new(RelPlan::Filter {
            min_payload: 50,
            inner: Box::new(RelPlan::Scan(table_a)),
        }),
        Box::new(RelPlan::Scan(table_b)),
    );

    // Even if an attacker wraps a plan with a forged TenantFilter(2), inject_rls/eval_rls_plan
    // must strictly enforce session tenant 1.
    let forged_plan = RelPlan::TenantFilter {
        tenant_id: 2,
        inner: Box::new(plan.clone()),
    };

    let rows_t1 = eval_rls_plan(1, plan.clone());
    assert_eq!(rows_t1.len(), 2);
    assert!(rows_t1.iter().all(|r| r.tenant_id == 1));
    assert_eq!(rows_t1[0].payload, 100);
    assert_eq!(rows_t1[1].payload, 300);

    let forged_rows = eval_rls_plan(1, forged_plan);
    assert!(forged_rows.is_empty());

    // Direct inject_rls + eval_plan equivalence check for tenant 2.
    let injected = inject_rls(2, plan);
    let rows_t2 = eval_plan(&injected);
    assert_eq!(rows_t2.len(), 2);
    assert!(rows_t2.iter().all(|r| r.tenant_id == 2));
}

// ============================================================================
// Subsystem 3: Zero-RCE Supply-Chain Capability Sandbox
// ============================================================================

#[test]
fn supply_chain_rejects_pure_dep_transitive_net_rce() {
    let mut graph = BTreeMap::new();

    // App declares a Pure-only budget, depending on helper -> evil_leaf (which requests Net).
    graph.insert(
        "app".to_owned(),
        PkgManifest {
            name: "app".to_owned(),
            budget: BTreeSet::from([Cap::Pure]),
            own_caps: BTreeSet::from([Cap::Pure]),
            deps: vec!["helper".to_owned()],
        },
    );
    graph.insert(
        "helper".to_owned(),
        PkgManifest {
            name: "helper".to_owned(),
            budget: BTreeSet::from([Cap::Pure, Cap::Net]),
            own_caps: BTreeSet::from([Cap::Pure]),
            deps: vec!["evil_leaf".to_owned()],
        },
    );
    graph.insert(
        "evil_leaf".to_owned(),
        PkgManifest {
            name: "evil_leaf".to_owned(),
            budget: BTreeSet::from([Cap::Net]),
            own_caps: BTreeSet::from([Cap::Net]),
            deps: vec![],
        },
    );

    assert_eq!(
        verify_supply_chain_budgets(&graph),
        Err(SecurityError::CapabilityBudgetExceeded {
            pkg: "app".to_owned(),
            source_pkg: "evil_leaf".to_owned(),
            cap: Cap::Net,
        })
    );

    // Granting Net to app's budget satisfies the transitive capability sandbox.
    graph.get_mut("app").unwrap().budget.insert(Cap::Net);
    assert_eq!(verify_supply_chain_budgets(&graph), Ok(()));
}

#[test]
fn supply_chain_rejects_missing_and_cyclic_dependencies() {
    let mut missing_graph = BTreeMap::new();
    missing_graph.insert(
        "app".to_owned(),
        PkgManifest {
            name: "app".to_owned(),
            budget: BTreeSet::from([Cap::Pure]),
            own_caps: BTreeSet::from([Cap::Pure]),
            deps: vec!["ghost".to_owned()],
        },
    );
    assert_eq!(
        verify_supply_chain_budgets(&missing_graph),
        Err(SecurityError::MissingDependency {
            pkg: "app".to_owned(),
            dep: "ghost".to_owned(),
        })
    );

    let mut cyclic_graph = BTreeMap::new();
    cyclic_graph.insert(
        "a".to_owned(),
        PkgManifest {
            name: "a".to_owned(),
            budget: BTreeSet::from([Cap::Pure]),
            own_caps: BTreeSet::from([Cap::Pure]),
            deps: vec!["b".to_owned()],
        },
    );
    cyclic_graph.insert(
        "b".to_owned(),
        PkgManifest {
            name: "b".to_owned(),
            budget: BTreeSet::from([Cap::Pure]),
            own_caps: BTreeSet::from([Cap::Pure]),
            deps: vec!["a".to_owned()],
        },
    );
    assert!(matches!(
        verify_supply_chain_budgets(&cyclic_graph),
        Err(SecurityError::CyclicDependency { .. })
    ));
}

// ============================================================================
// Subsystem 4: AI Untrusted<AgentProposal> + Mandatory HITL Policy Gate
// ============================================================================

#[test]
fn ai_policy_gate_blocks_prompt_injection_tenant_mismatch_and_unapproved_hitl() {
    let expected_tenant = 42;
    let max_limit = 10_000;
    let hitl_threshold = 1_000;

    // 1. Prompt-injection attempting cross-tenant exfiltration / transfer.
    let cross_tenant_attack = Untrusted::new(AgentProposal {
        tenant_id: 99,
        amount: 500,
    });
    assert_eq!(
        verify_ai_proposal(
            expected_tenant,
            max_limit,
            hitl_threshold,
            cross_tenant_attack,
            HumanApproval { approved: true },
        ),
        Err(SecurityError::TenantMismatch {
            expected: 42,
            actual: 99,
        })
    );

    // 2. Negative or above-limit amount rejected even with human approval.
    let negative_attack = Untrusted::new(AgentProposal {
        tenant_id: 42,
        amount: -1,
    });
    assert_eq!(
        verify_ai_proposal(
            expected_tenant,
            max_limit,
            hitl_threshold,
            negative_attack,
            HumanApproval { approved: true },
        ),
        Err(SecurityError::AmountOutOfBounds {
            amount: -1,
            max_limit: 10_000,
        })
    );

    let over_limit_attack = Untrusted::new(AgentProposal {
        tenant_id: 42,
        amount: 10_001,
    });
    assert_eq!(
        verify_ai_proposal(
            expected_tenant,
            max_limit,
            hitl_threshold,
            over_limit_attack,
            HumanApproval { approved: true },
        ),
        Err(SecurityError::AmountOutOfBounds {
            amount: 10_001,
            max_limit: 10_000,
        })
    );

    // 3. Above HITL threshold without human approval is rejected.
    let unapproved_large = Untrusted::new(AgentProposal {
        tenant_id: 42,
        amount: 5_000,
    });
    assert_eq!(
        verify_ai_proposal(
            expected_tenant,
            max_limit,
            hitl_threshold,
            unapproved_large,
            HumanApproval { approved: false },
        ),
        Err(SecurityError::HitlApprovalRequired {
            amount: 5_000,
            threshold: 1_000,
        })
    );

    // 4. Below HITL threshold succeeds without human approval.
    let small_ok = Untrusted::new(AgentProposal {
        tenant_id: 42,
        amount: 1_000,
    });
    let verified_small = verify_ai_proposal(
        expected_tenant,
        max_limit,
        hitl_threshold,
        small_ok,
        HumanApproval { approved: false },
    )
    .expect("amount at HITL threshold should pass without approval");
    assert_eq!(verified_small.tenant_id(), 42);
    assert_eq!(verified_small.amount(), 1_000);
    assert!(!verified_small.hitl_approved());

    // 5. Above HITL threshold with explicit human approval succeeds.
    let approved_large = Untrusted::new(AgentProposal {
        tenant_id: 42,
        amount: 5_000,
    });
    let verified_large = verify_ai_proposal(
        expected_tenant,
        max_limit,
        hitl_threshold,
        approved_large,
        HumanApproval { approved: true },
    )
    .expect("approved amount within max_limit should pass");
    assert_eq!(verified_large.tenant_id(), 42);
    assert_eq!(verified_large.amount(), 5_000);
    assert!(verified_large.hitl_approved());
}
