//! @spec(SPEC-M4) @adr(ADR-072, ADR-073)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

// ============================================================================
// Comprehensive Unit Tests
// ============================================================================

use super::*;
use crate::diagnostic_catalog_ssot::{
    ERR_E_CHK_NON_EXHAUSTIVE_MATCH,
    ERR_E_CHK_TYPE_MISMATCH,
    ERR_E_CHK_UNKNOWN_TYPE,
    ERR_E_COL_NONDETERMINISTIC,
    ERR_E_LIT_DURATION_NO_DAYS,
    ERR_E_MUT_EXTERNAL_PARAM_FORBIDDEN,
    ERR_E_PAR_LOOP_CTRL_OUTSIDE_LOOP,
    ERR_E_SCOPE_FIELD_SHADOW,
    ERR_E_SEC_ZONE_C_FFI_IN_ZONE_A,
    ERR_E_SYN_NO_AT_ATTR,
    ERR_E_TYP_COND_NOT_BOOL,
    ERR_E_TYP_LET_MISMATCH,
    ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT,
    ERR_E_TYP_NON_EXHAUSTIVE_MATCH,
    ERR_E_TYP_WHEN_BRANCH_MISMATCH,
    ERR_E_TYP_ZONE_A_FLOAT,
    ERR_E_TYPE_BOUNDARY_SIGNATURE_REQUIRED,
    ERR_E_W2_UNSAFE_FORBIDDEN,
};

const ERR_PREFIX_EFF: &str = "E-EFF-";
const ERR_OWN_STACK_OVERFLOW_BOUND: &str = "E-OWN-STACK-OVERFLOW-BOUND";
const ERR_TYP_NO_FLOAT: &str = "E-TYP-NO-FLOAT";
const ERR_VER_CONSERVATION_FAIL: &str = "E-VER-CONSERVATION-FAIL";
const ERR_VER_TERMINATION_UNPROVEN: &str = "E-VER-TERMINATION-UNPROVEN";

#[test]
fn clean_program_passes_all_six_deep_check_passes() {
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
        "#;

    let report = run_full_deep_check("ledger.gift", src);
    assert!(
        report.passed,
        "expected clean program to pass, got findings: {:?}",
        report.findings
    );
    assert!(report.findings.is_empty());
    assert_eq!(report.file, "ledger.gift");
    assert_eq!(report.passes_executed.len(), 6);
    assert!(
        report
            .human_report
            .contains("passed all 6 deep-check passes")
    );
    assert!(report.sarif_json.contains("\"version\": \"2.1.0\""));
    assert!(report.sarif_json.contains("\"results\": []"));
}

#[test]
fn rejects_at_attribute_with_canonical_e_syn_no_at_attr() {
    let src = "@inline\nfn id(x: Int) -> Int { x }\n";
    let report = run_full_deep_check("at_test.gift", src);
    assert!(!report.passed);
    let finding = report
        .findings
        .iter()
        .find(|f| f.code == ERR_E_SYN_NO_AT_ATTR)
        .expect("expected E-SYN-NO-AT-ATTR finding");
    assert_eq!(finding.line, 1);
    assert_eq!(finding.col, 1);
    assert!(!finding.plain_explanation.is_empty());
    assert!(!finding.fix_hint.is_empty());
    assert!(report.human_report.contains("error[E-SYN-NO-AT-ATTR]"));
    assert!(
        report
            .sarif_json
            .contains("\"ruleId\": \"E-SYN-NO-AT-ATTR\"")
    );
}

#[test]
fn rejects_determinism_ban_hashmap_hashset_and_day_duration() {
    let src = r#"
            fn bad() -> Int {
                let m = HashMap::new();
                let s = HashSet::new();
                let timeout = 1d;
                0
            }
        "#;
    let report = run_full_deep_check("nondet.gift", src);
    assert!(!report.passed);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_COL_NONDETERMINISTIC && f.message.contains("HashMap"))
    );
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_COL_NONDETERMINISTIC && f.message.contains("HashSet"))
    );
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_LIT_DURATION_NO_DAYS)
    );
}

#[test]
fn allows_fixed_scale_decimals_and_hour_durations() {
    let src = r#"
            fn pricing() -> Int {
                let price = 10.50d;
                let ttl = 24h;
                1
            }
        "#;
    let report = run_full_deep_check("valid_lits.gift", src);
    assert!(
        !report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_LIT_DURATION_NO_DAYS),
        "valid decimal `10.50d` and duration `24h` must not trigger E-LIT-DURATION-NO-DAYS"
    );
}

