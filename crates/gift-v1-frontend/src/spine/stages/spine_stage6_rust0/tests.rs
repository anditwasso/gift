//! @spec(SPEC-M4)
//! Unit tests for Stage 5->6 Rust-0 Master Codegen Bridge.
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::*;
use crate::diagnostic_catalog_ssot::ERR_E_EFF_UNDECLARED;

#[test]
fn lowers_pure_function_with_borrow_first_str_and_checked_math() {
    let src = r#"
        fn price_with_tier(tier: Str, base: Int, fee: Int) -> Int {
            if tier == "vip" {
                base +? fee
            } else {
                base *? 2 +? fee
            }
        }
    "#;

    let prog = crate::parse(src).expect("valid Gift program");
    let artifact = emit_program_rust0("gift_tier_pricing", &prog).expect("rust0 emit");

    assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
    assert!(!artifact.lib_rs.contains("unsafe {"));
    assert!(artifact.hot_path_zero_alloc);
    assert!(
        artifact
            .lib_rs
            .contains("pub fn price_with_tier(tier: &str, base: i128, fee: i128) -> i128")
    );
    assert!(artifact.lib_rs.contains(".checked_add("));
    assert!(artifact.lib_rs.contains(".checked_mul("));
    assert!(artifact.cargo_toml.contains("edition = \"2024\""));
    assert!(artifact.cargo_toml.contains("lto = \"fat\""));
    assert!(artifact.cargo_toml.contains("codegen-units = 1"));
}

#[test]
fn lowers_var_and_for_loop_cleanly_without_unused_warnings() {
    let src = r#"
        fn accumulate_steps(n: Int) -> Int {
            var total: Int = 0;
            for i in 0..n {
                total = total +? i;
            }
            for unused_idx in 0..3 {
                total = total +? 1;
            }
            total
        }
    "#;

    let prog = crate::parse(src).expect("valid Gift loop program");
    let artifact = emit_program_rust0("gift_loop_acc", &prog).expect("rust0 emit");

    assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
    assert!(artifact.lib_rs.contains("let mut total: i128 = 0_i128;"));
    assert!(artifact.lib_rs.contains("for i in 0_i128..n {"));
    assert!(artifact.lib_rs.contains("for _ in 0_i128..3_i128 {"));
    assert!(artifact.hot_path_zero_alloc);
}

#[test]
fn lowers_records_enums_and_exhaustive_match_with_derives() {
    let src = r#"
        type Ledger = {
            from_bal: Int,
            to_bal: Int,
        };

        type TxKind = Transfer | Fee | Refund;

        fn apply_tx(ledger: Ledger, kind: TxKind, amt: Int) -> Ledger {
            let next_from: Int = match kind {
                TxKind.Transfer => ledger.from_bal -? amt,
                TxKind.Fee => ledger.from_bal -? amt,
                TxKind.Refund => ledger.from_bal +? amt,
            };
            let next_to: Int = match kind {
                TxKind.Transfer => ledger.to_bal +? amt,
                TxKind.Fee => ledger.to_bal,
                TxKind.Refund => ledger.to_bal -? amt,
            };
            Ledger { from_bal: next_from, to_bal: next_to }
        }
    "#;

    let prog = crate::parse(src).expect("valid Gift record/enum program");
    let artifact = emit_program_rust0("gift_ledger_types", &prog).expect("rust0 emit");

    assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
    assert!(
        artifact
            .lib_rs
            .contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct Ledger")
    );
    assert!(
        artifact
            .lib_rs
            .contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub enum TxKind")
    );
    assert!(
        artifact
            .lib_rs
            .contains("pub fn apply_tx(ledger: &Ledger, kind: &TxKind, amt: i128) -> Ledger")
    );
    assert!(artifact.lib_rs.contains("TxKind::Transfer =>"));
    assert!(artifact.lib_rs.contains("TxKind::Fee =>"));
    assert!(artifact.lib_rs.contains("TxKind::Refund =>"));
    assert!(artifact.hot_path_zero_alloc);
}

