#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use gift_author_kernel::incremental_graph::{
    CacheHitKind, Durability, EntityLifecycle, GraphError, IncrementalCausalGraph, InputEditOutcome,
    QueryReadCtx, ReclaimablePayload, canonical_semantic_hash,
};

/// Deterministic semantic query resolving a module with an optional override and stdlib prelude.
fn resolve_effective_module(ctx: &mut QueryReadCtx<'_>) -> String {
    let stdlib = ctx.get_canonical("std/prelude.gift").unwrap_or_default();
    let base = ctx
        .get_canonical("src/app.gift")
        .unwrap_or_else(|| "<missing:app>".to_owned());
    let override_part = match ctx.get_canonical("src/override.gift") {
        Some(text) => format!("override({text})"),
        None => "override(<none>)".to_owned(),
    };
    format!("std=[{stdlib}]|app=[{base}]|{override_part}")
}

/// Deterministic query reading only a `High`-durability stdlib spec.
fn stdlib_fingerprint(ctx: &mut QueryReadCtx<'_>) -> String {
    ctx.get_semantic_hash("std/prelude.gift")
        .unwrap_or("<no-std>")
        .to_owned()
}

#[test]
fn gate24_early_cutoff_cache_hit_on_semantically_identical_edit() {
    let mut g = IncrementalCausalGraph::new();
    let out1 = g
        .set_input(
            "src/app.gift",
            "fn score(x: Int) -> Int { x + 1 }",
            Durability::Low,
        )
        .expect("initial insert succeeds");
    assert!(matches!(out1, InputEditOutcome::Inserted { rev: 1, changed_at: 1, .. }));

    let mut compute_calls = 0usize;
    let (v1, hit1) = g.eval_or_reuse("q:app", |ctx| {
        compute_calls += 1;
        ctx.get_canonical("src/app.gift").unwrap_or_default()
    });
    assert_eq!(hit1, CacheHitKind::Recomputed);
    assert_eq!(compute_calls, 1);
    assert_eq!(v1, "fn score(x: Int) -> Int { x + 1 }");
    let initial_changed_at = g.query_entry("q:app").unwrap().changed_at;
    assert_eq!(initial_changed_at, 1);

    // Edit whitespace, line comments, and block comments only -> identical canonical semantic hash.
    let out2 = g
        .set_input(
            "src/app.gift",
            "// leading doc comment\n  fn   score(x: Int) -> Int {\n    /* body */ x + 1\n  }\n",
            Durability::Low,
        )
        .expect("comment/whitespace edit succeeds");
    assert!(matches!(
        out2,
        InputEditOutcome::EarlyCutoff {
            rev: 2,
            changed_at: 1,
            ..
        }
    ));
    assert_eq!(g.rev(), 2);
    assert_eq!(g.input_record("src/app.gift").unwrap().changed_at, 1);

    // Downstream query MUST reuse cached value via EarlyCutoff without calling compute_fn.
    let (v2, hit2) = g.eval_or_reuse("q:app", |ctx| {
        compute_calls += 1;
        ctx.get_canonical("src/app.gift").unwrap_or_default()
    });
    assert_eq!(hit2, CacheHitKind::EarlyCutoff);
    assert_eq!(compute_calls, 1, "compute_fn must not run on early-cutoff hit");
    assert_eq!(v2, v1);
    let entry2 = g.query_entry("q:app").unwrap();
    assert_eq!(entry2.changed_at, initial_changed_at, "changed_at must remain unchanged");
    assert_eq!(entry2.verified_at, 2, "verified_at must advance to current rev");

    // A semantic edit inside a string literal (even containing comment tokens) MUST NOT early-cutoff.
    let out3 = g
        .set_input(
            "src/app.gift",
            "fn score(x: Int) -> Int { let msg = \"// not a comment\"; x + 2 }",
            Durability::Low,
        )
        .expect("semantic edit succeeds");
    assert!(matches!(
        out3,
        InputEditOutcome::SemanticallyChanged {
            rev: 3,
            changed_at: 3,
            ..
        }
    ));

    let (v3, hit3) = g.eval_or_reuse("q:app", |ctx| {
        compute_calls += 1;
        ctx.get_canonical("src/app.gift").unwrap_or_default()
    });
    assert_eq!(hit3, CacheHitKind::Recomputed);
    assert_eq!(compute_calls, 2);
    assert!(v3.contains("\"// not a comment\""));
    assert_eq!(g.query_entry("q:app").unwrap().changed_at, 3);
}

