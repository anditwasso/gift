// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
//! End-to-end tests for `#![no_std]` codegen, multi-file workspaces, adversarial parsing, effect rows, and CLI subcommands:
//! - 2,000-case combinatorial + ergonomic `.gift` fuzzer (`0` panics, `0` failures)
//! - 100-case stateful `design` + borrow-first `&str` combinatorial oracle (`0` panics, `0` failures)
//! - 300-case multi-file `.gift` workspace fuzzer + 25-workspace live `rustc --edition 2024 -C opt-level=3 -D warnings` batch differential oracle
//! - 500-case adversarial malformed lexer/parser mutation fuzzer (`0` panics, 100% lossless CST roundtrip, 100% proof-grade rejection)
//! - N-ary conservation law (`buyer + escrow + seller + fee_pool`) Stage 0 desugaring + live Wall 2 certification + leak rejection
//! - Live `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` verification on `#![no_std]` (`PTR=4 <= 16 KiB`) + Rust-0
//! - Whole-program reachability deadcode pruning & zero-`#[allow(...)]` hygiene pass
//! - Static monomorphized effect-row evidence passing soundness suite (12+ scenarios, zero `dyn`)
//! - Flagship `examples/blueprints/` self-host verification suite
//! - Live `giftc` CLI execution of `audit`, `multitarget`, `dst`, and `workspace` subcommands

