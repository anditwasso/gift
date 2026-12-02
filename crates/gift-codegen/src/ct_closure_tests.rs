// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `ct_closure`.

use super::*;

#[test]
fn downward_ct_closure_promotes_callees_and_passes_clean_ct() {
    let fns = vec![
        CtFunction {
            name: "hmac_verify".into(),
            is_ct_entry: true,
            ops: vec![
                CtOp::DirectCall {
                    callee: "ct_eq_bytes".into(),
                },
                CtOp::CtSelect { cond_secret: true },
            ],
        },
        CtFunction {
            name: "ct_eq_bytes".into(),
            is_ct_entry: false,
            ops: vec![CtOp::CtAlu],
        },
    ];
    let res = run_ct_closure_pass(&fns);
    assert!(res.violations.is_empty());
    assert!(res.ct_section_functions.contains("hmac_verify"));
    assert!(res.ct_section_functions.contains("ct_eq_bytes"));
}

#[test]
fn rejects_all_four_g_ct_violations_even_in_transitive_callee() {
    let fns = vec![
        CtFunction {
            name: "sign_tx".into(),
            is_ct_entry: true,
            ops: vec![CtOp::DirectCall {
                callee: "helper".into(),
            }],
        },
        CtFunction {
            name: "helper".into(),
            is_ct_entry: false,
            ops: vec![
                CtOp::Branch { cond_secret: true },
                CtOp::Load { index_secret: true },
                CtOp::DivRem {
                    operand_secret: true,
                },
                CtOp::IndirectPortCall {
                    port_name: "HashPort".into(),
                },
            ],
        },
    ];
    let res = run_ct_closure_pass(&fns);
    assert_eq!(res.violations.len(), 4);
}
