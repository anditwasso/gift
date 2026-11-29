//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Unit tests for Stage 5 Wall 2 verification and proof-erasure metadata synthesis.

use super::linear_eval::{
    AstLinearForm, eval_bool_expr_on_state, eval_int_expr_on_state, expr_to_linear_form,
};
use super::*;
use crate::diagnostic_catalog_ssot::ERR_E_VER_WALL2_REJECTED;
use crate::{BinOp, DesignSpecItem, Expr};
use std::collections::BTreeMap;

const ERR_E_LIMIT_STACK_LAW: &str = "E-LIMIT-STACK-LAW";
const ERR_E_VER_CONSERVATION_VIOLATED: &str = "E-VER-CONSERVATION-VIOLATED";
const ERR_E_VER_INIT_INVARIANT_VIOLATED: &str = "E-VER-INIT-INVARIANT-VIOLATED";
const ERR_E_VER_NONLINEAR_TRANSITION: &str = "E-VER-NONLINEAR-TRANSITION";
const ERR_E_VER_NONNEG_VIOLATED: &str = "E-VER-NONNEG-VIOLATED";
const ERR_E_VER_UNKNOWN_STATE: &str = "E-VER-UNKNOWN-STATE";

#[test]
fn valid_conserving_vault_passes_live_wall2_and_produces_proof_erasure_metadata() {
    let src = r#"
        spec conserves ledger_total(alice: Int, bob: Int, amt: Int);

        design Vault {
            state alice: Int = 1000;
            state bob: Int = 500;
            on Transfer(amt: Int) when alice >= 100 {
                alice = alice -? 100;
                bob = bob +? 100;
            }
            spec must alice >= 0;
            spec must bob >= 0;
            spec conserves alice + bob;
        }
    "#;

    let program = crate::parse(src).expect("valid vault .gift source must parse");
    let verified = verify_program_spine(&program).expect("conserving vault must pass Wall 2");

    assert!(verified.all_wall2_verified);
    assert_eq!(verified.spec_receipt_count, 1);
    assert_eq!(verified.design_certs.len(), 1);

    let cert = &verified.design_certs[0];
    assert_eq!(cert.design_name, "Vault");
    assert!(cert.wall2_verified);
    assert!(cert.proof_steps >= 10);
    assert!(
        cert.receipt_digest.starts_with("gfc1v2:"),
        "expected gfc1v2 receipt digest, got {}",
        cert.receipt_digest
    );

    let erasure = derive_proof_erasure_metadata(&program, &verified);
    assert_eq!(erasure.len(), 1);
    assert_eq!(erasure[0].design_name, "Vault");
    assert_eq!(erasure[0].verified_ranges["alice"].min, 0);
    assert_eq!(erasure[0].verified_ranges["alice"].max, 1500);
    assert_eq!(erasure[0].verified_ranges["bob"].max, 1500);
    assert_eq!(erasure[0].checks_eliminated, 2);
    assert_eq!(erasure[0].checks_retained, 0);
}

#[test]
fn valid_symbolic_parameter_vault_passes_live_wall2() {
    let src = r#"
        design SymbolicVault {
            state alice: Int = 750;
            state bob: Int = 250;
            on Transfer(amt: Int) when alice >= amt {
                alice = alice -? amt;
                bob = bob +? amt;
            }
            on Refund(amt: Int) when bob >= amt {
                bob = bob -? amt;
                alice = alice +? amt;
            }
            spec must alice >= 0;
            spec must bob >= 0;
            spec conserves alice + bob;
        }
    "#;

    let program = crate::parse(src).expect("valid symbolic vault must parse");
    let verified =
        verify_program_spine(&program).expect("symbolic conserving vault must pass Wall 2");

    assert!(verified.all_wall2_verified);
    assert_eq!(verified.spec_receipt_count, 0);
    assert_eq!(verified.design_certs.len(), 1);
    assert_eq!(verified.design_certs[0].design_name, "SymbolicVault");
    assert!(verified.design_certs[0].wall2_verified);
    assert!(verified.design_certs[0].proof_steps >= 15);
}

