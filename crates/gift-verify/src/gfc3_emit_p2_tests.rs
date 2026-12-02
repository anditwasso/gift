// SPDX-License-Identifier: MPL-2.0
//! Unit tests (part 2) for `gfc3_emit`.

use super::*;

fn ge(var: &str, bound: i64) -> ContractPredicate {
    ContractPredicate::Ge {
        var: var.into(),
        bound,
    }
}
fn le(var: &str, bound: i64) -> ContractPredicate {
    ContractPredicate::Le {
        var: var.into(),
        bound,
    }
}
fn atom(name: &str) -> ContractPredicate {
    ContractPredicate::Atom(name.into())
}
fn cdef(kind: &str, name: &str, expr_src: &str) -> gift_ir::module::ContractDef {
    gift_ir::module::ContractDef {
        kind: kind.into(),
        name: Some(name.into()),
        expr_src: expr_src.into(),
    }
}

#[test]
fn assume_guarantee_composer_discharges_and_catches_violations() {
    let mut caller = ContractBundle::new("ledger_caller");
    caller.add_always("bal_nonneg", ge("balance", 100));
    caller.add_always("auth_ok", atom("authenticated"));
    caller.add_never("frozen", atom("account_frozen"));
    caller.add_always("fee_tight", le("fee", 5));

    let mut callee = ContractBundle::new("debit_service");
    callee.add_keep("min_balance", ge("balance", 50));
    callee.add_keep("must_auth", atom("authenticated"));
    callee.add_never("no_frozen", atom("account_frozen"));
    callee.add_always("fee_bounded", le("fee", 10));

    let composed = AssumeGuaranteeComposer::compose(&caller, &callee)
        .expect("caller guarantees discharge callee obligations");
    assert_eq!(composed.module_name, "ledger_caller::debit_service");
    assert_eq!(composed.always.len(), 4);

    let mut stricter = callee.clone();
    stricter.add_keep("high_balance", ge("balance", 500));
    let report = AssumeGuaranteeComposer::check_call(&caller, &stricter);
    assert!(!report.is_sound());
    assert_eq!(report.failed_checks().len(), 1);
    assert_eq!(report.failed_checks()[0].clause_id, "high_balance");
    assert!(matches!(
        report.failed_checks()[0].verdict,
        ObligationVerdict::Unproven { .. }
    ));
}

#[test]
fn assume_guarantee_requires_entailment_for_callee_always_and_rejects_contradictory_caller() {
    let mut caller = ContractBundle::new("weak_caller");
    caller.add_always("bal_ok", ge("balance", 100));
    let mut callee = ContractBundle::new("strict_callee");
    callee.add_always("fee_bounded", le("fee", 10));

    let report = AssumeGuaranteeComposer::check_call(&caller, &callee);
    assert!(
        !report.is_sound(),
        "unentailed callee.always must not be discharged"
    );
    assert_eq!(report.failed_checks().len(), 1);
    assert!(matches!(
        report.failed_checks()[0].verdict,
        ObligationVerdict::Unproven { .. }
    ));

    let mut bad_caller = ContractBundle::new("contradictory_caller");
    bad_caller.add_always("lo", ge("x", 10));
    bad_caller.add_always("hi", le("x", 5));
    let contra_report = AssumeGuaranteeComposer::check_call(&bad_caller, &callee);
    assert!(
        !contra_report.is_sound(),
        "contradictory caller env must be flagged"
    );
    assert!(
        contra_report
            .failed_checks()
            .iter()
            .any(|c| matches!(c.verdict, ObligationVerdict::Violated { .. })),
        "expected Violated check for contradictory caller, got {:?}",
        contra_report.checks
    );
}

#[test]
fn verify_module_contracts_emits_distinct_gfc3_and_rejects_falsified_contract() {
    let mut m1 = UpqModule::new("payment_ledger");
    m1.contracts
        .push(cdef("always", "positive_amount", "amount >= 0"));
    m1.contracts
        .push(cdef("never", "negative_source", "from_bal - amount < 0"));

    let mut m2 = UpqModule::new("other_ledger");
    m2.contracts
        .push(cdef("keep", "conservation", "balance >= min_reserve"));

    let artifact = [0x33u8; 32];
    let (n1, bytes1) = verify_module_contracts_and_emit_gfc3(&m1, artifact).expect("m1 emits");
    let (n2, bytes2) = verify_module_contracts_and_emit_gfc3(&m2, artifact).expect("m2 emits");
    assert_eq!((n1, n2), (2, 1));
    assert_eq!(&bytes1[0..8], &GFC3_MAGIC);
    assert_eq!(&bytes2[0..8], &GFC3_MAGIC);
    // Distinct contracts/modules must produce distinct vc_sha256 -> distinct target_sha256 in header[16..48]
    assert_ne!(&bytes1[16..48], &bytes2[16..48]);

    let mut bad = UpqModule::new("bad_contract");
    bad.contracts.push(cdef("always", "impossible", "1 < 0"));
    assert!(verify_module_contracts_and_emit_gfc3(&bad, artifact).is_err());
}
