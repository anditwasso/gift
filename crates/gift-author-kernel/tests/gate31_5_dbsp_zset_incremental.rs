#![forbid(unsafe_code)]
//! Gate 31.5 Integration Tests: DBSP ℤ-Set Incremental View Maintenance Engine.
//!
//! 1:1 aligned with Lean 4 formal proofs in `Gift25_DbspIncrementalViewZSet.lean`:
//! - Canonical zero-weight pruning & Abelian Group laws (`zset_abelian_group`)
//! - ℤ-Module laws (`zset_module_laws`)
//! - Fundamental Theorem of DBSP Part 1: `integ_stream(&diff_stream(&s)) == s`
//! - Fundamental Theorem of DBSP Part 2: `diff_stream(&integ_stream(&s)) == s`
//! - Linear Incrementalization Theorem: `diff_stream(filter(s)) == filter(diff_stream(s))`
//! - End-to-end IVM reconstruction & composed linear pipelines (`filter`, `map`, `scale`)

use gift_author_kernel::dbsp_zset::{
    ZSet, delay_stream, diff_stream, filter_stream, integ_stream, lift_stream, map_stream,
    scale_stream,
};

fn sample_state_stream() -> Vec<ZSet<String>> {
    vec![
        // t = 0: initial snapshot
        ZSet::from_entries([
            ("acct:alice".to_string(), 2),
            ("acct:bob".to_string(), 1),
            ("sys:audit".to_string(), 4),
        ]),
        // t = 1: alice drops to 1, bob deleted (0), charlie inserted, sys:audit unchanged
        ZSet::from_entries([
            ("acct:alice".to_string(), 1),
            ("acct:charlie".to_string(), 3),
            ("sys:audit".to_string(), 4),
        ]),
        // t = 2: all accounts emptied, negative adjustment on sys:audit
        ZSet::from_entries([("sys:audit".to_string(), -2)]),
        // t = 3: completely empty state
        ZSet::zero(),
        // t = 4: re-insertions and multi-weight updates
        ZSet::from_entries([
            ("acct:alice".to_string(), 5),
            ("acct:bob".to_string(), -1),
            ("sys:health".to_string(), 1),
        ]),
    ]
}

#[test]
fn gate31_5_canonical_zero_pruning_and_abelian_group_laws() {
    let mut z = ZSet::zero();
    z.insert_weight("k1", 0);
    assert!(z.is_zero());
    assert_eq!(z.support_len(), 0);
    assert!(z.entries().is_empty());

    z.insert_weight("k1", 7);
    z.insert_weight("k1", -7);
    assert_eq!(z, ZSet::zero());
    assert_eq!(z.support_len(), 0);
    assert_eq!(z.weight(&"k1"), 0);

    let a = ZSet::from_entries([("a", 3), ("b", -2), ("c", 5)]);
    let b = ZSet::from_entries([("b", 2), ("c", -1), ("d", 4)]);
    let c = ZSet::from_entries([("a", -3), ("d", -4), ("e", 9)]);

    // Associativity: (a + b) + c == a + (b + c)
    assert_eq!(a.add(&b).add(&c), a.add(&b.add(&c)));
    // Commutativity: a + b == b + a
    assert_eq!(a.add(&b), b.add(&a));
    // Left and right identity: 0 + a == a == a + 0
    assert_eq!(ZSet::zero().add(&a), a);
    assert_eq!(a.add(&ZSet::zero()), a);
    // Left and right inverse: (-a) + a == 0 == a + (-a)
    assert_eq!(a.neg().add(&a), ZSet::zero());
    assert_eq!(a.add(&a.neg()), ZSet::zero());
    assert!(a.add(&a.neg()).entries().is_empty());

    // Subtraction laws
    assert_eq!(a.sub(&b), a.add(&b.neg()));
    assert_eq!(a.sub(&ZSet::zero()), a);
    assert_eq!(a.add(&b.sub(&a)), b);
    assert_eq!(a.add(&b).sub(&a), b);
}

#[test]
fn gate31_5_zset_module_laws() {
    let a = ZSet::from_entries([(1i64, 4), (2, -3), (3, 1)]);
    let b = ZSet::from_entries([(2i64, 3), (3, 2), (4, -5)]);

    assert_eq!(a.add(&b).scale(5), a.scale(5).add(&b.scale(5)));
    assert_eq!(a.scale(3 + (-7)), a.scale(3).add(&a.scale(-7)));
    assert_eq!(a.scale(3 * -4), a.scale(-4).scale(3));
    assert_eq!(a.scale(1), a);
    assert_eq!(a.scale(0), ZSet::zero());
    assert!(a.scale(0).entries().is_empty());
}