#[test]
fn leaking_transition_returns_concrete_counterexample() {
    let src = r#"
        design LeakingVault {
            state alice: Int = 1000;
            state bob: Int = 0;
            on Leak(amt: Int) when alice >= 100 {
                alice = alice -? 100;
                bob = bob +? 95;
            }
            spec must alice >= 0;
            spec must bob >= 0;
            spec conserves alice + bob;
        }
    "#;

    let program = crate::parse(src).expect("leaking vault .gift source must parse");
    let diags = verify_program_spine(&program)
        .expect_err("leaking transition must fail conservation verification");

    assert_eq!(diags.len(), 1);
    let d = &diags[0];
    assert_eq!(d.code, ERR_E_VER_CONSERVATION_VIOLATED);
    assert_eq!(d.design_name, "LeakingVault");
    assert_eq!(d.transition, "Leak");
    assert!(
        d.reason.contains("-5"),
        "expected net delta -5 in diagnostic reason, got: {}",
        d.reason
    );
    assert!(d.counterexample["alice"] >= 100);
    assert!(d.counterexample["bob"] >= 0);
    assert!(!d.fix_hint.is_empty());
}

#[test]
fn insufficient_guard_returns_non_negativity_counterexample() {
    let src = r#"
        design UnderflowVault {
            state alice: Int = 1000;
            state bob: Int = 0;
            on Withdraw(amt: Int) when alice >= 40 {
                alice = alice -? 100;
                bob = bob +? 100;
            }
            spec must alice >= 0;
            spec must bob >= 0;
            spec conserves alice + bob;
        }
    "#;

    let program = crate::parse(src).expect("underflow vault .gift source must parse");
    let diags = verify_program_spine(&program)
        .expect_err("insufficient guard must fail non-negativity verification");

    assert_eq!(diags.len(), 1);
    let d = &diags[0];
    assert_eq!(d.code, ERR_E_VER_NONNEG_VIOLATED);
    assert_eq!(d.design_name, "UnderflowVault");
    assert_eq!(d.transition, "Withdraw");
    assert!(
        d.reason.contains("non-negativity violated"),
        "expected non-negativity reason, got: {}",
        d.reason
    );
    assert_eq!(d.counterexample["alice"], 40);
    assert_eq!(d.counterexample["alice"] - 100, -60);
}

#[test]
fn insufficient_constant_guard_for_symbolic_debit_returns_counterexample() {
    let src = r#"
        design SymbolicUnderflowVault {
            state alice: Int = 1000;
            state bob: Int = 0;
            on Drain(amt: Int) when alice >= 50 {
                alice = alice -? amt;
                bob = bob +? amt;
            }
            spec must alice >= 0;
            spec must bob >= 0;
            spec conserves alice + bob;
        }
    "#;

    let program = crate::parse(src).expect("symbolic underflow vault must parse");
    let diags = verify_program_spine(&program)
        .expect_err("constant guard on unbounded symbolic debit must fail");

    assert_eq!(diags.len(), 1);
    let d = &diags[0];
    assert_eq!(d.code, ERR_E_VER_NONNEG_VIOLATED);
    assert_eq!(d.design_name, "SymbolicUnderflowVault");
    assert_eq!(d.transition, "Drain");
    assert_eq!(d.counterexample["alice"], 50);
    assert!(
        d.counterexample["amt"] > 50,
        "expected witness amt > 50, got: {:?}",
        d.counterexample
    );
}

#[test]
fn pure_program_with_no_designs_passes_cleanly() {
    let src = r#"
        fn double(x: Int) -> Int {
            x *? 2
        }

        fn main() -> Int {
            let a = double(20);
            a +? 2
        }
    "#;

    let program = crate::parse(src).expect("pure program must parse");
    let verified = verify_program_spine(&program).expect("pure program with no designs must pass");

    assert!(verified.design_certs.is_empty());
    assert_eq!(verified.spec_receipt_count, 0);
    assert!(verified.all_wall2_verified);
}