#[test]
fn rejects_zone_c_ffi_extern_and_unsafe_in_zone_a_and_b() {
    let src = r#"
            extern "C" fn raw_c_call() -> Int;
            fn bad_zone_a() -> Int {
                unsafe { 1 }
            }
        "#;
    let report = run_full_deep_check("ffi_leak.gift", src);
    assert!(!report.passed);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code.starts_with(ERR_PREFIX_EFF) && f.message.contains("Zone C FFI"))
    );
    assert!(
        report
            .findings
            .iter()
            .any(
                |f| (f.code == ERR_E_W2_UNSAFE_FORBIDDEN || f.code == ERR_E_SEC_ZONE_C_FFI_IN_ZONE_A)
                    && f.message.contains("unsafe")
            )
    );
}

#[test]
fn rejects_unbounded_while_true_and_allows_bounded_loop() {
    let unbounded = "fn spin() -> Int {\n    while true {\n    }\n    0\n}\n";
    let report_bad = run_full_deep_check("spin.gift", unbounded);
    assert!(!report_bad.passed);
    assert!(
        report_bad
            .findings
            .iter()
            .any(|f| f.code == ERR_VER_TERMINATION_UNPROVEN)
    );

    let bounded = "// decreases remaining\nfn bounded_loop() -> Int {\n    // max_iters = 64\n    while true {\n    }\n    0\n}\n";
    let report_bounded = run_full_deep_check("bounded.gift", bounded);
    assert!(
        !report_bounded
            .findings
            .iter()
            .any(|f| f.code == ERR_VER_TERMINATION_UNPROVEN),
        "loop annotated with max_iters must not trigger E-VER-TERMINATION-UNPROVEN"
    );
}

#[test]
fn rejects_unconditional_recursion_stack_bound() {
    let src = r#"
            fn diverge(n: Int) -> Int {
                diverge(n +? 1)
            }
        "#;
    let report = run_full_deep_check("recurse.gift", src);
    assert!(!report.passed);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == ERR_OWN_STACK_OVERFLOW_BOUND)
    );
}

#[test]
fn rejects_non_exhaustive_match_and_type_effect_violations() {
    let src = r#"
            type TxKind = Transfer | Fee | Refund;
            effect IO;

            fn log_val(x: Int) -> Int with IO {
                IO.write(x)
            }

            fn bad_match(k: TxKind, amt: Int) -> Int {
                match k {
                    TxKind.Transfer => amt,
                    TxKind.Fee => amt +? 1,
                }
            }

            fn pure_calling_io(x: Int) -> Int {
                log_val(x)
            }
        "#;
    let report = run_full_deep_check("types_eff.gift", src);
    assert!(!report.passed);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_TYP_NON_EXHAUSTIVE_MATCH),
        "expected E-TYP-NON-EXHAUSTIVE-MATCH in {:?}",
        report.findings
    );
    assert!(
        report.findings.iter().any(|f| f.code.starts_with(ERR_PREFIX_EFF)),
        "expected E-EFF-* finding in {:?}",
        report.findings
    );
}

#[test]
fn rejects_forbidden_float_type() {
    let src = "fn bad_float(x: f64) -> f64 { x }\n";
    let report = run_full_deep_check("float.gift", src);
    assert!(!report.passed);
    assert!(report.findings.iter().any(|f| f.code == ERR_TYP_NO_FLOAT));
}

#[test]
fn rejects_unbalanced_design_conservation_transition() {
    let src = r#"
            design Vault {
                state hot: Int = 100;
                state cold: Int = 200;
                spec conserves hot + cold;
                on Leak(amt: Int) when amt > 0 {
                    hot = hot -? amt;
                }
            }
        "#;
    let report = run_full_deep_check("vault.gift", src);
    assert!(!report.passed);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == ERR_VER_CONSERVATION_FAIL),
        "expected E-VER-CONSERVATION-FAIL in {:?}",
        report.findings
    );
}

#[test]
fn ignores_forbidden_tokens_inside_comments_and_strings() {
    let src = r#"
            // @inline HashMap HashSet 1d extern unsafe while true f64
            /* @attr HashMap 7d extern "C" unsafe *const */
            fn clean_with_comments() -> Int {
                let note = "@attr HashMap 1d extern unsafe while true";
                42
            }
        "#;
    let report = run_full_deep_check("comments.gift", src);
    assert!(
        report.passed,
        "comments and strings must not trigger false positives: {:?}",
        report.findings
    );
}