#[test]
fn gate24_r4_negative_causality_absence_invalidation() {
    let mut g = IncrementalCausalGraph::new();
    g.set_input("std/prelude.gift", "type Int = BuiltinInt", Durability::High)
        .unwrap();
    g.set_input("src/app.gift", "const LIMIT = 10", Durability::Low)
        .unwrap();

    // Evaluate while `src/override.gift` is ABSENT.
    let (v1, hit1) = g.eval_or_reuse("q:effective", resolve_effective_module);
    assert_eq!(hit1, CacheHitKind::Recomputed);
    assert!(v1.contains("override(<none>)"));

    // Verify dual dependency indices: `src/override.gift` is strictly in `neg_deps`.
    let expected_pos: BTreeSet<String> = ["std/prelude.gift".to_owned(), "src/app.gift".to_owned()]
        .into_iter()
        .collect();
    let expected_neg: BTreeSet<String> = ["src/override.gift".to_owned()].into_iter().collect();
    assert_eq!(g.pos_deps().get("q:effective"), Some(&expected_pos));
    assert_eq!(g.neg_deps().get("q:effective"), Some(&expected_neg));

    // Inserting an unrelated file must NOT invalidate `q:effective`.
    g.set_input("src/unrelated.gift", "const UNUSED = 99", Durability::Low)
        .unwrap();
    let (v2, hit2) = g.eval_or_reuse("q:effective", resolve_effective_module);
    assert_eq!(hit2, CacheHitKind::EarlyCutoff);
    assert_eq!(v2, v1);

    // R4 Negative Causality: inserting the previously absent `src/override.gift` MUST invalidate!
    g.set_input("src/override.gift", "const LIMIT = 42", Durability::Low)
        .unwrap();
    let (v3, hit3) = g.eval_or_reuse("q:effective", resolve_effective_module);
    assert_eq!(
        hit3,
        CacheHitKind::Recomputed,
        "R4 negative causality must invalidate query when previously absent key is inserted"
    );
    assert!(v3.contains("override(const LIMIT = 42)"));

    // `src/override.gift` must now have moved from `neg_deps` to `pos_deps`.
    assert!(
        g.pos_deps()
            .get("q:effective")
            .unwrap()
            .contains("src/override.gift")
    );
    assert!(g.neg_deps().get("q:effective").unwrap().is_empty());
}

#[test]
fn gate24_monotonic_tombstone_lifecycle_and_payload_eviction() {
    let mut g = IncrementalCausalGraph::new();
    let src = "fn check(x: Int) -> Bool { x > 0 }";
    g.set_input("src/temp.gift", src, Durability::Low).unwrap();
    assert_eq!(g.lifecycle("src/temp.gift"), Some(EntityLifecycle::Alive));

    // Attach reclaimable AST/SMT payload separately from lifecycle ledger.
    g.set_payload(
        "src/temp.gift",
        ReclaimablePayload {
            ast_summary: "FnDecl(check, 1 param)".to_owned(),
            smt_facts: vec!["x > 0 => result == true".to_owned()],
            semantic_hash: canonical_semantic_hash(src),
        },
    )
    .unwrap();
    assert_eq!(g.payload_cache_len(), 1);
    assert!(g.get_payload("src/temp.gift").is_some());

    let (v_alive, hit_alive) = g.eval_or_reuse("q:temp", |ctx| {
        ctx.get_canonical("src/temp.gift")
            .unwrap_or_else(|| "<tombstoned>".to_owned())
    });
    assert_eq!(hit_alive, CacheHitKind::Recomputed);
    assert_eq!(v_alive, src);

    // Tombstone the entity: monotonic transition `Alive -> Tombstoned`.
    assert_eq!(g.tombstone_input("src/temp.gift"), Ok(true));
    assert_eq!(
        g.lifecycle("src/temp.gift"),
        Some(EntityLifecycle::Tombstoned)
    );
    // Idempotent second tombstone returns Ok(false).
    assert_eq!(g.tombstone_input("src/temp.gift"), Ok(false));

    // Tombstoned entity CANNOT resurrect!
    let resurrect_err = g.set_input("src/temp.gift", "fn check(x: Int) -> Bool { true }", Durability::Low);
    assert_eq!(
        resurrect_err,
        Err(GraphError::CannotResurrectTombstoned {
            key: "src/temp.gift".to_owned()
        })
    );

    // Tombstoned entity CANNOT accept new payloads.
    let payload_err = g.set_payload(
        "src/temp.gift",
        ReclaimablePayload {
            ast_summary: "resurrected".to_owned(),
            smt_facts: vec![],
            semantic_hash: canonical_semantic_hash(""),
        },
    );
    assert_eq!(
        payload_err,
        Err(GraphError::TombstonedEntity {
            key: "src/temp.gift".to_owned()
        })
    );

    // Dependent query MUST recompute and observe absence.
    let (v_dead, hit_dead) = g.eval_or_reuse("q:temp", |ctx| {
        ctx.get_canonical("src/temp.gift")
            .unwrap_or_else(|| "<tombstoned>".to_owned())
    });
    assert_eq!(hit_dead, CacheHitKind::Recomputed);
    assert_eq!(v_dead, "<tombstoned>");

    // Evict reclaimable payloads for tombstoned entities while preserving the tombstone ledger.
    let evicted = g.evict_tombstoned_payloads();
    assert_eq!(evicted, 1);
    assert_eq!(g.payload_cache_len(), 0);
    assert!(g.get_payload("src/temp.gift").is_none());
    assert_eq!(
        g.lifecycle("src/temp.gift"),
        Some(EntityLifecycle::Tombstoned),
        "tombstone ledger must remain irreversible after payload eviction"
    );
    assert!(g.set_input("src/temp.gift", "fn new() {}", Durability::Low).is_err());
}