#[test]
fn reversed_guard_orientation_and_compound_conjunctive_guard_passes_wall2() {
    let src = r#"
        design ReversedGuardVault {
            state from_bal: Int = 500;
            state to_bal: Int = 250;
            on Transfer(amt: Int) when if amt <= from_bal { amt > 0 } else { false } {
                from_bal = from_bal -? amt;
                to_bal = to_bal +? amt;
            }
            on Reclaim(amt: Int) when and(amt >= 0, amt <= to_bal) {
                to_bal = to_bal -? amt;
                from_bal = from_bal +? amt;
            }
            spec must from_bal >= 0;
            spec must to_bal >= 0;
            spec conserves from_bal + to_bal;
        }
    "#;

    let program = crate::parse(src).expect("reversed compound guard vault must parse");
    let verified = verify_program_spine(&program)
        .expect("reversed orientation and compound conjunctive guards must pass Wall 2");

    assert!(verified.all_wall2_verified);
    assert_eq!(verified.design_certs.len(), 1);
    let cert = &verified.design_certs[0];
    assert_eq!(cert.design_name, "ReversedGuardVault");
    assert!(cert.wall2_verified);
    assert!(cert.receipt_digest.starts_with("gfc1v2:"));
}

#[test]
fn multi_transition_three_state_escrow_conservation_passes_wall2() {
    let src = r#"
        design ThreeStateEscrow {
            state buyer: Int = 1000;
            state escrow: Int = 0;
            state seller: Int = 0;
            on Deposit(amt: Int) when if buyer >= amt { amt > 0 } else { false } {
                buyer = buyer -? amt;
                escrow = escrow +? amt;
            }
            on Release(amt: Int) when if amt <= escrow { amt > 0 } else { false } {
                escrow = escrow -? amt;
                seller = seller +? amt;
            }
            on Refund(amt: Int) when and(amt >= 1, amt <= escrow) {
                escrow = escrow -? amt;
                buyer = buyer +? amt;
            }
            spec must buyer >= 0;
            spec must escrow >= 0;
            spec must seller >= 0;
            spec conserves buyer + escrow;
            spec conserves escrow + seller;
        }
    "#;

    let program = crate::parse(src).expect("3-state escrow design must parse");
    let verified =
        verify_program_spine(&program).expect("multi-transition 3-state escrow must pass Wall 2");

    assert!(verified.all_wall2_verified);
    assert_eq!(verified.design_certs.len(), 1);
    let cert = &verified.design_certs[0];
    assert_eq!(cert.design_name, "ThreeStateEscrow");
    assert!(cert.wall2_verified);
    assert!(cert.proof_steps >= 20);
    assert!(cert.receipt_digest.starts_with("gfc1v2:"));

    let erasure = derive_proof_erasure_metadata(&program, &verified);
    assert_eq!(erasure.len(), 1);
    assert_eq!(erasure[0].verified_ranges["buyer"].max, 1000);
    assert_eq!(erasure[0].verified_ranges["escrow"].max, 1000);
    assert_eq!(erasure[0].verified_ranges["seller"].max, 1000);
}

#[test]
fn nonlinear_update_and_unknown_state_emit_explicit_diagnostics() {
    let nonlinear_src = r#"
        design NonlinearVault {
            state alice: Int = 100;
            state bob: Int = 0;
            state bonus: Int = 0;
            on Compound(amt: Int) when alice >= amt {
                alice = alice -? amt;
                bob = bob +? amt;
                bonus = amt *? amt;
            }
            spec must alice >= 0;
            spec must bob >= 0;
            spec conserves alice + bob;
        }
    "#;

    let program = crate::parse(nonlinear_src).expect("nonlinear vault must parse");
    let diags =
        verify_program_spine(&program).expect_err("non-linear update must not be silently skipped");

    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ERR_E_VER_NONLINEAR_TRANSITION);
    assert_eq!(diags[0].design_name, "NonlinearVault");
    assert_eq!(diags[0].transition, "Compound");
    assert!(!diags[0].fix_hint.is_empty());

    let unknown_src = r#"
        design UnknownStateVault {
            state alice: Int = 100;
            state bob: Int = 0;
            on GhostDebit(amt: Int) when alice >= amt {
                alice = alice -? mystery;
                bob = bob +? amt;
            }
            spec conserves alice + bob;
        }
    "#;

    let unknown_prog = crate::parse(unknown_src).expect("unknown-state vault must parse");
    let unknown_diags = verify_program_spine(&unknown_prog)
        .expect_err("unknown variable in update must emit E-VER-UNKNOWN-STATE");

    assert_eq!(unknown_diags.len(), 1);
    assert_eq!(unknown_diags[0].code, ERR_E_VER_UNKNOWN_STATE);
    assert_eq!(unknown_diags[0].design_name, "UnknownStateVault");
    assert_eq!(unknown_diags[0].transition, "GhostDebit");
}