#[test]
fn lowers_canonical_check_fail_to_typed_result_error_variant() {
    let src = r#"
        type CounterError = | NegativeDelta

        fn step_counter(delta: Int) -> Outcome<Int, CounterError> {
            check delta >= 0 else .NegativeDelta
            Ok(delta)
        }
    "#;

    let prog = crate::unified_direct_lower::lower_p1_source_direct(src)
        .expect("canonical P-1 source should lower to Program IR");
    let artifact = emit_program_rust0("gift_counter", &prog).expect("rust0 emit");

    assert!(
        artifact
            .lib_rs
            .contains("pub enum CounterError {\n    NegativeDelta,")
    );
    assert!(artifact.lib_rs.contains("Err(CounterError::NegativeDelta)"));
    assert!(
        !artifact.lib_rs.contains("Ok(Err("),
        "check failure must not receive an outer success constructor:\n{}",
        artifact.lib_rs
    );
    assert!(
        !artifact.lib_rs.contains("Ok(Ok("),
        "Outcome success must not be wrapped twice:\n{}",
        artifact.lib_rs
    );
    assert!(
        artifact.lib_rs.contains("Ok("),
        "generated Rust:\n{}",
        artifact.lib_rs
    );
}

#[test]
fn does_not_double_wrap_success_constructor_and_check_failure() {
    let src = r#"
        type CounterError = | NegativeValue
        type Counter(
            value: Int,
        )

        fn new_counter(value: Int) -> Outcome<Counter, CounterError> {
            check value >= 0 else .NegativeValue
            Ok(Counter(value: value))
        }
    "#;

    let prog = crate::unified_direct_lower::lower_p1_source_direct(src)
        .expect("canonical Outcome source should lower to Program IR");
    let artifact = emit_program_rust0("gift_counter", &prog).expect("rust0 emit");

    assert!(
        artifact
            .lib_rs
            .contains("return Err(CounterError::NegativeValue);"),
        "generated Rust:\n{}",
        artifact.lib_rs
    );
    assert!(
        artifact.lib_rs.contains("Ok(Counter { value: value })"),
        "generated Rust:\n{}",
        artifact.lib_rs
    );
    assert!(!artifact.lib_rs.contains("Ok(Err("));
    assert!(!artifact.lib_rs.contains("Ok(Ok("));
}

#[test]
fn lowers_design_state_machine_without_blind_align_64_and_with_guards() {
    let src = r#"
        design EscrowVault {
            state buyer: Int = 1000;
            state seller: Int = 0;

            on Release(amt: Int) when amt > 0 {
                buyer = buyer -? amt;
                seller = seller +? amt;
            }

            on Reset {
                buyer = 1000;
                seller = 0;
            }

            spec conserves buyer + seller;
            spec must buyer >= 0;
        }
    "#;

    let prog = crate::parse(src).expect("valid Gift design program");
    let artifact = emit_program_rust0("gift_escrow_sm", &prog).expect("rust0 emit");

    assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
    assert!(artifact.lib_rs.contains("#[repr(C)]"));
    assert!(!artifact.lib_rs.contains("align(64)"));
    assert!(artifact.lib_rs.contains("pub struct StepScratch"));
    assert!(artifact.lib_rs.contains("pub struct EscrowVaultState"));
    assert!(artifact.lib_rs.contains("pub enum EscrowVaultEvent"));
    assert!(artifact.lib_rs.contains("Release(i128),"));
    assert!(artifact.lib_rs.contains("Reset,"));
    assert!(artifact.lib_rs.contains("if payload > 0_i128 {"));
    assert!(
        artifact
            .lib_rs
            .contains("self.buyer = self.buyer.checked_sub(payload)")
    );
    assert!(
        artifact
            .lib_rs
            .contains("self.seller = self.seller.checked_add(payload)")
    );
    assert!(artifact.hot_path_zero_alloc);
}

