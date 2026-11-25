#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use gift_author_kernel::lean_exporter::{LEAN_EXPORT_SCHEMA, LeanExportSpec, export_lean4_spec};
use gift_author_kernel::smt_solver::{ConstraintPriority, LinearAtom, RelOp, SmtConstraint};

fn ledger_spec() -> LeanExportSpec {
    let mut step_delta = BTreeMap::new();
    step_delta.insert("balance".to_owned(), -25);
    step_delta.insert("escrow".to_owned(), 25);

    LeanExportSpec {
        module_name: "GiftLedgerSpec".to_owned(),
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
            SmtConstraint {
                id: "spread_bound".to_owned(),
                label: "escrow - balance <= 1000".to_owned(),
                priority: ConstraintPriority::Hard,
                atom: LinearAtom::DiffLe {
                    lhs: "escrow".to_owned(),
                    rhs: "balance".to_owned(),
                    rhs_const: 1000,
                },
            },
        ],
        step_delta,
    }
}

#[test]
fn gate26_valid_ledger_spec_exports_clean_zero_mathlib_lean4_with_dual_witnesses() {
    let spec = ledger_spec();
    let artifact = export_lean4_spec(&spec).expect("valid ledger spec must export cleanly");

    assert_eq!(artifact.schema, LEAN_EXPORT_SCHEMA);
    assert_eq!(artifact.module_name, "GiftLedgerSpec");
    assert!(artifact.verified_zero_sorry);
    assert!(artifact.verified_zero_mathlib);
    assert!(artifact.verified_zero_custom_axiom);

    // Concrete SMT witness M satisfies precondition invariants and bounds.
    let pre_bal = artifact.pre_witness_model["balance"];
    let pre_esc = artifact.pre_witness_model["escrow"];
    assert!((100..=1_000_000).contains(&pre_bal));
    assert!((0..=500_000).contains(&pre_esc));
    assert!(pre_esc - pre_bal <= 1000);

    // Dual transition witness satisfies both Inv(s) and Inv(step(s)) with non-degenerate change.
    let step_pre_bal = artifact.step_pre_witness_model["balance"];
    let step_pre_esc = artifact.step_pre_witness_model["escrow"];
    let step_post_bal = artifact.step_post_witness_model["balance"];
    let step_post_esc = artifact.step_post_witness_model["escrow"];
    assert_eq!(step_post_bal, step_pre_bal - 25);
    assert_eq!(step_post_esc, step_pre_esc + 25);
    assert!((100..=1_000_000).contains(&step_post_bal));
    assert!((0..=500_000).contains(&step_post_esc));
    assert!(step_post_esc - step_post_bal <= 1000);

    // Generated Lean 4.36.0 source contains required structure, Inv, and dual theorems.
    let src = &artifact.lean_source;
    assert!(src.contains("structure State where"));
    assert!(src.contains("balance : Int"));
    assert!(src.contains("escrow : Int"));
    assert!(src.contains("def Inv (s : State) : Prop :="));
    assert!(src.contains("theorem T_pre_nonempty : ∃ s, Inv s := by"));
    assert!(src.contains("theorem T_step_nontrivial : ∃ s, Inv s ∧ Inv (step s) ∧ step s ≠ s := by"));
    assert!(src.contains("omega"));

    // Hard zero-trust guarantees: zero sorry, zero Mathlib, zero custom axiom.
    assert!(!src.contains("sorry"));
    assert!(!src.contains("import Mathlib"));
    assert!(!src.contains("axiom"));
}

#[test]
fn gate26_vacuous_precondition_x_gt_10_and_x_lt_5_is_rejected_before_export() {
    let mut step_delta = BTreeMap::new();
    step_delta.insert("x".to_owned(), 1);

    let vacuous_spec = LeanExportSpec {
        module_name: "VacuousSpec".to_owned(),
        state_fields: vec![("x".to_owned(), -100, 100)],
        invariants: vec![
            SmtConstraint {
                id: "x_gt_10".to_owned(),
                label: "x > 10".to_owned(),
                priority: ConstraintPriority::Hard,
                atom: LinearAtom::Bound {
                    var: "x".to_owned(),
                    op: RelOp::Gt,
                    value: 10,
                },
            },
            SmtConstraint {
                id: "x_lt_5".to_owned(),
                label: "x < 5".to_owned(),
                priority: ConstraintPriority::Hard,
                atom: LinearAtom::Bound {
                    var: "x".to_owned(),
                    op: RelOp::Lt,
                    value: 5,
                },
            },
        ],
        step_delta,
    };

    let err = export_lean4_spec(&vacuous_spec)
        .expect_err("vacuous precondition (x > 10 && x < 5) must be rejected before export");
    assert_eq!(err, "VacuousPrecondition");
}

#[test]
fn gate26_vacuous_transition_where_no_valid_state_survives_step_is_rejected() {
    let mut step_delta = BTreeMap::new();
    step_delta.insert("x".to_owned(), 50);

    let dead_step_spec = LeanExportSpec {
        module_name: "DeadStepSpec".to_owned(),
        state_fields: vec![("x".to_owned(), 0, 10)],
        invariants: vec![],
        step_delta,
    };

    let err = export_lean4_spec(&dead_step_spec)
        .expect_err("transition that can never preserve Inv must be rejected");
    assert_eq!(err, "VacuousTransition");
}

#[test]
fn gate26_export_is_bit_identical_deterministic() {
    let spec = ledger_spec();
    let a = export_lean4_spec(&spec).expect("first export");
    let b = export_lean4_spec(&spec).expect("second export");
    assert_eq!(a, b);
}