#[test]
fn concrete_counterexample_witness_verifies_invariant_violation() {
    let src = r#"
        design WeakCompoundGuardVault {
            state vault: Int = 500;
            state payout: Int = 0;
            on Payout(amt: Int) when if amt > 0 { vault >= 25 } else { false } {
                vault = vault -? amt;
                payout = payout +? amt;
            }
            spec must vault >= 0;
            spec must payout >= 0;
            spec conserves vault + payout;
        }
    "#;

    let program = crate::parse(src).expect("weak compound guard vault must parse");
    let diags = verify_program_spine(&program)
        .expect_err("weak compound guard must synthesize concrete counterexample");

    assert_eq!(diags.len(), 1);
    let d = &diags[0];
    assert_eq!(d.code, ERR_E_VER_NONNEG_VIOLATED);
    assert_eq!(d.design_name, "WeakCompoundGuardVault");
    assert_eq!(d.transition, "Payout");

    let pre_vault = d.counterexample["vault"];
    let witness_amt = d.counterexample["amt"];
    assert_eq!(pre_vault, 25);
    assert!(witness_amt > 0, "witness amt must satisfy `amt > 0`");
    assert!(
        pre_vault - witness_amt < 0,
        "concrete counterexample must violate `vault >= 0` post-state: pre_vault={pre_vault}, amt={witness_amt}"
    );
}
#[test]
fn native_and_guard_and_unary_not_forbid_pass_wall2() {
    let src = r#"
        design NativeBoolVault {
            state buyer: Int = 1000;
            state seller: Int = 0;
            on Pay(amt: Int) when buyer >= amt {
                buyer = buyer -? amt;
                seller = seller +? amt;
            }
            spec conserves buyer + seller;
        }
    "#;

    let mut program = crate::parse(src).expect("base vault must parse");
    let design = &mut program.designs[0];

    // Replace guard with native `amt > 0 && amt <= buyer`.
    design.transitions[0].guard = Some(Expr::BinOp {
        op: BinOp::And,
        lhs: Box::new(Expr::BinOp {
            op: BinOp::Gt,
            lhs: Box::new(Expr::Var("amt".to_string())),
            rhs: Box::new(Expr::IntLit(0)),
        }),
        rhs: Box::new(Expr::BinOp {
            op: BinOp::Le,
            lhs: Box::new(Expr::Var("amt".to_string())),
            rhs: Box::new(Expr::Var("buyer".to_string())),
        }),
    });

    // Add `spec forbid (buyer < 0 || seller < 0);` represented as `Must(UnaryNot(Or(...)))`.
    design
        .specs
        .push(DesignSpecItem::Must(Expr::UnaryNot(Box::new(
            Expr::BinOp {
                op: BinOp::Or,
                lhs: Box::new(Expr::BinOp {
                    op: BinOp::Lt,
                    lhs: Box::new(Expr::Var("buyer".to_string())),
                    rhs: Box::new(Expr::IntLit(0)),
                }),
                rhs: Box::new(Expr::BinOp {
                    op: BinOp::Lt,
                    lhs: Box::new(Expr::Var("seller".to_string())),
                    rhs: Box::new(Expr::IntLit(0)),
                }),
            },
        ))));

    let verified = verify_program_spine(&program)
        .expect("native `&&` guard and `spec forbid` De Morgan invariant must pass Wall 2");
    assert!(verified.all_wall2_verified);
    assert_eq!(verified.design_certs.len(), 1);
    assert!(verified.design_certs[0].wall2_verified);

    // Also verify De Morgan guard `!(amt <= 0 || amt > buyer)` passes Wall 2.
    program.designs[0].transitions[0].guard = Some(Expr::UnaryNot(Box::new(Expr::BinOp {
        op: BinOp::Or,
        lhs: Box::new(Expr::BinOp {
            op: BinOp::Le,
            lhs: Box::new(Expr::Var("amt".to_string())),
            rhs: Box::new(Expr::IntLit(0)),
        }),
        rhs: Box::new(Expr::BinOp {
            op: BinOp::Gt,
            lhs: Box::new(Expr::Var("amt".to_string())),
            rhs: Box::new(Expr::Var("buyer".to_string())),
        }),
    })));

    let verified_demorgan =
        verify_program_spine(&program).expect("De Morgan negated `||` guard must pass Wall 2");
    assert!(verified_demorgan.all_wall2_verified);
}

