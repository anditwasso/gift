// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)

use super::*;
use std::collections::BTreeSet;

#[test]
fn workspace_corpus_is_deterministic_with_60_40_split_and_multi_file_dags() {
    let c1 = generate_workspace_corpus(0x2026_1125, 40);
    let c2 = generate_workspace_corpus(0x2026_1125, 40);
    assert_eq!(c1, c2);
    assert_eq!(c1.len(), 40);

    let valid_count = c1.iter().filter(|c| c.expect_valid).count();
    let invalid_count = c1.iter().filter(|c| !c.expect_valid).count();
    assert_eq!(valid_count, 24);
    assert_eq!(invalid_count, 16);

    let mut file_counts: BTreeSet<usize> = BTreeSet::new();
    for case in &c1 {
        assert!(
            (2..=4).contains(&case.files.len()),
            "workspace must contain 2 to 4 .gift files, got {}",
            case.files.len()
        );
        file_counts.insert(case.files.len());
    }
    assert!(file_counts.contains(&2));
    assert!(file_counts.contains(&3));
    assert!(file_counts.contains(&4));
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn workspace_oracle_150_workspaces_zero_panics_and_zero_failures() {
    let report = run_workspace_combinatorial_oracle(0x2026_1125, 150);
    assert_eq!(report.total_workspaces, 150);
    assert_eq!(report.panics_caught, 0);
    assert!(
        report.failures.is_empty(),
        "unexpected workspace oracle failures: {:?}",
        report.failures
    );
    assert_eq!(report.valid_passed, 90);
    assert_eq!(report.invalid_rejected_with_diag, 60);
}

#[test]
fn invalid_workspace_categories_emit_proof_grade_diagnostics() {
    let corpus = generate_workspace_corpus(0xCAFE_BABE, 20);
    let invalid_cases: Vec<&GeneratedWorkspaceCase> =
        corpus.iter().filter(|c| !c.expect_valid).collect();
    assert_eq!(invalid_cases.len(), 8);

    let mut seen_prefixes: BTreeSet<String> = BTreeSet::new();
    for (idx, case) in invalid_cases.iter().enumerate() {
        let errs = compile_workspace_spine(&format!("inv_ws_{idx}"), &case.files)
            .expect_err("invalid workspace must be rejected");
        assert!(!errs.is_empty());
        for d in &errs {
            assert!(
                is_proof_grade_diag(d),
                "expected proof-grade diagnostic, got: {d:?}"
            );
        }
        if let Some(ref prefix) = case.expected_error_prefix {
            assert!(
                errs.iter().any(|d| d.code.starts_with(prefix.as_str())),
                "expected prefix `{prefix}`, got: {errs:?}"
            );
            seen_prefixes.insert(prefix.clone());
        }
    }
    assert!(seen_prefixes.contains("E-PKG-"));
    assert!(seen_prefixes.contains("E-TYP-"));
    assert!(seen_prefixes.contains("E-PAT-"));
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn workspace_live_rustc_differential_batch_15_bit_exact_parity() {
    let report = run_workspace_live_rustc_differential_batch(0x2026_1125, 15);
    assert!(
        report.rustc_warnings_or_errors.is_empty(),
        "unexpected rustc warnings/errors: {:?}",
        report.rustc_warnings_or_errors
    );
    assert!(
        report.parity_mismatches.is_empty(),
        "unexpected workspace parity mismatches: {:?}",
        report.parity_mismatches
    );
    assert_eq!(report.cases_compiled, 15);
    assert_eq!(report.bit_exact_matches, 15);
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn diamond_workspace_case_5_module_dag_and_live_rustc_o3_parity() {
    let c1 = generate_diamond_workspace_case(0xD1A0_0001);
    let c2 = generate_diamond_workspace_case(0xD1A0_0001);
    assert_eq!(c1, c2);
    assert!(c1.expect_valid);
    assert_eq!(c1.files.len(), 5);

    let paths: BTreeSet<&str> = c1.files.iter().map(|f| f.path.as_str()).collect();
    assert!(paths.contains("src/types.gift"));
    assert!(paths.contains("src/left_pricing.gift"));
    assert!(paths.contains("src/right_risk.gift"));
    assert!(paths.contains("src/aggregator.gift"));
    assert!(paths.contains("src/app.gift"));

    let seeds = [
        0xD1A0_0001_u64,
        0xD1A0_0002,
        0xD1A0_0003,
        0xD1A0_0004,
        0xD1A0_0005,
    ];
    let mut bundled_rs = String::from("#![forbid(unsafe_code)]\n\n");
    let mut expected_cases: Vec<(usize, i128, i128)> = Vec::with_capacity(seeds.len());

    for (idx, &seed) in seeds.iter().enumerate() {
        let case = generate_diamond_workspace_case(seed);
        let expected_oracle = case
            .expected_int_result
            .expect("diamond workspace must carry expected_int_result");

        let vm_run = run_workspace_on_vm(&case.files, "main")
            .expect("diamond workspace must execute on gift-vm");
        assert!(vm_run.fuel_used <= vm_run.wcf_upper);
        let vm_val = match vm_run.value {
            VmVal::Int(n) => n,
            other => panic!("expected VmVal::Int, got {other:?}"),
        };
        assert_eq!(vm_val, expected_oracle);

        let compiled = compile_workspace_spine(&format!("diamond_ws_{idx}"), &case.files)
            .expect("diamond workspace must compile through 6-stage spine");
        assert!(
            compiled
                .rust_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]")
        );

        let mod_body = strip_crate_header_for_ws_module(&compiled.rust_artifact.lib_rs);
        let _ = writeln!(bundled_rs, "pub mod diamond_{idx} {{");
        bundled_rs.push_str(&mod_body);
        let _ = writeln!(bundled_rs, "}}\n");
        expected_cases.push((idx, vm_val, expected_oracle));
    }

    bundled_rs.push_str("fn main() {\n");
    for &(idx, _, _) in &expected_cases {
        let _ = writeln!(
            bundled_rs,
            "    println!(\"DM:{idx}:{{}}\", diamond_{idx}::gift_main());"
        );
    }
    bundled_rs.push_str("}\n");

    let run_id = WS_LIVE_DIFF_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = std::env::temp_dir().join(format!(
        "gift_diamond_live_rustc_{}_{}",
        std::process::id(),
        run_id
    ));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).expect("create temp dir for diamond live rustc test");

    let rs_path = tmp_dir.join("diamond_batch.rs");
    let bin_path = tmp_dir.join("diamond_batch_bin");
    fs::write(&rs_path, &bundled_rs).expect("write diamond batch rust source");

    let compile_out = Command::new("rustc")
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
        .expect("invoke rustc for diamond batch");

    let stderr_text = String::from_utf8_lossy(&compile_out.stderr)
        .trim()
        .to_string();
    assert!(
        compile_out.status.success(),
        "diamond live rustc -O3 -D warnings failed: {stderr_text}"
    );
    assert!(
        stderr_text.is_empty(),
        "diamond live rustc emitted unexpected warnings: {stderr_text}"
    );

    let run_out = Command::new(&bin_path)
        .output()
        .expect("execute compiled diamond batch binary");
    let _ = fs::remove_dir_all(&tmp_dir);
    assert!(run_out.status.success());

    let stdout_text = String::from_utf8_lossy(&run_out.stdout);
    let mut native_results: BTreeMap<usize, i128> = BTreeMap::new();
    for line in stdout_text.lines() {
        if let Some(rest) = line.strip_prefix("DM:") {
            let mut parts = rest.splitn(2, ':');
            if let (Some(idx_str), Some(val_str)) = (parts.next(), parts.next())
                && let (Ok(idx), Ok(val)) = (idx_str.parse::<usize>(), val_str.parse::<i128>())
            {
                native_results.insert(idx, val);
            }
        }
    }

    for &(idx, vm_val, expected_oracle) in &expected_cases {
        let native_val = native_results
            .get(&idx)
            .copied()
            .expect("missing native output line for diamond case");
        assert_eq!(native_val, vm_val);
        assert_eq!(native_val, expected_oracle);
    }
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn incremental_diamond_workspace_fuzzer_40_sequences_verified() {
    let report = run_incremental_diamond_workspace_fuzzer(0xD66_5501, 40);
    assert_eq!(report.sequences_tested, 40);
    assert_eq!(report.body_edit_early_cutoffs_verified, 40);
    assert_eq!(report.signature_edit_rechecks_verified, 40);
    assert_eq!(report.vm_parity_after_edits_verified, 40);
    assert!(
        report.failures.is_empty(),
        "unexpected incremental diamond workspace fuzzer failures: {:?}",
        report.failures
    );
}

#[test]
fn diamond_workspace_incremental_edits_isolate_unrelated_sibling_branch() {
    let params = DiamondWorkspaceParams::from_seed(0xD66_5502);
    let cold_files = build_diamond_workspace_files(&params, params.left_bias, false);
    let mut session = SpineIncrementalSession::new();

    let cold_run = session
        .check_workspace_incremental(&cold_files)
        .expect("cold diamond build must succeed");
    assert_eq!(cold_run.modules_rechecked.len(), 5);
    assert!(cold_run.modules_early_cutoff.is_empty());

    let edited_bias = params.left_bias + params.body_edit_delta;
    let body_files = build_diamond_workspace_files(&params, edited_bias, false);
    let body_run = session
        .check_workspace_incremental(&body_files)
        .expect("body-only edit must succeed");
    assert_eq!(
        body_run.modules_rechecked,
        vec!["src/left_pricing.gift".to_string()]
    );
    assert_eq!(
        body_run.modules_early_cutoff,
        vec![
            "src/aggregator.gift".to_string(),
            "src/app.gift".to_string(),
        ]
    );

    let sig_files = build_diamond_workspace_files(&params, edited_bias, true);
    let sig_run = session
        .check_workspace_incremental(&sig_files)
        .expect("signature edit must succeed");
    assert_eq!(
        sig_run.modules_rechecked,
        vec![
            "src/aggregator.gift".to_string(),
            "src/app.gift".to_string(),
            "src/left_pricing.gift".to_string(),
        ]
    );
    assert!(sig_run.modules_early_cutoff.is_empty());
}

#[test]
fn stateful_design_workspace_corpus_is_deterministic_with_3_to_4_module_dags() {
    let c1 = generate_stateful_design_workspace_corpus(0xD67_D501, 40);
    let c2 = generate_stateful_design_workspace_corpus(0xD67_D501, 40);
    assert_eq!(c1, c2);
    assert_eq!(c1.len(), 40);

    let valid_count = c1.iter().filter(|c| c.expect_valid).count();
    let invalid_count = c1.iter().filter(|c| !c.expect_valid).count();
    assert_eq!(valid_count, 24);
    assert_eq!(invalid_count, 16);

    let mut file_counts: BTreeSet<usize> = BTreeSet::new();
    for case in &c1 {
        assert!(
            (3..=4).contains(&case.files.len()),
            "stateful design workspace must contain 3 to 4 .gift files, got {}",
            case.files.len()
        );
        file_counts.insert(case.files.len());
        let vault_file = case
            .files
            .iter()
            .find(|f| f.path == "src/vault_design.gift")
            .expect("every stateful design workspace must include src/vault_design.gift");
        assert!(vault_file.content.contains("pub design "));
        assert!(
            vault_file
                .content
                .contains("spec conserves buyer + escrow;")
        );
    }
    assert!(file_counts.contains(&3));
    assert!(file_counts.contains(&4));
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn stateful_design_workspace_oracle_100_workspaces_zero_panics_and_zero_failures() {
    let report = run_stateful_design_workspace_oracle(0xD67_D501, 100);
    assert_eq!(report.total_workspaces, 100);
    assert_eq!(report.panics_caught, 0);
    assert!(
        report.failures.is_empty(),
        "unexpected stateful design workspace oracle failures: {:?}",
        report.failures
    );
    assert_eq!(report.valid_passed, 60);
    assert_eq!(report.invalid_rejected_with_diag, 40);
}

#[test]
fn stateful_design_invalid_categories_emit_wall2_and_pkg_diagnostics() {
    let corpus = generate_stateful_design_workspace_corpus(0xD67_D502, 20);
    let mut seen_codes: BTreeSet<String> = BTreeSet::new();

    for (idx, case) in corpus.iter().enumerate() {
        if case.expect_valid {
            let compiled = compile_workspace_spine(&format!("valid_design_ws_{idx}"), &case.files)
                .expect("valid stateful design workspace must compile");
            assert!(compiled.check_report.wall2_designs_verified >= 1);
            assert!(compiled.rust_artifact.lib_rs.contains("#[repr(C)]"));
            assert!(!compiled.rust_artifact.lib_rs.contains("#[repr(align(64))]"));
        } else {
            let errs = compile_workspace_spine(&format!("invalid_design_ws_{idx}"), &case.files)
                .expect_err("invalid stateful design workspace must be rejected");
            assert!(!errs.is_empty());
            for d in &errs {
                assert!(
                    is_proof_grade_diag(d),
                    "expected proof-grade diagnostic, got: {d:?}"
                );
                seen_codes.insert(d.code.clone());
            }
        }
    }

    assert!(
        seen_codes.iter().any(|c| c.starts_with("E-VER-")),
        "expected Wall 2 E-VER-* rejection diagnostics, got: {seen_codes:?}"
    );
    assert!(
        seen_codes.iter().any(|c| c.starts_with("E-PKG-")),
        "expected cross-module E-PKG-* rejection diagnostics, got: {seen_codes:?}"
    );
}

#[test]
fn cross_module_generics_workspace_corpus_is_deterministic_and_normalizer_idempotent() {
    let c1 = generate_cross_module_generics_workspace_corpus(0xD68_C601, 40);
    let c2 = generate_cross_module_generics_workspace_corpus(0xD68_C601, 40);
    assert_eq!(c1, c2);
    assert_eq!(c1.len(), 40);

    let valid_count = c1.iter().filter(|c| c.expect_valid).count();
    let invalid_count = c1.iter().filter(|c| !c.expect_valid).count();
    assert_eq!(valid_count, 26);
    assert_eq!(invalid_count, 14);

    for case in c1.iter().take(6) {
        let once = normalize_cross_module_generics_in_workspace(&case.files);
        let twice = normalize_cross_module_generics_in_workspace(&once);
        assert_eq!(
            once, twice,
            "normalize_cross_module_generics_in_workspace must be idempotent"
        );
    }
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn cross_module_generics_workspace_oracle_80_workspaces_zero_panics_and_zero_failures() {
    let report = run_cross_module_generics_workspace_oracle(0xD68_C601, 80);
    assert_eq!(report.total_workspaces, 80);
    assert_eq!(report.panics_caught, 0);
    assert!(
        report.failures.is_empty(),
        "unexpected cross-module generic workspace oracle failures: {:?}",
        report.failures
    );
    assert_eq!(report.valid_passed, 52);
    assert_eq!(report.invalid_rejected_with_diag, 28);
}

#[test]
#[ignore = "slow: heavy fuzzer / live rustc — run with cargo test -- --ignored"]
fn cross_module_generics_workspace_live_rustc_batch_15_bit_exact_parity() {
    let report = run_cross_module_generics_workspace_live_rustc_batch(0xD68_C602, 15);
    assert!(
        report.rustc_warnings_or_errors.is_empty(),
        "unexpected rustc warnings/errors: {:?}",
        report.rustc_warnings_or_errors
    );
    assert!(
        report.parity_mismatches.is_empty(),
        "unexpected cross-module generic workspace parity mismatches: {:?}",
        report.parity_mismatches
    );
    assert_eq!(report.cases_compiled, 15);
    assert_eq!(report.bit_exact_matches, 15);
}
