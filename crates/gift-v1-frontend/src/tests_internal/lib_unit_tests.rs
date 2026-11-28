// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)
//! Unit tests for `gift-v1-frontend` core lexer, parser, checker, VM lowerer, and Rust-0 codegen.

use crate::diagnostic_catalog_ssot::{
    ERR_E_SYN_NO_AT_ATTR,
};

const ERR_E_EFF_PURE_VIOLATION: &str = "E-EFF-PURE-VIOLATION";
const ERR_E_NAM_UNDEFINED: &str = "E-NAM-UNDEFINED";
const ERR_E_PAT_NON_EXHAUSTIVE: &str = "E-PAT-NON-EXHAUSTIVE";
const ERR_E_TYP_MISMATCH: &str = "E-TYP-MISMATCH";
const ERR_E_TYP_UNKNOWN_FIELD: &str = "E-TYP-UNKNOWN-FIELD";
const ERR_E_TYP_UNKNOWN_VARIANT: &str = "E-TYP-UNKNOWN-VARIANT";

use super::*;
use gift_vm::{VmOutcome, vm_run};

#[test]
fn lex_rejects_at_attr_hard_rule() {
    let err = lex("@derive(Eq) fn main() -> Int { 1 }").unwrap_err();
    assert_eq!(err.code, ERR_E_SYN_NO_AT_ATTR);
}

#[test]
fn lex_recognizes_all_30_frozen_keywords() {
    assert_eq!(FROZEN_KEYWORDS.len(), 30);
    let src = FROZEN_KEYWORDS.join(" ");
    let tokens = lex(&src).unwrap();
    assert_eq!(tokens.len(), 30);
    for (tok, expected) in tokens.iter().zip(FROZEN_KEYWORDS.iter()) {
        match tok.kind {
            TokenKind::Keyword(kw) => assert_eq!(kw.as_str(), *expected),
            ref other => panic!("expected keyword `{expected}`, got `{other:?}`"),
        }
    }
}

#[test]
fn check_detects_pure_effect_violation() {
    let src = r#"
        effect IO;
        fn log_val(x: Int) -> Int with IO {
            IO.write(x)
        }
        fn pure_fn(a: Int) -> Int {
            log_val(a)
        }
    "#;
    let prog = parse(src).unwrap();
    let diags = check_program(&prog).unwrap_err();
    assert!(diags.iter().any(|d| d.code == ERR_E_EFF_PURE_VIOLATION));
}

#[test]
fn check_detects_type_mismatch_and_undefined() {
    let src = r#"
        fn bad(a: Int) -> Int {
            if a { unknown_var } else { 1 }
        }
    "#;
    let prog = parse(src).unwrap();
    let diags = check_program(&prog).unwrap_err();
    assert!(diags.iter().any(|d| d.code == ERR_E_TYP_MISMATCH));
    assert!(diags.iter().any(|d| d.code == ERR_E_NAM_UNDEFINED));
}

#[test]
fn vm_lowering_executes_checked_arith_if_and_helper_call() {
    let src = r#"
        fn double_plus(x: Int, y: Int) -> Int {
            let d = x *? 2;
            d +? y
        }
        fn main() -> Int {
            let a = 10 +? 5;
            let b = if a == 15 { double_plus(a, 12) } else { 0 };
            b -? 2
        }
    "#;
    let prog = parse(src).unwrap();
    let summary = check_program(&prog).unwrap();
    assert!(summary.checked_ok);
    let instrs = lower_main_to_vm(&prog).unwrap();
    assert_eq!(instrs.last(), Some(&gift_vm::Instr::Ret { reg: 0 }));
    let (outcome, _steps) = vm_run(&instrs, 1000);
    assert_eq!(outcome, VmOutcome::Halted(40));
}

#[test]
fn rust0_codegen_emits_checked_ops_and_forbid_unsafe() {
    let src = r#"
        fn calc(a: Int, b: Int) -> Int {
            let s = a +? b;
            let d = s -? 1;
            d *? 2
        }
    "#;
    let prog = parse(src).unwrap();
    let rs = lower_to_rust0(&prog);
    assert!(rs.contains("#![forbid(unsafe_code)]"));
    assert!(rs.contains(".checked_add("));
    assert!(rs.contains(".checked_sub("));
    assert!(rs.contains(".checked_mul("));
}

#[test]
fn records_enums_exhaustive_match_and_wall2_spec_conserves() {
    let src = r#"
        type Ledger = { from_bal: Int, to_bal: Int };
        type TxKind = Transfer | Fee | Refund;
        spec conserves ledger_total(a: Int, b: Int, amt: Int);

        fn adjust(kind: TxKind, amt: Int) -> Int {
            match kind {
                TxKind.Transfer => amt,
                TxKind.Fee => amt +? 5,
                TxKind.Refund => 0 -? amt,
            }
        }

        fn apply(l: Ledger, kind: TxKind, amt: Int) -> Ledger {
            let delta = adjust(kind, amt);
            Ledger {
                from_bal: l.from_bal -? delta,
                to_bal: l.to_bal +? delta,
            }
        }

        fn total(l: Ledger) -> Int {
            l.from_bal +? l.to_bal
        }
    "#;

    let prog = parse(src).unwrap();
    let summary = check_program(&prog).unwrap();
    assert!(summary.checked_ok);
    assert_eq!(summary.record_count, 1);
    assert_eq!(summary.enum_count, 1);
    assert_eq!(summary.verified_spec_count, 1);

    let rs = lower_to_rust0(&prog);
    assert!(rs.contains("#[derive(Clone, Copy, Debug, PartialEq, Eq)]"));
    assert!(rs.contains("pub struct Ledger"));
    assert!(rs.contains("pub from_bal: i128"));
    assert!(rs.contains("pub enum TxKind"));
    assert!(rs.contains("TxKind::Transfer =>"));
    assert!(rs.contains("l.from_bal"));
}

#[test]
fn check_rejects_non_exhaustive_match_and_unknown_field_and_variant() {
    let non_exhaustive = r#"
        type TxKind = Transfer | Fee | Refund;
        fn bad_match(k: TxKind, amt: Int) -> Int {
            match k {
                TxKind.Transfer => amt,
                TxKind.Fee => amt +? 1,
            }
        }
    "#;
    let prog = parse(non_exhaustive).unwrap();
    let diags = check_program(&prog).unwrap_err();
    assert!(diags.iter().any(|d| d.code == ERR_E_PAT_NON_EXHAUSTIVE));

    let bad_field = r#"
        type Ledger = { from_bal: Int, to_bal: Int };
        fn get_missing(l: Ledger) -> Int {
            l.nonexistent
        }
    "#;
    let prog2 = parse(bad_field).unwrap();
    let diags2 = check_program(&prog2).unwrap_err();
    assert!(diags2.iter().any(|d| d.code == ERR_E_TYP_UNKNOWN_FIELD));

    let bad_variant = r#"
        type TxKind = Transfer | Fee | Refund;
        fn bad_v() -> TxKind {
            TxKind.Bogus
        }
    "#;
    let prog3 = parse(bad_variant).unwrap();
    let diags3 = check_program(&prog3).unwrap_err();
    assert!(diags3.iter().any(|d| d.code == ERR_E_TYP_UNKNOWN_VARIANT));
}
