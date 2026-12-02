// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `jump_table_match`.

use super::*;

fn row(pats: &[Option<i64>], arm: usize) -> PatternRow {
    PatternRow::new(
        pats.iter()
            .map(|p| p.map_or(Pattern::Wildcard, Pattern::Tag))
            .collect(),
        arm,
    )
}

fn reference_match(matrix: &[PatternRow], scrutinees: &[i64]) -> Option<usize> {
    matrix.iter().find_map(|r| {
        r.patterns
            .iter()
            .zip(scrutinees)
            .all(|(&p, &v)| p == Pattern::Wildcard || p == Pattern::Tag(v))
            .then_some(r.arm)
    })
}

#[test]
fn dense_jump_table_contiguous_zero_to_seven() {
    let arms: Vec<(i64, u32)> = (0..=7).map(|d| (d, (d as u32) + 10)).collect();
    let plan = plan_switch_lowering(&arms, 99);
    assert_eq!(
        (plan.arm_count, plan.density_bps, plan.worst_case_depth),
        (8, 10_000, 1)
    );
    assert_eq!(
        plan.strategy,
        SwitchStrategy::JumpTable {
            base: 0,
            len: 8,
            table: vec![10, 11, 12, 13, 14, 15, 16, 17]
        }
    );
    for d in -2..=10 {
        assert_eq!(
            plan.eval(d),
            if (0..=7).contains(&d) {
                (d as u32) + 10
            } else {
                99
            }
        );
    }
}

#[test]
fn dense_jump_table_with_gaps_at_exact_threshold() {
    let arms = [(0, 1), (3, 2), (6, 3), (9, 4)];
    let plan = plan_switch_lowering(&arms, 77);
    assert_eq!((plan.density_bps, plan.worst_case_depth), (4_000, 1));
    assert_eq!(
        plan.strategy,
        SwitchStrategy::JumpTable {
            base: 0,
            len: 10,
            table: vec![1, 77, 77, 2, 77, 77, 3, 77, 77, 4]
        }
    );
    for d in -1..=11 {
        assert_eq!(
            plan.eval(d),
            arms.iter().find(|&&(k, _)| k == d).map_or(77, |&(_, b)| b)
        );
    }
}

#[test]
fn sparse_arms_lower_to_balanced_binary_tree() {
    let arms = [
        (1, 10),
        (1_000, 20),
        (1_000_000, 30),
        (1_000_000_000, 40),
        (2_000_000_000, 50),
        (3_000_000_000, 60),
        (4_000_000_000, 70),
        (5_000_000_000, 80),
    ];
    let plan = plan_switch_lowering(&arms, 999);
    assert_eq!((plan.arm_count, plan.worst_case_depth), (8, 4));
    assert!(plan.density_bps < MIN_JUMP_TABLE_DENSITY_BPS);
    assert!(matches!(
        plan.strategy,
        SwitchStrategy::BalancedBinaryTree { .. }
    ));
    for &(disc, target) in &arms {
        assert_eq!(
            (plan.eval(disc), plan.eval(disc - 1), plan.eval(disc + 1)),
            (target, 999, 999)
        );
    }
    assert_eq!((plan.eval(i64::MIN), plan.eval(i64::MAX)), (999, 999));
}

#[test]
fn tiny_arm_sets_lower_to_linear_chain() {
    let empty = plan_switch_lowering(&[], 42);
    assert_eq!(
        (empty.worst_case_depth, empty.density_bps, empty.eval(0)),
        (0, 0, 42)
    );
    assert!(matches!(empty.strategy, SwitchStrategy::LinearChain { .. }));

    let three = plan_switch_lowering(&[(10, 1), (20, 2), (30, 3)], 42);
    assert_eq!(three.worst_case_depth, 3);
    assert_eq!(
        three.strategy,
        SwitchStrategy::LinearChain {
            arms: vec![(10, 1), (20, 2), (30, 3)]
        }
    );
    assert_eq!(
        (
            three.eval(10),
            three.eval(20),
            three.eval(30),
            three.eval(15)
        ),
        (1, 2, 3, 42)
    );
}

