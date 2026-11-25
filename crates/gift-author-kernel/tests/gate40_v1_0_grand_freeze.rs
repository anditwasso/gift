#![forbid(unsafe_code)]
//! Gate 40: Stage 17 Crown Jewel End-to-End 7-Crate Freeze Gate (`gift-author-kernel`).
//!
//! Exercises the complete Stage 6.5–17 pipeline in a single deterministic end-to-end
//! integration test using only `gift_author_kernel::*` (zero cross-crate dev-dependencies;
//! the other 6 independent workspace crates carry their own dedicated `gate21`, `gate28`,
//! `gate29`, `gate31`, `gate32_33`, and `gate36` suites):
//!
//! 1.  `refinement_elim` — positive `MoneyCents` refinement + explicit witness + overflow VC
//! 2.  `incremental_graph` — Early-Cutoff + R4 negative causality + monotonic tombstone
//! 3.  `lean_exporter` — zero-Mathlib, zero-`sorry`, zero-axiom `Spec.lean` export
//! 4.  `quint_exporter` — deterministic `.qnt` safety & `WF1` liveness export
//! 5.  `epoch_migration_4d` — 4D rainbow dual-epoch routing + `UnknownPending` hard block
//! 6.  `ai_collab_envelope` — RFC 8785 JCS + `HUMAN_ONLY` lock + `VerdictAttestation`
//! 7.  `conformance_v1_harness` — 500-iteration deterministic fuzz campaign (`0x6166_7431`)
//! 8.  `wasm_gate` — Zero-WASI pure component + Wasmtime 5 hard caps
//! 9.  `dbsp_zset` — Fundamental Theorem of DBSP + Linear Incrementalization
//! 10. `escrow_crdt` — coordination-free escrow + G-Counter CRDT + sharded conservation
//! 11. `pass5_causal_ui` — Zero-ABA `GenArena` + single-pass glitch-free diamond `CausalUiDag`
//! 12. `merkle_slsa` — domain-separated Merkle & SLSA L4 provenance binding the build artifacts

use std::collections::{BTreeMap, BTreeSet};

use gift_author_kernel::ai_collab_envelope::{
    HoleAccess, TurnEnvelope, canonical_jcs_json, check_ai_hole_edit, issue_verdict_attestation,
    verify_verdict_attestation,
};
use gift_author_kernel::conformance_v1_harness::{
    CONFORMANCE_HARNESS_SCHEMA, run_deterministic_fuzz_campaign,
};
use gift_author_kernel::dbsp_zset::{ZSet, diff_stream, filter_stream, integ_stream};
use gift_author_kernel::epoch_migration_4d::{
    EntityMigrateState, EpochRouteDecision, MigrationError, RainbowEpochRouter, Record4D,
    SchemaLens,
};
use gift_author_kernel::escrow_crdt::{
    EscrowCluster, EscrowError, GCounter, ShardedLedger, escrow_crdt_merge,
};
use gift_author_kernel::incremental_graph::{
    CacheHitKind, Durability, EntityLifecycle, GraphError, IncrementalCausalGraph,
    InputEditOutcome, QueryReadCtx, ReclaimablePayload, canonical_semantic_hash,
};
use gift_author_kernel::lean_exporter::{LEAN_EXPORT_SCHEMA, LeanExportSpec, export_lean4_spec};
use gift_author_kernel::merkle_slsa::{
    ContentAddressedStore, MerkleTree, SlsaProvenance, verify_inclusion_proof,
};
use gift_author_kernel::pass5_causal_ui::{CausalUiDag, GenArena, GenKey};
use gift_author_kernel::quint_exporter::export_global_protocol_to_quint;
use gift_author_kernel::refinement_elim::{
    BaseRefinedKind, M0InvariantKind, REFINEMENT_ELIM_SCHEMA, RefinedTypeSpec, RefinementPred,
    eliminate_and_verify_refinement,
};
use gift_author_kernel::session_types::{GlobalType, SessionPayload};
use gift_author_kernel::smt_solver::{ConstraintPriority, LinearAtom, RelOp, SmtConstraint};
use gift_author_kernel::wasm_gate::{
    REQUIRED_GUEST_TARGET_TRIPLE, WasmGuestManifest, WasmHostConfig, audit_stage10_wasm_policy,
    audit_wasmtime_host_hard_caps, audit_zero_wasi_guest,
};
use serde_json::json;

