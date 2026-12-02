//! Soundness regression tests for `gift-verify` (`vc_gen` and `decide_hole`).
//!
//! Verifies fail-closed cross-contract contradiction detection in
//! `verify_module_vc_pipeline`, preservation of valid contracts (including
//! `examples/product_showcase/01_i18n_error_catalog.gift`), and fail-closed
//! `Unknown` handling in `solve_decide_hole` and its MARCO MUS oracle.

use std::fs;
use std::path::Path;

use gift_ir::module::{ContractDef, TY_I64, UpqModule};
use gift_ir::span::DebugSpan;

use gift_verify::decide_hole::{
    DecideHoleConstraint, DecideHoleMetadata, DecideSolveError, solve_decide_hole,
};
use gift_verify::gfc3_emit::{GFC3_FLAG_REQ_ANTI_TAUT, GFC3_MAGIC};
use gift_verify::marco_mus::ConstraintId;
use gift_verify::smtlib::Term;
use gift_verify::vc_gen::{VcGenError, verify_module_vc_pipeline};
use gift_verify::{UnknownReason, VerifyBudget};

fn contract(kind: &str, name: &str, expr_src: &str) -> ContractDef {
    ContractDef {
        kind: String::from(kind),
        name: Some(String::from(name)),
        expr_src: String::from(expr_src),
    }
}

fn hole_constraint(
    id: u32,
    start: u32,
    end: u32,
    excerpt: &str,
    term: Term,
) -> DecideHoleConstraint {
    DecideHoleConstraint {
        constraint_id: ConstraintId(id),
        span: DebugSpan { start, end },
        polarity: true,
        source_excerpt: String::from(excerpt),
        term,
    }
}

fn extract_gift_contracts(source: &str) -> Vec<ContractDef> {
    let mut out = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        for kind in ["always", "keep", "never"] {
            if let Some(rest) = trimmed.strip_prefix(kind)
                && rest.starts_with(char::is_whitespace)
                && let Some((label, expr)) = rest.trim_start().split_once(':')
            {
                out.push(ContractDef {
                    kind: String::from(kind),
                    name: Some(label.trim().to_owned()),
                    expr_src: expr.trim().to_owned(),
                });
            }
        }
    }
    out
}

#[test]
fn contradictory_always_and_keep_contracts_fail_closed() {
    let mut module = UpqModule::new("contradictory_keep");
    module
        .contracts
        .push(contract("always", "nonneg_x", "x >= 0"));
    module.contracts.push(contract("keep", "neg_x", "x < 0"));

    let mut budget = VerifyBudget::tier1_default();
    let err = verify_module_vc_pipeline(&module, [0x11u8; 32], None, &mut budget)
        .expect_err("contradictory always/keep contracts must fail closed without GFC3 cert");
    assert!(
        matches!(err, VcGenError::VacuousPremises { .. }),
        "expected VacuousPremises contradiction error, got {err:?}"
    );
}

#[test]
fn contradictory_always_and_never_contracts_fail_closed() {
    let mut module = UpqModule::new("contradictory_never");
    module
        .contracts
        .push(contract("always", "nonneg_x", "x >= 0"));
    module
        .contracts
        .push(contract("never", "forbid_nonneg_x", "x >= 0"));

    let mut budget = VerifyBudget::tier1_default();
    let err = verify_module_vc_pipeline(&module, [0x22u8; 32], None, &mut budget)
        .expect_err("contradictory always/never contracts must fail closed without GFC3 cert");
    assert!(
        matches!(err, VcGenError::VacuousPremises { .. }),
        "expected VacuousPremises contradiction error, got {err:?}"
    );
}

