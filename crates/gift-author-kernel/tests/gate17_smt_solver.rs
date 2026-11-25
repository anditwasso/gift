//! Gate 17: Built-in Deterministic Linear Integer / Bellman-Ford / Boolean Auto-MUS Solver
//! & Standard `QF_LIA` SMT-LIB2 Exporter Adversarial Suite.

use gift_author_kernel::{
    smt_solver::{
        ConstraintPriority, LinearAtom, RelOp, SmtBudget, SmtConstraint, SmtVerdict,
        export_qf_lia_smtlib2, solve_with_mus, to_external_mus_conflict,
    },
};

fn hard(id: &str, atom: LinearAtom) -> SmtConstraint {
    SmtConstraint {
        id: id.to_owned(),
        label: id.to_owned(),
        priority: ConstraintPriority::Hard,
        atom,
    }
}

fn soft(id: &str, atom: LinearAtom) -> SmtConstraint {
    SmtConstraint {
        id: id.to_owned(),
        label: id.to_owned(),
        priority: ConstraintPriority::Soft,
        atom,
    }
}

#[test]
fn gate17_sat_linear_and_difference_constraints_produce_valid_model() {
    let constraints = vec![
        hard("c1", LinearAtom::Bound { var: "amount".into(), op: RelOp::Ge, value: 100 }),
        hard("c2", LinearAtom::Bound { var: "limit".into(), op: RelOp::Le, value: 500 }),
        // amount - limit <= -50  (amount <= limit - 50)
        hard("c3", LinearAtom::DiffLe { lhs: "amount".into(), rhs: "limit".into(), rhs_const: -50 }),
        hard("c4", LinearAtom::BoolLit { var: "kyc_ok".into(), expected: true }),
    ];

    let report = solve_with_mus(&constraints, SmtBudget::default());
    match &report.verdict {
        SmtVerdict::Sat { int_model, bool_model } => {
            let amount = int_model["amount"];
            let limit = int_model["limit"];
            assert!(amount >= 100);
            assert!(limit <= 500);
            assert!(amount - limit <= -50);
            assert_eq!(bool_model["kyc_ok"], true);
        }
        other => panic!("expected SAT, got {other:?}"),
    }

    // Standard QF_LIA SMT-LIB2 export verification
    assert!(report.smtlib2.contains("(set-logic QF_LIA)"));
    assert!(report.smtlib2.contains("(declare-const amount Int)"));
    assert!(report.smtlib2.contains("(declare-const kyc_ok Bool)"));
    assert!(report.smtlib2.contains("(check-sat)"));
    assert!(report.smtlib2.contains("(get-unsat-core)"));
}

#[test]
fn gate17_bellman_ford_negative_cycle_extracts_exact_mus_and_respects_r3_priority() {
    // Negative difference cycle among Hard constraints:
    // a - b <= -1  (a < b)
    // b - c <= -1  (b < c)
    // c - a <= -1  (c < a)
    // Plus unrelated noise & a Soft constraint that must NOT pollute the pure-Hard MUS.
    let constraints = vec![
        hard("h_ab", LinearAtom::DiffLe { lhs: "a".into(), rhs: "b".into(), rhs_const: -1 }),
        hard("h_bc", LinearAtom::DiffLe { lhs: "b".into(), rhs: "c".into(), rhs_const: -1 }),
        hard("h_ca", LinearAtom::DiffLe { lhs: "c".into(), rhs: "a".into(), rhs_const: -1 }),
        hard("h_noise", LinearAtom::Bound { var: "z".into(), op: RelOp::Ge, value: 0 }),
        soft("s_pref", LinearAtom::Bound { var: "z".into(), op: RelOp::Le, value: 10 }),
    ];

    let report = solve_with_mus(&constraints, SmtBudget::default());
    match &report.verdict {
        SmtVerdict::Unsat {
            mus_ids,
            mcs_soft_drop_candidates,
            has_hard_core,
            ..
        } => {
            assert_eq!(mus_ids, &vec!["h_ab".to_owned(), "h_bc".to_owned(), "h_ca".to_owned()]);
            assert!(mcs_soft_drop_candidates.is_empty());
            assert!(*has_hard_core);
        }
        other => panic!("expected UNSAT with exact 3-edge MUS, got {other:?}"),
    }

    let ext = to_external_mus_conflict(&report.verdict).expect("should bridge to ExternalMusConflict");
    assert_eq!(ext.mus_clause_ids, vec!["h_ab", "h_bc", "h_ca"]);
}

#[test]
fn gate17_hard_vs_soft_conflict_recommends_only_soft_mcs_drop() {
    let constraints = vec![
        hard("h_min_reserve", LinearAtom::Bound { var: "reserve".into(), op: RelOp::Ge, value: 1000 }),
        soft("s_low_reserve", LinearAtom::Bound { var: "reserve".into(), op: RelOp::Le, value: 500 }),
        hard("h_flag", LinearAtom::BoolLit { var: "active".into(), expected: true }),
    ];

    let report = solve_with_mus(&constraints, SmtBudget::default());
    match &report.verdict {
        SmtVerdict::Unsat {
            mus_ids,
            mcs_soft_drop_candidates,
            has_hard_core,
            ..
        } => {
            assert_eq!(mus_ids, &vec!["h_min_reserve".to_owned(), "s_low_reserve".to_owned()]);
            // R3: only Soft constraint is eligible to be dropped.
            assert_eq!(mcs_soft_drop_candidates, &vec!["s_low_reserve".to_owned()]);
            assert!(!*has_hard_core);
        }
        other => panic!("expected UNSAT hard-vs-soft conflict, got {other:?}"),
    }
}

#[test]
fn gate17_boolean_conflict_and_r6_budget_halting_are_deterministic() {
    let bool_conflict = vec![
        hard("b_true", LinearAtom::BoolLit { var: "audit".into(), expected: true }),
        hard("b_false", LinearAtom::BoolLit { var: "audit".into(), expected: false }),
    ];
    let r1 = solve_with_mus(&bool_conflict, SmtBudget::default());
    let mut rev = bool_conflict.clone();
    rev.reverse();
    let r2 = solve_with_mus(&rev, SmtBudget::default());
    // Bit-identical determinism regardless of input ordering.
    assert_eq!(serde_json::to_string(&r1).unwrap(), serde_json::to_string(&r2).unwrap());
    assert_eq!(export_qf_lia_smtlib2(&bool_conflict), export_qf_lia_smtlib2(&rev));

    // R6 budget halting
    let tight_budget = SmtBudget {
        max_constraints: 1,
        max_variables: 10,
        max_mus_steps: 10,
    };
    let over = solve_with_mus(&bool_conflict, tight_budget);
    assert!(matches!(over.verdict, SmtVerdict::BudgetExceeded { .. }));
}