fn resolve_module_with_optional_override(ctx: &mut QueryReadCtx<'_>) -> String {
    let base = ctx
        .get_canonical("src/ledger.gift")
        .unwrap_or_else(|| "<missing:ledger>".to_owned());
    let ovr = match ctx.get_canonical("src/override.gift") {
        Some(text) => format!("override({text})"),
        None => "override(<none>)".to_owned(),
    };
    format!("ledger=[{base}]|{ovr}")
}

fn build_three_party_payment_protocol() -> GlobalType {
    let mut bank_branches = BTreeMap::new();
    bank_branches.insert(
        "receipt".to_owned(),
        (SessionPayload::Text, GlobalType::End),
    );
    bank_branches.insert("refund".to_owned(), (SessionPayload::Text, GlobalType::End));

    let bank_to_buyer = GlobalType::Send {
        from: "Bank".to_owned(),
        to: "Buyer".to_owned(),
        branches: bank_branches,
    };

    let mut merchant_branches = BTreeMap::new();
    merchant_branches.insert("settle".to_owned(), (SessionPayload::Int, bank_to_buyer));

    let merchant_to_bank = GlobalType::Send {
        from: "Merchant".to_owned(),
        to: "Bank".to_owned(),
        branches: merchant_branches,
    };

    let mut buyer_branches = BTreeMap::new();
    buyer_branches.insert("pay".to_owned(), (SessionPayload::Int, merchant_to_bank));

    GlobalType::Send {
        from: "Buyer".to_owned(),
        to: "Merchant".to_owned(),
        branches: buyer_branches,
    }
}

fn make_4d_record(
    entity_id: &str,
    epoch_id: u64,
    valid_from: i64,
    status: EntityMigrateState,
    amount_cents: i128,
) -> Record4D {
    let mut fields = BTreeMap::new();
    fields.insert("amount_cents".to_owned(), amount_cents);
    Record4D {
        entity_id: entity_id.to_owned(),
        epoch_id,
        system_from: 1_000,
        system_to: None,
        valid_from,
        valid_to: None,
        status,
        fields,
    }
}