#[test]
fn forbid_unary_not_catches_underflow_and_init_violation() {
    let src = r#"
        design ForbidVault {
            state alice: Int = 500;
            state bob: Int = 0;
            on Drain(amt: Int) when alice >= 10 {
                alice = alice -? amt;
                bob = bob +? amt;
            }
            spec conserves alice + bob;
        }
    "#;

    // Case 1: `spec forbid alice < 0;` enforces non-negativity and catches underflow.
    let mut prog_underflow = crate::parse(src).expect("base forbid vault must parse");
    prog_underflow.designs[0]
        .specs
        .push(DesignSpecItem::Must(Expr::UnaryNot(Box::new(
            Expr::BinOp {
                op: BinOp::Lt,
                lhs: Box::new(Expr::Var("alice".to_string())),
                rhs: Box::new(Expr::IntLit(0)),
            },
        ))));
    let diags = verify_program_spine(&prog_underflow)
        .expect_err("`spec forbid alice < 0` must catch insufficiently guarded debit");
    assert_eq!(diags[0].code, ERR_E_VER_NONNEG_VIOLATED);

    // Case 2: `spec forbid alice == 500;` catches initial-state violation via boolean evaluation.
    let mut prog_init = crate::parse(src).expect("base forbid vault must parse");
    prog_init.designs[0]
        .specs
        .push(DesignSpecItem::Must(Expr::UnaryNot(Box::new(
            Expr::BinOp {
                op: BinOp::Eq,
                lhs: Box::new(Expr::Var("alice".to_string())),
                rhs: Box::new(Expr::IntLit(500)),
            },
        ))));
    let init_diags = verify_program_spine(&prog_init)
        .expect_err("`spec forbid alice == 500` must fail on initial state alice = 500");
    assert_eq!(init_diags[0].code, ERR_E_VER_INIT_INVARIANT_VIOLATED);
}

#[test]
fn checked_div_mod_and_bool_eval_behave_soundly() {
    let mut env = BTreeMap::new();
    env.insert("x".to_string(), 25);
    env.insert("y".to_string(), 4);

    let div_const = Expr::BinOp {
        op: BinOp::CheckedDiv,
        lhs: Box::new(Expr::IntLit(20)),
        rhs: Box::new(Expr::IntLit(4)),
    };
    assert_eq!(
        expr_to_linear_form(&div_const),
        Some(AstLinearForm::constant(5))
    );

    let mod_const = Expr::BinOp {
        op: BinOp::CheckedMod,
        lhs: Box::new(Expr::IntLit(23)),
        rhs: Box::new(Expr::IntLit(5)),
    };
    assert_eq!(
        expr_to_linear_form(&mod_const),
        Some(AstLinearForm::constant(3))
    );

    let div_var = Expr::BinOp {
        op: BinOp::CheckedDiv,
        lhs: Box::new(Expr::Var("x".to_string())),
        rhs: Box::new(Expr::Var("y".to_string())),
    };
    assert_eq!(expr_to_linear_form(&div_var), None);
    assert_eq!(eval_int_expr_on_state(&div_var, &env), Some(6));

    let mod_var = Expr::BinOp {
        op: BinOp::CheckedMod,
        lhs: Box::new(Expr::Var("x".to_string())),
        rhs: Box::new(Expr::Var("y".to_string())),
    };
    assert_eq!(expr_to_linear_form(&mod_var), None);
    assert_eq!(eval_int_expr_on_state(&mod_var, &env), Some(1));

    let bool_expr = Expr::UnaryNot(Box::new(Expr::BinOp {
        op: BinOp::Or,
        lhs: Box::new(Expr::BinOp {
            op: BinOp::Eq,
            lhs: Box::new(div_var),
            rhs: Box::new(Expr::IntLit(99)),
        }),
        rhs: Box::new(Expr::BinOp {
            op: BinOp::Eq,
            lhs: Box::new(mod_var),
            rhs: Box::new(Expr::IntLit(0)),
        }),
    }));
    assert_eq!(eval_bool_expr_on_state(&bool_expr, &env), Some(true));
}