#[test]
fn mixed_dense_cluster_and_sparse_outliers() {
    let arms = [
        (-1_000_000, 1),
        (10, 10),
        (11, 11),
        (12, 12),
        (13, 13),
        (14, 14),
        (15, 15),
        (1_000_000, 2),
    ];
    let plan = plan_switch_lowering(&arms, 0);
    assert!(matches!(
        plan.strategy,
        SwitchStrategy::BalancedBinaryTree { .. }
    ));
    assert!(plan.worst_case_depth <= 3);

    fn has_jt(s: &SwitchStrategy, want_base: i64, want_len: usize) -> bool {
        match s {
            SwitchStrategy::JumpTable { base, len, .. } => *base == want_base && *len == want_len,
            SwitchStrategy::BalancedBinaryTree {
                less,
                greater_or_equal,
                ..
            } => has_jt(less, want_base, want_len) || has_jt(greater_or_equal, want_base, want_len),
            SwitchStrategy::LinearChain { .. } => false,
        }
    }
    assert!(has_jt(&plan.strategy, 10, 6));
    for &(disc, target) in &arms {
        assert_eq!(plan.eval(disc), target);
    }
    assert_eq!((plan.eval(9), plan.eval(16), plan.eval(0)), (0, 0, 0));
}

#[test]
fn i128_overflow_safe_density_across_full_i64_range() {
    assert_eq!(
        (
            compute_density_bps(2, i64::MIN, i64::MAX),
            compute_density_bps(0, 0, 10),
            compute_density_bps(4, 10, 5)
        ),
        (0, 0, 0)
    );
    let plan = plan_switch_lowering(&[(i64::MIN, 1), (-1, 2), (0, 3), (i64::MAX, 4)], 9);
    assert_eq!(plan.density_bps, 0);
    assert!(matches!(
        plan.strategy,
        SwitchStrategy::BalancedBinaryTree { .. }
    ));
    for (d, want) in [
        (i64::MIN, 1),
        (i64::MIN + 1, 9),
        (-1, 2),
        (0, 3),
        (1, 9),
        (i64::MAX - 1, 9),
        (i64::MAX, 4),
    ] {
        assert_eq!(plan.eval(d), want);
    }
}

#[test]
fn maranget_necessity_selects_highest_score_column() {
    let matrix = vec![
        row(&[None, Some(1), Some(10)], 0),
        row(&[Some(7), Some(2), None], 1),
        row(&[None, Some(3), Some(20)], 2),
        row(&[None, None, None], 3),
    ];
    let tree = compile_decision_tree(matrix.clone());
    assert!(!tree.has_redundant_tests() && tree.max_depth() <= 2);
    assert!(matches!(tree, DecisionTree::Switch { col: 1, .. }));
    for c0 in [0, 7] {
        for c1 in [0, 1, 2, 3] {
            for c2 in [0, 10, 20] {
                assert_eq!(
                    tree.eval(&[c0, c1, c2]),
                    reference_match(&matrix, &[c0, c1, c2])
                );
            }
        }
    }
}

#[test]
fn maranget_tie_breaks_deterministically_by_leftmost_column() {
    let matrix = vec![row(&[Some(1), Some(10)], 0), row(&[Some(2), Some(20)], 1)];
    let tree = compile_decision_tree(matrix.clone());
    assert!(!tree.has_redundant_tests() && matches!(tree, DecisionTree::Switch { col: 0, .. }));
    for c0 in [0, 1, 2] {
        for c1 in [0, 10, 20] {
            assert_eq!(tree.eval(&[c0, c1]), reference_match(&matrix, &[c0, c1]));
        }
    }
}

#[test]
fn maranget_empty_and_non_exhaustive_and_compacted_trees() {
    assert_eq!(compile_decision_tree(Vec::new()), DecisionTree::Fail);
    let compacted = compile_decision_tree(vec![row(&[Some(1), None], 0), row(&[None, None], 0)]);
    assert_eq!(
        (compacted.node_count(), compacted),
        (1, DecisionTree::Leaf(0))
    );

    let tree = compile_decision_tree(vec![
        row(&[Some(1), Some(1)], 10),
        row(&[Some(2), None], 20),
    ]);
    assert!(!tree.has_redundant_tests());
    for (input, want) in [
        ([1, 1], Some(10)),
        ([1, 2], None),
        ([2, 99], Some(20)),
        ([3, 1], None),
    ] {
        assert_eq!(tree.eval(&input), want);
    }
}