#[test]
fn gate24_bit_exact_equivalence_incremental_vs_from_scratch_across_edits() {
    let mut g = IncrementalCausalGraph::new();

    let assert_matches_from_scratch = |graph: &mut IncrementalCausalGraph, step_label: &str| {
        let (inc_eff, _) = graph.eval_or_reuse("q:effective", resolve_effective_module);
        let (inc_std, _) = graph.eval_or_reuse("q:std", stdlib_fingerprint);

        let mut fresh = graph.rebuild_from_scratch_snapshot();
        let (fresh_eff, fresh_hit1) = fresh.eval_or_reuse("q:effective", resolve_effective_module);
        let (fresh_std, fresh_hit2) = fresh.eval_or_reuse("q:std", stdlib_fingerprint);

        assert_eq!(fresh_hit1, CacheHitKind::Recomputed);
        assert_eq!(fresh_hit2, CacheHitKind::Recomputed);
        assert_eq!(
            inc_eff, fresh_eff,
            "incremental vs from-scratch mismatch on q:effective at step '{step_label}'"
        );
        assert_eq!(
            inc_std, fresh_std,
            "incremental vs from-scratch mismatch on q:std at step '{step_label}'"
        );
    };

    // Step 1: initial population
    g.set_input("std/prelude.gift", "type Int = BuiltinInt", Durability::High)
        .unwrap();
    g.set_input("src/app.gift", "fn main() -> Int { 1 }", Durability::Low)
        .unwrap();
    assert_matches_from_scratch(&mut g, "initial");

    // Step 2: whitespace/comment early-cutoff edit on Low input
    g.set_input(
        "src/app.gift",
        "  // comment\nfn main() -> Int { /* one */ 1 }  ",
        Durability::Low,
    )
    .unwrap();
    assert_matches_from_scratch(&mut g, "early_cutoff_app");

    // Step 3: semantic edit on Low input
    g.set_input("src/app.gift", "fn main() -> Int { 2 }", Durability::Low)
        .unwrap();
    assert_matches_from_scratch(&mut g, "semantic_edit_app");

    // Step 4: R4 negative-causality insertion of previously absent override
    g.set_input("src/override.gift", "fn patch() -> Int { 7 }", Durability::Low)
        .unwrap();
    assert_matches_from_scratch(&mut g, "insert_override");

    // Step 5: High-durability stdlib semantic edit
    g.set_input(
        "std/prelude.gift",
        "type Int = BuiltinInt; type Bool = BuiltinBool",
        Durability::High,
    )
    .unwrap();
    assert_matches_from_scratch(&mut g, "semantic_edit_stdlib");

    // Step 6: Tombstone override + evict payloads
    g.set_payload(
        "src/override.gift",
        ReclaimablePayload {
            ast_summary: "FnDecl(patch)".to_owned(),
            smt_facts: vec!["patch() == 7".to_owned()],
            semantic_hash: canonical_semantic_hash("fn patch() -> Int { 7 }"),
        },
    )
    .unwrap();
    g.tombstone_input("src/override.gift").unwrap();
    assert_eq!(g.evict_tombstoned_payloads(), 1);
    assert_matches_from_scratch(&mut g, "tombstone_override");

    // Step 7: Tombstone app.gift as well
    g.tombstone_input("src/app.gift").unwrap();
    assert_matches_from_scratch(&mut g, "tombstone_app");
}

#[test]
fn gate24_durability_high_fast_path_unaffected_by_low_edits() {
    let mut g = IncrementalCausalGraph::new();
    g.set_input("std/prelude.gift", "type Int = BuiltinInt", Durability::High)
        .unwrap();
    g.set_input("src/app.gift", "const X = 1", Durability::Low)
        .unwrap();

    let mut std_calls = 0usize;
    let (h1, hit1) = g.eval_or_reuse("q:std", |ctx| {
        std_calls += 1;
        stdlib_fingerprint(ctx)
    });
    assert_eq!(hit1, CacheHitKind::Recomputed);
    assert_eq!(std_calls, 1);
    assert_eq!(g.query_entry("q:std").unwrap().durability, Durability::High);

    // Semantic edit on Low-durability user file must NOT advance High-durability change revision.
    let high_before = g.last_changed_rev(Durability::High);
    g.set_input("src/app.gift", "const X = 999", Durability::Low)
        .unwrap();
    assert_eq!(g.last_changed_rev(Durability::High), high_before);

    let (h2, hit2) = g.eval_or_reuse("q:std", |ctx| {
        std_calls += 1;
        stdlib_fingerprint(ctx)
    });
    assert_eq!(hit2, CacheHitKind::EarlyCutoff);
    assert_eq!(std_calls, 1, "High-durability query must skip recomputation on Low edits");
    assert_eq!(h2, h1);
}