#[test]
fn stage5_wall2_22_opcode_gfc1_v2_contract_is_fail_closed() {
    assert_eq!(WALL2_GFC1_V2_OPCODES.len(), 22);
    for pair in WALL2_GFC1_V2_OPCODES.windows(2) {
        assert!(
            pair[0] < pair[1],
            "WALL2_GFC1_V2_OPCODES must be strictly ascending: 0x{:02X} vs 0x{:02X}",
            pair[0],
            pair[1]
        );
    }

    // Non-strict mode accepts all 22 canonical opcodes including DevHole (0xFF).
    assert_eq!(
        validate_gfc1_v2_opcode_stream(&WALL2_GFC1_V2_OPCODES, false),
        Ok(22)
    );

    // Strict mode accepts all 21 non-DevHole opcodes and unconditionally rejects 0xFF.
    let strict_21 = &WALL2_GFC1_V2_OPCODES[..21];
    assert_eq!(validate_gfc1_v2_opcode_stream(strict_21, true), Ok(21));
    let dev_hole_err = validate_gfc1_v2_opcode_stream(&WALL2_GFC1_V2_OPCODES, true)
        .expect_err("DevHole (0xFF) must be rejected in strict mode");
    assert_eq!(dev_hole_err.code, ERR_E_VER_WALL2_REJECTED);

    // 0x00 and undefined opcode bytes fail closed in both strict and non-strict modes.
    for invalid_byte in [0x00u8, 0x0C, 0x0F, 0x1A, 0x7F, 0xFE] {
        let strict_err = validate_gfc1_v2_opcode_stream(&[0x01, invalid_byte], true)
            .expect_err("invalid opcode must fail closed in strict mode");
        assert_eq!(strict_err.code, ERR_E_VER_WALL2_REJECTED);
        let lax_err = validate_gfc1_v2_opcode_stream(&[0x01, invalid_byte], false)
            .expect_err("invalid opcode must fail closed in non-strict mode");
        assert_eq!(lax_err.code, ERR_E_VER_WALL2_REJECTED);
    }

    // Hollow empty opcode stream fails closed.
    let empty_err = validate_gfc1_v2_opcode_stream(&[], true)
        .expect_err("empty opcode stream must fail closed");
    assert_eq!(empty_err.code, ERR_E_VER_WALL2_REJECTED);
}

#[test]
fn stage5_wall2_domain18_gftspan2_and_gfc1_cert_sha256_alignment() {
    assert!(verify_wall2_domain_tags_aligned().is_ok());
    assert_eq!(WALL2_DOMAIN_CERT_V2, b"GIFT:GFC1:V2:CERT\0");
    assert_eq!(WALL2_DOMAIN_GFTSPAN2_FILE, b"GIFT:GFTSPAN2:FILE:V1\0");

    let payload = b"vault_transfer_v1";
    let cert_digest_a = compute_wall2_domain_sha256(WALL2_DOMAIN_CERT_V2, payload);
    let cert_digest_b = compute_wall2_domain_sha256(WALL2_DOMAIN_CERT_V2, payload);
    let span_digest = compute_wall2_domain_sha256(WALL2_DOMAIN_GFTSPAN2_FILE, payload);

    assert_eq!(cert_digest_a, cert_digest_b);
    assert_ne!(cert_digest_a, [0u8; 32]);
    assert_ne!(
        cert_digest_a, span_digest,
        "distinct domain tags must produce distinct SHA-256 digests on identical payloads"
    );
}