#[test]
fn sarif_output_is_deterministic_and_escapes_special_chars() {
    let src = "@bad\nlet m = HashMap::new();\n";
    let r1 = run_full_deep_check("dir\\sub\"file.gift", src);
    let r2 = run_full_deep_check("dir\\sub\"file.gift", src);
    assert_eq!(r1, r2);
    assert!(
        r1.sarif_json
            .contains("\"uri\": \"dir\\\\sub\\\"file.gift\"")
    );
    assert!(r1.sarif_json.contains("\"id\": \"E-SYN-NO-AT-ATTR\""));
    assert!(r1.sarif_json.contains("\"id\": \"E-COL-NONDETERMINISTIC\""));
}

#[test]
fn rejects_runtime_type_inspect_and_loop_ctrl_outside_loop_and_runs_paradigm_bridge() {
    let bad_rtti_and_loop = r#"
            fn bad(x: Int) -> Int {
                let k = typeof(x);
                break;
                x
            }
        "#;
    let report = run_full_deep_check("rtti_loop.gift", bad_rtti_and_loop);
    assert!(!report.passed);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_TYP_NO_RUNTIME_TYPE_INSPECT),
        "expected E-TYP-NO-RUNTIME-TYPE-INSPECT in {:?}",
        report.findings
    );
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_PAR_LOOP_CTRL_OUTSIDE_LOOP),
        "expected E-PAR-LOOP-CTRL-OUTSIDE-LOOP in {:?}",
        report.findings
    );

    let bad_hir = r#"
            type Mode = Fast | Safe;
            fn bad_hir(m: Mode, x: Int) -> Int {
                let flag: Bool = 1;
                if x { 1 } else { true }
            }
        "#;
    let hir_report = run_full_deep_check("paradigm_bridge.gift", bad_hir);
    assert!(!hir_report.passed);
    assert!(
        hir_report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_TYP_LET_MISMATCH),
        "expected E-TYP-LET-MISMATCH from FinalParadigmChecker bridge in {:?}",
        hir_report.findings
    );
    assert!(
        hir_report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_TYP_COND_NOT_BOOL),
        "expected E-TYP-COND-NOT-BOOL from FinalParadigmChecker bridge in {:?}",
        hir_report.findings
    );
    assert!(
        hir_report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_TYP_WHEN_BRANCH_MISMATCH),
        "expected E-TYP-WHEN-BRANCH-MISMATCH from FinalParadigmChecker bridge in {:?}",
        hir_report.findings
    );
}

#[test]
fn allows_loop_control_inside_bounded_for_loop() {
    let valid_loop = r#"
            fn bounded(n: Int) -> Int {
                for i in 0..10 {
                    when i == n {
                        break
                    }
                }
                0
            }
        "#;
    let report = run_full_deep_check("valid_loop.gift", valid_loop);
    assert!(
        !report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_PAR_LOOP_CTRL_OUTSIDE_LOOP),
        "break inside for loop must not trigger E-PAR-LOOP-CTRL-OUTSIDE-LOOP: {:?}",
        report.findings
    );
}

#[test]
fn emits_e_chk_non_exhaustive_match_on_missing_enum_variant() {
    let src = r#"
            type Color = Red | Green | Blue;
            fn pick(c: Color) -> Int {
                match c {
                    Color.Red => 1,
                    Color.Green => 2,
                }
            }
        "#;
    let report = run_full_deep_check("match_missing.gift", src);
    assert!(!report.passed);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_CHK_NON_EXHAUSTIVE_MATCH),
        "expected E-CHK-NON-EXHAUSTIVE-MATCH in {:?}",
        report.findings
    );
}

#[test]
fn emits_e_chk_type_mismatch_on_mismatched_binding() {
    let src = r#"
            fn bad_ty(x: Int) -> Bool {
                let flag: Bool = x;
                flag
            }
        "#;
    let report = run_full_deep_check("type_mismatch.gift", src);
    assert!(!report.passed);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_CHK_TYPE_MISMATCH),
        "expected E-CHK-TYPE-MISMATCH in {:?}",
        report.findings
    );
}

#[test]
fn emits_e_chk_unknown_type_on_undefined_type_ref() {
    let src = r#"
            fn uses_missing(x: MissingType) -> Int {
                0
            }
        "#;
    let report = run_full_deep_check("unknown_type.gift", src);
    assert!(!report.passed);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_CHK_UNKNOWN_TYPE),
        "expected E-CHK-UNKNOWN-TYPE in {:?}",
        report.findings
    );
}

