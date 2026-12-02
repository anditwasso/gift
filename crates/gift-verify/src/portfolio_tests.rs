// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `portfolio`.

use super::*;
use crate::smtlib::{AdtConstructor, AdtDecl, AdtField, SmtLogic, Sort};

fn lia_x() -> SmtScript {
    let mut script = SmtScript::new(SmtLogic::QfLia);
    script.declare_const("x", Sort::Int);
    script
}

fn verify_builtin(script: &SmtScript, conj: &Term) -> PortfolioVerdict {
    SolverPortfolio::builtin_only(true).verify_validity(
        script,
        conj,
        &mut VerifyBudget::tier1_default(),
    )
}

#[test]
fn valid_theorem_x_gt_0_implies_x_plus_1_gt_0_is_proved() {
    let script = lia_x();
    let conjecture = Term::implies(
        Term::gt(Term::var("x"), Term::int_val(0)),
        Term::gt(
            Term::add(vec![Term::var("x"), Term::int_val(1)]),
            Term::int_val(0),
        ),
    );
    let verdict = verify_builtin(&script, &conjecture);
    assert!(
        verdict.is_verified(),
        "expected valid theorem to be proved: {verdict:?}"
    );
    assert!(verdict.outcome().is_proved());
    assert_eq!(verdict.outcome().backend(), SolverBackend::Tier1InProc);
}

#[test]
fn invalid_formula_x_gt_0_implies_x_gt_10_returns_sat_counterexample() {
    let script = lia_x();
    let conjecture = Term::implies(
        Term::gt(Term::var("x"), Term::int_val(0)),
        Term::gt(Term::var("x"), Term::int_val(10)),
    );
    let verdict = verify_builtin(&script, &conjecture);
    assert!(
        !verdict.is_verified(),
        "invalid formula must NEVER be verified"
    );
    assert!(
        verdict.is_refuted(),
        "expected Sat counterexample: {verdict:?}"
    );
    assert!(verdict.outcome().is_refuted());

    match BuiltinDecisionEngine::new().check_valid(
        &script,
        &conjecture,
        &mut VerifyBudget::tier1_default(),
    ) {
        CheckSatResult::Sat(model) => {
            let x_val = *model.ints.get("x").expect("counterexample must assign x");
            assert!(
                x_val > 0 && x_val <= 10,
                "counterexample x={x_val} out of range"
            );
        }
        other => panic!("expected Sat(Model) counterexample, got {other:?}"),
    }
}

#[test]
fn congruence_closure_proves_array_select_equality() {
    let mut script = SmtScript::new(SmtLogic::QfAuflia);
    script.declare_const("m", Sort::Array(Box::new(Sort::Int), Box::new(Sort::Int)));
    for v in ["a", "b"] {
        script.declare_const(v, Sort::Int);
    }
    let conjecture = Term::implies(
        Term::and(vec![
            Term::eq(Term::var("a"), Term::var("b")),
            Term::eq(
                Term::select(Term::var("m"), Term::var("a")),
                Term::int_val(7),
            ),
        ]),
        Term::eq(
            Term::select(Term::var("m"), Term::var("b")),
            Term::int_val(7),
        ),
    );
    let verdict = verify_builtin(&script, &conjecture);
    assert!(
        verdict.is_verified(),
        "congruence theorem should be proved: {verdict:?}"
    );
}

#[test]
fn propositional_chain_and_budget_exhaustion_under_strict_mode() {
    let mut script = SmtScript::new(SmtLogic::QfLia);
    for v in ["p", "q", "r"] {
        script.declare_const(v, Sort::Bool);
    }
    let conjecture = Term::implies(
        Term::and(vec![
            Term::var("p"),
            Term::implies(Term::var("p"), Term::var("q")),
            Term::implies(Term::var("q"), Term::var("r")),
        ]),
        Term::var("r"),
    );
    let portfolio = SolverPortfolio::builtin_only(true);
    assert!(
        portfolio
            .verify_validity(&script, &conjecture, &mut VerifyBudget::tier1_default())
            .is_verified()
    );
    let exhausted = portfolio.verify_validity(&script, &conjecture, &mut VerifyBudget::new(1, 1));
    assert!(!exhausted.is_verified());
    assert!(exhausted.outcome().is_unknown());
}

#[test]
fn missing_external_binaries_fall_back_to_builtin_engine() {
    let script = lia_x();
    let conjecture = Term::implies(
        Term::ge(Term::var("x"), Term::int_val(5)),
        Term::ge(Term::var("x"), Term::int_val(0)),
    );
    let portfolio = SolverPortfolio::new(PortfolioConfig {
        strict: true,
        strategy: PortfolioStrategy::ExternalWithBuiltinFallback,
        cvc5_binary: String::from("__nonexistent_cvc5_binary__"),
        z3_binary: String::from("__nonexistent_z3_binary__"),
        carcara_binary: String::from("__nonexistent_carcara_binary__"),
        ..PortfolioConfig::default()
    });
    let verdict =
        portfolio.verify_validity(&script, &conjecture, &mut VerifyBudget::tier1_default());
    assert!(
        verdict.is_verified(),
        "expected clean fallback to builtin engine: {verdict:?}"
    );
    assert_eq!(verdict.outcome().backend(), SolverBackend::Tier1InProc);
}

#[test]
fn smtlib2_emission_is_deterministic_with_proofs_and_logics() {
    let mut script = SmtScript::new(SmtLogic::QfAuflia);
    script.declare_adt(AdtDecl {
        name: String::from("OptInt"),
        constructors: vec![
            AdtConstructor {
                name: String::from("None"),
                fields: Vec::new(),
            },
            AdtConstructor {
                name: String::from("Some"),
                fields: vec![AdtField {
                    name: String::from("val"),
                    sort: Sort::Int,
                }],
            },
        ],
    });
    script.declare_const("arr", Sort::Array(Box::new(Sort::Int), Box::new(Sort::Int)));
    script.declare_const("bv", Sort::BitVec(32));
    script.declare_const("x", Sort::Int);
    script.assert(Term::eq(
        Term::select(
            Term::store(Term::var("arr"), Term::var("x"), Term::int_val(-42)),
            Term::var("x"),
        ),
        Term::int_val(-42),
    ));

    let emitted = emit_smt2(&script);
    assert_eq!(emitted, script.emit_smt2());
    for needle in [
        "(set-option :produce-proofs true)",
        "(set-logic QF_AUFLIA)",
        "(declare-datatype OptInt ((None) (Some (val Int))))",
        "(declare-const arr (Array Int Int))",
        "(declare-const bv (_ BitVec 32))",
        "(declare-const x Int)",
        "(assert (= (select (store arr x (- 42)) x) (- 42)))",
    ] {
        assert!(emitted.contains(needle));
    }
    assert!(emitted.ends_with("(check-sat)\n"));
    assert!(emit_smt2(&SmtScript::new(SmtLogic::QfLia)).contains("(set-logic QF_LIA)"));
    assert!(emit_smt2(&SmtScript::new(SmtLogic::QfBv)).contains("(set-logic QF_BV)"));
}
