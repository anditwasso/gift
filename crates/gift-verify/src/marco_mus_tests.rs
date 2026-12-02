// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `marco_mus`.

use super::*;

fn make_oracle(entries: &[(u32, LinearConstraint)]) -> BuiltinLinearOracle {
    let mut oracle = BuiltinLinearOracle::new();
    for &(id, c) in entries {
        oracle.insert(ConstraintId(id), c);
    }
    oracle
}

#[test]
fn marco_extracts_exact_minimal_muses_and_msses() {
    let mut oracle = make_oracle(&[
        (0, LinearConstraint::LowerBound { var: 0, min: 10 }),
        (1, LinearConstraint::UpperBound { var: 0, max: 5 }),
        (
            2,
            LinearConstraint::DiffLe {
                lhs: 1,
                rhs: 2,
                bound: -1,
            },
        ),
        (
            3,
            LinearConstraint::DiffLe {
                lhs: 2,
                rhs: 1,
                bound: 0,
            },
        ),
        (4, LinearConstraint::LowerBound { var: 3, min: 0 }),
        (
            5,
            LinearConstraint::BoolLit {
                var: 10,
                positive: true,
            },
        ),
    ]);
    let ids = oracle.constraint_ids();
    let mut budget = VerifyBudget::tier1_default();
    let enumerator = MarcoEnumerator::new(MarcoConfig {
        max_mus: 10,
        max_mss: 16,
        prefer_maximal_seeds: true,
    });
    let result = enumerator.enumerate(&ids, &mut oracle, &mut budget);
    assert_eq!(result.status, MarcoStatus::Complete);
    assert_eq!(result.muses.len(), 2);
    assert!(
        result
            .muses
            .contains(&vec![ConstraintId(0), ConstraintId(1)])
    );
    assert!(
        result
            .muses
            .contains(&vec![ConstraintId(2), ConstraintId(3)])
    );

    for mus in &result.muses {
        assert!(!oracle.is_sat(mus, &mut budget).expect("oracle"));
        for drop_idx in 0..mus.len() {
            let mut sub = mus.clone();
            sub.remove(drop_idx);
            assert!(
                oracle.is_sat(&sub, &mut budget).expect("oracle"),
                "MUS {mus:?} was not minimal"
            );
        }
    }
    assert_eq!(result.msses.len(), 4);
    for mss in &result.msses {
        assert_eq!(mss.len(), 4);
        assert!(oracle.is_sat(mss, &mut budget).expect("oracle"));
    }
}

#[test]
fn marco_respects_max_mus_and_budget() {
    let mut oracle = BuiltinLinearOracle::new();
    for k in 0..4u32 {
        oracle.insert(
            ConstraintId(k * 2),
            LinearConstraint::BoolLit {
                var: k,
                positive: true,
            },
        );
        oracle.insert(
            ConstraintId(k * 2 + 1),
            LinearConstraint::BoolLit {
                var: k,
                positive: false,
            },
        );
    }
    let ids = oracle.constraint_ids();
    let default_enum = MarcoEnumerator::default();
    let res = default_enum.enumerate(&ids, &mut oracle, &mut VerifyBudget::tier1_default());
    assert_eq!(res.status, MarcoStatus::LimitReached);
    assert_eq!(res.muses.len(), 3);

    let res_tiny = default_enum.enumerate(&ids, &mut oracle, &mut VerifyBudget::new(5, 5));
    assert!(matches!(res_tiny.status, MarcoStatus::BudgetExhausted(_)));
}

#[test]
fn quickxplain_shrinks_single_core_on_overconstrained_set() {
    let mut oracle = make_oracle(&[
        (10, LinearConstraint::LowerBound { var: 0, min: 0 }),
        (11, LinearConstraint::UpperBound { var: 0, max: 100 }),
        (
            12,
            LinearConstraint::DiffLe {
                lhs: 0,
                rhs: 1,
                bound: -1,
            },
        ),
        (
            13,
            LinearConstraint::DiffLe {
                lhs: 1,
                rhs: 2,
                bound: -1,
            },
        ),
        (
            14,
            LinearConstraint::DiffLe {
                lhs: 2,
                rhs: 0,
                bound: 0,
            },
        ),
        (15, LinearConstraint::LowerBound { var: 9, min: 42 }),
    ]);
    let ids = oracle.constraint_ids();
    let mus = quickxplain(&ids, &mut oracle, &mut VerifyBudget::tier1_default())
        .expect("within budget")
        .expect("unsat core");
    assert_eq!(
        mus,
        vec![ConstraintId(12), ConstraintId(13), ConstraintId(14)]
    );
}
