// SPDX-License-Identifier: MPL-2.0
//! Integration tests for `gift_verify::portfolio` and `gift_verify::vc_gen`.

use std::collections::BTreeMap;
use std::process::{Command, Stdio};

use gift_ir::module::{ContractDef, UpqModule};
use gift_verify::portfolio::{PortfolioConfig, PortfolioStrategy, SolverPortfolio};
use gift_verify::smtlib::{SmtLogic, SmtScript, Sort, Term};
use gift_verify::vc_gen::{
    ContractKind, collect_var_sorts, parse_contract_expr, sym_id_for_var, verify_module_vc_pipeline,
};
use gift_verify::{SolverBackend, VerifyBudget, compile_module_contracts_to_vc};

fn binary_available(binary: &str) -> bool {
    Command::new(binary)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[test]
fn dual_solver_portfolio_agrees_across_available_z3_and_cvc5() {
    let mut script = SmtScript::new(SmtLogic::QfLia);
    script.declare_const("x", Sort::Int);

    let valid_conj = Term::implies(
        Term::gt(Term::var("x"), Term::int_val(0)),
        Term::gt(
            Term::add(vec![Term::var("x"), Term::int_val(1)]),
            Term::int_val(0),
        ),
    );
    let invalid_conj = Term::implies(
        Term::gt(Term::var("x"), Term::int_val(0)),
        Term::gt(Term::var("x"), Term::int_val(10)),
    );

    let builtin = SolverPortfolio::builtin_only(false);
    let b_valid = builtin.verify_validity(&script, &valid_conj, &mut VerifyBudget::tier1_default());
    let b_invalid =
        builtin.verify_validity(&script, &invalid_conj, &mut VerifyBudget::tier1_default());
    assert!(b_valid.is_verified());
    assert!(b_invalid.is_refuted());

    let has_z3 = binary_available("z3");
    let has_cvc5 = binary_available("cvc5");

    let mut z3_pair = None;
    if has_z3 {
        let z3_portfolio = SolverPortfolio::new(PortfolioConfig {
            strict: false,
            require_carcara_proof: false,
            strategy: PortfolioStrategy::ExternalWithBuiltinFallback,
            cvc5_binary: String::from("__gift_disabled_cvc5__"),
            z3_binary: String::from("z3"),
            ..PortfolioConfig::default()
        });
        let v =
            z3_portfolio.verify_validity(&script, &valid_conj, &mut VerifyBudget::tier1_default());
        let inv = z3_portfolio.verify_validity(
            &script,
            &invalid_conj,
            &mut VerifyBudget::tier1_default(),
        );
        assert!(v.is_verified(), "z3 must prove valid conjecture: {v:?}");
        assert_eq!(v.outcome().backend(), SolverBackend::Z3Process);
        assert!(
            inv.is_refuted(),
            "z3 must refute invalid conjecture: {inv:?}"
        );
        assert_eq!(inv.outcome().backend(), SolverBackend::Z3Process);
        z3_pair = Some((v.is_verified(), inv.is_refuted()));
    }

    let mut cvc5_pair = None;
    if has_cvc5 {
        let cvc5_portfolio = SolverPortfolio::new(PortfolioConfig {
            strict: false,
            require_carcara_proof: false,
            strategy: PortfolioStrategy::ExternalWithBuiltinFallback,
            cvc5_binary: String::from("cvc5"),
            z3_binary: String::from("__gift_disabled_z3__"),
            ..PortfolioConfig::default()
        });
        let v = cvc5_portfolio.verify_validity(
            &script,
            &valid_conj,
            &mut VerifyBudget::tier1_default(),
        );
        let inv = cvc5_portfolio.verify_validity(
            &script,
            &invalid_conj,
            &mut VerifyBudget::tier1_default(),
        );
        assert!(v.is_verified(), "cvc5 must prove valid conjecture: {v:?}");
        assert_eq!(v.outcome().backend(), SolverBackend::Cvc5Process);
        assert!(
            inv.is_refuted(),
            "cvc5 must refute invalid conjecture: {inv:?}"
        );
        assert_eq!(inv.outcome().backend(), SolverBackend::Cvc5Process);
        cvc5_pair = Some((v.is_verified(), inv.is_refuted()));
    }

    if let (Some(z3_res), Some(cvc5_res)) = (z3_pair, cvc5_pair) {
        assert_eq!(z3_res, cvc5_res, "z3 and cvc5 verdicts must agree");
        assert_eq!(z3_res, (b_valid.is_verified(), b_invalid.is_refuted()));
    }
}

fn mk_contract(kind: &str, name: &str, expr_src: &str) -> ContractDef {
    ContractDef {
        kind: String::from(kind),
        name: Some(String::from(name)),
        expr_src: String::from(expr_src),
    }
}

#[test]
fn parses_all_comparison_arithmetic_and_logical_operators() {
    let cases = [
        "a <= b && b >= c",
        "x < y || y > z",
        "total == a + b - c * 2",
        "status != 0 && !(flag == false)",
        "(x >= 0 && y >= 0) ==> (x + y >= 0)",
    ];
    for expr in cases {
        let term = parse_contract_expr(expr).expect("contract expression must parse");
        let mut sorts = BTreeMap::new();
        collect_var_sorts(&term, true, &mut sorts);
        assert!(!sorts.is_empty(), "expected variables in `{expr}`");
    }
}

#[test]
fn lowers_multi_obligation_contracts_with_hygienic_variable_scoping() {
    let mut module = UpqModule::new("multi_ob_settlement");
    module
        .contracts
        .push(mk_contract("always", "nonneg_qty", "qty >= 0 && fee >= 0"));
    module.contracts.push(mk_contract(
        "keep",
        "conserved_bucket",
        "avail + held == total && avail <= total",
    ));
    module.contracts.push(mk_contract(
        "keep",
        "scaled_margin",
        "price * 2 - fee > 0 || exempt == true",
    ));
    module.contracts.push(mk_contract(
        "never",
        "negative_or_zero_breach",
        "avail < 0 || held != total - avail",
    ));

    let compiled =
        compile_module_contracts_to_vc(&module).expect("multi-obligation compile succeeds");
    assert_eq!(compiled.obligations.len(), 4);
    assert_eq!(compiled.obligations[0].kind, ContractKind::Always);
    assert_eq!(compiled.obligations[1].kind, ContractKind::Keep);
    assert_eq!(compiled.obligations[2].kind, ContractKind::Keep);
    assert_eq!(compiled.obligations[3].kind, ContractKind::Never);

    // Hygienic per-obligation scope identifiers must be distinct even for shared names.
    let id_ob0 = sym_id_for_var("multi_ob_settlement#ob0", "qty");
    let id_ob1 = sym_id_for_var("multi_ob_settlement#ob1", "qty");
    assert_ne!(id_ob0, id_ob1);

    let mut budget = VerifyBudget::tier1_default();
    let report = verify_module_vc_pipeline(&module, [0xA5u8; 32], None, &mut budget)
        .expect("multi-obligation VC pipeline must emit valid GFC3 certificate");
    assert_eq!(report.obligations_compiled, 4);
    assert_eq!(report.dual_witnesses.len(), 4);
    assert!(!report.gfc3_bytes.is_empty());
}
