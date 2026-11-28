// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
//! End-to-end tests for generics, diamond workspace incremental checking, adversarial parsing, and throughput benchmarks:
//! - 200-case generic/polymorphic `.gift` combinatorial fuzzer + 25-case live `rustc -O3 -D warnings` bit-exact differential batch
//! - 5-module Diamond DAG workspace + 40-sequence `GFI1` incremental early-cutoff / signature-recheck fuzzer
//! - 1,000-case adversarial malformed lexer/parser mutation fuzzer + SARIF v2.1.0 schema roundtrip + zero jargon leaks
//! - Live `rustc --edition 2024 -C opt-level=3 -D warnings` 1,000,000-step zero-allocation `step_in_place` throughput & conservation benchmark
//! - 250-case `Decimal` & `Duration` fuzzer + 25-case live `rustc -O3 -D warnings` differential batch
//! - 250-case Maranget pattern decision tree & CFG ownership fuzzer + 25-case live `rustc -O3 -D warnings` differential batch
//! - 250-case bounded loop totality & static `wcf_upper` fuel-bound fuzzer + 25-case live `rustc -O3 -D warnings` differential batch
//! - Live `giftc` CLI execution of `hygiene` and `self-host` subcommands (22 CLI subcommands total)

use gift_v1_frontend::adversarial_lexer_parser_fuzzer::run_1000_case_adversarial_and_sarif_fuzzer;
use gift_v1_frontend::spine_decimal_duration_fuzzer::{
    run_decimal_duration_live_rustc_batch, run_decimal_duration_oracle,
};
use gift_v1_frontend::spine_generics_fuzzer::{
    run_generics_combinatorial_oracle, run_generics_live_rustc_differential_batch,
};
use gift_v1_frontend::spine_live_perf_verifier::run_live_1m_zero_alloc_step_benchmark;
use gift_v1_frontend::spine_ownership_pattern_fuzzer::{
    run_ownership_pattern_live_rustc_batch, run_ownership_pattern_oracle,
};
use gift_v1_frontend::spine_totality_loop_fuzzer::{
    run_totality_loop_and_wcf_oracle, run_totality_loop_live_rustc_batch,
};
use gift_v1_frontend::spine_workspace_fuzzer::run_incremental_diamond_workspace_fuzzer;
use std::process::Command;

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate57_generics_diamond_ws_1000adv_sarif_and_live_1m_zero_alloc_perf() {
    // 1. 200-case polymorphic generics fuzzer + 25-case live rustc -O3 -D warnings diff
    let gen200 = run_generics_combinatorial_oracle(0xD66_0200_2026_0001, 200);
    assert_eq!(gen200.total_cases, 200);
    assert_eq!(gen200.panics_caught, 0);
    assert!(
        gen200.failures.is_empty(),
        "generics fuzzer failures: {:?}",
        gen200.failures
    );

    let gen_live = run_generics_live_rustc_differential_batch(0xD66_0025_2026_0002, 25);
    assert_eq!(gen_live.cases_compiled, 25);
    assert_eq!(gen_live.bit_exact_matches, 25);
    assert!(gen_live.rustc_warnings_or_errors.is_empty());
    assert!(gen_live.parity_mismatches.is_empty());

    // 2. 5-module Diamond DAG workspace + 40-sequence GFI1 incremental edit fuzzer
    let inc_rep = run_incremental_diamond_workspace_fuzzer(0xD66_0040_2026_0003, 40);
    assert_eq!(inc_rep.sequences_tested, 40);
    assert_eq!(inc_rep.body_edit_early_cutoffs_verified, 40);
    assert_eq!(inc_rep.signature_edit_rechecks_verified, 40);
    assert_eq!(inc_rep.vm_parity_after_edits_verified, 40);
    assert!(
        inc_rep.failures.is_empty(),
        "incremental diamond failures: {:?}",
        inc_rep.failures
    );

    // 3. 1,000-case adversarial malformed lexer/parser fuzzer + SARIF v2.1.0 roundtrip
    let adv1000 = run_1000_case_adversarial_and_sarif_fuzzer(0xD66_1000_2026_0004);
    assert_eq!(adv1000.total_cases, 1_000);
    assert_eq!(adv1000.panics_caught, 0);
    assert_eq!(adv1000.unexpected_accepts, 0);
    assert_eq!(adv1000.cst_lossless_roundtrips, 1_000);
    assert_eq!(adv1000.rejected_with_proof_diag, 1_000);
    assert_eq!(adv1000.sarif_documents_validated, 1_000);
    assert!(adv1000.zero_jargon_leaks_verified);
    assert!(adv1000.failures.is_empty());

    // 4. Live 1,000,000-step zero-alloc step_in_place benchmark under rustc -O3 -D warnings
    let perf = run_live_1m_zero_alloc_step_benchmark(1_000_000)
        .expect("1M-step live zero-alloc benchmark must succeed");
    assert_eq!(perf.iterations_executed, 1_000_000);
    assert_eq!(perf.state_align_bytes, core::mem::align_of::<i128>());
    assert_eq!(perf.hot_path_heap_allocations, 0);
    assert!(perf.conservation_held_bit_exact);
    assert!(perf.rustc_zero_warnings);
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate57_decimal_ownership_totality_fuzzers_and_live_22cli_hygiene_selfhost() {
    // 1. 250-case Decimal & Duration fuzzer + 25-case live rustc diff
    let dd250 = run_decimal_duration_oracle(0xD66_DD25_2026_0005, 250);
    assert_eq!(dd250.total_cases, 250);
    assert_eq!(dd250.panics_caught, 0);
    assert!(dd250.failures.is_empty());

    let dd_live = run_decimal_duration_live_rustc_batch(0xD66_DD25_2026_0006, 25);
    assert_eq!(dd_live.cases_compiled, 25);
    assert_eq!(dd_live.bit_exact_matches, 25);
    assert!(dd_live.rustc_warnings_or_errors.is_empty());
    assert!(dd_live.parity_mismatches.is_empty());

    // 2. 250-case Maranget pattern & CFG ownership fuzzer + 25-case live rustc diff
    let op250 = run_ownership_pattern_oracle(0xD66_0F25_2026_0007, 250);
    assert_eq!(op250.total_cases, 250);
    assert_eq!(op250.panics_caught, 0);
    assert!(op250.failures.is_empty());

    let op_live = run_ownership_pattern_live_rustc_batch(0xD66_0F25_2026_0008, 25);
    assert_eq!(op_live.cases_compiled, 25);
    assert_eq!(op_live.bit_exact_matches, 25);
    assert!(op_live.rustc_warnings_or_errors.is_empty());
    assert!(op_live.parity_mismatches.is_empty());

    // 3. 250-case bounded loop totality & static wcf_upper fuzzer + 25-case live rustc diff
    let tot250 = run_totality_loop_and_wcf_oracle(0xD66_7072_2026_0009, 250);
    assert_eq!(tot250.oracle_report.total_cases, 250);
    assert_eq!(tot250.oracle_report.panics_caught, 0);
    assert!(tot250.oracle_report.failures.is_empty());
    assert!(tot250.wcf_violations.is_empty());
    assert!(tot250.wcf_bounds_verified >= 140);

    let tot_live = run_totality_loop_live_rustc_batch(0xD66_7072_2026_000A, 25);
    assert_eq!(tot_live.cases_compiled, 25);
    assert_eq!(tot_live.bit_exact_matches, 25);
    assert!(tot_live.rustc_warnings_or_errors.is_empty());
    assert!(tot_live.parity_mismatches.is_empty());

    // 4. Live `giftc` CLI execution of `self-host` and `hygiene` (22 subcommands total)
    let giftc_bin = env!("CARGO_BIN_EXE_giftc");
    let manifest_dir = env!("CARGO_MANIFEST_DIR");

    let sh_out = Command::new(giftc_bin)
        .args(["self-host"])
        .output()
        .expect("run giftc self-host");
    assert!(
        sh_out.status.success(),
        "giftc self-host failed: {}",
        String::from_utf8_lossy(&sh_out.stderr)
    );
    let sh_stdout = String::from_utf8_lossy(&sh_out.stdout);
    assert!(sh_stdout.contains("\"ok\":true") || sh_stdout.contains("\"ok\": true"));

    let settlement_path =
        format!("{manifest_dir}/../../examples/blueprints/settlement_engine.gift");
    let hyg_out = Command::new(giftc_bin)
        .args(["hygiene", &settlement_path, "--entry", "main"])
        .output()
        .expect("run giftc hygiene");
    assert!(
        hyg_out.status.success(),
        "giftc hygiene failed: {}",
        String::from_utf8_lossy(&hyg_out.stderr)
    );
    let hyg_stdout = String::from_utf8_lossy(&hyg_out.stdout);
    assert!(
        hyg_stdout.contains("\"zero_allow_attributes_verified\":true")
            || hyg_stdout.contains("\"zero_allow_attributes_verified\": true")
    );
}
