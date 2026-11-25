//! Gate 22: Gift v1.0 Refinement Type Elimination & Witness/Overflow VC Generator
//! Adversarial Verification Suite.

use gift_author_kernel::refinement_elim::{
    BaseRefinedKind, I64_MAX_I128, I64_MIN_I128, M0InvariantKind, REFINEMENT_ELIM_SCHEMA,
    RefinedTypeSpec, RefinementError, RefinementPred, eliminate_and_verify_refinement,
};
use gift_author_kernel::smt_solver::RelOp;

#[test]
fn gate22_valid_positive_money_cents_with_witness_lowers_to_m0_invariants() {
    let spec = RefinedTypeSpec {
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
        witness_value: Some(100),
    };

    let report = match eliminate_and_verify_refinement(&spec) {
        Ok(r) => r,
        Err(e) => panic!("expected valid MoneyCents refinement, got error: {e}"),
    };

    assert_eq!(report.schema, REFINEMENT_ELIM_SCHEMA);
    assert_eq!(report.type_name, "MoneyCents");
    assert_eq!(report.erased_base_type, "i64");
    assert!(report.overflow_vc_passed);
    assert!(report.explicit_witness_verified);
    assert_eq!(report.witness_model.get("cents"), Some(&100));

    // Verify pure M0 invariant clauses were emitted for both bounds plus i64 overflow guard.
    assert!(report.m0_clauses.iter().any(|c| matches!(
        &c.kind,
        M0InvariantKind::IntBound { var, op: RelOp::Gt, bound: 0 } if var == "cents"
    )));
    assert!(report.m0_clauses.iter().any(|c| matches!(
        &c.kind,
        M0InvariantKind::IntBound { var, op: RelOp::Le, bound: 1_000_000_000 } if var == "cents"
    )));
    assert!(report.m0_clauses.iter().any(|c| matches!(
        &c.kind,
        M0InvariantKind::I64OverflowGuard { var, .. } if var == "cents"
    )));
    assert!(report.smtlib2_vc.contains("(set-logic QF_LIA)"));
}

#[test]
fn gate22_rejects_invalid_explicit_witness_for_money_cents() {
    let spec = RefinedTypeSpec {
        name: "MoneyCents".to_owned(),
        base: BaseRefinedKind::I64,
        predicates: vec![RefinementPred::BoundedInt {
            var: "cents".to_owned(),
            op: RelOp::Gt,
            bound: 0,
        }],
        witness_value: Some(0),
    };

    match eliminate_and_verify_refinement(&spec) {
        Err(RefinementError::WitnessRejected {
            type_name,
            witness_value,
            mus_ids,
            ..
        }) => {
            assert_eq!(type_name, "MoneyCents");
            assert_eq!(witness_value, 0);
            assert!(!mus_ids.is_empty());
        }
        other => panic!("expected WitnessRejected for cents == 0, got {other:?}"),
    }
}

#[test]
fn gate22_rejects_vacuous_empty_refinement_type() {
    // Contradictory bounds: x > 10 && x < 5 has no integer witness.
    let spec = RefinedTypeSpec {
        name: "ImpossibleRange".to_owned(),
        base: BaseRefinedKind::I64,
        predicates: vec![
            RefinementPred::BoundedInt {
                var: "x".to_owned(),
                op: RelOp::Gt,
                bound: 10,
            },
            RefinementPred::BoundedInt {
                var: "x".to_owned(),
                op: RelOp::Lt,
                bound: 5,
            },
        ],
        witness_value: None,
    };

    match eliminate_and_verify_refinement(&spec) {
        Err(RefinementError::VacuousRefinement {
            type_name, mus_ids, ..
        }) => {
            assert_eq!(type_name, "ImpossibleRange");
            assert!(
                mus_ids.len() >= 2,
                "expected MUS to isolate conflicting predicates, got {mus_ids:?}"
            );
        }
        other => panic!("expected VacuousRefinement for x > 10 && x < 5, got {other:?}"),
    }
}