#[test]
fn lowers_effectful_functions_with_static_evidence_traits_and_calls() {
    let src = r#"
        effect Clock {
            fn now() -> Int;
        }

        effect Audit {
            fn record(val: Int) -> Int;
        }

        fn tag_event(label: Str, amount: Int) -> Int with Clock + Audit {
            let ts: Int = Clock.now();
            let audit_id: Int = Audit.record(amount);
            if label == "urgent" {
                ts +? audit_id +? amount
            } else {
                ts +? amount
            }
        }

        fn dispatch_event(label: Str, amount: Int) -> Int with Clock + Audit {
            tag_event(label, amount)
        }
    "#;

    let prog = crate::parse(src).expect("valid Gift effect program");
    let artifact = emit_program_rust0("gift_effect_bridge", &prog).expect("rust0 emit");

    assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
    assert!(artifact.lib_rs.contains("pub trait AuditEffect"));
    assert!(artifact.lib_rs.contains("pub trait ClockEffect"));
    assert!(artifact.lib_rs.contains(
        "pub fn tag_event<E: AuditEffect + ClockEffect>(label: &str, amount: i128, eff: &mut E) -> i128"
    ));
    assert!(artifact.lib_rs.contains("<E as ClockEffect>::now(eff)"));
    assert!(
        artifact
            .lib_rs
            .contains("<E as AuditEffect>::record(eff, amount)")
    );
    assert!(artifact.lib_rs.contains("fn now(&mut self) -> i128"));
    assert!(
        artifact
            .lib_rs
            .contains("fn record(&mut self, val: i128) -> i128")
    );
    assert!(artifact.lib_rs.contains("tag_event(label, amount, eff)"));
    assert!(!artifact.lib_rs.contains("dyn "));
    assert!(artifact.hot_path_zero_alloc);
}

#[test]
fn rejects_rust_2024_gen_keyword_identifier() {
    let src = r#"
        fn gen(x: Int) -> Int {
            x +? 1
        }
    "#;

    let prog = crate::parse(src).expect("parser accepts Gift ident `gen`");
    let err = emit_program_rust0("gift_kw_reject", &prog)
        .expect_err("must reject Rust 2024 reserved keyword `gen`");
    assert!(err.contains("Rust 2024 keyword"));
}

#[test]
fn lowers_function_with_unused_and_shadowed_parameters_cleanly() {
    let src = r#"
        effect Audit {
            fn log(v: Int) -> Int;
        }

        fn zero_params() -> Int {
            42
        }

        fn unused_and_shadowed(unused_a: Int, shadowed: Int, tag: Str) -> Int with Audit {
            let shadowed: Int = 7;
            let unused_local: Int = 99;
            shadowed +? zero_params()
        }
    "#;

    let prog = crate::parse(src).expect("valid Gift unused/shadowed params program");
    let artifact = emit_program_rust0("gift_unused_params", &prog).expect("rust0 emit");

    assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
    assert!(artifact.lib_rs.contains("pub fn zero_params() -> i128"));
    assert!(artifact.lib_rs.contains("let _ = &eff;"));
    assert!(artifact.lib_rs.contains("let _ = &unused_a;"));
    assert!(artifact.lib_rs.contains("let _ = &shadowed;"));
    assert!(artifact.lib_rs.contains("let _ = &tag;"));
    assert!(artifact.lib_rs.contains("let _unused_local"));
    assert!(artifact.hot_path_zero_alloc);
}

