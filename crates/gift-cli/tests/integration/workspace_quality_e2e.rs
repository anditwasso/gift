// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
//! End-to-end workspace, codegen quality audit, multi-target emission, and diagnostic constitution tests:
//! End-to-End 1,000-Case Combinatorial + 200-Case Ergonomic Fuzzer,
//! Multi-File Workspace Live `rustc --edition 2024 -C opt-level=3 -D warnings` vs `gift-vm` Parity,
//! 10,000 bps Rust Codegen Quality Audit, Wall 2 Proof-Erasure Bridge,
//! Wasm (`wasm32-wasip2` WIT) + `#![no_std]` (`PTR=4 <= 16 KiB`) Multi-Target Emission,
//! Real `design` Wall 2 + 5,000-Step DST Verification, `GFI1` Early-Cutoff Incremental Session,
//! `GFTSPAN1`/`GFI1`/`GFC1` Wire Bundle Roundtrip, and 65/65 Diagnostic Constitution Audit.

use gift_v1_frontend::combinatorial_fuzzer::{
    run_combinatorial_oracle, run_ergonomic_combinatorial_oracle, run_live_rustc_differential_batch,
};
use gift_v1_frontend::diagnostic_mutation_suite::{
    run_8prefix_diagnostic_mutation_suite, verify_all_65_diagnostic_codes_proof_grade,
};
use gift_v1_frontend::parse;
use gift_v1_frontend::rust_codegen_quality_auditor::compile_and_audit_gift_quality;
use gift_v1_frontend::spine_design_dst_verifier::verify_and_simulate_design_spine;
use gift_v1_frontend::spine_incremental_salsa_bridge::SpineIncrementalSession;
use gift_v1_frontend::spine_multitarget_emitter::{
    emit_spine_multitarget_bundle, emit_spine_wasm_policy_json,
};
use gift_v1_frontend::spine_proof_erasure_bridge::analyze_and_emit_proof_erased;
use gift_v1_frontend::spine_stage1_cst_hir::SourceFile;
use gift_v1_frontend::spine_wire_bundle_emitter::build_and_package_wire_bundle;
use gift_v1_frontend::spine_workspace_compiler::{compile_workspace_spine, run_workspace_on_vm};
use gift_v1_frontend::vm_full_compiler::VmVal;
use std::fs;
use std::process::Command;

#[test]
#[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
fn gate55_1000fuzz_ergonomic200_live_rustc_and_65codes_constitution() {
    // 1. 1,000-case combinatorial .gift-text fuzzer -> 0 panics, 0 failures.
    let report_1000 = run_combinatorial_oracle(0xD64_1000_2026_0001, 1_000);
    assert_eq!(report_1000.total_cases, 1_000);
    assert_eq!(
        report_1000.panics_caught, 0,
        "1,000-case combinatorial fuzzer must have zero panics"
    );
    assert!(
        report_1000.failures.is_empty(),
        "1,000-case combinatorial fuzzer failures: {:?}",
        report_1000.failures
    );
    assert_eq!(
        report_1000.valid_passed + report_1000.invalid_rejected_with_diag,
        1_000
    );
    assert!(report_1000.valid_passed >= 400);
    assert!(report_1000.invalid_rejected_with_diag >= 250);

    // 2. 200-case ergonomic sugar fuzzer (`|>`, `|x|`, `A | B`, `.Variant`, `{ ..base }`).
    let report_erg = run_ergonomic_combinatorial_oracle(0xD64_0200_2026_0002, 200);
    assert_eq!(report_erg.total_cases, 200);
    assert_eq!(report_erg.panics_caught, 0);
    assert!(
        report_erg.failures.is_empty(),
        "200-case ergonomic fuzzer failures: {:?}",
        report_erg.failures
    );
    assert!(report_erg.valid_passed >= 120);
    assert!(report_erg.invalid_rejected_with_diag >= 40);

    // 3. Live `rustc --edition 2024 -C opt-level=3 -D warnings` differential batch (50 cases).
    let live_diff = run_live_rustc_differential_batch(0xD64_0050_2026_0003, 50);
    assert_eq!(live_diff.cases_compiled, 50);
    assert_eq!(live_diff.bit_exact_matches, 50);
    assert!(
        live_diff.rustc_warnings_or_errors.is_empty(),
        "rustc -D warnings errors: {:?}",
        live_diff.rustc_warnings_or_errors
    );
    assert!(
        live_diff.parity_mismatches.is_empty(),
        "rustc vs gift-vm parity mismatches: {:?}",
        live_diff.parity_mismatches
    );

    // 4. 8-prefix mutation suite + full 65/65 diagnostic constitution proof-grade audit.
    let mut_report = run_8prefix_diagnostic_mutation_suite();
    assert!(mut_report.zero_panics);
    assert!(mut_report.all_proof_grade);
    assert_eq!(mut_report.prefixes_covered.len(), 8);
    assert!(mut_report.total_mutations >= 24);

    let full_65 = verify_all_65_diagnostic_codes_proof_grade();
    assert_eq!(full_65.total_catalog_codes, 65);
    assert_eq!(full_65.verified_proof_grade_codes, 65);
    assert_eq!(full_65.prefixes_verified.len(), 8);
    assert_eq!(full_65.zero_jargon_violations, 0);
    assert!(full_65.sarif_valid);
}