#[test]
fn stage5_target_stack_policy_threads_without_hardcoded_fallback() {
    let embedded = Stage5TargetStackPolicy::embedded_core_m0();
    assert_eq!(embedded.effective_max_stack_bytes(), Ok(16_384));
    assert_eq!(
        embedded.to_verifier_cli_args(),
        Ok(vec![
            "--thread-stack-bytes".to_string(),
            "65536".to_string(),
            "--max-stack-bytes".to_string(),
            "16384".to_string(),
        ])
    );

    // Larger target thread stacks derive >16 KiB step caps without hardcoded 16 KiB clamping.
    let server = Stage5TargetStackPolicy::new(2 * 1024 * 1024, None);
    assert_eq!(server.effective_max_stack_bytes(), Ok(524_288));

    let custom = Stage5TargetStackPolicy::new(128 * 1024, Some(32 * 1024));
    assert_eq!(custom.effective_max_stack_bytes(), Ok(32_768));
    let budget = custom
        .to_stack_budget()
        .expect("valid 128 KiB / 32 KiB policy must convert to StackBudget");
    assert_eq!(budget.thread_stack_bytes, 131_072);
    assert_eq!(budget.max_step_stack_bytes, 32_768);
    assert_eq!(Stage5TargetStackPolicy::from_stack_budget(budget), custom);

    // Class 1 relational law violations must fail closed with E-LIMIT-STACK-LAW.
    for invalid_policy in [
        Stage5TargetStackPolicy::new(64 * 1024, Some(16 * 1024 + 1)),
        Stage5TargetStackPolicy::new(64 * 1024, Some(0)),
        Stage5TargetStackPolicy::new(0, None),
        Stage5TargetStackPolicy::new(3, None),
    ] {
        let err = invalid_policy
            .effective_max_stack_bytes()
            .expect_err("invalid Class 1 stack policy must fail closed");
        assert_eq!(err.code, ERR_E_LIMIT_STACK_LAW);
    }
}

#[test]
fn verify_program_spine_with_stack_policy_enforces_cross_boundary_contract() {
    let src = r#"
        design PolicyVault {
            state alice: Int = 500;
            state bob: Int = 500;
            on Transfer(amt: Int) when alice >= amt {
                alice = alice -? amt;
                bob = bob +? amt;
            }
            spec must alice >= 0;
            spec must bob >= 0;
            spec conserves alice + bob;
        }
    "#;

    let program = crate::parse(src).expect("valid policy vault must parse");
    let server_policy = Stage5TargetStackPolicy::new(128 * 1024, Some(32 * 1024));
    let verified = verify_program_spine_with_stack_policy(&program, server_policy)
        .expect("valid vault + valid server TargetStackPolicy must pass");
    assert!(verified.verified.all_wall2_verified);
    assert_eq!(verified.stack_policy, server_policy);
    assert_eq!(verified.effective_max_stack_bytes, 32_768);
    assert_eq!(verified.gfc1_opcode_count, 22);
    assert_eq!(verified.gfc1_cert_domain_tag, b"GIFT:GFC1:V2:CERT\0");
    assert_eq!(verified.gftspan2_domain_tag, b"GIFT:GFTSPAN2:FILE:V1\0");

    // Even for a valid program, an invalid Class 1 stack policy must fail closed.
    let invalid_policy = Stage5TargetStackPolicy::new(64 * 1024, Some(16 * 1024 + 1));
    let diags = verify_program_spine_with_stack_policy(&program, invalid_policy)
        .expect_err("exceeding thread_stack_bytes / 4 must fail closed");
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ERR_E_LIMIT_STACK_LAW);
}