#[test]
fn gate22_rejects_forbidden_nonlinear_quantifier_and_set_algebra_fragments() {
    let nonlinear = RefinedTypeSpec {
        name: "AreaBounds".to_owned(),
        base: BaseRefinedKind::I64,
        predicates: vec![RefinementPred::NonlinearMul {
            lhs_var: "width".to_owned(),
            rhs_var: "height".to_owned(),
        }],
        witness_value: None,
    };

    match eliminate_and_verify_refinement(&nonlinear) {
        Err(RefinementError::ForbiddenFragment { construct, .. }) => {
            assert_eq!(construct, "NonlinearMul");
        }
        other => panic!("expected ForbiddenFragment(NonlinearMul), got {other:?}"),
    }

    let quantifier = RefinedTypeSpec {
        name: "SortedSeq".to_owned(),
        base: BaseRefinedKind::BoundedSeq {
            len_var: "seq_len".to_owned(),
        },
        predicates: vec![RefinementPred::Quantifier {
            binder: "i".to_owned(),
            body_summary: "forall i. seq[i] <= seq[i+1]".to_owned(),
        }],
        witness_value: None,
    };

    match eliminate_and_verify_refinement(&quantifier) {
        Err(RefinementError::ForbiddenFragment { construct, .. }) => {
            assert_eq!(construct, "Quantifier");
        }
        other => panic!("expected ForbiddenFragment(Quantifier), got {other:?}"),
    }

    let set_alg = RefinedTypeSpec {
        name: "DisjointSet".to_owned(),
        base: BaseRefinedKind::I64,
        predicates: vec![RefinementPred::TrueSetAlgebra {
            expr_summary: "A intersect B == empty".to_owned(),
        }],
        witness_value: None,
    };

    match eliminate_and_verify_refinement(&set_alg) {
        Err(RefinementError::ForbiddenFragment { construct, .. }) => {
            assert_eq!(construct, "TrueSetAlgebra");
        }
        other => panic!("expected ForbiddenFragment(TrueSetAlgebra), got {other:?}"),
    }
}

#[test]
fn gate22_rejects_i64_overflow_and_underflow_bounds() {
    let overflow_hi = RefinedTypeSpec {
        name: "TooLargeInt".to_owned(),
        base: BaseRefinedKind::I64,
        predicates: vec![RefinementPred::BoundedInt {
            var: "amount".to_owned(),
            op: RelOp::Le,
            bound: I64_MAX_I128 + 1,
        }],
        witness_value: None,
    };

    match eliminate_and_verify_refinement(&overflow_hi) {
        Err(RefinementError::I64OverflowVcFailed { variable, .. }) => {
            assert_eq!(variable, "amount");
        }
        other => panic!("expected I64OverflowVcFailed for i64::MAX + 1, got {other:?}"),
    }

    let underflow_lo = RefinedTypeSpec {
        name: "TooSmallInt".to_owned(),
        base: BaseRefinedKind::I64,
        predicates: vec![RefinementPred::BoundedInt {
            var: "delta".to_owned(),
            op: RelOp::Ge,
            bound: I64_MIN_I128 - 1,
        }],
        witness_value: None,
    };

    match eliminate_and_verify_refinement(&underflow_lo) {
        Err(RefinementError::I64OverflowVcFailed { variable, .. }) => {
            assert_eq!(variable, "delta");
        }
        other => panic!("expected I64OverflowVcFailed for i64::MIN - 1, got {other:?}"),
    }

    let strict_max = RefinedTypeSpec {
        name: "StrictAboveMax".to_owned(),
        base: BaseRefinedKind::I64,
        predicates: vec![RefinementPred::BoundedInt {
            var: "top".to_owned(),
            op: RelOp::Gt,
            bound: I64_MAX_I128,
        }],
        witness_value: None,
    };

    match eliminate_and_verify_refinement(&strict_max) {
        Err(RefinementError::I64OverflowVcFailed { variable, .. }) => {
            assert_eq!(variable, "top");
        }
        other => panic!("expected I64OverflowVcFailed for top > i64::MAX, got {other:?}"),
    }
}

#[test]
fn gate22_linear_conservation_and_ghost_cardinality_succeed() {
    let spec = RefinedTypeSpec {
        name: "BoundedLedgerBatch".to_owned(),
        base: BaseRefinedKind::BoundedSeq {
            len_var: "entries_len".to_owned(),
        },
        predicates: vec![
            RefinementPred::GhostCardinality {
                seq_var: "entries".to_owned(),
                op: RelOp::Le,
                bound: 256,
            },
            RefinementPred::BoundedInt {
                var: "debit_total".to_owned(),
                op: RelOp::Ge,
                bound: 0,
            },
            RefinementPred::BoundedInt {
                var: "credit_total".to_owned(),
                op: RelOp::Ge,
                bound: 0,
            },
            RefinementPred::LinearConservation {
                lhs_var: "debit_total".to_owned(),
                rhs_var: "credit_total".to_owned(),
                max_diff: 0,
            },
        ],
        witness_value: Some(4),
    };

    let report = match eliminate_and_verify_refinement(&spec) {
        Ok(r) => r,
        Err(e) => panic!("expected valid BoundedLedgerBatch refinement, got error: {e}"),
    };

    assert_eq!(report.erased_base_type, "BoundedSeq");
    assert!(report.overflow_vc_passed);
    assert!(report.explicit_witness_verified);
    assert_eq!(report.witness_model.get("entries_len"), Some(&4));
    assert!(report.m0_clauses.iter().any(|c| matches!(
        &c.kind,
        M0InvariantKind::LinearConservation { lhs_var, rhs_var, max_diff: 0 }
            if lhs_var == "debit_total" && rhs_var == "credit_total"
    )));
    assert!(report.m0_clauses.iter().any(|c| matches!(
        &c.kind,
        M0InvariantKind::GhostCardinality { len_var, op: RelOp::Le, bound: 256 }
            if len_var == "entries_len"
    )));
}
