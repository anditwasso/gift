// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `lib`.

use super::*;

#[test]
fn verify_budget_enforces_op_count_and_rlimit() {
    let mut budget = VerifyBudget::new(100, 50);
    assert!(!budget.is_exhausted());
    assert_eq!(budget.remaining_ops(), 100);
    assert_eq!(budget.remaining_rlimit(), 50);

    assert_eq!(budget.charge_ops(60), Ok(()));
    assert_eq!(budget.remaining_ops(), 40);
    assert_eq!(
        budget.charge_ops(41),
        Err(BudgetExhausted::OpCountLimit {
            used: 101,
            max: 100,
        })
    );
    assert!(budget.is_exhausted());

    let mut rbudget = VerifyBudget::new(1_000, 20);
    assert_eq!(rbudget.charge_rlimit(20), Ok(()));
    assert_eq!(rbudget.remaining_rlimit(), 0);
    assert!(!rbudget.is_exhausted());
    assert_eq!(
        rbudget.charge_rlimit(1),
        Err(BudgetExhausted::RlimitLimit { used: 21, max: 20 })
    );
    assert!(rbudget.is_exhausted());
}

#[test]
fn solver_backend_metadata() {
    assert!(SolverBackend::Tier1InProc.is_in_process());
    assert_eq!(SolverBackend::Tier1InProc.tier(), 1);
    assert_eq!(SolverBackend::Tier1InProc.binary_name(), None);

    assert!(!SolverBackend::Z3Process.is_in_process());
    assert_eq!(SolverBackend::Z3Process.tier(), 2);
    assert_eq!(SolverBackend::Z3Process.binary_name(), Some("z3"));

    assert!(!SolverBackend::Cvc5Process.is_in_process());
    assert_eq!(SolverBackend::Cvc5Process.tier(), 2);
    assert_eq!(SolverBackend::Cvc5Process.binary_name(), Some("cvc5"));
}

#[test]
fn verify_outcome_classification() {
    let proved = VerifyOutcome::Proved {
        backend: SolverBackend::Tier1InProc,
        ops_used: 42,
        rlimit_used: 10,
    };
    assert!(proved.is_proved());
    assert!(!proved.is_refuted());
    assert!(!proved.is_unknown());
    assert_eq!(proved.backend(), SolverBackend::Tier1InProc);

    let refuted = VerifyOutcome::Refuted {
        backend: SolverBackend::Z3Process,
        counterexample_summary: String::from("x = -1"),
        ops_used: 120,
        rlimit_used: 80,
    };
    assert!(refuted.is_refuted());
    assert_eq!(refuted.backend(), SolverBackend::Z3Process);

    let unknown = VerifyOutcome::Unknown {
        backend: SolverBackend::Cvc5Process,
        reason: UnknownReason::BudgetExhausted(BudgetExhausted::RlimitLimit {
            used: 500_001,
            max: 500_000,
        }),
        ops_used: 900,
        rlimit_used: 500_001,
    };
    assert!(unknown.is_unknown());
    assert_eq!(unknown.backend(), SolverBackend::Cvc5Process);
}
