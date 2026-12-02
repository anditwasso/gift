// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `smtlib`.

use super::*;

fn int_script(vars: &[&str], assertions: Vec<Term>) -> SmtScript {
    let mut s = SmtScript::new(SmtLogic::QfLia);
    for &v in vars {
        s.declare_const(v, Sort::Int);
    }
    for a in assertions {
        s.assert(a);
    }
    s
}

#[test]
fn aara_linear_d1_verifies_exact_bound() {
    let pot = AaraBinomialPotential::new(vec![2, 3]);
    let bound_result = verify_aara_binomial_cost_bound(
        &pot,
        &[
            AaraCostConstraint::base("exit", 2),
            AaraCostConstraint::step("loop_step", 1, 1, 3),
        ],
    );
    assert!(
        bound_result.verified,
        "expected verified, got {:?}",
        bound_result.violation
    );
    assert_eq!(
        (
            bound_result.degree,
            &bound_result.constraint_slacks[0].1,
            &bound_result.constraint_slacks[1].1
        ),
        (1, &vec![0, 3], &vec![0, 0])
    );
    for n in 1..=20 {
        assert_eq!(pot.eval(n), Some(3 + pot.eval(n - 1).expect("eval")));
    }
}

#[test]
fn aara_quadratic_d2_verifies_nested_loop_bound() {
    let pot = AaraBinomialPotential::new(vec![1, 1, 2]);
    let bound_result = verify_aara_binomial_cost_bound(
        &pot,
        &[
            AaraCostConstraint::base("exit", 1),
            AaraCostConstraint::poly_step("outer_step", 1, 1, 1, vec![0, 2]),
        ],
    );
    assert!(
        bound_result.verified,
        "expected verified, got {:?}",
        bound_result.violation
    );
    assert_eq!(
        (bound_result.degree, &bound_result.constraint_slacks[1].1),
        (2, &vec![0, 0, 0])
    );
    for n in 1..=15 {
        let (phi_n, phi_prev) = (
            pot.eval(n).expect("eval n"),
            pot.eval(n - 1).expect("eval n-1"),
        );
        assert_eq!(phi_n, n * n + 1);
        assert_eq!(phi_n, 1 + 2 * (n - 1) + phi_prev);
    }
}

#[test]
fn aara_rejects_under_provisioned_budgets() {
    let lin = verify_aara_binomial_cost_bound(
        &AaraBinomialPotential::new(vec![2, 2]),
        &[AaraCostConstraint::step("loop", 1, 1, 3)],
    );
    assert!(
        !lin.verified
            && lin.constraint_slacks[0].1 == vec![-1, 0]
            && lin.violation.as_deref().is_some_and(|v| v.contains("k=0"))
    );
    let quad = verify_aara_binomial_cost_bound(
        &AaraBinomialPotential::new(vec![1, 1, 1]),
        &[AaraCostConstraint::poly_step("outer", 1, 1, 1, vec![0, 2])],
    );
    assert!(
        !quad.verified
            && quad.constraint_slacks[0].1 == vec![0, -1, 0]
            && quad.violation.as_deref().is_some_and(|v| v.contains("k=1"))
    );
    assert!(
        !verify_aara_binomial_cost_bound(&AaraBinomialPotential::new(vec![5, -1]), &[]).verified
    );
    assert!(
        !verify_aara_binomial_cost_bound(
            &AaraBinomialPotential::new(vec![10, 10]),
            &[AaraCostConstraint::step("bad", 1, 2, 1)]
        )
        .verified
    );
}

#[test]
fn aara_pascal_shift_matches_direct_evaluation() {
    let pot = AaraBinomialPotential::new(vec![3, 5, 7, 11]);
    let shifted = pot.shift_by(4).expect("shift_by 4");
    for n in 0..=12 {
        assert_eq!(shifted.eval(n), pot.eval(n + 4));
    }
}

#[test]
fn smt2_emission_and_tier1_solver_soundness() {
    let unsat = int_script(
        &["x", "y"],
        vec![
            Term::le(Term::var("x"), Term::var("y")),
            Term::lt(Term::var("y"), Term::var("x")),
        ],
    );
    assert!(unsat.emit_smt2().contains("(set-logic QF_LIA)"));
    let engine = BuiltinDecisionEngine::new();
    let mut budget = VerifyBudget::tier1_default();
    assert!(matches!(
        engine.check_sat(&unsat, &mut budget),
        CheckSatResult::Unsat(_)
    ));
    let sat = int_script(
        &["x", "y"],
        vec![
            Term::le(Term::int_val(0), Term::var("x")),
            Term::lt(Term::var("x"), Term::var("y")),
        ],
    );
    match engine.check_sat(&sat, &mut budget) {
        CheckSatResult::Sat(model) => assert!(model.verifies_all(&sat.assertions)),
        other => panic!("expected Sat, got {other:?}"),
    }
}
