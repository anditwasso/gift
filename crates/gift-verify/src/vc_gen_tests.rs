// SPDX-License-Identifier: MPL-2.0
//! Unit and adversarial tests for `vc_gen` (true VC compilation, dual-witness
//! anti-tautology, and AARA binomial potential pipeline).

use gift_ir::module::{ContractDef, UpqModule};

use crate::VerifyBudget;
use crate::gfc3_emit::{GFC3_FLAG_REQ_ANTI_TAUT, GFC3_MAGIC};
use crate::smtlib::{AaraBinomialPotential, BuiltinDecisionEngine};
use crate::vc_gen::{
    ContractKind, VcGenError, compile_module_contracts_to_vc, verify_dual_witness_anti_tautology,
    verify_module_aara_potential, verify_module_vc_pipeline,
};

fn cdef(kind: &str, name: &str, expr_src: &str) -> ContractDef {
    ContractDef {
        kind: String::from(kind),
        name: Some(String::from(name)),
        expr_src: String::from(expr_src),
    }
}

#[test]
fn compiles_real_always_keep_never_contracts_and_passes_dual_witness() {
    let mut module = UpqModule::new("ledger_transfer");
    module
        .contracts
        .push(cdef("always", "nonneg_amt", "amount >= 0"));
    module
        .contracts
        .push(cdef("keep", "conservation", "balance >= min_reserve"));
    module
        .contracts
        .push(cdef("never", "overdraft", "from_bal - amount < 0"));

    let compiled = compile_module_contracts_to_vc(&module).expect("compile succeeds");
    assert_eq!(compiled.obligations.len(), 3);
    assert_eq!(compiled.obligations[0].kind, ContractKind::Always);
    assert_eq!(compiled.obligations[1].kind, ContractKind::Keep);
    assert_eq!(compiled.obligations[2].kind, ContractKind::Never);

    let engine = BuiltinDecisionEngine::new();
    let mut budget = VerifyBudget::tier1_default();
    for ob in &compiled.obligations {
        let dw = verify_dual_witness_anti_tautology(ob, &engine, &mut budget)
            .expect("non-vacuous non-tautological obligation must yield w_sat and w_viol");
        assert!(dw.w_sat.verifies_all(&ob.smt_script.assertions));
        assert!(
            dw.w_viol
                .verifies_all(&[crate::smtlib::Term::not(ob.goal.clone())])
        );
    }
}

#[test]
fn rejects_contradictory_vacuous_premises_missing_w_sat() {
    let mut module = UpqModule::new("vacuous_mod");
    module.contracts.push(cdef("always", "gt5", "x > 5"));
    module.contracts.push(cdef("always", "lt2", "x < 2"));
    module.contracts.push(cdef("keep", "goal", "y >= 0"));

    let compiled = compile_module_contracts_to_vc(&module).expect("parses cleanly");
    let engine = BuiltinDecisionEngine::new();
    let mut budget = VerifyBudget::tier1_default();
    let err = verify_dual_witness_anti_tautology(&compiled.obligations[2], &engine, &mut budget)
        .expect_err("contradictory premises must be rejected");
    assert!(matches!(err, VcGenError::VacuousPremises { .. }));
}

#[test]
fn rejects_trivial_tautology_missing_w_viol() {
    let mut module = UpqModule::new("tautology_mod");
    module
        .contracts
        .push(cdef("keep", "trivial_arith", "1 + 1 == 2"));

    let compiled = compile_module_contracts_to_vc(&module).expect("parses cleanly");
    let engine = BuiltinDecisionEngine::new();
    let mut budget = VerifyBudget::tier1_default();
    let err = verify_dual_witness_anti_tautology(&compiled.obligations[0], &engine, &mut budget)
        .expect_err("trivial tautology must fail w_viol check");
    assert!(matches!(err, VcGenError::TautologicalGoal { .. }));
}

#[test]
fn aara_potential_pipeline_accepts_valid_and_rejects_underprovisioned() {
    let mut module = UpqModule::new("costed_mod");
    module.contracts.push(cdef("keep", "positive", "x >= 0"));
    let compiled = compile_module_contracts_to_vc(&module).expect("compiles");

    let ok_cert = verify_module_aara_potential(&compiled, None).expect("synthesized potential ok");
    assert!(ok_cert.verified);

    let bad_pot = AaraBinomialPotential::new(vec![-1]);
    let err = verify_module_aara_potential(&compiled, Some(&bad_pot))
        .expect_err("negative potential must be rejected");
    assert!(matches!(err, VcGenError::AaraCostViolation { .. }));
}

#[test]
fn full_pipeline_emits_gfc3_with_anti_taut_flag() {
    let mut module = UpqModule::new("vault_escrow");
    module
        .contracts
        .push(cdef("always", "bounded_fee", "fee >= 0 && fee <= 100"));
    module
        .contracts
        .push(cdef("never", "negative_net", "gross - fee < 0"));

    let mut budget = VerifyBudget::tier1_default();
    let report = verify_module_vc_pipeline(&module, [0x7Au8; 32], None, &mut budget)
        .expect("full pipeline passes");
    assert_eq!(report.obligations_compiled, 2);
    assert_eq!(report.dual_witnesses.len(), 2);
    assert!(report.aara_certificate.verified);
    assert_eq!(&report.gfc3_bytes[0..8], &GFC3_MAGIC);
    let flags = u16::from_le_bytes([report.gfc3_bytes[10], report.gfc3_bytes[11]]);
    assert_eq!(flags & GFC3_FLAG_REQ_ANTI_TAUT, GFC3_FLAG_REQ_ANTI_TAUT);
}