#[test]
fn gate31_5_fundamental_theorem_integ_diff_inverse() {
    let s = sample_state_stream();
    let deltas = diff_stream(&s);
    let reconstructed = integ_stream(&deltas);

    assert_eq!(reconstructed, s);

    // Verify delay relationship: diff(s)[t] == s[t] - delay(s)[t]
    let delayed = delay_stream(&s);
    for t in 0..s.len() {
        assert_eq!(deltas[t], s[t].sub(&delayed[t]));
    }

    // Empty stream edge case
    let empty: Vec<ZSet<String>> = Vec::new();
    assert_eq!(integ_stream(&diff_stream(&empty)), empty);
}

#[test]
fn gate31_5_fundamental_theorem_diff_integ_inverse() {
    let delta_stream = vec![
        ZSet::from_entries([("x", 10), ("y", -3)]),
        ZSet::from_entries([("x", -10), ("z", 4)]),
        ZSet::from_entries([("y", 3), ("z", -4)]),
        ZSet::zero(),
        ZSet::from_entries([("x", 1), ("w", -2)]),
    ];

    let integrated = integ_stream(&delta_stream);
    let rediffed = diff_stream(&integrated);

    assert_eq!(rediffed, delta_stream);
    // At t = 2, all weights cancelled out to canonical zero
    assert_eq!(integrated[2], ZSet::zero());
    assert!(integrated[2].entries().is_empty());

    // Empty stream edge case
    let empty: Vec<ZSet<&str>> = Vec::new();
    assert_eq!(diff_stream(&integ_stream(&empty)), empty);
}

#[test]
fn gate31_5_linear_incrementalization_filter() {
    let s = sample_state_stream();
    let is_acct = |k: &String| k.starts_with("acct:");

    // diff_stream(filter(s)) == filter(diff_stream(s))
    let lhs = diff_stream(&filter_stream(&s, is_acct));
    let rhs = filter_stream(&diff_stream(&s), is_acct);
    assert_eq!(lhs, rhs);

    // Also verify via explicit lift_stream
    let lhs_lifted = diff_stream(&lift_stream(&s, |z| z.filter(is_acct)));
    let rhs_lifted = lift_stream(&diff_stream(&s), |z| z.filter(is_acct));
    assert_eq!(lhs_lifted, rhs_lifted);
    assert_eq!(lhs, lhs_lifted);

    // End-to-end IVM reconstruction: integ(filter(diff(s))) == filter(s)
    let incremental_view = integ_stream(&rhs);
    let full_recomputed_view = filter_stream(&s, is_acct);
    assert_eq!(incremental_view, full_recomputed_view);
}

#[test]
fn gate31_5_linear_incrementalization_map_scale_and_pipeline() {
    let s = sample_state_stream();

    // Namespace projection ("acct:alice" -> "acct", "sys:audit" -> "sys")
    // exercises multi-key collision summation and zero cancellation.
    let namespace = |k: &String| k.split(':').next().unwrap_or("").to_string();
    let is_acct_or_audit = |k: &String| k.starts_with("acct:") || k == "sys:audit";

    // zMap linear incrementalization
    assert_eq!(
        diff_stream(&map_stream(&s, namespace)),
        map_stream(&diff_stream(&s), namespace)
    );
    assert_eq!(
        integ_stream(&map_stream(&diff_stream(&s), namespace)),
        map_stream(&s, namespace)
    );

    // zScale linear incrementalization
    assert_eq!(
        diff_stream(&scale_stream(&s, -3)),
        scale_stream(&diff_stream(&s), -3)
    );

    // Composed linear pipeline Q(z) = scale(map(filter(z)))
    let pipeline = |z: &ZSet<String>| z.filter(is_acct_or_audit).map(namespace).scale(2);
    let lhs = diff_stream(&lift_stream(&s, pipeline));
    let rhs = lift_stream(&diff_stream(&s), pipeline);
    assert_eq!(lhs, rhs);
    assert_eq!(integ_stream(&rhs), lift_stream(&s, pipeline));
}