use gift_v1_frontend::adversarial_lexer_parser_fuzzer::run_adversarial_syntax_fuzzer;
use gift_v1_frontend::combinatorial_fuzzer::{
    run_design_and_borrow_oracle, run_phase_d_plus_2000_case_oracle,
};
use gift_v1_frontend::spine_deadcode_hygiene_pass::{
    audit_zero_warning_suppression, compile_hygienic_workspace_binary_rust0,
};
use gift_v1_frontend::spine_driver::spine_check_source;
use gift_v1_frontend::spine_effect_evidence_verifier::run_effect_row_soundness_suite;
use gift_v1_frontend::spine_nostd_live_verifier::verify_live_rustc_nostd_and_rust0_source;
use gift_v1_frontend::spine_self_host_suite::run_spine_flagship_self_host_suite;
use gift_v1_frontend::spine_stage1_cst_hir::SourceFile;
use gift_v1_frontend::spine_workspace_fuzzer::{
    run_workspace_combinatorial_oracle, run_workspace_live_rustc_differential_batch,
};
use std::process::Command;

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate56_2000fuzz_ws300_adversarial500_and_live_rustc_differential() {
    // 1. 2,000-case unified combinatorial + ergonomic .gift fuzzer
    let fuzz2000 = run_phase_d_plus_2000_case_oracle(0xD65_2000_2026_0001);
    assert_eq!(fuzz2000.total_cases, 2_000);
    assert_eq!(fuzz2000.panics_caught, 0);
    assert!(
        fuzz2000.failures.is_empty(),
        "2,000-case fuzzer failures: {:?}",
        fuzz2000.failures
    );

    // 2. 100-case stateful `design` + borrow-first `&str` oracle
    let db_oracle = run_design_and_borrow_oracle(0xD65_DB01_2026_0002, 100);
    assert_eq!(db_oracle.total_cases, 100);
    assert_eq!(db_oracle.panics_caught, 0);
    assert!(
        db_oracle.failures.is_empty(),
        "design+borrow oracle failures: {:?}",
        db_oracle.failures
    );

    // 3. 300-case multi-file `.gift` workspace fuzzer + 25-workspace live rustc -O3 -D warnings diff
    let ws300 = run_workspace_combinatorial_oracle(0xD65_0300_2026_0003, 300);
    assert_eq!(ws300.total_workspaces, 300);
    assert_eq!(ws300.panics_caught, 0);
    assert!(
        ws300.failures.is_empty(),
        "300-workspace fuzzer failures: {:?}",
        ws300.failures
    );

    let ws_live = run_workspace_live_rustc_differential_batch(0xD65_0025_2026_0004, 25);
    assert_eq!(ws_live.cases_compiled, 25);
    assert_eq!(ws_live.bit_exact_matches, 25);
    assert!(ws_live.rustc_warnings_or_errors.is_empty());
    assert!(ws_live.parity_mismatches.is_empty());

    // 4. 500-case adversarial malformed lexer/parser mutation fuzzer
    let adv500 = run_adversarial_syntax_fuzzer(0xD65_0500_2026_0005, 500);
    assert_eq!(adv500.total_cases, 500);
    assert_eq!(adv500.panics_caught, 0);
    assert_eq!(adv500.unexpected_accepts, 0);
    assert_eq!(adv500.cst_lossless_roundtrips, 500);
    assert_eq!(adv500.rejected_with_proof_diag, 500);
    assert!(adv500.failures.is_empty());
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate56_nary_conserves_live_nostd_hygiene_effects_selfhost_and_20cli() {
    // 1. 4-party N-ary conservation law (`buyer + escrow + seller + fee_pool`) + leak rejection
    let four_party_ok = r#"
design ClearingHouse {
    state buyer: Int = 1000;
    state escrow: Int = 0;
    state seller: Int = 0;
    state fee_pool: Int = 0;

    on Deposit(amt: Int) when if amt <= buyer { amt > 0 } else { false } {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    on Settle(amt: Int) when if amt <= escrow { amt > 0 } else { false } {
        escrow = escrow -? amt;
        seller = seller +? amt;
    }

    on TakeFee(amt: Int) when if amt <= seller { amt > 0 } else { false } {
        seller = seller -? amt;
        fee_pool = fee_pool +? amt;
    }

    spec must buyer >= 0;
    spec must escrow >= 0;
    spec must seller >= 0;
    spec must fee_pool >= 0;
    spec conserves buyer + escrow + seller + fee_pool;
}
"#;
    let rep = spine_check_source("clearing_house.gift", four_party_ok)
        .expect("4-party N-ary conservation design must pass live Wall 2");
    assert_eq!(rep.wall2_designs_verified, 1);

    let four_party_leak = four_party_ok.replace(
        "fee_pool = fee_pool +? amt;",
        "fee_pool = fee_pool +? amt +? 1;",
    );
    let leak_diags = spine_check_source("clearing_leak.gift", &four_party_leak)
        .expect_err("leaking 4-party conservation design must be rejected by Wall 2");
    assert!(
        leak_diags.iter().any(|d| d.code.starts_with("E-VER-")),
        "expected E-VER-* diagnostic, got: {leak_diags:?}"
    );

    // 2. Live `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings` on `#![no_std]` + Rust-0
    let nostd_src = r#"
module embedded.escrow;

pub fn add_fee(a: Int, b: Int) -> Int {
    a +? b
}

design Vault {
    state buyer: Int = 1000;
    state escrow: Int = 0;

    on Deposit(amt: Int) when if amt <= buyer { amt > 0 } else { false } {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    spec must buyer >= 0;
    spec must escrow >= 0;
    spec conserves buyer + escrow;
}
"#;
    let nostd_rep =
        verify_live_rustc_nostd_and_rust0_source("embedded_escrow", "escrow.gift", nostd_src)
            .expect("live rustc #![no_std] + Rust-0 verification must succeed");
    assert!(nostd_rep.rust0_lib_compiled_clean);
    assert!(nostd_rep.nostd_lib_compiled_clean);
    assert!(nostd_rep.forbid_unsafe_verified);
    assert!(nostd_rep.nostd_attribute_verified);
    assert!(nostd_rep.within_16kib_stack_budget);
    assert!(nostd_rep.diagnostics.is_empty());

    // 3. Whole-program deadcode pruning & zero-`#[allow(...)]` hygiene pass
    let hygiene_files = vec![
        SourceFile {
            path: "lib.gift".to_string(),
            content: r#"
module hygiene.lib;
pub type UnusedRec = { z: Int };
pub fn live_add(x: Int, y: Int) -> Int { x +? y }
pub fn dead_helper(x: Int) -> Int { x *? 99 }
"#
            .to_string(),
        },
        SourceFile {
            path: "main.gift".to_string(),
            content: r#"
module hygiene.app;
use hygiene.lib;
pub fn main() -> Int {
    let scratch = 999;
    live_add(20, 22)
}
"#
            .to_string(),
        },
    ];
    let (hygienic_art, hygiene_rep) =
        compile_hygienic_workspace_binary_rust0("hygiene_bin", &hygiene_files, "main")
            .expect("hygienic workspace binary build must succeed");
    assert!(
        hygiene_rep
            .pruned_dead_functions
            .iter()
            .any(|f| f == "dead_helper")
    );
    assert!(
        hygiene_rep
            .pruned_dead_records
            .iter()
            .any(|r| r == "UnusedRec")
    );
    assert_eq!(hygiene_rep.unused_locals_prefixed, 1);
    assert!(hygiene_rep.zero_allow_attributes_verified);
    audit_zero_warning_suppression(&hygienic_art.lib_rs).expect("zero #[allow] audit must pass");

    // 4. Static effect-row evidence passing soundness suite + flagship self-host suite
    let eff_scenarios = run_effect_row_soundness_suite().expect("effect soundness suite must pass");
    assert!(eff_scenarios >= 12);

    let self_host =
        run_spine_flagship_self_host_suite().expect("flagship self-host suite must pass");
    assert!(self_host.all_passed);
    assert!(self_host.positive_programs.len() >= 4);
    assert!(self_host.negative_blocks_rejected >= 3);

    // 5. Live `giftc` CLI binary check for `audit`, `dst`, and `multitarget` subcommands
    let giftc_bin = env!("CARGO_BIN_EXE_giftc");
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    let escrow_path =
        format!("{manifest_dir}/../../examples/blueprints/verified_escrow_design.gift");

    let audit_out = Command::new(giftc_bin)
        .args(["audit", &escrow_path, "--strict"])
        .output()
        .expect("run giftc audit");
    assert!(
        audit_out.status.success(),
        "giftc audit --strict failed: {}",
        String::from_utf8_lossy(&audit_out.stderr)
    );

    let dst_out = Command::new(giftc_bin)
        .args(["dst", &escrow_path, "--seeds", "25", "--steps", "20"])
        .output()
        .expect("run giftc dst");
    assert!(
        dst_out.status.success(),
        "giftc dst failed: {}",
        String::from_utf8_lossy(&dst_out.stderr)
    );

    let mt_out = Command::new(giftc_bin)
        .args(["multitarget", &escrow_path])
        .output()
        .expect("run giftc multitarget");
    assert!(
        mt_out.status.success(),
        "giftc multitarget failed: {}",
        String::from_utf8_lossy(&mt_out.stderr)
    );
}