#[test]
fn lowers_unmutated_var_without_unused_mut_warning() {
    let src = r#"
        fn read_only_var(base: Int) -> Int {
            var snapshot: Int = base +? 10;
            snapshot
        }

        fn tail_mutated_var(flag: Bool, base: Int) -> Int {
            var acc: Int = base;
            if flag {
                acc = acc +? 5;
                acc
            } else {
                acc
            }
        }
    "#;

    let prog = crate::parse(src).expect("valid Gift var program");
    let artifact = emit_program_rust0("gift_var_mut", &prog).expect("rust0 emit");

    assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
    assert!(artifact.lib_rs.contains("let mut snapshot: i128 = "));
    assert!(artifact.lib_rs.contains("let _ = &mut snapshot;"));
    assert!(artifact.lib_rs.contains("let mut acc: i128 = base;"));
    assert!(artifact.lib_rs.contains("let _ = &mut acc;"));
    assert!(artifact.hot_path_zero_alloc);
}

#[test]
fn lowers_nested_if_inside_for_inside_match_cleanly() {
    let src = r#"
        type Mode = Fast | Slow;

        fn step_bonus(i: Int) -> Int {
            i +? 1
        }

        fn nested_control(mode: Mode, limit: Int) -> Int {
            var acc: Int = 0;
            match mode {
                Mode.Fast => {
                    for i in 0..limit {
                        if i > 1 {
                            acc = acc +? step_bonus(i);
                        } else {
                            acc = acc +? 1;
                        }
                    }
                    acc
                },
                Mode.Slow => {
                    for i in 0..limit {
                        if i == 0 {
                            acc = acc +? 2;
                        } else {
                            acc = acc +? i;
                        }
                    }
                    acc
                }
            }
        }
    "#;

    let prog = crate::parse(src).expect("valid Gift nested control-flow program");
    let artifact = emit_program_rust0("gift_nested_ctrl", &prog).expect("rust0 emit");

    assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
    assert!(artifact.lib_rs.contains("match mode {"));
    assert!(!artifact.lib_rs.contains("match (mode)"));
    assert!(artifact.lib_rs.contains("if i > 1_i128 {"));
    assert!(!artifact.lib_rs.contains("if (i > 1_i128)"));
    assert!(artifact.lib_rs.contains("Mode::Fast => {"));
    assert!(artifact.lib_rs.contains("Mode::Slow => {"));
    assert!(artifact.lib_rs.contains("for i in 0_i128..limit {"));
    assert!(artifact.lib_rs.contains("step_bonus(i)"));
    assert!(artifact.hot_path_zero_alloc);
}

#[test]
fn lowers_decimal_and_duration_literals_with_module_and_use() {
    let src = r#"
        module finance.settlement;
        use std.time;

        fn compute_fee_window(multiplier: Int) -> Int {
            let price: Decimal = 10.50d;
            let rebate: Decimal = 2.25d;
            let timeout: Duration = 30s;
            let grace: Duration = 500ms;
            let net: Int = (price -? rebate) *? multiplier;
            if timeout > grace {
                net +? timeout +? grace
            } else {
                net
            }
        }
    "#;

    let prog = crate::parse(src).expect("valid Gift decimal/duration program");
    let artifact = emit_program_rust0("gift_dec_dur", &prog).expect("rust0 emit");

    assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
    assert!(artifact.lib_rs.contains("let price: i128 = 1050_i128;"));
    assert!(artifact.lib_rs.contains("let rebate: i128 = 225_i128;"));
    assert!(artifact.lib_rs.contains("let timeout: i128 = 30000_i128;"));
    assert!(artifact.lib_rs.contains("let grace: i128 = 500_i128;"));
    assert!(artifact.lib_rs.contains("if timeout > grace {"));
    assert!(!artifact.lib_rs.contains("if (timeout > grace)"));
    assert!(artifact.hot_path_zero_alloc);
}

