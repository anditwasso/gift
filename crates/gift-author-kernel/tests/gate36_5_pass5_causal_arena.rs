#![forbid(unsafe_code)]
//! Gate 36.5 Integration Tests:
//! - Zero-ABA generational `GenArena<T>` / `GenKey` stale-key rejection across
//!   repeated slot recycling and reallocations (Lean 4 `Gift12.ArenaABA`)
//! - Pass-5 glitch-free single-pass topological `CausalUiDag` diamond evaluation
//!   (`eval_counts[D] == 1` per transaction, zero transient glitches, topological
//!   order independence, and cycle rejection; Lean 4 `Gift12.CausalUI`)

use std::collections::BTreeMap;

use gift_author_kernel::pass5_causal_ui::{
    CausalDagError, CausalUiDag, DerivedOp, GenArena, GenKey,
};

#[test]
fn gate36_5_gen_arena_zero_aba_rejects_stale_keys_across_reallocs() {
    let mut arena: GenArena<String> = GenArena::new();

    // Fresh allocation at slot 0, gen 0.
    let k0 = arena.alloc("gen0_alpha".to_string());
    assert_eq!(k0, GenKey::new(0, 0));
    assert_eq!(arena.get(k0).map(String::as_str), Some("gen0_alpha"));
    assert!(arena.is_live(k0));
    assert_eq!(arena.live_count(), 1);

    // Free k0 -> advances slot 0 generation to 1 and queues slot 0 for recycling.
    assert_eq!(arena.free(k0).as_deref(), Some("gen0_alpha"));
    assert_eq!(arena.get(k0), None);
    assert!(!arena.is_live(k0));
    assert_eq!(arena.slot_gen(0), Some(1));
    assert_eq!(arena.live_count(), 0);
    assert_eq!(arena.free_slot_count(), 1);

    // Double-free of stale key k0 is a pure no-op (must NOT advance gen again).
    assert_eq!(arena.free(k0), None);
    assert_eq!(arena.slot_gen(0), Some(1));

    // Reallocate into recycled slot 0 -> same idx, strictly greater gen, zero ABA.
    let k1 = arena.alloc("gen1_beta".to_string());
    assert_eq!(k1.idx, k0.idx);
    assert!(k1.generation() > k0.generation());
    assert_eq!(k1, GenKey::new(0, 1));
    assert_ne!(k1, k0);
    assert_eq!(arena.slot_count(), 1);
    assert_eq!(arena.get(k1).map(String::as_str), Some("gen1_beta"));
    assert_eq!(arena.get(k0), None);

    // Stale free of k0 while slot 0 is occupied by k1 MUST NOT disturb k1.
    assert_eq!(arena.free(k0), None);
    assert_eq!(arena.get(k1).map(String::as_str), Some("gen1_beta"));

    // Stress across 16 consecutive free/realloc cycles on slot 0: every historical
    // stale key must remain rejected with `None`.
    let mut stale_keys = vec![k0];
    let mut current = k1;
    for cycle in 2_u64..=17_u64 {
        let old = current;
        assert!(arena.free(old).is_some());
        stale_keys.push(old);

        let payload = format!("gen{cycle}_payload");
        let next = arena.alloc(payload.clone());
        assert_eq!(next.idx, 0);
        assert_eq!(next.generation(), cycle);
        assert_eq!(arena.slot_count(), 1);
        assert_eq!(arena.get(next), Some(&payload));

        for &stale in &stale_keys {
            assert_eq!(
                arena.get(stale),
                None,
                "stale key {stale:?} must be rejected at cycle {cycle}"
            );
            assert!(!arena.is_live(stale));
        }
        current = next;
    }
}

#[test]
fn gate36_5_gen_arena_free_non_interference_and_typed_key_parity() {
    let mut arena: GenArena<i64> = GenArena::new();

    let ka = arena.alloc_typed(100);
    let kb = arena.alloc_typed(200);
    let kc = arena.alloc_typed(300);

    assert_eq!(ka.idx(), 0);
    assert_eq!(kb.idx(), 1);
    assert_eq!(kc.idx(), 2);

    // Freeing middle slot kb must not disturb ka or kc (Lean Theorem 6).
    assert_eq!(arena.free_typed(kb), Some(200));
    assert_eq!(arena.get_typed(ka), Some(&100));
    assert_eq!(arena.get_typed(kb), None);
    assert_eq!(arena.get_typed(kc), Some(&300));

    // Explicit realloc_slot reuses slot 1 with incremented gen = 1.
    let kb_new = arena
        .realloc_slot(1, 250)
        .expect("freed slot 1 must be reallocatable");
    assert_eq!(kb_new, GenKey::new(1, 1));
    assert_eq!(arena.get(kb_new), Some(&250));
    assert_eq!(arena.get_typed(kb), None);
    assert_eq!(arena.get_typed(ka), Some(&100));
    assert_eq!(arena.get_typed(kc), Some(&300));
}