#[test]
#[ignore = "slow: spawns live rustc — run with cargo test -- --ignored"]
fn gate55_multifile_workspace_live_rustc_quality_erasure_multitarget_dst_salsa_wire() {
    // 1. Multi-file 3-module .gift workspace -> compile_workspace_spine + gift-vm + live rustc -O3 -D warnings.
    let workspace_files = vec![
        SourceFile {
            path: "src/types.gift".to_string(),
            content: r#"
module finance.types;

pub type Currency = Usd | Eur | Sgd;
pub type Payment = { amount: Int, fee: Int, currency: Currency };
"#
            .to_string(),
        },
        SourceFile {
            path: "src/pricing.gift".to_string(),
            content: r#"
module finance.pricing;
use finance.types;

pub fn currency_bonus(c: Currency) -> Int {
    match c {
        Currency.Usd => 10,
        Currency.Eur => 20,
        Currency.Sgd => 30,
    }
}

pub fn net_settlement(p: Payment) -> Int {
    let base = p.amount -? p.fee;
    base +? currency_bonus(p.currency)
}
"#
            .to_string(),
        },
        SourceFile {
            path: "src/main.gift".to_string(),
            content: r#"
module finance.app;
use finance.types;
use finance.pricing;

pub fn main() -> Int {
    let p1 = Payment { amount: 1000, fee: 25, currency: Currency.Sgd };
    let p2 = Payment { amount: 500, fee: 15, currency: Currency.Usd };
    let p3 = Payment { amount: 300, fee: 10, currency: Currency.Eur };
    net_settlement(p1) +? net_settlement(p2) +? net_settlement(p3)
}
"#
            .to_string(),
        },
    ];

    let ws_out = compile_workspace_spine("finance_ws", &workspace_files)
        .expect("3-module workspace must compile cleanly through single spine");
    assert_eq!(ws_out.topo_order.len(), 3);

    let vm_run = run_workspace_on_vm(&workspace_files, "main")
        .expect("3-module workspace must run on gift-vm");
    // p1: 1000 - 25 + 30 = 1005; p2: 500 - 15 + 10 = 495; sum = 1500
    assert_eq!(vm_run.value, VmVal::Int(1810));

    // Compile the emitted whole-program Rust 2024 code with live `rustc --edition 2024 -C opt-level=3 -D warnings`.
    let tmp_dir = std::env::temp_dir().join(format!("gift_gate55_ws_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).unwrap();
    let driver_rs = tmp_dir.join("ws_driver.rs");
    let driver_bin = tmp_dir.join("ws_driver_bin");
    let driver_src = format!(
        "#![forbid(unsafe_code)]\nmod ws_crate {{\n{}\n}}\nfn main() {{\n    println!(\"{{}}\", ws_crate::main());\n}}\n",
        ws_out
            .rust_artifact
            .lib_rs
            .replace("#![forbid(unsafe_code)]", "")
    );
    fs::write(&driver_rs, &driver_src).unwrap();

    let compile = Command::new("rustc")
        .args([
            "--edition",
            "2024",
            "-C",
            "opt-level=3",
            "-D",
            "warnings",
            "-o",
        ])
        .arg(&driver_bin)
        .arg(&driver_rs)
        .output()
        .expect("invoke rustc");
    assert!(
        compile.status.success(),
        "live rustc -O3 -D warnings failed on multi-file workspace:\n{}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let exec = Command::new(&driver_bin)
        .output()
        .expect("run ws_driver_bin");
    let _ = fs::remove_dir_all(&tmp_dir);
    assert!(exec.status.success());
    assert_eq!(String::from_utf8_lossy(&exec.stdout).trim(), "1810");

    // 2. Rust Codegen Quality Auditor (10,000 bps) + Wall 2 Proof Erasure + Multi-Target + DST + Wire Bundle.
    let flagship_src = r#"
module phase_d.vault;

fn add_fee(a: Int, b: Int) -> Int {
    a +? b
}

design Vault {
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
"#;

    let quality = compile_and_audit_gift_quality("phase_d_vault", "vault.gift", flagship_src)
        .expect("flagship vault quality audit must succeed");
    assert_eq!(quality.quality_score_bps, 10_000);
    assert!(quality.forbid_unsafe_present);
    assert!(quality.zero_heap_alloc_on_hot_path);
    assert!(quality.cache_line_aligned_designs);
    assert!(quality.violations.is_empty());

    let parsed = parse(flagship_src).expect("parse flagship vault");
    let erasure = analyze_and_emit_proof_erased(&parsed).expect("proof erasure must succeed");
    assert!(erasure.erased_sites > 0);
    assert!(erasure.erasure_ratio_bps > 0);

    let mt = emit_spine_multitarget_bundle("phase_d_vault", "vault.gift", flagship_src)
        .expect("multi-target bundle must succeed");
    assert!(mt.wasm_wit.contains("world phase-d-vault-edge"));
    assert!(mt.max_stack_bytes_ptr4 > 0 && mt.max_stack_bytes_ptr4 <= 16_384);
    assert!(mt.no_std_rs.contains("VaultState"));
    assert!(mt.openapi_json.contains("\"openapi\": \"3.1.0\""));
    assert!(mt.protobuf_proto.contains("syntax = \"proto3\";"));
    let policy = emit_spine_wasm_policy_json("phase_d_vault", "vault.gift", flagship_src)
        .expect("wasm policy JSON must emit");
    assert!(policy.contains("\"zero_wasi_default_deny\": true"));

    let dst = verify_and_simulate_design_spine("vault.gift", flagship_src, 100, 50)
        .expect("Wall 2 + 5,000-step DST must pass");
    assert_eq!(dst.total_transitions_executed, 5_000);
    assert!(dst.all_invariants_held);

    let wire = build_and_package_wire_bundle("phase_d_vault", "vault.gift", flagship_src)
        .expect("wire bundle must succeed");
    assert!(wire.roundtrip_verified);
    assert!(wire.verify_roundtrip());
    assert!(wire.mapped_symbols > 0);

    // 3. `GFI1` 4-hash incremental Salsa bridge: body-only edit triggers early cutoff.
    let mut session = SpineIncrementalSession::new();
    let run1 = session
        .check_workspace_incremental(&workspace_files)
        .expect("initial incremental run must succeed");
    assert_eq!(run1.modules_rechecked.len(), 3);

    let mut body_edited = workspace_files.clone();
    body_edited[1].content = body_edited[1].content.replace(
        "base +? currency_bonus(p.currency)",
        "currency_bonus(p.currency) +? base",
    );
    let run2 = session
        .check_workspace_incremental(&body_edited)
        .expect("body-only incremental run must succeed");
    assert!(
        run2.modules_early_cutoff
            .iter()
            .any(|p| p.ends_with("main.gift")),
        "downstream main.gift must be early-cutoff shielded on body-only edit: {:?}",
        run2.modules_early_cutoff
    );
}