#[test]
fn omits_copy_derive_transitively_for_str_text_and_clones_non_copy_match_returns() {
    let src = r#"
        type Mode = Primary | Fallback;
        type Inner = { label: Str, code: Int };
        type Outer = { inner: Inner, tag: Text };

        fn select_outer(mode: Mode, a: Outer, b: Outer) -> Outer {
            match mode {
                Mode.Primary => a,
                Mode.Fallback => b,
            }
        }

        fn make_label(flag: Bool, fallback: Str) -> Str {
            let prefix: Str = "ok";
            let _rec: Inner = Inner { label: "lit", code: 1 };
            if flag {
                prefix
            } else {
                fallback
            }
        }
    "#;

    let prog = crate::parse(src).expect("valid non-Copy record/Str program");
    let artifact = emit_program_rust0("gift_non_copy_str", &prog).expect("rust0 emit");

    assert!(
        artifact
            .lib_rs
            .contains("#[derive(Debug, Clone, PartialEq, Eq)]\npub struct Inner")
    );
    assert!(
        artifact
            .lib_rs
            .contains("#[derive(Debug, Clone, PartialEq, Eq)]\npub struct Outer")
    );
    assert!(
        !artifact
            .lib_rs
            .contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct Inner")
    );
    assert!(
        !artifact
            .lib_rs
            .contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct Outer")
    );
    assert!(
        artifact
            .lib_rs
            .contains("Mode::Primary => Clone::clone(a),")
    );
    assert!(
        artifact
            .lib_rs
            .contains("Mode::Fallback => Clone::clone(b),")
    );
    assert!(
        artifact
            .lib_rs
            .contains("pub fn make_label(flag: bool, fallback: &str) -> String")
    );
    assert!(
        artifact
            .lib_rs
            .contains("let prefix: String = \"ok\".to_string();")
    );
    assert!(artifact.lib_rs.contains("label: \"lit\".to_string()"));
    assert!(artifact.lib_rs.contains("fallback.to_string()"));
}

#[test]
fn aligns_mixed_scale_decimals_and_rejects_undeclared_effects() {
    let dec_src = r#"
        fn add_mixed_scale() -> Int {
            let a: Decimal = 10.5d;
            let b: Decimal = 2.25d;
            a +? b
        }
    "#;
    let dec_prog = crate::parse(dec_src).expect("mixed scale decimal program");
    let dec_art = emit_program_rust0("gift_mixed_dec", &dec_prog).expect("rust0 emit");
    assert!(dec_art.lib_rs.contains("fn gift_decimal_rescale("));
    assert!(
        dec_art
            .lib_rs
            .contains("gift_decimal_rescale(a, 1_u8, 2_u8).checked_add(b)")
    );

    let bad_eff_src = r#"
        effect Audit {
            fn record(val: Int) -> Int;
        }

        fn missing_effect(x: Int) -> Int {
            Audit.record(x)
        }
    "#;
    let bad_eff_prog = crate::parse(bad_eff_src).expect("undeclared effect program");
    let err = emit_program_rust0("gift_bad_eff", &bad_eff_prog)
        .expect_err("undeclared effect perform must fail compilation");
    assert!(err.contains(ERR_E_EFF_UNDECLARED));
}