#[test]
fn valid_consistent_always_and_keep_contracts_pass_pipeline() {
    let mut module = UpqModule::new("consistent_mod");
    module
        .contracts
        .push(contract("always", "nonneg_x", "x >= 0"));
    module
        .contracts
        .push(contract("keep", "still_nonneg_x", "x >= 0"));

    let mut budget = VerifyBudget::tier1_default();
    let report = verify_module_vc_pipeline(&module, [0x33u8; 32], None, &mut budget)
        .expect("consistent always/keep contracts must pass verification pipeline");
    assert_eq!(report.obligations_compiled, 2);
    assert_eq!(report.dual_witnesses.len(), 2);
    assert!(report.aara_certificate.verified);
    assert_eq!(&report.gfc3_bytes[0..8], &GFC3_MAGIC);
    let flags = u16::from_le_bytes([report.gfc3_bytes[10], report.gfc3_bytes[11]]);
    assert_eq!(flags & GFC3_FLAG_REQ_ANTI_TAUT, GFC3_FLAG_REQ_ANTI_TAUT);
}

#[test]
fn product_showcase_i18n_error_catalog_contracts_pass_pipeline() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/product_showcase/01_i18n_error_catalog.gift");
    let source = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    let contracts = extract_gift_contracts(&source);
    assert!(
        !contracts.is_empty(),
        "expected contracts in 01_i18n_error_catalog.gift"
    );

    let mut module = UpqModule::new("i18n_error_catalog");
    module.contracts = contracts;

    let mut budget = VerifyBudget::tier1_default();
    let report = verify_module_vc_pipeline(&module, [0x44u8; 32], None, &mut budget)
        .expect("01_i18n_error_catalog.gift contracts must pass verification pipeline");
    assert_eq!(report.obligations_compiled, module.contracts.len());
    assert_eq!(report.dual_witnesses.len(), module.contracts.len());
    assert!(report.aara_certificate.verified);
    assert_eq!(&report.gfc3_bytes[0..8], &GFC3_MAGIC);
}

#[test]
fn decide_hole_phase2_unknown_never_certifies_unique_solution() {
    // `?h_1 * ?h_1 == 0`: Phase 1 finds `0`, but Phase 2 (`?h_1 * ?h_1 == 0 && ?h_1 != 0`)
    // is nonlinear and returns `Unknown(IncompleteTheory)`. Must fail closed, never UniqueSolution.
    let mut meta = DecideHoleMetadata::new(1, TY_I64, DebugSpan { start: 0, end: 12 }, true);
    meta.constraints.push(hole_constraint(
        1,
        0,
        12,
        "?h_1 * ?h_1 == 0",
        Term::eq(
            Term::mul(Term::var("?h_1"), Term::var("?h_1")),
            Term::int_val(0),
        ),
    ));

    let mut budget = VerifyBudget::tier1_default();
    let err = solve_decide_hole(&meta, &mut budget)
        .expect_err("inconclusive Phase 2 uniqueness check must not certify UniqueSolution");
    assert_eq!(
        err,
        DecideSolveError::Unknown(UnknownReason::IncompleteTheory)
    );
}

#[test]
fn decide_hole_marco_oracle_unknown_never_fabricates_mus() {
    // Direct interval check triggers MARCO (`?h_2 >= 10` vs `?h_2 <= 5`), while constraint 3
    // (`?h_2 * ?h_2 == 49`) causes subset queries in MARCO to return `Unknown(IncompleteTheory)`.
    // The oracle must fail closed with `DecideSolveError::Unknown` rather than fabricating a MUS.
    let mut meta = DecideHoleMetadata::new(2, TY_I64, DebugSpan { start: 0, end: 20 }, true);
    meta.constraints.push(hole_constraint(
        1,
        0,
        10,
        "?h_2 >= 10",
        Term::ge(Term::var("?h_2"), Term::int_val(10)),
    ));
    meta.constraints.push(hole_constraint(
        2,
        11,
        20,
        "?h_2 <= 5",
        Term::le(Term::var("?h_2"), Term::int_val(5)),
    ));
    meta.constraints.push(hole_constraint(
        3,
        21,
        36,
        "?h_2 * ?h_2 == 49",
        Term::eq(
            Term::mul(Term::var("?h_2"), Term::var("?h_2")),
            Term::int_val(49),
        ),
    ));

    let mut budget = VerifyBudget::tier1_default();
    let err = solve_decide_hole(&meta, &mut budget).expect_err(
        "inconclusive MARCO subset query must fail closed instead of fabricating a MUS",
    );
    assert_eq!(
        err,
        DecideSolveError::Unknown(UnknownReason::IncompleteTheory)
    );
}
