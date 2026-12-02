// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `decide_hole` (three-state `UniqueSolution`, `MultipleSolutions`,
//! and `Unsatisfiable` with MARCO MUS extraction).

use gift_ir::module::{TY_BOOL, TY_I64, TY_U64};
use gift_ir::span::DebugSpan;

use crate::VerifyBudget;
use crate::decide_hole::{
    DecideHoleBinding, DecideHoleConstraint, DecideHoleMetadata, DecideHoleOutcome,
    solve_decide_hole,
};
use crate::marco_mus::ConstraintId;
use crate::smtlib::Term;

fn mk_constraint(id: u32, start: u32, end: u32, excerpt: &str, term: Term) -> DecideHoleConstraint {
    DecideHoleConstraint {
        constraint_id: ConstraintId(id),
        span: DebugSpan { start, end },
        polarity: true,
        source_excerpt: String::from(excerpt),
        term,
    }
}

#[test]
fn unique_integer_solution_via_tight_interval_and_blocking_clause() {
    let mut meta = DecideHoleMetadata::new(1, TY_I64, DebugSpan { start: 10, end: 16 }, true);
    meta.constraints.push(mk_constraint(
        1,
        10,
        25,
        "?h_1 >= 42",
        Term::ge(Term::var("?h_1"), Term::int_val(42)),
    ));
    meta.constraints.push(mk_constraint(
        2,
        27,
        42,
        "?h_1 <= 42",
        Term::le(Term::var("?h_1"), Term::int_val(42)),
    ));

    let mut budget = VerifyBudget::tier1_default();
    let outcome = solve_decide_hole(&meta, &mut budget).expect("solve succeeds");
    assert_eq!(
        outcome,
        DecideHoleOutcome::UniqueSolution(String::from("42"))
    );
}

#[test]
fn unique_bool_solution_when_false_is_blocked() {
    let mut meta = DecideHoleMetadata::new(2, TY_BOOL, DebugSpan { start: 50, end: 56 }, true);
    meta.constraints.push(mk_constraint(
        10,
        50,
        65,
        "?h_2 == true",
        Term::eq(Term::var("?h_2"), Term::bool_val(true)),
    ));

    let mut budget = VerifyBudget::tier1_default();
    let outcome = solve_decide_hole(&meta, &mut budget).expect("solve succeeds");
    assert_eq!(
        outcome,
        DecideHoleOutcome::UniqueSolution(String::from("true"))
    );
}

#[test]
fn multiple_solutions_returned_when_hole_is_underconstrained() {
    let mut meta = DecideHoleMetadata::new(3, TY_U64, DebugSpan { start: 70, end: 76 }, false);
    meta.local_bindings.push(DecideHoleBinding {
        name: String::from("limit"),
        expected_type: TY_U64,
        interval: Some((1, 5)),
    });
    meta.constraints.push(mk_constraint(
        20,
        70,
        90,
        "?h_3 >= 1 && ?h_3 <= 3",
        Term::and(vec![
            Term::ge(Term::var("?h_3"), Term::int_val(1)),
            Term::le(Term::var("?h_3"), Term::int_val(3)),
        ]),
    ));

    let mut budget = VerifyBudget::tier1_default();
    let outcome = solve_decide_hole(&meta, &mut budget).expect("solve succeeds");
    match outcome {
        DecideHoleOutcome::MultipleSolutions(cands) => {
            assert!(
                cands.len() >= 2,
                "expected multiple candidates, got {cands:?}"
            );
        }
        other => panic!("expected MultipleSolutions, got {other:?}"),
    }
}

#[test]
fn unsatisfiable_hole_extracts_minimal_marco_mus_with_spans() {
    let mut meta = DecideHoleMetadata::new(
        4,
        TY_I64,
        DebugSpan {
            start: 100,
            end: 106,
        },
        true,
    );
    // Constraints 1 and 3 conflict (?h_4 >= 10 vs ?h_4 <= 5); constraint 2 is irrelevant.
    meta.constraints.push(mk_constraint(
        1,
        100,
        112,
        "?h_4 >= 10",
        Term::ge(Term::var("?h_4"), Term::int_val(10)),
    ));
    meta.constraints.push(mk_constraint(
        2,
        114,
        126,
        "?h_4 >= 0",
        Term::ge(Term::var("?h_4"), Term::int_val(0)),
    ));
    meta.constraints.push(mk_constraint(
        3,
        128,
        140,
        "?h_4 <= 5",
        Term::le(Term::var("?h_4"), Term::int_val(5)),
    ));

    let mut budget = VerifyBudget::tier1_default();
    let outcome = solve_decide_hole(&meta, &mut budget).expect("solve returns unsat explanation");
    match outcome {
        DecideHoleOutcome::Unsatisfiable(mus) => {
            assert!(!mus.muses.is_empty(), "expected at least one MUS");
            assert!(
                mus.muses
                    .iter()
                    .any(|m| m == &vec![ConstraintId(1), ConstraintId(3)]),
                "expected minimal MUS [1, 3], got {:?}",
                mus.muses
            );
            assert!(
                mus.mus_spans
                    .iter()
                    .flatten()
                    .any(|(cid, span, _)| *cid == ConstraintId(3) && span.start == 128),
                "expected GFTSPAN1 provenance in mus_spans"
            );
        }
        other => panic!("expected Unsatisfiable, got {other:?}"),
    }
}