#[test]
fn synthesizes_closed_internal_error_union_without_from_glue() {
    let src = r#"
        type StorageError = DiskFull | Timeout;
        type AuthError = Expired | Denied;

        fn check_storage(ok: Bool) -> StorageError {
            if ok {
                StorageError.Timeout
            } else {
                StorageError.DiskFull
            }
        }

        fn check_auth(ok: Bool) -> AuthError {
            if ok {
                AuthError.Expired
            } else {
                AuthError.Denied
            }
        }
    "#;

    let prog = crate::parse(src).expect("valid multi-error Gift program");
    let artifact = emit_program_rust0("gift_transfer_ops", &prog).expect("rust0 emit");

    assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
    assert!(
        artifact
            .lib_rs
            .contains("pub enum GiftTransferOpsInternalError {")
    );
    assert!(artifact.lib_rs.contains("Storage(StorageError),"));
    assert!(artifact.lib_rs.contains("Auth(AuthError),"));
    assert!(artifact.lib_rs.contains(
        "#[cold]\n    #[inline(never)]\n    #[must_use]\n    pub const fn lift_storage(err: StorageError) -> Self {"
    ));
    assert!(artifact.lib_rs.contains(
        "#[cold]\n    #[inline(never)]\n    #[must_use]\n    pub const fn lift_auth(err: AuthError) -> Self {"
    ));
    assert!(
        artifact
            .lib_rs
            .contains("impl core::error::Error for GiftTransferOpsInternalError {}")
    );
    assert!(
        artifact
            .lib_rs
            .contains("impl core::fmt::Display for StorageError {")
    );
    assert!(
        artifact
            .lib_rs
            .contains("impl core::fmt::Display for AuthError {")
    );
    assert!(!artifact.lib_rs.contains("impl From<"));
    assert!(!artifact.lib_rs.contains("#[non_exhaustive]"));
    assert!(artifact.hot_path_zero_alloc);
}
#[test]
fn resolves_dotted_std_calls_via_std_bindings_and_embedded_std_source() {
    use crate::{Expr, Stmt};

    let src = r#"
        fn join_outcome_rank(left_rank: Int, right_rank: Int) -> Int {
            if left_rank >= right_rank {
                left_rank
            } else {
                right_rank
            }
        }

        fn call_std_helpers(a: Int, b: Int) -> Int {
            let linked: Int = placeholder_core(a, b);
            let helper: Int = placeholder_math(a);
            linked +? helper
        }
    "#;

    let mut prog = crate::parse(src).expect("valid Gift program with std call placeholders");
    if let Some(caller) = prog.functions.get_mut(1) {
        for stmt in &mut caller.body.stmts {
            if let Stmt::Let {
                value: Expr::Call { name, .. },
                ..
            } = stmt
            {
                if name == "placeholder_core" {
                    *name = String::from("std.core.join_outcome_rank");
                } else if name == "placeholder_math" {
                    *name = String::from("std.math.abs_int");
                }
            }
        }
    }

    let artifact = emit_program_rust0("gift_std_binding_emit", &prog)
        .expect("dotted std.* calls must resolve cleanly via lookup_std_binding");

    assert!(artifact.lib_rs.starts_with("#![forbid(unsafe_code)]"));
    assert!(
        artifact
            .lib_rs
            .contains("let linked: i128 = join_outcome_rank(a, b);"),
        "linked embedded std.core fn must emit unqualified lowered name; got:
{}",
        artifact.lib_rs
    );
    assert!(
        artifact
            .lib_rs
            .contains("let helper: i128 = gift_std_math::abs_int(a);"),
        "unlinked std.math fn must emit gift_std_<mod>::<fn> path; got:
{}",
        artifact.lib_rs
    );
    assert!(!artifact.lib_rs.contains("std.core."));
    assert!(!artifact.lib_rs.contains("std.math."));

    // Unknown std module must still be rejected cleanly.
    let mut bad_mod_prog = prog.clone();
    if let Some(caller) = bad_mod_prog.functions.get_mut(1)
        && let Some(Stmt::Let {
            value: Expr::Call { name, .. },
            ..
        }) = caller.body.stmts.get_mut(1)
    {
        *name = String::from("std.nonexistent.foo");
    }
    assert!(emit_program_rust0("gift_std_bad_mod", &bad_mod_prog).is_err());

    // Rust 2024 reserved keyword as std fn segment must still be rejected.
    let mut bad_kw_prog = prog;
    if let Some(caller) = bad_kw_prog.functions.get_mut(1)
        && let Some(Stmt::Let {
            value: Expr::Call { name, .. },
            ..
        }) = caller.body.stmts.get_mut(1)
    {
        *name = String::from("std.math.gen");
    }
    let kw_err = emit_program_rust0("gift_std_bad_kw", &bad_kw_prog)
        .expect_err("std callee named `gen` must be rejected");
    assert!(kw_err.contains("Rust 2024 keyword"));
}