#[test]
fn type_owned_invariants_pass_stage3_stage4_stage5_end_to_end_with_wall2_certs() {
    let ir_src = r#"
        type Counter = { value: Int };

        fn make_valid_counter() -> Counter {
            Counter { value: 25 }
        }
    "#;
    let p1_src = r#"
type Counter {
    value: Int = 0
    always value >= 0
    keep value >= old.value
    never value < 0
    fn increment(self: Counter, by: Int) -> Counter { Counter(value: self.value + by) }
}
"#;

    let program = crate::parse(ir_src).expect("valid record program must parse");
    let thir = crate::spine_stage3_thir::check_program_to_thir_with_source(&program, p1_src)
        .expect("Stage 3 THIR must succeed");
    let mir = crate::spine_stage4_mir::lower_and_optimize_mir_with_thir(&program, &thir)
        .expect("Stage 4 MIR must succeed");
    let verified = verify_program_spine_with_mir(&program, &mir)
        .expect("valid type-owned invariants must pass Stage 5 Wall 2 verification");

    assert!(verified.all_wall2_verified);
    assert_eq!(verified.type_invariant_certs.len(), 3);
    assert_eq!(verified.type_invariant_certs[0].type_name, "Counter");
    assert_eq!(verified.type_invariant_certs[0].kind, "always");
    assert_eq!(verified.type_invariant_certs[0].checked_construction_sites, 1);
    assert_eq!(verified.type_invariant_certs[1].kind, "keep");
    assert_eq!(verified.type_invariant_certs[2].kind, "never");
    assert_eq!(verified.type_invariant_certs[2].checked_construction_sites, 1);
    for cert in &verified.type_invariant_certs {
        assert!(cert.wall2_verified);
        assert!(cert.proof_steps >= 4);
        assert!(
            cert.receipt_digest.starts_with("gfc1v2:"),
            "expected gfc1v2 receipt digest, got {}",
            cert.receipt_digest
        );
    }
}

#[test]
fn type_owned_always_invariant_violation_rejected_with_counterexample() {
    let ir_src = r#"
        type Counter = { value: Int };

        fn make_negative_counter() -> Counter {
            Counter { value: -5 }
        }
    "#;
    let p1_src = r#"
type Counter {
    value: Int = 0
    always value >= 0
}
"#;

    let program = crate::parse(ir_src).expect("record program must parse");
    let diags = verify_program_spine_with_source(&program, p1_src)
        .expect_err("construction site violating `always value >= 0` must be rejected");

    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ERR_E_VER_TYPE_INVARIANT_VIOLATED);
    assert_eq!(diags[0].design_name, "type::Counter");
    assert_eq!(diags[0].transition, "make_negative_counter::Counter#ctor");
    assert_eq!(diags[0].counterexample.get("value"), Some(&-5));
}

#[test]
fn type_owned_never_invariant_violation_rejected_with_counterexample() {
    let ir_src = r#"
        type Wallet = { balance: Int };

        fn make_overdrawn_wallet() -> Wallet {
            Wallet { balance: -1 }
        }
    "#;
    let p1_src = r#"
type Wallet {
    balance: Int = 0
    never balance < 0
}
"#;

    let program = crate::parse(ir_src).expect("record program must parse");
    let diags = verify_program_spine_with_source(&program, p1_src)
        .expect_err("construction site violating `never balance < 0` must be rejected");

    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ERR_E_VER_TYPE_INVARIANT_VIOLATED);
    assert_eq!(diags[0].design_name, "type::Wallet");
    assert_eq!(diags[0].counterexample.get("balance"), Some(&-1));
}

#[test]
fn type_owned_statically_contradictory_invariant_rejected() {
    let ir_src = r#"
        type Impossible = { x: Int };
    "#;
    let p1_src = r#"
type Impossible {
    x: Int = 0
    always 1 == 2
}
"#;

    let program = crate::parse(ir_src).expect("record program must parse");
    let diags = verify_program_spine_with_source(&program, p1_src)
        .expect_err("contradictory `always 1 == 2` invariant must fail closed");

    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ERR_E_VER_TYPE_INVARIANT_VIOLATED);
    assert_eq!(diags[0].design_name, "type::Impossible");
}
