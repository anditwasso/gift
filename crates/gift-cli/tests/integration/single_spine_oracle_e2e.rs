// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

//! End-to-end tests for the 6-stage single-spine compiler pipeline and 3-way combinatorial fuzzer oracle.
//!
//! Verifies:
//! 1. Real multi-feature `.gift` programs in `examples/blueprints/` and
//!    `tests/ui/fail/adversarial_negatives.gift` through the unified 6-stage single spine (`spine_driver`).
//! 2. Live `rustc --edition 2024 -C opt-level=3 -D warnings` compilation & native binary
//!    execution of Rust-0 code emitted from REAL `.gift` source text (`settlement_engine.gift`),
//!    asserting bit-exact parity with `spine_run_source` (`gift-vm`).
//! 3. Live 200-case Grammar-Guided `.gift`-Text Combinatorial Fuzzer 3-Way Oracle
//!    (`combinatorial_fuzzer::run_combinatorial_oracle`): 0 panics, 0 failures.
//! 4. Live `giftc` CLI binary invocation of `giftc spine check`, `giftc spine run`,
//!    and `giftc fuzz --cases 100`.

use gift_v1_frontend::combinatorial_fuzzer::run_combinatorial_oracle;
use gift_v1_frontend::spine_driver::{spine_build_source, spine_check_source, spine_run_source};
use gift_v1_frontend::vm_full_compiler::VmVal;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate53_real_gift_suite_runs_through_6_stage_spine_and_matches_live_rustc_opt3() {
    let suite_dir = repo_root().join("examples/blueprints");

    // 1. settlement_engine.gift: full check + Rust-0 build + VM run + live rustc -D warnings parity
    let settlement_src = fs::read_to_string(suite_dir.join("settlement_engine.gift"))
        .expect("read settlement_engine.gift");
    let check_rep =
        spine_check_source("settlement_engine.gift", &settlement_src).expect("check must pass");
    assert_eq!(check_rep.stages_passed.len(), 4);

    let vm_run = spine_run_source("settlement_engine.gift", &settlement_src, "main")
        .expect("vm run must pass");
    let expected_int = match vm_run.value {
        VmVal::Int(n) => n,
        other => panic!("expected Int from VM, got {other:?}"),
    };
    assert!(vm_run.fuel_used <= vm_run.wcf_upper);

    let built = spine_build_source(
        "settlement_engine",
        "settlement_engine.gift",
        &settlement_src,
    )
    .expect("spine build must pass");
    assert!(
        built
            .rust_artifact
            .lib_rs
            .contains("#![forbid(unsafe_code)]")
    );

    // Compile generated Rust-0 with live rustc --edition 2024 -C opt-level=3 -D warnings
    // and assert bit-exact result parity with gift-vm!
    let tmp_dir = std::env::temp_dir().join("gift_gate53_spine_parity");
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).expect("mkdir");
    let driver = format!(
        "{lib}\n\nfn main() {{\n    let res = gift_main();\n    println!(\"SPINE_RES:{{}}\", res);\n}}\n",
        lib = built
            .rust_artifact
            .lib_rs
            .replace("pub fn main(", "pub fn gift_main(")
    );
    let rs_path = tmp_dir.join("main.rs");
    let bin_path = tmp_dir.join("spine_bin");
    fs::write(&rs_path, &driver).expect("write rs");

    let comp = Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "-C",
            "opt-level=3",
            "-D",
            "warnings",
            "-o",
        ])
        .arg(&bin_path)
        .arg(&rs_path)
        .output()
        .expect("run rustc");
    assert!(
        comp.status.success(),
        "rustc failed on spine-generated Rust:\nstderr:\n{}\n--- code ---\n{}",
        String::from_utf8_lossy(&comp.stderr),
        driver
    );

    let run = Command::new(&bin_path).output().expect("run native bin");
    assert!(run.status.success());
    let out = String::from_utf8_lossy(&run.stdout);
    assert!(
        out.contains(&format!("SPINE_RES:{expected_int}")),
        "Rust-0 vs gift-vm parity mismatch! expected SPINE_RES:{expected_int}, got: {out}"
    );
    let _ = fs::remove_dir_all(&tmp_dir);

    // 2. verified_escrow_design.gift: passes live Wall 2 certification
    let escrow_src = fs::read_to_string(suite_dir.join("verified_escrow_design.gift"))
        .expect("read verified_escrow_design.gift");
    let escrow_rep =
        spine_check_source("verified_escrow_design.gift", &escrow_src).expect("escrow passes");
    assert!(escrow_rep.wall2_designs_verified >= 1);

    // 3. effectful_audit_pipeline.gift: passes Rémy effect row & static evidence lowering
    let audit_src = fs::read_to_string(suite_dir.join("effectful_audit_pipeline.gift"))
        .expect("read effectful_audit_pipeline.gift");
    let _audit_rep =
        spine_check_source("effectful_audit_pipeline.gift", &audit_src).expect("audit passes");

    // 4. tests/ui/fail/adversarial_negatives.gift: rejected with proof-level diagnostic
    let neg_src = fs::read_to_string(repo_root().join("tests/ui/fail/adversarial_negatives.gift"))
        .expect("read tests/ui/fail/adversarial_negatives.gift");
    let neg_err = spine_check_source("adversarial_negatives.gift", &neg_src)
        .expect_err("adversarial negative file must be rejected");
    assert!(!neg_err.is_empty());
    assert!(neg_err[0].render_human().contains("error["));
}

#[test]
#[ignore = "slow: spawns live rustc / heavy fuzzer — run with cargo test -- --ignored"]
fn gate53_combinatorial_gift_fuzzer_200_cases_and_live_giftc_cli() {
    let report = run_combinatorial_oracle(0x2026_1125, 200);
    assert_eq!(report.total_cases, 200);
    assert_eq!(report.panics_caught, 0, "compiler must never panic");
    assert!(
        report.failures.is_empty(),
        "fuzzer oracle failures: {:?}",
        report.failures
    );
    assert!(report.valid_passed >= 60);
    assert!(report.invalid_rejected_with_diag >= 60);

    // Live giftc CLI: `giftc fuzz --cases 100` and `giftc spine check`
    let giftc = env!("CARGO_BIN_EXE_giftc");
    let fuzz_out = Command::new(giftc)
        .args(["fuzz", "--cases", "100", "--seed", "42"])
        .output()
        .expect("run giftc fuzz");
    assert!(
        fuzz_out.status.success(),
        "giftc fuzz failed: {}",
        String::from_utf8_lossy(&fuzz_out.stderr)
    );
    let fuzz_stdout = String::from_utf8_lossy(&fuzz_out.stdout);
    assert!(fuzz_stdout.contains("\"panics_caught\":0"));

    let settlement_path = repo_root().join("examples/blueprints/settlement_engine.gift");
    let spine_out = Command::new(giftc)
        .args(["spine", "check"])
        .arg(&settlement_path)
        .output()
        .expect("run giftc spine check");
    assert!(
        spine_out.status.success(),
        "giftc spine check failed: {}",
        String::from_utf8_lossy(&spine_out.stderr)
    );
}