#[test]
fn gate36_5_causal_ui_diamond_dag_single_pass_glitch_free() {
    // Canonical diamond graph: A -> B (A + 1), A -> C (2 * A), (B, C) -> D (B + C)
    const A: usize = 0;
    const B: usize = 1;
    const C: usize = 2;
    const D: usize = 3;

    let mut dag = CausalUiDag::diamond(A, B, C, D, 1).expect("valid diamond DAG");

    // Transaction 1: A = 1 -> B = 2, C = 2, D = 4
    let mut tx1 = BTreeMap::new();
    tx1.insert(A, 1);
    let r1 = dag.eval_transaction(&tx1).expect("tx1 succeeds");

    assert_eq!(r1.ranks.get(&A), Some(&0));
    assert_eq!(r1.ranks.get(&B), Some(&1));
    assert_eq!(r1.ranks.get(&C), Some(&1));
    assert_eq!(r1.ranks.get(&D), Some(&2));
    assert_eq!(r1.state.get(&A), Some(&1));
    assert_eq!(r1.state.get(&B), Some(&2));
    assert_eq!(r1.state.get(&C), Some(&2));
    assert_eq!(r1.state.get(&D), Some(&4));
    assert_eq!(r1.eval_counts.get(&A), None);
    assert_eq!(r1.eval_counts.get(&B), Some(&1));
    assert_eq!(r1.eval_counts.get(&C), Some(&1));
    assert_eq!(r1.eval_counts.get(&D), Some(&1));
    assert_eq!(r1.eval_trace, vec![B, C, D]);
    assert_eq!(r1.observed_values.get(&D), Some(&vec![4]));
    assert!(dag.is_glitch_free(&tx1, &r1.state));

    // Transaction 2: A = 10 -> B = 11, C = 20, D = 31.
    // A naive push-based engine would evaluate D twice and observe a glitched
    // intermediate value (11 + 2 = 13 or 2 + 20 = 22). Topological Pass-5 evaluates
    // D exactly once (`eval_counts[D] == 1`) and observes only `[31]`.
    let mut tx2 = BTreeMap::new();
    tx2.insert(A, 10);
    let r2 = dag.eval_transaction(&tx2).expect("tx2 succeeds");

    assert_eq!(r2.state.get(&A), Some(&10));
    assert_eq!(r2.state.get(&B), Some(&11));
    assert_eq!(r2.state.get(&C), Some(&20));
    assert_eq!(r2.state.get(&D), Some(&31));
    assert_eq!(r2.eval_counts.get(&D), Some(&1));
    assert_eq!(r2.eval_counts.get(&B), Some(&1));
    assert_eq!(r2.eval_counts.get(&C), Some(&1));
    assert_eq!(r2.eval_trace.len(), 3);
    assert_eq!(r2.observed_values.get(&D), Some(&vec![31]));
    assert!(dag.is_glitch_free(&tx2, &r2.state));
}

#[test]
fn gate36_5_causal_ui_diamond_zero_transient_glitch_invariant() {
    // Glitch-detector diamond: B = A, C = A, D = B - C (invariant: D == 0 always).
    const A: usize = 10;
    const B: usize = 11;
    const C: usize = 12;
    const D: usize = 13;

    let mut dag = CausalUiDag::new();
    dag.add_input(A, 0).expect("add A");
    dag.add_derived(B, DerivedOp::Identity(A)).expect("add B");
    dag.add_derived(C, DerivedOp::Identity(A)).expect("add C");
    dag.add_derived(D, DerivedOp::Diff { lhs: B, rhs: C })
        .expect("add D");

    for next_a in [5_i64, 42, -17, 1_000_000, 0] {
        let mut updates = BTreeMap::new();
        updates.insert(A, next_a);
        let report = dag.eval_transaction(&updates).expect("transaction succeeds");

        assert_eq!(report.eval_counts.get(&D), Some(&1));
        assert_eq!(
            report.observed_values.get(&D),
            Some(&vec![0]),
            "D must never observe a non-zero transient glitch when A = {next_a}"
        );
        assert!(dag.is_glitch_free(&updates, &report.state));
    }
}

#[test]
fn gate36_5_causal_ui_topological_order_independence_and_cycle_rejection() {
    const A: usize = 0;
    const B: usize = 1;
    const C: usize = 2;
    const D: usize = 3;

    let dag = CausalUiDag::diamond(A, B, C, D, 7).expect("valid diamond");
    let mut updates = BTreeMap::new();
    updates.insert(A, 25);

    // Both `[B, C, D]` and `[C, B, D]` are valid RankSorted topological orders
    // and must compute the exact same unique fixpoint state (Lean Corollary
    // `evalTopo_order_independent`).
    let r_bcd = dag
        .eval_with_order(&updates, &[B, C, D])
        .expect("order [B, C, D] valid");
    let r_cbd = dag
        .eval_with_order(&updates, &[C, B, D])
        .expect("order [C, B, D] valid");
    assert_eq!(r_bcd.state, r_cbd.state);
    assert_eq!(r_bcd.state.get(&D), Some(&76)); // (25 + 1) + (2 * 25) = 76
    assert_eq!(r_bcd.eval_counts.get(&D), Some(&1));
    assert_eq!(r_cbd.eval_counts.get(&D), Some(&1));

    // Rank-inverted order `[D, B, C]` must be rejected.
    assert!(matches!(
        dag.eval_with_order(&updates, &[D, B, C]),
        Err(CausalDagError::InvalidTopoOrder(_))
    ));

    // Cyclic graph must be rejected by topological rank computation.
    let mut cyclic = CausalUiDag::new();
    cyclic.add_derived(1, DerivedOp::Identity(2)).expect("add 1");
    cyclic.add_derived(2, DerivedOp::Identity(1)).expect("add 2");
    assert!(matches!(
        cyclic.compute_ranks(),
        Err(CausalDagError::CycleDetected { .. })
    ));
}
