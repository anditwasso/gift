// SPDX-License-Identifier: MPL-2.0
//! Unit tests for real `.gift` contract lowering and dual-witness anti-tautology checks.

use crate::VerifyBudget;
use crate::smtlib::Term;
use crate::smtlib::{
    AntiTautologyWitness, ContractClauseKind, check_non_vacuity,
    lower_module_contracts_to_obligations, verify_non_vacuous,
};

#[test]
fn lowers_real_gift_contract_clauses_with_exact_lines_and_terms() {
    let source = r#"
// Leading comment should be ignored: always 1 == 0
module vault {
    always "non_negative_balance": balance >= 0
    keep cap_bound: amount <= 1000
    never negative_withdraw: amount < 0

    fn debit(balance: I64, amount: I64) -> I64 {
        require amount > 0 && balance >= amount
        ensure result >= 0
        balance - amount
    }
}
"#;

    let obligations = lower_module_contracts_to_obligations(source);
    assert_eq!(obligations.len(), 5);

    assert_eq!(obligations[0].kind, ContractClauseKind::Always);
    assert_eq!(obligations[0].line, 4);
    assert_eq!(
        obligations[0].label.as_deref(),
        Some("non_negative_balance")
    );
    assert_eq!(
        obligations[0].goal,
        Term::ge(Term::var("balance"), Term::int_val(0))
    );

    assert_eq!(obligations[1].kind, ContractClauseKind::Keep);
    assert_eq!(obligations[1].line, 5);
    assert_eq!(obligations[1].label.as_deref(), Some("cap_bound"));

    assert_eq!(obligations[2].kind, ContractClauseKind::Never);
    assert_eq!(obligations[2].line, 6);
    assert_eq!(
        obligations[2].goal,
        Term::not(Term::lt(Term::var("amount"), Term::int_val(0)))
    );

    assert_eq!(obligations[3].kind, ContractClauseKind::Require);
    assert_eq!(obligations[3].line, 9);

    assert_eq!(obligations[4].kind, ContractClauseKind::Ensure);
    assert_eq!(obligations[4].line, 10);
    // `ensure` inherits active `require` premises from the enclosing function block.
    assert_ne!(obligations[4].premise, Term::ConstBool(true));
}

#[test]
fn dual_witness_accepts_non_vacuous_non_tautological_contract() {
    let source = r#"
always positive_guard: x > 0 ==> x >= 1
"#;
    let obligations = lower_module_contracts_to_obligations(source);
    assert_eq!(obligations.len(), 1);

    let mut budget = VerifyBudget::tier1_default();
    let witness: AntiTautologyWitness = check_non_vacuity(&obligations[0], &mut budget);
    assert!(witness.non_vacuous);
    assert!(!witness.w_sat_model.is_empty());
    assert!(!witness.w_viol_model.is_empty());
    assert!(verify_non_vacuous(&obligations[0], &mut budget).is_ok());
}

#[test]
fn dual_witness_intercepts_vacuous_contradictory_premise() {
    let source = r#"
always contradictory_vacuity: x > 5 && x < 2 ==> x > 0
"#;
    let obligations = lower_module_contracts_to_obligations(source);
    assert_eq!(obligations.len(), 1);

    let mut budget = VerifyBudget::tier1_default();
    let witness = check_non_vacuity(&obligations[0], &mut budget);
    assert!(!witness.non_vacuous);
    assert!(witness.w_sat_model.is_empty());
    assert!(verify_non_vacuous(&obligations[0], &mut budget).is_err());
}

#[test]
fn dual_witness_intercepts_trivial_tautological_goal() {
    let source = r#"
keep trivial_tautology: 1 + 1 == 2
"#;
    let obligations = lower_module_contracts_to_obligations(source);
    assert_eq!(obligations.len(), 1);

    let mut budget = VerifyBudget::tier1_default();
    let witness = check_non_vacuity(&obligations[0], &mut budget);
    assert!(!witness.non_vacuous);
    assert!(!witness.w_sat_model.is_empty());
    assert!(witness.w_viol_model.is_empty());
    assert!(verify_non_vacuous(&obligations[0], &mut budget).is_err());
}

#[test]
fn dual_witness_intercepts_vacuous_require_before_ensure() {
    let source = r#"
fn impossible_pre(x: I64) -> I64 {
    require x > 10 && x < 5
    ensure x >= 0
    x
}
"#;
    let obligations = lower_module_contracts_to_obligations(source);
    assert_eq!(obligations.len(), 2);

    let mut budget = VerifyBudget::tier1_default();
    let ensure_witness = check_non_vacuity(&obligations[1], &mut budget);
    assert!(!ensure_witness.non_vacuous);
    assert!(ensure_witness.w_sat_model.is_empty());
    assert!(verify_non_vacuous(&obligations[1], &mut budget).is_err());
}
