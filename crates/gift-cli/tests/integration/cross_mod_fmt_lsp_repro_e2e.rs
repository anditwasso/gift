// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
//! End-to-end tests for cross-module generics, formatter idempotence, LSP spans, MUS fix-its, and reproducible builds:
//! - 500-case "Everything-At-Once" 10-dimension master fuzzer + 25-case live `rustc -O3 -D warnings` diff
//! - 80-case cross-module generic workspace fuzzer + 15-case live `rustc -O3 -D warnings` diff
//! - 300-case `giftc fmt` canonical formatter idempotence + byte-identical Rust-0 & `gift-vm` semantic equivalence
//! - 250-case LSP & `GFTSPAN1` source-map trace span bounds verifier
//! - MARCO MUS isolation & 8/8 prefix Fix-It self-healing convergence verifier
//! - 180-build (30 workspaces × 6 file-order permutations) SHA-256 reproducible build verifier
//! - 10-workspace 3-engine cross-crate (`gift-v1-frontend` × `gift-kernel-checker` × `gift-vm` × live `rustc`) batch
//! - Live `giftc` CLI execution of `cross-crate` (25 CLI subcommands total)

use gift_v1_frontend::spine_cross_crate_kernel_bridge::run_workspace_cross_crate_differential_batch;
use gift_v1_frontend::spine_diagnostic_mus_minimizer_verifier::run_mus_and_fix_it_convergence_suite;
use gift_v1_frontend::spine_everything_master_fuzzer::{
    run_everything_at_once_500_oracle, run_everything_at_once_live_rustc_batch,
};
use gift_v1_frontend::spine_fmt_idempotence_fuzzer::run_fmt_idempotence_and_semantic_fuzzer;
use gift_v1_frontend::spine_lsp_trace_fuzzer::run_lsp_and_gftspan1_trace_fuzzer;
use gift_v1_frontend::spine_repro_determinism_verifier::verify_workspace_permutation_reproducibility;
use gift_v1_frontend::spine_workspace_fuzzer::{
    run_cross_module_generics_workspace_live_rustc_batch,
    run_cross_module_generics_workspace_oracle,
};
use std::process::Command;

#[test]
fn gate59_everything500_cross_mod_generics_and_multi_file_3engine_cross_crate() {
    // 1. 500-case 10-dimension Everything-At-Once master fuzzer + 25-case live rustc -O3 -D warnings diff
    let master = run_everything_at_once_500_oracle(0xD68_E500_2026_0001, 500);
    assert_eq!(master.oracle_report.total_cases, 500);
    assert_eq!(master.oracle_report.panics_caught, 0);
    assert!(
        master.oracle_report.failures.is_empty(),
        "500-case everything master failures: {:?}",
        master.oracle_report.failures
    );
    assert!(master.wall2_designs_certified >= 250);
    assert!(master.ten_thousand_bps_quality_verified >= 250);
    assert!(master.wcf_fuel_bounds_verified >= 250);

    let master_live = run_everything_at_once_live_rustc_batch(0xD68_E025_2026_0002, 25);
    assert_eq!(master_live.cases_compiled, 25);
    assert_eq!(master_live.bit_exact_matches, 25);
    assert!(master_live.rustc_warnings_or_errors.is_empty());
    assert!(master_live.parity_mismatches.is_empty());

    // 2. 80-case cross-module generic workspace fuzzer + 15-case live rustc -O3 -D warnings diff
    let cmg = run_cross_module_generics_workspace_oracle(0xD68_C601_2026_0003, 80);
    assert_eq!(cmg.total_workspaces, 80);
    assert_eq!(cmg.panics_caught, 0);
    assert!(
        cmg.failures.is_empty(),
        "cross-module generic ws failures: {:?}",
        cmg.failures
    );

    let cmg_live = run_cross_module_generics_workspace_live_rustc_batch(0xD68_C602_2026_0004, 15);
    assert_eq!(cmg_live.cases_compiled, 15);
    assert_eq!(cmg_live.bit_exact_matches, 15);
    assert!(cmg_live.rustc_warnings_or_errors.is_empty());
    assert!(cmg_live.parity_mismatches.is_empty());

    // 3. 10-workspace 3-engine cross-crate closure
    let ws_receipts = run_workspace_cross_crate_differential_batch(0xD68_CC01_2026_0005, 10)
        .expect("10-workspace 3-engine cross-crate closure must pass");
    assert_eq!(ws_receipts.len(), 10);
    for r in &ws_receipts {
        assert!(r.three_engine_bit_exact);
        assert!(r.gfc1_wire_envelope_verified);
        assert!(r.wall2_kernel_proofs_verified >= 1);
    }
}

#[test]
fn gate59_fmt300_lsp250_mus_fixit_repro180_and_live_25cli_cross_crate() {
    // 1. 300-case formatter idempotence + byte-identical Rust-0 & gift-vm equivalence
    let fmt300 = run_fmt_idempotence_and_semantic_fuzzer(0xD68_F300_2026_0006, 300);
    assert_eq!(fmt300.total_cases, 300);
    assert_eq!(fmt300.idempotent_passes, 300);
    assert_eq!(fmt300.rust0_byte_identical_passes, 300);
    assert_eq!(fmt300.vm_semantic_identical_passes, 300);
    assert_eq!(fmt300.panics_caught, 0);
    assert!(fmt300.failures.is_empty());

    // 2. 250-case LSP & GFTSPAN1 trace span bounds fuzzer
    let lsp250 = run_lsp_and_gftspan1_trace_fuzzer(0xD68_15F2_2026_0007, 250);
    assert_eq!(lsp250.total_cases, 250);
    assert!(lsp250.zero_out_of_bounds_spans);
    assert_eq!(lsp250.panics_caught, 0);
    assert!(lsp250.failures.is_empty());

    // 3. MARCO MUS isolation & 8/8 prefix Fix-It self-healing convergence
    let mus = run_mus_and_fix_it_convergence_suite();
    assert!(mus.fix_it_cases_tested >= 24);
    assert_eq!(
        mus.fix_it_self_healed_to_clean_rust0,
        mus.fix_it_cases_tested
    );
    assert_eq!(mus.prefixes_healed.len(), 8);
    assert!(mus.all_minimality_invariants_held);
    assert!(mus.failures.is_empty());

    // 4. 30 workspaces x 6 permutations = 180-build SHA-256 reproducible build verifier
    let repro = verify_workspace_permutation_reproducibility(0xD68_8E90_2026_0008, 30, 6);
    assert_eq!(repro.workspaces_tested, 30);
    assert_eq!(repro.permutations_per_workspace, 6);
    assert_eq!(repro.sha256_drift_incidents, 0);
    assert!(repro.bit_exact_reproducible);
    assert!(repro.failures.is_empty());

    // 5. Live `giftc cross-crate --batch 3` CLI binary execution (25 CLI subcommands total)
    let giftc_bin = env!("CARGO_BIN_EXE_giftc");
    let cc_out = Command::new(giftc_bin)
        .args(["cross-crate", "--batch", "3"])
        .output()
        .expect("run giftc cross-crate --batch 3");
    assert!(
        cc_out.status.success(),
        "giftc cross-crate --batch 3 failed: {}",
        String::from_utf8_lossy(&cc_out.stderr)
    );
    let cc_stdout = String::from_utf8_lossy(&cc_out.stdout);
    assert!(
        cc_stdout.contains("\"all_three_engine_bit_exact\":true")
            || cc_stdout.contains("\"all_three_engine_bit_exact\": true")
    );
}
