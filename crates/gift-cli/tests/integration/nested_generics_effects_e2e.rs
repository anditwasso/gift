// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
//! End-to-end tests for nested generics, static effect evidence passing, std collections, IFC/coherence, and cross-crate closure:
//! - Nested generic calls + generic records (`type Pair<A, B>`) 100-case oracle + 20-case live `rustc -O3 -D warnings` diff
//! - Effectful `.gift` programs (`! Db, Audit, Clock`) 25-case live `rustc -O3 -D warnings` static evidence-passing diff vs `gift-vm`
//! - Cross-module multi-file `design` workspace Wall 2 certification + 5,000-step DST + 100-case stateful workspace fuzzer
//! - 250-case `use std.*` 30-module registry & deterministic collection fuzzer + 25-case live `rustc -O3 -D warnings` diff
//! - 200-case Mode 3 IFC (`Secret<T>`), RFC-2451 coherence orphan-rule, & Zone C FFI firewall fuzzer
//! - 10-case 3-engine cross-crate closure (`gift-v1-frontend` × `gift-kernel-checker` Wall 2 `GFC1` × `gift-vm` register VM × live `rustc -O3 -D warnings`)
//! - Live `giftc` CLI execution of `perf` and `nostd-check` (24 CLI subcommands total)

use gift_v1_frontend::spine_collection_std_fuzzer::{
    run_collection_std_live_rustc_batch, run_collection_std_oracle,
};
use gift_v1_frontend::spine_cross_crate_kernel_bridge::run_cross_crate_differential_batch;
use gift_v1_frontend::spine_effect_evidence_verifier::run_effectful_live_rustc_differential_batch;
use gift_v1_frontend::spine_generics_fuzzer::{
    run_nested_generics_and_records_oracle, run_nested_generics_live_rustc_batch,
};
use gift_v1_frontend::spine_security_ifc_fuzzer::run_security_ifc_coherence_fuzzer;
use gift_v1_frontend::spine_stage1_cst_hir::SourceFile;
use gift_v1_frontend::spine_workspace_compiler::verify_and_simulate_workspace_designs;
use gift_v1_frontend::spine_workspace_fuzzer::run_stateful_design_workspace_oracle;
use gift_v1_frontend::vm_full_compiler::VmVal;
use std::process::Command;

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate58_nested_generics_effect_rustc_ws_design_and_cross_crate_3engine() {
    // 1. Nested generic calls + generic records (`type Pair<A, B>`) + live rustc -O3 -D warnings
    let ng100 = run_nested_generics_and_records_oracle(0xD67_4E57_2026_0001, 100);
    assert_eq!(ng100.total_cases, 100);
    assert_eq!(ng100.panics_caught, 0);
    assert!(
        ng100.failures.is_empty(),
        "nested generics failures: {:?}",
        ng100.failures
    );

    let ng_live = run_nested_generics_live_rustc_batch(0xD67_4E58_2026_0002, 20);
    assert_eq!(ng_live.cases_compiled, 20);
    assert_eq!(ng_live.bit_exact_matches, 20);
    assert!(ng_live.rustc_warnings_or_errors.is_empty());
    assert!(ng_live.parity_mismatches.is_empty());

    // 2. Effectful `.gift` programs (`! Db, Audit, Clock`) 25-case live rustc static evidence diff
    let eff_live = run_effectful_live_rustc_differential_batch(0xD67_EFF1_2026_0003, 25);
    assert_eq!(eff_live.cases_compiled, 25);
    assert_eq!(eff_live.bit_exact_matches, 25);
    assert!(eff_live.rustc_warnings_or_errors.is_empty());
    assert!(eff_live.parity_mismatches.is_empty());

    // 3. Cross-module multi-file `design` workspace Wall 2 + 5,000-step DST + 100-case stateful fuzzer
    let ws_files = vec![
        SourceFile {
            path: "src/types.gift".to_string(),
            content: r#"
module clearing.types;
pub type Side = Buy | Sell;
"#
            .to_string(),
        },
        SourceFile {
            path: "src/vault.gift".to_string(),
            content: r#"
module clearing.vault;
use clearing.types;

design ClearingVault {
    state buyer: Int = 1000;
    state escrow: Int = 0;

    on Deposit(amt: Int) when if amt <= buyer { amt > 0 } else { false } {
        buyer = buyer -? amt;
        escrow = escrow +? amt;
    }

    on Refund(amt: Int) when and(amt >= 1, amt <= escrow) {
        escrow = escrow -? amt;
        buyer = buyer +? amt;
    }

    spec must buyer >= 0;
    spec must escrow >= 0;
    spec conserves buyer + escrow;
}

pub fn side_fee(s: Side) -> Int {
    match s {
        Side.Buy => 15,
        Side.Sell => 25,
    }
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/app.gift".to_string(),
            content: r#"
module clearing.app;
use clearing.types;
use clearing.vault;

pub fn main() -> Int {
    side_fee(Side.Buy) +? side_fee(Side.Sell)
}
"#
            .to_string(),
        },
    ];
    let ws_dst =
        verify_and_simulate_workspace_designs("clearing_ws", &ws_files, 100, 50, Some("main"))
            .expect("cross-module design workspace Wall 2 + 5,000-step DST must pass");
    assert_eq!(ws_dst.wall2_designs_verified, 1);
    assert_eq!(ws_dst.designs_simulated, 1);
    assert_eq!(ws_dst.total_transitions_executed, 5_000);
    assert!(ws_dst.all_invariants_held);
    assert_eq!(ws_dst.vm_entry_result, Some(VmVal::Int(40)));

    let ws_design_fuzz = run_stateful_design_workspace_oracle(0xD67_D501_2026_0004, 100);
    assert_eq!(ws_design_fuzz.total_workspaces, 100);
    assert_eq!(ws_design_fuzz.panics_caught, 0);
    assert!(ws_design_fuzz.failures.is_empty());

    // 4. 3-Engine Cross-Crate Closure (`gift-v1-frontend` x `gift-kernel-checker` x `gift-vm` x live `rustc`)
    let receipts = run_cross_crate_differential_batch(0xD67_C3E1_2026_0005, 10)
        .expect("10-case 3-engine cross-crate closure must pass");
    assert_eq!(receipts.len(), 10);
    for r in &receipts {
        assert!(r.three_engine_bit_exact);
        assert!(r.gfc1_wire_envelope_verified);
        assert!(r.wall2_kernel_proofs_verified >= 1);
    }
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate58_std_collections_security_ifc_and_live_24cli_perf_nostd() {
    // 1. 250-case `use std.*` & deterministic collection fuzzer + 25-case live rustc diff
    let col250 = run_collection_std_oracle(0xD67_C011_2026_0006, 250);
    assert_eq!(col250.total_cases, 250);
    assert_eq!(col250.panics_caught, 0);
    assert!(col250.failures.is_empty());

    let col_live = run_collection_std_live_rustc_batch(0xD67_C012_2026_0007, 25);
    assert_eq!(col_live.cases_compiled, 25);
    assert_eq!(col_live.bit_exact_matches, 25);
    assert!(col_live.rustc_warnings_or_errors.is_empty());
    assert!(col_live.parity_mismatches.is_empty());

    // 2. 200-case Mode 3 IFC, RFC-2451 coherence, & Zone C FFI firewall fuzzer
    let sec200 = run_security_ifc_coherence_fuzzer(0xD67_5EC1_2026_0008, 200);
    assert_eq!(sec200.total_cases, 200);
    assert_eq!(sec200.panics_caught, 0);
    assert!(sec200.ifc_leaks_rejected >= 30);
    assert!(sec200.coherence_orphans_rejected >= 30);
    assert!(sec200.ffi_unsafe_violations_rejected >= 30);
    assert!(sec200.failures.is_empty());

    // 3. Live `giftc` CLI execution of `perf` and `nostd-check` (24 CLI subcommands total)
    let giftc_bin = env!("CARGO_BIN_EXE_giftc");
    let manifest_dir = env!("CARGO_MANIFEST_DIR");

    let perf_out = Command::new(giftc_bin)
        .args(["perf", "--iterations", "100000"])
        .output()
        .expect("run giftc perf");
    assert!(
        perf_out.status.success(),
        "giftc perf failed: {}",
        String::from_utf8_lossy(&perf_out.stderr)
    );
    let perf_stdout = String::from_utf8_lossy(&perf_out.stdout);
    assert!(
        perf_stdout.contains("\"hot_path_heap_allocations\":0")
            || perf_stdout.contains("\"hot_path_heap_allocations\": 0")
    );

    let escrow_path =
        format!("{manifest_dir}/../../examples/blueprints/verified_escrow_design.gift");
    let nostd_out = Command::new(giftc_bin)
        .args(["nostd-check", &escrow_path])
        .output()
        .expect("run giftc nostd-check");
    assert!(
        nostd_out.status.success(),
        "giftc nostd-check failed: {}",
        String::from_utf8_lossy(&nostd_out.stderr)
    );
    let nostd_stdout = String::from_utf8_lossy(&nostd_out.stdout);
    assert!(
        nostd_stdout.contains("\"nostd_lib_compiled_clean\":true")
            || nostd_stdout.contains("\"nostd_lib_compiled_clean\": true")
    );
}