#[test]
fn emits_e_mut_external_param_forbidden_and_allows_local_var() {
    let bad = r#"
            fn mutate_param(x: Int) -> Int {
                x = x +? 1;
                x
            }
        "#;
    let bad_report = run_full_deep_check("mut_param.gift", bad);
    assert!(!bad_report.passed);
    assert!(
        bad_report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_MUT_EXTERNAL_PARAM_FORBIDDEN),
        "expected E-MUT-EXTERNAL-PARAM-FORBIDDEN in {:?}",
        bad_report.findings
    );

    let ok = r#"
            fn local_slot(x: Int) -> Int {
                var acc = x;
                acc = acc +? 1;
                acc
            }
        "#;
    let ok_report = run_full_deep_check("local_var.gift", ok);
    assert!(
        !ok_report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_MUT_EXTERNAL_PARAM_FORBIDDEN),
        "local var mutation must not emit E-MUT-EXTERNAL-PARAM-FORBIDDEN: {:?}",
        ok_report.findings
    );
}

#[test]
fn emits_e_scope_field_shadow_on_design_transition_param() {
    let src = r#"
            design Vault {
                state hot: Int = 100;
                state cold: Int = 200;
                spec conserves hot + cold;
                on Move(hot: Int) when hot > 0 {
                    hot = hot -? 1;
                    cold = cold +? 1;
                }
            }
        "#;
    let report = run_full_deep_check("field_shadow.gift", src);
    assert!(!report.passed);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_SCOPE_FIELD_SHADOW),
        "expected E-SCOPE-FIELD-SHADOW in {:?}",
        report.findings
    );
}

#[test]
fn emits_e_typ_zone_a_float_on_float_type_and_literal() {
    let bad_ty = "fn bad_f(x: f64) -> f64 { x }\n";
    let ty_report = run_full_deep_check("zone_a_f64.gift", bad_ty);
    assert!(!ty_report.passed);
    assert!(
        ty_report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_TYP_ZONE_A_FLOAT),
        "expected E-TYP-ZONE-A-FLOAT for f64 in {:?}",
        ty_report.findings
    );

    let bad_lit = "fn bad_lit() -> Int {\n    let pi = 3.14;\n    0\n}\n";
    let lit_report = run_full_deep_check("zone_a_lit.gift", bad_lit);
    assert!(!lit_report.passed);
    assert!(
        lit_report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_TYP_ZONE_A_FLOAT),
        "expected E-TYP-ZONE-A-FLOAT for raw float literal in {:?}",
        lit_report.findings
    );
}

#[test]
fn emits_e_type_boundary_signature_required_on_missing_annotations() {
    let missing_param = "fn missing_param_ty(x) -> Int { x }\n";
    let param_report = run_full_deep_check("missing_param.gift", missing_param);
    assert!(!param_report.passed);
    assert!(
        param_report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_TYPE_BOUNDARY_SIGNATURE_REQUIRED),
        "expected E-TYPE-BOUNDARY-SIGNATURE-REQUIRED for untyped param in {:?}",
        param_report.findings
    );

    let missing_ret = "fn missing_ret_ty(x: Int) { x }\n";
    let ret_report = run_full_deep_check("missing_ret.gift", missing_ret);
    assert!(!ret_report.passed);
    assert!(
        ret_report
            .findings
            .iter()
            .any(|f| f.code == ERR_E_TYPE_BOUNDARY_SIGNATURE_REQUIRED),
        "expected E-TYPE-BOUNDARY-SIGNATURE-REQUIRED for missing return type in {:?}",
        ret_report.findings
    );
}

mod adr073_pipeline_invariants_tests {
    use super::super::{check_p1_canonical_pipeline, verify_adr073_pipeline_invariants};

    #[test]
    fn adr073_three_zone_boundary_and_p1_surface_invariants_hold() {
        assert!(verify_adr073_pipeline_invariants());
    }

    #[test]
    fn p1_canonical_pipeline_checks_valid_source_and_rejects_legacy_syntax() {
        let valid = "\
type Account { balance: Int }
unit Ledger { total: Int }
fn credit(a: Int, amt: Int) -> Int {
    bind next = a + amt
    next
}
";
        let report = check_p1_canonical_pipeline("p1_pipeline_demo", valid)
            .expect("canonical P-1 pipeline must accept valid P-1 source");
        assert_eq!(report.module_name, "p1_pipeline_demo");
        assert_eq!(report.lowered_program.records.len(), 2);
        assert_eq!(report.lowered_program.functions.len(), 1);
        assert_eq!(report.spine_report.hir_types, 1);
        assert_eq!(report.spine_report.hir_units, 1);
        assert_eq!(report.spine_report.hir_fns, 1);
        assert!(report.spine_report.wall2_tag.starts_with("GFC1-V2-P1:"));

        let bad = "@pure\nfn bad() -> Int {\n    bind x = 1;\n    x\n}\n";
        assert!(check_p1_canonical_pipeline("p1_pipeline_bad", bad).is_err());
    }
}