#[test]
fn gate40_v1_0_grand_freeze_end_to_end_pipeline() {
    // =========================================================================
    // 1. Refinement Type Elimination (positive amount + explicit witness)
    // =========================================================================
    let refinement_spec = RefinedTypeSpec {
        name: "MoneyCents".to_owned(),
        base: BaseRefinedKind::I64,
        predicates: vec![
            RefinementPred::BoundedInt {
                var: "cents".to_owned(),
                op: RelOp::Gt,
                bound: 0,
            },
            RefinementPred::BoundedInt {
                var: "cents".to_owned(),
                op: RelOp::Le,
                bound: 1_000_000_000,
            },
        ],
        witness_value: Some(25_000),
    };
    let ref_report = eliminate_and_verify_refinement(&refinement_spec)
        .expect("valid positive MoneyCents refinement with witness must pass");
    assert_eq!(ref_report.schema, REFINEMENT_ELIM_SCHEMA);
    assert_eq!(ref_report.erased_base_type, "i64");
    assert!(ref_report.overflow_vc_passed);
    assert!(ref_report.explicit_witness_verified);
    assert_eq!(ref_report.witness_model.get("cents"), Some(&25_000));
    assert!(ref_report.smtlib2_vc.contains("(set-logic QF_LIA)"));
    assert!(ref_report.m0_clauses.iter().any(|c| matches!(
        &c.kind,
        M0InvariantKind::I64OverflowGuard { var, .. } if var == "cents"
    )));

    // =========================================================================
    // 2. Incremental BTree Causal Graph (Early-Cutoff + R4 Neg + Tombstone)
    // =========================================================================
    let mut graph = IncrementalCausalGraph::new();
    let ledger_src = "fn amount(x: Int) -> Int { x + 1 }";
    graph
        .set_input("src/ledger.gift", ledger_src, Durability::Low)
        .expect("initial insert succeeds");

    let mut compute_runs = 0usize;
    let (v1, hit1) = graph.eval_or_reuse("q:ledger", |ctx| {
        compute_runs += 1;
        resolve_module_with_optional_override(ctx)
    });
    assert_eq!(hit1, CacheHitKind::Recomputed);
    assert_eq!(compute_runs, 1);
    assert!(v1.contains("override(<none>)"));
    assert!(
        graph
            .neg_deps()
            .get("q:ledger")
            .expect("neg_deps recorded")
            .contains("src/override.gift")
    );

    // Comment/whitespace-only edit triggers Early-Cutoff without recomputation.
    let cutoff_outcome = graph
        .set_input(
            "src/ledger.gift",
            "// doc comment\n  fn   amount(x: Int) -> Int { /* pure */ x + 1 }\n",
            Durability::Low,
        )
        .expect("whitespace/comment edit succeeds");
    assert!(matches!(
        cutoff_outcome,
        InputEditOutcome::EarlyCutoff { .. }
    ));
    let (v2, hit2) = graph.eval_or_reuse("q:ledger", |ctx| {
        compute_runs += 1;
        resolve_module_with_optional_override(ctx)
    });
    assert_eq!(hit2, CacheHitKind::EarlyCutoff);
    assert_eq!(compute_runs, 1);
    assert_eq!(v2, v1);

    // R4 Negative Causality: inserting the previously absent override invalidates `q:ledger`.
    graph
        .set_input("src/override.gift", "const FEE = 5", Durability::Low)
        .expect("insert override succeeds");
    let (v3, hit3) = graph.eval_or_reuse("q:ledger", |ctx| {
        compute_runs += 1;
        resolve_module_with_optional_override(ctx)
    });
    assert_eq!(hit3, CacheHitKind::Recomputed);
    assert_eq!(compute_runs, 2);
    assert!(v3.contains("override(const FEE = 5)"));
    assert!(
        graph
            .pos_deps()
            .get("q:ledger")
            .expect("pos_deps updated")
            .contains("src/override.gift")
    );

    // Monotonic tombstone: irreversible `Alive -> Tombstoned` + payload eviction.
    graph
        .set_payload(
            "src/override.gift",
            ReclaimablePayload {
                ast_summary: "ConstDecl(FEE)".to_owned(),
                smt_facts: vec!["FEE == 5".to_owned()],
                semantic_hash: canonical_semantic_hash("const FEE = 5"),
            },
        )
        .expect("attach payload");
    assert_eq!(graph.tombstone_input("src/override.gift"), Ok(true));
    assert_eq!(graph.tombstone_input("src/override.gift"), Ok(false));
    assert_eq!(
        graph.lifecycle("src/override.gift"),
        Some(EntityLifecycle::Tombstoned)
    );
    assert_eq!(
        graph.set_input("src/override.gift", "const FEE = 9", Durability::Low),
        Err(GraphError::CannotResurrectTombstoned {
            key: "src/override.gift".to_owned()
        })
    );
    assert_eq!(graph.evict_tombstoned_payloads(), 1);
    assert_eq!(
        graph.lifecycle("src/override.gift"),
        Some(EntityLifecycle::Tombstoned)
    );

    // =========================================================================
    // 3. Lean 4 Spec Exporter (Zero-Mathlib, Zero-sorry, Zero-axiom)
    // =========================================================================
    let mut step_delta = BTreeMap::new();
    step_delta.insert("balance".to_owned(), -25);
    step_delta.insert("escrow".to_owned(), 25);

    let lean_spec = LeanExportSpec {
        module_name: "GiftGrandFreezeSpec".to_owned(),
        state_fields: vec![
            ("balance".to_owned(), 0, 1_000_000),
            ("escrow".to_owned(), 0, 1_000_000),
        ],
        invariants: vec![
            SmtConstraint {
                id: "min_balance".to_owned(),
                label: "balance >= 100".to_owned(),
                priority: ConstraintPriority::Hard,
                atom: LinearAtom::Bound {
                    var: "balance".to_owned(),
                    op: RelOp::Ge,
                    value: 100,
                },
            },
            SmtConstraint {
                id: "escrow_cap".to_owned(),
                label: "escrow <= 500000".to_owned(),
                priority: ConstraintPriority::Hard,
                atom: LinearAtom::Bound {
                    var: "escrow".to_owned(),
                    op: RelOp::Le,
                    value: 500_000,
                },
            },
        ],
        step_delta,
    };
    let lean_artifact = export_lean4_spec(&lean_spec).expect("Lean 4 Spec.lean export must pass");
    assert_eq!(lean_artifact.schema, LEAN_EXPORT_SCHEMA);
    assert!(lean_artifact.verified_zero_sorry);
    assert!(lean_artifact.verified_zero_mathlib);
    assert!(lean_artifact.verified_zero_custom_axiom);
    assert!(!lean_artifact.lean_source.contains("sorry"));
    assert!(!lean_artifact.lean_source.contains("import Mathlib"));
    assert!(lean_artifact.lean_source.contains("theorem T_pre_nonempty"));
    assert!(lean_artifact.lean_source.contains("theorem T_step_nontrivial"));

    // =========================================================================
    // 4. Quint Exporter (Deterministic `.qnt` Safety + WF1 Liveness)
    // =========================================================================
    let protocol = build_three_party_payment_protocol();
    let qnt_src = export_global_protocol_to_quint("GrandFreezePayment", &protocol)
        .expect("3-party payment choreography must export to Quint");
    let qnt_src_repeat = export_global_protocol_to_quint("GrandFreezePayment", &protocol)
        .expect("repeat Quint export must succeed");
    assert_eq!(qnt_src, qnt_src_repeat);
    assert!(qnt_src.contains("module GrandFreezePayment {"));
    assert!(qnt_src.contains("val inv_no_deadlock"));
    assert!(qnt_src.contains("WF1"));
    assert!(qnt_src.contains("temporal eventually_completed = eventually("));

    // =========================================================================
    // 5. 4D Rainbow Epoch Migration + Belnap `UnknownPending` Hard Block
    // =========================================================================
    let mut router = RainbowEpochRouter::new(10, 11, 5_000).expect("valid dual-epoch router");
    let clean_rec = make_4d_record("order-clean-1", 10, 1_000, EntityMigrateState::Clean, 25_000);
    assert_eq!(
        router.route_record(&clean_rec, 4_999),
        EpochRouteDecision::OriginalEpochN(10)
    );
    assert_eq!(
        router.route_record(&clean_rec, 5_000),
        EpochRouteDecision::TargetEpochNPlus1(11)
    );

    let shift_lens = SchemaLens::affine_shift("cents_bonus", 10, 11, "amount_cents", 100);
    let migrated = router
        .migrate_record(&clean_rec, 6_000, &shift_lens)
        .expect("Clean record migrates across rainbow epoch");
    assert_eq!(migrated.active_epoch_n_plus_1.epoch_id, 11);
    assert_eq!(
        migrated.active_epoch_n_plus_1.fields.get("amount_cents"),
        Some(&25_100)
    );
    assert_eq!(
        router
            .query_4d("order-clean-1", 6_500, 3_000)
            .expect("historical 4D slice")
            .epoch_id,
        10
    );
    assert_eq!(
        router
            .query_4d("order-clean-1", 6_500, 5_500)
            .expect("post-cutover 4D slice")
            .epoch_id,
        11
    );

    let unknown_rec = make_4d_record(
        "order-unknown-bot",
        10,
        5_100,
        EntityMigrateState::UnknownPending,
        12_000,
    );
    assert_eq!(
        router.route_record(&unknown_rec, 5_500),
        EpochRouteDecision::PinnedOnEpochN {
            epoch_id: 10,
            reason: EntityMigrateState::UnknownPending,
        }
    );
    let id_lens = SchemaLens::identity("id_lens", 10, 11);
    assert_eq!(
        router.migrate_record(&unknown_rec, 6_000, &id_lens),
        Err(MigrationError::UnknownPendingBlocked {
            entity_id: "order-unknown-bot".to_owned(),
            epoch_id: 10,
        })
    );

    // =========================================================================
    // 6. AI Collaboration Envelope (RFC 8785 JCS + HUMAN_ONLY + VerdictAttestation)
    // =========================================================================
    let jcs_a = canonical_jcs_json(&json!({"z": 1, "a": {"b": [1, 2], "c": true}}));
    let jcs_b = canonical_jcs_json(&json!({"a": {"c": true, "b": [1, 2]}, "z": 1}));
    assert_eq!(jcs_a, jcs_b);
    assert_eq!(jcs_a, r#"{"a":{"b":[1,2],"c":true},"z":1}"#);

    let mut holes = BTreeMap::new();
    holes.insert("hole_policy_cap".to_owned(), HoleAccess::HumanOnly);
    holes.insert("hole_helper_lemma".to_owned(), HoleAccess::AiEditable);

    let envelope = TurnEnvelope {
        turn_id: 40,
        draft_sha256: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
            .to_owned(),
        visited_mus_fingerprints: BTreeSet::new(),
        holes,
    };
    assert_eq!(check_ai_hole_edit(&envelope, "hole_helper_lemma"), Ok(()));
    assert_eq!(
        check_ai_hole_edit(&envelope, "hole_policy_cap"),
        Err("ForbiddenHumanOnlyHole".to_owned())
    );

    let envelope_jcs = envelope.to_canonical_jcs();
    let attest_key = b"gift-v1-grand-freeze-attestation-key";
    let attestation = issue_verdict_attestation(attest_key, &envelope_jcs, "VERDICT:PASS");
    assert!(verify_verdict_attestation(attest_key, &attestation));
    assert!(!verify_verdict_attestation(b"wrong-key", &attestation));
    let mut tampered_att = attestation.clone();
    tampered_att.verdict = "VERDICT:FAIL".to_owned();
    assert!(!verify_verdict_attestation(attest_key, &tampered_att));

    // =========================================================================
    // 7. Stage 17 Structured Deterministic Fuzz Campaign (500 iterations)
    // =========================================================================
    let fuzz_report = run_deterministic_fuzz_campaign(0x6166_7431, 500);
    assert_eq!(fuzz_report.schema, CONFORMANCE_HARNESS_SCHEMA);
    assert_eq!(fuzz_report.seed, 0x6166_7431);
    assert_eq!(fuzz_report.iterations, 500);
    assert!(
        fuzz_report.passed,
        "fuzz campaign failed: {:?}",
        fuzz_report.failures
    );
    assert_eq!(fuzz_report.panic_count, 0);
    assert!(fuzz_report.failures.is_empty());
    assert!(fuzz_report.incremental_equivalence_verified);
    assert!(fuzz_report.deterministic_replay_verified);
    assert_eq!(fuzz_report.run1_digest, fuzz_report.run2_digest);

    // =========================================================================
    // 8. Stage 10 Zero-WASI Guest + Wasmtime 5 Hard Caps Policy Gate
    // =========================================================================
    let pure_guest = WasmGuestManifest {
        target_triple: REQUIRED_GUEST_TARGET_TRIPLE.to_owned(),
        imports: vec!["gift:host/step-scratch@1.0.0".to_owned()],
        uses_float_ops: false,
        uses_simd_ops: false,
    };
    let locked_host = WasmHostConfig::locked_default();
    let wasm_report = audit_stage10_wasm_policy(&pure_guest, &locked_host)
        .expect("pure wasm32-unknown-unknown guest and 5-cap host must pass");
    assert!(wasm_report.guest_ok);
    assert!(wasm_report.host_ok);
    assert!(wasm_report.violations.is_empty());

    let bad_guest = WasmGuestManifest::pure_component(vec!["wasi:cli/environment@0.2.0".to_owned()]);
    assert!(audit_zero_wasi_guest(&bad_guest).is_err());

    let mut bad_host = WasmHostConfig::locked_default();
    bad_host.max_memories = 10_000;
    bad_host.consume_fuel = false;
    assert_eq!(
        audit_wasmtime_host_hard_caps(&bad_host)
            .expect_err("violated hard caps must fail")
            .len(),
        2
    );

    // =========================================================================
    // 9. DBSP ℤ-Set Incremental View Maintenance
    // =========================================================================
    let state_stream = vec![
        ZSet::from_entries([("acct:alice".to_owned(), 2), ("sys:audit".to_owned(), 4)]),
        ZSet::from_entries([("acct:alice".to_owned(), 1), ("acct:bob".to_owned(), 3)]),
        ZSet::from_entries([("acct:bob".to_owned(), 3), ("sys:audit".to_owned(), -1)]),
    ];
    let deltas = diff_stream(&state_stream);
    assert_eq!(integ_stream(&deltas), state_stream);

    let is_acct = |k: &String| k.starts_with("acct:");
    assert_eq!(
        diff_stream(&filter_stream(&state_stream, is_acct)),
        filter_stream(&deltas, is_acct)
    );

    // =========================================================================
    // 10. Escrow Coordination-Free Counter + G-Counter CRDT + Sharded Ledger
    // =========================================================================
    let mut escrow = EscrowCluster::from_replicas([("us-east", 500), ("ap-sg", 200)]);
    assert_eq!(escrow.local_spend("us-east", 300), Ok(200));
    assert_eq!(escrow.transfer_right("us-east", "ap-sg", 150), Ok(()));
    assert_eq!(escrow.local_spend("ap-sg", 350), Ok(0));
    assert!(escrow.check_invariant());
    assert_eq!(escrow.global_balance(), 50);
    assert!(matches!(
        escrow.local_spend("ap-sg", 1),
        Err(EscrowError::InsufficientLocalRights { .. })
    ));

    let rights = GCounter::from_counts(BTreeMap::from([
        ("r0".to_owned(), 100),
        ("r1".to_owned(), 200),
    ]));
    let mut view_a = GCounter::zero();
    view_a.inc("r0", 80).expect("inc");
    let mut view_b = GCounter::zero();
    view_b.inc("r1", 150).expect("inc");
    let merged_spent = escrow_crdt_merge(&rights, &view_a, &view_b).expect("bounded CRDT merge");
    assert!(merged_spent.le(&rights));
    assert_eq!(merged_spent.value(), 230);

    let mut sharded = ShardedLedger::from_shards([("s0", 10_000), ("s1", 25_000), ("s2", 5_000)]);
    let initial_supply = sharded.total_supply();
    assert_eq!(sharded.transfer_shard("s0", "s1", 4_000), Ok(()));
    assert_eq!(sharded.transfer_shard("s1", "s2", 9_000), Ok(()));
    assert_eq!(sharded.total_supply(), initial_supply);

    // =========================================================================
    // 11. Pass-5 Causal UI (Zero-ABA GenArena + Glitch-Free Diamond DAG)
    // =========================================================================
    let mut arena: GenArena<String> = GenArena::new();
    let k0 = arena.alloc("gen0".to_owned());
    assert_eq!(k0, GenKey::new(0, 0));
    assert_eq!(arena.free(k0).as_deref(), Some("gen0"));
    let k1 = arena.alloc("gen1".to_owned());
    assert_eq!(k1, GenKey::new(0, 1));
    assert_eq!(arena.get(k0), None);
    assert_eq!(arena.get(k1).map(String::as_str), Some("gen1"));

    const A: usize = 0;
    const B: usize = 1;
    const C: usize = 2;
    const D: usize = 3;
    let mut dag = CausalUiDag::diamond(A, B, C, D, 1).expect("valid diamond DAG");
    let tx = BTreeMap::from([(A, 10)]);
    let ui_res = dag.eval_transaction(&tx).expect("diamond tx succeeds");
    assert_eq!(ui_res.state.get(&D), Some(&31));
    assert_eq!(ui_res.eval_counts.get(&D), Some(&1));
    assert_eq!(ui_res.observed_values.get(&D), Some(&vec![31]));
    assert!(dag.is_glitch_free(&tx, &ui_res.state));

    // =========================================================================
    // 12. Domain-Separated Merkle Tree & SLSA L4 Provenance Artifact Binding
    // =========================================================================
    let fuzz_digest_leaf = format!(
        "fuzz:{}:{}:{}",
        fuzz_report.seed, fuzz_report.iterations, fuzz_report.run1_digest
    );
    let source_tree = MerkleTree::from_leaves(&[
        ledger_src.as_bytes(),
        ref_report.smtlib2_vc.as_bytes(),
    ])
    .expect("source tree");
    let recipe_tree = MerkleTree::from_leaves(&[
        b"gift-v1.0-grand-freeze-hermetic-recipe".as_slice(),
        fuzz_digest_leaf.as_bytes(),
    ])
    .expect("recipe tree");
    let artifact_tree = MerkleTree::from_leaves(&[
        lean_artifact.lean_source.as_bytes(),
        qnt_src.as_bytes(),
        envelope_jcs.as_bytes(),
        attestation.mac_sha256.as_bytes(),
    ])
    .expect("artifact tree");

    let provenance = SlsaProvenance::new(source_tree, recipe_tree, artifact_tree);
    let prov_digest = provenance.digest();

    // Every emitted build artifact verifies against the SLSA L4 provenance root.
    let lean_proof = provenance
        .generate_artifact_proof(0)
        .expect("Lean artifact proof");
    assert!(verify_inclusion_proof(
        lean_artifact.lean_source.as_bytes(),
        &lean_proof,
        &prov_digest
    ));

    let qnt_proof = provenance
        .generate_artifact_proof(1)
        .expect("Quint artifact proof");
    assert!(verify_inclusion_proof(
        qnt_src.as_bytes(),
        &qnt_proof,
        &prov_digest
    ));

    // Single-bit tampering of `Spec.lean` MUST fail inclusion proof verification.
    let mut tampered_lean = lean_artifact.lean_source.as_bytes().to_vec();
    tampered_lean[0] ^= 0x01;
    assert!(!verify_inclusion_proof(
        &tampered_lean,
        &lean_proof,
        &prov_digest
    ));

    // Bind artifacts into `GFCAS2` Content-Addressed Store and verify integrity.
    let mut cas = ContentAddressedStore::new();
    let lean_addr = cas.put(lean_artifact.lean_source.into_bytes());
    let qnt_addr = cas.put(qnt_src.into_bytes());
    assert_ne!(lean_addr, qnt_addr);
    assert_eq!(cas.len(), 2);
    assert!(cas.verify_integrity());
}
